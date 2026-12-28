//! 分级快照列表、手动备份与进程内 WAL 安全恢复服务。

use std::{fs, path::PathBuf};

use serde::Serialize;

use crate::db::{DbHandle, backup::Slot};
use crate::domain::error::{AppError, AppResult};
use crate::services::asset_service::is_safe_single_segment;

/// 供设置页展示的快照条目。
#[derive(Debug, Clone, PartialEq, Serialize, specta::Type)]
pub struct BackupSnapshotInfo {
    pub slot: String,
    pub file_name: String,
    pub size_bytes: f64,
    pub modified_at: String,
}

/// 备份与恢复服务。
pub struct BackupService {
    db: DbHandle,
}

impl BackupService {
    pub fn new(db: DbHandle) -> Self {
        Self { db }
    }

    pub fn data_dir(&self) -> PathBuf {
        self.db.data_dir().to_path_buf()
    }

    pub fn startup_warnings(&self) -> AppResult<Vec<String>> {
        Ok(self.db.startup_warnings()?)
    }

    /// 列出所有槽位的快照，各自按时间倒序。
    pub fn list_snapshots(&self) -> AppResult<Vec<BackupSnapshotInfo>> {
        let backups = self.db.backups();
        let mut out = Vec::new();
        for slot in Slot::ALL {
            for path in backups.list(slot)? {
                let Some(file_name) = path.file_name().and_then(|n| n.to_str()) else {
                    continue;
                };
                let metadata = fs::metadata(&path)
                    .map_err(|err| AppError::Internal(format!("读取快照信息失败: {err}")))?;
                let modified_at = metadata
                    .modified()
                    .ok()
                    .map(chrono::DateTime::<chrono::Utc>::from)
                    .map(|dt| dt.to_rfc3339_opts(chrono::SecondsFormat::Secs, true))
                    .unwrap_or_default();
                out.push(BackupSnapshotInfo {
                    slot: slot.dir_name().to_owned(),
                    file_name: file_name.to_owned(),
                    size_bytes: metadata.len() as f64,
                    modified_at,
                });
            }
        }
        Ok(out)
    }

    pub fn create_manual_snapshot(&self) -> AppResult<String> {
        let live_db = self.db.db_path();
        let path = self.db.backups().manual(&live_db)?;
        let name = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or_default()
            .to_owned();
        Ok(name)
    }

    /// 从指定槽位和文件名执行进程内 WAL 安全恢复（自动排空连接池 → 清 `-wal/-shm` → 原子替换 → 重连）。
    pub fn restore_snapshot(&self, slot_name: &str, file_name: &str) -> AppResult<Vec<String>> {
        let slot = match slot_name {
            "daily" => Slot::Daily,
            "pre-migration" => Slot::PreMigration,
            "manual" => Slot::Manual,
            _ => return Err(AppError::Validation("未知的备份槽位".into())),
        };
        if !is_safe_single_segment(file_name) || !file_name.ends_with(".db") {
            return Err(AppError::Validation("非法的快照文件名".into()));
        }
        let snapshot_path = self
            .db
            .data_dir()
            .join("backups")
            .join(slot.dir_name())
            .join(file_name);
        if !snapshot_path.is_file() {
            return Err(AppError::NotFound(format!("快照不存在: {file_name}")));
        }

        let warnings = self
            .db
            .replace_with(|backups, live_db| backups.restore(&snapshot_path, live_db))?;
        Ok(warnings)
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::BackupService;
    use crate::{
        db::{DbHandle, backup::Slot},
        domain::{event::EventBus, project::CreateProjectInput},
        services::project_service::ProjectService,
    };

    #[test]
    fn manual_snapshots_keep_their_own_files_and_restore_without_affecting_older_slots() {
        let root = std::env::temp_dir().join(format!("atlas-manual-{}", uuid::Uuid::new_v4()));
        let db = DbHandle::open(&root).expect("open db");
        let service = BackupService::new(db.clone());
        let projects = ProjectService::new(db.clone(), EventBus::default());
        let backups = db.backups();
        let old_pre = backups
            .pre_migration(&db.db_path())
            .expect("legacy snapshot");
        let daily_before = backups.list(Slot::Daily).expect("daily");

        projects
            .create(CreateProjectInput {
                name: "手动快照资料".into(),
                ..Default::default()
            })
            .expect("create first project");
        let first = service.create_manual_snapshot().expect("first");
        for _ in 0..5 {
            service
                .create_manual_snapshot()
                .expect("another manual snapshot");
        }
        let listed = service.list_snapshots().expect("list");
        assert_eq!(
            listed.iter().filter(|snap| snap.slot == "manual").count(),
            6
        );
        assert_eq!(backups.list(Slot::Daily).expect("daily"), daily_before);
        assert_eq!(
            backups.list(Slot::PreMigration).expect("pre-migration"),
            std::slice::from_ref(&old_pre)
        );

        projects
            .create(CreateProjectInput {
                name: "手动快照之后添加".into(),
                ..Default::default()
            })
            .expect("create second project");
        service
            .restore_snapshot("manual", &first)
            .expect("restore manual");
        let remaining = projects.list().expect("remaining projects");
        assert_eq!(remaining.len(), 1);
        assert_eq!(remaining[0].name, "手动快照资料");
        service
            .restore_snapshot(
                "pre-migration",
                old_pre.file_name().unwrap().to_str().unwrap(),
            )
            .expect("restore older snapshot");
        assert!(projects.list().expect("older projects").is_empty());
        drop((service, projects, db));
        fs::remove_dir_all(root).expect("clean up");
    }
}
