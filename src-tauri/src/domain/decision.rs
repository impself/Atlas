//! 轻量 MADR 架构决策领域模型：与 `decisions` 表对应。

use serde::{Deserialize, Serialize};

/// 决策状态。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "snake_case")]
pub enum DecisionStatus {
    Proposed,
    Accepted,
    Superseded,
}

impl DecisionStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Proposed => "proposed",
            Self::Accepted => "accepted",
            Self::Superseded => "superseded",
        }
    }

    pub fn from_db(value: &str) -> Option<Self> {
        Some(match value {
            "proposed" => Self::Proposed,
            "accepted" => Self::Accepted,
            "superseded" => Self::Superseded,
            _ => return None,
        })
    }
}

/// 轻量 MADR 决策记录。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
pub struct Decision {
    pub id: String,
    pub project_id: String,
    pub title: String,
    pub status: DecisionStatus,
    /// `YYYY-MM-DD`。
    pub decided_on: String,
    pub context_md: String,
    pub alternatives_md: String,
    pub choice_md: String,
    pub rationale_md: String,
    pub superseded_by_id: Option<String>,
    pub created_at: String,
    pub updated_at: String,
}

/// 创建决策输入。
#[derive(Debug, Clone, Default, Deserialize, specta::Type)]
pub struct CreateDecisionInput {
    pub project_id: String,
    pub title: String,
    #[serde(default)]
    pub status: Option<DecisionStatus>,
    #[serde(default)]
    pub decided_on: Option<String>,
    #[serde(default)]
    pub context_md: String,
    #[serde(default)]
    pub alternatives_md: String,
    #[serde(default)]
    pub choice_md: String,
    #[serde(default)]
    pub rationale_md: String,
    #[serde(default)]
    pub superseded_by_id: Option<String>,
}

/// 更新决策输入；`superseded_by_id: Some("")` 清空为 `NULL`。
#[derive(Debug, Clone, Default, Deserialize, specta::Type)]
pub struct UpdateDecisionInput {
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub status: Option<DecisionStatus>,
    #[serde(default)]
    pub decided_on: Option<String>,
    #[serde(default)]
    pub context_md: Option<String>,
    #[serde(default)]
    pub alternatives_md: Option<String>,
    #[serde(default)]
    pub choice_md: Option<String>,
    #[serde(default)]
    pub rationale_md: Option<String>,
    #[serde(default)]
    pub superseded_by_id: Option<String>,
}
