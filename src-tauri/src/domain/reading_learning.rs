//! 阶段 G：阅读笔记（基于 `kb_notes` 扩展）、实践验证记录、学习专题与个人画像领域模型。

use serde::{Deserialize, Serialize};

use crate::domain::reading_ai::{ReadingContextSnapshot, SourceReference};

pub const MAX_READING_NOTE_TITLE: usize = 100;
pub const MAX_READING_NOTE_MD: usize = 20_000;
pub const MAX_READING_NOTE_TAGS: usize = 8;
pub const MAX_ARTICLE_EXCERPT: usize = 2_000;
pub const MAX_CHAT_EXCERPT: usize = 4_000;
pub const READING_NOTES_PAGE_SIZE: usize = 40;
pub const MAX_TOPIC_TITLE: usize = 80;
pub const MAX_TOPIC_GOAL: usize = 2_000;
pub const MAX_TOPIC_DESC: usize = 4_000;
pub const MAX_PRIOR_ARTICLES: usize = 4;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "snake_case")]
pub enum ReadingNoteKind {
    #[default]
    Note,
    Question,
    Action,
}

impl ReadingNoteKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Note => "note",
            Self::Question => "question",
            Self::Action => "action",
        }
    }

    pub fn from_db(raw: &str) -> Option<Self> {
        match raw {
            "note" => Some(Self::Note),
            "question" => Some(Self::Question),
            "action" => Some(Self::Action),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
pub struct ReadingNoteItem {
    pub id: String,
    pub title: String,
    pub content_md: String,
    pub note_kind: ReadingNoteKind,
    pub is_favorite: bool,
    pub completed: bool,
    pub tags: Vec<String>,
    pub revision: u32,
    pub source_article_id: Option<String>,
    pub source_content_hash: String,
    pub source_url: String,
    pub source_title: String,
    pub source_block_id: String,
    pub source_turn_id: String,
    pub source_excerpt: String,
    pub source_question: String,
    pub practice_count: u32,
    pub verified_practice_count: u32,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
pub struct ReadingNotePage {
    pub items: Vec<ReadingNoteItem>,
    pub total: u32,
    pub page: u32,
    pub page_size: u32,
}

#[derive(Debug, Clone, Default, Deserialize, specta::Type)]
pub struct ReadingNoteFilter {
    pub query: Option<String>,
    pub source_article_id: Option<String>,
    pub kind: Option<ReadingNoteKind>,
    pub completed: Option<bool>,
    pub favorite_only: Option<bool>,
    pub tag: Option<String>,
    pub page: Option<u32>,
}

#[derive(Debug, Clone, Deserialize, specta::Type)]
pub struct CreateReadingNoteInput {
    pub title: String,
    pub content_md: String,
    pub note_kind: ReadingNoteKind,
    pub tags: Vec<String>,
    pub source_article_id: Option<String>,
    pub source_block_id: Option<String>,
    pub source_excerpt: Option<String>,
    pub source_turn_id: Option<String>,
}

#[derive(Debug, Clone, Deserialize, specta::Type)]
pub struct UpdateReadingNoteInput {
    pub id: String,
    pub expected_revision: u32,
    pub title: String,
    pub content_md: String,
    pub note_kind: ReadingNoteKind,
    pub tags: Vec<String>,
    pub is_favorite: bool,
    pub completed: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "snake_case")]
pub enum PracticeStatus {
    #[default]
    Draft,
    Running,
    Verified,
    Failed,
}

impl PracticeStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Draft => "draft",
            Self::Running => "running",
            Self::Verified => "verified",
            Self::Failed => "failed",
        }
    }

    pub fn from_db(raw: &str) -> Option<Self> {
        match raw {
            "draft" => Some(Self::Draft),
            "running" => Some(Self::Running),
            "verified" => Some(Self::Verified),
            "failed" => Some(Self::Failed),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
pub struct PracticeRun {
    pub id: String,
    pub note_id: String,
    pub source_article_id: Option<String>,
    pub source_content_hash: String,
    pub title: String,
    pub environment: String,
    pub steps: String,
    pub expected: String,
    pub actual: String,
    pub evidence: String,
    pub conclusion: String,
    pub status: PracticeStatus,
    pub confirmed: bool,
    pub confirmed_at: Option<String>,
    pub revision: u32,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Deserialize, specta::Type)]
pub struct SavePracticeRunInput {
    pub id: Option<String>,
    pub expected_revision: Option<u32>,
    pub note_id: String,
    pub title: String,
    pub environment: String,
    pub steps: String,
    pub expected: String,
    pub actual: String,
    pub evidence: String,
    pub conclusion: String,
    pub status: PracticeStatus,
    pub confirmed: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
pub struct ReadingTopicSummary {
    pub id: String,
    pub title: String,
    pub goal: String,
    pub description: String,
    pub archived: bool,
    pub revision: u32,
    pub article_count: u32,
    pub note_count: u32,
    pub report_count: u32,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
pub struct ReadingTopicDetail {
    pub topic: ReadingTopicSummary,
    pub article_ids: Vec<String>,
    pub note_ids: Vec<String>,
}

#[derive(Debug, Clone, Deserialize, specta::Type)]
pub struct SaveReadingTopicInput {
    pub id: Option<String>,
    pub title: String,
    pub goal: String,
    pub description: String,
    pub archived: Option<bool>,
    pub article_ids: Option<Vec<String>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "snake_case")]
pub enum TopicReportKind {
    Qa,
    Novelty,
}

impl TopicReportKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Qa => "qa",
            Self::Novelty => "novelty",
        }
    }

    pub fn from_db(raw: &str) -> Option<Self> {
        match raw {
            "qa" => Some(Self::Qa),
            "novelty" => Some(Self::Novelty),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(deny_unknown_fields)]
pub struct NoveltyFinding {
    pub kind: String,
    pub title: String,
    pub explanation: String,
    #[serde(rename = "targetReferences")]
    pub target_references: Vec<SourceReference>,
    #[serde(rename = "priorReferences")]
    pub prior_references: Vec<SourceReference>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
pub struct PriorArticleInfo {
    pub article_id: String,
    pub title: String,
    pub basis: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
pub struct TopicReport {
    pub id: String,
    pub topic_id: String,
    pub kind: TopicReportKind,
    pub article_id: String,
    pub question: String,
    pub markdown: String,
    pub references: Vec<SourceReference>,
    pub findings: Vec<NoveltyFinding>,
    pub prior_articles: Vec<PriorArticleInfo>,
    pub used_note_ids: Vec<String>,
    pub reading_context: ReadingContextSnapshot,
    pub snapshot_revision: u32,
    pub model_name: String,
    pub created_at: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(deny_unknown_fields)]
pub struct InterestSuggestion {
    pub name: String,
    pub reason: String,
    #[serde(rename = "sourceKind")]
    pub source_kind: String,
    #[serde(rename = "sourceId")]
    pub source_id: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
pub struct ReaderProfileStats {
    pub articles: u32,
    pub favorites: u32,
    pub analyzed: u32,
    pub unread: u32,
    pub reading: u32,
    pub read: u32,
    pub revisit: u32,
    pub mastered_records: u32,
    pub total_notes: u32,
    pub open_questions: u32,
    pub open_actions: u32,
    pub verified_action_tasks: u32,
    pub total_practice_runs: u32,
    pub category_counts: Vec<(String, u32)>,
    pub top_tags: Vec<(String, u32)>,
    pub recent_notes: Vec<ReadingNoteItem>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
pub struct ReaderInsight {
    pub id: String,
    pub markdown: String,
    pub interests: Vec<InterestSuggestion>,
    pub model_name: String,
    pub created_at: String,
}
