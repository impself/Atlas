//! 项目面试题与复习领域模型：与 `interview_questions` 表对应。

use serde::{Deserialize, Serialize};

/// 掌握情况。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "snake_case")]
pub enum MasteryStatus {
    Todo,
    Review,
    Mastered,
}

impl MasteryStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Todo => "todo",
            Self::Review => "review",
            Self::Mastered => "mastered",
        }
    }

    pub fn from_db(value: &str) -> Option<Self> {
        Some(match value {
            "todo" => Self::Todo,
            "review" => Self::Review,
            "mastered" => Self::Mastered,
            _ => return None,
        })
    }
}

/// 项目面试题。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
pub struct InterviewQuestion {
    pub id: String,
    pub project_id: String,
    pub question: String,
    pub category: String,
    pub answer_md: String,
    pub follow_up_md: String,
    pub mastery_status: MasteryStatus,
    pub created_at: String,
    pub updated_at: String,
}

/// 新建面试题输入（仅题目与所属项目必填，默认待准备）。
#[derive(Debug, Clone, Default, Deserialize, specta::Type)]
pub struct CreateInterviewQuestionInput {
    pub project_id: String,
    pub question: String,
    #[serde(default)]
    pub category: Option<String>,
    #[serde(default)]
    pub answer_md: String,
    #[serde(default)]
    pub follow_up_md: String,
    #[serde(default)]
    pub mastery_status: Option<MasteryStatus>,
}

/// 更新面试题输入。
#[derive(Debug, Clone, Default, Deserialize, specta::Type)]
pub struct UpdateInterviewQuestionInput {
    #[serde(default)]
    pub question: Option<String>,
    #[serde(default)]
    pub category: Option<String>,
    #[serde(default)]
    pub answer_md: Option<String>,
    #[serde(default)]
    pub follow_up_md: Option<String>,
    #[serde(default)]
    pub mastery_status: Option<MasteryStatus>,
}

/// 面试题筛选条件（严格限定在单个项目范围内）。
#[derive(Debug, Clone, Default, Deserialize, specta::Type)]
pub struct InterviewQuestionFilter {
    pub project_id: String,
    #[serde(default)]
    pub category: Option<String>,
    #[serde(default)]
    pub mastery_status: Option<MasteryStatus>,
}
