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
    /// `-wal` / `-shm` 须在改名覆盖前移除；若调用方未先释放主库导致改名失败，
    /// 会尽力清理临时文件并返回错误，但此前已移除的 `-wal` / `-shm` 无法自动还原。
    pub fn restore(&self, snapshot_path: &Path, live_db: &Path) -> Result<(), DbError> {
        verify_integrity(snapshot_path)?;

        // 先拷到同目录的临时文件，再改名覆盖：同目录内的 rename 在各平台上都是原子的
        let staging = append_suffix(live_db, ".restoring");
        fs::copy(snapshot_path, &staging)?;

        let result = (|| -> Result<(), DbError> {
            // 旧库遗留的 -wal / -shm 不能落到新文件上，否则 SQLite 会按旧日志重放、导致页校验失败
            for suffix in ["-wal", "-shm"] {
                let leftover = append_suffix(live_db, suffix);
                if leftover.exists() {
                    fs::remove_file(&leftover)?;
                }
            }
            fs::rename(&staging, live_db)?;
            Ok(())
        })();
        if result.is_err() {
            // 失败路径尽力清理临时文件，不覆盖原始错误
            let _ = fs::remove_file(&staging);
        }
        result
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
fn open_existing(path: &Path) -> Result<Connection, DbError> {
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

/// 确认快照是一个已存在且完好的数据库，否则拒绝用它覆盖主库。
fn verify_integrity(snapshot_path: &Path) -> Result<(), DbError> {
    let conn = open_existing(snapshot_path)?;
    let verdict: String = conn.query_row("PRAGMA integrity_check", [], |row| row.get(0))?;
    if verdict == "ok" {
        return Ok(());
    }
    Err(DbError::CorruptSnapshot(verdict))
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
}
