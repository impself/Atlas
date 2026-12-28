//! 项目与知识库互联 Tauri Commands（C1–C3）。

use crate::AppState;
use crate::domain::{
    error::AppResult,
    kb::KbNote,
    link::{LinkedNoteRef, NoteBacklinks, NoteLinkSourceType},
};

#[tauri::command]
pub fn add_note_reference(
    state: tauri::State<'_, AppState>,
    source_type: NoteLinkSourceType,
    source_id: String,
    note_id: String,
) -> AppResult<()> {
    state
        .links
        .add_note_reference(source_type, &source_id, &note_id)
}

#[tauri::command]
pub fn remove_note_reference(
    state: tauri::State<'_, AppState>,
    source_type: NoteLinkSourceType,
    source_id: String,
    note_id: String,
) -> AppResult<()> {
    state
        .links
        .remove_note_reference(source_type, &source_id, &note_id)
}

#[tauri::command]
pub fn list_referenced_notes(
    state: tauri::State<'_, AppState>,
    source_type: NoteLinkSourceType,
    source_id: String,
) -> AppResult<Vec<LinkedNoteRef>> {
    state.links.list_referenced_notes(source_type, &source_id)
}

#[tauri::command]
pub fn get_note_backlinks(
    state: tauri::State<'_, AppState>,
    note_id: String,
) -> AppResult<NoteBacklinks> {
    state.links.get_note_backlinks(&note_id)
}

#[tauri::command]
pub fn extract_note_from_pitfall(
    state: tauri::State<'_, AppState>,
    pitfall_id: String,
    target_folder_id: Option<String>,
    custom_title: Option<String>,
) -> AppResult<KbNote> {
    state
        .links
        .extract_note_from_pitfall(&pitfall_id, target_folder_id, custom_title)
}

#[tauri::command]
pub fn list_derived_notes_from_pitfall(
    state: tauri::State<'_, AppState>,
    pitfall_id: String,
) -> AppResult<Vec<LinkedNoteRef>> {
    state.links.list_derived_notes_from_pitfall(&pitfall_id)
}
