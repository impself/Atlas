//! 项目多版本简历描述与 JD 定制生成的 Tauri Commands（极薄适配层）。

use std::sync::Arc;

use crate::AppState;
use crate::commands::run_blocking;
use crate::domain::{
    error::AppResult,
    resume::{
        GenerateResumeVariantsInput, GenerateResumeVariantsResult, ProjectResumeVariant,
        SaveResumeVariantInput, UpdateResumeVariantInput,
    },
};

#[tauri::command]
pub async fn list_project_resume_variants(
    state: tauri::State<'_, AppState>,
    project_id: String,
) -> AppResult<Vec<ProjectResumeVariant>> {
    let resumes = Arc::clone(&state.resume_variants);
    run_blocking(move || resumes.list(&project_id)).await
}

#[tauri::command]
pub async fn save_project_resume_variant(
    state: tauri::State<'_, AppState>,
    input: SaveResumeVariantInput,
) -> AppResult<ProjectResumeVariant> {
    let resumes = Arc::clone(&state.resume_variants);
    run_blocking(move || resumes.create(input)).await
}

#[tauri::command]
pub async fn update_project_resume_variant(
    state: tauri::State<'_, AppState>,
    id: String,
    input: UpdateResumeVariantInput,
) -> AppResult<ProjectResumeVariant> {
    let resumes = Arc::clone(&state.resume_variants);
    run_blocking(move || resumes.update(&id, input)).await
}

#[tauri::command]
pub async fn set_active_project_resume_variant(
    state: tauri::State<'_, AppState>,
    id: String,
) -> AppResult<ProjectResumeVariant> {
    let resumes = Arc::clone(&state.resume_variants);
    run_blocking(move || resumes.set_active(&id)).await
}

#[tauri::command]
pub async fn delete_project_resume_variant(
    state: tauri::State<'_, AppState>,
    id: String,
) -> AppResult<()> {
    let resumes = Arc::clone(&state.resume_variants);
    run_blocking(move || resumes.delete(&id)).await
}

#[tauri::command]
pub async fn ai_generate_project_resume_variants(
    state: tauri::State<'_, AppState>,
    input: GenerateResumeVariantsInput,
) -> AppResult<GenerateResumeVariantsResult> {
    let resumes = Arc::clone(&state.resume_variants);
    let ai = Arc::clone(&state.ai);
    let projects = Arc::clone(&state.projects);
    let decisions = Arc::clone(&state.decisions);
    let pitfalls = Arc::clone(&state.pitfalls);
    let harvests = Arc::clone(&state.harvests);
    run_blocking(move || {
        resumes.generate_variants(input, &ai, &projects, &decisions, &pitfalls, &harvests)
    })
    .await
}
