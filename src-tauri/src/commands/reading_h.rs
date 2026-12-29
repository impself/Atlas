//! 阶段 H：项目/文章/专题/技术/实践互联与 InsightLens 历史库只读迁移命令。

use std::{path::PathBuf, sync::Arc};

use crate::AppState;
use crate::commands::run_blocking;
use crate::domain::error::AppResult;
use crate::services::{
    insightlens_import_service::{InsightLensImportResult, InsightLensPreview},
    reading_links_service::{GenericLinkItem, SkillReadingReverseLinks},
};

#[tauri::command]
pub async fn link_reading_entity(
    state: tauri::State<'_, AppState>,
    source_type: String,
    source_id: String,
    target_type: String,
    target_id: String,
    relation_type: String,
) -> AppResult<()> {
    let svc = Arc::clone(&state.reading_links);
    run_blocking(move || {
        svc.link(
            &source_type,
            &source_id,
            &target_type,
            &target_id,
            &relation_type,
        )
    })
    .await
}

#[tauri::command]
pub async fn unlink_reading_entity(
    state: tauri::State<'_, AppState>,
    source_type: String,
    source_id: String,
    target_type: String,
    target_id: String,
    relation_type: String,
) -> AppResult<()> {
    let svc = Arc::clone(&state.reading_links);
    run_blocking(move || {
        svc.unlink(
            &source_type,
            &source_id,
            &target_type,
            &target_id,
            &relation_type,
        )
    })
    .await
}

#[tauri::command]
pub async fn list_reading_links_by_source(
    state: tauri::State<'_, AppState>,
    source_type: String,
    source_id: String,
    target_type: String,
) -> AppResult<Vec<GenericLinkItem>> {
    let svc = Arc::clone(&state.reading_links);
    run_blocking(move || svc.list_by_source(&source_type, &source_id, &target_type)).await
}

#[tauri::command]
pub async fn list_reading_links_by_target(
    state: tauri::State<'_, AppState>,
    target_type: String,
    target_id: String,
    source_type: String,
) -> AppResult<Vec<GenericLinkItem>> {
    let svc = Arc::clone(&state.reading_links);
    run_blocking(move || svc.list_by_target(&target_type, &target_id, &source_type)).await
}

#[tauri::command]
pub async fn get_skill_reading_links(
    state: tauri::State<'_, AppState>,
    skill_id: String,
) -> AppResult<SkillReadingReverseLinks> {
    let svc = Arc::clone(&state.reading_links);
    run_blocking(move || svc.get_skill_reading_links(&skill_id)).await
}

#[tauri::command]
pub async fn preview_insightlens_import(
    state: tauri::State<'_, AppState>,
    source_db_path: String,
) -> AppResult<InsightLensPreview> {
    let svc = Arc::clone(&state.insightlens_import);
    run_blocking(move || svc.preview(&PathBuf::from(source_db_path))).await
}

#[tauri::command]
pub async fn run_insightlens_import(
    state: tauri::State<'_, AppState>,
    source_db_path: String,
    overwrite_profile: bool,
) -> AppResult<InsightLensImportResult> {
    let svc = Arc::clone(&state.insightlens_import);
    run_blocking(move || svc.import(&PathBuf::from(source_db_path), overwrite_profile)).await
}
