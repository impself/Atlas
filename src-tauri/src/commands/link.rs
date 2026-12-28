//! 项目与知识库互联 Tauri Commands（C1–C3）。

use std::sync::Arc;

use crate::AppState;
use crate::commands::run_blocking;
use crate::domain::{
    error::AppResult,
    kb::KbNote,
    link::{LinkedNoteRef, NoteBacklinks, NoteLinkSourceType},
};

#[tauri::command]
pub async fn add_note_reference(
    state: tauri::State<'_, AppState>,
    source_type: NoteLinkSourceType,
    source_id: String,
    note_id: String,
) -> AppResult<()> {
    let links = Arc::clone(&state.links);
    run_blocking(move || links.add_note_reference(source_type, &source_id, &note_id)).await
}

#[tauri::command]
pub async fn remove_note_reference(
    state: tauri::State<'_, AppState>,
    source_type: NoteLinkSourceType,
    source_id: String,
    note_id: String,
) -> AppResult<()> {
    let links = Arc::clone(&state.links);
    run_blocking(move || links.remove_note_reference(source_type, &source_id, &note_id)).await
}

#[tauri::command]
pub async fn list_referenced_notes(
    state: tauri::State<'_, AppState>,
    source_type: NoteLinkSourceType,
    source_id: String,
) -> AppResult<Vec<LinkedNoteRef>> {
    let links = Arc::clone(&state.links);
    run_blocking(move || links.list_referenced_notes(source_type, &source_id)).await
}

#[tauri::command]
pub async fn get_note_backlinks(
    state: tauri::State<'_, AppState>,
    note_id: String,
) -> AppResult<NoteBacklinks> {
    let links = Arc::clone(&state.links);
    run_blocking(move || links.get_note_backlinks(&note_id)).await
}

#[tauri::command]
pub async fn extract_note_from_pitfall(
    state: tauri::State<'_, AppState>,
    pitfall_id: String,
    target_folder_id: Option<String>,
    custom_title: Option<String>,
) -> AppResult<KbNote> {
    let links = Arc::clone(&state.links);
    run_blocking(move || {
        links.extract_note_from_pitfall(&pitfall_id, target_folder_id, custom_title)
    })
    .await
}

#[tauri::command]
pub async fn list_derived_notes_from_pitfall(
    state: tauri::State<'_, AppState>,
    pitfall_id: String,
) -> AppResult<Vec<LinkedNoteRef>> {
    let links = Arc::clone(&state.links);
    run_blocking(move || links.list_derived_notes_from_pitfall(&pitfall_id)).await
}
