//! 分级备份、安全恢复与系统目录打开 Commands。

use std::path::Path;

use tauri_plugin_opener::OpenerExt;

use crate::AppState;
use crate::domain::error::{AppError, AppResult};
use crate::services::backup_service::BackupSnapshotInfo;

#[tauri::command]
pub fn list_backups(state: tauri::State<'_, AppState>) -> AppResult<Vec<BackupSnapshotInfo>> {
    state.backups.list_snapshots()
}

#[tauri::command]
pub fn create_manual_backup(state: tauri::State<'_, AppState>) -> AppResult<String> {
    state.backups.create_manual_snapshot()
}

#[tauri::command]
pub fn restore_backup_snapshot(
    state: tauri::State<'_, AppState>,
    slot: String,
    file_name: String,
) -> AppResult<Vec<String>> {
    state.backups.restore_snapshot(&slot, &file_name)
}

#[tauri::command]
pub fn get_startup_warnings(state: tauri::State<'_, AppState>) -> AppResult<Vec<String>> {
    state.backups.startup_warnings()
}

#[tauri::command]
pub fn get_data_dir(state: tauri::State<'_, AppState>) -> AppResult<String> {
    Ok(state.backups.data_dir().display().to_string())
}

#[tauri::command]
pub fn open_local_path(app: tauri::AppHandle, path: String) -> AppResult<()> {
    let target = Path::new(&path);
    if !target.exists() {
        return Err(AppError::NotFound(format!("本地路径不存在: {path}")));
    }
    app.opener()
        .open_path(path, None::<&str>)
        .map_err(|err| AppError::Internal(format!("打开本地路径失败: {err}")))
}
