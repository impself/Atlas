//! 项目 Markdown 导出、全量 `.zip` 归档与 JSON 导出 Commands。

use std::{path::Path, sync::Arc};

use crate::AppState;
use crate::commands::run_blocking;
use crate::domain::error::AppResult;
use crate::exporter::{
    archive::{ExportProjectResult, ImportZipResult},
    markdown::{ExportMode, RenderedMarkdown},
};

#[tauri::command]
pub async fn preview_project_markdown(
    state: tauri::State<'_, AppState>,
    project_id: String,
    mode: ExportMode,
) -> AppResult<RenderedMarkdown> {
    let exporter = Arc::clone(&state.exporter);
    run_blocking(move || exporter.preview_project_markdown(&project_id, mode)).await
}

#[tauri::command]
pub async fn export_project_markdown(
    state: tauri::State<'_, AppState>,
    project_id: String,
    mode: ExportMode,
    dest_path: String,
    include_assets: bool,
) -> AppResult<ExportProjectResult> {
    let exporter = Arc::clone(&state.exporter);
    run_blocking(move || {
        exporter.export_project_markdown(&project_id, mode, Path::new(&dest_path), include_assets)
    })
    .await
}

#[tauri::command]
pub async fn export_full_zip(
    state: tauri::State<'_, AppState>,
    dest_path: String,
) -> AppResult<String> {
    let exporter = Arc::clone(&state.exporter);
    run_blocking(move || exporter.export_full_zip(Path::new(&dest_path))).await
}

#[tauri::command]
pub async fn import_full_zip(
    state: tauri::State<'_, AppState>,
    zip_path: String,
) -> AppResult<ImportZipResult> {
    let exporter = Arc::clone(&state.exporter);
    run_blocking(move || exporter.import_full_zip(Path::new(&zip_path))).await
}

#[tauri::command]
pub async fn export_full_json(
    state: tauri::State<'_, AppState>,
    dest_path: String,
) -> AppResult<String> {
    let exporter = Arc::clone(&state.exporter);
    run_blocking(move || exporter.export_full_json(Path::new(&dest_path))).await
}
