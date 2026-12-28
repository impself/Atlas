//! 个人知识库相关的 Tauri Commands。

use std::path::Path;

use crate::AppState;
use crate::domain::{
    error::AppResult,
    kb::{
        CreateKbFolderInput, CreateKbNoteInput, KbExportResult, KbFolder, KbImportResult, KbNote,
        KbNoteFilter, UpdateKbFolderInput, UpdateKbNoteInput,
    },
};

#[tauri::command]
pub fn create_kb_folder(
    state: tauri::State<'_, AppState>,
    input: CreateKbFolderInput,
) -> AppResult<KbFolder> {
    state.kb.create_folder(input)
}

#[tauri::command]
pub fn list_kb_folders(state: tauri::State<'_, AppState>) -> AppResult<Vec<KbFolder>> {
    state.kb.list_folders()
}

#[tauri::command]
pub fn update_kb_folder(
    state: tauri::State<'_, AppState>,
    id: String,
    input: UpdateKbFolderInput,
) -> AppResult<KbFolder> {
    state.kb.update_folder(&id, input)
}

#[tauri::command]
pub fn delete_kb_folder(state: tauri::State<'_, AppState>, id: String) -> AppResult<()> {
    state.kb.delete_folder(&id)
}

#[tauri::command]
pub fn create_kb_note(
    state: tauri::State<'_, AppState>,
    input: CreateKbNoteInput,
) -> AppResult<KbNote> {
    state.kb.create_note(input)
}

#[tauri::command]
pub fn get_kb_note(state: tauri::State<'_, AppState>, id: String) -> AppResult<KbNote> {
    state.kb.get_note(&id)
}

#[tauri::command]
pub fn mark_kb_note_accessed(state: tauri::State<'_, AppState>, id: String) -> AppResult<()> {
    state.kb.mark_note_accessed(&id)
}

#[tauri::command]
pub fn list_kb_notes(
    state: tauri::State<'_, AppState>,
    filter: KbNoteFilter,
) -> AppResult<Vec<KbNote>> {
    state.kb.list_notes(filter)
}

#[tauri::command]
pub fn update_kb_note(
    state: tauri::State<'_, AppState>,
    id: String,
    input: UpdateKbNoteInput,
) -> AppResult<KbNote> {
    state.kb.update_note(&id, input)
}

#[tauri::command]
pub fn delete_kb_note(state: tauri::State<'_, AppState>, id: String) -> AppResult<()> {
    state.kb.delete_note(&id)
}

#[tauri::command]
pub fn import_kb_markdown_file(
    state: tauri::State<'_, AppState>,
    file_path: String,
    target_folder_id: Option<String>,
) -> AppResult<KbImportResult> {
    state
        .kb
        .import_markdown_file(Path::new(&file_path), target_folder_id)
}

#[tauri::command]
pub fn import_kb_markdown_dir(
    state: tauri::State<'_, AppState>,
    dir_path: String,
    target_folder_id: Option<String>,
) -> AppResult<KbImportResult> {
    state
        .kb
        .import_markdown_dir(Path::new(&dir_path), target_folder_id)
}

#[tauri::command]
pub fn export_kb_note_markdown(
    state: tauri::State<'_, AppState>,
    note_id: String,
    dest_path: String,
    include_assets: bool,
) -> AppResult<KbExportResult> {
    state
        .kb
        .export_note_markdown(&note_id, Path::new(&dest_path), include_assets)
}

#[tauri::command]
pub fn export_kb_folder_markdown(
    state: tauri::State<'_, AppState>,
    folder_id: Option<String>,
    dest_dir: String,
) -> AppResult<KbExportResult> {
    state
        .kb
        .export_folder_markdown(folder_id, Path::new(&dest_dir))
}
