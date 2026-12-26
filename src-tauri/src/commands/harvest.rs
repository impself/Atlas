//! 收获与里程碑（STAR）相关的 Tauri Commands。

use crate::AppState;
use crate::domain::{
    error::AppResult,
    harvest::{CreateHarvestInput, Harvest, HarvestKind, UpdateHarvestInput},
};

#[tauri::command]
pub fn create_harvest(
    state: tauri::State<'_, AppState>,
    input: CreateHarvestInput,
) -> AppResult<Harvest> {
    state.harvests.create(input)
}

#[tauri::command]
pub fn get_harvest(state: tauri::State<'_, AppState>, id: String) -> AppResult<Harvest> {
    state.harvests.get(&id)
}

#[tauri::command]
pub fn list_harvests(
    state: tauri::State<'_, AppState>,
    project_id: String,
    kind: Option<HarvestKind>,
) -> AppResult<Vec<Harvest>> {
    state.harvests.list_for_project(&project_id, kind)
}

#[tauri::command]
pub fn update_harvest(
    state: tauri::State<'_, AppState>,
    id: String,
    input: UpdateHarvestInput,
) -> AppResult<Harvest> {
    state.harvests.update(&id, input)
}

#[tauri::command]
pub fn delete_harvest(state: tauri::State<'_, AppState>, id: String) -> AppResult<()> {
    state.harvests.delete(&id)
}
