//! 项目业务逻辑。
//!
//! 写操作遵循固定三段式：在一个事务里写业务行并同步全文索引 → 提交 → 派发领域事件。
//! 事件在提交之后才派发，订阅者永远不会看到一次最终被回滚的写入。

use std::collections::HashMap;

use rusqlite::{Connection, OptionalExtension, Row, params, params_from_iter, types::Value};
use uuid::Uuid;

use crate::db::DbHandle;
use crate::domain::{
    error::{AppError, AppResult},
    event::{DomainEvent, EventBus},
    now_utc_rfc3339,
    project::{
        CreateProjectInput, Project, ProjectCard, ProjectFilter, ProjectKind, ProjectSkillBadge,
        ProjectSort, ProjectStatus, UpdateProjectInput,
    },
};
use crate::services::{
    clean_nullable,
    search_indexer::{EntityType, SearchDoc, SearchIndexer},
    unknown_db_value,
};

/// 列表与详情共用的列清单。
const COLUMNS: &str = "id, name, summary, overview_md, status, kind, pinned, start_date, end_date, \
                       repo_url, local_repo_path, demo_url, created_at, updated_at, \
                       responsibilities_md, intro_short_md, intro_long_md, resume_md, architecture_md";

pub struct ProjectService {
    db: DbHandle,
    events: EventBus,
}

impl ProjectService {
    pub fn new(db: DbHandle, events: EventBus) -> Self {
        Self { db, events }
    }

    pub(crate) fn db(&self) -> &DbHandle {
        &self.db
    }

    pub(crate) fn publish_created(&self, id: String) {
        self.events.publish(&DomainEvent::ProjectCreated { id });
    }

    /// 新建项目。名称前后空白会被去掉，空名称视为校验失败。
    pub fn create(&self, input: CreateProjectInput) -> AppResult<Project> {
        let name = input.name.trim();
        if name.is_empty() {
            return Err(AppError::Validation("项目名称不能为空".into()));
        }
        let now = now_utc_rfc3339();
        let project = Project {
            id: Uuid::now_v7().to_string(),
            name: name.to_owned(),
            summary: input.summary.trim().to_owned(),
            overview_md: String::new(),
            responsibilities_md: String::new(),
            intro_short_md: String::new(),
            intro_long_md: String::new(),
            resume_md: String::new(),
            architecture_md: String::new(),
            status: input.status.unwrap_or(ProjectStatus::Idea),
            kind: input.kind.unwrap_or(ProjectKind::Personal),
            pinned: input.pinned,
            start_date: None,
            end_date: None,
            repo_url: None,
            local_repo_path: None,
            demo_url: None,
            created_at: now.clone(),
            updated_at: now,
        };

        self.db.with_conn(|conn| {
            let tx = conn.transaction()?;
            tx.execute(
                "INSERT INTO projects (id, name, summary, overview_md, status, kind, pinned, created_at, updated_at)
                 VALUES (?1, ?2, ?3, '', ?4, ?5, ?6, ?7, ?7)",
                params![
                    project.id,
                    project.name,
                    project.summary,
                    project.status.as_str(),
                    project.kind.as_str(),
                    project.pinned,
                    project.created_at,
                ],
            )?;
            index_project(&tx, &project)?;
            tx.commit()?;
            Ok::<(), AppError>(())
        })?;

        self.events.publish(&DomainEvent::ProjectCreated {
            id: project.id.clone(),
        });
        Ok(project)
    }

    /// 读取单个项目详情（含绑定技术栈与资产计数）。
    pub fn get(&self, id: &str) -> AppResult<ProjectCard> {
        self.db.with_conn(|conn| {
            let project = fetch_project(conn, id)?;
            let skills = fetch_project_skills(conn, id)?;
            let counts = fetch_single_counts(conn, id)?;
            Ok(ProjectCard {
                project,
                skills,
                pitfall_count: counts.0,
                decision_count: counts.1,
                harvest_count: counts.2,
                interview_count: counts.3,
            })
        })
    }

    /// 全部项目（轻量列表）：置顶的在前，其余按最近更新倒序。
    pub fn list(&self) -> AppResult<Vec<Project>> {
        self.db.with_conn(|conn| {
            let mut stmt = conn.prepare(&format!(
                "SELECT {COLUMNS} FROM projects ORDER BY pinned DESC, updated_at DESC, id ASC"
            ))?;
            let rows = stmt.query_map([], row_to_project)?;
            Ok(rows.collect::<Result<Vec<_>, _>>()?)
        })
    }

    /// 按组合条件筛选项目卡片（批量拉取技术栈与资产计数，避免 N+1 查询）。
    pub fn list_cards(&self, filter: ProjectFilter) -> AppResult<Vec<ProjectCard>> {
        self.db.with_conn(|conn| {
            let projects = query_filtered_projects(conn, &filter)?;
            if projects.is_empty() {
                return Ok(Vec::new());
            }
            let mut skills_map = fetch_all_project_skills(conn)?;
            let counts_map = fetch_all_counts(conn)?;

            let cards = projects
                .into_iter()
                .map(|project| {
                    let skills = skills_map.remove(&project.id).unwrap_or_default();
                    let (pitfall_count, decision_count, harvest_count, interview_count) =
                        counts_map.get(&project.id).copied().unwrap_or((0, 0, 0, 0));
                    ProjectCard {
                        project,
                        skills,
                        pitfall_count,
                        decision_count,
                        harvest_count,
                        interview_count,
                    }
                })
                .collect();
            Ok(cards)
        })
    }

    /// 更新项目字段并同步全文索引。未传字段保持不变，可空字段传空串清空为 `NULL`。
    pub fn update(&self, id: &str, input: UpdateProjectInput) -> AppResult<Project> {
        let updated = self.db.with_conn(|conn| {
            let tx = conn.transaction()?;
            let mut project = fetch_project(&tx, id)?;

            if let Some(name) = input.name {
                let trimmed = name.trim();
                if trimmed.is_empty() {
                    return Err(AppError::Validation("项目名称不能为空".into()));
                }
                project.name = trimmed.to_owned();
            }
            if let Some(summary) = input.summary {
                project.summary = summary.trim().to_owned();
            }
            if let Some(overview_md) = input.overview_md {
                project.overview_md = overview_md;
            }
            if let Some(content) = input.responsibilities_md {
                project.responsibilities_md = content;
            }
            if let Some(content) = input.intro_short_md {
                project.intro_short_md = content;
            }
            if let Some(content) = input.intro_long_md {
                project.intro_long_md = content;
            }
            if let Some(content) = input.resume_md {
                project.resume_md = content;
            }
            if let Some(content) = input.architecture_md {
                project.architecture_md = content;
            }
            if let Some(status) = input.status {
                project.status = status;
            }
            if let Some(kind) = input.kind {
                project.kind = kind;
            }
            if let Some(pinned) = input.pinned {
                project.pinned = pinned;
            }
            if input.start_date.is_some() {
                project.start_date = match clean_nullable(input.start_date) {
                    Some(raw) => Some(crate::domain::validate_iso_date(&raw, "开始日期")?),
                    None => None,
                };
            }
            if input.end_date.is_some() {
                project.end_date = match clean_nullable(input.end_date) {
                    Some(raw) => Some(crate::domain::validate_iso_date(&raw, "结束日期")?),
                    None => None,
                };
            }
            crate::domain::validate_date_range(
                project.start_date.as_deref(),
                project.end_date.as_deref(),
            )?;
            if input.repo_url.is_some() {
                project.repo_url = clean_nullable(input.repo_url);
            }
            if input.local_repo_path.is_some() {
                project.local_repo_path = clean_nullable(input.local_repo_path);
            }
            if input.demo_url.is_some() {
                project.demo_url = clean_nullable(input.demo_url);
            }
            project.updated_at = now_utc_rfc3339();

            tx.execute(
                "UPDATE projects SET
                    name = ?1, summary = ?2, overview_md = ?3, status = ?4, kind = ?5,
                    pinned = ?6, start_date = ?7, end_date = ?8, repo_url = ?9,
                    local_repo_path = ?10, demo_url = ?11, responsibilities_md = ?12,
                    intro_short_md = ?13, intro_long_md = ?14, resume_md = ?15,
                    architecture_md = ?16, updated_at = ?17
                 WHERE id = ?18",
                params![
                    project.name,
                    project.summary,
                    project.overview_md,
                    project.status.as_str(),
                    project.kind.as_str(),
                    project.pinned,
                    project.start_date,
                    project.end_date,
                    project.repo_url,
                    project.local_repo_path,
                    project.demo_url,
                    project.responsibilities_md,
                    project.intro_short_md,
                    project.intro_long_md,
                    project.resume_md,
                    project.architecture_md,
                    project.updated_at,
                    project.id,
                ],
            )?;
            index_project(&tx, &project)?;
            tx.commit()?;
            Ok::<Project, AppError>(project)
        })?;

        self.events.publish(&DomainEvent::ProjectUpdated {
            id: updated.id.clone(),
        });
        Ok(updated)
    }

    /// 删除项目并级联清理其全部资产、关联 `entity_links` 与 `search_fts` 索引。
    ///
    /// SQLite 外键级联只删除普通表行，不会自动清理 FTS5 虚拟表，因此必须在此显式删除。
    pub fn delete(&self, id: &str) -> AppResult<()> {
        self.db.with_conn(|conn| {
            let tx = conn.transaction()?;
            // 先确认项目存在
            let _ = fetch_project(&tx, id)?;

            SearchIndexer::delete_for_project(&tx, id)?;
            tx.execute(
                "DELETE FROM entity_links WHERE
                    (source_type = 'project' AND source_id = ?1)
                    OR (target_type = 'project' AND target_id = ?1)
                    OR (source_type = 'pitfall' AND source_id IN (SELECT id FROM pitfalls WHERE project_id = ?1))
                    OR (target_type = 'pitfall' AND target_id IN (SELECT id FROM pitfalls WHERE project_id = ?1))
                    OR (source_type = 'decision' AND source_id IN (SELECT id FROM decisions WHERE project_id = ?1))
                    OR (target_type = 'decision' AND target_id IN (SELECT id FROM decisions WHERE project_id = ?1))
                    OR (source_type = 'harvest' AND source_id IN (SELECT id FROM harvests WHERE project_id = ?1))
                    OR (target_type = 'harvest' AND target_id IN (SELECT id FROM harvests WHERE project_id = ?1))
                    OR (source_type = 'interview_question' AND source_id IN (SELECT id FROM interview_questions WHERE project_id = ?1))
                    OR (target_type = 'interview_question' AND target_id IN (SELECT id FROM interview_questions WHERE project_id = ?1))",
                params![id],
            )?;
            tx.execute("DELETE FROM projects WHERE id = ?1", params![id])?;
            tx.commit()?;
            Ok::<(), AppError>(())
        })?;

        self.events
            .publish(&DomainEvent::ProjectDeleted { id: id.to_owned() });
        Ok(())
    }
}

pub(crate) fn index_project(tx: &rusqlite::Transaction<'_>, project: &Project) -> AppResult<()> {
    let body = [
        project.summary.as_str(),
        project.overview_md.as_str(),
        project.responsibilities_md.as_str(),
        project.intro_short_md.as_str(),
        project.intro_long_md.as_str(),
        project.resume_md.as_str(),
        project.architecture_md.as_str(),
    ]
    .into_iter()
    .filter(|text| !text.is_empty())
    .collect::<Vec<_>>()
    .join("\n");
    SearchIndexer::upsert(
        tx,
        SearchDoc {
            entity_type: EntityType::Project,
            entity_id: &project.id,
            project_id: Some(&project.id),
            title: &project.name,
            updated_at: &project.updated_at,
            body: &body,
        },
    )
}

fn fetch_project(conn: &Connection, id: &str) -> AppResult<Project> {
    conn.query_row(
        &format!("SELECT {COLUMNS} FROM projects WHERE id = ?1"),
        params![id],
        row_to_project,
    )
    .optional()?
    .ok_or_else(|| AppError::NotFound(format!("项目不存在: {id}")))
}

fn query_filtered_projects(conn: &Connection, filter: &ProjectFilter) -> AppResult<Vec<Project>> {
    let mut clauses = Vec::new();
    let mut values: Vec<Value> = Vec::new();

    if let Some(status) = filter.status {
        clauses.push("p.status = ?".to_owned());
        values.push(Value::Text(status.as_str().to_owned()));
    }
    if let Some(kind) = filter.kind {
        clauses.push("p.kind = ?".to_owned());
        values.push(Value::Text(kind.as_str().to_owned()));
    }
    if let Some(skill_id) = filter
        .skill_id
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        clauses.push(
            "EXISTS (SELECT 1 FROM project_skills ps WHERE ps.project_id = p.id AND ps.skill_id = ?)"
                .to_owned(),
        );
        values.push(Value::Text(skill_id.to_owned()));
    }

    let where_sql = if clauses.is_empty() {
        String::new()
    } else {
        format!("WHERE {}", clauses.join(" AND "))
    };
    let order_sql = match filter.sort.unwrap_or(ProjectSort::UpdatedDesc) {
        ProjectSort::UpdatedDesc => "ORDER BY p.pinned DESC, p.updated_at DESC, p.id ASC",
        ProjectSort::CreatedDesc => "ORDER BY p.pinned DESC, p.created_at DESC, p.id ASC",
    };
    let sql = format!("SELECT {COLUMNS} FROM projects p {where_sql} {order_sql}");
    let mut stmt = conn.prepare(&sql)?;
    let rows = stmt.query_map(params_from_iter(values), row_to_project)?;
    Ok(rows.collect::<Result<Vec<_>, _>>()?)
}

fn fetch_project_skills(conn: &Connection, project_id: &str) -> AppResult<Vec<ProjectSkillBadge>> {
    let mut stmt = conn.prepare(
        "SELECT s.id, s.name, s.category, s.color, ps.role_note, ps.sort_order
         FROM project_skills ps
         JOIN skills s ON s.id = ps.skill_id
         WHERE ps.project_id = ?1
         ORDER BY ps.sort_order ASC, s.name ASC",
    )?;
    let rows = stmt.query_map(params![project_id], |row| {
        Ok(ProjectSkillBadge {
            skill_id: row.get("id")?,
            name: row.get("name")?,
            category: row.get("category")?,
            color: row.get("color")?,
            role_note: row.get("role_note")?,
            sort_order: row.get("sort_order")?,
        })
    })?;
    Ok(rows.collect::<Result<Vec<_>, _>>()?)
}

fn fetch_all_project_skills(
    conn: &Connection,
) -> AppResult<HashMap<String, Vec<ProjectSkillBadge>>> {
    let mut stmt = conn.prepare(
        "SELECT ps.project_id, s.id, s.name, s.category, s.color, ps.role_note, ps.sort_order
         FROM project_skills ps
         JOIN skills s ON s.id = ps.skill_id
         ORDER BY ps.sort_order ASC, s.name ASC",
    )?;
    let mut map: HashMap<String, Vec<ProjectSkillBadge>> = HashMap::new();
    let rows = stmt.query_map([], |row| {
        Ok((
            row.get::<_, String>("project_id")?,
            ProjectSkillBadge {
                skill_id: row.get("id")?,
                name: row.get("name")?,
                category: row.get("category")?,
                color: row.get("color")?,
                role_note: row.get("role_note")?,
                sort_order: row.get("sort_order")?,
            },
        ))
    })?;
    for row in rows {
        let (project_id, badge) = row?;
        map.entry(project_id).or_default().push(badge);
    }
    Ok(map)
}

fn fetch_single_counts(conn: &Connection, project_id: &str) -> AppResult<(u32, u32, u32, u32)> {
    let pitfalls: u32 = conn.query_row(
        "SELECT count(*) FROM pitfalls WHERE project_id = ?1",
        params![project_id],
        |row| row.get(0),
    )?;
    let decisions: u32 = conn.query_row(
        "SELECT count(*) FROM decisions WHERE project_id = ?1",
        params![project_id],
        |row| row.get(0),
    )?;
    let harvests: u32 = conn.query_row(
        "SELECT count(*) FROM harvests WHERE project_id = ?1",
        params![project_id],
        |row| row.get(0),
    )?;
    let interviews: u32 = conn.query_row(
        "SELECT count(*) FROM interview_questions WHERE project_id = ?1",
        params![project_id],
        |row| row.get(0),
    )?;
    Ok((pitfalls, decisions, harvests, interviews))
}

fn fetch_all_counts(conn: &Connection) -> AppResult<HashMap<String, (u32, u32, u32, u32)>> {
    let mut map: HashMap<String, (u32, u32, u32, u32)> = HashMap::new();
    for (idx, sql) in [
        "SELECT project_id, count(*) FROM pitfalls WHERE project_id IS NOT NULL GROUP BY project_id",
        "SELECT project_id, count(*) FROM decisions GROUP BY project_id",
        "SELECT project_id, count(*) FROM harvests GROUP BY project_id",
        "SELECT project_id, count(*) FROM interview_questions GROUP BY project_id",
    ]
    .into_iter()
    .enumerate()
    {
        let mut stmt = conn.prepare(sql)?;
        let rows = stmt.query_map([], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, u32>(1)?))
        })?;
        for row in rows {
            let (project_id, cnt) = row?;
            let entry = map.entry(project_id).or_insert((0, 0, 0, 0));
            match idx {
                0 => entry.0 = cnt,
                1 => entry.1 = cnt,
                2 => entry.2 = cnt,
                _ => entry.3 = cnt,
            }
        }
    }
    Ok(map)
}

/// 把一行读成 [`Project`]。按列名而不是下标读取，列顺序变化时不会悄悄读错列。
fn row_to_project(row: &Row<'_>) -> rusqlite::Result<Project> {
    let status: String = row.get("status")?;
    let kind: String = row.get("kind")?;
    Ok(Project {
        id: row.get("id")?,
        name: row.get("name")?,
        summary: row.get("summary")?,
        overview_md: row.get("overview_md")?,
        responsibilities_md: row.get("responsibilities_md")?,
        intro_short_md: row.get("intro_short_md")?,
        intro_long_md: row.get("intro_long_md")?,
        resume_md: row.get("resume_md")?,
        architecture_md: row.get("architecture_md")?,
        status: ProjectStatus::from_db(&status)
            .ok_or_else(|| unknown_db_value("项目状态", &status))?,
        kind: ProjectKind::from_db(&kind).ok_or_else(|| unknown_db_value("项目定位", &kind))?,
        pinned: row.get("pinned")?,
        start_date: row.get("start_date")?,
        end_date: row.get("end_date")?,
        repo_url: row.get("repo_url")?,
        local_repo_path: row.get("local_repo_path")?,
        demo_url: row.get("demo_url")?,
        created_at: row.get("created_at")?,
        updated_at: row.get("updated_at")?,
    })
}

#[cfg(test)]
mod tests {
    use std::{
        fs,
        path::{Path, PathBuf},
        sync::{Arc, Mutex},
    };

    use super::{CreateProjectInput, ProjectService};
    use crate::db::{DB_FILE_NAME, DbHandle};
    use crate::domain::{
        error::AppError,
        event::{DomainEvent, EventBus},
        project::{ProjectFilter, ProjectKind, ProjectStatus, UpdateProjectInput},
    };
    use crate::services::search_service::SearchService;

    type Published = Arc<Mutex<Vec<DomainEvent>>>;

    fn temp_root() -> PathBuf {
        std::env::temp_dir().join(format!("atlas-project-{}", uuid::Uuid::new_v4()))
    }

    fn open(root: &Path) -> (ProjectService, DbHandle, Published) {
        let db = DbHandle::open(&root.join("data")).expect("open db");
        let events = EventBus::new();
        let published = Arc::new(Mutex::new(Vec::new()));
        let sink = Arc::clone(&published);
        events.subscribe(move |event| sink.lock().unwrap().push(event.clone()));
        (ProjectService::new(db.clone(), events), db, published)
    }

    fn with_service(run: impl FnOnce(&ProjectService, &DbHandle, &Published)) {
        let root = temp_root();
        let (service, db, published) = open(&root);
        run(&service, &db, &published);
        drop(service);
        drop(db);
        fs::remove_dir_all(&root).expect("clean up");
    }

    fn named(name: &str) -> CreateProjectInput {
        CreateProjectInput {
            name: name.into(),
            ..Default::default()
        }
    }

    #[test]
    fn create_trims_persists_indexes_and_announces_the_project() {
        let root = temp_root();
        let (service, db, published) = open(&root);

        let project = service
            .create(CreateProjectInput {
                name: "  Atlas  ".into(),
                summary: " 本地资产管理 ".into(),
                ..Default::default()
            })
            .expect("create project");
        assert_eq!(project.name, "Atlas");
        assert_eq!(project.summary, "本地资产管理");
        assert_eq!(project.status, ProjectStatus::Idea);
        assert_eq!(project.kind, ProjectKind::Personal);
        assert!(!project.pinned);
        assert_eq!(
            uuid::Uuid::parse_str(&project.id)
                .expect("id 是合法 UUID")
                .get_version_num(),
            7
        );
        chrono::DateTime::parse_from_rfc3339(&project.created_at).expect("created_at 是 RFC3339");
        assert_eq!(project.created_at, project.updated_at);
        assert_eq!(
            service.list().expect("list"),
            std::slice::from_ref(&project)
        );

        let indexed: i64 = db
            .with_conn(|conn| {
                Ok::<_, AppError>(conn.query_row(
                    "SELECT count(*) FROM search_fts WHERE search_fts MATCH '\"Atlas\"'",
                    [],
                    |row| row.get(0),
                )?)
            })
            .expect("query fts");
        assert_eq!(indexed, 1);

        assert_eq!(
            *published.lock().unwrap(),
            [DomainEvent::ProjectCreated { id: project.id }]
        );

        drop(service);
        drop(db);
        fs::remove_dir_all(&root).expect("clean up");
    }

    #[test]
    fn create_rejects_a_blank_name_without_touching_storage() {
        with_service(|service, _, published| {
            let err = service.create(named("   ")).expect_err("blank name");
            assert!(matches!(err, AppError::Validation(message) if message.contains("名称")));
            assert!(service.list().expect("list").is_empty());
            assert!(published.lock().unwrap().is_empty());
        });
    }

    #[test]
    fn list_puts_pinned_projects_first() {
        with_service(|service, _, _| {
            service.create(named("普通项目")).expect("create plain");
            let pinned = service
                .create(CreateProjectInput {
                    pinned: true,
                    status: Some(ProjectStatus::Active),
                    kind: Some(ProjectKind::Work),
                    ..named("置顶项目")
                })
                .expect("create pinned");
            assert_eq!(pinned.status, ProjectStatus::Active);
            assert_eq!(pinned.kind, ProjectKind::Work);

            let names: Vec<String> = service
                .list()
                .expect("list")
                .into_iter()
                .map(|project| project.name)
                .collect();
            assert_eq!(names, ["置顶项目", "普通项目"]);
        });
    }

    #[test]
    fn update_patches_fields_clears_nullable_and_refreshes_fts() {
        with_service(|service, db, published| {
            let p = service.create(named("旧名称")).expect("create");
            let updated = service
                .update(
                    &p.id,
                    UpdateProjectInput {
                        name: Some("  新名称  ".into()),
                        overview_md: Some("包含核心关键词架构设计".into()),
                        status: Some(ProjectStatus::Active),
                        repo_url: Some("https://github.com/example/atlas".into()),
                        ..Default::default()
                    },
                )
                .expect("update");
            assert_eq!(updated.name, "新名称");
            assert_eq!(updated.status, ProjectStatus::Active);
            assert_eq!(
                updated.repo_url.as_deref(),
                Some("https://github.com/example/atlas")
            );

            // 空串清空可空字段
            let cleared = service
                .update(
                    &p.id,
                    UpdateProjectInput {
                        repo_url: Some("   ".into()),
                        ..Default::default()
                    },
                )
                .expect("clear repo_url");
            assert_eq!(cleared.repo_url, None);
            assert_eq!(cleared.overview_md, "包含核心关键词架构设计");

            let fts_hits: i64 = db
                .with_conn(|conn| {
                    Ok::<_, AppError>(conn.query_row(
                        "SELECT count(*) FROM search_fts WHERE search_fts MATCH '\"架构设计\"'",
                        [],
                        |row| row.get(0),
                    )?)
                })
                .expect("fts");
            assert_eq!(fts_hits, 1);
            assert_eq!(published.lock().unwrap().len(), 3);
        });
    }

    #[test]
    fn interview_material_is_saved_and_rebuilt_into_search() {
        with_service(|service, db, _| {
            let project = service.create(named("Atlas")).expect("project");
            let search = SearchService::new(db.clone());
            let updated = service
                .update(
                    &project.id,
                    UpdateProjectInput {
                        responsibilities_md: Some("responsibilities marker".into()),
                        intro_short_md: Some("shortintro marker".into()),
                        intro_long_md: Some("longintro marker".into()),
                        resume_md: Some("resume marker".into()),
                        ..Default::default()
                    },
                )
                .expect("write materials");
            assert_eq!(service.get(&project.id).expect("detail").project, updated);
            assert_eq!(
                service.list().expect("list"),
                std::slice::from_ref(&updated)
            );
            let cards = service.list_cards(ProjectFilter::default()).expect("cards");
            assert_eq!(cards[0].project, updated);

            for _ in 0..2 {
                for term in ["responsibilities", "shortintro", "longintro", "resume"] {
                    let hits = search.search(term, None).expect("find material");
                    assert_eq!(hits.len(), 1);
                    assert_eq!(hits[0].entity_id, project.id);
                }
                search.rebuild_index().expect("rebuild");
            }

            let revised = service
                .update(
                    &project.id,
                    UpdateProjectInput {
                        resume_md: Some(String::new()),
                        ..Default::default()
                    },
                )
                .expect("clear resume only");
            assert!(revised.resume_md.is_empty());
            assert_eq!(revised.responsibilities_md, updated.responsibilities_md);
            assert_eq!(revised.intro_short_md, updated.intro_short_md);
            assert_eq!(revised.intro_long_md, updated.intro_long_md);
            assert!(search.search("resume", None).expect("cleared").is_empty());
        });
    }

    #[test]
    fn delete_removes_project_child_fts_rows_and_links() {
        with_service(|service, db, _| {
            let p = service.create(named("待删项目")).expect("create");
            db.with_conn(|conn| {
                conn.execute(
                    "INSERT INTO pitfalls (id, project_id, title) VALUES ('f1', ?1, '测试踩坑')",
                    [&p.id],
                )?;
                conn.execute(
                    "INSERT INTO search_docs (entity_type, entity_id, project_id, title, updated_at, body)
                     VALUES ('pitfall', 'f1', ?1, '测试踩坑', '2026-12-26T00:00:00.000Z', '独一无二残留词')",
                    [&p.id],
                )?;
                conn.execute(
                    "INSERT INTO entity_links (source_type, source_id, target_type, target_id, relation_type)
                     VALUES ('pitfall', 'f1', 'project', ?1, 'relates_to')",
                    [&p.id],
                )?;
                Ok::<_, AppError>(())
            })
            .expect("seed child");

            let card = service.get(&p.id).expect("get card");
            assert_eq!(card.pitfall_count, 1);

            service.delete(&p.id).expect("delete");
            assert!(matches!(service.get(&p.id), Err(AppError::NotFound(_))));
            let (fts_left, links_left): (i64, i64) = db
                .with_conn(|conn| {
                    Ok::<_, AppError>((
                        conn.query_row("SELECT count(*) FROM search_docs", [], |r| r.get(0))?,
                        conn.query_row("SELECT count(*) FROM entity_links", [], |r| r.get(0))?,
                    ))
                })
                .expect("counts");
            assert_eq!(fts_left, 0, "项目及其子实体的 FTS 行必须全部清理");
            assert_eq!(links_left, 0, "关联链接必须一并清理");
        });
    }

    #[test]
    fn list_cards_filters_by_status_kind_and_skill() {
        with_service(|service, db, _| {
            let p1 = service
                .create(CreateProjectInput {
                    name: "Rust 项目".into(),
                    status: Some(ProjectStatus::Active),
                    kind: Some(ProjectKind::Work),
                    ..Default::default()
                })
                .expect("p1");
            service
                .create(CreateProjectInput {
                    name: "Go 项目".into(),
                    status: Some(ProjectStatus::Shipped),
                    kind: Some(ProjectKind::Personal),
                    ..Default::default()
                })
                .expect("p2");
            db.with_conn(|conn| {
                conn.execute("INSERT INTO skills (id, name) VALUES ('s1', 'Rust')", [])?;
                conn.execute(
                    "INSERT INTO project_skills (project_id, skill_id, role_note) VALUES (?1, 's1', '后端')",
                    [&p1.id],
                )?;
                Ok::<_, AppError>(())
            })
            .expect("bind skill");

            let cards = service
                .list_cards(ProjectFilter {
                    status: Some(ProjectStatus::Active),
                    skill_id: Some("s1".into()),
                    ..Default::default()
                })
                .expect("filter");
            assert_eq!(cards.len(), 1);
            assert_eq!(cards[0].project.id, p1.id);
            assert_eq!(cards[0].skills[0].role_note, "后端");
        });
    }

    #[test]
    fn an_index_failure_rolls_back_the_project_row() {
        let root = temp_root();
        let (service, db, published) = open(&root);

        rusqlite::Connection::open(root.join("data").join(DB_FILE_NAME))
            .expect("raw connection")
            .execute_batch("DROP TABLE search_fts")
            .expect("drop search_fts");

        let err = service
            .create(named("Atlas"))
            .expect_err("index write must fail");
        assert!(matches!(err, AppError::Db(_)));
        assert!(service.list().expect("list").is_empty());
        assert!(published.lock().unwrap().is_empty());

        drop(service);
        drop(db);
        fs::remove_dir_all(&root).expect("clean up");
    }
}
