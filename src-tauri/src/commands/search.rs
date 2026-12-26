//! 全局 Token 级混合检索与 FTS 重建 Commands。

use crate::AppState;
use crate::domain::error::AppResult;
use crate::services::search_service::{RebuildIndexResult, SearchHit};

#[tauri::command]
pub fn search_global(
    state: tauri::State<'_, AppState>,
    query: String,
    limit: Option<u32>,
) -> AppResult<Vec<SearchHit>> {
    state.search.search(&query, limit)
}

#[tauri::command]
pub fn rebuild_search_index(state: tauri::State<'_, AppState>) -> AppResult<RebuildIndexResult> {
    state.search.rebuild_index()
}
