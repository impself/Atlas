//! 分级热备与安全恢复。
//!
//! `daily` 每天一份，保留最近 14 份；`pre-migration` 只在升级旧库前生成，保留最近 5 份；`manual` 独立保存。
//! 快照一律通过 SQLite 的在线备份接口生成，对正在使用的 WAL 数据库也能得到一致的副本。

use std::{
    fs,
    path::{Path, PathBuf},
    time::Duration,
};

use chrono::Utc;
use rusqlite::{Connection, OpenFlags, backup::Backup};

use super::DbError;

/// 备份槽位。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Slot {
    /// 启动时的当日热备。
    Daily,
    /// 升级旧库前的强备。
    PreMigration,
    /// 用户主动创建的快照。
    Manual,
}

impl Slot {
    pub const ALL: [Self; 3] = [Self::Manual, Self::Daily, Self::PreMigration];

    /// 槽位对应的目录名。
    pub fn dir_name(self) -> &'static str {
        match self {
            Self::Daily => "daily",
            Self::PreMigration => "pre-migration",
            Self::Manual => "manual",
        }
    }

    /// 文件名含定宽时间戳，按名字排序即按时间排序，因此「保留最近 N 份」等价于「保留名字最大的 N 个」。
    const fn keep(self) -> Option<usize> {
        match self {
            Self::Daily => Some(14),
            Self::PreMigration => Some(5),
            Self::Manual => None,
        }
    }
}

/// 管理数据目录下 `backups/` 里的分级快照。
#[derive(Clone)]
pub struct Backups {
    root: PathBuf,
}

impl Backups {
    pub fn new(data_dir: &Path) -> Self {
        Self {
            root: data_dir.join("backups"),
        }
    }

    fn slot_dir(&self, slot: Slot) -> PathBuf {
        self.root.join(slot.dir_name())
    }

    /// 当日热备：当天已有快照则跳过并返回 `None`。
    pub fn daily(&self, live_db: &Path) -> Result<Option<PathBuf>, DbError> {
        let target = self
            .slot_dir(Slot::Daily)
            .join(snapshot_name(live_db, "%Y%m%d"));
        if target.exists() {
            return Ok(None);
        }
        snapshot(live_db, &target)?;
        self.prune(Slot::Daily)?;
        Ok(Some(target))
    }

    /// 迁移前强备，文件名精确到秒。
    pub fn pre_migration(&self, live_db: &Path) -> Result<PathBuf, DbError> {
        let target = self
            .slot_dir(Slot::PreMigration)
            .join(snapshot_name(live_db, "%Y%m%d-%H%M%S"));
        snapshot(live_db, &target)?;
        self.prune(Slot::PreMigration)?;
        Ok(target)
    }

    pub fn manual(&self, live_db: &Path) -> Result<PathBuf, DbError> {
        let target = self
            .slot_dir(Slot::Manual)
            .join(snapshot_name(live_db, "%Y%m%d-%H%M%S%.9f"));
        snapshot(live_db, &target)?;
        Ok(target)
    }

    /// 列出某槽位现有的快照，新的在前。
    pub fn list(&self, slot: Slot) -> Result<Vec<PathBuf>, DbError> {
        let dir = self.slot_dir(slot);
        let entries = match fs::read_dir(&dir) {
            // 还没做过备份是正常情况
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
            other => other?,
        };
        let mut files = Vec::new();
        // 逐项传播错误，不跳过读不到的目录项
        for entry in entries {
            files.push(entry?.path());
        }
        files.retain(|path| path.extension().is_some_and(|ext| ext == "db"));
        files.sort();
        files.reverse();
        Ok(files)
    }

    /// 只保留某槽位最近 `Slot::keep` 份快照。
    pub fn prune(&self, slot: Slot) -> Result<(), DbError> {
        let Some(keep) = slot.keep() else {
            return Ok(());
        };
        for stale in self.list(slot)?.into_iter().skip(keep) {
            fs::remove_file(stale)?;
        }
        Ok(())
    }

    /// 用快照安全替换主库（AGENTS.md 4.1 的 WAL 安全恢复流程）。
    ///
    /// 调用方必须先关闭连接池：本函数拿不到池，只能由调用顺序保证。
    /// 改名前先把旧 `-wal` / `-shm` 重命名为 `.wal.old` / `.shm.old`；若主库改名失败，
    /// 立即把旧日志改回原名，只有新库就位后才删除旧日志，防止失败时丢失未 checkpoint 提交。
    pub fn restore(&self, snapshot_path: &Path, live_db: &Path) -> Result<(), DbError> {
        verify_atlas_db_file(snapshot_path)?;

        // 先拷到同目录的临时文件，再改名覆盖：同目录内的 rename 在各平台上都是原子的
        let staging = append_suffix(live_db, ".restoring");
        fs::copy(snapshot_path, &staging)?;

        let wal = append_suffix(live_db, "-wal");
        let shm = append_suffix(live_db, "-shm");
        let wal_old = append_suffix(live_db, ".wal.old");
        let shm_old = append_suffix(live_db, ".shm.old");
        let _ = fs::remove_file(&wal_old);
        let _ = fs::remove_file(&shm_old);

        let moved_wal = if wal.exists() {
            fs::rename(&wal, &wal_old)?;
            true
        } else {
            false
        };
        let moved_shm = if shm.exists() {
            if let Err(err) = fs::rename(&shm, &shm_old) {
                if moved_wal {
                    let _ = fs::rename(&wal_old, &wal);
                }
                let _ = fs::remove_file(&staging);
                return Err(err.into());
            }
            true
        } else {
            false
        };

        if let Err(err) = fs::rename(&staging, live_db) {
            if moved_wal {
                let _ = fs::rename(&wal_old, &wal);
            }
            if moved_shm {
                let _ = fs::rename(&shm_old, &shm);
            }
            let _ = fs::remove_file(&staging);
            return Err(err.into());
        }
        if moved_wal {
            let _ = fs::remove_file(&wal_old);
        }
        if moved_shm {
            let _ = fs::remove_file(&shm_old);
        }
        Ok(())
    }
}

/// 在路径末尾原样拼接后缀（如 `.restoring`、`-wal`、`-shm`），不依赖原扩展名格式。
fn append_suffix(path: &Path, suffix: &str) -> PathBuf {
    let mut name = path.as_os_str().to_os_string();
    name.push(suffix);
    PathBuf::from(name)
}

/// `<主库名>-<按 format 格式化的 UTC 时间>.db`
fn snapshot_name(live_db: &Path, format: &str) -> String {
    let stem = live_db
        .file_stem()
        .and_then(|stem| stem.to_str())
        .unwrap_or("atlas");
    format!("{stem}-{}.db", Utc::now().format(format))
}

/// 打开一个必须已存在的 SQLite 文件（不带 `SQLITE_OPEN_CREATE`）。
///
/// `Connection::open` 默认带 `CREATE`：若误传不存在的路径，会凭空新建空库并让
/// `PRAGMA integrity_check` 返回 `"ok"`，后续恢复流程就会用空库覆盖主库。
/// 仍保留读写标志，避免以只读方式打开缺少 `-shm` 的 WAL 库出现不确定行为。
pub(crate) fn open_existing(path: &Path) -> Result<Connection, DbError> {
    if !path.is_file() {
        return Err(std::io::Error::new(
            std::io::ErrorKind::NotFound,
            format!("数据库文件不存在或不是普通文件: {}", path.display()),
        )
        .into());
    }
    let flags = OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_NO_MUTEX;
    Ok(Connection::open_with_flags(path, flags)?)
}

/// 用 SQLite 在线备份接口把 `live_db` 原子复制为 `target`（目标已存在则覆盖）。
///
/// 先写入同目录 `.tmp` 再改名，避免备份途中进程退出留下损坏的半成品文件，
/// 否则后续 `daily` 只检查文件是否存在时会永远跳过备份。
fn snapshot(live_db: &Path, target: &Path) -> Result<(), DbError> {
    if let Some(parent) = target.parent() {
        fs::create_dir_all(parent)?;
    }
    let staging = append_suffix(target, ".tmp");
    let result = (|| -> Result<(), DbError> {
        let source = open_existing(live_db)?;
        let mut destination = Connection::open(&staging)?;
        let backup = Backup::new(&source, &mut destination)?;
        backup.run_to_completion(256, Duration::from_millis(5), None)?;
        // Windows 上改名覆盖前必须先关闭全部连接句柄
        drop(backup);
        drop(destination);
        drop(source);
        fs::rename(&staging, target)?;
        Ok(())
    })();
    if result.is_err() {
        let _ = fs::remove_file(&staging);
    }
    result
}

const REQUIRED_TABLE_COLUMNS: &[(&str, &[&str])] = &[
    (
        "projects",
        &[
            "id",
            "name",
            "summary",
            "overview_md",
            "responsibilities_md",
            "intro_short_md",
            "intro_long_md",
            "resume_md",
            "architecture_md",
            "local_repo_path",
            "status",
            "pinned",
            "created_at",
            "updated_at",
        ],
    ),
    ("skills", &["id", "name", "aliases_json", "category"]),
    ("project_skills", &["project_id", "skill_id", "role_note"]),
    (
        "entity_links",
        &["source_type", "source_id", "target_type", "target_id"],
    ),
    (
        "pitfalls",
        &[
            "id",
            "project_id",
            "title",
            "status",
            "symptom_md",
            "investigation_md",
            "root_cause_md",
            "solution_md",
            "verification_md",
            "is_interview_focus",
        ],
    ),
    ("pitfall_skills", &["pitfall_id", "skill_id"]),
    (
        "decisions",
        &["id", "project_id", "title", "decided_on", "status"],
    ),
    (
        "harvests",
        &[
            "id",
            "project_id",
            "kind",
            "title",
            "evidence_md",
            "resume_line",
            "is_interview_focus",
        ],
    ),
    (
        "interview_questions",
        &["id", "project_id", "question", "category", "mastery_status"],
    ),
    ("kb_folders", &["id", "parent_id", "name", "sort_order"]),
    (
        "kb_notes",
        &["id", "folder_id", "title", "content_md", "is_favorite"],
    ),
    ("kb_note_skills", &["note_id", "skill_id"]),
    ("prompt_categories", &["id", "parent_id", "name"]),
    ("prompts", &["id", "category_id", "title", "content"]),
    (
        "search_docs",
        &[
            "id",
            "entity_type",
            "entity_id",
            "project_id",
            "title",
            "updated_at",
            "body",
        ],
    ),
    (
        "articles",
        &[
            "id",
            "title",
            "author",
            "source_url",
            "source_domain",
            "content_hash",
            "markdown",
            "image_count",
            "created_at",
        ],
    ),
    (
        "article_blocks",
        &["article_id", "block_id", "seq", "kind", "text"],
    ),
    (
        "article_images",
        &["article_id", "image_id", "mime", "rel_path"],
    ),
    (
        "article_reading_states",
        &["article_id", "favorited_at", "status", "updated_at"],
    ),
    (
        "reading_preferences",
        &[
            "id",
            "project",
            "goal",
            "focus",
            "knowledge",
            "display_name",
            "background",
            "interests_json",
            "depth",
            "max_import_concurrency",
            "max_analysis_concurrency",
            "request_timeout_secs",
            "max_article_chars",
            "max_images",
            "max_chat_input_chars",
            "max_chat_output_tokens",
            "updated_at",
        ],
    ),
    (
        "reading_feedback",
        &["article_id", "rating", "note", "updated_at"],
    ),
    (
        "article_analyses",
        &[
            "id",
            "article_id",
            "content_hash",
            "mode",
            "reading_verdict",
            "reason",
            "markdown",
            "evidence_json",
            "assessment_json",
            "classification_json",
            "reading_context_json",
            "model_name",
            "image_count",
            "created_at",
        ],
    ),
    (
        "article_classifications",
        &[
            "article_id",
            "category",
            "tags_json",
            "manual",
            "updated_at",
        ],
    ),
    ("article_tags", &["article_id", "tag"]),
    ("tag_aliases", &["alias", "canonical", "created_at"]),
    ("tag_relations", &["tag", "parent", "created_at"]),
    (
        "tag_merge_suggestions",
        &["alias", "canonical", "reason", "created_at"],
    ),
    (
        "article_chat_turns",
        &[
            "id",
            "article_id",
            "content_hash",
            "question",
            "selection_block_id",
            "selection_quote",
            "analysis_id",
            "markdown",
            "references_json",
            "context_usage_json",
            "model_name",
            "created_at",
        ],
    ),
    (
        "article_chat_memories",
        &[
            "id",
            "article_id",
            "content_hash",
            "source_turn_id",
            "kind",
            "content",
            "created_at",
            "updated_at",
        ],
    ),
    (
        "research_reports",
        &[
            "id",
            "kind",
            "question",
            "keywords_json",
            "total_matches",
            "source_count",
            "article_ids_json",
            "markdown",
            "references_json",
            "reading_context_json",
            "model_name",
            "created_at",
        ],
    ),
    (
        "practice_runs",
        &[
            "id",
            "note_id",
            "source_article_id",
            "title",
            "status",
            "confirmed",
            "revision",
            "updated_at",
        ],
    ),
    (
        "reading_topics",
        &[
            "id",
            "title",
            "goal",
            "description",
            "archived",
            "revision",
            "updated_at",
        ],
    ),
    ("topic_articles", &["topic_id", "article_id"]),
    ("topic_notes", &["topic_id", "note_id"]),
    (
        "topic_reports",
        &[
            "id",
            "topic_id",
            "kind",
            "article_id",
            "markdown",
            "created_at",
        ],
    ),
    (
        "reader_insights",
        &[
            "id",
            "markdown",
            "interests_json",
            "input_snapshot_json",
            "created_at",
        ],
    ),
    (
        "insightlens_id_map",
        &[
            "entity_kind",
            "source_id",
            "target_id",
            "source_hash",
            "created_at",
        ],
    ),
    (
        "project_resume_variants",
        &[
            "id",
            "project_id",
            "label",
            "target_role",
            "jd_text",
            "focus_angle",
            "content_md",
            "match_summary_json",
            "is_active",
            "created_at",
            "updated_at",
        ],
    ),
    (
        "job_applications",
        &[
            "id",
            "company",
            "role_title",
            "city",
            "channel",
            "job_url",
            "resume_note",
            "status",
            "applied_on",
            "jd_md",
            "notes_md",
            "created_at",
            "updated_at",
        ],
    ),
    (
        "job_application_projects",
        &[
            "application_id",
            "project_id",
            "variant_id",
            "sort_order",
            "created_at",
        ],
    ),
    (
        "job_interview_rounds",
        &[
            "id",
            "application_id",
            "round_name",
            "scheduled_at",
            "result",
            "summary",
            "note_id",
            "sort_order",
            "created_at",
            "updated_at",
        ],
    ),
    ("search_fts", &["title", "body"]),
    ("search_grams", &["gt", "gb"]),
];

fn verify_schema_contract(conn: &Connection) -> Result<(), DbError> {
    for (table, columns) in REQUIRED_TABLE_COLUMNS {
        let mut stmt = conn.prepare(&format!("PRAGMA table_info('{table}')"))?;
        let actual: std::collections::HashSet<String> = stmt
            .query_map([], |row| row.get::<_, String>(1))?
            .collect::<Result<_, _>>()?;
        if actual.is_empty() {
            return Err(DbError::CorruptSnapshot(format!(
                "缺少必需的 Atlas 数据表: {table}"
            )));
        }
        for col in *columns {
            if !actual.contains(*col) {
                return Err(DbError::CorruptSnapshot(format!(
                    "数据表 {table} 缺少必需字段: {col}"
                )));
            }
        }
    }
    Ok(())
}

/// 确认快照/归档数据库是一个已存在、完好且结构与当前 Atlas 兼容的 SQLite 文件。
///
/// - 拒绝 `user_version == 0`（非 Atlas 迁移库）与 `user_version > LATEST_VERSION`（高版本不兼容库）；
/// - 旧版本（`1..LATEST_VERSION`）先拷贝到临时文件试跑迁移，确保替换后主库启动不会失败；
/// - 校验全部核心表与关键字段集合，防止恰好同名 `projects` 表的外来库覆盖主库。
pub fn verify_atlas_db_file(snapshot_path: &Path) -> Result<(), DbError> {
    let conn = open_existing(snapshot_path)?;
    let verdict: String = conn.query_row("PRAGMA integrity_check", [], |row| row.get(0))?;
    if verdict != "ok" {
        return Err(DbError::CorruptSnapshot(verdict));
    }
    let user_version: i64 = conn.query_row("PRAGMA user_version", [], |row| row.get(0))?;
    if user_version <= 0 {
        return Err(DbError::CorruptSnapshot(
            "不是有效的 Atlas 数据库（缺少迁移版本标记）".into(),
        ));
    }
    let version = usize::try_from(user_version)
        .map_err(|_| DbError::CorruptSnapshot("数据库版本号异常".into()))?;
    if version > super::migrations::LATEST_VERSION {
        return Err(DbError::UnsupportedVersion {
            actual: version,
            supported: super::migrations::LATEST_VERSION,
        });
    }
    if version == super::migrations::LATEST_VERSION {
        return verify_schema_contract(&conn);
    }

    // 低版本快照：复制至临时文件试跑迁移，确认升级无误且表结构满足契约
    let scratch = std::env::temp_dir().join(format!("atlas-verify-{}.db", uuid::Uuid::new_v4()));
    let _ = fs::remove_file(&scratch);
    fs::copy(snapshot_path, &scratch)?;
    let check_result = (|| -> Result<(), DbError> {
        let mut scratch_conn = open_existing(&scratch)?;
        super::migrations::all().to_latest(&mut scratch_conn)?;
        verify_schema_contract(&scratch_conn)
    })();
    let _ = fs::remove_file(&scratch);
    check_result
}

#[cfg(test)]
mod tests {
    use std::{
        fs,
        path::{Path, PathBuf},
    };

    use super::{Backups, Slot};
    use crate::db::{DB_FILE_NAME, Db, DbError};

    fn temp_root() -> PathBuf {
        std::env::temp_dir().join(format!("atlas-backup-{}", uuid::Uuid::new_v4()))
    }

    fn project_names(db: &Db) -> Vec<String> {
        let conn = db.conn().expect("conn");
        let mut stmt = conn
            .prepare("SELECT name FROM projects ORDER BY name")
            .expect("prepare");
        let rows = stmt.query_map([], |row| row.get(0)).expect("query");
        rows.map(|row| row.expect("row")).collect()
    }

    fn write(dir: &Path, file_name: &str) {
        fs::write(dir.join(file_name), b"fake snapshot").expect("write fake snapshot");
    }

    #[test]
    fn startup_makes_one_daily_snapshot_and_none_premigration_for_a_fresh_database() {
        let root = temp_root();
        let data_dir = root.join("data");

        let db = Db::open(&data_dir).expect("open db");
        let backups = db.backups();
        assert_eq!(backups.list(Slot::Daily).expect("daily").len(), 1);
        assert!(backups.list(Slot::PreMigration).expect("pre").is_empty());
        assert_eq!(
            backups.daily(db.path()).expect("daily"),
            None,
            "当天再次调用应跳过"
        );
        assert!(db.startup_warnings().is_empty());
        drop(db);

        fs::remove_dir_all(&root).expect("clean up");
    }

    #[test]
    fn each_slot_keeps_only_its_own_quota_with_the_newest_first() {
        let root = temp_root();
        let backups = Backups::new(&root);
        let daily = root.join("backups").join(Slot::Daily.dir_name());
        let pre = root.join("backups").join(Slot::PreMigration.dir_name());
        fs::create_dir_all(&daily).expect("daily dir");
        fs::create_dir_all(&pre).expect("pre dir");
        for day in 1..=20 {
            write(&daily, &format!("atlas-202601{day:02}.db"));
        }
        for second in 1..=7 {
            write(&pre, &format!("atlas-20260101-0000{second:02}.db"));
        }
        // 不应被当作快照的文件
        write(&daily, "atlas-20260101.db.restoring");

        backups.prune(Slot::Daily).expect("prune daily");
        backups.prune(Slot::PreMigration).expect("prune pre");

        let daily = backups.list(Slot::Daily).expect("daily");
        assert_eq!(daily.len(), 14);
        assert_eq!(
            daily[0].file_name().and_then(|n| n.to_str()),
            Some("atlas-20260120.db")
        );
        assert_eq!(
            daily[13].file_name().and_then(|n| n.to_str()),
            Some("atlas-20260107.db")
        );
        let pre = backups.list(Slot::PreMigration).expect("pre");
        assert_eq!(pre.len(), 5);
        assert_eq!(
            pre[0].file_name().and_then(|n| n.to_str()),
            Some("atlas-20260101-000007.db")
        );

        fs::remove_dir_all(&root).expect("clean up");
    }

    #[test]
    fn premigration_snapshot_is_taken_only_when_an_older_schema_needs_upgrading() {
        let root = temp_root();
        let data_dir = root.join("data");
        fs::create_dir_all(&data_dir).expect("data dir");

        // 用一个停在版本 1 的库模拟老用户
        let mut old = rusqlite::Connection::open(data_dir.join(DB_FILE_NAME)).expect("open old db");
        crate::db::migrations::all()
            .to_version(&mut old, 1)
            .expect("downgrade to v1");
        drop(old);

        let db = Db::open(&data_dir).expect("upgrade db");
        assert_eq!(
            db.backups().list(Slot::PreMigration).expect("pre").len(),
            1,
            "升级前应留强备"
        );
        drop(db);

        // 已是最新版本时重启：不得再占用强备配额
        let db = Db::open(&data_dir).expect("reopen db");
        assert_eq!(db.backups().list(Slot::PreMigration).expect("pre").len(), 1);
        drop(db);

        fs::remove_dir_all(&root).expect("clean up");
    }

    #[test]
    fn restore_replaces_the_live_database_and_clears_wal_leftovers() {
        let root = temp_root();
        let data_dir = root.join("data");
        let live_db = data_dir.join(DB_FILE_NAME);
        let backups = Backups::new(&data_dir);

        let db = Db::open(&data_dir).expect("open db");
        db.conn()
            .expect("conn")
            .execute(
                "INSERT INTO projects (id, name) VALUES ('p1', '快照时的项目')",
                [],
            )
            .expect("insert p1");
        let snapshot = backups.pre_migration(&live_db).expect("snapshot");
        db.conn()
            .expect("conn")
            .execute(
                "INSERT INTO projects (id, name) VALUES ('p2', '快照之后新增')",
                [],
            )
            .expect("insert p2");
        assert_eq!(project_names(&db).len(), 2);

        // 关闭连接池后模拟异常退出留下的 WAL 残留
        drop(db);
        write(&data_dir, "atlas.db-wal");
        write(&data_dir, "atlas.db-shm");

        backups.restore(&snapshot, &live_db).expect("restore");
        assert!(!data_dir.join("atlas.db-wal").exists());
        assert!(!data_dir.join("atlas.db-shm").exists());
        assert!(!data_dir.join("atlas.db.restoring").exists());

        let db = Db::open(&data_dir).expect("reopen after restore");
        assert_eq!(project_names(&db), ["快照时的项目"], "应回到快照时的状态");
        drop(db);

        fs::remove_dir_all(&root).expect("clean up");
    }

    #[test]
    fn restore_rejects_a_corrupted_snapshot_and_leaves_the_live_database_alone() {
        let root = temp_root();
        let data_dir = root.join("data");
        let live_db = data_dir.join(DB_FILE_NAME);
        let backups = Backups::new(&data_dir);

        let db = Db::open(&data_dir).expect("open db");
        db.conn()
            .expect("conn")
            .execute(
                "INSERT INTO projects (id, name) VALUES ('p1', '不能丢')",
                [],
            )
            .expect("insert p1");
        drop(db);

        let garbage = root.join("garbage.db");
        fs::write(&garbage, b"this is not a sqlite file at all").expect("write garbage");
        assert!(matches!(
            backups.restore(&garbage, &live_db),
            Err(DbError::Sqlite(_))
        ));

        let db = Db::open(&data_dir).expect("reopen db");
        assert_eq!(project_names(&db), ["不能丢"], "恢复失败时主库必须原样保留");
        drop(db);

        fs::remove_dir_all(&root).expect("clean up");
    }

    #[test]
    fn restore_rejects_a_missing_snapshot_without_creating_one_or_touching_live_db() {
        let root = temp_root();
        let data_dir = root.join("data");
        let live_db = data_dir.join(DB_FILE_NAME);
        let backups = Backups::new(&data_dir);

        let db = Db::open(&data_dir).expect("open db");
        db.conn()
            .expect("conn")
            .execute(
                "INSERT INTO projects (id, name) VALUES ('p1', '不能丢')",
                [],
            )
            .expect("insert p1");
        drop(db);

        let missing = root.join("missing.db");
        assert!(matches!(
            backups.restore(&missing, &live_db),
            Err(DbError::Io(err)) if err.kind() == std::io::ErrorKind::NotFound
        ));
        assert!(!missing.exists(), "不得凭空创建不存在的快照文件");
        assert!(!data_dir.join("atlas.db.restoring").exists());

        let db = Db::open(&data_dir).expect("reopen db");
        assert_eq!(project_names(&db), ["不能丢"], "恢复失败时主库必须原样保留");
        drop(db);

        fs::remove_dir_all(&root).expect("clean up");
    }

    #[test]
    fn db_open_rejects_future_schema_version_and_cleans_stale_temps() {
        let root = temp_root();
        let data_dir = root.join("data");
        fs::create_dir_all(&data_dir).expect("data dir");

        let future = rusqlite::Connection::open(data_dir.join(DB_FILE_NAME)).expect("open future");
        future
            .pragma_update(None, "user_version", 999_i64)
            .expect("set version");
        drop(future);
        assert!(matches!(
            Db::open(&data_dir),
            Err(DbError::UnsupportedVersion { actual: 999, .. })
        ));

        // 模拟上次换图中断留下的 assets.old 和残留临时文件
        fs::remove_file(data_dir.join(DB_FILE_NAME)).expect("rm future");
        fs::create_dir_all(data_dir.join("assets.old")).expect("assets.old");
        fs::write(data_dir.join("assets.old").join("keep.png"), b"png").expect("keep png");
        fs::write(data_dir.join("atlas.db.restoring"), b"junk").expect("restoring");
        fs::write(data_dir.join("atlas.db.wal.old"), b"wal").expect("wal old");

        let db = Db::open(&data_dir).expect("open fresh");
        assert!(data_dir.join("assets").join("keep.png").is_file());
        assert!(!data_dir.join("assets.old").exists());
        assert!(!data_dir.join("atlas.db.restoring").exists());
        assert!(!data_dir.join("atlas.db.wal.old").exists());
        assert!(
            db.startup_warnings()
                .iter()
                .any(|w| w.contains("自动恢复原图片目录"))
        );
        drop(db);

        fs::remove_dir_all(&root).expect("clean up");
    }
}
