//! 阶段 E：AI 阅读分析、阅读背景设置、反馈、分类标签图谱与后台任务强类型领域模型。
//! 同时集中实现 E7 共用引用校验（严格未知字段拒收与去空白精确子串匹配）。

use std::collections::{HashMap, HashSet};

use serde::{Deserialize, Serialize};

use crate::domain::error::{AppError, AppResult};

pub const MAX_FEEDBACK_HISTORY: usize = 20;
pub const MAX_CLASSIFICATION_TAGS: usize = 5;
pub const MAX_TAG_CHARS: usize = 40;
pub const MAX_ASSESSMENT_CHARS: usize = 600;

/// 固定主题分类清单（与 InsightLens `domain.Categories()` 一致）。
pub const READING_CATEGORIES: &[(&str, &str)] = &[
    ("ai", "人工智能"),
    ("development", "软件开发"),
    ("architecture", "系统架构"),
    ("data", "数据与存储"),
    ("security", "安全"),
    ("operations", "运维与可靠性"),
    ("industry", "行业动态"),
    ("other", "其他"),
];

pub fn is_valid_category(id: &str) -> bool {
    READING_CATEGORIES.iter().any(|(code, _)| *code == id)
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
pub struct ReadingCategory {
    pub id: String,
    pub label: String,
}

pub fn reading_categories() -> Vec<ReadingCategory> {
    READING_CATEGORIES
        .iter()
        .map(|(id, label)| ReadingCategory {
            id: (*id).to_owned(),
            label: (*label).to_owned(),
        })
        .collect()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "snake_case")]
pub enum ReadingDepth {
    Beginner,
    #[default]
    Practical,
    Advanced,
}

impl ReadingDepth {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Beginner => "beginner",
            Self::Practical => "practical",
            Self::Advanced => "advanced",
        }
    }

    pub fn from_db(raw: &str) -> Option<Self> {
        match raw {
            "beginner" => Some(Self::Beginner),
            "practical" => Some(Self::Practical),
            "advanced" => Some(Self::Advanced),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "snake_case")]
pub enum ReadingFeedbackRating {
    Useful,
    NotUseful,
    Misjudged,
    Mastered,
}

impl ReadingFeedbackRating {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Useful => "useful",
            Self::NotUseful => "not_useful",
            Self::Misjudged => "misjudged",
            Self::Mastered => "mastered",
        }
    }

    pub fn from_db(raw: &str) -> Option<Self> {
        match raw {
            "useful" => Some(Self::Useful),
            "not_useful" => Some(Self::NotUseful),
            "misjudged" => Some(Self::Misjudged),
            "mastered" => Some(Self::Mastered),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "snake_case")]
pub enum AnalysisMode {
    Card,
    Deep,
}

impl AnalysisMode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Card => "card",
            Self::Deep => "deep",
        }
    }

    pub fn from_db(raw: &str) -> Option<Self> {
        match raw {
            "card" => Some(Self::Card),
            "deep" => Some(Self::Deep),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "snake_case")]
pub enum ReadingVerdict {
    Read,
    Skim,
    Skip,
}

impl ReadingVerdict {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Read => "read",
            Self::Skim => "skim",
            Self::Skip => "skip",
        }
    }

    pub fn from_db(raw: &str) -> Option<Self> {
        match raw {
            "read" => Some(Self::Read),
            "skim" => Some(Self::Skim),
            "skip" => Some(Self::Skip),
            _ => None,
        }
    }
}

/// 阅读背景、讲解方式与运行上限（与个人画像 G8 共用）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
pub struct ReadingPreferences {
    pub project: String,
    pub goal: String,
    pub focus: String,
    pub knowledge: String,
    pub display_name: String,
    pub background: String,
    pub interests: Vec<String>,
    pub depth: ReadingDepth,
    pub max_import_concurrency: u32,
    pub max_analysis_concurrency: u32,
    pub request_timeout_secs: u32,
    pub max_article_chars: u32,
    pub max_images: u32,
    pub max_chat_input_chars: u32,
    pub max_chat_output_tokens: u32,
    pub updated_at: String,
}

impl Default for ReadingPreferences {
    fn default() -> Self {
        Self {
            project: String::new(),
            goal: String::new(),
            focus: String::new(),
            knowledge: String::new(),
            display_name: String::new(),
            background: String::new(),
            interests: Vec::new(),
            depth: ReadingDepth::Practical,
            max_import_concurrency: 2,
            max_analysis_concurrency: 2,
            request_timeout_secs: 180,
            max_article_chars: 80_000,
            max_images: 20,
            max_chat_input_chars: 24_000,
            max_chat_output_tokens: 16_384,
            updated_at: String::new(),
        }
    }
}

#[derive(Debug, Clone, Deserialize, specta::Type)]
pub struct SaveReadingPreferencesInput {
    pub project: String,
    pub goal: String,
    pub focus: String,
    pub knowledge: String,
    pub display_name: String,
    pub background: String,
    pub interests: Vec<String>,
    pub depth: ReadingDepth,
    pub max_import_concurrency: Option<u32>,
    pub max_analysis_concurrency: Option<u32>,
    pub request_timeout_secs: Option<u32>,
    pub max_article_chars: Option<u32>,
    pub max_images: Option<u32>,
    pub max_chat_input_chars: Option<u32>,
    pub max_chat_output_tokens: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
pub struct ReadingFeedback {
    pub article_id: String,
    pub rating: ReadingFeedbackRating,
    pub note: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
pub struct FeedbackSnapshotItem {
    #[serde(rename = "articleId")]
    pub article_id: String,
    pub title: String,
    pub rating: ReadingFeedbackRating,
    pub note: String,
    #[serde(rename = "updatedAt")]
    pub updated_at: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default, specta::Type)]
pub struct PreferencesSnapshot {
    pub project: String,
    pub goal: String,
    pub focus: String,
    pub knowledge: String,
    #[serde(rename = "displayName")]
    pub display_name: String,
    pub background: String,
    pub interests: Vec<String>,
    pub depth: ReadingDepth,
}

/// 每次分析/问答保存的阅读背景快照（保障历史结果不可变）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default, specta::Type)]
pub struct ReadingContextSnapshot {
    pub preferences: PreferencesSnapshot,
    pub feedback: Vec<FeedbackSnapshotItem>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(deny_unknown_fields)]
pub struct EvidenceItem {
    #[serde(rename = "blockId")]
    pub block_id: String,
    pub quote: String,
    pub note: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(deny_unknown_fields)]
pub struct SourceReference {
    #[serde(rename = "articleId")]
    pub article_id: String,
    #[serde(rename = "blockId")]
    pub block_id: String,
    pub quote: String,
    pub note: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SourcePassage {
    #[serde(rename = "articleId")]
    pub article_id: String,
    #[serde(rename = "blockId")]
    pub block_id: String,
    #[serde(rename = "contentHash")]
    pub content_hash: String,
    pub title: String,
    #[serde(rename = "sourceUrl")]
    pub source_url: String,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(deny_unknown_fields)]
pub struct ReadingAssessment {
    pub quality: String,
    pub relevance: String,
    pub gain: String,
    #[serde(rename = "readingPath")]
    pub reading_path: String,
    pub limitations: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(deny_unknown_fields)]
pub struct ArticleClassification {
    pub category: String,
    pub tags: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
pub struct ArticleClassificationRecord {
    pub article_id: String,
    pub category: String,
    pub tags: Vec<String>,
    pub manual: bool,
    pub updated_at: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
pub struct ArticleAnalysis {
    pub id: String,
    pub article_id: String,
    pub content_hash: String,
    pub mode: AnalysisMode,
    pub reading_verdict: ReadingVerdict,
    pub reason: String,
    pub markdown: String,
    pub evidence: Vec<EvidenceItem>,
    pub assessment: ReadingAssessment,
    pub classification: ArticleClassification,
    pub reading_context: ReadingContextSnapshot,
    pub model_name: String,
    pub image_count: u32,
    pub created_at: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
pub struct TagStat {
    pub tag: String,
    pub count: u32,
    pub aliases: Vec<String>,
    pub parent: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
pub struct TagAlias {
    pub alias: String,
    pub canonical: String,
    pub created_at: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
pub struct TagRelation {
    pub tag: String,
    pub parent: String,
    pub created_at: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
pub struct TagMergeSuggestion {
    pub alias: String,
    pub canonical: String,
    pub reason: String,
    pub created_at: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
pub struct TagGraphOverview {
    pub tags: Vec<TagStat>,
    pub aliases: Vec<TagAlias>,
    pub relations: Vec<TagRelation>,
    pub suggestions: Vec<TagMergeSuggestion>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "snake_case")]
pub enum TaskState {
    Queued,
    Running,
    Saving,
    Completed,
    Failed,
    Cancelled,
}

impl TaskState {
    pub fn is_finished(self) -> bool {
        matches!(self, Self::Completed | Self::Failed | Self::Cancelled)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
pub struct TaskSnapshot {
    pub id: String,
    pub kind: String,
    pub article_id: Option<String>,
    pub topic_id: Option<String>,
    pub title: String,
    pub source_url: String,
    pub state: TaskState,
    pub stage: String,
    pub message: String,
    pub error: Option<String>,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
pub struct TaskStreamEvent {
    pub task_id: String,
    pub article_id: Option<String>,
    pub chunk: String,
    pub clear: bool,
}

/// 移除所有 Unicode 空白（用于 E7 引文精确连续匹配）。
pub fn without_whitespace(input: &str) -> String {
    input.chars().filter(|c| !c.is_whitespace()).collect()
}

/// 校验分类 ID 与 1–5 条标签（禁 `#` / 换行 / 重复 / 超长）。
pub fn validate_classification(class: &ArticleClassification) -> AppResult<()> {
    if !is_valid_category(&class.category) {
        return Err(AppError::Validation(format!(
            "不支持的文章分类: {}",
            class.category
        )));
    }
    if class.tags.is_empty() || class.tags.len() > MAX_CLASSIFICATION_TAGS {
        return Err(AppError::Validation(format!(
            "文章标签数量需在 1 至 {MAX_CLASSIFICATION_TAGS} 个之间"
        )));
    }
    let mut seen = HashSet::new();
    for tag in &class.tags {
        validate_single_tag(tag)?;
        let key = tag.to_ascii_lowercase();
        if !seen.insert(key) {
            return Err(AppError::Validation(format!("标签重复: {tag}")));
        }
    }
    Ok(())
}

pub fn validate_single_tag(tag: &str) -> AppResult<()> {
    if tag.trim() != tag || tag.is_empty() {
        return Err(AppError::Validation("标签不能为空或包含首尾空白".into()));
    }
    if tag.starts_with('#') {
        return Err(AppError::Validation("标签不能以 # 开头".into()));
    }
    if tag.chars().any(|c| matches!(c, '\r' | '\n' | '\t')) {
        return Err(AppError::Validation("标签必须为单行文本".into()));
    }
    if tag.chars().count() > MAX_TAG_CHARS {
        return Err(AppError::Validation(format!(
            "单个标签不能超过 {MAX_TAG_CHARS} 个字符"
        )));
    }
    Ok(())
}

pub fn validate_assessment(a: &ReadingAssessment) -> AppResult<()> {
    for (name, val) in [
        ("quality", &a.quality),
        ("relevance", &a.relevance),
        ("gain", &a.gain),
        ("readingPath", &a.reading_path),
        ("limitations", &a.limitations),
    ] {
        let trimmed = val.trim();
        if trimmed.is_empty() {
            return Err(AppError::Validation(format!(
                "阅读评价字段 {name} 不能为空"
            )));
        }
        if trimmed.chars().count() > MAX_ASSESSMENT_CHARS {
            return Err(AppError::Validation(format!(
                "阅读评价字段 {name} 超过 {MAX_ASSESSMENT_CHARS} 个字符"
            )));
        }
    }
    Ok(())
}

/// E7 单篇文章引文校验：验证每个 `blockId` 存在、引文去空白后非空且为对应片段连续子串。
pub fn validate_evidence_items(
    evidence: &[EvidenceItem],
    blocks_by_id: &HashMap<&str, &str>,
    min_items: usize,
    max_items: usize,
) -> AppResult<()> {
    if evidence.len() < min_items || evidence.len() > max_items {
        return Err(AppError::Validation(format!(
            "引文数量需在 {min_items} 至 {max_items} 条之间，实际为 {} 条",
            evidence.len()
        )));
    }
    let mut seen = HashSet::new();
    for (idx, item) in evidence.iter().enumerate() {
        let Some(block_text) = blocks_by_id.get(item.block_id.as_str()) else {
            return Err(AppError::Validation(format!(
                "第 {} 条引文的片段编号 {} 不存在",
                idx + 1,
                item.block_id
            )));
        };
        let norm_quote = without_whitespace(&item.quote);
        if norm_quote.is_empty() || item.note.trim().is_empty() {
            return Err(AppError::Validation(format!(
                "第 {} 条引文缺少引用文字或说明",
                idx + 1
            )));
        }
        let norm_block = without_whitespace(block_text);
        if !norm_block.contains(&norm_quote) {
            return Err(AppError::Validation(format!(
                "第 {} 条引文与片段 {} 的原文不匹配",
                idx + 1,
                item.block_id
            )));
        }
        if !seen.insert((item.block_id.as_str(), norm_quote)) {
            return Err(AppError::Validation(format!(
                "第 {} 条引文重复引用了相同片段文字",
                idx + 1
            )));
        }
    }
    Ok(())
}

/// E7 跨文章引文校验：核对 `(articleId, blockId)` 在输入 `passages` 内、精确连续匹配且不重复。
pub fn validate_source_references(
    refs: &[SourceReference],
    passages: &[SourcePassage],
    min_items: usize,
    max_items: usize,
) -> AppResult<()> {
    if refs.len() < min_items || refs.len() > max_items {
        return Err(AppError::Validation(format!(
            "资料引用数量需在 {min_items} 至 {max_items} 条之间，实际为 {} 条",
            refs.len()
        )));
    }
    let mut lookup: HashMap<(&str, &str), String> = HashMap::with_capacity(passages.len());
    for p in passages {
        lookup.insert(
            (p.article_id.as_str(), p.block_id.as_str()),
            without_whitespace(&p.text),
        );
    }
    let mut seen: HashSet<(&str, &str, String)> = HashSet::with_capacity(refs.len());
    for (idx, r) in refs.iter().enumerate() {
        let Some(norm_block) = lookup.get(&(r.article_id.as_str(), r.block_id.as_str())) else {
            return Err(AppError::Validation(format!(
                "第 {} 项资料引用没有对应的文章与片段 ({} / {})",
                idx + 1,
                r.article_id,
                r.block_id
            )));
        };
        let norm_quote = without_whitespace(&r.quote);
        if norm_quote.is_empty() || r.note.trim().is_empty() {
            return Err(AppError::Validation(format!(
                "第 {} 项资料引用缺少原文摘录或说明",
                idx + 1
            )));
        }
        if !norm_block.contains(&norm_quote) {
            return Err(AppError::Validation(format!(
                "第 {} 项资料引用与片段 {} 原文不连续或不匹配",
                idx + 1,
                r.block_id
            )));
        }
        let key = (r.article_id.as_str(), r.block_id.as_str(), norm_quote);
        if !seen.insert(key) {
            return Err(AppError::Validation(format!(
                "第 {} 项资料引用重复使用相同引文",
                idx + 1
            )));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn evidence_and_source_reference_validation_enforces_exact_substring_and_dedup() {
        let mut blocks = HashMap::new();
        blocks.insert("block_0001", "Rust 所有权模型 在编译期 检查内存安全。");
        let ok = vec![EvidenceItem {
            block_id: "block_0001".into(),
            quote: "所有权模型在编译期检查内存安全".into(),
            note: "支持无 GC 结论".into(),
        }];
        assert!(validate_evidence_items(&ok, &blocks, 1, 3).is_ok());

        let bad_block = vec![EvidenceItem {
            block_id: "block_9999".into(),
            quote: "所有权模型".into(),
            note: "错片段".into(),
        }];
        assert!(validate_evidence_items(&bad_block, &blocks, 1, 3).is_err());

        let bad_quote = vec![EvidenceItem {
            block_id: "block_0001".into(),
            quote: "所有权模型...内存安全".into(),
            note: "含省略号拼凑".into(),
        }];
        assert!(validate_evidence_items(&bad_quote, &blocks, 1, 3).is_err());

        let dup = vec![ok[0].clone(), ok[0].clone()];
        assert!(validate_evidence_items(&dup, &blocks, 1, 3).is_err());

        let passages = vec![SourcePassage {
            article_id: "a1".into(),
            block_id: "block_0001".into(),
            content_hash: "h1".into(),
            title: "文章1".into(),
            source_url: "https://example.com/1".into(),
            text: "SQLite WAL 模式支持读写并发。".into(),
        }];
        let bad_article = vec![SourceReference {
            article_id: "a2".into(),
            block_id: "block_0001".into(),
            quote: "SQLite WAL 模式".into(),
            note: "错版本".into(),
        }];
        assert!(validate_source_references(&bad_article, &passages, 1, 6).is_err());
    }
}
