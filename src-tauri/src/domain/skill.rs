//! 技术栈词典领域模型：与 `skills` / `project_skills` 表对应。

use serde::{Deserialize, Serialize};

/// 技术栈分类。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "snake_case")]
pub enum SkillCategory {
    Frontend,
    Backend,
    Database,
    Infra,
    Ai,
    Desktop,
    Tool,
    Other,
}

impl SkillCategory {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Frontend => "frontend",
            Self::Backend => "backend",
            Self::Database => "database",
            Self::Infra => "infra",
            Self::Ai => "ai",
            Self::Desktop => "desktop",
            Self::Tool => "tool",
            Self::Other => "other",
        }
    }

    pub fn from_db(value: &str) -> Option<Self> {
        Some(match value {
            "frontend" => Self::Frontend,
            "backend" => Self::Backend,
            "database" => Self::Database,
            "infra" => Self::Infra,
            "ai" => Self::Ai,
            "desktop" => Self::Desktop,
            "tool" => Self::Tool,
            "other" => Self::Other,
            _ => return None,
        })
    }
}

/// 掌握熟练度。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "snake_case")]
pub enum SkillProficiency {
    Wishlist,
    Learning,
    Practicing,
    Proficient,
}

impl SkillProficiency {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Wishlist => "wishlist",
            Self::Learning => "learning",
            Self::Practicing => "practicing",
            Self::Proficient => "proficient",
        }
    }

    pub fn from_db(value: &str) -> Option<Self> {
        Some(match value {
            "wishlist" => Self::Wishlist,
            "learning" => Self::Learning,
            "practicing" => Self::Practicing,
            "proficient" => Self::Proficient,
            _ => return None,
        })
    }
}

/// 技能实体。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
pub struct Skill {
    pub id: String,
    pub name: String,
    pub aliases: Vec<String>,
    pub category: SkillCategory,
    pub color: Option<String>,
    pub proficiency: SkillProficiency,
    pub created_at: String,
    pub updated_at: String,
}

/// 带引用计数的技能列表项。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
pub struct SkillSummary {
    pub skill: Skill,
    pub project_count: u32,
    pub pitfall_count: u32,
}

/// 实战证据：引用该技能的项目。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
pub struct SkillEvidenceProject {
    pub id: String,
    pub name: String,
    pub status: String,
    pub role_note: String,
}

/// 实战证据：引用该技能的踩坑记录。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
pub struct SkillEvidencePitfall {
    pub id: String,
    pub project_id: Option<String>,
    pub project_name: Option<String>,
    pub title: String,
    pub status: String,
    pub severity: String,
}

/// 实战证据：引用该技能的笔记。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
pub struct SkillEvidenceNote {
    pub id: String,
    pub title: String,
    pub folder_path: String,
}

/// 某技能的完整实战证据反查结果。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
pub struct SkillEvidence {
    pub skill: Skill,
    pub projects: Vec<SkillEvidenceProject>,
    pub pitfalls: Vec<SkillEvidencePitfall>,
    pub notes: Vec<SkillEvidenceNote>,
}

/// 新建技能输入。
#[derive(Debug, Clone, Default, Deserialize, specta::Type)]
pub struct CreateSkillInput {
    pub name: String,
    #[serde(default)]
    pub aliases: Vec<String>,
    #[serde(default)]
    pub category: Option<SkillCategory>,
    #[serde(default)]
    pub color: Option<String>,
    #[serde(default)]
    pub proficiency: Option<SkillProficiency>,
}

/// 更新技能输入（`color: Some("")` 清空为 `NULL`）。
#[derive(Debug, Clone, Default, Deserialize, specta::Type)]
pub struct UpdateSkillInput {
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub aliases: Option<Vec<String>>,
    #[serde(default)]
    pub category: Option<SkillCategory>,
    #[serde(default)]
    pub color: Option<String>,
    #[serde(default)]
    pub proficiency: Option<SkillProficiency>,
}
