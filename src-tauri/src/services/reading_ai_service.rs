//! 阶段 E：AI 阅读分析、阅读背景、反馈、分类与标签图谱核心服务。

use std::{
    collections::{HashMap, HashSet},
    fs,
    sync::Arc,
    time::Duration,
};

use base64::Engine;
use rusqlite::{Connection, OptionalExtension, Transaction, params};
use serde::Deserialize;
use uuid::Uuid;

use crate::db::DbHandle;
use crate::domain::{
    error::{AppError, AppResult},
    now_utc_rfc3339,
    reading::{ArticleDetail, ImportArticleResult},
    reading_ai::{
        AnalysisMode, ArticleAnalysis, ArticleClassification, ArticleClassificationRecord,
        EvidenceItem, FeedbackSnapshotItem, MAX_FEEDBACK_HISTORY, PreferencesSnapshot,
        READING_CATEGORIES, ReadingAssessment, ReadingCategory, ReadingContextSnapshot,
        ReadingDepth, ReadingFeedback, ReadingFeedbackRating, ReadingPreferences, ReadingVerdict,
        SaveReadingPreferencesInput, TagAlias, TagGraphOverview, TagMergeSuggestion, TagRelation,
        TagStat, TaskSnapshot, TaskState, reading_categories, validate_assessment,
        validate_classification, validate_evidence_items, validate_single_tag,
    },
};
use crate::services::{
    ai_service::AiService,
    reading_ai_client::{
        ImageAttachment, StreamRequestConfig, complete_stream_json, parse_strict_json,
    },
    reading_service::ReadingService,
    task_manager::{TaskManager, TaskSpec},
    unknown_db_value,
};

const ANALYSIS_PROMPT: &str = include_str!("prompts/article-analysis.md");
const CLASSIFICATION_PROMPT: &str = include_str!("prompts/article-classification.md");

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct RawAnalysisOutput {
    assessment: ReadingAssessment,
    markdown: String,
    #[serde(rename = "readingVerdict")]
    reading_verdict: String,
    reason: String,
    evidence: Vec<EvidenceItem>,
    classification: ArticleClassification,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct RawClassificationOutput {
    category: String,
    tags: Vec<String>,
}

pub struct ReadingAiService {
    db: DbHandle,
    ai: Arc<AiService>,
    reading: Arc<ReadingService>,
    tasks: Arc<TaskManager>,
}

impl ReadingAiService {
    pub fn new(
        db: DbHandle,
        ai: Arc<AiService>,
        reading: Arc<ReadingService>,
        tasks: Arc<TaskManager>,
    ) -> Self {
        let svc = Self {
            db,
            ai,
            reading,
            tasks,
        };
        // 启动时对齐并发配置
        if let Ok(prefs) = svc.get_preferences() {
            svc.tasks.update_limits(
                prefs.max_import_concurrency as usize,
                prefs.max_analysis_concurrency as usize,
            );
        }
        svc
    }

    pub fn categories(&self) -> Vec<ReadingCategory> {
        reading_categories()
    }

    pub fn list_tasks(&self) -> Vec<TaskSnapshot> {
        self.tasks.list()
    }

    pub fn cancel_task(&self, task_id: &str) -> AppResult<bool> {
        self.tasks.cancel(task_id)
    }

    /// 异步排队导入公开链接（受 `imports` 信号量与同 URL 互斥保护）。
    pub fn start_import_url(&self, raw_url: String) -> AppResult<TaskSnapshot> {
        let canonical = crate::services::article_importer::canonical_source_url(&raw_url)?;
        let url_str = canonical.to_string();
        let reading = Arc::clone(&self.reading);
        let title_hint = canonical.host_str().unwrap_or("文章").to_owned();
        let url_for_work = url_str.clone();
        self.tasks.spawn(
            TaskSpec {
                id: None,
                kind: "import".into(),
                article_id: None,
                topic_id: None,
                source_url: url_str,
                title: title_hint,
            },
            move |ctx| {
                if ctx.is_cancelled() {
                    return Err(AppError::Cancelled("任务已取消".into()));
                }
                ctx.stage(TaskState::Running, "fetching", "正在抓取正文与图片");
                let res: ImportArticleResult =
                    reading.save_from_url_with_cancel(&url_for_work, Some(&ctx.cancel))?;
                ctx.set_meta(Some(res.article.article.title), None);
                Ok(())
            },
        )
    }

    // -----------------------------------------------------------------------
    // E3：阅读背景、运行上限与反馈
    // -----------------------------------------------------------------------

    pub fn get_preferences(&self) -> AppResult<ReadingPreferences> {
        self.db.with_conn(|conn| fetch_preferences(conn))
    }

    pub fn save_preferences(
        &self,
        input: SaveReadingPreferencesInput,
    ) -> AppResult<ReadingPreferences> {
        let mut interests = Vec::new();
        let mut seen = HashSet::new();
        for raw in input.interests {
            let trimmed = raw.trim();
            if trimmed.is_empty() {
                continue;
            }
            if trimmed.chars().count() > 40 {
                return Err(AppError::Validation(
                    "关注主题单条不能超过 40 个字符".into(),
                ));
            }
            let key = trimmed.to_ascii_lowercase();
            if seen.insert(key) {
                interests.push(trimmed.to_owned());
            }
            if interests.len() > 16 {
                return Err(AppError::Validation("关注主题最多保留 16 项".into()));
            }
        }
        let existing = self.get_preferences()?;
        let max_import = input
            .max_import_concurrency
            .unwrap_or(existing.max_import_concurrency)
            .clamp(1, 16);
        let max_analysis = input
            .max_analysis_concurrency
            .unwrap_or(existing.max_analysis_concurrency)
            .clamp(1, 16);
        let timeout_secs = input
            .request_timeout_secs
            .unwrap_or(existing.request_timeout_secs)
            .clamp(15, 600);
        let max_article_chars = input
            .max_article_chars
            .unwrap_or(existing.max_article_chars)
            .clamp(4_000, 500_000);
        let max_images = input.max_images.unwrap_or(existing.max_images).clamp(1, 40);
        let max_chat_input_chars = input
            .max_chat_input_chars
            .unwrap_or(existing.max_chat_input_chars)
            .clamp(4_000, 120_000);
        let max_chat_output_tokens = input
            .max_chat_output_tokens
            .unwrap_or(existing.max_chat_output_tokens)
            .clamp(1_024, 65_536);

        let now = now_utc_rfc3339();
        let interests_json = serde_json::to_string(&interests)
            .map_err(|e| AppError::Internal(format!("序列化关注主题失败: {e}")))?;

        let saved = self.db.with_conn(|conn| {
            conn.execute(
                "INSERT INTO reading_preferences (
                    id, project, goal, focus, knowledge, display_name, background,
                    interests_json, depth, max_import_concurrency, max_analysis_concurrency,
                    request_timeout_secs, max_article_chars, max_images,
                    max_chat_input_chars, max_chat_output_tokens, updated_at
                 ) VALUES (1, ?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16)
                 ON CONFLICT(id) DO UPDATE SET
                    project = excluded.project,
                    goal = excluded.goal,
                    focus = excluded.focus,
                    knowledge = excluded.knowledge,
                    display_name = excluded.display_name,
                    background = excluded.background,
                    interests_json = excluded.interests_json,
                    depth = excluded.depth,
                    max_import_concurrency = excluded.max_import_concurrency,
                    max_analysis_concurrency = excluded.max_analysis_concurrency,
                    request_timeout_secs = excluded.request_timeout_secs,
                    max_article_chars = excluded.max_article_chars,
                    max_images = excluded.max_images,
                    max_chat_input_chars = excluded.max_chat_input_chars,
                    max_chat_output_tokens = excluded.max_chat_output_tokens,
                    updated_at = excluded.updated_at",
                params![
                    input.project.trim(),
                    input.goal.trim(),
                    input.focus.trim(),
                    input.knowledge.trim(),
                    input.display_name.trim(),
                    input.background.trim(),
                    interests_json,
                    input.depth.as_str(),
                    i64::from(max_import),
                    i64::from(max_analysis),
                    i64::from(timeout_secs),
                    i64::from(max_article_chars),
                    i64::from(max_images),
                    i64::from(max_chat_input_chars),
                    i64::from(max_chat_output_tokens),
                    &now,
                ],
            )?;
            fetch_preferences(conn)
        })?;

        self.tasks
            .update_limits(max_import as usize, max_analysis as usize);
        Ok(saved)
    }

    pub fn get_feedback(&self, article_id: &str) -> AppResult<Option<ReadingFeedback>> {
        self.db.with_conn(|conn| {
            conn.query_row(
                "SELECT article_id, rating, note, updated_at FROM reading_feedback WHERE article_id = ?1",
                params![article_id],
                |row| {
                    let rating_raw: String = row.get(1)?;
                    let rating = ReadingFeedbackRating::from_db(&rating_raw)
                        .ok_or_else(|| unknown_db_value("reading_feedback.rating", &rating_raw))?;
                    Ok(ReadingFeedback {
                        article_id: row.get(0)?,
                        rating,
                        note: row.get(2)?,
                        updated_at: row.get(3)?,
                    })
                },
            )
            .optional()
            .map_err(AppError::from)
        })
    }

    pub fn set_feedback(
        &self,
        article_id: &str,
        rating: ReadingFeedbackRating,
        note: String,
    ) -> AppResult<ReadingFeedback> {
        let trimmed_note = note.trim().to_owned();
        if trimmed_note.chars().count() > 2_000 {
            return Err(AppError::Validation("反馈说明不能超过 2000 个字符".into()));
        }
        let now = now_utc_rfc3339();
        self.db.with_conn(|conn| {
            let exists: bool = conn.query_row(
                "SELECT EXISTS(SELECT 1 FROM articles WHERE id = ?1)",
                params![article_id],
                |r| r.get(0),
            )?;
            if !exists {
                return Err(AppError::NotFound("文章不存在".into()));
            }
            conn.execute(
                "INSERT INTO reading_feedback (article_id, rating, note, updated_at)
                 VALUES (?1, ?2, ?3, ?4)
                 ON CONFLICT(article_id) DO UPDATE SET
                    rating = excluded.rating,
                    note = excluded.note,
                    updated_at = excluded.updated_at",
                params![article_id, rating.as_str(), &trimmed_note, &now],
            )?;
            Ok(ReadingFeedback {
                article_id: article_id.to_owned(),
                rating,
                note: trimmed_note,
                updated_at: now,
            })
        })
    }

    pub fn clear_feedback(&self, article_id: &str) -> AppResult<()> {
        self.db.with_conn(|conn| {
            conn.execute(
                "DELETE FROM reading_feedback WHERE article_id = ?1",
                params![article_id],
            )?;
            Ok(())
        })
    }

    pub fn build_context_snapshot(
        &self,
        feedback_limit: usize,
    ) -> AppResult<ReadingContextSnapshot> {
        self.db.with_conn(|conn| {
            let prefs = fetch_preferences(conn)?;
            let mut stmt = conn.prepare(
                "SELECT f.article_id, a.title, f.rating, f.note, f.updated_at
                 FROM reading_feedback f
                 JOIN articles a ON a.id = f.article_id
                 ORDER BY f.updated_at DESC
                 LIMIT ?1",
            )?;
            let feedback = stmt
                .query_map(params![feedback_limit as i64], |row| {
                    let rating_raw: String = row.get(2)?;
                    let rating = ReadingFeedbackRating::from_db(&rating_raw)
                        .ok_or_else(|| unknown_db_value("reading_feedback.rating", &rating_raw))?;
                    Ok(FeedbackSnapshotItem {
                        article_id: row.get(0)?,
                        title: row.get(1)?,
                        rating,
                        note: row.get(3)?,
                        updated_at: row.get(4)?,
                    })
                })?
                .collect::<Result<Vec<_>, _>>()?;
            Ok(ReadingContextSnapshot {
                preferences: PreferencesSnapshot {
                    project: prefs.project,
                    goal: prefs.goal,
                    focus: prefs.focus,
                    knowledge: prefs.knowledge,
                    display_name: prefs.display_name,
                    background: prefs.background,
                    interests: prefs.interests,
                    depth: prefs.depth,
                },
                feedback,
            })
        })
    }

    // -----------------------------------------------------------------------
    // E4 / E5 / E6：阅读卡、深入分析与可选图文消息
    // -----------------------------------------------------------------------

    pub fn list_analyses(&self, article_id: &str) -> AppResult<Vec<ArticleAnalysis>> {
        self.db.with_conn(|conn| {
            let mut stmt = conn.prepare(
                "SELECT id, article_id, content_hash, mode, reading_verdict, reason, markdown,
                        evidence_json, assessment_json, classification_json, reading_context_json,
                        model_name, image_count, created_at
                 FROM article_analyses
                 WHERE article_id = ?1
                 ORDER BY created_at DESC, rowid DESC",
            )?;
            let rows = stmt
                .query_map(params![article_id], |row| {
                    let mode_raw: String = row.get(3)?;
                    let mode = AnalysisMode::from_db(&mode_raw)
                        .ok_or_else(|| unknown_db_value("article_analyses.mode", &mode_raw))?;
                    let verdict_raw: String = row.get(4)?;
                    let verdict = ReadingVerdict::from_db(&verdict_raw).ok_or_else(|| {
                        unknown_db_value("article_analyses.reading_verdict", &verdict_raw)
                    })?;
                    let evidence_json: String = row.get(7)?;
                    let assessment_json: String = row.get(8)?;
                    let class_json: String = row.get(9)?;
                    let ctx_json: String = row.get(10)?;
                    let evidence: Vec<EvidenceItem> =
                        serde_json::from_str(&evidence_json).unwrap_or_default();
                    let assessment: ReadingAssessment = serde_json::from_str(&assessment_json)
                        .unwrap_or_else(|_| ReadingAssessment {
                            quality: "未记录".into(),
                            relevance: "未记录".into(),
                            gain: "未记录".into(),
                            reading_path: "未记录".into(),
                            limitations: "未记录".into(),
                        });
                    let classification: ArticleClassification = serde_json::from_str(&class_json)
                        .unwrap_or_else(|_| ArticleClassification {
                            category: "other".into(),
                            tags: Vec::new(),
                        });
                    let reading_context: ReadingContextSnapshot =
                        serde_json::from_str(&ctx_json).unwrap_or_default();
                    Ok(ArticleAnalysis {
                        id: row.get(0)?,
                        article_id: row.get(1)?,
                        content_hash: row.get(2)?,
                        mode,
                        reading_verdict: verdict,
                        reason: row.get(5)?,
                        markdown: row.get(6)?,
                        evidence,
                        assessment,
                        classification,
                        reading_context,
                        model_name: row.get(11)?,
                        image_count: row.get::<_, i64>(12)? as u32,
                        created_at: row.get(13)?,
                    })
                })?
                .collect::<Result<Vec<_>, _>>()?;
            Ok(rows)
        })
    }

    pub fn start_analysis(
        &self,
        article_id: String,
        mode: AnalysisMode,
        include_images: bool,
    ) -> AppResult<TaskSnapshot> {
        let (endpoint, api_key, model, _ai_timeout) = self.ai.resolve_runtime_config()?;
        let detail = self.reading.get_article(&article_id)?;
        let prefs = self.get_preferences()?;
        let reading_context = self.build_context_snapshot(MAX_FEEDBACK_HISTORY)?;
        let header_timeout =
            Duration::from_secs(u64::from(prefs.request_timeout_secs.clamp(15, 600)));

        let db = self.db.clone();
        let title = detail.article.title.clone();
        let source_url = detail.article.source_url.clone();
        let kind = match mode {
            AnalysisMode::Card => "card",
            AnalysisMode::Deep => "analysis",
        }
        .to_owned();

        self.tasks.spawn(
            TaskSpec {
                id: None,
                kind,
                article_id: Some(article_id.clone()),
                topic_id: None,
                source_url,
                title,
            },
            move |ctx| {
                let images = if include_images {
                    load_article_images(&db, &detail)?
                } else {
                    Vec::new()
                };
                let user_payload = build_analysis_user_payload(&detail, mode, &reading_context)?;
                let cfg = StreamRequestConfig {
                    endpoint,
                    api_key,
                    model: model.clone(),
                    header_timeout,
                    idle_timeout: header_timeout,
                    max_tokens: None,
                };
                let mut batcher = ctx.batcher();
                let raw = complete_stream_json(
                    &cfg,
                    ANALYSIS_PROMPT,
                    &user_payload,
                    &images,
                    &ctx.cancel,
                    |chunk| batcher.push(chunk),
                )?;
                batcher.flush();

                ctx.stage(TaskState::Saving, "validating", "正在核对引文并保存报告");
                let parsed: RawAnalysisOutput = parse_strict_json(&raw, "文章分析结果")?;
                let verdict =
                    ReadingVerdict::from_db(&parsed.reading_verdict).ok_or_else(|| {
                        AppError::Validation(format!(
                            "不支持的阅读建议值: {}",
                            parsed.reading_verdict
                        ))
                    })?;
                if parsed.markdown.trim().is_empty() || parsed.reason.trim().is_empty() {
                    return Err(AppError::Validation(
                        "分析结果缺少正文或阅读建议理由".into(),
                    ));
                }
                validate_assessment(&parsed.assessment)?;
                validate_classification(&parsed.classification)?;
                let blocks_map: HashMap<&str, &str> = detail
                    .blocks
                    .iter()
                    .map(|b| (b.block_id.as_str(), b.text.as_str()))
                    .collect();
                let max_evidence = match mode {
                    AnalysisMode::Card => 3,
                    AnalysisMode::Deep => 12,
                };
                validate_evidence_items(&parsed.evidence, &blocks_map, 1, max_evidence)?;

                save_analysis_tx(
                    &db,
                    &detail.article.id,
                    &detail.article.content_hash,
                    mode,
                    verdict,
                    &parsed,
                    &reading_context,
                    &model,
                    images.len() as u32,
                )
            },
        )
    }

    // -----------------------------------------------------------------------
    // E8：文章分类、手动选择与标签别名 / 层级 / 合并建议
    // -----------------------------------------------------------------------

    pub fn get_article_classification(
        &self,
        article_id: &str,
    ) -> AppResult<Option<ArticleClassificationRecord>> {
        self.db.with_conn(|conn| {
            conn.query_row(
                "SELECT article_id, category, tags_json, manual, updated_at
                 FROM article_classifications WHERE article_id = ?1",
                params![article_id],
                |row| {
                    let tags_json: String = row.get(2)?;
                    let tags: Vec<String> = serde_json::from_str(&tags_json).unwrap_or_default();
                    Ok(ArticleClassificationRecord {
                        article_id: row.get(0)?,
                        category: row.get(1)?,
                        tags,
                        manual: row.get::<_, i64>(3)? != 0,
                        updated_at: row.get(4)?,
                    })
                },
            )
            .optional()
            .map_err(AppError::from)
        })
    }

    pub fn start_classification(&self, article_id: String) -> AppResult<TaskSnapshot> {
        let (endpoint, api_key, model, _) = self.ai.resolve_runtime_config()?;
        let detail = self.reading.get_article(&article_id)?;
        let prefs = self.get_preferences()?;
        let timeout = Duration::from_secs(u64::from(prefs.request_timeout_secs.clamp(15, 600)));
        let db = self.db.clone();
        let title = detail.article.title.clone();
        let source_url = detail.article.source_url.clone();

        self.tasks.spawn(
            TaskSpec {
                id: None,
                kind: "classify".into(),
                article_id: Some(article_id),
                topic_id: None,
                source_url,
                title,
            },
            move |ctx| {
                let payload = build_classification_user_payload(&detail)?;
                let cfg = StreamRequestConfig {
                    endpoint,
                    api_key,
                    model,
                    header_timeout: timeout,
                    idle_timeout: timeout,
                    max_tokens: None,
                };
                let mut batcher = ctx.batcher();
                let raw = complete_stream_json(
                    &cfg,
                    CLASSIFICATION_PROMPT,
                    &payload,
                    &[],
                    &ctx.cancel,
                    |chunk| batcher.push(chunk),
                )?;
                batcher.flush();
                let parsed: RawClassificationOutput = parse_strict_json(&raw, "文章分类结果")?;
                let class = ArticleClassification {
                    category: parsed.category,
                    tags: parsed.tags,
                };
                validate_classification(&class)?;

                ctx.stage(TaskState::Saving, "saving", "正在保存分类与标签");
                db.with_conn(|conn| {
                    let tx = conn.transaction()?;
                    let current_hash: Option<String> = tx
                        .query_row(
                            "SELECT content_hash FROM articles WHERE id = ?1",
                            params![&detail.article.id],
                            |r| r.get(0),
                        )
                        .optional()?;
                    if current_hash.as_deref() != Some(&detail.article.content_hash) {
                        return Err(AppError::Conflict("文章版本已变化，分类结果未写入".into()));
                    }
                    // 主动重新智能分类覆盖 manual 标记
                    write_classification(&tx, &detail.article.id, &class, true, false)?;
                    tx.commit()?;
                    Ok(())
                })
            },
        )
    }

    pub fn set_article_category(&self, article_id: &str, category: &str) -> AppResult<()> {
        if !READING_CATEGORIES.iter().any(|(id, _)| *id == category) {
            return Err(AppError::Validation(format!(
                "不支持的主题分类: {category}"
            )));
        }
        if self.tasks.has_active_article_task(article_id) {
            return Err(AppError::Conflict(
                "这篇文章仍有进行中的任务，请等待完成或取消后修改分类".into(),
            ));
        }
        let now = now_utc_rfc3339();
        self.db.with_conn(|conn| {
            let exists: bool = conn.query_row(
                "SELECT EXISTS(SELECT 1 FROM articles WHERE id = ?1)",
                params![article_id],
                |r| r.get(0),
            )?;
            if !exists {
                return Err(AppError::NotFound("文章不存在".into()));
            }
            conn.execute(
                "INSERT INTO article_classifications (article_id, category, tags_json, manual, updated_at)
                 VALUES (?1, ?2, '[]', 1, ?3)
                 ON CONFLICT(article_id) DO UPDATE SET
                    category = excluded.category,
                    manual = 1,
                    updated_at = excluded.updated_at",
                params![article_id, category, &now],
            )?;
            Ok(())
        })
    }

    pub fn get_tag_graph(&self) -> AppResult<TagGraphOverview> {
        self.db.with_conn(|conn| {
            let mut count_stmt = conn.prepare(
                "SELECT tag, COUNT(*) FROM article_tags GROUP BY tag ORDER BY COUNT(*) DESC, tag ASC",
            )?;
            let counts: Vec<(String, u32)> = count_stmt
                .query_map([], |row| Ok((row.get(0)?, row.get::<_, i64>(1)? as u32)))?
                .collect::<Result<Vec<_>, _>>()?;

            let mut alias_stmt =
                conn.prepare("SELECT alias, canonical, created_at FROM tag_aliases ORDER BY alias")?;
            let aliases: Vec<TagAlias> = alias_stmt
                .query_map([], |row| {
                    Ok(TagAlias {
                        alias: row.get(0)?,
                        canonical: row.get(1)?,
                        created_at: row.get(2)?,
                    })
                })?
                .collect::<Result<Vec<_>, _>>()?;

            let mut rel_stmt =
                conn.prepare("SELECT tag, parent, created_at FROM tag_relations ORDER BY tag")?;
            let relations: Vec<TagRelation> = rel_stmt
                .query_map([], |row| {
                    Ok(TagRelation {
                        tag: row.get(0)?,
                        parent: row.get(1)?,
                        created_at: row.get(2)?,
                    })
                })?
                .collect::<Result<Vec<_>, _>>()?;

            let mut sug_stmt = conn.prepare(
                "SELECT alias, canonical, reason, created_at
                 FROM tag_merge_suggestions ORDER BY created_at DESC, alias ASC",
            )?;
            let suggestions: Vec<TagMergeSuggestion> = sug_stmt
                .query_map([], |row| {
                    Ok(TagMergeSuggestion {
                        alias: row.get(0)?,
                        canonical: row.get(1)?,
                        reason: row.get(2)?,
                        created_at: row.get(3)?,
                    })
                })?
                .collect::<Result<Vec<_>, _>>()?;

            let mut aliases_by_canon: HashMap<&str, Vec<String>> = HashMap::new();
            for a in &aliases {
                aliases_by_canon
                    .entry(a.canonical.as_str())
                    .or_default()
                    .push(a.alias.clone());
            }
            let parent_by_tag: HashMap<&str, &str> = relations
                .iter()
                .map(|r| (r.tag.as_str(), r.parent.as_str()))
                .collect();

            let tags = counts
                .into_iter()
                .map(|(tag, count)| TagStat {
                    aliases: aliases_by_canon.remove(tag.as_str()).unwrap_or_default(),
                    parent: parent_by_tag.get(tag.as_str()).map(|s| (*s).to_owned()),
                    tag,
                    count,
                })
                .collect();

            Ok(TagGraphOverview {
                tags,
                aliases,
                relations,
                suggestions,
            })
        })
    }

    pub fn upsert_tag_alias(&self, alias: &str, canonical: &str) -> AppResult<()> {
        validate_single_tag(alias)?;
        validate_single_tag(canonical)?;
        if alias.eq_ignore_ascii_case(canonical) {
            return Err(AppError::Validation("别名与主标签不能相同".into()));
        }
        let now = now_utc_rfc3339();
        self.db.with_conn(|conn| {
            let tx = conn.transaction()?;
            // 禁止链式别名：canonical 不能已经是别的标签的别名，alias 也不能是别人的主标签
            let canon_is_alias: bool = tx.query_row(
                "SELECT EXISTS(SELECT 1 FROM tag_aliases WHERE alias = ?1)",
                params![canonical],
                |r| r.get(0),
            )?;
            if canon_is_alias {
                return Err(AppError::Validation("主标签本身不能是另一个标签的别名".into()));
            }
            let alias_is_canon: bool = tx.query_row(
                "SELECT EXISTS(SELECT 1 FROM tag_aliases WHERE canonical = ?1)",
                params![alias],
                |r| r.get(0),
            )?;
            if alias_is_canon {
                return Err(AppError::Validation("该标签下已挂有别名，不能再作为别名".into()));
            }
            tx.execute(
                "INSERT INTO tag_aliases (alias, canonical, created_at)
                 VALUES (?1, ?2, ?3)
                 ON CONFLICT(alias) DO UPDATE SET canonical = excluded.canonical, created_at = excluded.created_at",
                params![alias, canonical, &now],
            )?;
            apply_tag_merge_tx(&tx, alias, canonical)?;
            tx.execute(
                "DELETE FROM tag_merge_suggestions WHERE alias = ?1 AND canonical = ?2",
                params![alias, canonical],
            )?;
            tx.commit()?;
            Ok(())
        })
    }

    pub fn delete_tag_alias(&self, alias: &str) -> AppResult<()> {
        self.db.with_conn(|conn| {
            conn.execute("DELETE FROM tag_aliases WHERE alias = ?1", params![alias])?;
            Ok(())
        })
    }

    pub fn upsert_tag_relation(&self, tag: &str, parent: &str) -> AppResult<()> {
        validate_single_tag(tag)?;
        validate_single_tag(parent)?;
        if tag.eq_ignore_ascii_case(parent) {
            return Err(AppError::Validation("标签的上级不能是它自己".into()));
        }
        let now = now_utc_rfc3339();
        self.db.with_conn(|conn| {
            let tx = conn.transaction()?;
            // 沿 parent 向上检测环路
            let mut cur = parent.to_owned();
            let mut visited = HashSet::new();
            visited.insert(tag.to_owned());
            loop {
                if !visited.insert(cur.clone()) {
                    return Err(AppError::Validation("标签层级不能形成循环".into()));
                }
                let next: Option<String> = tx
                    .query_row(
                        "SELECT parent FROM tag_relations WHERE tag = ?1",
                        params![&cur],
                        |r| r.get(0),
                    )
                    .optional()?;
                match next {
                    Some(p) => cur = p,
                    None => break,
                }
            }
            tx.execute(
                "INSERT INTO tag_relations (tag, parent, created_at)
                 VALUES (?1, ?2, ?3)
                 ON CONFLICT(tag) DO UPDATE SET parent = excluded.parent, created_at = excluded.created_at",
                params![tag, parent, &now],
            )?;
            tx.commit()?;
            Ok(())
        })
    }

    pub fn delete_tag_relation(&self, tag: &str) -> AppResult<()> {
        self.db.with_conn(|conn| {
            conn.execute("DELETE FROM tag_relations WHERE tag = ?1", params![tag])?;
            Ok(())
        })
    }

    /// 离线扫描现有阅读标签，发现大小写/分隔符差异明显的候选合并建议（待用户确认或拒绝）。
    pub fn generate_tag_merge_suggestions(&self) -> AppResult<u32> {
        let now = now_utc_rfc3339();
        self.db.with_conn(|conn| {
            let tx = conn.transaction()?;
            let mut stmt = tx.prepare(
                "SELECT tag, COUNT(*) FROM article_tags GROUP BY tag ORDER BY COUNT(*) DESC, tag ASC",
            )?;
            let tags: Vec<(String, i64)> = stmt
                .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
                .collect::<Result<Vec<_>, _>>()?;
            drop(stmt);

            let mut by_norm: HashMap<String, String> = HashMap::new();
            let mut created = 0u32;
            for (tag, _) in tags {
                let norm: String = tag
                    .chars()
                    .filter(|c| c.is_alphanumeric())
                    .flat_map(char::to_lowercase)
                    .collect();
                if norm.is_empty() {
                    continue;
                }
                if let Some(canon) = by_norm.get(&norm) {
                    if canon != &tag {
                        let inserted = tx.execute(
                            "INSERT OR IGNORE INTO tag_merge_suggestions (alias, canonical, reason, created_at)
                             VALUES (?1, ?2, '拼写归一化一致，建议合并为频次更高的主标签', ?3)",
                            params![&tag, canon, &now],
                        )?;
                        created += inserted as u32;
                    }
                } else {
                    by_norm.insert(norm, tag);
                }
            }
            tx.commit()?;
            Ok(created)
        })
    }

    pub fn confirm_tag_merge(&self, alias: &str, canonical: &str) -> AppResult<()> {
        self.upsert_tag_alias(alias, canonical)
    }

    pub fn reject_tag_merge(&self, alias: &str, canonical: &str) -> AppResult<()> {
        self.db.with_conn(|conn| {
            conn.execute(
                "DELETE FROM tag_merge_suggestions WHERE alias = ?1 AND canonical = ?2",
                params![alias, canonical],
            )?;
            Ok(())
        })
    }
}

fn fetch_preferences(conn: &Connection) -> AppResult<ReadingPreferences> {
    let row = conn
        .query_row(
            "SELECT project, goal, focus, knowledge, display_name, background, interests_json,
                    depth, max_import_concurrency, max_analysis_concurrency, request_timeout_secs,
                    max_article_chars, max_images, max_chat_input_chars, max_chat_output_tokens,
                    updated_at
             FROM reading_preferences WHERE id = 1",
            [],
            |r| {
                let interests_raw: String = r.get(6)?;
                let interests: Vec<String> =
                    serde_json::from_str(&interests_raw).unwrap_or_default();
                let depth_raw: String = r.get(7)?;
                let depth = ReadingDepth::from_db(&depth_raw).unwrap_or(ReadingDepth::Practical);
                Ok(ReadingPreferences {
                    project: r.get(0)?,
                    goal: r.get(1)?,
                    focus: r.get(2)?,
                    knowledge: r.get(3)?,
                    display_name: r.get(4)?,
                    background: r.get(5)?,
                    interests,
                    depth,
                    max_import_concurrency: r.get::<_, i64>(8)?.max(1) as u32,
                    max_analysis_concurrency: r.get::<_, i64>(9)?.max(1) as u32,
                    request_timeout_secs: r.get::<_, i64>(10)?.max(15) as u32,
                    max_article_chars: r.get::<_, i64>(11)?.max(4_000) as u32,
                    max_images: r.get::<_, i64>(12)?.max(1) as u32,
                    max_chat_input_chars: r.get::<_, i64>(13)?.max(4_000) as u32,
                    max_chat_output_tokens: r.get::<_, i64>(14)?.max(1_024) as u32,
                    updated_at: r.get(15)?,
                })
            },
        )
        .optional()?;
    Ok(row.unwrap_or_default())
}

fn load_article_images(db: &DbHandle, detail: &ArticleDetail) -> AppResult<Vec<ImageAttachment>> {
    let assets_dir = db.data_dir().join("assets");
    let mut out = Vec::with_capacity(detail.images.len());
    for img in &detail.images {
        let Some(filename) = img.rel_path.strip_prefix("assets/") else {
            continue;
        };
        if filename.contains('/') || filename.contains('\\') || filename.contains("..") {
            continue;
        }
        let path = assets_dir.join(filename);
        let bytes = fs::read(&path).map_err(|err| {
            AppError::Internal(format!("读取本地文章图片失败 ({filename}): {err}"))
        })?;
        let b64 = base64::engine::general_purpose::STANDARD.encode(&bytes);
        out.push(ImageAttachment {
            image_id: img.image_id.clone(),
            data_url: format!("data:{};base64,{b64}", img.mime),
        });
    }
    Ok(out)
}

fn build_analysis_user_payload(
    detail: &ArticleDetail,
    mode: AnalysisMode,
    reading_context: &ReadingContextSnapshot,
) -> AppResult<String> {
    let blocks: Vec<serde_json::Value> = detail
        .blocks
        .iter()
        .map(|b| {
            serde_json::json!({
                "id": b.block_id,
                "kind": b.kind.as_str(),
                "text": b.text,
            })
        })
        .collect();
    let cats: Vec<serde_json::Value> = READING_CATEGORIES
        .iter()
        .map(|(id, label)| serde_json::json!({ "id": id, "label": label }))
        .collect();
    serde_json::to_string(&serde_json::json!({
        "mode": mode.as_str(),
        "title": detail.article.title,
        "author": detail.article.author,
        "sourceUrl": detail.article.source_url,
        "markdown": detail.article.markdown,
        "blocks": blocks,
        "categories": cats,
        "readingContext": reading_context,
    }))
    .map_err(|e| AppError::Internal(format!("组装分析请求失败: {e}")))
}

fn build_classification_user_payload(detail: &ArticleDetail) -> AppResult<String> {
    let blocks: Vec<serde_json::Value> = detail
        .blocks
        .iter()
        .map(|b| {
            serde_json::json!({
                "id": b.block_id,
                "kind": b.kind.as_str(),
                "text": b.text,
            })
        })
        .collect();
    let cats: Vec<serde_json::Value> = READING_CATEGORIES
        .iter()
        .map(|(id, label)| serde_json::json!({ "id": id, "label": label }))
        .collect();
    serde_json::to_string(&serde_json::json!({
        "title": detail.article.title,
        "author": detail.article.author,
        "sourceUrl": detail.article.source_url,
        "markdown": detail.article.markdown,
        "blocks": blocks,
        "categories": cats,
    }))
    .map_err(|e| AppError::Internal(format!("组装分类请求失败: {e}")))
}

#[allow(clippy::too_many_arguments)]
fn save_analysis_tx(
    db: &DbHandle,
    article_id: &str,
    expected_hash: &str,
    mode: AnalysisMode,
    verdict: ReadingVerdict,
    parsed: &RawAnalysisOutput,
    reading_context: &ReadingContextSnapshot,
    model_name: &str,
    image_count: u32,
) -> AppResult<()> {
    let id = Uuid::now_v7().to_string();
    let now = now_utc_rfc3339();
    let evidence_json = serde_json::to_string(&parsed.evidence)
        .map_err(|e| AppError::Internal(format!("序列化引文失败: {e}")))?;
    let assessment_json = serde_json::to_string(&parsed.assessment)
        .map_err(|e| AppError::Internal(format!("序列化评价失败: {e}")))?;
    let class_json = serde_json::to_string(&parsed.classification)
        .map_err(|e| AppError::Internal(format!("序列化分类失败: {e}")))?;
    let ctx_json = serde_json::to_string(reading_context)
        .map_err(|e| AppError::Internal(format!("序列化背景快照失败: {e}")))?;

    db.with_conn(|conn| {
        let tx = conn.transaction()?;
        let current_hash: Option<String> = tx
            .query_row(
                "SELECT content_hash FROM articles WHERE id = ?1",
                params![article_id],
                |r| r.get(0),
            )
            .optional()?;
        if current_hash.as_deref() != Some(expected_hash) {
            return Err(AppError::Conflict(
                "文章版本已变化或已删除，分析结果未保存".into(),
            ));
        }
        tx.execute(
            "INSERT INTO article_analyses (
                id, article_id, content_hash, mode, reading_verdict, reason, markdown,
                evidence_json, assessment_json, classification_json, reading_context_json,
                model_name, image_count, created_at
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14)",
            params![
                &id,
                article_id,
                expected_hash,
                mode.as_str(),
                verdict.as_str(),
                parsed.reason.trim(),
                &parsed.markdown,
                &evidence_json,
                &assessment_json,
                &class_json,
                &ctx_json,
                model_name,
                i64::from(image_count),
                &now,
            ],
        )?;
        // 普通分析不覆盖用户手动选定的分类
        write_classification(&tx, article_id, &parsed.classification, false, false)?;
        tx.commit()?;
        Ok(())
    })
}

fn write_classification(
    tx: &Transaction<'_>,
    article_id: &str,
    class: &ArticleClassification,
    overwrite_manual: bool,
    mark_manual: bool,
) -> AppResult<()> {
    let existing: Option<(i64, String)> = tx
        .query_row(
            "SELECT manual, tags_json FROM article_classifications WHERE article_id = ?1",
            params![article_id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()?;
    let now = now_utc_rfc3339();
    let keep_category = existing
        .as_ref()
        .is_some_and(|(m, _)| *m != 0 && !overwrite_manual);
    let tags_json = serde_json::to_string(&class.tags)
        .map_err(|e| AppError::Internal(format!("序列化标签失败: {e}")))?;

    if keep_category {
        tx.execute(
            "UPDATE article_classifications SET tags_json = ?1, updated_at = ?2 WHERE article_id = ?3",
            params![&tags_json, &now, article_id],
        )?;
    } else {
        tx.execute(
            "INSERT INTO article_classifications (article_id, category, tags_json, manual, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5)
             ON CONFLICT(article_id) DO UPDATE SET
                category = excluded.category,
                tags_json = excluded.tags_json,
                manual = excluded.manual,
                updated_at = excluded.updated_at",
            params![article_id, &class.category, &tags_json, i64::from(mark_manual), &now],
        )?;
    }
    tx.execute(
        "DELETE FROM article_tags WHERE article_id = ?1",
        params![article_id],
    )?;
    for tag in &class.tags {
        tx.execute(
            "INSERT OR IGNORE INTO article_tags (article_id, tag) VALUES (?1, ?2)",
            params![article_id, tag],
        )?;
    }
    Ok(())
}

fn apply_tag_merge_tx(tx: &Transaction<'_>, alias: &str, canonical: &str) -> AppResult<()> {
    let mut stmt = tx.prepare("SELECT article_id FROM article_tags WHERE tag = ?1")?;
    let article_ids: Vec<String> = stmt
        .query_map(params![alias], |r| r.get(0))?
        .collect::<Result<Vec<_>, _>>()?;
    drop(stmt);

    for aid in &article_ids {
        tx.execute(
            "INSERT OR IGNORE INTO article_tags (article_id, tag) VALUES (?1, ?2)",
            params![aid, canonical],
        )?;
        tx.execute(
            "DELETE FROM article_tags WHERE article_id = ?1 AND tag = ?2",
            params![aid, alias],
        )?;
        if let Some(tags_json) = tx
            .query_row(
                "SELECT tags_json FROM article_classifications WHERE article_id = ?1",
                params![aid],
                |r| r.get::<_, String>(0),
            )
            .optional()?
        {
            let tags: Vec<String> = serde_json::from_str(&tags_json).unwrap_or_default();
            let mut next = Vec::with_capacity(tags.len());
            let mut seen = HashSet::new();
            for t in tags {
                let mapped = if t == alias { canonical.to_owned() } else { t };
                if seen.insert(mapped.to_ascii_lowercase()) {
                    next.push(mapped);
                }
            }
            let updated_json = serde_json::to_string(&next)
                .map_err(|e| AppError::Internal(format!("序列化归并标签失败: {e}")))?;
            tx.execute(
                "UPDATE article_classifications SET tags_json = ?1 WHERE article_id = ?2",
                params![updated_json, aid],
            )?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::{event::EventBus, reading::ArticleBlockKind};
    use crate::services::article_importer::{ExtractedArticle, html_dom::ExtractedBlock};

    struct TempEnv {
        dir: std::path::PathBuf,
        db: DbHandle,
        reading: Arc<ReadingService>,
        svc: ReadingAiService,
    }

    impl TempEnv {
        fn new(label: &str) -> Self {
            let dir =
                std::env::temp_dir().join(format!("atlas-reading-ai-{label}-{}", Uuid::now_v7()));
            fs::create_dir_all(&dir).expect("temp dir");
            let db = DbHandle::open(&dir).expect("db");
            let events = EventBus::new();
            let reading = Arc::new(ReadingService::new(db.clone(), events));
            let ai = Arc::new(AiService::new(&dir, db.clone()));
            let tasks = Arc::new(TaskManager::default());
            let svc = ReadingAiService::new(db.clone(), ai, Arc::clone(&reading), tasks);
            Self {
                dir,
                db,
                reading,
                svc,
            }
        }
    }

    impl Drop for TempEnv {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.dir);
        }
    }

    #[test]
    fn feedback_snapshot_and_manual_category_and_tag_graph_work() {
        let env = TempEnv::new("e3e8");
        let a = env
            .reading
            .store_extracted(ExtractedArticle {
                title: "Go 并发模式".into(),
                author: "作者".into(),
                source_url: "https://example.com/go-conc".into(),
                source_domain: "example.com".into(),
                published_at: "2026-12-01".into(),
                content_hash: "h-go".into(),
                markdown: "goroutine 与 channel 控制并发".into(),
                blocks: vec![ExtractedBlock {
                    block_id: "block_0001".into(),
                    seq: 1,
                    kind: ArticleBlockKind::Paragraph,
                    text: "goroutine 与 channel 控制并发".into(),
                }],
                images: Vec::new(),
                skipped_images: 0,
                warnings: Vec::new(),
            })
            .expect("article");
        let aid = a.article.article.id;

        env.svc
            .save_preferences(SaveReadingPreferencesInput {
                project: "Atlas".into(),
                goal: "掌握并发控制".into(),
                focus: "实践验证".into(),
                knowledge: "基础 Rust".into(),
                display_name: "小明".into(),
                background: "后端开发".into(),
                interests: vec!["Rust".into(), "rust".into(), "SQLite".into()],
                depth: ReadingDepth::Advanced,
                max_import_concurrency: Some(3),
                max_analysis_concurrency: Some(4),
                request_timeout_secs: Some(90),
                max_article_chars: Some(100_000),
                max_images: Some(15),
                max_chat_input_chars: Some(32_000),
                max_chat_output_tokens: Some(8_192),
            })
            .expect("save prefs");
        let prefs = env.svc.get_preferences().expect("prefs");
        assert_eq!(prefs.interests.len(), 2);
        assert_eq!(prefs.max_import_concurrency, 3);

        env.svc
            .set_feedback(&aid, ReadingFeedbackRating::Useful, "很有帮助".into())
            .expect("feedback");
        let snap = env.svc.build_context_snapshot(20).expect("snap");
        assert_eq!(snap.feedback.len(), 1);
        assert_eq!(snap.preferences.goal, "掌握并发控制");

        // 手动设置分类后，普通分析结果不得覆盖 manual category，但标签仍更新
        env.svc
            .set_article_category(&aid, "data")
            .expect("manual cat");
        let parsed = RawAnalysisOutput {
            assessment: ReadingAssessment {
                quality: "详实".into(),
                relevance: "高度相关".into(),
                gain: "理解 channel".into(),
                reading_path: "通读".into(),
                limitations: "缺少基准".into(),
            },
            markdown: "分析报告".into(),
            reading_verdict: "read".into(),
            reason: "有完整机制".into(),
            evidence: vec![EvidenceItem {
                block_id: "block_0001".into(),
                quote: "goroutine 与 channel".into(),
                note: "核心主题".into(),
            }],
            classification: ArticleClassification {
                category: "development".into(),
                tags: vec!["go".into(), "Go".into()],
            },
        };
        assert!(validate_classification(&parsed.classification).is_err());

        let valid_parsed = RawAnalysisOutput {
            classification: ArticleClassification {
                category: "development".into(),
                tags: vec!["Go".into(), "golang".into()],
            },
            ..parsed
        };
        save_analysis_tx(
            &env.db,
            &aid,
            "h-go",
            AnalysisMode::Card,
            ReadingVerdict::Read,
            &valid_parsed,
            &snap,
            "test-model",
            0,
        )
        .expect("save analysis");
        let cls = env
            .svc
            .get_article_classification(&aid)
            .expect("cls")
            .expect("some");
        assert_eq!(cls.category, "data", "手动分类必须保留");
        assert_eq!(cls.tags, vec!["Go", "golang"]);

        // 标签别名归并去重与层级防环
        env.svc.upsert_tag_alias("golang", "Go").expect("alias");
        let graph = env.svc.get_tag_graph().expect("graph");
        assert_eq!(graph.tags.len(), 1);
        assert_eq!(graph.tags[0].tag, "Go");
        assert_eq!(graph.tags[0].aliases, vec!["golang"]);
        assert!(
            env.svc.upsert_tag_alias("Go", "Backend").is_err(),
            "禁链式别名"
        );

        env.svc.upsert_tag_relation("Go", "Backend").expect("rel 1");
        assert!(
            env.svc.upsert_tag_relation("Backend", "Go").is_err(),
            "禁循环层级"
        );
    }
}
