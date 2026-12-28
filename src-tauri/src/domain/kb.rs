//! 个人知识库领域模型：多级目录、独立笔记、技术标签与 Markdown 导入导出结果。

use serde::{Deserialize, Serialize};

use crate::domain::pitfall::PitfallSkillRef;

/// 知识库目录。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
pub struct KbFolder {
    pub id: String,
    pub parent_id: Option<String>,
    pub name: String,
    pub sort_order: i32,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Default, Deserialize, specta::Type)]
pub struct CreateKbFolderInput {
    #[serde(default)]
    pub parent_id: Option<String>,
    pub name: String,
}

/// 更新目录输入（`parent_id: Some("")` 表示移动到根目录）。
#[derive(Debug, Clone, Default, Deserialize, specta::Type)]
pub struct UpdateKbFolderInput {
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub parent_id: Option<String>,
    #[serde(default)]
    pub sort_order: Option<i32>,
}

/// 笔记完整模型（含目录路径与技术标签）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
pub struct KbNote {
    pub id: String,
    pub folder_id: Option<String>,
    pub folder_path: String,
    pub title: String,
    pub content_md: String,
    pub is_favorite: bool,
    pub last_accessed_at: Option<String>,
    pub skills: Vec<PitfallSkillRef>,
    pub created_at: String,
    pub updated_at: String,
}

/// 笔记列表排序方式。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, specta::Type)]
#[serde(rename_all = "snake_case")]
pub enum KbNoteSort {
    UpdatedDesc,
    AccessedDesc,
}

/// 笔记列表筛选条件。
#[derive(Debug, Clone, Default, Deserialize, specta::Type)]
pub struct KbNoteFilter {
    #[serde(default)]
    pub folder_id: Option<String>,
    #[serde(default)]
    pub root_only: bool,
    #[serde(default)]
    pub skill_id: Option<String>,
    #[serde(default)]
    pub favorite_only: bool,
    #[serde(default)]
    pub query: Option<String>,
    #[serde(default)]
    pub sort: Option<KbNoteSort>,
}

#[derive(Debug, Clone, Default, Deserialize, specta::Type)]
pub struct CreateKbNoteInput {
    #[serde(default)]
    pub folder_id: Option<String>,
    pub title: String,
    #[serde(default)]
    pub content_md: String,
    #[serde(default)]
    pub skill_ids: Vec<String>,
}

/// 更新笔记输入（`folder_id: Some("")` 表示移动到根目录）。
#[derive(Debug, Clone, Default, Deserialize, specta::Type)]
pub struct UpdateKbNoteInput {
    #[serde(default)]
    pub folder_id: Option<String>,
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub content_md: Option<String>,
    #[serde(default)]
    pub is_favorite: Option<bool>,
    #[serde(default)]
    pub skill_ids: Option<Vec<String>>,
}

/// Markdown 文件或目录导入结果清单。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
pub struct KbImportResult {
    pub imported_count: u32,
    pub created_note_ids: Vec<String>,
    pub renamed_files: Vec<String>,
    pub skipped_files: Vec<String>,
    pub missing_images: Vec<String>,
}

/// Markdown 单篇或目录导出结果。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
pub struct KbExportResult {
    pub output_path: String,
    pub exported_count: u32,
    pub copied_assets: u32,
}
