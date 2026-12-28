//! 项目相关的 Tauri Commands。每个函数只取状态、转调 service，不附加逻辑。

use std::{path::Path, sync::Arc};

use crate::AppState;
use crate::commands::run_blocking;
use crate::domain::{
    error::AppResult,
    project::{CreateProjectInput, Project, ProjectCard, ProjectFilter, UpdateProjectInput},
    project_import::{ImportProjectFromFolderInput, ProjectFolderScan},
};
use crate::services::project_import_service;

#[tauri::command]
pub async fn create_project(
    state: tauri::State<'_, AppState>,
    input: CreateProjectInput,
) -> AppResult<Project> {
    let projects = Arc::clone(&state.projects);
    run_blocking(move || projects.create(input)).await
}

#[tauri::command]
pub async fn scan_project_folder(dir_path: String) -> AppResult<ProjectFolderScan> {
    run_blocking(move || project_import_service::scan_folder(Path::new(&dir_path))).await
}

#[tauri::command]
pub async fn import_project_from_folder(
    state: tauri::State<'_, AppState>,
    input: ImportProjectFromFolderInput,
) -> AppResult<Project> {
    let projects = Arc::clone(&state.projects);
    let skills = Arc::clone(&state.skills);
    run_blocking(move || project_import_service::import_from_folder(input, &projects, &skills))
        .await
}

#[tauri::command]
pub async fn get_project(state: tauri::State<'_, AppState>, id: String) -> AppResult<ProjectCard> {
    let projects = Arc::clone(&state.projects);
    run_blocking(move || projects.get(&id)).await
}

#[tauri::command]
pub async fn list_projects(state: tauri::State<'_, AppState>) -> AppResult<Vec<Project>> {
    let projects = Arc::clone(&state.projects);
    run_blocking(move || projects.list()).await
}

#[tauri::command]
pub async fn list_project_cards(
    state: tauri::State<'_, AppState>,
    filter: ProjectFilter,
) -> AppResult<Vec<ProjectCard>> {
    let projects = Arc::clone(&state.projects);
    run_blocking(move || projects.list_cards(filter)).await
}

#[tauri::command]
pub async fn update_project(
    state: tauri::State<'_, AppState>,
    id: String,
    input: UpdateProjectInput,
) -> AppResult<Project> {
    let projects = Arc::clone(&state.projects);
    run_blocking(move || projects.update(&id, input)).await
}

#[tauri::command]
pub async fn delete_project(state: tauri::State<'_, AppState>, id: String) -> AppResult<()> {
    let projects = Arc::clone(&state.projects);
    run_blocking(move || projects.delete(&id)).await
}
