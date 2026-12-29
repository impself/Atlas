//! 阶段 F：单篇阅读助手、记忆、本地片段检索、全馆研究与多篇比较命令。

use std::sync::Arc;

use crate::AppState;
use crate::commands::run_blocking;
use crate::domain::{
    error::AppResult,
    reading_ai::TaskSnapshot,
    reading_research::{
        ArticleChatMemory, ArticleChatTurn, AskArticleChatInput, ResearchReport,
        ResearchReportSummary, SaveChatMemoryInput, SourceSearchResult,
    },
};

#[tauri::command]
pub async fn list_article_chat_turns(
    state: tauri::State<'_, AppState>,
    article_id: String,
) -> AppResult<Vec<ArticleChatTurn>> {
    let svc = Arc::clone(&state.reading_research);
    run_blocking(move || svc.list_chat_turns(&article_id)).await
}

#[tauri::command]
pub async fn start_article_chat(
    state: tauri::State<'_, AppState>,
    input: AskArticleChatInput,
) -> AppResult<TaskSnapshot> {
    let svc = Arc::clone(&state.reading_research);
    run_blocking(move || svc.start_article_chat(input)).await
}

#[tauri::command]
pub async fn clear_article_chat(
    state: tauri::State<'_, AppState>,
    article_id: String,
) -> AppResult<()> {
    let svc = Arc::clone(&state.reading_research);
    run_blocking(move || svc.clear_article_chat(&article_id)).await
}

#[tauri::command]
pub async fn list_article_chat_memories(
    state: tauri::State<'_, AppState>,
    article_id: String,
) -> AppResult<Vec<ArticleChatMemory>> {
    let svc = Arc::clone(&state.reading_research);
    run_blocking(move || svc.list_chat_memories(&article_id)).await
}

#[tauri::command]
pub async fn save_article_chat_memory(
    state: tauri::State<'_, AppState>,
    input: SaveChatMemoryInput,
) -> AppResult<ArticleChatMemory> {
    let svc = Arc::clone(&state.reading_research);
    run_blocking(move || svc.save_chat_memory(input)).await
}

#[tauri::command]
pub async fn update_article_chat_memory(
    state: tauri::State<'_, AppState>,
    id: String,
    content: String,
) -> AppResult<()> {
    let svc = Arc::clone(&state.reading_research);
    run_blocking(move || svc.update_chat_memory(&id, &content)).await
}

#[tauri::command]
pub async fn delete_article_chat_memory(
    state: tauri::State<'_, AppState>,
    id: String,
) -> AppResult<()> {
    let svc = Arc::clone(&state.reading_research);
    run_blocking(move || svc.delete_chat_memory(&id)).await
}

#[tauri::command]
pub async fn search_article_passages(
    state: tauri::State<'_, AppState>,
    query: String,
) -> AppResult<SourceSearchResult> {
    let svc = Arc::clone(&state.reading_research);
    run_blocking(move || svc.search_article_passages(&query)).await
}

#[tauri::command]
pub async fn list_research_reports(
    state: tauri::State<'_, AppState>,
) -> AppResult<Vec<ResearchReportSummary>> {
    let svc = Arc::clone(&state.reading_research);
    run_blocking(move || svc.list_research_reports()).await
}

#[tauri::command]
pub async fn get_research_report(
    state: tauri::State<'_, AppState>,
    id: String,
) -> AppResult<ResearchReport> {
    let svc = Arc::clone(&state.reading_research);
    run_blocking(move || svc.get_research_report(&id)).await
}

#[tauri::command]
pub async fn start_reading_research(
    state: tauri::State<'_, AppState>,
    question: String,
    article_ids: Vec<String>,
) -> AppResult<TaskSnapshot> {
    let svc = Arc::clone(&state.reading_research);
    run_blocking(move || svc.start_research(question, article_ids)).await
}
