//! 收获与里程碑（STAR）相关的 Tauri Commands。

use std::sync::Arc;

use crate::AppState;
use crate::commands::run_blocking;
use crate::domain::{
    error::AppResult,
    harvest::{CreateHarvestInput, Harvest, HarvestKind, UpdateHarvestInput},
};

#[tauri::command]
pub async fn create_harvest(
    state: tauri::State<'_, AppState>,
    input: CreateHarvestInput,
) -> AppResult<Harvest> {
    let harvests = Arc::clone(&state.harvests);
    run_blocking(move || harvests.create(input)).await
}

#[tauri::command]
pub async fn get_harvest(state: tauri::State<'_, AppState>, id: String) -> AppResult<Harvest> {
    let harvests = Arc::clone(&state.harvests);
    run_blocking(move || harvests.get(&id)).await
}

#[tauri::command]
pub async fn list_harvests(
    state: tauri::State<'_, AppState>,
    project_id: String,
    kind: Option<HarvestKind>,
) -> AppResult<Vec<Harvest>> {
    let harvests = Arc::clone(&state.harvests);
    run_blocking(move || harvests.list_for_project(&project_id, kind)).await
}

#[tauri::command]
pub async fn update_harvest(
    state: tauri::State<'_, AppState>,
    id: String,
    input: UpdateHarvestInput,
) -> AppResult<Harvest> {
    let harvests = Arc::clone(&state.harvests);
    run_blocking(move || harvests.update(&id, input)).await
}

#[tauri::command]
pub async fn delete_harvest(state: tauri::State<'_, AppState>, id: String) -> AppResult<()> {
    let harvests = Arc::clone(&state.harvests);
    run_blocking(move || harvests.delete(&id)).await
}
