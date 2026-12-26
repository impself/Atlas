//! 项目业务逻辑。
//!
//! 写操作遵循固定三段式：在一个事务里写业务行并同步全文索引 → 提交 → 派发领域事件。
//! 事件在提交之后才派发，订阅者永远不会看到一次最终被回滚的写入。

use rusqlite::{Row, params};
use uuid::Uuid;

use crate::db::Db;
use crate::domain::{
    error::{AppError, AppResult},
    event::{DomainEvent, EventBus},
    now_utc_rfc3339,
    project::{CreateProjectInput, Project, ProjectKind, ProjectStatus},
};
use crate::services::search_indexer::{EntityType, SearchDoc, SearchIndexer};

/// 列表与详情共用的列清单。
const COLUMNS: &str = "id, name, summary, overview_md, status, kind, pinned, start_date, end_date, \
                       repo_url, local_repo_path, demo_url, created_at, updated_at";

pub struct ProjectService {
    db: Db,
    events: EventBus,
}

impl ProjectService {
    pub fn new(db: Db, events: EventBus) -> Self {
        Self { db, events }
    }

    /// 新建项目。名称前后空白会被去掉，空名称视为校验失败。
    pub fn create(&self, input: CreateProjectInput) -> AppResult<Project> {
        let name = input.name.trim();
        if name.is_empty() {
            return Err(AppError::Validation("项目名称不能为空".into()));
        }
        let now = now_utc_rfc3339();
        let project = Project {
            // UUIDv7：前缀是时间戳，按主键顺序即近似按创建时间顺序
            id: Uuid::now_v7().to_string(),
            name: name.to_owned(),
            summary: input.summary.trim().to_owned(),
            overview_md: String::new(),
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

        let mut conn = self.db.conn()?;
        // 业务行与全文索引在同一个事务里写入，任何一步失败都整体回滚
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
        SearchIndexer::upsert(
            &tx,
            SearchDoc {
                entity_type: EntityType::Project,
                entity_id: &project.id,
                project_id: Some(&project.id),
                title: &project.name,
                body: &project.summary,
            },
        )?;
        tx.commit()?;

        self.events.publish(&DomainEvent::ProjectCreated {
            id: project.id.clone(),
        });
        Ok(project)
    }

    /// 全部项目：置顶的在前，其余按最近更新倒序。
    pub fn list(&self) -> AppResult<Vec<Project>> {
        let conn = self.db.conn()?;
        let mut stmt = conn.prepare(&format!(
            "SELECT {COLUMNS} FROM projects ORDER BY pinned DESC, updated_at DESC"
        ))?;
        let rows = stmt.query_map([], row_to_project)?;
        Ok(rows.collect::<Result<Vec<_>, _>>()?)
    }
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
        status: ProjectStatus::from_db(&status)
            .ok_or_else(|| unknown_value("项目状态", &status))?,
        kind: ProjectKind::from_db(&kind).ok_or_else(|| unknown_value("项目定位", &kind))?,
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

/// 数据库里出现了 Rust 枚举不认识的值（只可能来自外部改库），报错而不是猜一个默认值。
fn unknown_value(field: &str, value: &str) -> rusqlite::Error {
    rusqlite::Error::FromSqlConversionFailure(
        0,
        rusqlite::types::Type::Text,
        format!("数据库中存在未知的{field}: {value}").into(),
    )
}

#[cfg(test)]
mod tests {
    use std::{
        fs,
        path::{Path, PathBuf},
        sync::{Arc, Mutex},
    };

    use super::{CreateProjectInput, ProjectService};
    use crate::db::{DB_FILE_NAME, Db};
    use crate::domain::{
        error::AppError,
        event::{DomainEvent, EventBus},
        project::{ProjectKind, ProjectStatus},
    };

    type Published = Arc<Mutex<Vec<DomainEvent>>>;

    fn temp_root() -> PathBuf {
        std::env::temp_dir().join(format!("atlas-project-{}", uuid::Uuid::new_v4()))
    }

    /// 在临时目录里打开数据库并组装 service，同时记录它派发的全部事件。
    fn open(root: &Path) -> (ProjectService, Published) {
        let db = Db::open(&root.join("data")).expect("open db");
        let events = EventBus::new();
        let published = Arc::new(Mutex::new(Vec::new()));
        let sink = Arc::clone(&published);
        events.subscribe(move |event| sink.lock().unwrap().push(event.clone()));
        (ProjectService::new(db, events), published)
    }

    fn with_service(run: impl FnOnce(&ProjectService, &Published)) {
        let root = temp_root();
        let (service, published) = open(&root);
        run(&service, &published);

        // service 持有连接池，必须先 drop 才能删除临时目录
        drop(service);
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
        let (service, published) = open(&root);

        let project = service
            .create(CreateProjectInput {
                name: "  Atlas  ".into(),
                summary: " 本地资产管理 ".into(),
                ..Default::default()
            })
            .expect("create project");
        assert_eq!(project.name, "Atlas", "名称前后空白应被去掉");
        assert_eq!(project.summary, "本地资产管理");
        assert_eq!(project.status, ProjectStatus::Idea, "未指定时取默认值");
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

        // 另开一个只读连接确认全文索引已随事务提交
        let reader =
            rusqlite::Connection::open(root.join("data").join(DB_FILE_NAME)).expect("reader");
        let indexed: i64 = reader
            .query_row(
                "SELECT count(*) FROM search_fts WHERE search_fts MATCH '\"Atlas\"'",
                [],
                |row| row.get(0),
            )
            .expect("query fts");
        assert_eq!(indexed, 1);
        // reader 也占用着数据库文件，清理临时目录前必须一并关闭
        drop(reader);

        assert_eq!(
            *published.lock().unwrap(),
            [DomainEvent::ProjectCreated { id: project.id }]
        );

        drop(service);
        fs::remove_dir_all(&root).expect("clean up");
    }

    #[test]
    fn create_rejects_a_blank_name_without_touching_storage() {
        with_service(|service, published| {
            let err = service.create(named("   ")).expect_err("blank name");
            assert!(matches!(err, AppError::Validation(message) if message.contains("名称")));
            assert!(service.list().expect("list").is_empty(), "不得留下任何行");
            assert!(published.lock().unwrap().is_empty(), "失败时不得派发事件");
        });
    }

    #[test]
    fn list_puts_pinned_projects_first() {
        with_service(|service, _| {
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
    fn an_index_failure_rolls_back_the_project_row() {
        let root = temp_root();
        let (service, published) = open(&root);

        // 破坏全文索引表，迫使事务里的索引写入失败
        rusqlite::Connection::open(root.join("data").join(DB_FILE_NAME))
            .expect("raw connection")
            .execute_batch("DROP TABLE search_fts")
            .expect("drop search_fts");

        let err = service
            .create(named("Atlas"))
            .expect_err("index write must fail");
        assert!(matches!(err, AppError::Db(_)), "got: {err:?}");
        assert!(
            service.list().expect("list").is_empty(),
            "业务行必须随事务一起回滚"
        );
        assert!(published.lock().unwrap().is_empty(), "回滚后不得派发事件");

        drop(service);
        fs::remove_dir_all(&root).expect("clean up");
    }
}
