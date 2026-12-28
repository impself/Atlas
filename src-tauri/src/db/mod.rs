//! 本地 SQLite 底座：版本化迁移、连接池、分级热备与安全恢复。

use std::{
    path::{Path, PathBuf},
    sync::{Arc, PoisonError, RwLock},
};

use r2d2::{Pool, PooledConnection};
use r2d2_sqlite::SqliteConnectionManager;
use rusqlite::Connection;
use rusqlite_migration::SchemaVersion;

pub mod backup;
pub mod migrations;

/// 数据库文件名，位于应用数据目录下。
pub const DB_FILE_NAME: &str = "atlas.db";

/// 数据库层错误。由领域错误 `AppError` 通过 `From<DbError>` 归并。
#[derive(Debug, thiserror::Error)]
pub enum DbError {
    #[error("数据目录或数据库文件不可访问: {0}")]
    Io(#[from] std::io::Error),
    #[error("SQLite 错误: {0}")]
    Sqlite(#[from] rusqlite::Error),
    #[error("获取数据库连接失败: {0}")]
    Pool(#[from] r2d2::Error),
    #[error("数据库迁移失败: {0}")]
    Migration(#[from] rusqlite_migration::Error),
    #[error("快照文件校验未通过，已中止恢复: {0}")]
    CorruptSnapshot(String),
    #[error("数据库版本 ({actual}) 高于当前应用支持的版本 ({supported})，请升级 Atlas 后再打开")]
    UnsupportedVersion { actual: usize, supported: usize },
}

/// 由连接池管理的本地 SQLite 数据库。克隆是廉价的，所有克隆共享同一个连接池。
#[derive(Clone)]
pub struct Db {
    pool: Pool<SqliteConnectionManager>,
    path: PathBuf,
    backups: backup::Backups,
    startup_warnings: Vec<String>,
}

impl Db {
    /// 在 `data_dir` 下打开（不存在则创建）`atlas.db`：
    /// 清理崩溃残留临时文件 → 按需做迁移前强备（早于切 WAL）→ 迁移到最新版本 → 做当日热备。
    pub fn open(data_dir: &Path) -> Result<Self, DbError> {
        std::fs::create_dir_all(data_dir)?;
        let path = data_dir.join(DB_FILE_NAME);
        let backups = backup::Backups::new(data_dir);
        let migrations = migrations::all();
        let mut startup_warnings = cleanup_stale_temp_files(data_dir);

        // 旧库存在时，先用不修改 WAL 模式头的临时连接检查版本并做迁移前强备，
        // 避免 init_connection 先把旧库改成 WAL 后才备份（且提前拦截更高版本库）。
        if path.is_file() {
            let probe = backup::open_existing(&path)?;
            let raw_version: i64 = probe.query_row("PRAGMA user_version", [], |row| row.get(0))?;
            if let Ok(ver) = usize::try_from(raw_version)
                && ver > migrations::LATEST_VERSION
            {
                return Err(DbError::UnsupportedVersion {
                    actual: ver,
                    supported: migrations::LATEST_VERSION,
                });
            }
            let current = migrations.current_version(&probe)?;
            if current != SchemaVersion::NoneSet && migrations.pending_migrations(&probe)? > 0 {
                backups.pre_migration(&path)?;
            }
            drop(probe);
        }

        // with_init 对池里每一个新建的连接执行，保证连接级设置不会遗漏
        let manager = SqliteConnectionManager::file(&path).with_init(init_connection);
        let pool = Pool::builder().build(manager)?;
        let mut conn = pool.get()?;
        migrations.to_latest(&mut conn)?;
        drop(conn);

        // 当日热备失败不应阻止使用，但不能悄悄吞掉：记下来供设置页展示
        if let Err(err) = backups.daily(&path) {
            startup_warnings.push(format!("启动热备失败: {err}"));
        }

        Ok(Self {
            pool,
            path,
            backups,
            startup_warnings,
        })
    }

    /// 数据库文件路径。
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// 分级快照管理器。
    pub fn backups(&self) -> &backup::Backups {
        &self.backups
    }

    /// 本次启动中未致命、但需要让用户看到的问题（例如热备失败）。
    pub fn startup_warnings(&self) -> &[String] {
        &self.startup_warnings
    }

    /// 从池中取一个连接；用完 drop 即自动归还池中复用。
    pub fn conn(&self) -> Result<PooledConnection<SqliteConnectionManager>, DbError> {
        Ok(self.pool.get()?)
    }
}

/// 可热替换的数据库句柄：日常读写持有读锁借出连接，安全恢复时持有写锁彻底排空并关闭连接池。
///
/// 通过读写锁在类型与运行期共同保证：执行 WAL 文件替换时不存在任何存活的连接句柄。
#[derive(Clone)]
pub struct DbHandle {
    data_dir: PathBuf,
    inner: Arc<RwLock<Option<Db>>>,
}

impl DbHandle {
    pub fn open(data_dir: &Path) -> Result<Self, DbError> {
        let db = Db::open(data_dir)?;
        Ok(Self {
            data_dir: data_dir.to_path_buf(),
            inner: Arc::new(RwLock::new(Some(db))),
        })
    }

    pub fn data_dir(&self) -> &Path {
        &self.data_dir
    }

    pub fn backups(&self) -> backup::Backups {
        backup::Backups::new(&self.data_dir)
    }

    pub fn startup_warnings(&self) -> Result<Vec<String>, DbError> {
        let guard = self.inner.read().unwrap_or_else(PoisonError::into_inner);
        let db = guard.as_ref().ok_or_else(db_unavailable)?;
        Ok(db.startup_warnings().to_vec())
    }

    pub fn db_path(&self) -> PathBuf {
        self.data_dir.join(DB_FILE_NAME)
    }

    /// 借出一个池化连接执行闭包；闭包返回并归还连接后才释放读锁。
    pub fn with_conn<T, E>(&self, f: impl FnOnce(&mut Connection) -> Result<T, E>) -> Result<T, E>
    where
        E: From<DbError>,
    {
        let guard = self.inner.read().unwrap_or_else(PoisonError::into_inner);
        let db = guard.as_ref().ok_or_else(|| E::from(db_unavailable()))?;
        let mut conn = db.conn()?;
        f(&mut conn)
    }

    /// 排空并关闭连接池，执行恢复回调，再重新打开数据库。
    ///
    /// 回调内已无任何存活的 SQLite 连接，可安全清理 `-wal` / `-shm` 并原子替换主库。
    pub fn replace_with(
        &self,
        op: impl FnOnce(&backup::Backups, &Path) -> Result<(), DbError>,
    ) -> Result<Vec<String>, DbError> {
        let mut guard = self.inner.write().unwrap_or_else(PoisonError::into_inner);
        // 显式 drop 旧 Db（内含 r2d2 连接池），确保操作系统文件句柄立即释放
        drop(guard.take());

        let backups = backup::Backups::new(&self.data_dir);
        let live_db = self.data_dir.join(DB_FILE_NAME);
        let op_result = op(&backups, &live_db);

        // 无论恢复回调成功还是失败，都尝试重新挂载数据库，避免应用长期停留在无连接状态
        let reopened = Db::open(&self.data_dir);
        match (op_result, reopened) {
            (Ok(()), Ok(db)) => {
                let warnings = db.startup_warnings().to_vec();
                *guard = Some(db);
                Ok(warnings)
            }
            (Err(err), Ok(db)) => {
                *guard = Some(db);
                Err(err)
            }
            (Ok(()), Err(err)) | (Err(err), Err(_)) => Err(err),
        }
    }
}

fn db_unavailable() -> DbError {
    DbError::Io(std::io::Error::new(
        std::io::ErrorKind::NotConnected,
        "数据库连接池当前不可用",
    ))
}

/// 启动时回收崩溃/断电遗留的临时文件，并兜底恢复因中断缺失的 `assets` 目录。
fn cleanup_stale_temp_files(data_dir: &Path) -> Vec<String> {
    let mut warnings = Vec::new();
    let live_assets = data_dir.join("assets");
    let old_assets = data_dir.join("assets.old");
    let staging_assets = data_dir.join("assets.staging");

    if !live_assets.exists() && old_assets.exists() {
        match std::fs::rename(&old_assets, &live_assets) {
            Ok(()) => warnings.push("检测到上次替换中断，已自动恢复原图片目录".into()),
            Err(err) => warnings.push(format!("检测到缺失图片目录且自动恢复失败: {err}")),
        }
    }
    let _ = std::fs::remove_dir_all(&staging_assets);

    for suffix in [".restoring", ".wal.old", ".shm.old", ".tmp"] {
        let mut name = data_dir.join(DB_FILE_NAME).into_os_string();
        name.push(suffix);
        let path = PathBuf::from(name);
        if path.is_file() {
            let _ = std::fs::remove_file(path);
        }
    }

    for dir in [
        data_dir.join("assets"),
        data_dir.join("backups").join("daily"),
        data_dir.join("backups").join("pre-migration"),
        data_dir.join("backups").join("manual"),
    ] {
        if let Ok(entries) = std::fs::read_dir(dir) {
            for entry in entries.flatten() {
                let path = entry.path();
                if path.is_file()
                    && path
                        .file_name()
                        .and_then(|n| n.to_str())
                        .is_some_and(|n| n.ends_with(".tmp"))
                {
                    let _ = std::fs::remove_file(path);
                }
            }
        }
    }

    warnings
}

/// 每个连接建立后立即执行的 PRAGMA（AGENTS.md 4.1）。
/// `foreign_keys` 在事务内修改无效，所以必须在这个最早的时机设置。
fn init_connection(conn: &mut Connection) -> rusqlite::Result<()> {
    // 遇到写锁时最多等待 5 秒，而不是立刻报 "database is locked"
    conn.pragma_update(None, "busy_timeout", 5_000_i64)?;
    // WAL：读写互不阻塞，写入先追加到日志文件，再择机合并回主文件
    conn.pragma_update(None, "journal_mode", "WAL")?;
    // NORMAL：WAL 模式下兼顾性能与断电安全，最坏丢掉最后一个事务，不会损坏库
    conn.pragma_update(None, "synchronous", "NORMAL")?;
    conn.pragma_update(None, "foreign_keys", "ON")
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::{DB_FILE_NAME, Db};
    use rusqlite::Connection;

    fn pragma_text(conn: &Connection, name: &str) -> String {
        conn.query_row(&format!("PRAGMA {name}"), [], |row| row.get(0))
            .expect("pragma")
    }

    fn pragma_int(conn: &Connection, name: &str) -> i64 {
        conn.query_row(&format!("PRAGMA {name}"), [], |row| row.get(0))
            .expect("pragma")
    }

    /// 在系统临时目录下建一个唯一的嵌套目录并在其中打开数据库，测试结束后清理。
    fn with_db(run: impl FnOnce(&Db, &Path)) {
        let root = std::env::temp_dir().join(format!("atlas-db-{}", uuid::Uuid::new_v4()));
        let data_dir = root.join("nested");
        let db = Db::open(&data_dir).expect("open db");
        run(&db, &data_dir);

        // 连接必须全部归还并关闭，Windows 才允许删除这些文件
        drop(db);
        std::fs::remove_dir_all(&root).expect("clean up temp dir");
    }

    #[test]
    fn open_creates_missing_directories_and_the_database_file() {
        with_db(|db, data_dir| {
            let file = data_dir.join(DB_FILE_NAME);
            assert!(file.is_file(), "missing {}", file.display());
            assert_eq!(db.path(), file);
        });
    }

    #[test]
    fn open_migrates_a_fresh_database_to_the_latest_version() {
        with_db(|db, _| {
            let conn = db.conn().expect("conn");
            let pending = super::migrations::all()
                .pending_migrations(&conn)
                .expect("pending");
            assert_eq!(pending, 0);
            let tables: i64 = conn
                .query_row(
                    "SELECT count(*) FROM sqlite_master WHERE type = 'table' AND name NOT LIKE 'sqlite_%'",
                    [],
                    |row| row.get(0),
                )
                .expect("count tables");
            assert!(
                tables >= 14,
                "expected core, asset and fts tables, got {tables}"
            );
        });
    }

    #[test]
    fn every_pooled_connection_carries_the_required_pragmas() {
        with_db(|db, _| {
            // 同时持有两个连接，确保不是只有第一个连接被初始化
            let first = db.conn().expect("conn");
            let second = db.conn().expect("conn");
            for conn in [&first, &second] {
                assert_eq!(pragma_text(conn, "journal_mode"), "wal");
                assert_eq!(pragma_int(conn, "foreign_keys"), 1);
                assert_eq!(pragma_int(conn, "synchronous"), 1, "1 = NORMAL");
                assert_eq!(pragma_int(conn, "busy_timeout"), 5000);
            }
        });
    }

    #[test]
    fn db_can_be_shared_across_threads() {
        // Tauri 的 State 要求类型可跨线程共享
        fn assert_send_sync<T: Send + Sync>() {}
        assert_send_sync::<Db>();

        with_db(|db, _| {
            let db = db.clone();
            let projects = std::thread::spawn(move || {
                let conn = db.conn().expect("conn");
                conn.query_row("SELECT count(*) FROM projects", [], |row| {
                    row.get::<_, i64>(0)
                })
                .expect("count projects")
            })
            .join()
            .expect("worker thread");
            assert_eq!(projects, 0);
        });
    }
}
