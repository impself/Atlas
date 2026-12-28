//! 分级备份、安全恢复、退出 ACK 与系统目录打开 Commands。

use std::{
    path::Path,
    sync::{Arc, atomic::Ordering},
};

use tauri_plugin_opener::OpenerExt;

use crate::AppState;
use crate::commands::run_blocking;
use crate::domain::error::{AppError, AppResult};
use crate::services::backup_service::BackupSnapshotInfo;

#[tauri::command]
pub async fn list_backups(state: tauri::State<'_, AppState>) -> AppResult<Vec<BackupSnapshotInfo>> {
    let backups = Arc::clone(&state.backups);
    run_blocking(move || backups.list_snapshots()).await
}

#[tauri::command]
pub async fn create_manual_backup(state: tauri::State<'_, AppState>) -> AppResult<String> {
    let backups = Arc::clone(&state.backups);
    run_blocking(move || backups.create_manual_snapshot()).await
}

#[tauri::command]
pub async fn restore_backup_snapshot(
    state: tauri::State<'_, AppState>,
    slot: String,
    file_name: String,
) -> AppResult<Vec<String>> {
    let backups = Arc::clone(&state.backups);
    run_blocking(move || backups.restore_snapshot(&slot, &file_name)).await
}

#[tauri::command]
pub async fn get_startup_warnings(state: tauri::State<'_, AppState>) -> AppResult<Vec<String>> {
    let backups = Arc::clone(&state.backups);
    run_blocking(move || backups.startup_warnings()).await
}

#[tauri::command]
pub async fn get_data_dir(state: tauri::State<'_, AppState>) -> AppResult<String> {
    let backups = Arc::clone(&state.backups);
    run_blocking(move || Ok(backups.data_dir().display().to_string())).await
}

#[tauri::command]
pub async fn ack_quit_request(state: tauri::State<'_, AppState>) -> AppResult<()> {
    state.quit_ack.store(true, Ordering::SeqCst);
    Ok(())
}

#[tauri::command]
pub async fn open_local_path(
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
    path: String,
) -> AppResult<()> {
    let backups = Arc::clone(&state.backups);
    let projects = Arc::clone(&state.projects);
    let canonical = run_blocking(move || {
        let target = Path::new(&path);
        if !target.is_dir() {
            return Err(AppError::Validation(format!(
                "仅允许打开已存在的本地目录: {path}"
            )));
        }
        let canonical = target
            .canonicalize()
            .map_err(|err| AppError::NotFound(format!("本地路径不可访问: {err}")))?;

        let data_dir_canon = backups.data_dir().canonicalize().ok();
        let in_data_dir = data_dir_canon
            .as_ref()
            .is_some_and(|root| canonical.starts_with(root));
        let is_registered_repo = if in_data_dir {
            false
        } else {
            projects.list()?.into_iter().any(|project| {
                project
                    .local_repo_path
                    .as_deref()
                    .and_then(|p| Path::new(p).canonicalize().ok())
                    .is_some_and(|repo| canonical == repo)
            })
        };

        if !in_data_dir && !is_registered_repo {
            return Err(AppError::Validation(
                "安全限制：仅允许打开 Atlas 数据目录或已登记的项目本地仓库目录".into(),
            ));
        }
        Ok(canonical)
    })
    .await?;

    app.opener()
        .open_path(canonical.display().to_string(), None::<&str>)
        .map_err(|err| AppError::Internal(format!("打开本地路径失败: {err}")))
}
