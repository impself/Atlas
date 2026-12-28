//! 技术栈词典与项目绑定相关的 Tauri Commands。

use std::sync::Arc;

use crate::AppState;
use crate::commands::run_blocking;
use crate::domain::{
    error::AppResult,
    skill::{CreateSkillInput, Skill, SkillEvidence, SkillSummary, UpdateSkillInput},
};

#[tauri::command]
pub async fn create_skill(
    state: tauri::State<'_, AppState>,
    input: CreateSkillInput,
) -> AppResult<Skill> {
    let skills = Arc::clone(&state.skills);
    run_blocking(move || skills.create(input)).await
}

#[tauri::command]
pub async fn list_skills(state: tauri::State<'_, AppState>) -> AppResult<Vec<SkillSummary>> {
    let skills = Arc::clone(&state.skills);
    run_blocking(move || skills.list()).await
}

#[tauri::command]
pub async fn search_skills(
    state: tauri::State<'_, AppState>,
    query: String,
) -> AppResult<Vec<Skill>> {
    let skills = Arc::clone(&state.skills);
    run_blocking(move || skills.search_matching(&query)).await
}

#[tauri::command]
pub async fn get_skill_evidence(
    state: tauri::State<'_, AppState>,
    skill_id: String,
) -> AppResult<SkillEvidence> {
    let skills = Arc::clone(&state.skills);
    run_blocking(move || skills.get_evidence(&skill_id)).await
}

#[tauri::command]
pub async fn update_skill(
    state: tauri::State<'_, AppState>,
    id: String,
    input: UpdateSkillInput,
) -> AppResult<Skill> {
    let skills = Arc::clone(&state.skills);
    run_blocking(move || skills.update(&id, input)).await
}

#[tauri::command]
pub async fn delete_skill(state: tauri::State<'_, AppState>, id: String) -> AppResult<()> {
    let skills = Arc::clone(&state.skills);
    run_blocking(move || skills.delete(&id)).await
}

#[tauri::command]
pub async fn bind_skill_to_project(
    state: tauri::State<'_, AppState>,
    project_id: String,
    skill_id: String,
    role_note: String,
) -> AppResult<()> {
    let skills = Arc::clone(&state.skills);
    run_blocking(move || skills.bind_to_project(&project_id, &skill_id, &role_note)).await
}

#[tauri::command]
pub async fn create_and_bind_skill(
    state: tauri::State<'_, AppState>,
    project_id: String,
    name: String,
    role_note: String,
) -> AppResult<Skill> {
    let skills = Arc::clone(&state.skills);
    run_blocking(move || skills.create_and_bind_to_project(&project_id, &name, &role_note)).await
}

#[tauri::command]
pub async fn unbind_skill_from_project(
    state: tauri::State<'_, AppState>,
    project_id: String,
    skill_id: String,
) -> AppResult<()> {
    let skills = Arc::clone(&state.skills);
    run_blocking(move || skills.unbind_from_project(&project_id, &skill_id)).await
}

#[tauri::command]
pub async fn update_project_skill_note(
    state: tauri::State<'_, AppState>,
    project_id: String,
    skill_id: String,
    role_note: String,
) -> AppResult<()> {
    let skills = Arc::clone(&state.skills);
    run_blocking(move || skills.update_project_skill_note(&project_id, &skill_id, &role_note)).await
}

#[tauri::command]
pub async fn merge_skills(
    state: tauri::State<'_, AppState>,
    source_id: String,
    target_id: String,
) -> AppResult<Skill> {
    let skills = Arc::clone(&state.skills);
    run_blocking(move || skills.merge(&source_id, &target_id)).await
}
