//! 轻量 MADR 架构决策相关的 Tauri Commands。

use crate::AppState;
use crate::domain::{
    decision::{CreateDecisionInput, Decision, UpdateDecisionInput},
    error::AppResult,
    harvest::Harvest,
};

#[tauri::command]
pub fn create_decision(
    state: tauri::State<'_, AppState>,
    input: CreateDecisionInput,
) -> AppResult<Decision> {
    state.decisions.create(input)
}

#[tauri::command]
pub fn get_decision(state: tauri::State<'_, AppState>, id: String) -> AppResult<Decision> {
    state.decisions.get(&id)
}

#[tauri::command]
pub fn list_decisions(
    state: tauri::State<'_, AppState>,
    project_id: String,
) -> AppResult<Vec<Decision>> {
    state.decisions.list_for_project(&project_id)
}

#[tauri::command]
pub fn update_decision(
    state: tauri::State<'_, AppState>,
    id: String,
    input: UpdateDecisionInput,
) -> AppResult<Decision> {
    state.decisions.update(&id, input)
}

#[tauri::command]
pub fn delete_decision(state: tauri::State<'_, AppState>, id: String) -> AppResult<()> {
    state.decisions.delete(&id)
}

#[tauri::command]
pub fn extract_star_from_decision(
    state: tauri::State<'_, AppState>,
    decision_id: String,
) -> AppResult<Harvest> {
    state.decisions.extract_star_harvest(&decision_id)
}
