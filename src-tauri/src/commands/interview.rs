//! 项目面试题相关的 Tauri Commands。

use crate::AppState;
use crate::domain::{
    error::AppResult,
    interview::{
        CreateInterviewQuestionInput, InterviewQuestion, InterviewQuestionFilter,
        UpdateInterviewQuestionInput,
    },
};

#[tauri::command]
pub fn create_interview_question(
    state: tauri::State<'_, AppState>,
    input: CreateInterviewQuestionInput,
) -> AppResult<InterviewQuestion> {
    state.interviews.create(input)
}

#[tauri::command]
pub fn get_interview_question(
    state: tauri::State<'_, AppState>,
    id: String,
) -> AppResult<InterviewQuestion> {
    state.interviews.get(&id)
}

#[tauri::command]
pub fn list_interview_questions(
    state: tauri::State<'_, AppState>,
    filter: InterviewQuestionFilter,
) -> AppResult<Vec<InterviewQuestion>> {
    state.interviews.list(filter)
}

#[tauri::command]
pub fn update_interview_question(
    state: tauri::State<'_, AppState>,
    id: String,
    input: UpdateInterviewQuestionInput,
) -> AppResult<InterviewQuestion> {
    state.interviews.update(&id, input)
}

#[tauri::command]
pub fn delete_interview_question(state: tauri::State<'_, AppState>, id: String) -> AppResult<()> {
    state.interviews.delete(&id)
}
