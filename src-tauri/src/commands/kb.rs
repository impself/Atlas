//! 个人知识库相关的 Tauri Commands。

use std::{path::Path, sync::Arc};

use crate::AppState;
use crate::commands::run_blocking;
use crate::domain::{
    error::AppResult,
    kb::{
        CreateKbFolderInput, CreateKbNoteInput, KbExportResult, KbFolder, KbImportResult, KbNote,
        KbNoteFilter, UpdateKbFolderInput, UpdateKbNoteInput,
    },
};

#[tauri::command]
pub async fn create_kb_folder(
    state: tauri::State<'_, AppState>,
    input: CreateKbFolderInput,
) -> AppResult<KbFolder> {
    let kb = Arc::clone(&state.kb);
    run_blocking(move || kb.create_folder(input)).await
}

#[tauri::command]
pub async fn list_kb_folders(state: tauri::State<'_, AppState>) -> AppResult<Vec<KbFolder>> {
    let kb = Arc::clone(&state.kb);
    run_blocking(move || kb.list_folders()).await
}

#[tauri::command]
pub async fn update_kb_folder(
    state: tauri::State<'_, AppState>,
    id: String,
    input: UpdateKbFolderInput,
) -> AppResult<KbFolder> {
    let kb = Arc::clone(&state.kb);
    run_blocking(move || kb.update_folder(&id, input)).await
}

#[tauri::command]
pub async fn delete_kb_folder(state: tauri::State<'_, AppState>, id: String) -> AppResult<()> {
    let kb = Arc::clone(&state.kb);
    run_blocking(move || kb.delete_folder(&id)).await
}

#[tauri::command]
pub async fn create_kb_note(
    state: tauri::State<'_, AppState>,
    input: CreateKbNoteInput,
) -> AppResult<KbNote> {
    let kb = Arc::clone(&state.kb);
    run_blocking(move || kb.create_note(input)).await
}

#[tauri::command]
pub async fn get_kb_note(state: tauri::State<'_, AppState>, id: String) -> AppResult<KbNote> {
    let kb = Arc::clone(&state.kb);
    run_blocking(move || kb.get_note(&id)).await
}

#[tauri::command]
pub async fn mark_kb_note_accessed(state: tauri::State<'_, AppState>, id: String) -> AppResult<()> {
    let kb = Arc::clone(&state.kb);
    run_blocking(move || kb.mark_note_accessed(&id)).await
}

#[tauri::command]
pub async fn list_kb_notes(
    state: tauri::State<'_, AppState>,
    filter: KbNoteFilter,
) -> AppResult<Vec<KbNote>> {
    let kb = Arc::clone(&state.kb);
    run_blocking(move || kb.list_notes(filter)).await
}

#[tauri::command]
pub async fn update_kb_note(
    state: tauri::State<'_, AppState>,
    id: String,
    input: UpdateKbNoteInput,
) -> AppResult<KbNote> {
    let kb = Arc::clone(&state.kb);
    run_blocking(move || kb.update_note(&id, input)).await
}

#[tauri::command]
pub async fn delete_kb_note(state: tauri::State<'_, AppState>, id: String) -> AppResult<()> {
    let kb = Arc::clone(&state.kb);
    run_blocking(move || kb.delete_note(&id)).await
}

#[tauri::command]
pub async fn import_kb_markdown_file(
    state: tauri::State<'_, AppState>,
    file_path: String,
    target_folder_id: Option<String>,
) -> AppResult<KbImportResult> {
    let kb = Arc::clone(&state.kb);
    run_blocking(move || kb.import_markdown_file(Path::new(&file_path), target_folder_id)).await
}

#[tauri::command]
pub async fn import_kb_markdown_dir(
    state: tauri::State<'_, AppState>,
    dir_path: String,
    target_folder_id: Option<String>,
) -> AppResult<KbImportResult> {
    let kb = Arc::clone(&state.kb);
    run_blocking(move || kb.import_markdown_dir(Path::new(&dir_path), target_folder_id)).await
}

#[tauri::command]
pub async fn export_kb_note_markdown(
    state: tauri::State<'_, AppState>,
    note_id: String,
    dest_path: String,
    include_assets: bool,
) -> AppResult<KbExportResult> {
    let kb = Arc::clone(&state.kb);
    run_blocking(move || kb.export_note_markdown(&note_id, Path::new(&dest_path), include_assets))
        .await
}

#[tauri::command]
pub async fn export_kb_folder_markdown(
    state: tauri::State<'_, AppState>,
    folder_id: Option<String>,
    dest_dir: String,
) -> AppResult<KbExportResult> {
    let kb = Arc::clone(&state.kb);
    run_blocking(move || kb.export_folder_markdown(folder_id, Path::new(&dest_dir))).await
}
