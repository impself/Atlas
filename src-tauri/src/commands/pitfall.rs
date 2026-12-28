//! 踩坑库相关的 Tauri Commands。

use std::sync::Arc;

use crate::AppState;
use crate::commands::run_blocking;
use crate::domain::{
    error::AppResult,
    harvest::Harvest,
    pitfall::{CreatePitfallInput, Pitfall, PitfallFilter, UpdatePitfallInput},
};

#[tauri::command]
pub async fn create_pitfall(
    state: tauri::State<'_, AppState>,
    input: CreatePitfallInput,
) -> AppResult<Pitfall> {
    let pitfalls = Arc::clone(&state.pitfalls);
    run_blocking(move || pitfalls.create(input)).await
}

#[tauri::command]
pub async fn get_pitfall(state: tauri::State<'_, AppState>, id: String) -> AppResult<Pitfall> {
    let pitfalls = Arc::clone(&state.pitfalls);
    run_blocking(move || pitfalls.get(&id)).await
}

#[tauri::command]
pub async fn list_pitfalls(
    state: tauri::State<'_, AppState>,
    filter: PitfallFilter,
) -> AppResult<Vec<Pitfall>> {
    let pitfalls = Arc::clone(&state.pitfalls);
    run_blocking(move || pitfalls.list(filter)).await
}

#[tauri::command]
pub async fn update_pitfall(
    state: tauri::State<'_, AppState>,
    id: String,
    input: UpdatePitfallInput,
) -> AppResult<Pitfall> {
    let pitfalls = Arc::clone(&state.pitfalls);
    run_blocking(move || pitfalls.update(&id, input)).await
}

#[tauri::command]
pub async fn delete_pitfall(state: tauri::State<'_, AppState>, id: String) -> AppResult<()> {
    let pitfalls = Arc::clone(&state.pitfalls);
    run_blocking(move || pitfalls.delete(&id)).await
}

#[tauri::command]
pub async fn extract_star_from_pitfall(
    state: tauri::State<'_, AppState>,
    pitfall_id: String,
    target_project_id: Option<String>,
) -> AppResult<Harvest> {
    let pitfalls = Arc::clone(&state.pitfalls);
    run_blocking(move || pitfalls.extract_star_harvest(&pitfall_id, target_project_id)).await
}
