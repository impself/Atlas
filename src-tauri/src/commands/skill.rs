//! 技术栈词典与项目绑定相关的 Tauri Commands。

use crate::AppState;
use crate::domain::{
    error::AppResult,
    skill::{CreateSkillInput, Skill, SkillEvidence, SkillSummary, UpdateSkillInput},
};

#[tauri::command]
pub fn create_skill(
    state: tauri::State<'_, AppState>,
    input: CreateSkillInput,
) -> AppResult<Skill> {
    state.skills.create(input)
}

#[tauri::command]
pub fn list_skills(state: tauri::State<'_, AppState>) -> AppResult<Vec<SkillSummary>> {
    state.skills.list()
}

#[tauri::command]
pub fn search_skills(state: tauri::State<'_, AppState>, query: String) -> AppResult<Vec<Skill>> {
    state.skills.search_matching(&query)
}

#[tauri::command]
pub fn get_skill_evidence(
    state: tauri::State<'_, AppState>,
    skill_id: String,
) -> AppResult<SkillEvidence> {
    state.skills.get_evidence(&skill_id)
}

#[tauri::command]
pub fn update_skill(
    state: tauri::State<'_, AppState>,
    id: String,
    input: UpdateSkillInput,
) -> AppResult<Skill> {
    state.skills.update(&id, input)
}

#[tauri::command]
pub fn delete_skill(state: tauri::State<'_, AppState>, id: String) -> AppResult<()> {
    state.skills.delete(&id)
}

#[tauri::command]
pub fn bind_skill_to_project(
    state: tauri::State<'_, AppState>,
    project_id: String,
    skill_id: String,
    role_note: String,
) -> AppResult<()> {
    state
        .skills
        .bind_to_project(&project_id, &skill_id, &role_note)
}

#[tauri::command]
pub fn create_and_bind_skill(
    state: tauri::State<'_, AppState>,
    project_id: String,
    name: String,
    role_note: String,
) -> AppResult<Skill> {
    state
        .skills
        .create_and_bind_to_project(&project_id, &name, &role_note)
}

#[tauri::command]
pub fn unbind_skill_from_project(
    state: tauri::State<'_, AppState>,
    project_id: String,
    skill_id: String,
) -> AppResult<()> {
    state.skills.unbind_from_project(&project_id, &skill_id)
}

#[tauri::command]
pub fn update_project_skill_note(
    state: tauri::State<'_, AppState>,
    project_id: String,
    skill_id: String,
    role_note: String,
) -> AppResult<()> {
    state
        .skills
        .update_project_skill_note(&project_id, &skill_id, &role_note)
}

#[tauri::command]
pub fn merge_skills(
    state: tauri::State<'_, AppState>,
    source_id: String,
    target_id: String,
) -> AppResult<Skill> {
    state.skills.merge(&source_id, &target_id)
}
