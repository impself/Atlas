//! 阶段 F：单篇阅读助手、文章记忆、本地全文检索、全馆研究与多篇比较领域模型。

use serde::{Deserialize, Serialize};

use crate::domain::reading_ai::{ReadingContextSnapshot, SourceReference};

pub const MAX_CHAT_QUESTION_CHARS: usize = 2_000;
pub const MAX_CHAT_SELECTION_CHARS: usize = 2_000;
pub const MAX_MEMORIES_PER_VERSION: usize = 12;
pub const MAX_MEMORY_CONTENT_CHARS: usize = 600;
pub const MAX_COMPARE_ARTICLES: usize = 12;
pub const MIN_COMPARE_ARTICLES: usize = 2;
pub const COMPARE_CONTEXT_BUDGET_CHARS: usize = 96_000;
pub const LOCAL_SEARCH_PER_ARTICLE_LIMIT: usize = 6;
pub const LOCAL_SEARCH_TOTAL_LIMIT: usize = 60;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "snake_case")]
pub enum ChatMemoryKind {
    Note,
    Correction,
    Mastered,
}

impl ChatMemoryKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Note => "note",
            Self::Correction => "correction",
            Self::Mastered => "mastered",
        }
    }

    pub fn from_db(raw: &str) -> Option<Self> {
        match raw {
            "note" => Some(Self::Note),
            "correction" => Some(Self::Correction),
            "mastered" => Some(Self::Mastered),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default, specta::Type)]
pub struct ChatContextUsage {
    pub input_characters: u32,
    pub input_limit: u32,
    pub output_tokens: u32,
    pub source_blocks: u32,
    pub total_blocks: u32,
    pub total_turns: u32,
    pub analysis_used: bool,
    pub recalled_turn_ids: Vec<String>,
    pub memory_ids: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
pub struct ArticleChatTurn {
    pub id: String,
    pub article_id: String,
    pub content_hash: String,
    pub question: String,
    pub selection_block_id: String,
    pub selection_quote: String,
    pub analysis_id: String,
    pub markdown: String,
    pub references: Vec<SourceReference>,
    pub context_usage: ChatContextUsage,
    pub model_name: String,
    pub created_at: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
pub struct ArticleChatMemory {
    pub id: String,
    pub article_id: String,
    pub content_hash: String,
    pub source_turn_id: String,
    pub kind: ChatMemoryKind,
    pub content: String,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Deserialize, specta::Type)]
pub struct AskArticleChatInput {
    pub article_id: String,
    pub content_hash: String,
    pub question: String,
    pub selection_block_id: Option<String>,
    pub selection_quote: Option<String>,
    pub analysis_id: Option<String>,
}

#[derive(Debug, Clone, Deserialize, specta::Type)]
pub struct SaveChatMemoryInput {
    pub article_id: String,
    pub content_hash: String,
    pub source_turn_id: String,
    pub kind: ChatMemoryKind,
    pub content: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
pub struct SourceSearchHit {
    pub article_id: String,
    pub content_hash: String,
    pub title: String,
    pub source_url: String,
    pub block_id: String,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
pub struct SourceSearchResult {
    pub total: u32,
    pub hits: Vec<SourceSearchHit>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "snake_case")]
pub enum ResearchKind {
    Research,
    Compare,
}

impl ResearchKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Research => "research",
            Self::Compare => "compare",
        }
    }

    pub fn from_db(raw: &str) -> Option<Self> {
        match raw {
            "research" => Some(Self::Research),
            "compare" => Some(Self::Compare),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
pub struct ResearchReportSummary {
    pub id: String,
    pub kind: ResearchKind,
    pub question: String,
    pub total_matches: u32,
    pub source_count: u32,
    pub model_name: String,
    pub created_at: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
pub struct ResearchReport {
    pub id: String,
    pub kind: ResearchKind,
    pub question: String,
    pub keywords: Vec<String>,
    pub total_matches: u32,
    pub source_count: u32,
    pub article_ids: Vec<String>,
    pub markdown: String,
    pub references: Vec<SourceReference>,
    pub reading_context: ReadingContextSnapshot,
    pub model_name: String,
    pub created_at: String,
}
