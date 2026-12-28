//! 提示词管理 Tauri Commands。

use std::path::Path;

use crate::AppState;
use crate::domain::{
    error::AppResult,
    prompt::{
        CreatePromptCategoryInput, CreatePromptInput, Prompt, PromptCategory, PromptFilter,
        PromptImportResult, PromptTagStat, UpdatePromptCategoryInput, UpdatePromptInput,
    },
};

#[tauri::command]
pub fn create_prompt_category(
    state: tauri::State<'_, AppState>,
    input: CreatePromptCategoryInput,
) -> AppResult<PromptCategory> {
    state.prompts.create_category(input)
}

#[tauri::command]
pub fn list_prompt_categories(state: tauri::State<'_, AppState>) -> AppResult<Vec<PromptCategory>> {
    state.prompts.list_categories()
}

#[tauri::command]
pub fn update_prompt_category(
    state: tauri::State<'_, AppState>,
    id: String,
    input: UpdatePromptCategoryInput,
) -> AppResult<PromptCategory> {
    state.prompts.update_category(&id, input)
}

#[tauri::command]
pub fn delete_prompt_category(state: tauri::State<'_, AppState>, id: String) -> AppResult<()> {
    state.prompts.delete_category(&id)
}

#[tauri::command]
pub fn create_prompt(
    state: tauri::State<'_, AppState>,
    input: CreatePromptInput,
) -> AppResult<Prompt> {
    state.prompts.create_prompt(input)
}

#[tauri::command]
pub fn get_prompt(state: tauri::State<'_, AppState>, id: String) -> AppResult<Prompt> {
    state.prompts.get_prompt(&id)
}

#[tauri::command]
pub fn list_prompts(
    state: tauri::State<'_, AppState>,
    filter: PromptFilter,
) -> AppResult<Vec<Prompt>> {
    state.prompts.list_prompts(filter)
}

#[tauri::command]
pub fn list_prompt_tag_stats(state: tauri::State<'_, AppState>) -> AppResult<Vec<PromptTagStat>> {
    state.prompts.list_tag_stats()
}

#[tauri::command]
pub fn update_prompt(
    state: tauri::State<'_, AppState>,
    id: String,
    input: UpdatePromptInput,
) -> AppResult<Prompt> {
    state.prompts.update_prompt(&id, input)
}

#[tauri::command]
pub fn record_prompt_used(state: tauri::State<'_, AppState>, id: String) -> AppResult<Prompt> {
    state.prompts.record_prompt_used(&id)
}

#[tauri::command]
pub fn duplicate_prompt(state: tauri::State<'_, AppState>, id: String) -> AppResult<Prompt> {
    state.prompts.duplicate_prompt(&id)
}

#[tauri::command]
pub fn delete_prompt(state: tauri::State<'_, AppState>, id: String) -> AppResult<()> {
    state.prompts.delete_prompt(&id)
}

#[tauri::command]
pub fn import_prompt_vault_db(
    state: tauri::State<'_, AppState>,
    db_path: String,
) -> AppResult<PromptImportResult> {
    state
        .prompts
        .import_from_prompt_vault_db(Path::new(&db_path))
}
