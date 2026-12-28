//! 全局 Token 级混合检索与全量索引重建 Commands。

use std::sync::Arc;

use crate::AppState;
use crate::commands::run_blocking;
use crate::domain::error::AppResult;
use crate::services::search_service::{RebuildIndexResult, SearchHit};

#[tauri::command]
pub async fn search_global(
    state: tauri::State<'_, AppState>,
    query: String,
    limit: Option<u32>,
) -> AppResult<Vec<SearchHit>> {
    let search = Arc::clone(&state.search);
    run_blocking(move || search.search(&query, limit)).await
}

#[tauri::command]
pub async fn rebuild_search_index(
    state: tauri::State<'_, AppState>,
) -> AppResult<RebuildIndexResult> {
    let search = Arc::clone(&state.search);
    run_blocking(move || search.rebuild_index()).await
}
