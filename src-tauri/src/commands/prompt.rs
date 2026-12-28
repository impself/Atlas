//! 提示词管理 Tauri Commands。

use std::{path::Path, sync::Arc};

use crate::AppState;
use crate::commands::run_blocking;
use crate::domain::{
    error::AppResult,
    prompt::{
        CreatePromptCategoryInput, CreatePromptInput, Prompt, PromptCategory, PromptFilter,
        PromptImportResult, PromptTagStat, UpdatePromptCategoryInput, UpdatePromptInput,
    },
};

#[tauri::command]
pub async fn create_prompt_category(
    state: tauri::State<'_, AppState>,
    input: CreatePromptCategoryInput,
) -> AppResult<PromptCategory> {
    let prompts = Arc::clone(&state.prompts);
    run_blocking(move || prompts.create_category(input)).await
}

#[tauri::command]
pub async fn list_prompt_categories(
    state: tauri::State<'_, AppState>,
) -> AppResult<Vec<PromptCategory>> {
    let prompts = Arc::clone(&state.prompts);
    run_blocking(move || prompts.list_categories()).await
}

#[tauri::command]
pub async fn update_prompt_category(
    state: tauri::State<'_, AppState>,
    id: String,
    input: UpdatePromptCategoryInput,
) -> AppResult<PromptCategory> {
    let prompts = Arc::clone(&state.prompts);
    run_blocking(move || prompts.update_category(&id, input)).await
}

#[tauri::command]
pub async fn delete_prompt_category(
    state: tauri::State<'_, AppState>,
    id: String,
) -> AppResult<()> {
    let prompts = Arc::clone(&state.prompts);
    run_blocking(move || prompts.delete_category(&id)).await
}

#[tauri::command]
pub async fn create_prompt(
    state: tauri::State<'_, AppState>,
    input: CreatePromptInput,
) -> AppResult<Prompt> {
    let prompts = Arc::clone(&state.prompts);
    run_blocking(move || prompts.create_prompt(input)).await
}

#[tauri::command]
pub async fn get_prompt(state: tauri::State<'_, AppState>, id: String) -> AppResult<Prompt> {
    let prompts = Arc::clone(&state.prompts);
    run_blocking(move || prompts.get_prompt(&id)).await
}

#[tauri::command]
pub async fn list_prompts(
    state: tauri::State<'_, AppState>,
    filter: PromptFilter,
) -> AppResult<Vec<Prompt>> {
    let prompts = Arc::clone(&state.prompts);
    run_blocking(move || prompts.list_prompts(filter)).await
}

#[tauri::command]
pub async fn list_prompt_tag_stats(
    state: tauri::State<'_, AppState>,
) -> AppResult<Vec<PromptTagStat>> {
    let prompts = Arc::clone(&state.prompts);
    run_blocking(move || prompts.list_tag_stats()).await
}

#[tauri::command]
pub async fn update_prompt(
    state: tauri::State<'_, AppState>,
    id: String,
    input: UpdatePromptInput,
) -> AppResult<Prompt> {
    let prompts = Arc::clone(&state.prompts);
    run_blocking(move || prompts.update_prompt(&id, input)).await
}

#[tauri::command]
pub async fn record_prompt_used(
    state: tauri::State<'_, AppState>,
    id: String,
) -> AppResult<Prompt> {
    let prompts = Arc::clone(&state.prompts);
    run_blocking(move || prompts.record_prompt_used(&id)).await
}

#[tauri::command]
pub async fn duplicate_prompt(state: tauri::State<'_, AppState>, id: String) -> AppResult<Prompt> {
    let prompts = Arc::clone(&state.prompts);
    run_blocking(move || prompts.duplicate_prompt(&id)).await
}

#[tauri::command]
pub async fn delete_prompt(state: tauri::State<'_, AppState>, id: String) -> AppResult<()> {
    let prompts = Arc::clone(&state.prompts);
    run_blocking(move || prompts.delete_prompt(&id)).await
}

#[tauri::command]
pub async fn import_prompt_vault_db(
    state: tauri::State<'_, AppState>,
    db_path: String,
) -> AppResult<PromptImportResult> {
    let prompts = Arc::clone(&state.prompts);
    run_blocking(move || prompts.import_from_prompt_vault_db(Path::new(&db_path))).await
}
