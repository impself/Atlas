//! 项目相关的 Tauri Commands。每个函数只取状态、转调 service，不附加逻辑。

use crate::AppState;
use crate::domain::{
    error::AppResult,
    project::{CreateProjectInput, Project},
};

#[tauri::command]
pub fn create_project(
    state: tauri::State<'_, AppState>,
    input: CreateProjectInput,
) -> AppResult<Project> {
    state.projects.create(input)
}

#[tauri::command]
pub fn list_projects(state: tauri::State<'_, AppState>) -> AppResult<Vec<Project>> {
    state.projects.list()
}
