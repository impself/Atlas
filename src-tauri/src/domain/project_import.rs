//! 从本地项目文件夹只读解析生成项目档案草稿的领域模型。
//! 保留清晰的结构化文档清单与来源提示，便于后续接入 AI 自动分析钩子。

use serde::{Deserialize, Serialize};

use crate::domain::{
    project::{ProjectKind, ProjectStatus},
    skill::SkillCategory,
};

/// 自动识别到的技术栈候选（带识别来源，供用户确认勾选）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
pub struct DetectedSkill {
    pub name: String,
    pub category: SkillCategory,
    /// 识别依据文件相对路径，例如 `go.mod` 或 `frontend/package.json`。
    pub source_hint: String,
}

/// 扫描到的关键项目文档索引（供预览及后续 AI 自动分析作为上下文清单）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
pub struct DetectedDoc {
    /// 相对项目根目录的正斜杠路径。
    pub rel_path: String,
    pub size_bytes: u32,
}

/// 本地文件夹只读解析结果草稿（写入数据库前交由用户在弹窗中确认与补充）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
pub struct ProjectFolderScan {
    pub local_repo_path: String,
    pub name: String,
    pub summary: String,
    pub overview_md: String,
    pub architecture_md: String,
    pub architecture_source: Option<String>,
    pub repo_url: Option<String>,
    pub start_date: Option<String>,
    pub end_date: Option<String>,
    pub suggested_status: ProjectStatus,
    pub suggested_kind: ProjectKind,
    pub detected_skills: Vec<DetectedSkill>,
    pub detected_docs: Vec<DetectedDoc>,
    /// 需要用户手动补充（或后续 AI 辅助分析）的字段清单。
    pub missing_fields: Vec<String>,
}

/// 确认从文件夹导入创建项目的输入。
#[derive(Debug, Clone, Deserialize, specta::Type)]
pub struct ImportProjectFromFolderInput {
    pub local_repo_path: String,
    pub name: String,
    #[serde(default)]
    pub summary: String,
    #[serde(default)]
    pub overview_md: String,
    #[serde(default)]
    pub architecture_md: String,
    #[serde(default)]
    pub status: Option<ProjectStatus>,
    #[serde(default)]
    pub kind: Option<ProjectKind>,
    #[serde(default)]
    pub repo_url: Option<String>,
    #[serde(default)]
    pub start_date: Option<String>,
    #[serde(default)]
    pub end_date: Option<String>,
    #[serde(default)]
    pub skills: Vec<DetectedSkill>,
}
