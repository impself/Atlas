//! 踩坑库相关的 Tauri Commands。

use crate::AppState;
use crate::domain::{
    error::AppResult,
    harvest::Harvest,
    pitfall::{CreatePitfallInput, Pitfall, PitfallFilter, UpdatePitfallInput},
};

#[tauri::command]
pub fn create_pitfall(
    state: tauri::State<'_, AppState>,
    input: CreatePitfallInput,
) -> AppResult<Pitfall> {
    state.pitfalls.create(input)
}

#[tauri::command]
pub fn get_pitfall(state: tauri::State<'_, AppState>, id: String) -> AppResult<Pitfall> {
    state.pitfalls.get(&id)
}

#[tauri::command]
pub fn list_pitfalls(
    state: tauri::State<'_, AppState>,
    filter: PitfallFilter,
) -> AppResult<Vec<Pitfall>> {
    state.pitfalls.list(filter)
}

#[tauri::command]
pub fn update_pitfall(
    state: tauri::State<'_, AppState>,
    id: String,
    input: UpdatePitfallInput,
) -> AppResult<Pitfall> {
    state.pitfalls.update(&id, input)
}

#[tauri::command]
pub fn delete_pitfall(state: tauri::State<'_, AppState>, id: String) -> AppResult<()> {
    state.pitfalls.delete(&id)
}

#[tauri::command]
pub fn extract_star_from_pitfall(
    state: tauri::State<'_, AppState>,
    pitfall_id: String,
    target_project_id: Option<String>,
) -> AppResult<Harvest> {
    state
        .pitfalls
        .extract_star_harvest(&pitfall_id, target_project_id)
}
