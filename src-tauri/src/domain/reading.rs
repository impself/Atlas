//! 阶段 D：阅读馆文章、版本片段、图片记录与阅读状态领域模型。

use serde::{Deserialize, Serialize};

/// 主动阅读状态（导入、打开、收藏、生成报告均不自动修改）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "snake_case")]
pub enum ReadingStatus {
    #[default]
    Unread,
    Reading,
    Read,
    Revisit,
}

impl ReadingStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Unread => "unread",
            Self::Reading => "reading",
            Self::Read => "read",
            Self::Revisit => "revisit",
        }
    }

    pub fn parse(raw: &str) -> Option<Self> {
        Some(match raw {
            "unread" => Self::Unread,
            "reading" => Self::Reading,
            "read" => Self::Read,
            "revisit" => Self::Revisit,
            _ => return None,
        })
    }
}

/// 版本内可引用片段类型。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "snake_case")]
pub enum ArticleBlockKind {
    Heading,
    Code,
    Table,
    Paragraph,
    Image,
}

impl ArticleBlockKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Heading => "heading",
            Self::Code => "code",
            Self::Table => "table",
            Self::Paragraph => "paragraph",
            Self::Image => "image",
        }
    }

    pub fn parse(raw: &str) -> Option<Self> {
        Some(match raw {
            "heading" => Self::Heading,
            "code" => Self::Code,
            "table" => Self::Table,
            "paragraph" => Self::Paragraph,
            "image" => Self::Image,
            _ => return None,
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
pub struct Article {
    pub id: String,
    pub title: String,
    pub author: String,
    pub source_url: String,
    pub source_domain: String,
    pub published_at: String,
    pub content_hash: String,
    pub original_content_hash: Option<String>,
    pub markdown: String,
    pub image_count: u32,
    pub created_at: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
pub struct ArticleBlock {
    pub article_id: String,
    pub block_id: String,
    pub seq: u32,
    pub kind: ArticleBlockKind,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
pub struct ArticleImage {
    pub article_id: String,
    pub image_id: String,
    pub source_url: String,
    pub alt: String,
    pub mime: String,
    pub rel_path: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
pub struct ArticleReadingState {
    pub article_id: String,
    pub favorited_at: Option<String>,
    pub status: ReadingStatus,
    pub updated_at: String,
}

/// 列表视图轻量摘要（不含完整 Markdown 正文）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
pub struct ArticleSummary {
    pub id: String,
    pub title: String,
    pub author: String,
    pub source_url: String,
    pub source_domain: String,
    pub published_at: String,
    pub content_hash: String,
    pub image_count: u32,
    pub created_at: String,
    pub is_favorite: bool,
    pub favorited_at: Option<String>,
    pub status: ReadingStatus,
    pub version_count: u32,
    pub has_analysis: bool,
    pub reading_verdict: Option<String>,
    pub category: Option<String>,
    pub tags: Vec<String>,
}

/// 文章阅读详情（含同链接其他版本列表）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
pub struct ArticleVersionSummary {
    pub id: String,
    pub content_hash: String,
    pub title: String,
    pub created_at: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
pub struct ArticleDetail {
    pub article: Article,
    pub blocks: Vec<ArticleBlock>,
    pub images: Vec<ArticleImage>,
    pub reading_state: ArticleReadingState,
    pub versions: Vec<ArticleVersionSummary>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "snake_case")]
pub enum ArticleSort {
    #[default]
    Newest,
    Oldest,
    Title,
}

#[derive(Debug, Clone, Default, Deserialize, specta::Type)]
pub struct ArticleFilter {
    pub query: Option<String>,
    pub favorite_only: Option<bool>,
    pub unanalyzed_only: Option<bool>,
    pub uncategorized_only: Option<bool>,
    pub category: Option<String>,
    pub tag: Option<String>,
    pub verdict: Option<String>,
    pub status: Option<ReadingStatus>,
    pub sort: Option<ArticleSort>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
pub struct SourceCount {
    pub domain: String,
    pub count: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
pub struct LibraryStats {
    pub total_articles: u32,
    pub favorite_count: u32,
    pub unanalyzed_count: u32,
    pub uncategorized_count: u32,
    pub analyzed_count: u32,
    pub favorite_sources: Vec<SourceCount>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
pub struct DeleteArticleImpact {
    pub article_id: String,
    pub title: String,
    pub content_hash: String,
    pub other_version_count: u32,
    pub image_count: u32,
    pub analysis_count: u32,
    pub chat_turn_count: u32,
    pub memory_count: u32,
    pub topic_link_count: u32,
    pub preserved_note_count: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
pub struct ImportArticleResult {
    pub article: ArticleDetail,
    pub duplicated: bool,
    pub skipped_images: u32,
    pub warnings: Vec<String>,
}
