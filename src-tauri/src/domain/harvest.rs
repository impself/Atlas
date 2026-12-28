//! 收获与里程碑（含强类型 STAR 四列、证明材料、单条简历描述与来源追溯）领域模型。

use serde::{Deserialize, Serialize};

/// 收获类型。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "snake_case")]
pub enum HarvestKind {
    Star,
    Milestone,
    Reflection,
}

impl HarvestKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Star => "star",
            Self::Milestone => "milestone",
            Self::Reflection => "reflection",
        }
    }

    pub fn from_db(value: &str) -> Option<Self> {
        Some(match value {
            "star" => Self::Star,
            "milestone" => Self::Milestone,
            "reflection" => Self::Reflection,
            _ => return None,
        })
    }
}

/// 亮点来源（从 `entity_links` 中的 `derived_from` 关系解析，来源被删除时自动省略）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
pub struct HarvestSource {
    /// `"pitfall"` 或 `"decision"`。
    pub source_type: String,
    pub source_id: String,
    pub title: String,
    pub project_id: Option<String>,
}

/// 收获 / 项目亮点记录。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
pub struct Harvest {
    pub id: String,
    pub project_id: String,
    pub kind: HarvestKind,
    pub title: String,
    pub content_md: String,
    pub star_situation_md: String,
    pub star_task_md: String,
    pub star_action_md: String,
    pub star_result_md: String,
    pub evidence_md: String,
    pub resume_line: String,
    pub is_interview_focus: bool,
    pub sources: Vec<HarvestSource>,
    pub created_at: String,
    pub updated_at: String,
}

/// 新建收获输入。
#[derive(Debug, Clone, Default, Deserialize, specta::Type)]
pub struct CreateHarvestInput {
    pub project_id: String,
    #[serde(default)]
    pub kind: Option<HarvestKind>,
    pub title: String,
    #[serde(default)]
    pub content_md: String,
    #[serde(default)]
    pub star_situation_md: String,
    #[serde(default)]
    pub star_task_md: String,
    #[serde(default)]
    pub star_action_md: String,
    #[serde(default)]
    pub star_result_md: String,
    #[serde(default)]
    pub evidence_md: String,
    #[serde(default)]
    pub resume_line: String,
    #[serde(default)]
    pub is_interview_focus: bool,
}

/// 更新收获输入。
#[derive(Debug, Clone, Default, Deserialize, specta::Type)]
pub struct UpdateHarvestInput {
    #[serde(default)]
    pub kind: Option<HarvestKind>,
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub content_md: Option<String>,
    #[serde(default)]
    pub star_situation_md: Option<String>,
    #[serde(default)]
    pub star_task_md: Option<String>,
    #[serde(default)]
    pub star_action_md: Option<String>,
    #[serde(default)]
    pub star_result_md: Option<String>,
    #[serde(default)]
    pub evidence_md: Option<String>,
    #[serde(default)]
    pub resume_line: Option<String>,
    #[serde(default)]
    pub is_interview_focus: Option<bool>,
}
