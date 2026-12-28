//! 提示词管理领域模型：多级分类、提示词实体、自由标签、筛选与导入结果。

use serde::{Deserialize, Serialize};

/// 提示词多级分类。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
pub struct PromptCategory {
    pub id: String,
    pub parent_id: Option<String>,
    pub name: String,
    pub sort_order: i32,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Default, Deserialize, specta::Type)]
pub struct CreatePromptCategoryInput {
    #[serde(default)]
    pub parent_id: Option<String>,
    pub name: String,
}

/// 更新分类输入（`parent_id: Some("")` 表示移动到根级）。
#[derive(Debug, Clone, Default, Deserialize, specta::Type)]
pub struct UpdatePromptCategoryInput {
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub parent_id: Option<String>,
    #[serde(default)]
    pub sort_order: Option<i32>,
}

/// 提示词完整实体（纯文本正文，含分类展示路径与自由标签）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
pub struct Prompt {
    pub id: String,
    pub category_id: Option<String>,
    pub category_path: String,
    pub title: String,
    pub content: String,
    pub tags: Vec<String>,
    pub is_favorite: bool,
    pub is_pinned: bool,
    pub usage_count: i32,
    pub last_used_at: Option<String>,
    pub sort_order: i32,
    pub created_at: String,
    pub updated_at: String,
}

/// 提示词列表排序方式。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, specta::Type)]
#[serde(rename_all = "snake_case")]
pub enum PromptSort {
    UpdatedDesc,
    LastUsedDesc,
    UsageDesc,
}

/// 提示词筛选条件。
#[derive(Debug, Clone, Default, Deserialize, specta::Type)]
pub struct PromptFilter {
    #[serde(default)]
    pub category_id: Option<String>,
    #[serde(default)]
    pub uncategorized_only: bool,
    #[serde(default)]
    pub favorite_only: bool,
    #[serde(default)]
    pub recent_used_only: bool,
    #[serde(default)]
    pub tag: Option<String>,
    #[serde(default)]
    pub query: Option<String>,
    #[serde(default)]
    pub sort: Option<PromptSort>,
}

#[derive(Debug, Clone, Default, Deserialize, specta::Type)]
pub struct CreatePromptInput {
    #[serde(default)]
    pub category_id: Option<String>,
    pub title: String,
    #[serde(default)]
    pub content: String,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default)]
    pub is_favorite: bool,
    #[serde(default)]
    pub is_pinned: bool,
}

/// 更新提示词输入（`category_id: Some("")` 表示移动到未分类）。
#[derive(Debug, Clone, Default, Deserialize, specta::Type)]
pub struct UpdatePromptInput {
    #[serde(default)]
    pub category_id: Option<String>,
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub content: Option<String>,
    #[serde(default)]
    pub tags: Option<Vec<String>>,
    #[serde(default)]
    pub is_favorite: Option<bool>,
    #[serde(default)]
    pub is_pinned: Option<bool>,
}

/// 标签计数汇总项。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
pub struct PromptTagStat {
    pub tag: String,
    pub count: u32,
}

/// 从 `prompt-vault` SQLite 数据库幂等导入的结果。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
pub struct PromptImportResult {
    pub imported_categories: u32,
    pub skipped_categories: u32,
    pub imported_prompts: u32,
    pub skipped_prompts: u32,
}
