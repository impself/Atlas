//! 阶段 D：阅读馆核心服务（文章导入保存、版本隔离、收藏、主动状态、删除影响预览与搜索同步）。

use std::{
    collections::HashMap,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

use rusqlite::{
    Connection, OptionalExtension, Row, Transaction, params, params_from_iter, types::Value,
};
use uuid::Uuid;

use crate::db::DbHandle;
use crate::domain::{
    error::{AppError, AppResult},
    event::{DomainEvent, EventBus},
    now_utc_rfc3339,
    reading::{
        Article, ArticleBlock, ArticleBlockKind, ArticleDetail, ArticleFilter, ArticleImage,
        ArticleReadingState, ArticleSort, ArticleSummary, ArticleVersionSummary,
        DeleteArticleImpact, ImportArticleResult, LibraryStats, ReadingStatus, SourceCount,
    },
};
use crate::services::{
    article_importer::{ExtractedArticle, ImportLimits, extract::import_from_url_with_cancel},
    asset_service::AssetService,
    search_indexer::{EntityType, SearchDoc, SearchIndexer},
    unknown_db_value,
};

const ARTICLE_COLUMNS: &str = "id, title, author, source_url, source_domain, published_at, content_hash, original_content_hash, markdown, image_count, created_at";

pub struct ReadingService {
    db: DbHandle,
    events: EventBus,
    assets: AssetService,
}

impl ReadingService {
    pub fn new(db: DbHandle, events: EventBus) -> Self {
        let assets = AssetService::new(db.clone());
        Self { db, events, assets }
    }

    /// 抓取公开 HTTPS 页面（微信/技术博客/文档站）并在单事务内保存文章、片段、图片与索引。
    pub fn save_from_url(&self, raw_url: &str) -> AppResult<ImportArticleResult> {
        self.save_from_url_with_cancel(raw_url, None)
    }

    /// 读取用户在 `reading_preferences` 中配置的导入限额，并在抓取与落盘前响应取消标志。
    pub fn save_from_url_with_cancel(
        &self,
        raw_url: &str,
        cancel: Option<&Arc<AtomicBool>>,
    ) -> AppResult<ImportArticleResult> {
        let limits = self.load_import_limits();
        let extracted = import_from_url_with_cancel(raw_url, &self.assets, &limits, cancel)?;
        if cancel.is_some_and(|c| c.load(Ordering::Relaxed)) {
            return Err(AppError::Cancelled("任务已取消".into()));
        }
        self.store_extracted(extracted)
    }

    fn load_import_limits(&self) -> ImportLimits {
        let mut limits = ImportLimits::default();
        let row = self.db.with_conn(|conn| {
            if !conn.table_exists(None, "reading_preferences")? {
                return Ok::<Option<(i64, i64, i64)>, AppError>(None);
            }
            conn.query_row(
                "SELECT max_article_chars, max_images, request_timeout_secs
                 FROM reading_preferences WHERE id = 1",
                [],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .optional()
            .map_err(AppError::from)
        });
        if let Ok(Some((max_chars, max_images, timeout_secs))) = row {
            limits.max_article_chars = max_chars.clamp(4_000, 500_000) as usize;
            limits.max_images = max_images.clamp(1, 40) as usize;
            limits.timeout = Duration::from_secs(timeout_secs.clamp(15, 600) as u64);
        }
        limits
    }

    /// 单事务落盘已提取的文章（若同 `(source_url, content_hash)` 已存在则直接复用，保留收藏/状态/历史分析）。
    pub fn store_extracted(&self, extracted: ExtractedArticle) -> AppResult<ImportArticleResult> {
        let skipped_images = extracted.skipped_images;
        let warnings = extracted.warnings;

        let (article_id, duplicated) = self.db.with_conn(|conn| {
            let tx = conn.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
            let existing: Option<String> = tx
                .query_row(
                    "SELECT id FROM articles WHERE source_url = ?1 AND content_hash = ?2",
                    params![&extracted.source_url, &extracted.content_hash],
                    |row| row.get(0),
                )
                .optional()?;
            if let Some(id) = existing {
                return Ok::<(String, bool), AppError>((id, true));
            }

            let id = Uuid::now_v7().to_string();
            let now = now_utc_rfc3339();
            tx.execute(
                "INSERT INTO articles (
                    id, title, author, source_url, source_domain, published_at,
                    content_hash, original_content_hash, markdown, image_count, created_at
                 ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, NULL, ?8, ?9, ?10)",
                params![
                    &id,
                    &extracted.title,
                    &extracted.author,
                    &extracted.source_url,
                    &extracted.source_domain,
                    &extracted.published_at,
                    &extracted.content_hash,
                    &extracted.markdown,
                    extracted.images.len() as i64,
                    &now,
                ],
            )?;
            for block in &extracted.blocks {
                tx.execute(
                    "INSERT INTO article_blocks (article_id, block_id, seq, kind, text)
                     VALUES (?1, ?2, ?3, ?4, ?5)",
                    params![
                        &id,
                        &block.block_id,
                        block.seq as i64,
                        block.kind.as_str(),
                        &block.text
                    ],
                )?;
            }
            for img in &extracted.images {
                tx.execute(
                    "INSERT INTO article_images (article_id, image_id, source_url, alt, mime, rel_path)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                    params![
                        &id,
                        &img.image_id,
                        &img.source_url,
                        &img.alt,
                        &img.mime,
                        &img.rel_path
                    ],
                )?;
            }
            tx.execute(
                "INSERT INTO article_reading_states (article_id, favorited_at, status, updated_at)
                 VALUES (?1, NULL, 'unread', ?2)",
                params![&id, &now],
            )?;
            let body = format!("{}\n{}\n{}", extracted.author, extracted.source_domain, extracted.markdown);
            SearchIndexer::upsert(
                &tx,
                SearchDoc {
                    entity_type: EntityType::Article,
                    entity_id: &id,
                    project_id: None,
                    title: &extracted.title,
                    updated_at: &now,
                    body: &body,
                },
            )?;
            tx.commit()?;
            Ok((id, false))
        })?;

        if !duplicated {
            self.events.publish(&DomainEvent::ArticleSaved {
                id: article_id.clone(),
            });
        }
        let detail = self.get_article(&article_id)?;
        Ok(ImportArticleResult {
            article: detail,
            duplicated,
            skipped_images,
            warnings,
        })
    }

    pub fn get_article(&self, id: &str) -> AppResult<ArticleDetail> {
        self.db.with_conn(|conn| fetch_article_detail(conn, id))
    }

    pub fn list_articles(&self, filter: ArticleFilter) -> AppResult<Vec<ArticleSummary>> {
        self.db.with_conn(|conn| {
            let has_analyses = conn.table_exists(None, "article_analyses")?;
            let has_class = conn.table_exists(None, "article_classifications")?;
            let has_tags = conn.table_exists(None, "article_tags")?;

            let mut clauses = Vec::new();
            let mut values: Vec<Value> = Vec::new();

            if filter.favorite_only.unwrap_or(false) {
                clauses.push("rs.favorited_at IS NOT NULL".to_owned());
            }
            if let Some(status) = filter.status {
                clauses.push("COALESCE(rs.status, 'unread') = ?".to_owned());
                values.push(Value::Text(status.as_str().to_owned()));
            }
            if filter.unanalyzed_only.unwrap_or(false) && has_analyses {
                clauses.push(
                    "NOT EXISTS (SELECT 1 FROM article_analyses an WHERE an.article_id = a.id)"
                        .to_owned(),
                );
            }
            if filter.uncategorized_only.unwrap_or(false) && has_class {
                clauses.push(
                    "NOT EXISTS (SELECT 1 FROM article_classifications ac WHERE ac.article_id = a.id)"
                        .to_owned(),
                );
            }
            if let Some(cat) = filter
                .category
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                && has_class
            {
                clauses.push(
                    "EXISTS (SELECT 1 FROM article_classifications ac WHERE ac.article_id = a.id AND ac.category = ?)"
                        .to_owned(),
                );
                values.push(Value::Text(cat.to_owned()));
            }
            if let Some(tag) = filter
                .tag
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                && has_tags
            {
                clauses.push(
                    "EXISTS (SELECT 1 FROM article_tags at WHERE at.article_id = a.id AND lower(at.tag) = lower(?))"
                        .to_owned(),
                );
                values.push(Value::Text(tag.to_owned()));
            }
            if let Some(verdict) = filter
                .verdict
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                && has_analyses
            {
                clauses.push(
                    "(SELECT an.reading_verdict FROM article_analyses an WHERE an.article_id = a.id ORDER BY an.created_at DESC LIMIT 1) = ?"
                        .to_owned(),
                );
                values.push(Value::Text(verdict.to_owned()));
            }
            if let Some(q) = filter.query.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
                for tok in q.split_whitespace() {
                    let pattern = format!("%{}%", escape_like(tok));
                    if has_tags {
                        clauses.push(
                            "(a.title LIKE ? ESCAPE '\\' OR a.author LIKE ? ESCAPE '\\' OR a.source_domain LIKE ? ESCAPE '\\'
                              OR EXISTS (SELECT 1 FROM article_tags at WHERE at.article_id = a.id AND at.tag LIKE ? ESCAPE '\\'))"
                                .to_owned(),
                        );
                        values.push(Value::Text(pattern.clone()));
                        values.push(Value::Text(pattern.clone()));
                        values.push(Value::Text(pattern.clone()));
                        values.push(Value::Text(pattern));
                    } else {
                        clauses.push(
                            "(a.title LIKE ? ESCAPE '\\' OR a.author LIKE ? ESCAPE '\\' OR a.source_domain LIKE ? ESCAPE '\\')"
                                .to_owned(),
                        );
                        values.push(Value::Text(pattern.clone()));
                        values.push(Value::Text(pattern.clone()));
                        values.push(Value::Text(pattern));
                    }
                }
            }

            let where_sql = if clauses.is_empty() {
                String::new()
            } else {
                format!("WHERE {}", clauses.join(" AND "))
            };
            let order_sql = match filter.sort.unwrap_or(ArticleSort::Newest) {
                ArticleSort::Newest => "ORDER BY a.created_at DESC, a.id ASC",
                ArticleSort::Oldest => "ORDER BY a.created_at ASC, a.id ASC",
                ArticleSort::Title => "ORDER BY a.title COLLATE NOCASE ASC, a.created_at DESC, a.id ASC",
            };

            let sql = format!(
                "SELECT a.id, a.title, a.author, a.source_url, a.source_domain, a.published_at,
                        a.content_hash, a.image_count, a.created_at,
                        rs.favorited_at, COALESCE(rs.status, 'unread') AS status,
                        (SELECT count(*) FROM articles v WHERE v.source_url = a.source_url) AS version_count
                 FROM articles a
                 LEFT JOIN article_reading_states rs ON rs.article_id = a.id
                 {where_sql} {order_sql}"
            );
            let mut stmt = conn.prepare(&sql)?;
            let mut items = stmt
                .query_map(params_from_iter(values), |row| {
                    let fav: Option<String> = row.get("favorited_at")?;
                    let raw_status: String = row.get("status")?;
                    let status = ReadingStatus::parse(&raw_status)
                        .ok_or_else(|| unknown_db_value("文章阅读状态", &raw_status))?;
                    Ok(ArticleSummary {
                        id: row.get("id")?,
                        title: row.get("title")?,
                        author: row.get("author")?,
                        source_url: row.get("source_url")?,
                        source_domain: row.get("source_domain")?,
                        published_at: row.get("published_at")?,
                        content_hash: row.get("content_hash")?,
                        image_count: row.get::<_, i64>("image_count")? as u32,
                        created_at: row.get("created_at")?,
                        is_favorite: fav.is_some(),
                        favorited_at: fav,
                        status,
                        version_count: row.get::<_, i64>("version_count")? as u32,
                        has_analysis: false,
                        reading_verdict: None,
                        category: None,
                        tags: Vec::new(),
                    })
                })?
                .collect::<Result<Vec<_>, _>>()?;

            // 批量回填最新分析建议、分类与标签（随阶段 E 建表自动生效）
            if has_analyses && !items.is_empty() {
                let mut map: HashMap<String, String> = HashMap::new();
                let mut st = conn.prepare(
                    "SELECT article_id, reading_verdict FROM article_analyses ORDER BY created_at ASC",
                )?;
                for r in st.query_map([], |row| {
                    Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
                })? {
                    let (aid, verdict) = r?;
                    map.insert(aid, verdict);
                }
                for item in &mut items {
                    if let Some(verdict) = map.remove(&item.id) {
                        item.has_analysis = true;
                        item.reading_verdict = Some(verdict);
                    }
                }
            }
            if has_class && !items.is_empty() {
                let mut cat_map: HashMap<String, String> = HashMap::new();
                let mut st = conn.prepare("SELECT article_id, category FROM article_classifications")?;
                for r in st.query_map([], |row| {
                    Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
                })? {
                    let (aid, cat) = r?;
                    cat_map.insert(aid, cat);
                }
                for item in &mut items {
                    item.category = cat_map.remove(&item.id);
                }
            }
            if has_tags && !items.is_empty() {
                let mut tags_map: HashMap<String, Vec<String>> = HashMap::new();
                let mut st = conn.prepare("SELECT article_id, tag FROM article_tags ORDER BY tag ASC")?;
                for r in st.query_map([], |row| {
                    Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
                })? {
                    let (aid, tag) = r?;
                    tags_map.entry(aid).or_default().push(tag);
                }
                for item in &mut items {
                    item.tags = tags_map.remove(&item.id).unwrap_or_default();
                }
            }

            Ok(items)
        })
    }

    pub fn get_library_stats(&self) -> AppResult<LibraryStats> {
        self.db.with_conn(|conn| {
            let total_articles: u32 =
                conn.query_row("SELECT count(*) FROM articles", [], |r| r.get::<_, i64>(0))? as u32;
            let favorite_count: u32 = conn.query_row(
                "SELECT count(*) FROM article_reading_states WHERE favorited_at IS NOT NULL",
                [],
                |r| r.get::<_, i64>(0),
            )? as u32;

            let analyzed_count: u32 = if conn.table_exists(None, "article_analyses")? {
                conn.query_row(
                    "SELECT count(DISTINCT article_id) FROM article_analyses",
                    [],
                    |r| r.get::<_, i64>(0),
                )? as u32
            } else {
                0
            };
            let categorized_count: u32 = if conn.table_exists(None, "article_classifications")? {
                conn.query_row(
                    "SELECT count(DISTINCT article_id) FROM article_classifications",
                    [],
                    |r| r.get::<_, i64>(0),
                )? as u32
            } else {
                0
            };

            let mut stmt = conn.prepare(
                "SELECT a.source_domain, count(*) AS cnt
                 FROM articles a
                 JOIN article_reading_states rs ON rs.article_id = a.id
                 WHERE rs.favorited_at IS NOT NULL
                 GROUP BY a.source_domain
                 ORDER BY cnt DESC, a.source_domain ASC
                 LIMIT 8",
            )?;
            let favorite_sources = stmt
                .query_map([], |row| {
                    Ok(SourceCount {
                        domain: row.get(0)?,
                        count: row.get::<_, i64>(1)? as u32,
                    })
                })?
                .collect::<Result<Vec<_>, _>>()?;

            Ok(LibraryStats {
                total_articles,
                favorite_count,
                unanalyzed_count: total_articles.saturating_sub(analyzed_count),
                uncategorized_count: total_articles.saturating_sub(categorized_count),
                analyzed_count,
                favorite_sources,
            })
        })
    }

    pub fn set_favorite(&self, article_id: &str, favorite: bool) -> AppResult<ArticleReadingState> {
        let now = now_utc_rfc3339();
        let state = self.db.with_conn(|conn| {
            let tx = conn.transaction()?;
            ensure_article_exists(&tx, article_id)?;
            let fav_val = favorite.then_some(now.as_str());
            tx.execute(
                "INSERT INTO article_reading_states (article_id, favorited_at, status, updated_at)
                 VALUES (?1, ?2, 'unread', ?3)
                 ON CONFLICT(article_id) DO UPDATE SET favorited_at = excluded.favorited_at, updated_at = excluded.updated_at",
                params![article_id, fav_val, &now],
            )?;
            let state = fetch_reading_state(&tx, article_id)?;
            tx.commit()?;
            Ok::<_, AppError>(state)
        })?;
        self.events.publish(&DomainEvent::ArticleUpdated {
            id: article_id.to_owned(),
        });
        Ok(state)
    }

    pub fn set_reading_status(
        &self,
        article_id: &str,
        status: ReadingStatus,
    ) -> AppResult<ArticleReadingState> {
        let now = now_utc_rfc3339();
        let state = self.db.with_conn(|conn| {
            let tx = conn.transaction()?;
            ensure_article_exists(&tx, article_id)?;
            tx.execute(
                "INSERT INTO article_reading_states (article_id, favorited_at, status, updated_at)
                 VALUES (?1, NULL, ?2, ?3)
                 ON CONFLICT(article_id) DO UPDATE SET status = excluded.status, updated_at = excluded.updated_at",
                params![article_id, status.as_str(), &now],
            )?;
            let state = fetch_reading_state(&tx, article_id)?;
            tx.commit()?;
            Ok::<_, AppError>(state)
        })?;
        self.events.publish(&DomainEvent::ArticleUpdated {
            id: article_id.to_owned(),
        });
        Ok(state)
    }

    pub fn get_delete_impact(&self, article_id: &str) -> AppResult<DeleteArticleImpact> {
        self.db.with_conn(|conn| {
            let article = fetch_article(conn, article_id)?;
            let other_version_count: u32 = conn.query_row(
                "SELECT count(*) FROM articles WHERE source_url = ?1 AND id <> ?2",
                params![&article.source_url, &article.id],
                |r| r.get::<_, i64>(0),
            )? as u32;
            let analysis_count =
                count_if_table(conn, "article_analyses", "article_id", article_id)?;
            let chat_turn_count =
                count_if_table(conn, "article_chat_turns", "article_id", article_id)?;
            let memory_count =
                count_if_table(conn, "article_chat_memories", "article_id", article_id)?;
            let topic_link_count =
                count_if_table(conn, "topic_articles", "article_id", article_id)?;
            let preserved_note_count =
                if conn.column_exists(None, "kb_notes", "source_article_id")? {
                    conn.query_row(
                        "SELECT count(*) FROM kb_notes WHERE source_article_id = ?1",
                        params![article_id],
                        |r| r.get::<_, i64>(0),
                    )? as u32
                } else {
                    0
                };

            Ok(DeleteArticleImpact {
                article_id: article.id,
                title: article.title,
                content_hash: article.content_hash,
                other_version_count,
                image_count: article.image_count,
                analysis_count,
                chat_turn_count,
                memory_count,
                topic_link_count,
                preserved_note_count,
            })
        })
    }

    /// 删除指定文章版本，级联清理其片段/图片记录/状态/分析/对话/记忆/索引；保留独立笔记摘录并标记来源已删除。
    pub fn delete_article(&self, article_id: &str) -> AppResult<()> {
        self.db.with_conn(|conn| {
            let tx = conn.transaction()?;
            ensure_article_exists(&tx, article_id)?;
            tx.execute(
                "DELETE FROM entity_links
                 WHERE (source_type = 'article' AND source_id = ?1)
                    OR (target_type = 'article' AND target_id = ?1)",
                params![article_id],
            )?;
            // 保留独立阅读笔记及其来源标题/链接/摘录快照，但清空已失效的原文 ID 防止跳转到「文章不存在」
            if tx.table_exists(None, "kb_notes")? {
                tx.execute(
                    "UPDATE kb_notes SET source_article_id = NULL WHERE source_article_id = ?1",
                    params![article_id],
                )?;
            }
            if tx.table_exists(None, "topic_articles")? {
                tx.execute(
                    "UPDATE reading_topics SET revision = revision + 1, updated_at = ?2
                     WHERE id IN (SELECT topic_id FROM topic_articles WHERE article_id = ?1)",
                    params![article_id, now_utc_rfc3339()],
                )?;
            }
            SearchIndexer::delete(&tx, EntityType::Article, article_id)?;
            tx.execute("DELETE FROM articles WHERE id = ?1", params![article_id])?;
            tx.commit()?;
            Ok::<_, AppError>(())
        })?;
        self.events.publish(&DomainEvent::ArticleDeleted {
            id: article_id.to_owned(),
        });
        Ok(())
    }
}

/// 供 `SearchService::rebuild_index` 使用的批量文章索引入口。
pub(crate) fn index_all_articles(tx: &Transaction<'_>) -> AppResult<u32> {
    if !tx.table_exists(None, "articles")? {
        return Ok(0);
    }
    let mut tags_map: HashMap<String, Vec<String>> = HashMap::new();
    if tx.table_exists(None, "article_tags")? {
        let mut st = tx.prepare("SELECT article_id, tag FROM article_tags")?;
        for r in st.query_map([], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
        })? {
            let (aid, tag) = r?;
            tags_map.entry(aid).or_default().push(tag);
        }
    }
    let mut stmt =
        tx.prepare("SELECT id, title, author, source_domain, markdown, created_at FROM articles")?;
    let rows = stmt
        .query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, String>(3)?,
                row.get::<_, String>(4)?,
                row.get::<_, String>(5)?,
            ))
        })?
        .collect::<Result<Vec<_>, _>>()?;
    let mut total = 0u32;
    for (id, title, author, domain, markdown, created_at) in &rows {
        let tags = tags_map
            .remove(id)
            .map(|list| list.join(" "))
            .unwrap_or_default();
        let body = format!("{author}\n{domain}\n{tags}\n{markdown}");
        SearchIndexer::insert_fresh(
            tx,
            SearchDoc {
                entity_type: EntityType::Article,
                entity_id: id,
                project_id: None,
                title,
                updated_at: created_at,
                body: &body,
            },
        )?;
        total += 1;
    }
    Ok(total)
}

fn ensure_article_exists(conn: &Connection, id: &str) -> AppResult<()> {
    let exists: Option<i64> = conn
        .query_row("SELECT 1 FROM articles WHERE id = ?1", params![id], |r| {
            r.get(0)
        })
        .optional()?;
    if exists.is_none() {
        return Err(AppError::NotFound(format!("文章不存在: {id}")));
    }
    Ok(())
}

fn count_if_table(conn: &Connection, table: &str, col: &str, val: &str) -> AppResult<u32> {
    if !conn.table_exists(None, table)? {
        return Ok(0);
    }
    Ok(conn.query_row(
        &format!("SELECT count(*) FROM {table} WHERE {col} = ?1"),
        params![val],
        |r| r.get::<_, i64>(0),
    )? as u32)
}

pub(crate) fn fetch_article(conn: &Connection, id: &str) -> AppResult<Article> {
    conn.query_row(
        &format!("SELECT {ARTICLE_COLUMNS} FROM articles WHERE id = ?1"),
        params![id],
        row_to_article,
    )
    .optional()?
    .ok_or_else(|| AppError::NotFound(format!("文章不存在: {id}")))
}

fn fetch_reading_state(conn: &Connection, article_id: &str) -> AppResult<ArticleReadingState> {
    conn.query_row(
        "SELECT article_id, favorited_at, status, updated_at FROM article_reading_states WHERE article_id = ?1",
        params![article_id],
        |row| {
            let raw_status: String = row.get("status")?;
            let status = ReadingStatus::parse(&raw_status)
                .ok_or_else(|| unknown_db_value("文章阅读状态", &raw_status))?;
            Ok(ArticleReadingState {
                article_id: row.get("article_id")?,
                favorited_at: row.get("favorited_at")?,
                status,
                updated_at: row.get("updated_at")?,
            })
        },
    )
    .optional()
    .map(|opt| {
        opt.unwrap_or_else(|| ArticleReadingState {
            article_id: article_id.to_owned(),
            favorited_at: None,
            status: ReadingStatus::Unread,
            updated_at: String::new(),
        })
    })
    .map_err(AppError::from)
}

pub(crate) fn fetch_article_detail(conn: &Connection, id: &str) -> AppResult<ArticleDetail> {
    let article = fetch_article(conn, id)?;
    let mut b_stmt = conn.prepare(
        "SELECT article_id, block_id, seq, kind, text
         FROM article_blocks WHERE article_id = ?1 ORDER BY seq ASC",
    )?;
    let blocks = b_stmt
        .query_map(params![id], |row| {
            let raw_kind: String = row.get("kind")?;
            let kind = ArticleBlockKind::parse(&raw_kind)
                .ok_or_else(|| unknown_db_value("文章片段类型", &raw_kind))?;
            Ok(ArticleBlock {
                article_id: row.get("article_id")?,
                block_id: row.get("block_id")?,
                seq: row.get::<_, i64>("seq")? as u32,
                kind,
                text: row.get("text")?,
            })
        })?
        .collect::<Result<Vec<_>, _>>()?;

    let mut i_stmt = conn.prepare(
        "SELECT article_id, image_id, source_url, alt, mime, rel_path
         FROM article_images WHERE article_id = ?1 ORDER BY image_id ASC",
    )?;
    let images = i_stmt
        .query_map(params![id], |row| {
            Ok(ArticleImage {
                article_id: row.get("article_id")?,
                image_id: row.get("image_id")?,
                source_url: row.get("source_url")?,
                alt: row.get("alt")?,
                mime: row.get("mime")?,
                rel_path: row.get("rel_path")?,
            })
        })?
        .collect::<Result<Vec<_>, _>>()?;

    let reading_state = fetch_reading_state(conn, id)?;
    let mut v_stmt = conn.prepare(
        "SELECT id, content_hash, title, created_at
         FROM articles WHERE source_url = ?1 ORDER BY created_at DESC, id ASC",
    )?;
    let versions = v_stmt
        .query_map(params![&article.source_url], |row| {
            Ok(ArticleVersionSummary {
                id: row.get(0)?,
                content_hash: row.get(1)?,
                title: row.get(2)?,
                created_at: row.get(3)?,
            })
        })?
        .collect::<Result<Vec<_>, _>>()?;

    Ok(ArticleDetail {
        article,
        blocks,
        images,
        reading_state,
        versions,
    })
}

fn row_to_article(row: &Row<'_>) -> rusqlite::Result<Article> {
    Ok(Article {
        id: row.get("id")?,
        title: row.get("title")?,
        author: row.get("author")?,
        source_url: row.get("source_url")?,
        source_domain: row.get("source_domain")?,
        published_at: row.get("published_at")?,
        content_hash: row.get("content_hash")?,
        original_content_hash: row.get("original_content_hash")?,
        markdown: row.get("markdown")?,
        image_count: row.get::<_, i64>("image_count")? as u32,
        created_at: row.get("created_at")?,
    })
}

fn escape_like(token: &str) -> String {
    let mut out = String::with_capacity(token.len());
    for ch in token.chars() {
        if matches!(ch, '\\' | '%' | '_') {
            out.push('\\');
        }
        out.push(ch);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::services::article_importer::ExtractedImage;
    use crate::services::article_importer::html_dom::ExtractedBlock;
    use crate::services::search_service::SearchService;

    fn sample_extracted(url: &str, hash: &str, title: &str, md: &str) -> ExtractedArticle {
        ExtractedArticle {
            title: title.to_owned(),
            author: "作者甲".to_owned(),
            source_url: url.to_owned(),
            source_domain: "example.com".to_owned(),
            published_at: "2026-12-01".to_owned(),
            content_hash: hash.to_owned(),
            markdown: md.to_owned(),
            blocks: vec![ExtractedBlock {
                block_id: "block_0001".to_owned(),
                seq: 1,
                kind: ArticleBlockKind::Paragraph,
                text: md.to_owned(),
            }],
            images: Vec::new(),
            skipped_images: 0,
            warnings: Vec::new(),
        }
    }

    struct TempDb {
        dir: std::path::PathBuf,
        db: DbHandle,
    }

    impl TempDb {
        fn new(label: &str) -> Self {
            let dir =
                std::env::temp_dir().join(format!("atlas-reading-{label}-{}", Uuid::now_v7()));
            std::fs::create_dir_all(&dir).expect("temp dir");
            let db = DbHandle::open(&dir).expect("db");
            Self { dir, db }
        }
    }

    impl Drop for TempDb {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.dir);
        }
    }

    #[test]
    fn reimport_preserves_state_and_distinct_versions_stay_isolated() {
        let env = TempDb::new("reimport");
        let db = env.db.clone();
        let events = EventBus::new();
        let reading = ReadingService::new(db.clone(), events);
        let search = SearchService::new(db.clone());

        let url = "https://example.com/posts/rust-wal";
        let v1 = reading
            .store_extracted(sample_extracted(
                url,
                "hash-v1",
                "WAL 第一版",
                "SQLite WAL 与并发控制正文",
            ))
            .expect("save v1");
        assert!(!v1.duplicated);
        let id_v1 = v1.article.article.id.clone();

        reading.set_favorite(&id_v1, true).expect("favorite v1");
        reading
            .set_reading_status(&id_v1, ReadingStatus::Reading)
            .expect("status v1");

        // 同链接同指纹再次导入应直接复用，不重置收藏与状态
        let dup = reading
            .store_extracted(sample_extracted(
                url,
                "hash-v1",
                "WAL 第一版",
                "SQLite WAL 与并发控制正文",
            ))
            .expect("reimport v1");
        assert!(dup.duplicated);
        assert_eq!(dup.article.article.id, id_v1);
        assert!(dup.article.reading_state.favorited_at.is_some());
        assert_eq!(dup.article.reading_state.status, ReadingStatus::Reading);

        // 同链接新指纹生成独立版本，各自拥有 block_0001 与状态
        let v2 = reading
            .store_extracted(sample_extracted(
                url,
                "hash-v2",
                "WAL 第二版",
                "SQLite WAL 进阶章节与快照恢复",
            ))
            .expect("save v2");
        assert!(!v2.duplicated);
        let id_v2 = v2.article.article.id.clone();
        assert_ne!(id_v1, id_v2);
        assert_eq!(v2.article.versions.len(), 2);
        assert_eq!(v2.article.reading_state.status, ReadingStatus::Unread);

        // 搜索应命中文章并支持全量重建
        assert_eq!(search.search("进阶章节", None).expect("search").len(), 1);
        let rebuilt = search.rebuild_index().expect("rebuild");
        assert!(rebuilt.indexed_count >= 2);
        assert_eq!(
            search
                .search("进阶章节", None)
                .expect("search after rebuild")
                .len(),
            1
        );

        // 删除影响预览与指定版本删除（保留另一版本）
        let impact = reading.get_delete_impact(&id_v1).expect("impact");
        assert_eq!(impact.article_id, id_v1);
        assert_eq!(impact.other_version_count, 1);

        reading.delete_article(&id_v1).expect("delete v1");
        assert!(reading.get_article(&id_v1).is_err());
        let remaining = reading.get_article(&id_v2).expect("v2 survives");
        assert_eq!(remaining.versions.len(), 1);
        assert!(
            search
                .search("并发控制", None)
                .expect("v1 unindexed")
                .is_empty()
        );
        assert_eq!(
            search
                .search("进阶章节", None)
                .expect("v2 still indexed")
                .len(),
            1
        );

        let stats = reading.get_library_stats().expect("stats");
        assert_eq!(stats.total_articles, 1);
        assert_eq!(stats.favorite_count, 0);
        assert_eq!(stats.unanalyzed_count, 1);
    }

    #[test]
    fn shared_image_assets_are_protected_until_unreferenced() {
        let env = TempDb::new("asset");
        let db = env.db.clone();
        let events = EventBus::new();
        let reading = ReadingService::new(db.clone(), events);
        let assets = AssetService::new(db.clone());

        // 最小合法 1x1 PNG
        let png_bytes: &[u8] = &[
            0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x48,
            0x44, 0x52, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00,
            0x00, 0x1f, 0x15, 0xc4, 0x89, 0x00, 0x00, 0x00, 0x0a, 0x49, 0x44, 0x41, 0x54, 0x78,
            0x9c, 0x63, 0x00, 0x01, 0x00, 0x00, 0x05, 0x00, 0x01, 0x0d, 0x0a, 0x2d, 0xb4, 0x00,
            0x00, 0x00, 0x00, 0x49, 0x45, 0x4e, 0x44, 0xae, 0x42, 0x60, 0x82,
        ];
        let (rel1, mime, _) = assets
            .save_image_checked(png_bytes, Some("png"), 5 * 1024 * 1024, 25_000_000)
            .expect("save png 1");
        let (rel2, _, _) = assets
            .save_image_checked(png_bytes, Some("png"), 5 * 1024 * 1024, 25_000_000)
            .expect("save png 2");
        assert_eq!(rel1, rel2, "共享图片应只保存一份");

        let mut a1 = sample_extracted(
            "https://example.com/a",
            "h1",
            "文章一",
            &format!("正文 ![图]({rel1})"),
        );
        a1.images.push(ExtractedImage {
            image_id: "img_0001".into(),
            source_url: "https://example.com/1.png".into(),
            alt: "图".into(),
            mime: mime.into(),
            rel_path: rel1.clone(),
        });
        let r1 = reading.store_extracted(a1).expect("store a1");

        let mut a2 = sample_extracted(
            "https://example.com/b",
            "h2",
            "文章二",
            &format!("正文二 ![图]({rel1})"),
        );
        a2.images.push(ExtractedImage {
            image_id: "img_0001".into(),
            source_url: "https://example.com/1.png".into(),
            alt: "图".into(),
            mime: mime.into(),
            rel_path: rel1.clone(),
        });
        let r2 = reading.store_extracted(a2).expect("store a2");

        // 删除一篇文章后图片仍被第二篇引用，不应成为孤儿
        reading
            .delete_article(&r1.article.article.id)
            .expect("del a1");
        assert!(assets.scan_orphans().expect("orphans").is_empty());

        // 删除全部引用后可被识别为孤儿
        reading
            .delete_article(&r2.article.article.id)
            .expect("del a2");
        assert_eq!(assets.scan_orphans().expect("orphans 2").len(), 1);
    }

    #[test]
    fn list_articles_filters_by_verdict_and_delete_nulls_note_source_link() {
        let env = TempDb::new("verdict-and-note");
        let db = env.db.clone();
        let reading = ReadingService::new(db.clone(), EventBus::new());

        let saved_read = reading
            .store_extracted(sample_extracted(
                "https://example.com/read-it",
                "hv1",
                "推荐阅读文章",
                "值得深入阅读的正文",
            ))
            .expect("saved read");
        let id_read = saved_read.article.article.id.clone();

        let saved_plain = reading
            .store_extracted(sample_extracted(
                "https://example.com/plain",
                "hv2",
                "无报告文章",
                "尚未分析的正文",
            ))
            .expect("saved plain");
        let id_plain = saved_plain.article.article.id.clone();

        // 无报告时列表查询应正常运行（覆盖 reading_verdict 字段回归）
        let all_before = reading
            .list_articles(ArticleFilter::default())
            .expect("list without analyses");
        assert_eq!(all_before.len(), 2);

        // 插入一条阅读建议报告与一条关联阅读笔记
        let now = now_utc_rfc3339();
        db.with_conn(|c| {
            c.execute(
                "INSERT INTO article_analyses (
                    id, article_id, content_hash, mode, reading_verdict, reason, markdown,
                    evidence_json, assessment_json, classification_json, reading_context_json,
                    model_name, image_count, created_at
                 ) VALUES ('an-1', ?1, 'hv1', 'card', 'read', '质量高', '报告正文', '[]', '{}', '{}', '{}', 'm1', 0, ?2)",
                params![&id_read, &now],
            )?;
            c.execute(
                "INSERT INTO kb_notes (
                    id, folder_id, title, content_md, is_favorite, note_kind,
                    source_article_id, source_content_hash, source_url, source_title,
                    source_block_id, source_turn_id, source_excerpt, source_question,
                    tags_json, completed, revision, created_at, updated_at
                 ) VALUES ('note-1', NULL, '阅读摘记', '我的理解', 0, 'note', ?1, 'hv1', 'https://example.com/read-it', '推荐阅读文章', 'block_0001', '', '值得深入阅读', '', '[]', 0, 1, ?2, ?2)",
                params![&id_read, &now],
            )?;
            Ok::<_, AppError>(())
        })
        .expect("seed analysis and note");

        let filtered = reading
            .list_articles(ArticleFilter {
                verdict: Some("read".into()),
                ..ArticleFilter::default()
            })
            .expect("filter by verdict");
        assert_eq!(filtered.len(), 1);
        assert_eq!(filtered[0].id, id_read);
        assert_eq!(filtered[0].reading_verdict.as_deref(), Some("read"));

        let unanalyzed_res = reading
            .list_articles(ArticleFilter {
                verdict: Some("skip".into()),
                ..ArticleFilter::default()
            })
            .expect("filter non-matching verdict");
        assert!(unanalyzed_res.is_empty());

        // 删除原文后关联笔记必须保留标题/摘录快照并将 source_article_id 置空
        reading.delete_article(&id_read).expect("delete article");
        let (src_aid, excerpt, title): (Option<String>, String, String) = db
            .with_conn(|c| {
                c.query_row(
                    "SELECT source_article_id, source_excerpt, source_title FROM kb_notes WHERE id = 'note-1'",
                    [],
                    |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
                )
                .map_err(AppError::from)
            })
            .expect("check surviving note");
        assert_eq!(src_aid, None);
        assert_eq!(excerpt, "值得深入阅读");
        assert_eq!(title, "推荐阅读文章");

        let remaining = reading
            .list_articles(ArticleFilter::default())
            .expect("remaining list");
        assert_eq!(remaining.len(), 1);
        assert_eq!(remaining[0].id, id_plain);
    }
}
