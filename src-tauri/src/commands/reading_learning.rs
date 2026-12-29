//! 阶段 G：阅读笔记、实践验证记录、学习专题与个人画像 Tauri Commands。

use std::sync::Arc;

use crate::AppState;
use crate::commands::run_blocking;
use crate::domain::{
    error::AppResult,
    reading_ai::TaskSnapshot,
    reading_learning::{
        CreateReadingNoteInput, PracticeRun, ReaderInsight, ReaderProfileStats, ReadingNoteFilter,
        ReadingNoteItem, ReadingNotePage, ReadingTopicDetail, ReadingTopicSummary,
        SavePracticeRunInput, SaveReadingTopicInput, TopicReport, UpdateReadingNoteInput,
    },
};

#[tauri::command]
pub async fn list_reading_notes(
    state: tauri::State<'_, AppState>,
    filter: ReadingNoteFilter,
) -> AppResult<ReadingNotePage> {
    let svc = Arc::clone(&state.reading_learning);
    run_blocking(move || svc.list_reading_notes(filter)).await
}

#[tauri::command]
pub async fn create_reading_note(
    state: tauri::State<'_, AppState>,
    input: CreateReadingNoteInput,
) -> AppResult<ReadingNoteItem> {
    let svc = Arc::clone(&state.reading_learning);
    run_blocking(move || svc.create_reading_note(input)).await
}

#[tauri::command]
pub async fn update_reading_note(
    state: tauri::State<'_, AppState>,
    input: UpdateReadingNoteInput,
) -> AppResult<ReadingNoteItem> {
    let svc = Arc::clone(&state.reading_learning);
    run_blocking(move || svc.update_reading_note(input)).await
}

#[tauri::command]
pub async fn list_practice_runs(
    state: tauri::State<'_, AppState>,
    note_id: String,
) -> AppResult<Vec<PracticeRun>> {
    let svc = Arc::clone(&state.reading_learning);
    run_blocking(move || svc.list_practice_runs(&note_id)).await
}

#[tauri::command]
pub async fn save_practice_run(
    state: tauri::State<'_, AppState>,
    input: SavePracticeRunInput,
) -> AppResult<PracticeRun> {
    let svc = Arc::clone(&state.reading_learning);
    run_blocking(move || svc.save_practice_run(input)).await
}

#[tauri::command]
pub async fn delete_practice_run(state: tauri::State<'_, AppState>, id: String) -> AppResult<()> {
    let svc = Arc::clone(&state.reading_learning);
    run_blocking(move || svc.delete_practice_run(&id)).await
}

#[tauri::command]
pub async fn list_reading_topics(
    state: tauri::State<'_, AppState>,
    include_archived: bool,
) -> AppResult<Vec<ReadingTopicSummary>> {
    let svc = Arc::clone(&state.reading_learning);
    run_blocking(move || svc.list_topics(include_archived)).await
}

#[tauri::command]
pub async fn get_reading_topic(
    state: tauri::State<'_, AppState>,
    id: String,
) -> AppResult<ReadingTopicDetail> {
    let svc = Arc::clone(&state.reading_learning);
    run_blocking(move || svc.get_topic(&id)).await
}

#[tauri::command]
pub async fn save_reading_topic(
    state: tauri::State<'_, AppState>,
    input: SaveReadingTopicInput,
) -> AppResult<ReadingTopicDetail> {
    let svc = Arc::clone(&state.reading_learning);
    run_blocking(move || svc.save_topic(input)).await
}

#[tauri::command]
pub async fn add_article_to_topic(
    state: tauri::State<'_, AppState>,
    topic_id: String,
    article_id: String,
) -> AppResult<()> {
    let svc = Arc::clone(&state.reading_learning);
    run_blocking(move || svc.add_article_to_topic(&topic_id, &article_id)).await
}

#[tauri::command]
pub async fn remove_article_from_topic(
    state: tauri::State<'_, AppState>,
    topic_id: String,
    article_id: String,
) -> AppResult<()> {
    let svc = Arc::clone(&state.reading_learning);
    run_blocking(move || svc.remove_article_from_topic(&topic_id, &article_id)).await
}

#[tauri::command]
pub async fn add_note_to_topic(
    state: tauri::State<'_, AppState>,
    topic_id: String,
    note_id: String,
) -> AppResult<()> {
    let svc = Arc::clone(&state.reading_learning);
    run_blocking(move || svc.add_note_to_topic(&topic_id, &note_id)).await
}

#[tauri::command]
pub async fn remove_note_from_topic(
    state: tauri::State<'_, AppState>,
    topic_id: String,
    note_id: String,
) -> AppResult<()> {
    let svc = Arc::clone(&state.reading_learning);
    run_blocking(move || svc.remove_note_from_topic(&topic_id, &note_id)).await
}

#[tauri::command]
pub async fn delete_reading_topic(state: tauri::State<'_, AppState>, id: String) -> AppResult<()> {
    let svc = Arc::clone(&state.reading_learning);
    run_blocking(move || svc.delete_topic(&id)).await
}

#[tauri::command]
pub async fn list_topic_reports(
    state: tauri::State<'_, AppState>,
    topic_id: String,
) -> AppResult<Vec<TopicReport>> {
    let svc = Arc::clone(&state.reading_learning);
    run_blocking(move || svc.list_topic_reports(&topic_id)).await
}

#[tauri::command]
pub async fn start_topic_qa(
    state: tauri::State<'_, AppState>,
    topic_id: String,
    question: String,
) -> AppResult<TaskSnapshot> {
    let svc = Arc::clone(&state.reading_learning);
    run_blocking(move || svc.start_topic_qa(topic_id, question)).await
}

#[tauri::command]
pub async fn start_article_novelty(
    state: tauri::State<'_, AppState>,
    topic_id: String,
    target_article_id: String,
) -> AppResult<TaskSnapshot> {
    let svc = Arc::clone(&state.reading_learning);
    run_blocking(move || svc.start_article_novelty(topic_id, target_article_id)).await
}

#[tauri::command]
pub async fn get_reader_profile_stats(
    state: tauri::State<'_, AppState>,
) -> AppResult<ReaderProfileStats> {
    let svc = Arc::clone(&state.reading_learning);
    run_blocking(move || svc.get_profile_stats()).await
}

#[tauri::command]
pub async fn list_reader_insights(
    state: tauri::State<'_, AppState>,
) -> AppResult<Vec<ReaderInsight>> {
    let svc = Arc::clone(&state.reading_learning);
    run_blocking(move || svc.list_reader_insights()).await
}

#[tauri::command]
pub async fn start_reader_profile_insight(
    state: tauri::State<'_, AppState>,
) -> AppResult<TaskSnapshot> {
    let svc = Arc::clone(&state.reading_learning);
    run_blocking(move || svc.start_reader_profile_insight()).await
}
