//! 项目面试题相关的 Tauri Commands。

use std::sync::Arc;

use crate::AppState;
use crate::commands::run_blocking;
use crate::domain::{
    error::AppResult,
    interview::{
        CreateInterviewQuestionInput, InterviewQuestion, InterviewQuestionFilter,
        UpdateInterviewQuestionInput,
    },
};

#[tauri::command]
pub async fn create_interview_question(
    state: tauri::State<'_, AppState>,
    input: CreateInterviewQuestionInput,
) -> AppResult<InterviewQuestion> {
    let interviews = Arc::clone(&state.interviews);
    run_blocking(move || interviews.create(input)).await
}

#[tauri::command]
pub async fn get_interview_question(
    state: tauri::State<'_, AppState>,
    id: String,
) -> AppResult<InterviewQuestion> {
    let interviews = Arc::clone(&state.interviews);
    run_blocking(move || interviews.get(&id)).await
}

#[tauri::command]
pub async fn list_interview_questions(
    state: tauri::State<'_, AppState>,
    filter: InterviewQuestionFilter,
) -> AppResult<Vec<InterviewQuestion>> {
    let interviews = Arc::clone(&state.interviews);
    run_blocking(move || interviews.list(filter)).await
}

#[tauri::command]
pub async fn update_interview_question(
    state: tauri::State<'_, AppState>,
    id: String,
    input: UpdateInterviewQuestionInput,
) -> AppResult<InterviewQuestion> {
    let interviews = Arc::clone(&state.interviews);
    run_blocking(move || interviews.update(&id, input)).await
}

#[tauri::command]
pub async fn delete_interview_question(
    state: tauri::State<'_, AppState>,
    id: String,
) -> AppResult<()> {
    let interviews = Arc::clone(&state.interviews);
    run_blocking(move || interviews.delete(&id)).await
}
