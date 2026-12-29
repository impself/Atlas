//! 求职投递、关联项目与多轮面试领域模型（面经复用 `kb_notes`）。

use serde::{Deserialize, Serialize};

/// 投递进展状态。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "snake_case")]
pub enum JobApplicationStatus {
    Wishlist,
    Applied,
    Assessment,
    Interview,
    PendingOffer,
    Offer,
    Rejected,
    Archived,
}

impl JobApplicationStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Wishlist => "wishlist",
            Self::Applied => "applied",
            Self::Assessment => "assessment",
            Self::Interview => "interview",
            Self::PendingOffer => "pending_offer",
            Self::Offer => "offer",
            Self::Rejected => "rejected",
            Self::Archived => "archived",
        }
    }

    /// 从数据库字符串还原枚举；未知值返回 `None`，避免静默猜测掩盖脏数据。
    pub fn from_db(value: &str) -> Option<Self> {
        Some(match value {
            "wishlist" => Self::Wishlist,
            "applied" => Self::Applied,
            "assessment" => Self::Assessment,
            "interview" => Self::Interview,
            "pending_offer" => Self::PendingOffer,
            "offer" => Self::Offer,
            "rejected" => Self::Rejected,
            "archived" => Self::Archived,
            _ => return None,
        })
    }
}

/// 单轮面试结果状态。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "snake_case")]
pub enum InterviewRoundResult {
    Pending,
    Waiting,
    Passed,
    Failed,
}

impl InterviewRoundResult {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Pending => "pending",
            Self::Waiting => "waiting",
            Self::Passed => "passed",
            Self::Failed => "failed",
        }
    }

    pub fn from_db(value: &str) -> Option<Self> {
        Some(match value {
            "pending" => Self::Pending,
            "waiting" => Self::Waiting,
            "passed" => Self::Passed,
            "failed" => Self::Failed,
            _ => return None,
        })
    }
}

/// 绑定投递关联项目时的输入项。
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize, specta::Type)]
pub struct ApplicationProjectBindingInput {
    pub project_id: String,
    #[serde(default)]
    pub variant_id: Option<String>,
}

/// 列表/看板中的关联项目简报。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
pub struct ApplicationProjectBrief {
    pub project_id: String,
    pub project_name: String,
    pub variant_id: Option<String>,
    pub variant_label: Option<String>,
}

/// 投递详情抽屉中的关联项目视图（含按优先级解析出的简历项目描述正文）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
pub struct ApplicationProjectView {
    pub project_id: String,
    pub project_name: String,
    pub variant_id: Option<String>,
    pub variant_label: Option<String>,
    /// 优先级：显式绑定变体 -> 项目默认激活变体 -> `projects.resume_md`。
    pub resolved_resume_md: String,
}

/// 单轮面试视图（含关联知识库面经标题与目录路径）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
pub struct JobInterviewRoundView {
    pub id: String,
    pub application_id: String,
    pub round_name: String,
    pub scheduled_at: Option<String>,
    pub result: InterviewRoundResult,
    pub summary: String,
    pub note_id: Option<String>,
    pub note_title: Option<String>,
    pub note_folder_path: Option<String>,
    pub sort_order: i32,
    pub updated_at: String,
}

/// 投递列表与状态看板摘要。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
pub struct JobApplicationSummary {
    pub id: String,
    pub company: String,
    pub role_title: String,
    pub city: String,
    pub channel: String,
    pub job_url: String,
    pub resume_note: String,
    pub status: JobApplicationStatus,
    pub applied_on: Option<String>,
    pub projects: Vec<ApplicationProjectBrief>,
    pub latest_round: Option<String>,
    pub round_count: u32,
    pub note_count: u32,
    pub created_at: String,
    pub updated_at: String,
}

/// 投递详情完整视图。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
pub struct JobApplicationDetail {
    pub id: String,
    pub company: String,
    pub role_title: String,
    pub city: String,
    pub channel: String,
    pub job_url: String,
    pub resume_note: String,
    pub status: JobApplicationStatus,
    pub applied_on: Option<String>,
    pub jd_md: String,
    pub notes_md: String,
    pub projects: Vec<ApplicationProjectView>,
    pub rounds: Vec<JobInterviewRoundView>,
    pub created_at: String,
    pub updated_at: String,
}

/// 项目详情页反查的关联投递摘要。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
pub struct ProjectApplicationBacklink {
    pub application_id: String,
    pub company: String,
    pub role_title: String,
    pub status: JobApplicationStatus,
    pub variant_label: Option<String>,
    pub updated_at: String,
}

/// 投递列表筛选条件。
#[derive(Debug, Clone, Default, Deserialize, specta::Type)]
pub struct JobApplicationFilter {
    #[serde(default)]
    pub query: Option<String>,
    #[serde(default)]
    pub status: Option<JobApplicationStatus>,
    #[serde(default)]
    pub channel: Option<String>,
}

/// 新建投递输入。
#[derive(Debug, Clone, Default, Deserialize, specta::Type)]
pub struct CreateJobApplicationInput {
    pub company: String,
    pub role_title: String,
    #[serde(default)]
    pub city: Option<String>,
    #[serde(default)]
    pub channel: Option<String>,
    #[serde(default)]
    pub job_url: Option<String>,
    #[serde(default)]
    pub resume_note: Option<String>,
    #[serde(default)]
    pub status: Option<JobApplicationStatus>,
    #[serde(default)]
    pub applied_on: Option<String>,
    #[serde(default)]
    pub jd_md: Option<String>,
    #[serde(default)]
    pub notes_md: Option<String>,
    #[serde(default)]
    pub projects: Option<Vec<ApplicationProjectBindingInput>>,
}

/// 更新投递输入（`applied_on: Some("")` 表示清空投递日期）。
#[derive(Debug, Clone, Default, Deserialize, specta::Type)]
pub struct UpdateJobApplicationInput {
    #[serde(default)]
    pub company: Option<String>,
    #[serde(default)]
    pub role_title: Option<String>,
    #[serde(default)]
    pub city: Option<String>,
    #[serde(default)]
    pub channel: Option<String>,
    #[serde(default)]
    pub job_url: Option<String>,
    #[serde(default)]
    pub resume_note: Option<String>,
    #[serde(default)]
    pub status: Option<JobApplicationStatus>,
    #[serde(default)]
    pub applied_on: Option<String>,
    #[serde(default)]
    pub jd_md: Option<String>,
    #[serde(default)]
    pub notes_md: Option<String>,
}

/// 新增面试轮次输入。
#[derive(Debug, Clone, Default, Deserialize, specta::Type)]
pub struct CreateInterviewRoundInput {
    pub application_id: String,
    pub round_name: String,
    #[serde(default)]
    pub scheduled_at: Option<String>,
    #[serde(default)]
    pub result: Option<InterviewRoundResult>,
    #[serde(default)]
    pub summary: Option<String>,
}

/// 更新面试轮次输入（`scheduled_at: Some("")` 表示清空时间）。
#[derive(Debug, Clone, Default, Deserialize, specta::Type)]
pub struct UpdateInterviewRoundInput {
    #[serde(default)]
    pub round_name: Option<String>,
    #[serde(default)]
    pub scheduled_at: Option<String>,
    #[serde(default)]
    pub result: Option<InterviewRoundResult>,
    #[serde(default)]
    pub summary: Option<String>,
    #[serde(default)]
    pub sort_order: Option<i32>,
}
