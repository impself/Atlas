//! 阶段 D：阅读馆 Tauri Commands（全部异步脱离 UI 主线程）。

use std::sync::Arc;

use crate::AppState;
use crate::commands::run_blocking;
use crate::domain::{
    error::AppResult,
    reading::{
        ArticleDetail, ArticleFilter, ArticleReadingState, ArticleSummary, DeleteArticleImpact,
        ImportArticleResult, LibraryStats, ReadingStatus,
    },
};

#[tauri::command]
pub async fn save_article_from_url(
    state: tauri::State<'_, AppState>,
    url: String,
) -> AppResult<ImportArticleResult> {
    let reading = Arc::clone(&state.reading);
    run_blocking(move || reading.save_from_url(&url)).await
}

#[tauri::command]
pub async fn list_articles(
    state: tauri::State<'_, AppState>,
    filter: ArticleFilter,
) -> AppResult<Vec<ArticleSummary>> {
    let reading = Arc::clone(&state.reading);
    run_blocking(move || reading.list_articles(filter)).await
}

#[tauri::command]
pub async fn get_article(
    state: tauri::State<'_, AppState>,
    id: String,
) -> AppResult<ArticleDetail> {
    let reading = Arc::clone(&state.reading);
    run_blocking(move || reading.get_article(&id)).await
}

#[tauri::command]
pub async fn get_library_stats(state: tauri::State<'_, AppState>) -> AppResult<LibraryStats> {
    let reading = Arc::clone(&state.reading);
    run_blocking(move || reading.get_library_stats()).await
}

#[tauri::command]
pub async fn set_article_favorite(
    state: tauri::State<'_, AppState>,
    article_id: String,
    favorite: bool,
) -> AppResult<ArticleReadingState> {
    let reading = Arc::clone(&state.reading);
    run_blocking(move || reading.set_favorite(&article_id, favorite)).await
}

#[tauri::command]
pub async fn set_article_reading_status(
    state: tauri::State<'_, AppState>,
    article_id: String,
    status: ReadingStatus,
) -> AppResult<ArticleReadingState> {
    let reading = Arc::clone(&state.reading);
    run_blocking(move || reading.set_reading_status(&article_id, status)).await
}

#[tauri::command]
pub async fn get_article_delete_impact(
    state: tauri::State<'_, AppState>,
    article_id: String,
) -> AppResult<DeleteArticleImpact> {
    let reading = Arc::clone(&state.reading);
    run_blocking(move || reading.get_delete_impact(&article_id)).await
}

#[tauri::command]
pub async fn delete_article(
    state: tauri::State<'_, AppState>,
    article_id: String,
) -> AppResult<()> {
    let reading = Arc::clone(&state.reading);
    run_blocking(move || reading.delete_article(&article_id)).await
}
