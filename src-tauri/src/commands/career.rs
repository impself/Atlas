//! 求职投递与知识库面经联动的 Tauri Commands（极薄适配层）。

use std::sync::Arc;

use crate::AppState;
use crate::commands::run_blocking;
use crate::domain::{
    career::{
        ApplicationProjectBindingInput, CreateInterviewRoundInput, CreateJobApplicationInput,
        JobApplicationDetail, JobApplicationFilter, JobApplicationSummary, JobInterviewRoundView,
        ProjectApplicationBacklink, UpdateInterviewRoundInput, UpdateJobApplicationInput,
    },
    error::AppResult,
    kb::KbNote,
};

#[tauri::command]
pub async fn list_job_applications(
    state: tauri::State<'_, AppState>,
    filter: JobApplicationFilter,
) -> AppResult<Vec<JobApplicationSummary>> {
    let career = Arc::clone(&state.career);
    run_blocking(move || career.list_applications(filter)).await
}

#[tauri::command]
pub async fn get_job_application(
    state: tauri::State<'_, AppState>,
    id: String,
) -> AppResult<JobApplicationDetail> {
    let career = Arc::clone(&state.career);
    run_blocking(move || career.get_application(&id)).await
}

#[tauri::command]
pub async fn create_job_application(
    state: tauri::State<'_, AppState>,
    input: CreateJobApplicationInput,
) -> AppResult<JobApplicationDetail> {
    let career = Arc::clone(&state.career);
    run_blocking(move || career.create_application(input)).await
}

#[tauri::command]
pub async fn update_job_application(
    state: tauri::State<'_, AppState>,
    id: String,
    input: UpdateJobApplicationInput,
) -> AppResult<JobApplicationDetail> {
    let career = Arc::clone(&state.career);
    run_blocking(move || career.update_application(&id, input)).await
}

#[tauri::command]
pub async fn set_job_application_projects(
    state: tauri::State<'_, AppState>,
    application_id: String,
    projects: Vec<ApplicationProjectBindingInput>,
) -> AppResult<JobApplicationDetail> {
    let career = Arc::clone(&state.career);
    run_blocking(move || career.set_application_projects(&application_id, projects)).await
}

#[tauri::command]
pub async fn delete_job_application(
    state: tauri::State<'_, AppState>,
    id: String,
) -> AppResult<()> {
    let career = Arc::clone(&state.career);
    run_blocking(move || career.delete_application(&id)).await
}

#[tauri::command]
pub async fn create_interview_round(
    state: tauri::State<'_, AppState>,
    input: CreateInterviewRoundInput,
) -> AppResult<JobInterviewRoundView> {
    let career = Arc::clone(&state.career);
    run_blocking(move || career.create_interview_round(input)).await
}

#[tauri::command]
pub async fn update_interview_round(
    state: tauri::State<'_, AppState>,
    id: String,
    input: UpdateInterviewRoundInput,
) -> AppResult<JobInterviewRoundView> {
    let career = Arc::clone(&state.career);
    run_blocking(move || career.update_interview_round(&id, input)).await
}

#[tauri::command]
pub async fn delete_interview_round(
    state: tauri::State<'_, AppState>,
    id: String,
) -> AppResult<()> {
    let career = Arc::clone(&state.career);
    run_blocking(move || career.delete_interview_round(&id)).await
}

#[tauri::command]
pub async fn create_round_interview_note(
    state: tauri::State<'_, AppState>,
    round_id: String,
    custom_title: Option<String>,
) -> AppResult<KbNote> {
    let career = Arc::clone(&state.career);
    run_blocking(move || career.create_round_interview_note(&round_id, custom_title)).await
}

#[tauri::command]
pub async fn bind_round_existing_note(
    state: tauri::State<'_, AppState>,
    round_id: String,
    note_id: String,
) -> AppResult<JobInterviewRoundView> {
    let career = Arc::clone(&state.career);
    run_blocking(move || career.bind_round_existing_note(&round_id, &note_id)).await
}

#[tauri::command]
pub async fn unbind_round_note(
    state: tauri::State<'_, AppState>,
    round_id: String,
) -> AppResult<JobInterviewRoundView> {
    let career = Arc::clone(&state.career);
    run_blocking(move || career.unbind_round_note(&round_id)).await
}

#[tauri::command]
pub async fn list_project_applications(
    state: tauri::State<'_, AppState>,
    project_id: String,
) -> AppResult<Vec<ProjectApplicationBacklink>> {
    let career = Arc::clone(&state.career);
    run_blocking(move || career.list_project_applications(&project_id)).await
}
