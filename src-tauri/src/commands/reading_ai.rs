//! 阶段 E：阅读分析、阅读背景、反馈、分类与标签图谱 Tauri Commands（全部异步）。

use std::sync::Arc;

use crate::AppState;
use crate::commands::run_blocking;
use crate::domain::{
    error::AppResult,
    reading_ai::{
        AnalysisMode, ArticleAnalysis, ArticleClassificationRecord, ReadingCategory,
        ReadingFeedback, ReadingFeedbackRating, ReadingPreferences, SaveReadingPreferencesInput,
        TagGraphOverview, TaskSnapshot,
    },
};

#[tauri::command]
pub async fn list_reading_categories(
    state: tauri::State<'_, AppState>,
) -> AppResult<Vec<ReadingCategory>> {
    Ok(state.reading_ai.categories())
}

#[tauri::command]
pub async fn list_reading_tasks(state: tauri::State<'_, AppState>) -> AppResult<Vec<TaskSnapshot>> {
    Ok(state.reading_ai.list_tasks())
}

#[tauri::command]
pub async fn cancel_reading_task(
    state: tauri::State<'_, AppState>,
    task_id: String,
) -> AppResult<bool> {
    state.reading_ai.cancel_task(&task_id)
}

#[tauri::command]
pub async fn start_article_import_task(
    state: tauri::State<'_, AppState>,
    url: String,
) -> AppResult<TaskSnapshot> {
    let svc = Arc::clone(&state.reading_ai);
    run_blocking(move || svc.start_import_url(url)).await
}

#[tauri::command]
pub async fn get_reading_preferences(
    state: tauri::State<'_, AppState>,
) -> AppResult<ReadingPreferences> {
    let svc = Arc::clone(&state.reading_ai);
    run_blocking(move || svc.get_preferences()).await
}

#[tauri::command]
pub async fn save_reading_preferences(
    state: tauri::State<'_, AppState>,
    input: SaveReadingPreferencesInput,
) -> AppResult<ReadingPreferences> {
    let svc = Arc::clone(&state.reading_ai);
    run_blocking(move || svc.save_preferences(input)).await
}

#[tauri::command]
pub async fn get_reading_feedback(
    state: tauri::State<'_, AppState>,
    article_id: String,
) -> AppResult<Option<ReadingFeedback>> {
    let svc = Arc::clone(&state.reading_ai);
    run_blocking(move || svc.get_feedback(&article_id)).await
}

#[tauri::command]
pub async fn set_reading_feedback(
    state: tauri::State<'_, AppState>,
    article_id: String,
    rating: ReadingFeedbackRating,
    note: String,
) -> AppResult<ReadingFeedback> {
    let svc = Arc::clone(&state.reading_ai);
    run_blocking(move || svc.set_feedback(&article_id, rating, note)).await
}

#[tauri::command]
pub async fn clear_reading_feedback(
    state: tauri::State<'_, AppState>,
    article_id: String,
) -> AppResult<()> {
    let svc = Arc::clone(&state.reading_ai);
    run_blocking(move || svc.clear_feedback(&article_id)).await
}

#[tauri::command]
pub async fn list_article_analyses(
    state: tauri::State<'_, AppState>,
    article_id: String,
) -> AppResult<Vec<ArticleAnalysis>> {
    let svc = Arc::clone(&state.reading_ai);
    run_blocking(move || svc.list_analyses(&article_id)).await
}

#[tauri::command]
pub async fn start_article_analysis(
    state: tauri::State<'_, AppState>,
    article_id: String,
    mode: AnalysisMode,
    include_images: bool,
) -> AppResult<TaskSnapshot> {
    let svc = Arc::clone(&state.reading_ai);
    run_blocking(move || svc.start_analysis(article_id, mode, include_images)).await
}

#[tauri::command]
pub async fn get_article_classification(
    state: tauri::State<'_, AppState>,
    article_id: String,
) -> AppResult<Option<ArticleClassificationRecord>> {
    let svc = Arc::clone(&state.reading_ai);
    run_blocking(move || svc.get_article_classification(&article_id)).await
}

#[tauri::command]
pub async fn start_article_classification(
    state: tauri::State<'_, AppState>,
    article_id: String,
) -> AppResult<TaskSnapshot> {
    let svc = Arc::clone(&state.reading_ai);
    run_blocking(move || svc.start_classification(article_id)).await
}

#[tauri::command]
pub async fn set_article_category(
    state: tauri::State<'_, AppState>,
    article_id: String,
    category: String,
) -> AppResult<()> {
    let svc = Arc::clone(&state.reading_ai);
    run_blocking(move || svc.set_article_category(&article_id, &category)).await
}

#[tauri::command]
pub async fn get_tag_graph(state: tauri::State<'_, AppState>) -> AppResult<TagGraphOverview> {
    let svc = Arc::clone(&state.reading_ai);
    run_blocking(move || svc.get_tag_graph()).await
}

#[tauri::command]
pub async fn upsert_tag_alias(
    state: tauri::State<'_, AppState>,
    alias: String,
    canonical: String,
) -> AppResult<()> {
    let svc = Arc::clone(&state.reading_ai);
    run_blocking(move || svc.upsert_tag_alias(&alias, &canonical)).await
}

#[tauri::command]
pub async fn delete_tag_alias(state: tauri::State<'_, AppState>, alias: String) -> AppResult<()> {
    let svc = Arc::clone(&state.reading_ai);
    run_blocking(move || svc.delete_tag_alias(&alias)).await
}

#[tauri::command]
pub async fn upsert_tag_relation(
    state: tauri::State<'_, AppState>,
    tag: String,
    parent: String,
) -> AppResult<()> {
    let svc = Arc::clone(&state.reading_ai);
    run_blocking(move || svc.upsert_tag_relation(&tag, &parent)).await
}

#[tauri::command]
pub async fn delete_tag_relation(state: tauri::State<'_, AppState>, tag: String) -> AppResult<()> {
    let svc = Arc::clone(&state.reading_ai);
    run_blocking(move || svc.delete_tag_relation(&tag)).await
}

#[tauri::command]
pub async fn generate_tag_merge_suggestions(state: tauri::State<'_, AppState>) -> AppResult<u32> {
    let svc = Arc::clone(&state.reading_ai);
    run_blocking(move || svc.generate_tag_merge_suggestions()).await
}

#[tauri::command]
pub async fn confirm_tag_merge(
    state: tauri::State<'_, AppState>,
    alias: String,
    canonical: String,
) -> AppResult<()> {
    let svc = Arc::clone(&state.reading_ai);
    run_blocking(move || svc.confirm_tag_merge(&alias, &canonical)).await
}

#[tauri::command]
pub async fn reject_tag_merge(
    state: tauri::State<'_, AppState>,
    alias: String,
    canonical: String,
) -> AppResult<()> {
    let svc = Arc::clone(&state.reading_ai);
    run_blocking(move || svc.reject_tag_merge(&alias, &canonical)).await
}
