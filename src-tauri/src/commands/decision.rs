//! 轻量 MADR 架构决策相关的 Tauri Commands。

use std::sync::Arc;

use crate::AppState;
use crate::commands::run_blocking;
use crate::domain::{
    decision::{CreateDecisionInput, Decision, UpdateDecisionInput},
    error::AppResult,
    harvest::Harvest,
};

#[tauri::command]
pub async fn create_decision(
    state: tauri::State<'_, AppState>,
    input: CreateDecisionInput,
) -> AppResult<Decision> {
    let decisions = Arc::clone(&state.decisions);
    run_blocking(move || decisions.create(input)).await
}

#[tauri::command]
pub async fn get_decision(state: tauri::State<'_, AppState>, id: String) -> AppResult<Decision> {
    let decisions = Arc::clone(&state.decisions);
    run_blocking(move || decisions.get(&id)).await
}

#[tauri::command]
pub async fn list_decisions(
    state: tauri::State<'_, AppState>,
    project_id: String,
) -> AppResult<Vec<Decision>> {
    let decisions = Arc::clone(&state.decisions);
    run_blocking(move || decisions.list_for_project(&project_id)).await
}

#[tauri::command]
pub async fn update_decision(
    state: tauri::State<'_, AppState>,
    id: String,
    input: UpdateDecisionInput,
) -> AppResult<Decision> {
    let decisions = Arc::clone(&state.decisions);
    run_blocking(move || decisions.update(&id, input)).await
}

#[tauri::command]
pub async fn delete_decision(state: tauri::State<'_, AppState>, id: String) -> AppResult<()> {
    let decisions = Arc::clone(&state.decisions);
    run_blocking(move || decisions.delete(&id)).await
}

#[tauri::command]
pub async fn extract_star_from_decision(
    state: tauri::State<'_, AppState>,
    decision_id: String,
) -> AppResult<Harvest> {
    let decisions = Arc::clone(&state.decisions);
    run_blocking(move || decisions.extract_star_harvest(&decision_id)).await
}
