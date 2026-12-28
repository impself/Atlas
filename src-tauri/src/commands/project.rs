//! 项目相关的 Tauri Commands。每个函数只取状态、转调 service，不附加逻辑。

use std::path::Path;

use crate::AppState;
use crate::domain::{
    error::AppResult,
    project::{CreateProjectInput, Project, ProjectCard, ProjectFilter, UpdateProjectInput},
    project_import::{ImportProjectFromFolderInput, ProjectFolderScan},
};
use crate::services::project_import_service;

#[tauri::command]
pub fn create_project(
    state: tauri::State<'_, AppState>,
    input: CreateProjectInput,
) -> AppResult<Project> {
    state.projects.create(input)
}

#[tauri::command]
pub fn scan_project_folder(dir_path: String) -> AppResult<ProjectFolderScan> {
    project_import_service::scan_folder(Path::new(&dir_path))
}

#[tauri::command]
pub fn import_project_from_folder(
    state: tauri::State<'_, AppState>,
    input: ImportProjectFromFolderInput,
) -> AppResult<Project> {
    project_import_service::import_from_folder(input, &state.projects, &state.skills)
}

#[tauri::command]
pub fn get_project(state: tauri::State<'_, AppState>, id: String) -> AppResult<ProjectCard> {
    state.projects.get(&id)
}

#[tauri::command]
pub fn list_projects(state: tauri::State<'_, AppState>) -> AppResult<Vec<Project>> {
    state.projects.list()
}

#[tauri::command]
pub fn list_project_cards(
    state: tauri::State<'_, AppState>,
    filter: ProjectFilter,
) -> AppResult<Vec<ProjectCard>> {
    state.projects.list_cards(filter)
}

#[tauri::command]
pub fn update_project(
    state: tauri::State<'_, AppState>,
    id: String,
    input: UpdateProjectInput,
) -> AppResult<Project> {
    state.projects.update(&id, input)
}

#[tauri::command]
pub fn delete_project(state: tauri::State<'_, AppState>, id: String) -> AppResult<()> {
    state.projects.delete(&id)
}
