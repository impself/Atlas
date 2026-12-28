//! 项目领域模型：与 `projects` 表一一对应的读写模型。

use serde::{Deserialize, Serialize};

/// 项目状态。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "snake_case")]
pub enum ProjectStatus {
    Idea,
    Active,
    Shipped,
    Maintenance,
    Archived,
}

impl ProjectStatus {
    /// 写入数据库的字符串。
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Idea => "idea",
            Self::Active => "active",
            Self::Shipped => "shipped",
            Self::Maintenance => "maintenance",
            Self::Archived => "archived",
        }
    }

    /// 从数据库读出的字符串还原；未知值返回 `None`。
    pub fn from_db(value: &str) -> Option<Self> {
        Some(match value {
            "idea" => Self::Idea,
            "active" => Self::Active,
            "shipped" => Self::Shipped,
            "maintenance" => Self::Maintenance,
            "archived" => Self::Archived,
            _ => return None,
        })
    }
}

/// 项目定位。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "snake_case")]
pub enum ProjectKind {
    Personal,
    Work,
    Opensource,
    Learning,
}

impl ProjectKind {
    /// 写入数据库的字符串。
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Personal => "personal",
            Self::Work => "work",
            Self::Opensource => "opensource",
            Self::Learning => "learning",
        }
    }

    /// 从数据库读出的字符串还原；未知值返回 `None`。
    pub fn from_db(value: &str) -> Option<Self> {
        Some(match value {
            "personal" => Self::Personal,
            "work" => Self::Work,
            "opensource" => Self::Opensource,
            "learning" => Self::Learning,
            _ => return None,
        })
    }
}

/// 项目，对应 `projects` 表的一行。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
pub struct Project {
    pub id: String,
    pub name: String,
    /// 一句话简介。
    pub summary: String,
    /// 概览正文，GFM Markdown 单一真源。
    pub overview_md: String,
    pub responsibilities_md: String,
    pub intro_short_md: String,
    pub intro_long_md: String,
    pub resume_md: String,
    pub architecture_md: String,
    pub status: ProjectStatus,
    pub kind: ProjectKind,
    pub pinned: bool,
    /// `YYYY-MM-DD`，可空。
    pub start_date: Option<String>,
    pub end_date: Option<String>,
    pub repo_url: Option<String>,
    pub local_repo_path: Option<String>,
    pub demo_url: Option<String>,
    /// UTC RFC3339。
    pub created_at: String,
    pub updated_at: String,
}

/// 新建项目的输入。只有名称必填，其余取默认值，对应 PRD 的低摩擦录入。
/// `#[serde(default)]` 让调用方可以省略这些字段：没有它，生成的 TS 类型会要求全部字段必传。
#[derive(Debug, Clone, Default, Deserialize, specta::Type)]
pub struct CreateProjectInput {
    pub name: String,
    #[serde(default)]
    pub summary: String,
    #[serde(default)]
    pub status: Option<ProjectStatus>,
    #[serde(default)]
    pub kind: Option<ProjectKind>,
    #[serde(default)]
    pub pinned: bool,
}

/// 项目更新补丁：未传（`None`）的字段保持不变；可空文本字段传空串 `""` 表示清空为 `NULL`。
#[derive(Debug, Clone, Default, Deserialize, specta::Type)]
pub struct UpdateProjectInput {
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub summary: Option<String>,
    #[serde(default)]
    pub overview_md: Option<String>,
    #[serde(default)]
    pub responsibilities_md: Option<String>,
    #[serde(default)]
    pub intro_short_md: Option<String>,
    #[serde(default)]
    pub intro_long_md: Option<String>,
    #[serde(default)]
    pub resume_md: Option<String>,
    #[serde(default)]
    pub architecture_md: Option<String>,
    #[serde(default)]
    pub status: Option<ProjectStatus>,
    #[serde(default)]
    pub kind: Option<ProjectKind>,
    #[serde(default)]
    pub pinned: Option<bool>,
    #[serde(default)]
    pub start_date: Option<String>,
    #[serde(default)]
    pub end_date: Option<String>,
    #[serde(default)]
    pub repo_url: Option<String>,
    #[serde(default)]
    pub local_repo_path: Option<String>,
    #[serde(default)]
    pub demo_url: Option<String>,
}

/// 项目列表排序方式。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, specta::Type)]
#[serde(rename_all = "snake_case")]
pub enum ProjectSort {
    UpdatedDesc,
    CreatedDesc,
}

/// 项目列表筛选条件。
#[derive(Debug, Clone, Default, Deserialize, specta::Type)]
pub struct ProjectFilter {
    #[serde(default)]
    pub status: Option<ProjectStatus>,
    #[serde(default)]
    pub kind: Option<ProjectKind>,
    #[serde(default)]
    pub skill_id: Option<String>,
    #[serde(default)]
    pub sort: Option<ProjectSort>,
}

/// 项目卡片或工作台顶部展示的技术栈绑定项。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
pub struct ProjectSkillBadge {
    pub skill_id: String,
    pub name: String,
    pub category: String,
    pub color: Option<String>,
    pub role_note: String,
    pub sort_order: i32,
}

/// 带技术栈标签与资产计数的项目视图模型。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
pub struct ProjectCard {
    pub project: Project,
    pub skills: Vec<ProjectSkillBadge>,
    pub pitfall_count: u32,
    pub decision_count: u32,
    pub harvest_count: u32,
    pub interview_count: u32,
}

#[cfg(test)]
mod tests {
    use super::{CreateProjectInput, ProjectKind, ProjectStatus};

    #[test]
    fn create_input_needs_only_a_name() {
        let input: CreateProjectInput =
            serde_json::from_str(r#"{"name":"Atlas"}"#).expect("only name is required");
        assert_eq!(input.name, "Atlas");
        assert_eq!(input.summary, "");
        assert_eq!(input.status, None);
        assert_eq!(input.kind, None);
        assert!(!input.pinned);

        let full: CreateProjectInput = serde_json::from_str(
            r#"{"name":"Atlas","summary":"s","status":"active","kind":"work","pinned":true}"#,
        )
        .expect("all fields");
        assert_eq!(full.status, Some(ProjectStatus::Active));
        assert_eq!(full.kind, Some(ProjectKind::Work));
        assert!(full.pinned);
    }

    #[test]
    fn enum_values_round_trip_through_their_database_strings() {
        for status in [
            ProjectStatus::Idea,
            ProjectStatus::Active,
            ProjectStatus::Shipped,
            ProjectStatus::Maintenance,
            ProjectStatus::Archived,
        ] {
            assert_eq!(ProjectStatus::from_db(status.as_str()), Some(status));
        }
        for kind in [
            ProjectKind::Personal,
            ProjectKind::Work,
            ProjectKind::Opensource,
            ProjectKind::Learning,
        ] {
            assert_eq!(ProjectKind::from_db(kind.as_str()), Some(kind));
        }
    }

    #[test]
    fn unknown_database_values_are_rejected_instead_of_guessed() {
        assert_eq!(ProjectStatus::from_db("done"), None);
        assert_eq!(
            ProjectKind::from_db("PROJECT"),
            None,
            "大小写不同也是未知值"
        );
    }
}
