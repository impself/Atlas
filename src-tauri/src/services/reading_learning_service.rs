//! 阶段 G：阅读笔记（基于 `kb_notes` 扩展）、实践验证记录、学习专题、
//! 专题问答、新增阅读价值与个人画像服务。

use std::{collections::HashSet, sync::Arc, time::Duration};

use rusqlite::{OptionalExtension, Transaction, params, params_from_iter, types::Value};
use serde::Deserialize;
use uuid::Uuid;

use crate::db::DbHandle;
use crate::domain::{
    error::{AppError, AppResult},
    now_utc_rfc3339,
    reading_ai::{
        MAX_FEEDBACK_HISTORY, SourcePassage, SourceReference, TaskSnapshot, TaskState,
        validate_source_references,
    },
    reading_learning::{
        CreateReadingNoteInput, InterestSuggestion, MAX_ARTICLE_EXCERPT, MAX_CHAT_EXCERPT,
        MAX_PRIOR_ARTICLES, MAX_READING_NOTE_MD, MAX_READING_NOTE_TAGS, MAX_READING_NOTE_TITLE,
        MAX_TOPIC_DESC, MAX_TOPIC_GOAL, MAX_TOPIC_TITLE, NoveltyFinding, PracticeRun,
        PracticeStatus, PriorArticleInfo, READING_NOTES_PAGE_SIZE, ReaderInsight,
        ReaderProfileStats, ReadingNoteFilter, ReadingNoteItem, ReadingNoteKind, ReadingNotePage,
        ReadingTopicDetail, ReadingTopicSummary, SavePracticeRunInput, SaveReadingTopicInput,
        TopicReport, TopicReportKind, UpdateReadingNoteInput,
    },
};
use crate::services::{
    ai_service::AiService,
    reading_ai_client::{StreamRequestConfig, complete_stream_json, parse_strict_json},
    reading_ai_service::ReadingAiService,
    search_indexer::{EntityType, SearchDoc, SearchIndexer},
    task_manager::{TaskManager, TaskSpec},
    unknown_db_value,
};

const TOPIC_QA_PROMPT: &str = include_str!("prompts/topic-assistant.md");
const NOVELTY_PROMPT: &str = include_str!("prompts/article-novelty.md");
const PROFILE_PROMPT: &str = include_str!("prompts/reader-profile.md");

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct RawTopicQaOutput {
    markdown: String,
    references: Vec<SourceReference>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct RawNoveltyOutput {
    markdown: String,
    findings: Vec<NoveltyFinding>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct RawProfileOutput {
    markdown: String,
    interests: Vec<InterestSuggestion>,
}

pub struct ReadingLearningService {
    db: DbHandle,
    ai: Arc<AiService>,
    reading_ai: Arc<ReadingAiService>,
    tasks: Arc<TaskManager>,
}

impl ReadingLearningService {
    pub fn new(
        db: DbHandle,
        ai: Arc<AiService>,
        reading_ai: Arc<ReadingAiService>,
        tasks: Arc<TaskManager>,
    ) -> Self {
        Self {
            db,
            ai,
            reading_ai,
            tasks,
        }
    }

    // -----------------------------------------------------------------------
    // G1–G3：阅读笔记（统一由 kb_notes 存储）
    // -----------------------------------------------------------------------

    pub fn list_reading_notes(&self, filter: ReadingNoteFilter) -> AppResult<ReadingNotePage> {
        let page = filter.page.unwrap_or(1).max(1);
        let offset = (page - 1) as usize * READING_NOTES_PAGE_SIZE;

        self.db.with_conn(|conn| {
            let mut clauses = vec!["n.note_kind IN ('note', 'question', 'action')".to_owned()];
            let mut values: Vec<Value> = Vec::new();

            if let Some(kind) = filter.kind {
                clauses.push("n.note_kind = ?".to_owned());
                values.push(Value::Text(kind.as_str().to_owned()));
            }
            if let Some(completed) = filter.completed {
                clauses.push("n.completed = ?".to_owned());
                values.push(Value::Integer(i64::from(completed)));
            }
            if filter.favorite_only.unwrap_or(false) {
                clauses.push("n.is_favorite = 1".to_owned());
            }
            if let Some(aid) = filter.source_article_id.as_deref().filter(|s| !s.is_empty()) {
                clauses.push("n.source_article_id = ?".to_owned());
                values.push(Value::Text(aid.to_owned()));
            }
            if let Some(q) = filter.query.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
                let pat = format!("%{}%", q);
                clauses.push(
                    "(n.title LIKE ? OR n.content_md LIKE ? OR n.source_excerpt LIKE ? OR n.source_title LIKE ?)"
                        .to_owned(),
                );
                for _ in 0..4 {
                    values.push(Value::Text(pat.clone()));
                }
            }
            if let Some(tag) = filter.tag.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
                clauses.push("n.tags_json LIKE ?".to_owned());
                values.push(Value::Text(format!("%\"{}\"%", tag)));
            }

            let where_sql = clauses.join(" AND ");
            let total: i64 = conn.query_row(
                &format!("SELECT COUNT(*) FROM kb_notes n WHERE {where_sql}"),
                params_from_iter(values.iter()),
                |r| r.get(0),
            )?;

            let mut list_values = values;
            list_values.push(Value::Integer(READING_NOTES_PAGE_SIZE as i64));
            list_values.push(Value::Integer(offset as i64));

            let sql = format!(
                "SELECT n.id, n.title, n.content_md, n.note_kind, n.is_favorite, n.completed,
                        n.tags_json, n.revision, n.source_article_id, n.source_content_hash,
                        n.source_url, n.source_title, n.source_block_id, n.source_turn_id,
                        n.source_excerpt, n.source_question,
                        (SELECT COUNT(*) FROM practice_runs p WHERE p.note_id = n.id),
                        (SELECT COUNT(*) FROM practice_runs p WHERE p.note_id = n.id AND p.status = 'verified' AND p.confirmed = 1),
                        n.created_at, n.updated_at
                 FROM kb_notes n
                 WHERE {where_sql}
                 ORDER BY n.is_favorite DESC, n.updated_at DESC, n.id ASC
                 LIMIT ? OFFSET ?"
            );
            let mut stmt = conn.prepare(&sql)?;
            let items = stmt
                .query_map(params_from_iter(list_values.iter()), row_to_reading_note)?
                .collect::<Result<Vec<_>, _>>()?;

            Ok(ReadingNotePage {
                items,
                total: total.max(0) as u32,
                page,
                page_size: READING_NOTES_PAGE_SIZE as u32,
            })
        })
    }

    pub fn create_reading_note(&self, input: CreateReadingNoteInput) -> AppResult<ReadingNoteItem> {
        let title = input.title.trim().to_owned();
        if title.is_empty() || title.chars().count() > MAX_READING_NOTE_TITLE {
            return Err(AppError::Validation(format!(
                "笔记标题须为 1 至 {MAX_READING_NOTE_TITLE} 个字符"
            )));
        }
        if input.content_md.chars().count() > MAX_READING_NOTE_MD {
            return Err(AppError::Validation(format!(
                "笔记正文不能超过 {MAX_READING_NOTE_MD} 个字符"
            )));
        }
        let tags = clean_tags(&input.tags)?;
        let now = now_utc_rfc3339();
        let id = Uuid::now_v7().to_string();

        self.db.with_conn(|conn| {
            let tx = conn.transaction()?;
            let mut src_hash = String::new();
            let mut src_url = String::new();
            let mut src_title = String::new();
            let mut src_block = input.source_block_id.unwrap_or_default().trim().to_owned();
            let mut src_turn = input.source_turn_id.unwrap_or_default().trim().to_owned();
            let mut src_excerpt = input.source_excerpt.unwrap_or_default().trim().to_owned();
            let mut src_question = String::new();

            if let Some(aid) = input.source_article_id.as_deref().filter(|s| !s.is_empty()) {
                let art: Option<(String, String, String)> = tx
                    .query_row(
                        "SELECT content_hash, source_url, title FROM articles WHERE id = ?1",
                        params![aid],
                        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
                    )
                    .optional()?;
                let Some((h, u, t)) = art else {
                    return Err(AppError::NotFound("来源文章不存在".into()));
                };
                src_hash = h;
                src_url = u;
                src_title = t;
                if !src_turn.is_empty() {
                    let turn: Option<(String, String)> = tx
                        .query_row(
                            "SELECT question, markdown FROM article_chat_turns WHERE id = ?1 AND article_id = ?2",
                            params![&src_turn, aid],
                            |r| Ok((r.get(0)?, r.get(1)?)),
                        )
                        .optional()?;
                    let Some((q, ans)) = turn else {
                        return Err(AppError::NotFound("来源问答不存在".into()));
                    };
                    src_question = q;
                    src_excerpt = ans.chars().take(MAX_CHAT_EXCERPT).collect();
                    src_block.clear();
                } else if !src_excerpt.is_empty() {
                    if src_excerpt.chars().count() > MAX_ARTICLE_EXCERPT {
                        return Err(AppError::Validation(format!(
                            "原文摘录不能超过 {MAX_ARTICLE_EXCERPT} 个字符"
                        )));
                    }
                    if !src_block.is_empty() {
                        let block_text: Option<String> = tx
                            .query_row(
                                "SELECT text FROM article_blocks WHERE article_id = ?1 AND block_id = ?2",
                                params![aid, &src_block],
                                |r| r.get(0),
                            )
                            .optional()?;
                        let Some(text) = block_text else {
                            return Err(AppError::Validation("来源片段编号不存在".into()));
                        };
                        let norm_block = crate::domain::reading_ai::without_whitespace(&text);
                        let norm_excerpt =
                            crate::domain::reading_ai::without_whitespace(&src_excerpt);
                        if norm_excerpt.is_empty() || !norm_block.contains(&norm_excerpt) {
                            return Err(AppError::Validation(
                                "摘录文字与所选原文片段内容不匹配".into(),
                            ));
                        }
                    }
                }
            } else {
                src_turn.clear();
                src_block.clear();
                src_excerpt.clear();
            }

            let tags_json = serde_json::to_string(&tags).unwrap_or_else(|_| "[]".into());
            tx.execute(
                "INSERT INTO kb_notes (
                    id, folder_id, title, content_md, is_favorite, note_kind,
                    source_article_id, source_content_hash, source_url, source_title,
                    source_block_id, source_turn_id, source_excerpt, source_question,
                    tags_json, completed, revision, created_at, updated_at
                 ) VALUES (?1, NULL, ?2, ?3, 0, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, 0, 1, ?14, ?14)",
                params![
                    &id,
                    &title,
                    &input.content_md,
                    input.note_kind.as_str(),
                    input.source_article_id.as_deref().filter(|s| !s.is_empty()),
                    &src_hash,
                    &src_url,
                    &src_title,
                    &src_block,
                    &src_turn,
                    &src_excerpt,
                    &src_question,
                    &tags_json,
                    &now,
                ],
            )?;
            let body = format!("{src_title}\n{src_excerpt}\n{}", input.content_md);
            SearchIndexer::upsert(
                &tx,
                SearchDoc {
                    entity_type: EntityType::Note,
                    entity_id: &id,
                    project_id: None,
                    title: &title,
                    updated_at: &now,
                    body: &body,
                },
            )?;
            let created = fetch_reading_note(&tx, &id)?;
            tx.commit()?;
            Ok(created)
        })
    }

    pub fn update_reading_note(&self, input: UpdateReadingNoteInput) -> AppResult<ReadingNoteItem> {
        let title = input.title.trim().to_owned();
        if title.is_empty() || title.chars().count() > MAX_READING_NOTE_TITLE {
            return Err(AppError::Validation(format!(
                "笔记标题须为 1 至 {MAX_READING_NOTE_TITLE} 个字符"
            )));
        }
        if input.content_md.chars().count() > MAX_READING_NOTE_MD {
            return Err(AppError::Validation(format!(
                "笔记正文不能超过 {MAX_READING_NOTE_MD} 个字符"
            )));
        }
        if input.note_kind == ReadingNoteKind::Note && input.completed {
            return Err(AppError::Validation("普通心得笔记不支持标记完成".into()));
        }
        let tags = clean_tags(&input.tags)?;
        let tags_json = serde_json::to_string(&tags).unwrap_or_else(|_| "[]".into());
        let now = now_utc_rfc3339();

        self.db.with_conn(|conn| {
            let tx = conn.transaction()?;
            let existing: Option<(u32, String, String, String)> = tx
                .query_row(
                    "SELECT revision, note_kind, source_title, source_excerpt FROM kb_notes WHERE id = ?1",
                    params![&input.id],
                    |r| Ok((r.get::<_, i64>(0)? as u32, r.get(1)?, r.get(2)?, r.get(3)?)),
                )
                .optional()?;
            let Some((rev, old_kind, src_title, src_excerpt)) = existing else {
                return Err(AppError::NotFound("笔记不存在".into()));
            };
            if rev != input.expected_revision {
                return Err(AppError::Conflict("笔记已被其他操作修改，请刷新后核对再保存".into()));
            }
            if old_kind != input.note_kind.as_str() {
                let has_runs: bool = tx.query_row(
                    "SELECT EXISTS(SELECT 1 FROM practice_runs WHERE note_id = ?1)",
                    params![&input.id],
                    |r| r.get(0),
                )?;
                if has_runs {
                    return Err(AppError::Validation(
                        "已有实践验证记录的任务不能修改类型".into(),
                    ));
                }
            }
            tx.execute(
                "UPDATE kb_notes
                 SET title = ?1, content_md = ?2, note_kind = ?3, tags_json = ?4,
                     is_favorite = ?5, completed = ?6, revision = revision + 1, updated_at = ?7
                 WHERE id = ?8 AND revision = ?9",
                params![
                    &title,
                    &input.content_md,
                    input.note_kind.as_str(),
                    &tags_json,
                    i64::from(input.is_favorite),
                    i64::from(input.completed),
                    &now,
                    &input.id,
                    i64::from(input.expected_revision),
                ],
            )?;
            let body = format!("{src_title}\n{src_excerpt}\n{}", input.content_md);
            SearchIndexer::upsert(
                &tx,
                SearchDoc {
                    entity_type: EntityType::Note,
                    entity_id: &input.id,
                    project_id: None,
                    title: &title,
                    updated_at: &now,
                    body: &body,
                },
            )?;
            let updated = fetch_reading_note(&tx, &input.id)?;
            tx.commit()?;
            Ok(updated)
        })
    }

    // -----------------------------------------------------------------------
    // G7：实践验证记录（四状态 + 通过需确认 + 修改后重确认）
    // -----------------------------------------------------------------------

    pub fn list_practice_runs(&self, note_id: &str) -> AppResult<Vec<PracticeRun>> {
        self.db.with_conn(|conn| {
            let mut stmt = conn.prepare(
                "SELECT id, note_id, source_article_id, source_content_hash, title, environment,
                        steps, expected, actual, evidence, conclusion, status, confirmed,
                        confirmed_at, revision, created_at, updated_at
                 FROM practice_runs
                 WHERE note_id = ?1
                 ORDER BY updated_at DESC, rowid DESC",
            )?;
            let rows = stmt
                .query_map(params![note_id], |r| {
                    let st_raw: String = r.get(11)?;
                    let status = PracticeStatus::from_db(&st_raw)
                        .ok_or_else(|| unknown_db_value("practice_runs.status", &st_raw))?;
                    Ok(PracticeRun {
                        id: r.get(0)?,
                        note_id: r.get(1)?,
                        source_article_id: r.get(2)?,
                        source_content_hash: r.get(3)?,
                        title: r.get(4)?,
                        environment: r.get(5)?,
                        steps: r.get(6)?,
                        expected: r.get(7)?,
                        actual: r.get(8)?,
                        evidence: r.get(9)?,
                        conclusion: r.get(10)?,
                        status,
                        confirmed: r.get::<_, i64>(12)? != 0,
                        confirmed_at: r.get(13)?,
                        revision: r.get::<_, i64>(14)? as u32,
                        created_at: r.get(15)?,
                        updated_at: r.get(16)?,
                    })
                })?
                .collect::<Result<Vec<_>, _>>()?;
            Ok(rows)
        })
    }

    pub fn save_practice_run(&self, input: SavePracticeRunInput) -> AppResult<PracticeRun> {
        let title = input.title.trim().to_owned();
        if title.is_empty() {
            return Err(AppError::Validation("实践记录标题不能为空".into()));
        }
        if input.status == PracticeStatus::Verified {
            for (label, val) in [
                ("环境", &input.environment),
                ("步骤", &input.steps),
                ("预期结果", &input.expected),
                ("实际结果", &input.actual),
                ("证据", &input.evidence),
                ("结论", &input.conclusion),
            ] {
                if val.trim().is_empty() {
                    return Err(AppError::Validation(format!("标记为通过前请填写{label}")));
                }
            }
            if !input.confirmed {
                return Err(AppError::Validation("标记为通过须勾选人工核对确认".into()));
            }
        } else if input.status == PracticeStatus::Failed
            && (input.actual.trim().is_empty() || input.conclusion.trim().is_empty())
        {
            return Err(AppError::Validation(
                "标记为未通过前请填写实际结果与结论".into(),
            ));
        }

        let now = now_utc_rfc3339();
        let confirmed = input.status == PracticeStatus::Verified && input.confirmed;
        let confirmed_at = if confirmed { Some(now.clone()) } else { None };

        self.db.with_conn(|conn| {
            let note_info: Option<(String, Option<String>, String)> = conn
                .query_row(
                    "SELECT note_kind, source_article_id, source_content_hash FROM kb_notes WHERE id = ?1",
                    params![&input.note_id],
                    |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
                )
                .optional()?;
            let Some((kind, src_aid, src_hash)) = note_info else {
                return Err(AppError::NotFound("关联笔记不存在".into()));
            };
            if kind != "action" {
                return Err(AppError::Validation("仅实践任务支持添加验证记录".into()));
            }

            let id = if let Some(existing_id) = input.id.filter(|s| !s.is_empty()) {
                let expected_rev = input.expected_revision.unwrap_or(1);
                let changed = conn.execute(
                    "UPDATE practice_runs
                     SET title = ?1, environment = ?2, steps = ?3, expected = ?4, actual = ?5,
                         evidence = ?6, conclusion = ?7, status = ?8, confirmed = ?9,
                         confirmed_at = ?10, revision = revision + 1, updated_at = ?11
                     WHERE id = ?12 AND revision = ?13",
                    params![
                        &title,
                        input.environment.trim(),
                        input.steps.trim(),
                        input.expected.trim(),
                        input.actual.trim(),
                        input.evidence.trim(),
                        input.conclusion.trim(),
                        input.status.as_str(),
                        i64::from(confirmed),
                        confirmed_at.as_deref(),
                        &now,
                        &existing_id,
                        i64::from(expected_rev),
                    ],
                )?;
                if changed == 0 {
                    return Err(AppError::Conflict("实践记录版本已过期，请刷新后重试".into()));
                }
                existing_id
            } else {
                let new_id = Uuid::now_v7().to_string();
                conn.execute(
                    "INSERT INTO practice_runs (
                        id, note_id, source_article_id, source_content_hash, title, environment,
                        steps, expected, actual, evidence, conclusion, status, confirmed,
                        confirmed_at, revision, created_at, updated_at
                     ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, 1, ?15, ?15)",
                    params![
                        &new_id,
                        &input.note_id,
                        src_aid.as_deref(),
                        &src_hash,
                        &title,
                        input.environment.trim(),
                        input.steps.trim(),
                        input.expected.trim(),
                        input.actual.trim(),
                        input.evidence.trim(),
                        input.conclusion.trim(),
                        input.status.as_str(),
                        i64::from(confirmed),
                        confirmed_at.as_deref(),
                        &now,
                    ],
                )?;
                new_id
            };

            let runs = self.list_practice_runs(&input.note_id)?;
            runs.into_iter()
                .find(|r| r.id == id)
                .ok_or_else(|| AppError::Internal("保存后未能读取实践记录".into()))
        })
    }

    pub fn delete_practice_run(&self, id: &str) -> AppResult<()> {
        self.db.with_conn(|conn| {
            conn.execute("DELETE FROM practice_runs WHERE id = ?1", params![id])?;
            Ok(())
        })
    }

    // -----------------------------------------------------------------------
    // G4：学习专题与成员联动
    // -----------------------------------------------------------------------

    pub fn list_topics(&self, include_archived: bool) -> AppResult<Vec<ReadingTopicSummary>> {
        self.db.with_conn(|conn| {
            let where_sql = if include_archived {
                "1 = 1"
            } else {
                "t.archived = 0"
            };
            let sql = format!(
                "SELECT t.id, t.title, t.goal, t.description, t.archived, t.revision,
                        (SELECT COUNT(*) FROM topic_articles a WHERE a.topic_id = t.id),
                        (SELECT COUNT(*) FROM topic_notes n WHERE n.topic_id = t.id),
                        (SELECT COUNT(*) FROM topic_reports r WHERE r.topic_id = t.id),
                        t.created_at, t.updated_at
                 FROM reading_topics t
                 WHERE {where_sql}
                 ORDER BY t.archived ASC, t.updated_at DESC, t.id ASC"
            );
            let mut stmt = conn.prepare(&sql)?;
            let rows = stmt
                .query_map([], |r| {
                    Ok(ReadingTopicSummary {
                        id: r.get(0)?,
                        title: r.get(1)?,
                        goal: r.get(2)?,
                        description: r.get(3)?,
                        archived: r.get::<_, i64>(4)? != 0,
                        revision: r.get::<_, i64>(5)? as u32,
                        article_count: r.get::<_, i64>(6)? as u32,
                        note_count: r.get::<_, i64>(7)? as u32,
                        report_count: r.get::<_, i64>(8)? as u32,
                        created_at: r.get(9)?,
                        updated_at: r.get(10)?,
                    })
                })?
                .collect::<Result<Vec<_>, _>>()?;
            Ok(rows)
        })
    }

    pub fn get_topic(&self, id: &str) -> AppResult<ReadingTopicDetail> {
        self.db.with_conn(|conn| fetch_topic_detail(conn, id))
    }

    pub fn save_topic(&self, input: SaveReadingTopicInput) -> AppResult<ReadingTopicDetail> {
        let title = input.title.trim().to_owned();
        if title.is_empty() || title.chars().count() > MAX_TOPIC_TITLE {
            return Err(AppError::Validation(format!(
                "专题名称须为 1 至 {MAX_TOPIC_TITLE} 个字符"
            )));
        }
        if input.goal.chars().count() > MAX_TOPIC_GOAL {
            return Err(AppError::Validation(format!(
                "专题目标不能超过 {MAX_TOPIC_GOAL} 个字符"
            )));
        }
        if input.description.chars().count() > MAX_TOPIC_DESC {
            return Err(AppError::Validation(format!(
                "专题说明不能超过 {MAX_TOPIC_DESC} 个字符"
            )));
        }
        let now = now_utc_rfc3339();
        self.db.with_conn(|conn| {
            let tx = conn.transaction()?;
            let id = if let Some(existing) = input.id.filter(|s| !s.is_empty()) {
                let changed = tx.execute(
                    "UPDATE reading_topics
                     SET title = ?1, goal = ?2, description = ?3, archived = COALESCE(?4, archived),
                         revision = revision + 1, updated_at = ?5
                     WHERE id = ?6",
                    params![
                        &title,
                        input.goal.trim(),
                        input.description.trim(),
                        input.archived.map(i64::from),
                        &now,
                        &existing
                    ],
                )?;
                if changed == 0 {
                    return Err(AppError::NotFound("专题不存在".into()));
                }
                existing
            } else {
                let new_id = Uuid::now_v7().to_string();
                tx.execute(
                    "INSERT INTO reading_topics (id, title, goal, description, archived, revision, created_at, updated_at)
                     VALUES (?1, ?2, ?3, ?4, 0, 1, ?5, ?5)",
                    params![&new_id, &title, input.goal.trim(), input.description.trim(), &now],
                )?;
                new_id
            };
            if let Some(aids) = input.article_ids {
                for aid in aids {
                    tx.execute(
                        "INSERT OR IGNORE INTO topic_articles (topic_id, article_id, added_at) VALUES (?1, ?2, ?3)",
                        params![&id, &aid, &now],
                    )?;
                }
            }
            let body = format!("{}\n{}", input.goal.trim(), input.description.trim());
            SearchIndexer::upsert(
                &tx,
                SearchDoc {
                    entity_type: EntityType::Topic,
                    entity_id: &id,
                    project_id: None,
                    title: &title,
                    updated_at: &now,
                    body: &body,
                },
            )?;
            let detail = fetch_topic_detail(&tx, &id)?;
            tx.commit()?;
            Ok(detail)
        })
    }

    pub fn add_article_to_topic(&self, topic_id: &str, article_id: &str) -> AppResult<()> {
        let now = now_utc_rfc3339();
        self.db.with_conn(|conn| {
            let tx = conn.transaction()?;
            let inserted = tx.execute(
                "INSERT OR IGNORE INTO topic_articles (topic_id, article_id, added_at) VALUES (?1, ?2, ?3)",
                params![topic_id, article_id, &now],
            )?;
            if inserted > 0 {
                tx.execute(
                    "UPDATE reading_topics SET revision = revision + 1, updated_at = ?1 WHERE id = ?2",
                    params![&now, topic_id],
                )?;
            }
            tx.commit()?;
            Ok(())
        })
    }

    /// 移除文章时同步解除该专题下源自该文章的笔记关联（G4.1）。
    pub fn remove_article_from_topic(&self, topic_id: &str, article_id: &str) -> AppResult<()> {
        self.db.with_conn(|conn| {
            let tx = conn.transaction()?;
            tx.execute(
                "DELETE FROM topic_notes
                 WHERE topic_id = ?1 AND note_id IN (
                    SELECT id FROM kb_notes WHERE source_article_id = ?2
                 )",
                params![topic_id, article_id],
            )?;
            tx.execute(
                "DELETE FROM topic_articles WHERE topic_id = ?1 AND article_id = ?2",
                params![topic_id, article_id],
            )?;
            tx.execute(
                "UPDATE reading_topics SET revision = revision + 1, updated_at = ?1 WHERE id = ?2",
                params![now_utc_rfc3339(), topic_id],
            )?;
            tx.commit()?;
            Ok(())
        })
    }

    /// 关联笔记时自动带入其来源文章（仅加入所选笔记本身）。
    pub fn add_note_to_topic(&self, topic_id: &str, note_id: &str) -> AppResult<()> {
        let now = now_utc_rfc3339();
        self.db.with_conn(|conn| {
            let tx = conn.transaction()?;
            let src_aid: Option<String> = tx
                .query_row(
                    "SELECT source_article_id FROM kb_notes WHERE id = ?1",
                    params![note_id],
                    |r| r.get(0),
                )
                .optional()?
                .flatten();
            let mut changed = 0usize;
            if let Some(aid) = src_aid.filter(|s| !s.is_empty()) {
                changed += tx.execute(
                    "INSERT OR IGNORE INTO topic_articles (topic_id, article_id, added_at) VALUES (?1, ?2, ?3)",
                    params![topic_id, &aid, &now],
                )?;
            }
            changed += tx.execute(
                "INSERT OR IGNORE INTO topic_notes (topic_id, note_id, added_at) VALUES (?1, ?2, ?3)",
                params![topic_id, note_id, &now],
            )?;
            if changed > 0 {
                tx.execute(
                    "UPDATE reading_topics SET revision = revision + 1, updated_at = ?1 WHERE id = ?2",
                    params![&now, topic_id],
                )?;
            }
            tx.commit()?;
            Ok(())
        })
    }

    pub fn remove_note_from_topic(&self, topic_id: &str, note_id: &str) -> AppResult<()> {
        let now = now_utc_rfc3339();
        self.db.with_conn(|conn| {
            let tx = conn.transaction()?;
            let removed = tx.execute(
                "DELETE FROM topic_notes WHERE topic_id = ?1 AND note_id = ?2",
                params![topic_id, note_id],
            )?;
            if removed > 0 {
                tx.execute(
                    "UPDATE reading_topics SET revision = revision + 1, updated_at = ?1 WHERE id = ?2",
                    params![&now, topic_id],
                )?;
            }
            tx.commit()?;
            Ok(())
        })
    }

    pub fn delete_topic(&self, id: &str) -> AppResult<()> {
        self.db.with_conn(|conn| {
            let tx = conn.transaction()?;
            SearchIndexer::delete(&tx, EntityType::Topic, id)?;
            tx.execute("DELETE FROM reading_topics WHERE id = ?1", params![id])?;
            tx.commit()?;
            Ok(())
        })
    }

    // -----------------------------------------------------------------------
    // G5 & G6：专题问答与新增阅读价值
    // -----------------------------------------------------------------------

    pub fn list_topic_reports(&self, topic_id: &str) -> AppResult<Vec<TopicReport>> {
        self.db.with_conn(|conn| {
            let mut stmt = conn.prepare(
                "SELECT id, topic_id, kind, article_id, question, markdown, references_json,
                        findings_json, prior_articles_json, used_note_ids_json,
                        reading_context_json, snapshot_revision, model_name, created_at
                 FROM topic_reports WHERE topic_id = ?1 ORDER BY created_at DESC, rowid DESC",
            )?;
            let rows = stmt
                .query_map(params![topic_id], |r| {
                    let k_raw: String = r.get(2)?;
                    let kind = TopicReportKind::from_db(&k_raw)
                        .ok_or_else(|| unknown_db_value("topic_reports.kind", &k_raw))?;
                    Ok(TopicReport {
                        id: r.get(0)?,
                        topic_id: r.get(1)?,
                        kind,
                        article_id: r.get(3)?,
                        question: r.get(4)?,
                        markdown: r.get(5)?,
                        references: serde_json::from_str(&r.get::<_, String>(6)?)
                            .unwrap_or_default(),
                        findings: serde_json::from_str(&r.get::<_, String>(7)?).unwrap_or_default(),
                        prior_articles: serde_json::from_str(&r.get::<_, String>(8)?)
                            .unwrap_or_default(),
                        used_note_ids: serde_json::from_str(&r.get::<_, String>(9)?)
                            .unwrap_or_default(),
                        reading_context: serde_json::from_str(&r.get::<_, String>(10)?)
                            .unwrap_or_default(),
                        snapshot_revision: r.get::<_, i64>(11)? as u32,
                        model_name: r.get(12)?,
                        created_at: r.get(13)?,
                    })
                })?
                .collect::<Result<Vec<_>, _>>()?;
            Ok(rows)
        })
    }

    pub fn start_topic_qa(&self, topic_id: String, question: String) -> AppResult<TaskSnapshot> {
        let q = question.trim().to_owned();
        if q.is_empty() || q.chars().count() > 2_000 {
            return Err(AppError::Validation("专题问题须为 1 至 2000 个字符".into()));
        }
        let detail = self.get_topic(&topic_id)?;
        let (endpoint, api_key, model, _) = self.ai.resolve_runtime_config()?;
        let prefs = self.reading_ai.get_preferences()?;
        let reading_context = self
            .reading_ai
            .build_context_snapshot(MAX_FEEDBACK_HISTORY)?;
        let timeout = Duration::from_secs(u64::from(prefs.request_timeout_secs.clamp(15, 600)));
        let db = self.db.clone();
        let snap_rev = detail.topic.revision;

        self.tasks.spawn(
            TaskSpec {
                id: None,
                kind: "topic_qa".into(),
                article_id: None,
                topic_id: Some(topic_id.clone()),
                source_url: String::new(),
                title: format!("专题问答：{}", detail.topic.title),
            },
            move |ctx| {
                let ctx_data =
                    db.with_conn(|conn| load_topic_qa_context(conn, &detail, snap_rev, &q))?;
                let req = serde_json::to_string(&serde_json::json!({
                    "topic": { "title": &detail.topic.title, "goal": &detail.topic.goal },
                    "question": &q,
                    "passages": &ctx_data.passages,
                    "notes": &ctx_data.notes_payload,
                    "history": &ctx_data.history,
                    "readingContext": &reading_context,
                }))
                .map_err(|e| AppError::Internal(format!("序列化专题上下文失败: {e}")))?;
                let cfg = StreamRequestConfig {
                    endpoint,
                    api_key,
                    model: model.clone(),
                    header_timeout: timeout,
                    idle_timeout: timeout,
                    max_tokens: None,
                };
                let mut batcher = ctx.batcher();
                let raw =
                    complete_stream_json(&cfg, TOPIC_QA_PROMPT, &req, &[], &ctx.cancel, |chunk| {
                        batcher.push(chunk)
                    })?;
                batcher.flush();
                let parsed: RawTopicQaOutput = parse_strict_json(&raw, "专题问答回复")?;
                validate_source_references(&parsed.references, &ctx_data.passages, 0, 12)?;

                ctx.stage(TaskState::Saving, "saving", "正在复核版本并保存报告");
                db.with_conn(|conn| {
                    let cur_rev: Option<u32> = conn
                        .query_row(
                            "SELECT revision FROM reading_topics WHERE id = ?1",
                            params![&topic_id],
                            |r| r.get::<_, i64>(0).map(|v| v as u32),
                        )
                        .optional()?;
                    if cur_rev != Some(snap_rev) {
                        return Err(AppError::Conflict("专题资料已变化，回答未写入".into()));
                    }
                    let id = Uuid::now_v7().to_string();
                    conn.execute(
                        "INSERT INTO topic_reports (
                            id, topic_id, kind, article_id, question, markdown, references_json,
                            findings_json, prior_articles_json, used_note_ids_json,
                            reading_context_json, snapshot_revision, model_name, created_at
                         ) VALUES (?1, ?2, 'qa', '', ?3, ?4, ?5, '[]', '[]', ?6, ?7, ?8, ?9, ?10)",
                        params![
                            &id,
                            &topic_id,
                            &q,
                            &parsed.markdown,
                            serde_json::to_string(&parsed.references)
                                .unwrap_or_else(|_| "[]".into()),
                            serde_json::to_string(&ctx_data.used_note_ids)
                                .unwrap_or_else(|_| "[]".into()),
                            serde_json::to_string(&reading_context).unwrap_or_else(|_| "{}".into()),
                            i64::from(snap_rev),
                            &model,
                            now_utc_rfc3339(),
                        ],
                    )?;
                    Ok(())
                })
            },
        )
    }

    /// G6 新增阅读价值：严格要求存在已读完 / 掌握反馈 / 掌握记忆的对照文章（最多 4 篇），否则不发起模型请求。
    pub fn start_article_novelty(
        &self,
        topic_id: String,
        target_article_id: String,
    ) -> AppResult<TaskSnapshot> {
        let detail = self.get_topic(&topic_id)?;
        let priors = self
            .db
            .with_conn(|conn| find_eligible_priors(conn, &topic_id, &target_article_id))?;
        if priors.is_empty() {
            return Err(AppError::Validation(
                "专题内还没有已读完、标记掌握反馈或有掌握记忆的对照文章".into(),
            ));
        }
        let (endpoint, api_key, model, _) = self.ai.resolve_runtime_config()?;
        let prefs = self.reading_ai.get_preferences()?;
        let reading_context = self
            .reading_ai
            .build_context_snapshot(MAX_FEEDBACK_HISTORY)?;
        let timeout = Duration::from_secs(u64::from(prefs.request_timeout_secs.clamp(15, 600)));
        let db = self.db.clone();
        let snap_rev = detail.topic.revision;

        self.tasks.spawn(
            TaskSpec {
                id: None,
                kind: "novelty".into(),
                article_id: Some(target_article_id.clone()),
                topic_id: Some(topic_id.clone()),
                source_url: String::new(),
                title: "新增阅读价值判断".into(),
            },
            move |ctx| {
                let (passages, prior_ids) = db.with_conn(|conn| {
                    load_novelty_passages(conn, &target_article_id, &priors)
                })?;
                let req = serde_json::to_string(&serde_json::json!({
                    "topic": { "title": &detail.topic.title, "goal": &detail.topic.goal },
                    "targetArticleId": &target_article_id,
                    "priors": &priors,
                    "passages": &passages,
                    "readingContext": &reading_context,
                }))
                .map_err(|e| AppError::Internal(format!("序列化对照请求失败: {e}")))?;
                let cfg = StreamRequestConfig {
                    endpoint,
                    api_key,
                    model: model.clone(),
                    header_timeout: timeout,
                    idle_timeout: timeout,
                    max_tokens: None,
                };
                let mut batcher = ctx.batcher();
                let raw = complete_stream_json(
                    &cfg,
                    NOVELTY_PROMPT,
                    &req,
                    &[],
                    &ctx.cancel,
                    |chunk| batcher.push(chunk),
                )?;
                batcher.flush();
                let parsed: RawNoveltyOutput = parse_strict_json(&raw, "新增阅读价值结果")?;
                validate_novelty_findings(&parsed.findings, &target_article_id, &prior_ids, &passages)?;

                ctx.stage(TaskState::Saving, "saving", "正在保存阅读价值判断");
                db.with_conn(|conn| {
                    let id = Uuid::now_v7().to_string();
                    conn.execute(
                        "INSERT INTO topic_reports (
                            id, topic_id, kind, article_id, question, markdown, references_json,
                            findings_json, prior_articles_json, used_note_ids_json,
                            reading_context_json, snapshot_revision, model_name, created_at
                         ) VALUES (?1, ?2, 'novelty', ?3, '', ?4, '[]', ?5, ?6, '[]', ?7, ?8, ?9, ?10)",
                        params![
                            &id,
                            &topic_id,
                            &target_article_id,
                            &parsed.markdown,
                            serde_json::to_string(&parsed.findings).unwrap_or_else(|_| "[]".into()),
                            serde_json::to_string(&priors).unwrap_or_else(|_| "[]".into()),
                            serde_json::to_string(&reading_context).unwrap_or_else(|_| "{}".into()),
                            i64::from(snap_rev),
                            &model,
                            now_utc_rfc3339(),
                        ],
                    )?;
                    Ok(())
                })
            },
        )
    }

    // -----------------------------------------------------------------------
    // G8：个人阅读画像与画像建议（严格排除笔记正文）
    // -----------------------------------------------------------------------

    pub fn get_profile_stats(&self) -> AppResult<ReaderProfileStats> {
        self.db.with_conn(|conn| compute_profile_stats(conn))
    }

    pub fn list_reader_insights(&self) -> AppResult<Vec<ReaderInsight>> {
        self.db.with_conn(|conn| {
            let mut stmt = conn.prepare(
                "SELECT id, markdown, interests_json, model_name, created_at
                 FROM reader_insights ORDER BY created_at DESC, rowid DESC",
            )?;
            let rows = stmt
                .query_map([], |r| {
                    Ok(ReaderInsight {
                        id: r.get(0)?,
                        markdown: r.get(1)?,
                        interests: serde_json::from_str(&r.get::<_, String>(2)?)
                            .unwrap_or_default(),
                        model_name: r.get(3)?,
                        created_at: r.get(4)?,
                    })
                })?
                .collect::<Result<Vec<_>, _>>()?;
            Ok(rows)
        })
    }

    pub fn start_reader_profile_insight(&self) -> AppResult<TaskSnapshot> {
        let (endpoint, api_key, model, _) = self.ai.resolve_runtime_config()?;
        let prefs = self.reading_ai.get_preferences()?;
        let ctx_snap = self.reading_ai.build_context_snapshot(6)?;
        let timeout = Duration::from_secs(u64::from(prefs.request_timeout_secs.clamp(15, 600)));
        let db = self.db.clone();

        self.tasks.spawn(
            TaskSpec {
                id: None,
                kind: "profile".into(),
                article_id: None,
                topic_id: None,
                source_url: String::new(),
                title: "生成个人画像建议".into(),
            },
            move |ctx| {
                let stats = db.with_conn(|conn| compute_profile_stats(conn))?;
                // 严格排除笔记正文：仅发送标题与类型
                let recent_note_heads: Vec<serde_json::Value> = stats
                    .recent_notes
                    .iter()
                    .map(|n| {
                        serde_json::json!({
                            "id": &n.id,
                            "title": &n.title,
                            "kind": n.note_kind.as_str(),
                            "completed": n.completed,
                        })
                    })
                    .collect();
                let payload = serde_json::json!({
                    "preferences": &ctx_snap.preferences,
                    "statistics": {
                        "articles": stats.articles,
                        "favorites": stats.favorites,
                        "reading": stats.reading,
                        "read": stats.read,
                        "revisit": stats.revisit,
                        "masteredRecords": stats.mastered_records,
                        "verifiedPractices": stats.verified_action_tasks,
                    },
                    "topics": stats.category_counts.iter().map(|(c, n)| serde_json::json!({ "category": c, "count": n })).collect::<Vec<_>>(),
                    "tags": stats.top_tags.iter().map(|(t, n)| serde_json::json!({ "name": t, "count": n })).collect::<Vec<_>>(),
                    "recentNotes": recent_note_heads,
                    "feedback": &ctx_snap.feedback,
                });
                let encoded = serde_json::to_string(&payload)
                    .map_err(|e| AppError::Internal(format!("序列化画像输入失败: {e}")))?;
                let cfg = StreamRequestConfig {
                    endpoint,
                    api_key,
                    model: model.clone(),
                    header_timeout: timeout,
                    idle_timeout: timeout,
                    max_tokens: None,
                };
                let mut batcher = ctx.batcher();
                let raw = complete_stream_json(
                    &cfg,
                    PROFILE_PROMPT,
                    &encoded,
                    &[],
                    &ctx.cancel,
                    |chunk| batcher.push(chunk),
                )?;
                batcher.flush();
                let parsed: RawProfileOutput = parse_strict_json(&raw, "个人画像建议")?;
                validate_interest_suggestions(&parsed.interests, &stats, &ctx_snap.feedback)?;

                ctx.stage(TaskState::Saving, "saving", "正在保存画像建议");
                db.with_conn(|conn| {
                    let id = Uuid::now_v7().to_string();
                    conn.execute(
                        "INSERT INTO reader_insights (id, markdown, interests_json, input_snapshot_json, model_name, created_at)
                         VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                        params![
                            &id,
                            &parsed.markdown,
                            serde_json::to_string(&parsed.interests).unwrap_or_else(|_| "[]".into()),
                            &encoded,
                            &model,
                            now_utc_rfc3339(),
                        ],
                    )?;
                    Ok(())
                })
            },
        )
    }
}

/// 供 `SearchService::rebuild_index` 调用的学习专题批量索引。
pub fn index_all_topics(tx: &Transaction<'_>) -> AppResult<u32> {
    if !tx.table_exists(None, "reading_topics")? {
        return Ok(0);
    }
    let mut stmt =
        tx.prepare("SELECT id, title, goal, description, updated_at FROM reading_topics")?;
    let rows = stmt
        .query_map([], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, String>(3)?,
                r.get::<_, String>(4)?,
            ))
        })?
        .collect::<Result<Vec<_>, _>>()?;
    let mut count = 0u32;
    for (id, title, goal, desc, updated_at) in &rows {
        let body = format!("{goal}\n{desc}");
        SearchIndexer::insert_fresh(
            tx,
            SearchDoc {
                entity_type: EntityType::Topic,
                entity_id: id,
                project_id: None,
                title,
                updated_at,
                body: &body,
            },
        )?;
        count += 1;
    }
    Ok(count)
}

fn clean_tags(tags: &[String]) -> AppResult<Vec<String>> {
    if tags.len() > MAX_READING_NOTE_TAGS {
        return Err(AppError::Validation(format!(
            "笔记标签最多 {MAX_READING_NOTE_TAGS} 个"
        )));
    }
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    for t in tags {
        let trimmed = t.trim();
        if trimmed.is_empty() {
            continue;
        }
        if seen.insert(trimmed.to_ascii_lowercase()) {
            out.push(trimmed.to_owned());
        }
    }
    Ok(out)
}

fn row_to_reading_note(r: &rusqlite::Row<'_>) -> rusqlite::Result<ReadingNoteItem> {
    let kind_raw: String = r.get(3)?;
    let kind = ReadingNoteKind::from_db(&kind_raw).unwrap_or(ReadingNoteKind::Note);
    let tags_json: String = r.get(6)?;
    let tags: Vec<String> = serde_json::from_str(&tags_json).unwrap_or_default();
    Ok(ReadingNoteItem {
        id: r.get(0)?,
        title: r.get(1)?,
        content_md: r.get(2)?,
        note_kind: kind,
        is_favorite: r.get::<_, i64>(4)? != 0,
        completed: r.get::<_, i64>(5)? != 0,
        tags,
        revision: r.get::<_, i64>(7)? as u32,
        source_article_id: r.get(8)?,
        source_content_hash: r.get(9)?,
        source_url: r.get(10)?,
        source_title: r.get(11)?,
        source_block_id: r.get(12)?,
        source_turn_id: r.get(13)?,
        source_excerpt: r.get(14)?,
        source_question: r.get(15)?,
        practice_count: r.get::<_, i64>(16)? as u32,
        verified_practice_count: r.get::<_, i64>(17)? as u32,
        created_at: r.get(18)?,
        updated_at: r.get(19)?,
    })
}

fn fetch_reading_note(conn: &rusqlite::Connection, id: &str) -> AppResult<ReadingNoteItem> {
    conn.query_row(
        "SELECT n.id, n.title, n.content_md, n.note_kind, n.is_favorite, n.completed,
                n.tags_json, n.revision, n.source_article_id, n.source_content_hash,
                n.source_url, n.source_title, n.source_block_id, n.source_turn_id,
                n.source_excerpt, n.source_question,
                (SELECT COUNT(*) FROM practice_runs p WHERE p.note_id = n.id),
                (SELECT COUNT(*) FROM practice_runs p WHERE p.note_id = n.id AND p.status = 'verified' AND p.confirmed = 1),
                n.created_at, n.updated_at
         FROM kb_notes n WHERE n.id = ?1",
        params![id],
        row_to_reading_note,
    )
    .optional()?
    .ok_or_else(|| AppError::NotFound("笔记不存在".into()))
}

fn fetch_topic_detail(conn: &rusqlite::Connection, id: &str) -> AppResult<ReadingTopicDetail> {
    let summary = conn
        .query_row(
            "SELECT t.id, t.title, t.goal, t.description, t.archived, t.revision,
                    (SELECT COUNT(*) FROM topic_articles a WHERE a.topic_id = t.id),
                    (SELECT COUNT(*) FROM topic_notes n WHERE n.topic_id = t.id),
                    (SELECT COUNT(*) FROM topic_reports r WHERE r.topic_id = t.id),
                    t.created_at, t.updated_at
             FROM reading_topics t WHERE t.id = ?1",
            params![id],
            |r| {
                Ok(ReadingTopicSummary {
                    id: r.get(0)?,
                    title: r.get(1)?,
                    goal: r.get(2)?,
                    description: r.get(3)?,
                    archived: r.get::<_, i64>(4)? != 0,
                    revision: r.get::<_, i64>(5)? as u32,
                    article_count: r.get::<_, i64>(6)? as u32,
                    note_count: r.get::<_, i64>(7)? as u32,
                    report_count: r.get::<_, i64>(8)? as u32,
                    created_at: r.get(9)?,
                    updated_at: r.get(10)?,
                })
            },
        )
        .optional()?
        .ok_or_else(|| AppError::NotFound("学习专题不存在".into()))?;
    let mut a_stmt = conn.prepare(
        "SELECT article_id FROM topic_articles WHERE topic_id = ?1 ORDER BY added_at DESC",
    )?;
    let article_ids: Vec<String> = a_stmt
        .query_map(params![id], |r| r.get(0))?
        .collect::<Result<Vec<_>, _>>()?;
    let mut n_stmt =
        conn.prepare("SELECT note_id FROM topic_notes WHERE topic_id = ?1 ORDER BY added_at DESC")?;
    let note_ids: Vec<String> = n_stmt
        .query_map(params![id], |r| r.get(0))?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(ReadingTopicDetail {
        topic: summary,
        article_ids,
        note_ids,
    })
}

struct TopicQaContext {
    passages: Vec<SourcePassage>,
    notes_payload: Vec<serde_json::Value>,
    used_note_ids: Vec<String>,
    history: Vec<serde_json::Value>,
}

fn load_topic_qa_context(
    conn: &rusqlite::Connection,
    detail: &ReadingTopicDetail,
    snap_rev: u32,
    question: &str,
) -> AppResult<TopicQaContext> {
    // 按「问题 + 专题目标」相关性对每篇文章片段打分，并轮询各篇文章保底选取最多 24 段
    let query_text = format!("{question} {}", detail.topic.goal);
    let terms = crate::services::reading_research_service::expand_search_terms(&[query_text]);
    let mut per_article: Vec<Vec<(usize, SourcePassage)>> = Vec::new();
    for aid in &detail.article_ids {
        let mut stmt = conn.prepare(
            "SELECT a.id, b.block_id, a.content_hash, a.title, a.source_url, b.text
             FROM article_blocks b JOIN articles a ON a.id = b.article_id
             WHERE a.id = ?1 ORDER BY b.seq ASC",
        )?;
        let mut scored: Vec<(usize, SourcePassage)> = stmt
            .query_map(params![aid], |r| {
                let text: String = r.get(5)?;
                Ok(SourcePassage {
                    article_id: r.get(0)?,
                    block_id: r.get(1)?,
                    content_hash: r.get(2)?,
                    title: r.get(3)?,
                    source_url: r.get(4)?,
                    text: text.chars().take(1_800).collect(),
                })
            })?
            .collect::<Result<Vec<_>, _>>()?
            .into_iter()
            .enumerate()
            .map(|(seq, p)| {
                let hay = p.text.to_lowercase();
                let mut score: usize = terms
                    .iter()
                    .filter(|t| hay.contains(t.as_str()))
                    .map(|t| t.chars().count().min(12))
                    .sum();
                if seq == 0 {
                    score += 4;
                }
                (score, p)
            })
            .collect();
        scored.sort_by_key(|(s, _)| std::cmp::Reverse(*s));
        if !scored.is_empty() {
            per_article.push(scored);
        }
    }
    let mut passages = Vec::new();
    for round in 0.. {
        let mut added = false;
        for list in &per_article {
            if let Some((_, p)) = list.get(round) {
                passages.push(p.clone());
                added = true;
                if passages.len() >= 24 {
                    break;
                }
            }
        }
        if !added || passages.len() >= 24 {
            break;
        }
    }

    let mut notes_payload = Vec::new();
    let mut used_note_ids = Vec::new();
    for nid in detail.note_ids.iter().take(12) {
        if let Some(n) = conn
            .query_row(
                "SELECT id, title, note_kind, completed, content_md FROM kb_notes WHERE id = ?1",
                params![nid],
                |r| {
                    Ok((
                        r.get::<_, String>(0)?,
                        r.get::<_, String>(1)?,
                        r.get::<_, String>(2)?,
                        r.get::<_, i64>(3)? != 0,
                        r.get::<_, String>(4)?,
                    ))
                },
            )
            .optional()?
        {
            used_note_ids.push(n.0.clone());
            notes_payload.push(serde_json::json!({
                "id": n.0,
                "title": n.1,
                "kind": n.2,
                "completed": n.3,
                "excerpt": n.4.chars().take(1_200).collect::<String>(),
            }));
        }
    }

    let mut h_stmt = conn.prepare(
        "SELECT question, markdown FROM topic_reports
         WHERE topic_id = ?1 AND kind = 'qa' AND snapshot_revision = ?2
         ORDER BY created_at DESC LIMIT 2",
    )?;
    let history = h_stmt
        .query_map(params![&detail.topic.id, i64::from(snap_rev)], |r| {
            Ok(serde_json::json!({
                "question": r.get::<_, String>(0)?,
                "answerExcerpt": r.get::<_, String>(1)?.chars().take(800).collect::<String>(),
            }))
        })?
        .collect::<Result<Vec<_>, _>>()?;

    Ok(TopicQaContext {
        passages,
        notes_payload,
        used_note_ids,
        history,
    })
}

fn find_eligible_priors(
    conn: &rusqlite::Connection,
    topic_id: &str,
    target_article_id: &str,
) -> AppResult<Vec<PriorArticleInfo>> {
    let mut stmt = conn.prepare(
        "SELECT a.id, a.title,
                CASE
                  WHEN COALESCE(rs.status, 'unread') = 'read' THEN '已标记读完'
                  WHEN f.rating = 'mastered' THEN '已标记掌握反馈'
                  WHEN EXISTS(
                    SELECT 1 FROM article_chat_memories m
                    WHERE m.article_id = a.id AND m.content_hash = a.content_hash AND m.kind = 'mastered'
                  ) THEN '当前版本有掌握记忆'
                  ELSE ''
                END AS basis
         FROM topic_articles ta
         JOIN articles a ON a.id = ta.article_id
         LEFT JOIN article_reading_states rs ON rs.article_id = a.id
         LEFT JOIN reading_feedback f ON f.article_id = a.id
         WHERE ta.topic_id = ?1 AND a.id <> ?2
         ORDER BY a.created_at DESC",
    )?;
    let rows = stmt
        .query_map(params![topic_id, target_article_id], |r| {
            Ok(PriorArticleInfo {
                article_id: r.get(0)?,
                title: r.get(1)?,
                basis: r.get(2)?,
            })
        })?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(rows
        .into_iter()
        .filter(|p| !p.basis.is_empty())
        .take(MAX_PRIOR_ARTICLES)
        .collect())
}

fn load_novelty_passages(
    conn: &rusqlite::Connection,
    target_article_id: &str,
    priors: &[PriorArticleInfo],
) -> AppResult<(Vec<SourcePassage>, HashSet<String>)> {
    let mut passages = Vec::new();
    let mut t_stmt = conn.prepare(
        "SELECT a.id, b.block_id, a.content_hash, a.title, a.source_url, b.text
         FROM article_blocks b JOIN articles a ON a.id = b.article_id
         WHERE a.id = ?1 ORDER BY b.seq ASC",
    )?;
    passages.extend(
        t_stmt
            .query_map(params![target_article_id], |r| {
                Ok(SourcePassage {
                    article_id: r.get(0)?,
                    block_id: r.get(1)?,
                    content_hash: r.get(2)?,
                    title: r.get(3)?,
                    source_url: r.get(4)?,
                    text: r.get(5)?,
                })
            })?
            .collect::<Result<Vec<_>, _>>()?,
    );
    let mut prior_ids = HashSet::new();
    for p in priors {
        prior_ids.insert(p.article_id.clone());
        let mut p_stmt = conn.prepare(
            "SELECT a.id, b.block_id, a.content_hash, a.title, a.source_url, b.text
             FROM article_blocks b JOIN articles a ON a.id = b.article_id
             WHERE a.id = ?1 ORDER BY b.seq ASC LIMIT 4",
        )?;
        passages.extend(
            p_stmt
                .query_map(params![&p.article_id], |r| {
                    Ok(SourcePassage {
                        article_id: r.get(0)?,
                        block_id: r.get(1)?,
                        content_hash: r.get(2)?,
                        title: r.get(3)?,
                        source_url: r.get(4)?,
                        text: r.get::<_, String>(5)?.chars().take(1_800).collect(),
                    })
                })?
                .collect::<Result<Vec<_>, _>>()?,
        );
    }
    Ok((passages, prior_ids))
}

/// G6 严格校验：1–6 项发现，overlap/difference 须含双向引文。
pub fn validate_novelty_findings(
    findings: &[NoveltyFinding],
    target_article_id: &str,
    prior_ids: &HashSet<String>,
    passages: &[SourcePassage],
) -> AppResult<()> {
    if findings.is_empty() || findings.len() > 6 {
        return Err(AppError::Validation("阅读价值发现须为 1 至 6 项".into()));
    }
    for (idx, f) in findings.iter().enumerate() {
        if !matches!(
            f.kind.as_str(),
            "addition" | "overlap" | "difference" | "uncertain"
        ) {
            return Err(AppError::Validation(format!(
                "第 {} 项发现类型无效: {}",
                idx + 1,
                f.kind
            )));
        }
        validate_source_references(&f.target_references, passages, 1, 2)?;
        if f.target_references
            .iter()
            .any(|r| r.article_id != target_article_id)
        {
            return Err(AppError::Validation(
                "targetReferences 必须引用目标文章".into(),
            ));
        }
        let need_prior = matches!(f.kind.as_str(), "overlap" | "difference");
        let min_prior = usize::from(need_prior);
        validate_source_references(&f.prior_references, passages, min_prior, 2)?;
        if f.prior_references
            .iter()
            .any(|r| !prior_ids.contains(&r.article_id))
        {
            return Err(AppError::Validation(
                "priorReferences 必须引用对照文章".into(),
            ));
        }
    }
    Ok(())
}

fn validate_interest_suggestions(
    interests: &[InterestSuggestion],
    stats: &ReaderProfileStats,
    feedback: &[crate::domain::reading_ai::FeedbackSnapshotItem],
) -> AppResult<()> {
    if interests.len() > 8 {
        return Err(AppError::Validation("兴趣建议最多 8 项".into()));
    }
    let valid_cats: HashSet<&str> = stats
        .category_counts
        .iter()
        .map(|(c, _)| c.as_str())
        .collect();
    let valid_tags: HashSet<&str> = stats.top_tags.iter().map(|(t, _)| t.as_str()).collect();
    let valid_notes: HashSet<&str> = stats.recent_notes.iter().map(|n| n.id.as_str()).collect();
    let valid_fb: HashSet<&str> = feedback.iter().map(|f| f.article_id.as_str()).collect();
    let mut seen_names = HashSet::new();

    for item in interests {
        if item.name.trim().is_empty() || item.name.chars().count() > 40 {
            return Err(AppError::Validation("兴趣名称须为 1 至 40 个字符".into()));
        }
        if !seen_names.insert(item.name.to_ascii_lowercase()) {
            return Err(AppError::Validation("兴趣建议名称重复".into()));
        }
        let ok = match item.source_kind.as_str() {
            "topic" => !item.source_id.is_empty() && valid_cats.contains(item.source_id.as_str()),
            "tag" => valid_tags.contains(item.source_id.as_str()),
            "note" => valid_notes.contains(item.source_id.as_str()),
            "feedback" => valid_fb.contains(item.source_id.as_str()),
            _ => false,
        };
        if !ok {
            return Err(AppError::Validation(format!(
                "兴趣建议 {} 缺少有效本地来源 ({}:{})",
                item.name, item.source_kind, item.source_id
            )));
        }
    }
    Ok(())
}

fn compute_profile_stats(conn: &rusqlite::Connection) -> AppResult<ReaderProfileStats> {
    let articles: i64 = conn.query_row("SELECT COUNT(*) FROM articles", [], |r| r.get(0))?;
    let favorites: i64 = conn.query_row(
        "SELECT COUNT(*) FROM article_reading_states WHERE favorited_at IS NOT NULL",
        [],
        |r| r.get(0),
    )?;
    let analyzed: i64 = conn.query_row(
        "SELECT COUNT(DISTINCT article_id) FROM article_analyses",
        [],
        |r| r.get(0),
    )?;
    let reading: i64 = conn.query_row(
        "SELECT COUNT(*) FROM article_reading_states WHERE status = 'reading'",
        [],
        |r| r.get(0),
    )?;
    let read: i64 = conn.query_row(
        "SELECT COUNT(*) FROM article_reading_states WHERE status = 'read'",
        [],
        |r| r.get(0),
    )?;
    let revisit: i64 = conn.query_row(
        "SELECT COUNT(*) FROM article_reading_states WHERE status = 'revisit'",
        [],
        |r| r.get(0),
    )?;
    let unread = (articles - reading - read - revisit).max(0);
    let mastered_fb: i64 = conn.query_row(
        "SELECT COUNT(*) FROM reading_feedback WHERE rating = 'mastered'",
        [],
        |r| r.get(0),
    )?;
    let mastered_mem: i64 = conn.query_row(
        "SELECT COUNT(*) FROM article_chat_memories WHERE kind = 'mastered'",
        [],
        |r| r.get(0),
    )?;
    let total_notes: i64 = conn.query_row(
        "SELECT COUNT(*) FROM kb_notes WHERE note_kind IN ('note','question','action')",
        [],
        |r| r.get(0),
    )?;
    let open_questions: i64 = conn.query_row(
        "SELECT COUNT(*) FROM kb_notes WHERE note_kind = 'question' AND completed = 0",
        [],
        |r| r.get(0),
    )?;
    let open_actions: i64 = conn.query_row(
        "SELECT COUNT(*) FROM kb_notes WHERE note_kind = 'action' AND completed = 0",
        [],
        |r| r.get(0),
    )?;
    let verified_action_tasks: i64 = conn.query_row(
        "SELECT COUNT(DISTINCT note_id) FROM practice_runs WHERE status = 'verified' AND confirmed = 1",
        [],
        |r| r.get(0),
    )?;
    let total_practice_runs: i64 =
        conn.query_row("SELECT COUNT(*) FROM practice_runs", [], |r| r.get(0))?;

    let mut c_stmt = conn.prepare(
        "SELECT category, COUNT(*) FROM article_classifications GROUP BY category ORDER BY COUNT(*) DESC",
    )?;
    let category_counts: Vec<(String, u32)> = c_stmt
        .query_map([], |r| Ok((r.get(0)?, r.get::<_, i64>(1)? as u32)))?
        .collect::<Result<Vec<_>, _>>()?;

    let mut t_stmt = conn.prepare(
        "SELECT tag, COUNT(*) FROM article_tags GROUP BY tag ORDER BY COUNT(*) DESC LIMIT 20",
    )?;
    let top_tags: Vec<(String, u32)> = t_stmt
        .query_map([], |r| Ok((r.get(0)?, r.get::<_, i64>(1)? as u32)))?
        .collect::<Result<Vec<_>, _>>()?;

    let mut n_stmt = conn.prepare(
        "SELECT n.id, n.title, n.content_md, n.note_kind, n.is_favorite, n.completed,
                n.tags_json, n.revision, n.source_article_id, n.source_content_hash,
                n.source_url, n.source_title, n.source_block_id, n.source_turn_id,
                n.source_excerpt, n.source_question,
                (SELECT COUNT(*) FROM practice_runs p WHERE p.note_id = n.id),
                (SELECT COUNT(*) FROM practice_runs p WHERE p.note_id = n.id AND p.status = 'verified' AND p.confirmed = 1),
                n.created_at, n.updated_at
         FROM kb_notes n
         WHERE n.note_kind IN ('note','question','action')
         ORDER BY n.updated_at DESC LIMIT 12",
    )?;
    let recent_notes = n_stmt
        .query_map([], row_to_reading_note)?
        .collect::<Result<Vec<_>, _>>()?;

    Ok(ReaderProfileStats {
        articles: articles as u32,
        favorites: favorites as u32,
        analyzed: analyzed as u32,
        unread: unread as u32,
        reading: reading as u32,
        read: read as u32,
        revisit: revisit as u32,
        mastered_records: (mastered_fb + mastered_mem) as u32,
        total_notes: total_notes as u32,
        open_questions: open_questions as u32,
        open_actions: open_actions as u32,
        verified_action_tasks: verified_action_tasks as u32,
        total_practice_runs: total_practice_runs as u32,
        category_counts,
        top_tags,
        recent_notes,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::{event::EventBus, reading::ArticleBlockKind};
    use crate::services::{
        article_importer::{ExtractedArticle, html_dom::ExtractedBlock},
        kb_service::KbService,
        reading_service::ReadingService,
    };

    #[test]
    fn notes_practice_topics_and_novelty_eligibility_work() {
        let dir = std::env::temp_dir().join(format!("atlas-learning-{}", Uuid::now_v7()));
        std::fs::create_dir_all(&dir).expect("dir");
        let db = DbHandle::open(&dir).expect("db");
        let events = EventBus::new();
        let reading = Arc::new(ReadingService::new(db.clone(), events));
        let ai = Arc::new(AiService::new(&dir, db.clone()));
        let tasks = Arc::new(TaskManager::default());
        let reading_ai = Arc::new(ReadingAiService::new(
            db.clone(),
            Arc::clone(&ai),
            Arc::clone(&reading),
            Arc::clone(&tasks),
        ));
        let svc = ReadingLearningService::new(db.clone(), ai, reading_ai, tasks);

        let a1 = reading
            .store_extracted(ExtractedArticle {
                title: "文章一".into(),
                author: "作者".into(),
                source_url: "https://example.com/1".into(),
                source_domain: "example.com".into(),
                published_at: "2026-12-01".into(),
                content_hash: "h1".into(),
                markdown: "基础正文内容".into(),
                blocks: vec![ExtractedBlock {
                    block_id: "block_0001".into(),
                    seq: 1,
                    kind: ArticleBlockKind::Paragraph,
                    text: "基础正文内容".into(),
                }],
                images: Vec::new(),
                skipped_images: 0,
                warnings: Vec::new(),
            })
            .expect("a1");
        let aid = a1.article.article.id;

        // 创建实践任务笔记与验证记录（未确认通过被拒，通过后禁改类型）
        let note = svc
            .create_reading_note(CreateReadingNoteInput {
                title: "测试 WAL 并发".into(),
                content_md: "步骤草稿".into(),
                note_kind: ReadingNoteKind::Action,
                tags: vec!["SQLite".into()],
                source_article_id: Some(aid.clone()),
                source_block_id: Some("block_0001".into()),
                source_excerpt: Some("基础正文".into()),
                source_turn_id: None,
            })
            .expect("note");

        assert!(
            svc.save_practice_run(SavePracticeRunInput {
                id: None,
                expected_revision: None,
                note_id: note.id.clone(),
                title: "run1".into(),
                environment: "win".into(),
                steps: "s".into(),
                expected: "e".into(),
                actual: "a".into(),
                evidence: "ev".into(),
                conclusion: "c".into(),
                status: PracticeStatus::Verified,
                confirmed: false,
            })
            .is_err(),
            "未确认不得标记通过"
        );
        let pr = svc
            .save_practice_run(SavePracticeRunInput {
                id: None,
                expected_revision: None,
                note_id: note.id.clone(),
                title: "run1".into(),
                environment: "win".into(),
                steps: "s".into(),
                expected: "e".into(),
                actual: "a".into(),
                evidence: "ev".into(),
                conclusion: "c".into(),
                status: PracticeStatus::Verified,
                confirmed: true,
            })
            .expect("verified run");
        assert!(pr.confirmed_at.is_some());

        assert!(
            svc.update_reading_note(UpdateReadingNoteInput {
                id: note.id.clone(),
                expected_revision: note.revision,
                title: note.title.clone(),
                content_md: note.content_md.clone(),
                note_kind: ReadingNoteKind::Note,
                tags: note.tags.clone(),
                is_favorite: false,
                completed: false,
            })
            .is_err(),
            "已有验证记录不得更改任务类型"
        );

        // 摘录与所选片段正文不匹配时必须被拒
        assert!(
            svc.create_reading_note(CreateReadingNoteInput {
                title: "错误摘录".into(),
                content_md: "内容".into(),
                note_kind: ReadingNoteKind::Note,
                tags: Vec::new(),
                source_article_id: Some(aid.clone()),
                source_block_id: Some("block_0001".into()),
                source_excerpt: Some("原文中根本不存在的句子".into()),
                source_turn_id: None,
            })
            .is_err(),
            "摘录与片段不匹配应拒绝创建"
        );

        // 专题关联笔记自动带入来源文章且递增 revision；移除文章联动解除笔记关联并再次递增
        let topic = svc
            .save_topic(SaveReadingTopicInput {
                id: None,
                title: "SQLite 专题".into(),
                goal: "搞懂 WAL".into(),
                description: String::new(),
                archived: None,
                article_ids: None,
            })
            .expect("topic");
        let rev0 = topic.topic.revision;
        svc.add_note_to_topic(&topic.topic.id, &note.id)
            .expect("add note");
        let after_add = svc.get_topic(&topic.topic.id).expect("after add");
        assert_eq!(after_add.article_ids, vec![aid.clone()]);
        assert_eq!(after_add.note_ids, vec![note.id.clone()]);
        assert!(after_add.topic.revision > rev0, "关联笔记应递增专题版本");

        // 无已读对照文章时，新增阅读价值必须直接报错不发模型请求
        assert!(
            svc.start_article_novelty(topic.topic.id.clone(), aid.clone())
                .is_err()
        );

        let rev_before_rm = after_add.topic.revision;
        svc.remove_article_from_topic(&topic.topic.id, &aid)
            .expect("remove article");
        let after_rm = svc.get_topic(&topic.topic.id).expect("after rm");
        assert!(after_rm.note_ids.is_empty());
        assert!(
            after_rm.topic.revision > rev_before_rm,
            "移除文章应递增专题版本"
        );

        let stats = svc.get_profile_stats().expect("stats");
        assert_eq!(stats.articles, 1);
        assert_eq!(stats.verified_action_tasks, 1);

        let _ = std::fs::remove_dir_all(&dir);
    }

    /// 删除文章 / 笔记时，外键级联会悄悄移除专题成员；两条路径都必须同步递增专题版本，
    /// 否则「成员变了、版本没变」，基于旧快照生成的历史报告会被误认为仍然最新。
    #[test]
    fn deleting_member_article_or_note_bumps_topic_revision() {
        let dir = std::env::temp_dir().join(format!("atlas-topic-rev-{}", Uuid::now_v7()));
        std::fs::create_dir_all(&dir).expect("dir");
        let db = DbHandle::open(&dir).expect("db");
        let reading = Arc::new(ReadingService::new(db.clone(), EventBus::new()));
        let ai = Arc::new(AiService::new(&dir, db.clone()));
        let tasks = Arc::new(TaskManager::default());
        let reading_ai = Arc::new(ReadingAiService::new(
            db.clone(),
            Arc::clone(&ai),
            Arc::clone(&reading),
            Arc::clone(&tasks),
        ));
        let svc = ReadingLearningService::new(db.clone(), ai, reading_ai, tasks);
        let store = |n: char| {
            reading.store_extracted(ExtractedArticle {
                title: format!("文章{n}"),
                author: "作者".into(),
                source_url: format!("https://example.com/{n}"),
                source_domain: "example.com".into(),
                published_at: "2026-12-01".into(),
                content_hash: format!("h-{n}"),
                markdown: format!("正文{n}"),
                blocks: vec![ExtractedBlock {
                    block_id: "block_0001".into(),
                    seq: 1,
                    kind: ArticleBlockKind::Paragraph,
                    text: format!("正文{n}"),
                }],
                images: Vec::new(),
                skipped_images: 0,
                warnings: Vec::new(),
            })
        };
        let aid1 = store('1').expect("a1").article.article.id;
        let aid2 = store('2').expect("a2").article.article.id;
        let note = svc
            .create_reading_note(CreateReadingNoteInput {
                title: "笔记".into(),
                content_md: "内容".into(),
                note_kind: ReadingNoteKind::Note,
                tags: vec![],
                source_article_id: Some(aid1.clone()),
                source_block_id: Some("block_0001".into()),
                source_excerpt: Some("正文1".into()),
                source_turn_id: None,
            })
            .expect("note");
        let topic = svc
            .save_topic(SaveReadingTopicInput {
                id: None,
                title: "专题".into(),
                goal: String::new(),
                description: String::new(),
                archived: None,
                article_ids: Some(vec![aid1.clone(), aid2.clone()]),
            })
            .expect("topic");
        let tid = topic.topic.id.clone();
        svc.add_note_to_topic(&tid, &note.id).expect("add note");
        let rev0 = svc.get_topic(&tid).expect("topic").topic.revision;

        reading.delete_article(&aid1).expect("delete article");
        let after_article = svc.get_topic(&tid).expect("after article delete");
        assert_eq!(after_article.article_ids, vec![aid2]);
        assert!(
            after_article.topic.revision > rev0,
            "删除成员文章应递增专题版本"
        );

        KbService::new(db.clone(), EventBus::new())
            .delete_note(&note.id)
            .expect("delete note");
        let after_note = svc.get_topic(&tid).expect("after note delete");
        assert!(after_note.note_ids.is_empty());
        assert!(
            after_note.topic.revision > after_article.topic.revision,
            "删除成员笔记应递增专题版本"
        );

        let _ = std::fs::remove_dir_all(&dir);
    }
}
