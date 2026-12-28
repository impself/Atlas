//! 渐进式踩坑库业务逻辑：CRUD、多对多技能同步、跨项目多维筛选与一键提炼 STAR 草稿。

use std::collections::{HashMap, HashSet};

use rusqlite::{
    Connection, OptionalExtension, Row, Transaction, params, params_from_iter, types::Value,
};
use uuid::Uuid;

use crate::db::DbHandle;
use crate::domain::{
    error::{AppError, AppResult},
    event::{DomainEvent, EventBus},
    harvest::{Harvest, HarvestKind},
    now_utc_rfc3339,
    pitfall::{
        CreatePitfallInput, Pitfall, PitfallFilter, PitfallSeverity, PitfallSkillRef,
        PitfallStatus, UpdatePitfallInput,
    },
};
use crate::services::{
    clean_nullable,
    harvest_service::{insert_harvest_in_tx, link_harvest_source},
    search_indexer::{EntityType, SearchDoc, SearchIndexer},
    unknown_db_value,
};

const SELECT_SQL: &str = "SELECT f.id, f.project_id, p.name AS project_name, f.title, f.status, \
                          f.severity, f.symptom_md, f.investigation_md, f.root_cause_md, \
                          f.solution_md, f.verification_md, f.is_interview_focus, f.reference_url, \
                          f.resolved_at, f.created_at, f.updated_at \
                          FROM pitfalls f LEFT JOIN projects p ON p.id = f.project_id";

pub struct PitfallService {
    db: DbHandle,
    events: EventBus,
}

impl PitfallService {
    pub fn new(db: DbHandle, events: EventBus) -> Self {
        Self { db, events }
    }

    /// 新建踩坑记录（支持仅填标题极速创建 `open` 单）。
    pub fn create(&self, input: CreatePitfallInput) -> AppResult<Pitfall> {
        let title = input.title.trim();
        if title.is_empty() {
            return Err(AppError::Validation("踩坑标题不能为空".into()));
        }
        let status = input.status.unwrap_or(PitfallStatus::Open);
        let now = now_utc_rfc3339();
        let resolved_at = (status == PitfallStatus::Solved).then(|| now.clone());
        let project_id = clean_nullable(input.project_id);
        let id = Uuid::now_v7().to_string();

        let pitfall = self.db.with_conn(|conn| {
            let tx = conn.transaction()?;
            tx.execute(
                "INSERT INTO pitfalls (
                    id, project_id, title, status, severity, symptom_md, investigation_md,
                    root_cause_md, solution_md, verification_md, is_interview_focus,
                    reference_url, resolved_at, created_at, updated_at
                 ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?14)",
                params![
                    id,
                    project_id,
                    title,
                    status.as_str(),
                    input.severity.unwrap_or(PitfallSeverity::Medium).as_str(),
                    input.symptom_md,
                    input.investigation_md,
                    input.root_cause_md,
                    input.solution_md,
                    input.verification_md,
                    input.is_interview_focus,
                    clean_nullable(input.reference_url),
                    resolved_at,
                    now,
                ],
            )?;
            replace_pitfall_skills(&tx, &id, &input.skill_ids)?;
            let loaded = fetch_pitfall(&tx, &id)?;
            index_pitfall(&tx, &loaded)?;
            tx.commit()?;
            Ok::<Pitfall, AppError>(loaded)
        })?;

        self.events.publish(&DomainEvent::PitfallCreated {
            id: pitfall.id.clone(),
        });
        Ok(pitfall)
    }

    pub fn get(&self, id: &str) -> AppResult<Pitfall> {
        self.db.with_conn(|conn| fetch_pitfall(conn, id))
    }

    /// 跨项目/项目内多维筛选（按最近更新倒序）。
    pub fn list(&self, filter: PitfallFilter) -> AppResult<Vec<Pitfall>> {
        self.db.with_conn(|conn| {
            let mut clauses = Vec::new();
            let mut values: Vec<Value> = Vec::new();

            if filter.unassigned_only {
                clauses.push("f.project_id IS NULL".to_owned());
            } else if let Some(pid) = filter.project_id.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
                clauses.push("f.project_id = ?".to_owned());
                values.push(Value::Text(pid.to_owned()));
            }
            if let Some(status) = filter.status {
                clauses.push("f.status = ?".to_owned());
                values.push(Value::Text(status.as_str().to_owned()));
            }
            if let Some(severity) = filter.severity {
                clauses.push("f.severity = ?".to_owned());
                values.push(Value::Text(severity.as_str().to_owned()));
            }
            if let Some(sid) = filter.skill_id.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
                clauses.push(
                    "EXISTS (SELECT 1 FROM pitfall_skills fs WHERE fs.pitfall_id = f.id AND fs.skill_id = ?)"
                        .to_owned(),
                );
                values.push(Value::Text(sid.to_owned()));
            }
            if filter.interview_focus_only {
                clauses.push("f.is_interview_focus = 1".to_owned());
            }

            let where_sql = if clauses.is_empty() {
                String::new()
            } else {
                format!("WHERE {}", clauses.join(" AND "))
            };
            let sql = format!("{SELECT_SQL} {where_sql} ORDER BY f.updated_at DESC, f.id ASC");
            let mut stmt = conn.prepare(&sql)?;
            let mut pitfalls = stmt
                .query_map(params_from_iter(values), row_to_pitfall)?
                .collect::<Result<Vec<_>, _>>()?;
            let mut skills_map = fetch_all_pitfall_skills(conn)?;
            for pitfall in &mut pitfalls {
                pitfall.skills = skills_map.remove(&pitfall.id).unwrap_or_default();
            }
            Ok(pitfalls)
        })
    }

    /// 更新踩坑记录；状态切为 `solved` 自动记录 `resolved_at`，离开 `solved` 则清空。
    pub fn update(&self, id: &str, input: UpdatePitfallInput) -> AppResult<Pitfall> {
        let updated = self.db.with_conn(|conn| {
            let tx = conn.transaction()?;
            let mut pitfall = fetch_pitfall(&tx, id)?;

            if input.project_id.is_some() {
                pitfall.project_id = clean_nullable(input.project_id);
            }
            if let Some(title) = input.title {
                let trimmed = title.trim();
                if trimmed.is_empty() {
                    return Err(AppError::Validation("踩坑标题不能为空".into()));
                }
                pitfall.title = trimmed.to_owned();
            }
            let now = now_utc_rfc3339();
            if let Some(status) = input.status {
                if status == PitfallStatus::Solved && pitfall.status != PitfallStatus::Solved {
                    pitfall.resolved_at = Some(now.clone());
                } else if status != PitfallStatus::Solved {
                    pitfall.resolved_at = None;
                }
                pitfall.status = status;
            }
            if let Some(severity) = input.severity {
                pitfall.severity = severity;
            }
            if let Some(v) = input.symptom_md {
                pitfall.symptom_md = v;
            }
            if let Some(v) = input.investigation_md {
                pitfall.investigation_md = v;
            }
            if let Some(v) = input.root_cause_md {
                pitfall.root_cause_md = v;
            }
            if let Some(v) = input.solution_md {
                pitfall.solution_md = v;
            }
            if let Some(v) = input.verification_md {
                pitfall.verification_md = v;
            }
            if let Some(focus) = input.is_interview_focus {
                pitfall.is_interview_focus = focus;
            }
            if input.reference_url.is_some() {
                pitfall.reference_url = clean_nullable(input.reference_url);
            }
            pitfall.updated_at = now;

            tx.execute(
                "UPDATE pitfalls SET
                    project_id = ?1, title = ?2, status = ?3, severity = ?4,
                    symptom_md = ?5, investigation_md = ?6, root_cause_md = ?7,
                    solution_md = ?8, verification_md = ?9, is_interview_focus = ?10,
                    reference_url = ?11, resolved_at = ?12, updated_at = ?13
                 WHERE id = ?14",
                params![
                    pitfall.project_id,
                    pitfall.title,
                    pitfall.status.as_str(),
                    pitfall.severity.as_str(),
                    pitfall.symptom_md,
                    pitfall.investigation_md,
                    pitfall.root_cause_md,
                    pitfall.solution_md,
                    pitfall.verification_md,
                    pitfall.is_interview_focus,
                    pitfall.reference_url,
                    pitfall.resolved_at,
                    pitfall.updated_at,
                    pitfall.id,
                ],
            )?;
            if let Some(skill_ids) = &input.skill_ids {
                replace_pitfall_skills(&tx, id, skill_ids)?;
            }
            let loaded = fetch_pitfall(&tx, id)?;
            index_pitfall(&tx, &loaded)?;
            tx.commit()?;
            Ok::<Pitfall, AppError>(loaded)
        })?;

        self.events.publish(&DomainEvent::PitfallUpdated {
            id: updated.id.clone(),
        });
        Ok(updated)
    }

    pub fn delete(&self, id: &str) -> AppResult<()> {
        self.db.with_conn(|conn| {
            let tx = conn.transaction()?;
            let _ = fetch_pitfall(&tx, id)?;
            SearchIndexer::delete(&tx, EntityType::Pitfall, id)?;
            tx.execute(
                "DELETE FROM entity_links WHERE
                    (source_type = 'pitfall' AND source_id = ?1)
                    OR (target_type = 'pitfall' AND target_id = ?1)",
                params![id],
            )?;
            tx.execute("DELETE FROM pitfalls WHERE id = ?1", params![id])?;
            tx.commit()?;
            Ok::<(), AppError>(())
        })?;

        self.events
            .publish(&DomainEvent::PitfallDeleted { id: id.to_owned() });
        Ok(())
    }

    /// 从踩坑记录一键提炼生成一条待润色的 STAR 收获草稿（同一写事务落库并同步 FTS）。
    pub fn extract_star_harvest(
        &self,
        pitfall_id: &str,
        target_project_id: Option<String>,
    ) -> AppResult<Harvest> {
        let harvest = self.db.with_conn(|conn| {
            let tx = conn.transaction()?;
            let pitfall = fetch_pitfall(&tx, pitfall_id)?;
            let project_id = clean_nullable(target_project_id)
                .or(pitfall.project_id.clone())
                .ok_or_else(|| {
                    AppError::Validation("该踩坑记录未归属项目，请先选择目标项目".into())
                })?;

            let summary: String = tx
                .query_row(
                    "SELECT summary FROM projects WHERE id = ?1",
                    params![&project_id],
                    |row| row.get(0),
                )
                .optional()?
                .ok_or_else(|| AppError::NotFound(format!("目标项目不存在: {project_id}")))?;

            let situation = if summary.trim().is_empty() {
                format!("排查并解决「{}」相关问题。", pitfall.title)
            } else {
                format!("{summary}\n\n在此过程中遇到「{}」。", pitfall.title)
            };
            let action = [
                (!pitfall.investigation_md.trim().is_empty())
                    .then(|| format!("**排查过程**\n{}", pitfall.investigation_md.trim())),
                (!pitfall.root_cause_md.trim().is_empty())
                    .then(|| format!("**根因定位**\n{}", pitfall.root_cause_md.trim())),
                (!pitfall.solution_md.trim().is_empty())
                    .then(|| format!("**解决方案**\n{}", pitfall.solution_md.trim())),
            ]
            .into_iter()
            .flatten()
            .collect::<Vec<_>>()
            .join("\n\n");

            let evidence = [
                pitfall
                    .reference_url
                    .as_deref()
                    .filter(|s| !s.trim().is_empty())
                    .map(|url| format!("参考锚点：{url}")),
                (!pitfall.verification_md.trim().is_empty())
                    .then(|| format!("**验证结果**\n{}", pitfall.verification_md.trim())),
            ]
            .into_iter()
            .flatten()
            .collect::<Vec<_>>()
            .join("\n\n");

            let now = now_utc_rfc3339();
            let existing_id: Option<String> = tx
                .query_row(
                    "SELECT target_id FROM entity_links
                     WHERE source_type = 'pitfall' AND source_id = ?1
                       AND target_type = 'harvest' AND relation_type = 'derived_from'
                     LIMIT 1",
                    params![&pitfall.id],
                    |row| row.get(0),
                )
                .optional()?;
            if let Some(hid) = existing_id
                && let Ok(existing) =
                    crate::services::harvest_service::fetch_harvest_in_tx(&tx, &hid)
            {
                return Ok::<Harvest, AppError>(existing);
            }
            let draft = Harvest {
                id: Uuid::now_v7().to_string(),
                project_id,
                kind: HarvestKind::Star,
                title: format!("攻克：{}", pitfall.title),
                content_md: String::new(),
                star_situation_md: situation,
                star_task_md: pitfall.symptom_md,
                star_action_md: action,
                // 结果留空由用户依据证据填写，不得自动补写或虚构成果
                star_result_md: String::new(),
                evidence_md: evidence,
                resume_line: String::new(),
                is_interview_focus: pitfall.is_interview_focus,
                sources: Vec::new(),
                created_at: now.clone(),
                updated_at: now,
            };
            insert_harvest_in_tx(&tx, &draft)?;
            link_harvest_source(&tx, "pitfall", &pitfall.id, &draft.id)?;
            tx.commit()?;
            let mut loaded = draft;
            loaded.sources.push(crate::domain::harvest::HarvestSource {
                source_type: "pitfall".to_owned(),
                source_id: pitfall.id,
                title: pitfall.title,
                project_id: pitfall.project_id,
            });
            Ok::<Harvest, AppError>(loaded)
        })?;

        self.events.publish(&DomainEvent::HarvestCreated {
            id: harvest.id.clone(),
        });
        Ok(harvest)
    }
}

pub(crate) fn index_pitfall(tx: &Transaction<'_>, pitfall: &Pitfall) -> AppResult<()> {
    let mut parts: Vec<String> = [
        pitfall.symptom_md.as_str(),
        pitfall.investigation_md.as_str(),
        pitfall.root_cause_md.as_str(),
        pitfall.solution_md.as_str(),
        pitfall.verification_md.as_str(),
        pitfall.reference_url.as_deref().unwrap_or(""),
    ]
    .into_iter()
    .filter(|s| !s.is_empty())
    .map(str::to_owned)
    .collect();

    // 拼入绑定技术的名称与别名，确保 `pg 连接池` 可命中仅通过标签关联 PostgreSQL 的踩坑
    let mut skill_stmt = tx.prepare(
        "SELECT s.name, s.aliases_json
         FROM pitfall_skills fs
         JOIN skills s ON s.id = fs.skill_id
         WHERE fs.pitfall_id = ?1",
    )?;
    let rows = skill_stmt.query_map(params![&pitfall.id], |row| {
        Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
    })?;
    for row in rows {
        let (name, aliases_json) = row?;
        parts.push(name);
        parts.extend(crate::services::skill_service::parse_aliases(&aliases_json));
    }

    let body = parts.join("\n");
    SearchIndexer::upsert(
        tx,
        SearchDoc {
            entity_type: EntityType::Pitfall,
            entity_id: &pitfall.id,
            project_id: pitfall.project_id.as_deref(),
            title: &pitfall.title,
            updated_at: &pitfall.updated_at,
            body: &body,
        },
    )
}

/// 当技能名称或别名更新/合并时，在同一事务内重建所有关联踩坑的 FTS 文档。
pub(crate) fn reindex_pitfalls_for_skill(tx: &Transaction<'_>, skill_id: &str) -> AppResult<()> {
    let mut stmt = tx.prepare(
        "SELECT f.id, f.project_id, p.name AS project_name, f.title, f.status, f.severity,
                f.symptom_md, f.investigation_md, f.root_cause_md, f.solution_md,
                f.verification_md, f.is_interview_focus, f.reference_url, f.resolved_at,
                f.created_at, f.updated_at
         FROM pitfalls f
         LEFT JOIN projects p ON p.id = f.project_id
         JOIN pitfall_skills fs ON fs.pitfall_id = f.id
         WHERE fs.skill_id = ?1",
    )?;
    let pitfalls = stmt
        .query_map(params![skill_id], row_to_pitfall)?
        .collect::<Result<Vec<_>, _>>()?;
    for pitfall in &pitfalls {
        index_pitfall(tx, pitfall)?;
    }
    Ok(())
}

/// 按 ID 在当前事务内重新索引单条踩坑（供技能删除后同步清理旧别名）。
pub(crate) fn reindex_pitfall_by_id(tx: &Transaction<'_>, pitfall_id: &str) -> AppResult<()> {
    let mut stmt = tx.prepare(&format!("{SELECT_SQL} WHERE f.id = ?1"))?;
    if let Some(pitfall) = stmt.query_map(params![pitfall_id], row_to_pitfall)?.next() {
        index_pitfall(tx, &pitfall?)?;
    }
    Ok(())
}

fn replace_pitfall_skills(
    tx: &Transaction<'_>,
    pitfall_id: &str,
    skill_ids: &[String],
) -> AppResult<()> {
    tx.execute(
        "DELETE FROM pitfall_skills WHERE pitfall_id = ?1",
        params![pitfall_id],
    )?;
    let mut seen = HashSet::new();
    for raw in skill_ids {
        let sid = raw.trim();
        if sid.is_empty() || !seen.insert(sid) {
            continue;
        }
        let exists: i64 = tx.query_row(
            "SELECT count(*) FROM skills WHERE id = ?1",
            params![sid],
            |row| row.get(0),
        )?;
        if exists == 0 {
            return Err(AppError::Validation(format!(
                "关联的技能已不存在（{sid}），请刷新标签后重试"
            )));
        }
        tx.execute(
            "INSERT INTO pitfall_skills (pitfall_id, skill_id) VALUES (?1, ?2)",
            params![pitfall_id, sid],
        )?;
    }
    Ok(())
}

fn fetch_pitfall(conn: &Connection, id: &str) -> AppResult<Pitfall> {
    let mut pitfall = conn
        .query_row(
            &format!("{SELECT_SQL} WHERE f.id = ?1"),
            params![id],
            row_to_pitfall,
        )
        .optional()?
        .ok_or_else(|| AppError::NotFound(format!("踩坑记录不存在: {id}")))?;
    pitfall.skills = fetch_single_pitfall_skills(conn, id)?;
    Ok(pitfall)
}

fn fetch_single_pitfall_skills(
    conn: &Connection,
    pitfall_id: &str,
) -> AppResult<Vec<PitfallSkillRef>> {
    let mut stmt = conn.prepare(
        "SELECT s.id, s.name, s.color
         FROM pitfall_skills fs
         JOIN skills s ON s.id = fs.skill_id
         WHERE fs.pitfall_id = ?1
         ORDER BY s.name ASC",
    )?;
    let rows = stmt.query_map(params![pitfall_id], |row| {
        Ok(PitfallSkillRef {
            skill_id: row.get("id")?,
            name: row.get("name")?,
            color: row.get("color")?,
        })
    })?;
    Ok(rows.collect::<Result<Vec<_>, _>>()?)
}

fn fetch_all_pitfall_skills(conn: &Connection) -> AppResult<HashMap<String, Vec<PitfallSkillRef>>> {
    let mut stmt = conn.prepare(
        "SELECT fs.pitfall_id, s.id, s.name, s.color
         FROM pitfall_skills fs
         JOIN skills s ON s.id = fs.skill_id
         ORDER BY s.name ASC",
    )?;
    let mut map: HashMap<String, Vec<PitfallSkillRef>> = HashMap::new();
    let rows = stmt.query_map([], |row| {
        Ok((
            row.get::<_, String>("pitfall_id")?,
            PitfallSkillRef {
                skill_id: row.get("id")?,
                name: row.get("name")?,
                color: row.get("color")?,
            },
        ))
    })?;
    for row in rows {
        let (pitfall_id, skill_ref) = row?;
        map.entry(pitfall_id).or_default().push(skill_ref);
    }
    Ok(map)
}

fn row_to_pitfall(row: &Row<'_>) -> rusqlite::Result<Pitfall> {
    let status: String = row.get("status")?;
    let severity: String = row.get("severity")?;
    Ok(Pitfall {
        id: row.get("id")?,
        project_id: row.get("project_id")?,
        project_name: row.get("project_name")?,
        title: row.get("title")?,
        status: PitfallStatus::from_db(&status)
            .ok_or_else(|| unknown_db_value("踩坑状态", &status))?,
        severity: PitfallSeverity::from_db(&severity)
            .ok_or_else(|| unknown_db_value("踩坑严重度", &severity))?,
        symptom_md: row.get("symptom_md")?,
        investigation_md: row.get("investigation_md")?,
        root_cause_md: row.get("root_cause_md")?,
        solution_md: row.get("solution_md")?,
        verification_md: row.get("verification_md")?,
        is_interview_focus: row.get("is_interview_focus")?,
        reference_url: row.get("reference_url")?,
        resolved_at: row.get("resolved_at")?,
        skills: Vec::new(),
        created_at: row.get("created_at")?,
        updated_at: row.get("updated_at")?,
    })
}

#[cfg(test)]
mod tests {
    use std::{fs, path::PathBuf};

    use super::{CreatePitfallInput, PitfallService};
    use crate::db::DbHandle;
    use crate::domain::{
        error::AppError,
        event::EventBus,
        pitfall::{PitfallFilter, PitfallSeverity, PitfallStatus, UpdatePitfallInput},
    };

    fn with_pitfall_env(run: impl FnOnce(&PitfallService, &DbHandle)) {
        let root: PathBuf =
            std::env::temp_dir().join(format!("atlas-pitfall-{}", uuid::Uuid::new_v4()));
        let db = DbHandle::open(&root.join("data")).expect("open db");
        let service = PitfallService::new(db.clone(), EventBus::new());
        db.with_conn(|conn| {
            conn.execute(
                "INSERT INTO projects (id, name, summary) VALUES ('p1', 'Atlas', '本地资产库')",
                [],
            )?;
            conn.execute("INSERT INTO skills (id, name) VALUES ('s1', 'Rust')", [])?;
            Ok::<_, AppError>(())
        })
        .expect("seed");
        run(&service, &db);
        drop(service);
        drop(db);
        fs::remove_dir_all(&root).expect("clean up");
    }

    #[test]
    fn quick_create_status_resolved_at_and_star_extraction() {
        with_pitfall_env(|service, db| {
            let p = service
                .create(CreatePitfallInput {
                    project_id: Some("p1".into()),
                    title: "WAL 损坏".into(),
                    skill_ids: vec!["s1".into(), "s1".into()],
                    severity: Some(PitfallSeverity::High),
                    symptom_md: "数据库页校验失败".into(),
                    ..Default::default()
                })
                .expect("create");
            assert_eq!(p.status, PitfallStatus::Open);
            assert_eq!(p.resolved_at, None);
            assert_eq!(p.skills.len(), 1);

            let solved = service
                .update(
                    &p.id,
                    UpdatePitfallInput {
                        status: Some(PitfallStatus::Solved),
                        root_cause_md: Some("未清理旧 -wal/-shm".into()),
                        solution_md: Some("关闭连接池后清理并原子改名".into()),
                        ..Default::default()
                    },
                )
                .expect("solve");
            assert!(solved.resolved_at.is_some());

            let reopened = service
                .update(
                    &p.id,
                    UpdatePitfallInput {
                        status: Some(PitfallStatus::Open),
                        ..Default::default()
                    },
                )
                .expect("reopen");
            assert_eq!(reopened.resolved_at, None);

            let filtered = service
                .list(PitfallFilter {
                    skill_id: Some("s1".into()),
                    severity: Some(PitfallSeverity::High),
                    ..Default::default()
                })
                .expect("filter");
            assert_eq!(filtered.len(), 1);

            let star = service
                .extract_star_harvest(&p.id, None)
                .expect("extract star");
            assert_eq!(star.project_id, "p1");
            assert!(star.star_situation_md.contains("本地资产库"));
            assert!(star.star_action_md.contains("未清理旧 -wal/-shm"));
            assert_eq!(star.star_result_md, "", "结果必须留空由用户依据证据填写");
            assert_eq!(star.sources.len(), 1);
            assert_eq!(star.sources[0].source_type, "pitfall");
            assert_eq!(star.sources[0].source_id, p.id);

            // 删除来源踩坑后，亮点正文保留且失效来源自动移除
            service.delete(&p.id).expect("delete source");
            let harvests = crate::services::harvest_service::HarvestService::new(
                db.clone(),
                crate::domain::event::EventBus::new(),
            );
            let surviving = harvests.get(&star.id).expect("harvest survives");
            assert!(surviving.star_action_md.contains("未清理旧 -wal/-shm"));
            assert!(surviving.sources.is_empty(), "失效来源应自动移除");
        });
    }

    #[test]
    fn unassigned_pitfall_requires_target_project_to_extract_star() {
        with_pitfall_env(|service, _| {
            let p = service
                .create(CreatePitfallInput {
                    title: "独立排错".into(),
                    ..Default::default()
                })
                .expect("create");
            assert!(matches!(
                service.extract_star_harvest(&p.id, None),
                Err(AppError::Validation(_))
            ));
            let star = service
                .extract_star_harvest(&p.id, Some("p1".into()))
                .expect("with target");
            assert_eq!(star.project_id, "p1");

            // 幂等去重与缺失技能友好报错
            let star_again = service
                .extract_star_harvest(&p.id, Some("p1".into()))
                .expect("repeat extract");
            assert_eq!(star_again.id, star.id);
            assert!(matches!(
                service.update(
                    &p.id,
                    UpdatePitfallInput {
                        skill_ids: Some(vec!["deleted-skill-id".into()]),
                        ..Default::default()
                    },
                ),
                Err(AppError::Validation(_))
            ));
        });
    }
}
