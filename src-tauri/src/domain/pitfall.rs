//! 渐进式踩坑库领域模型：与 `pitfalls` / `pitfall_skills` 表对应。

use serde::{Deserialize, Serialize};

/// 踩坑解决状态。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "snake_case")]
pub enum PitfallStatus {
    Open,
    Workaround,
    Solved,
}

impl PitfallStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Open => "open",
            Self::Workaround => "workaround",
            Self::Solved => "solved",
        }
    }

    pub fn from_db(value: &str) -> Option<Self> {
        Some(match value {
            "open" => Self::Open,
            "workaround" => Self::Workaround,
            "solved" => Self::Solved,
            _ => return None,
        })
    }
}

/// 踩坑严重度。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "snake_case")]
pub enum PitfallSeverity {
    Low,
    Medium,
    High,
}

impl PitfallSeverity {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Low => "low",
            Self::Medium => "medium",
            Self::High => "high",
        }
    }

    pub fn from_db(value: &str) -> Option<Self> {
        Some(match value {
            "low" => Self::Low,
            "medium" => Self::Medium,
            "high" => Self::High,
            _ => return None,
        })
    }
}

/// 踩坑关联的轻量技能标签。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
pub struct PitfallSkillRef {
    pub skill_id: String,
    pub name: String,
    pub color: Option<String>,
}

/// 踩坑记录。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
pub struct Pitfall {
    pub id: String,
    pub project_id: Option<String>,
    pub project_name: Option<String>,
    pub title: String,
    pub status: PitfallStatus,
    pub severity: PitfallSeverity,
    pub symptom_md: String,
    pub investigation_md: String,
    pub root_cause_md: String,
    pub solution_md: String,
    pub verification_md: String,
    pub is_interview_focus: bool,
    pub reference_url: Option<String>,
    pub resolved_at: Option<String>,
    pub skills: Vec<PitfallSkillRef>,
    pub created_at: String,
    pub updated_at: String,
}

/// 极速创建踩坑记录输入（仅标题必填）。
#[derive(Debug, Clone, Default, Deserialize, specta::Type)]
pub struct CreatePitfallInput {
    #[serde(default)]
    pub project_id: Option<String>,
    pub title: String,
    #[serde(default)]
    pub status: Option<PitfallStatus>,
    #[serde(default)]
    pub severity: Option<PitfallSeverity>,
    #[serde(default)]
    pub symptom_md: String,
    #[serde(default)]
    pub investigation_md: String,
    #[serde(default)]
    pub root_cause_md: String,
    #[serde(default)]
    pub solution_md: String,
    #[serde(default)]
    pub verification_md: String,
    #[serde(default)]
    pub is_interview_focus: bool,
    #[serde(default)]
    pub reference_url: Option<String>,
    #[serde(default)]
    pub skill_ids: Vec<String>,
}

/// 更新踩坑输入；`project_id` / `reference_url` 传空串 `""` 清空为 `NULL`。
#[derive(Debug, Clone, Default, Deserialize, specta::Type)]
pub struct UpdatePitfallInput {
    #[serde(default)]
    pub project_id: Option<String>,
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub status: Option<PitfallStatus>,
    #[serde(default)]
    pub severity: Option<PitfallSeverity>,
    #[serde(default)]
    pub symptom_md: Option<String>,
    #[serde(default)]
    pub investigation_md: Option<String>,
    #[serde(default)]
    pub root_cause_md: Option<String>,
    #[serde(default)]
    pub solution_md: Option<String>,
    #[serde(default)]
    pub verification_md: Option<String>,
    #[serde(default)]
    pub is_interview_focus: Option<bool>,
    #[serde(default)]
    pub reference_url: Option<String>,
    #[serde(default)]
    pub skill_ids: Option<Vec<String>>,
}

/// 跨项目/项目内踩坑筛选条件。
#[derive(Debug, Clone, Default, Deserialize, specta::Type)]
pub struct PitfallFilter {
    #[serde(default)]
    pub project_id: Option<String>,
    #[serde(default)]
    pub unassigned_only: bool,
    #[serde(default)]
    pub skill_id: Option<String>,
    #[serde(default)]
    pub status: Option<PitfallStatus>,
    #[serde(default)]
    pub severity: Option<PitfallSeverity>,
    #[serde(default)]
    pub interview_focus_only: bool,
}
