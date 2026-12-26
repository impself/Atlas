//! 项目 Markdown 导出、全量 `.zip` 归档与 JSON 导出 Commands。

use std::path::Path;

use crate::AppState;
use crate::domain::error::AppResult;
use crate::exporter::{
    archive::{ExportProjectResult, ImportZipResult},
    markdown::{ExportMode, RenderedMarkdown},
};

#[tauri::command]
pub fn preview_project_markdown(
    state: tauri::State<'_, AppState>,
    project_id: String,
    mode: ExportMode,
) -> AppResult<RenderedMarkdown> {
    state.exporter.preview_project_markdown(&project_id, mode)
}

#[tauri::command]
pub fn export_project_markdown(
    state: tauri::State<'_, AppState>,
    project_id: String,
    mode: ExportMode,
    dest_path: String,
    include_assets: bool,
) -> AppResult<ExportProjectResult> {
    state
        .exporter
        .export_project_markdown(&project_id, mode, Path::new(&dest_path), include_assets)
}

#[tauri::command]
pub fn export_full_zip(state: tauri::State<'_, AppState>, dest_path: String) -> AppResult<String> {
    state.exporter.export_full_zip(Path::new(&dest_path))
}

#[tauri::command]
pub fn import_full_zip(
    state: tauri::State<'_, AppState>,
    zip_path: String,
) -> AppResult<ImportZipResult> {
    state.exporter.import_full_zip(Path::new(&zip_path))
}

#[tauri::command]
pub fn export_full_json(state: tauri::State<'_, AppState>, dest_path: String) -> AppResult<String> {
    state.exporter.export_full_json(Path::new(&dest_path))
}
