//! AI 辅助分析 Tauri Commands。
//! 所有配置读写与网络推理均脱离 UI 线程异步执行，防止界面卡顿。

use std::sync::Arc;

use crate::AppState;
use crate::commands::run_blocking;
use crate::domain::{
    ai::{
        AiConfigView, AiHarvestPolish, AiInterviewReview, AiNoteAnalysis, AiPitfallAnalysis,
        AiProjectAnalysis, AiPromptOptimize, AiTestResult, SaveAiConfigInput,
    },
    error::AppResult,
};

#[tauri::command]
pub async fn get_ai_config(state: tauri::State<'_, AppState>) -> AppResult<AiConfigView> {
    let ai = Arc::clone(&state.ai);
    run_blocking(move || Ok(ai.get_config())).await
}

#[tauri::command]
pub async fn save_ai_config(
    state: tauri::State<'_, AppState>,
    input: SaveAiConfigInput,
) -> AppResult<AiConfigView> {
    let ai = Arc::clone(&state.ai);
    run_blocking(move || ai.save_config(input)).await
}

#[tauri::command]
pub async fn test_ai_connection(state: tauri::State<'_, AppState>) -> AppResult<AiTestResult> {
    let ai = Arc::clone(&state.ai);
    run_blocking(move || ai.test_connection()).await
}

#[tauri::command]
pub async fn ai_analyze_project(
    state: tauri::State<'_, AppState>,
    project_id: String,
    include_local_docs: bool,
) -> AppResult<AiProjectAnalysis> {
    let ai = Arc::clone(&state.ai);
    let projects = Arc::clone(&state.projects);
    run_blocking(move || ai.analyze_project(&project_id, include_local_docs, &projects)).await
}

#[tauri::command]
pub async fn ai_analyze_pitfall(
    state: tauri::State<'_, AppState>,
    pitfall_id: String,
) -> AppResult<AiPitfallAnalysis> {
    let ai = Arc::clone(&state.ai);
    let pitfalls = Arc::clone(&state.pitfalls);
    run_blocking(move || ai.analyze_pitfall(&pitfall_id, &pitfalls)).await
}

#[tauri::command]
pub async fn ai_polish_harvest(
    state: tauri::State<'_, AppState>,
    harvest_id: String,
) -> AppResult<AiHarvestPolish> {
    let ai = Arc::clone(&state.ai);
    let harvests = Arc::clone(&state.harvests);
    run_blocking(move || ai.polish_harvest(&harvest_id, &harvests)).await
}

#[tauri::command]
pub async fn ai_review_interview_answer(
    state: tauri::State<'_, AppState>,
    question_id: String,
) -> AppResult<AiInterviewReview> {
    let ai = Arc::clone(&state.ai);
    let interviews = Arc::clone(&state.interviews);
    run_blocking(move || ai.review_interview_answer(&question_id, &interviews)).await
}

#[tauri::command]
pub async fn ai_analyze_note(
    state: tauri::State<'_, AppState>,
    note_id: String,
) -> AppResult<AiNoteAnalysis> {
    let ai = Arc::clone(&state.ai);
    let kb = Arc::clone(&state.kb);
    let skills = Arc::clone(&state.skills);
    run_blocking(move || ai.analyze_note(&note_id, &kb, &skills)).await
}

#[tauri::command]
pub async fn ai_optimize_prompt(
    state: tauri::State<'_, AppState>,
    prompt_id: String,
) -> AppResult<AiPromptOptimize> {
    let ai = Arc::clone(&state.ai);
    let prompts = Arc::clone(&state.prompts);
    run_blocking(move || ai.optimize_prompt(&prompt_id, &prompts)).await
}
