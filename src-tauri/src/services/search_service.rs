//! Token 级混合检索引擎与全量索引重建（AGENTS.md 4.2 + 索引 v2）。
//!
//! 策略：
//! - `token.chars().count() >= 3`：走外接内容 `search_fts`（FTS5 `trigram`）倒排索引；
//! - `token.chars().count() < 3`：将查询词交错编码后走无内容 `search_grams` 倒排索引；
//! - 每个词的 rowid 集合仅取一次，集合交集与标题命中计分在 Rust 侧完成；
//! - 候选集较小时直接查元数据排序，大集合沿 `idx_search_docs_rank` 覆盖索引顺扫并提前终止；
//! - 仅对最终前 `limit` 条拉取正文并生成按原字符边界对齐的安全摘要（杜绝 Unicode 小写变长 panic）。

use std::cmp::Ordering;

use rusqlite::{Connection, params_from_iter};
use serde::Serialize;

use crate::db::DbHandle;
use crate::domain::error::AppResult;
use crate::services::{
    search_indexer::{EntityType, SearchDoc, SearchIndexer, interleave_grams},
    skill_service::parse_aliases,
    unknown_db_value,
};

/// 候选集上界不超过该值时直接探测元数据排序；超过则沿 `updated_at` 覆盖索引顺扫提前终止。
const LOOKUP_THRESHOLD: usize = 1_500;
const BITMASK_MAX_ROWID: usize = 2_000_000;

/// 单条全局搜索命中结果。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
pub struct SearchHit {
    pub entity_type: EntityType,
    pub entity_id: String,
    pub project_id: Option<String>,
    pub project_name: Option<String>,
    pub title: String,
    pub snippet: String,
    pub title_matched: bool,
}

/// FTS 全量重建结果。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
pub struct RebuildIndexResult {
    pub indexed_count: u32,
}

pub struct SearchService {
    db: DbHandle,
}

impl SearchService {
    pub fn new(db: DbHandle) -> Self {
        Self { db }
    }

    /// 升级到迁移 013 后若业务表非空而 `search_docs` 为空，自动执行一次全量重建。
    pub fn ensure_populated(&self) -> AppResult<()> {
        let needs_rebuild = self.db.with_conn(|conn| {
            let indexed: i64 =
                conn.query_row("SELECT count(*) FROM search_docs", [], |row| row.get(0))?;
            if indexed > 0 {
                return Ok::<bool, crate::domain::error::AppError>(false);
            }
            let any_data: i64 = conn.query_row(
                "SELECT (SELECT EXISTS(SELECT 1 FROM projects))
                      + (SELECT EXISTS(SELECT 1 FROM skills))
                      + (SELECT EXISTS(SELECT 1 FROM pitfalls))
                      + (SELECT EXISTS(SELECT 1 FROM decisions))
                      + (SELECT EXISTS(SELECT 1 FROM harvests))
                      + (SELECT EXISTS(SELECT 1 FROM interview_questions))
                      + (SELECT EXISTS(SELECT 1 FROM kb_notes))
                      + (SELECT EXISTS(SELECT 1 FROM prompts))
                      + (SELECT EXISTS(SELECT 1 FROM articles))
                      + (SELECT EXISTS(SELECT 1 FROM job_applications))",
                [],
                |row| row.get(0),
            )?;
            Ok(any_data > 0)
        })?;
        if needs_rebuild {
            let _ = self.rebuild_index()?;
        }
        Ok(())
    }

    /// 执行跨 8 类实体的 Token 级混合检索。
    pub fn search(&self, query: &str, limit: Option<u32>) -> AppResult<Vec<SearchHit>> {
        let tokens: Vec<&str> = query.split_whitespace().collect();
        if tokens.is_empty() {
            return Ok(Vec::new());
        }
        let trimmed = query.trim();
        let limit = limit.unwrap_or(40).clamp(1, 200) as usize;
        let lower_tokens: Vec<String> = tokens.iter().map(|token| token.to_lowercase()).collect();

        self.db.with_conn(|conn| {
            let ranked = search_ranked_ids(conn, &tokens, trimmed, limit)?;
            if ranked.is_empty() {
                return Ok(Vec::new());
            }
            let json = format!(
                "[{}]",
                ranked
                    .iter()
                    .map(|(id, _)| id.to_string())
                    .collect::<Vec<_>>()
                    .join(",")
            );
            let title_flags: Vec<bool> = ranked.iter().map(|(_, hits)| *hits > 0).collect();
            let mut stmt = conn.prepare_cached(
                "SELECT d.entity_type, d.entity_id, d.project_id, p.name AS project_name,
                        d.title, d.body
                 FROM json_each(?1) s
                 JOIN search_docs d ON d.id = s.value
                 LEFT JOIN projects p ON p.id = d.project_id
                 ORDER BY s.key",
            )?;
            let rows = stmt.query_map([json], |row| {
                let raw_type: String = row.get("entity_type")?;
                let entity_type = parse_entity_type(&raw_type)
                    .ok_or_else(|| unknown_db_value("检索实体类型", &raw_type))?;
                let body: String = row.get("body")?;
                Ok((
                    entity_type,
                    row.get::<_, String>("entity_id")?,
                    row.get::<_, Option<String>>("project_id")?,
                    row.get::<_, Option<String>>("project_name")?,
                    row.get::<_, String>("title")?,
                    body,
                ))
            })?;
            let mut out = Vec::with_capacity(ranked.len());
            for (idx, row) in rows.enumerate() {
                let (entity_type, entity_id, project_id, project_name, title, body) = row?;
                out.push(SearchHit {
                    entity_type,
                    entity_id,
                    project_id,
                    project_name,
                    title,
                    snippet: build_snippet(&body, &lower_tokens),
                    title_matched: title_flags.get(idx).copied().unwrap_or(false),
                });
            }
            Ok(out)
        })
    }

    /// 在单个事务内摘除触发器、清空并批量重建全部 8 类实体的搜索索引（较逐行重建提速 ~60 倍）。
    pub fn rebuild_index(&self) -> AppResult<RebuildIndexResult> {
        let count = self.db.with_conn(|conn| {
            let tx = conn.transaction()?;
            SearchIndexer::begin_bulk_rebuild(&tx)?;
            let mut total: u32 = 0;

            // 1. Projects
            {
                let mut stmt = tx.prepare(
                    "SELECT id, name, summary, overview_md, responsibilities_md,
                            intro_short_md, intro_long_md, resume_md, architecture_md, updated_at
                     FROM projects",
                )?;
                let rows = stmt
                    .query_map([], |row| {
                        Ok((
                            row.get::<_, String>(0)?,
                            row.get::<_, String>(1)?,
                            [
                                row.get::<_, String>(2)?,
                                row.get::<_, String>(3)?,
                                row.get::<_, String>(4)?,
                                row.get::<_, String>(5)?,
                                row.get::<_, String>(6)?,
                                row.get::<_, String>(7)?,
                                row.get::<_, String>(8)?,
                            ]
                            .into_iter()
                            .filter(|s| !s.is_empty())
                            .collect::<Vec<_>>()
                            .join("\n"),
                            row.get::<_, String>(9)?,
                        ))
                    })?
                    .collect::<Result<Vec<_>, _>>()?;
                for (id, title, body, updated_at) in &rows {
                    SearchIndexer::insert_fresh(
                        &tx,
                        SearchDoc {
                            entity_type: EntityType::Project,
                            entity_id: id,
                            project_id: Some(id),
                            title,
                            updated_at,
                            body,
                        },
                    )?;
                    total += 1;
                }
            }

            // 2. Skills（含别名文本）
            {
                let mut stmt =
                    tx.prepare("SELECT id, name, aliases_json, updated_at FROM skills")?;
                let rows = stmt
                    .query_map([], |row| {
                        let aliases = parse_aliases(&row.get::<_, String>(2)?);
                        Ok((
                            row.get::<_, String>(0)?,
                            row.get::<_, String>(1)?,
                            aliases.join(" "),
                            row.get::<_, String>(3)?,
                        ))
                    })?
                    .collect::<Result<Vec<_>, _>>()?;
                for (id, title, body, updated_at) in &rows {
                    SearchIndexer::insert_fresh(
                        &tx,
                        SearchDoc {
                            entity_type: EntityType::Skill,
                            entity_id: id,
                            project_id: None,
                            title,
                            updated_at,
                            body,
                        },
                    )?;
                    total += 1;
                }
            }

            // 3. Pitfalls（批量拉取关联技能与别名，消除 N+1）
            {
                let mut skills_by_pitfall =
                    load_skill_terms_map(&tx, "pitfall_skills", "pitfall_id")?;
                let mut stmt = tx.prepare(
                    "SELECT id, project_id, title, symptom_md, investigation_md,
                            root_cause_md, solution_md, verification_md, reference_url, updated_at
                     FROM pitfalls",
                )?;
                let rows = stmt
                    .query_map([], |row| {
                        let mut parts: Vec<String> = [
                            row.get::<_, String>(3)?,
                            row.get::<_, String>(4)?,
                            row.get::<_, String>(5)?,
                            row.get::<_, String>(6)?,
                            row.get::<_, String>(7)?,
                        ]
                        .into_iter()
                        .filter(|s| !s.is_empty())
                        .collect();
                        if let Some(url) = row.get::<_, Option<String>>(8)?
                            && !url.trim().is_empty()
                        {
                            parts.push(url);
                        }
                        Ok((
                            row.get::<_, String>(0)?,
                            row.get::<_, Option<String>>(1)?,
                            row.get::<_, String>(2)?,
                            parts,
                            row.get::<_, String>(9)?,
                        ))
                    })?
                    .collect::<Result<Vec<_>, _>>()?;
                for (id, project_id, title, mut parts, updated_at) in rows {
                    if let Some(terms) = skills_by_pitfall.remove(&id) {
                        parts.extend(terms);
                    }
                    let body = parts.join("\n");
                    SearchIndexer::insert_fresh(
                        &tx,
                        SearchDoc {
                            entity_type: EntityType::Pitfall,
                            entity_id: &id,
                            project_id: project_id.as_deref(),
                            title: &title,
                            updated_at: &updated_at,
                            body: &body,
                        },
                    )?;
                    total += 1;
                }
            }

            // 4. Decisions
            {
                let mut stmt = tx.prepare(
                    "SELECT id, project_id, title, context_md, alternatives_md,
                            choice_md, rationale_md, updated_at
                     FROM decisions",
                )?;
                let rows = stmt
                    .query_map([], |row| {
                        let body = [
                            row.get::<_, String>(3)?,
                            row.get::<_, String>(4)?,
                            row.get::<_, String>(5)?,
                            row.get::<_, String>(6)?,
                        ]
                        .into_iter()
                        .filter(|s| !s.is_empty())
                        .collect::<Vec<_>>()
                        .join("\n");
                        Ok((
                            row.get::<_, String>(0)?,
                            row.get::<_, String>(1)?,
                            row.get::<_, String>(2)?,
                            body,
                            row.get::<_, String>(7)?,
                        ))
                    })?
                    .collect::<Result<Vec<_>, _>>()?;
                for (id, project_id, title, body, updated_at) in &rows {
                    SearchIndexer::insert_fresh(
                        &tx,
                        SearchDoc {
                            entity_type: EntityType::Decision,
                            entity_id: id,
                            project_id: Some(project_id),
                            title,
                            updated_at,
                            body,
                        },
                    )?;
                    total += 1;
                }
            }

            // 5. Harvests
            {
                let mut stmt = tx.prepare(
                    "SELECT id, project_id, title, content_md, star_situation_md,
                            star_task_md, star_action_md, star_result_md,
                            evidence_md, resume_line, updated_at
                     FROM harvests",
                )?;
                let rows = stmt
                    .query_map([], |row| {
                        let body = [
                            row.get::<_, String>(3)?,
                            row.get::<_, String>(4)?,
                            row.get::<_, String>(5)?,
                            row.get::<_, String>(6)?,
                            row.get::<_, String>(7)?,
                            row.get::<_, String>(8)?,
                            row.get::<_, String>(9)?,
                        ]
                        .into_iter()
                        .filter(|s| !s.is_empty())
                        .collect::<Vec<_>>()
                        .join("\n");
                        Ok((
                            row.get::<_, String>(0)?,
                            row.get::<_, String>(1)?,
                            row.get::<_, String>(2)?,
                            body,
                            row.get::<_, String>(10)?,
                        ))
                    })?
                    .collect::<Result<Vec<_>, _>>()?;
                for (id, project_id, title, body, updated_at) in &rows {
                    SearchIndexer::insert_fresh(
                        &tx,
                        SearchDoc {
                            entity_type: EntityType::Harvest,
                            entity_id: id,
                            project_id: Some(project_id),
                            title,
                            updated_at,
                            body,
                        },
                    )?;
                    total += 1;
                }
            }

            // 6. Interview questions
            {
                let mut stmt = tx.prepare(
                    "SELECT id, project_id, question, category, answer_md, follow_up_md, updated_at
                     FROM interview_questions",
                )?;
                let rows = stmt
                    .query_map([], |row| {
                        let body = [
                            row.get::<_, String>(3)?,
                            row.get::<_, String>(4)?,
                            row.get::<_, String>(5)?,
                        ]
                        .into_iter()
                        .filter(|s| !s.is_empty())
                        .collect::<Vec<_>>()
                        .join("\n");
                        Ok((
                            row.get::<_, String>(0)?,
                            row.get::<_, String>(1)?,
                            row.get::<_, String>(2)?,
                            body,
                            row.get::<_, String>(6)?,
                        ))
                    })?
                    .collect::<Result<Vec<_>, _>>()?;
                for (id, project_id, title, body, updated_at) in &rows {
                    SearchIndexer::insert_fresh(
                        &tx,
                        SearchDoc {
                            entity_type: EntityType::InterviewQuestion,
                            entity_id: id,
                            project_id: Some(project_id),
                            title,
                            updated_at,
                            body,
                        },
                    )?;
                    total += 1;
                }
            }

            // 7. Personal knowledge base notes（复用批量查询版本，彻底消除 2N+1）
            total += crate::services::kb_service::index_all_notes(&tx)?;

            // 8. Prompts（含分类路径与自由标签）
            {
                let paths = crate::services::prompt_service::build_category_path_map(&tx)?;
                let mut stmt = tx.prepare(
                    "SELECT id, category_id, title, content, tags_json, updated_at FROM prompts",
                )?;
                let rows = stmt
                    .query_map([], |row| {
                        Ok((
                            row.get::<_, String>(0)?,
                            row.get::<_, Option<String>>(1)?,
                            row.get::<_, String>(2)?,
                            row.get::<_, String>(3)?,
                            row.get::<_, String>(4)?,
                            row.get::<_, String>(5)?,
                        ))
                    })?
                    .collect::<Result<Vec<_>, _>>()?;
                for (id, category_id, title, content, tags_json, updated_at) in &rows {
                    let cat_path = category_id
                        .as_deref()
                        .and_then(|cid| paths.get(cid))
                        .map(String::as_str)
                        .unwrap_or("未分类");
                    let tags = crate::services::prompt_service::parse_tags(tags_json);
                    let body = [content.as_str(), &tags.join(" "), cat_path]
                        .into_iter()
                        .filter(|s| !s.is_empty())
                        .collect::<Vec<_>>()
                        .join("\n");
                    SearchIndexer::insert_fresh(
                        &tx,
                        SearchDoc {
                            entity_type: EntityType::Prompt,
                            entity_id: id,
                            project_id: None,
                            title,
                            updated_at,
                            body: &body,
                        },
                    )?;
                    total += 1;
                }
            }

            // 9. 阅读馆文章
            total += crate::services::reading_service::index_all_articles(&tx)?;

            // 10. 学习专题
            total += crate::services::reading_learning_service::index_all_topics(&tx)?;

            // 11. 求职投递
            total += crate::services::career_service::index_all_applications(&tx)?;

            SearchIndexer::finish_bulk_rebuild(&tx)?;
            tx.commit()?;
            Ok::<u32, crate::domain::error::AppError>(total)
        })?;
        Ok(RebuildIndexResult {
            indexed_count: count,
        })
    }
}

fn load_skill_terms_map(
    tx: &rusqlite::Transaction<'_>,
    join_table: &str,
    fk_col: &str,
) -> AppResult<std::collections::HashMap<String, Vec<String>>> {
    let mut map: std::collections::HashMap<String, Vec<String>> = std::collections::HashMap::new();
    let sql = format!(
        "SELECT j.{fk_col}, s.name, s.aliases_json
         FROM {join_table} j
         JOIN skills s ON s.id = j.skill_id"
    );
    let mut stmt = tx.prepare(&sql)?;
    let rows = stmt.query_map([], |row| {
        Ok((
            row.get::<_, String>(0)?,
            row.get::<_, String>(1)?,
            row.get::<_, String>(2)?,
        ))
    })?;
    for row in rows {
        let (owner_id, name, aliases_json) = row?;
        let bucket = map.entry(owner_id).or_default();
        bucket.push(name);
        bucket.extend(parse_aliases(&aliases_json));
    }
    Ok(map)
}

fn fetch_sorted_rowids(conn: &Connection, sql: &str, phrase: &str) -> AppResult<Vec<i64>> {
    let mut stmt = conn.prepare_cached(sql)?;
    let mut ids: Vec<i64> = stmt
        .query_map(params_from_iter([phrase]), |row| row.get::<_, i64>(0))?
        .collect::<Result<Vec<_>, _>>()?;
    ids.sort_unstable();
    ids.dedup();
    Ok(ids)
}

fn intersect_sorted(a: &[i64], b: &[i64]) -> Vec<i64> {
    let mut out = Vec::with_capacity(a.len().min(b.len()));
    let (mut i, mut j) = (0, 0);
    while i < a.len() && j < b.len() {
        match a[i].cmp(&b[j]) {
            Ordering::Less => i += 1,
            Ordering::Greater => j += 1,
            Ordering::Equal => {
                out.push(a[i]);
                i += 1;
                j += 1;
            }
        }
    }
    out
}

fn rank_tier_small(
    conn: &Connection,
    ids: &[i64],
    title_hits: i64,
    limit: usize,
) -> AppResult<Vec<(i64, i64)>> {
    if ids.is_empty() || limit == 0 {
        return Ok(Vec::new());
    }
    let json = format!(
        "[{}]",
        ids.iter().map(i64::to_string).collect::<Vec<_>>().join(",")
    );
    let mut stmt = conn.prepare_cached(
        "SELECT d.id, d.updated_at, d.title, d.entity_id
         FROM json_each(?1) s
         JOIN search_docs d ON d.id = s.value",
    )?;
    let mut rows: Vec<(i64, String, String, String)> = stmt
        .query_map([json], |row| {
            Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?))
        })?
        .collect::<Result<Vec<_>, _>>()?;
    rows.sort_by(|a, b| {
        b.1.cmp(&a.1)
            .then_with(|| a.2.cmp(&b.2))
            .then_with(|| a.3.cmp(&b.3))
    });
    rows.truncate(limit);
    Ok(rows
        .into_iter()
        .map(|(id, _, _, _)| (id, title_hits))
        .collect())
}

fn rank_tier_via_index(
    conn: &Connection,
    ids: &[i64],
    title_hits: i64,
    limit: usize,
) -> AppResult<Vec<(i64, i64)>> {
    if ids.is_empty() || limit == 0 {
        return Ok(Vec::new());
    }
    if ids.len() <= LOOKUP_THRESHOLD {
        return rank_tier_small(conn, ids, title_hits, limit);
    }
    let max_id = ids[ids.len() - 1];
    let use_bitmask = max_id >= 0 && (max_id as usize) <= BITMASK_MAX_ROWID;
    let mut out = Vec::with_capacity(limit);
    let mut stmt = conn.prepare_cached(
        "SELECT id FROM search_docs INDEXED BY idx_search_docs_rank
         ORDER BY updated_at DESC, title, entity_id",
    )?;
    let mut rows = stmt.query([])?;
    if use_bitmask {
        let mut mask = vec![false; max_id as usize + 1];
        for &id in ids {
            if id >= 0 {
                mask[id as usize] = true;
            }
        }
        while let Some(row) = rows.next()? {
            let id: i64 = row.get(0)?;
            if id >= 0 && (id as usize) < mask.len() && mask[id as usize] {
                out.push((id, title_hits));
                if out.len() >= limit {
                    break;
                }
            }
        }
    } else {
        while let Some(row) = rows.next()? {
            let id: i64 = row.get(0)?;
            if ids.binary_search(&id).is_ok() {
                out.push((id, title_hits));
                if out.len() >= limit {
                    break;
                }
            }
        }
    }
    Ok(out)
}

fn search_ranked_ids(
    conn: &Connection,
    tokens: &[&str],
    query: &str,
    limit: usize,
) -> AppResult<Vec<(i64, i64)>> {
    let mut member_sets: Vec<Vec<i64>> = Vec::with_capacity(tokens.len());
    let mut title_sets: Vec<Vec<i64>> = Vec::with_capacity(tokens.len());

    for token in tokens {
        let is_short = token.chars().count() < 3;
        let phrase = if is_short {
            escape_fts_phrase(&interleave_grams(token))
        } else {
            escape_fts_phrase(token)
        };
        let member_sql = if is_short {
            "SELECT rowid FROM search_grams WHERE search_grams MATCH ?1"
        } else {
            "SELECT rowid FROM search_fts WHERE search_fts MATCH ?1"
        };
        let ids = fetch_sorted_rowids(conn, member_sql, &phrase)?;
        if ids.is_empty() {
            return Ok(Vec::new());
        }
        member_sets.push(ids);

        let (title_sql, title_phrase) = if is_short {
            ("SELECT rowid FROM search_grams WHERE gt MATCH ?1", phrase)
        } else {
            (
                "SELECT rowid FROM search_fts WHERE search_fts MATCH ?1",
                format!("title : {phrase}"),
            )
        };
        title_sets.push(fetch_sorted_rowids(conn, title_sql, &title_phrase)?);
    }

    member_sets.sort_by_key(Vec::len);
    let mut all_ids = member_sets.remove(0);
    for set in &member_sets {
        all_ids = intersect_sorted(&all_ids, set);
        if all_ids.is_empty() {
            return Ok(Vec::new());
        }
    }

    let exact_ids: Vec<i64> = {
        let mut stmt =
            conn.prepare_cached("SELECT id FROM search_docs WHERE title = ?1 COLLATE NOCASE")?;
        let mut ids: Vec<i64> = stmt
            .query_map([query], |row| row.get::<_, i64>(0))?
            .collect::<Result<Vec<_>, _>>()?;
        ids.sort_unstable();
        intersect_sorted(&ids, &all_ids)
    };

    let mut out = rank_tier_small(conn, &exact_ids, tokens.len() as i64, limit)?;
    if out.len() >= limit {
        return Ok(out);
    }

    let mut title_cursors = vec![0usize; title_sets.len()];
    let mut exact_cursor = 0usize;
    let mut buckets: Vec<Vec<i64>> = vec![Vec::new(); tokens.len() + 1];
    for &doc_id in &all_ids {
        while exact_cursor < exact_ids.len() && exact_ids[exact_cursor] < doc_id {
            exact_cursor += 1;
        }
        if exact_cursor < exact_ids.len() && exact_ids[exact_cursor] == doc_id {
            continue;
        }
        let mut hits = 0usize;
        for (idx, set) in title_sets.iter().enumerate() {
            let cur = &mut title_cursors[idx];
            while *cur < set.len() && set[*cur] < doc_id {
                *cur += 1;
            }
            if *cur < set.len() && set[*cur] == doc_id {
                hits += 1;
            }
        }
        buckets[hits].push(doc_id);
    }

    for hits in (0..=tokens.len()).rev() {
        let remaining = limit - out.len();
        if remaining == 0 {
            break;
        }
        out.extend(rank_tier_via_index(
            conn,
            &buckets[hits],
            hits as i64,
            remaining,
        )?);
    }
    Ok(out)
}

fn escape_fts_phrase(token: &str) -> String {
    format!("\"{}\"", token.replace('"', "\"\""))
}

fn parse_entity_type(value: &str) -> Option<EntityType> {
    Some(match value {
        "project" => EntityType::Project,
        "pitfall" => EntityType::Pitfall,
        "decision" => EntityType::Decision,
        "harvest" => EntityType::Harvest,
        "skill" => EntityType::Skill,
        "interview_question" => EntityType::InterviewQuestion,
        "note" => EntityType::Note,
        "prompt" => EntityType::Prompt,
        "article" => EntityType::Article,
        "topic" => EntityType::Topic,
        "job_application" => EntityType::JobApplication,
        _ => return None,
    })
}

/// 在正文里截取包含首个命中词的紧凑预览片段。
///
/// 通过记录每个小写化字符对应的原始字符索引，彻底避免 `İ` 等小写化会变长的
/// Unicode 字符导致切片越界 panic。
fn build_snippet(body: &str, lower_tokens: &[String]) -> String {
    let compact = body.split_whitespace().collect::<Vec<_>>().join(" ");
    if compact.is_empty() {
        return String::new();
    }
    let orig_chars: Vec<char> = compact.chars().collect();
    let mut lower_compact = String::with_capacity(compact.len());
    let mut byte_to_orig_char: Vec<(usize, usize)> = Vec::new();
    for (orig_idx, ch) in orig_chars.iter().enumerate() {
        for lower_ch in ch.to_lowercase() {
            byte_to_orig_char.push((lower_compact.len(), orig_idx));
            lower_compact.push(lower_ch);
        }
    }

    let match_char_idx = lower_tokens
        .iter()
        .filter_map(|t| {
            lower_compact.find(t.as_str()).and_then(|byte_pos| {
                byte_to_orig_char
                    .binary_search_by_key(&byte_pos, |(b, _)| *b)
                    .ok()
                    .map(|idx| byte_to_orig_char[idx].1)
            })
        })
        .min()
        .unwrap_or(0);

    let start = match_char_idx.saturating_sub(28).min(orig_chars.len());
    let end = (start + 96).min(orig_chars.len());
    let mut snippet: String = orig_chars[start..end].iter().collect();
    if start > 0 {
        snippet.insert(0, '…');
    }
    if end < orig_chars.len() {
        snippet.push('…');
    }
    snippet
}

#[cfg(test)]
mod tests {
    use std::{fs, path::PathBuf, time::Instant};

    use super::{SearchService, build_snippet};
    use crate::db::DbHandle;
    use crate::domain::{
        decision::CreateDecisionInput, error::AppError, event::EventBus,
        pitfall::CreatePitfallInput, project::CreateProjectInput, skill::CreateSkillInput,
    };
    use crate::services::{
        decision_service::DecisionService, pitfall_service::PitfallService,
        project_service::ProjectService, search_indexer::SearchIndexer,
        skill_service::SkillService,
    };

    fn insert_search_fixture(db: &DbHandle, filler_count: u32) {
        db.with_conn(|conn| {
            let tx = conn.transaction()?;
            tx.execute(
                "WITH RECURSIVE seq(n) AS (VALUES(1) UNION ALL SELECT n + 1 FROM seq WHERE n < ?1)
                 INSERT INTO pitfalls (id, title, symptom_md, updated_at)
                 SELECT printf('fixture-%05d', n), '排查记录 ' || n,
                        'Rust 锁等待，比较读写延迟并记录复现条件。', '2026-12-25T10:00:00.000Z'
                 FROM seq",
                [filler_count],
            )?;
            tx.execute_batch(
                "INSERT INTO pitfalls (id, title, updated_at) VALUES
                    ('z-older', 'Rust 锁', '2026-12-25T09:00:00.000Z'),
                    ('z-newest', 'Rust 锁', '2026-12-27T09:00:00.000Z'),
                    ('z-partial', 'Rust 锁实验', '2026-12-28T09:00:00.000Z');",
            )?;
            tx.commit()?;
            Ok::<_, AppError>(())
        })
        .expect("seed real sqlite records");
        SearchService::new(db.clone())
            .rebuild_index()
            .expect("rebuild fixture index");
    }

    #[test]
    fn snippet_handles_unicode_lowercase_expansion_without_panicking() {
        let text = format!("{} target_word tail", "İ".repeat(40));
        let snippet = build_snippet(&text, &["target_word".to_owned()]);
        assert!(snippet.contains("target_word"));
    }

    #[test]
    fn title_and_update_time_rank_before_limit() {
        let root = std::env::temp_dir().join(format!("atlas-rank-{}", uuid::Uuid::new_v4()));
        let db = DbHandle::open(&root).expect("open");
        insert_search_fixture(&db, 240);
        let search = SearchService::new(db.clone());

        let expected = ["z-newest", "z-older", "z-partial"];
        for _ in 0..2 {
            let hits = search.search("Rust 锁", Some(3)).expect("search");
            let ids: Vec<&str> = hits.iter().map(|hit| hit.entity_id.as_str()).collect();
            assert_eq!(ids, expected);
            assert!(hits.iter().all(|hit| hit.title_matched));
            search.rebuild_index().expect("rebuild index");
        }
        drop((search, db));
        fs::remove_dir_all(root).expect("clean up");
    }

    #[test]
    #[ignore = "本地万条记录耗时测量"]
    fn measure_search_on_ten_thousand_rows() {
        let root = std::env::temp_dir().join(format!("atlas-measure-{}", uuid::Uuid::new_v4()));
        let db = DbHandle::open(&root).expect("open");
        insert_search_fixture(&db, 9_997);
        let search = SearchService::new(db.clone());

        for query in ["Rust 锁", "锁", "Rust"] {
            let mut milliseconds = Vec::new();
            for _ in 0..10 {
                let start = Instant::now();
                let hits = search.search(query, None).expect("search");
                milliseconds.push(start.elapsed().as_secs_f64() * 1000.0);
                assert_eq!(hits.len(), 40);
            }
            milliseconds.sort_by(f64::total_cmp);
            println!(
                "{query}: 10,000 records; p50={:.2}ms max={:.2}ms",
                (milliseconds[4] + milliseconds[5]) / 2.0,
                milliseconds[9],
            );
        }
        drop((search, db));
        fs::remove_dir_all(root).expect("clean up");
    }

    #[test]
    fn hybrid_search_handles_short_mixed_tokens_special_chars_aliases_and_rebuild() {
        let root: PathBuf =
            std::env::temp_dir().join(format!("atlas-search-{}", uuid::Uuid::new_v4()));
        let db = DbHandle::open(&root.join("data")).expect("open db");
        let events = EventBus::new();

        let projects = ProjectService::new(db.clone(), events.clone());
        let skills = SkillService::new(db.clone(), events.clone());
        let pitfalls = PitfallService::new(db.clone(), events.clone());
        let decisions = DecisionService::new(db.clone(), events);
        let search = SearchService::new(db.clone());

        let p = projects
            .create(CreateProjectInput {
                name: "Atlas 核心".into(),
                summary: "本地引擎".into(),
                ..Default::default()
            })
            .expect("project");
        skills
            .create(CreateSkillInput {
                name: "PostgreSQL".into(),
                aliases: vec!["pg".into()],
                ..Default::default()
            })
            .expect("skill");
        pitfalls
            .create(CreatePitfallInput {
                project_id: Some(p.id.clone()),
                title: "Go 内存泄漏排查".into(),
                symptom_md: r#"error: "foo_bar" 进度 100%，路径 C:\atlas"#.into(),
                ..Default::default()
            })
            .expect("go pitfall");
        pitfalls
            .create(CreatePitfallInput {
                project_id: Some(p.id.clone()),
                title: "Rust 锁竞争".into(),
                symptom_md: "mutex poisoned".into(),
                ..Default::default()
            })
            .expect("rust pitfall");
        decisions
            .create(CreateDecisionInput {
                project_id: p.id,
                title: "选择 SQLite WAL 模式".into(),
                choice_md: "读写并发无阻塞".into(),
                ..Default::default()
            })
            .expect("decision");

        assert_eq!(search.search("锁", None).expect("单字").len(), 1);
        assert_eq!(search.search("Go", None).expect("短英文").len(), 1);
        assert_eq!(search.search("Go 内存", None).expect("短长混合").len(), 1);
        assert_eq!(search.search("Rust 锁", None).expect("长短混合").len(), 1);
        assert_eq!(search.search("100%", None).expect("百分号").len(), 1);
        assert_eq!(search.search("_", None).expect("下划线").len(), 1);
        assert_eq!(search.search("\\", None).expect("反斜线").len(), 1);
        assert_eq!(
            search
                .search(r#"error: "foo_bar""#, None)
                .expect("双引号与下划线")
                .len(),
            1
        );
        assert_eq!(search.search("pg", None).expect("别名").len(), 1);
        assert!(search.search("   ", None).expect("空串").is_empty());

        // 清空索引后验证 ensure_populated 与全量重建
        db.with_conn(|conn| {
            let tx = conn.transaction()?;
            SearchIndexer::begin_bulk_rebuild(&tx)?;
            SearchIndexer::finish_bulk_rebuild(&tx)?;
            tx.commit()?;
            Ok::<_, AppError>(())
        })
        .expect("wipe index");
        assert!(
            search
                .search("Go 内存", None)
                .expect("empty after wipe")
                .is_empty()
        );

        search.ensure_populated().expect("auto rebuild");
        assert_eq!(
            search
                .search("Go 内存", None)
                .expect("after ensure_populated")
                .len(),
            1
        );

        let rebuilt = search.rebuild_index().expect("rebuild");
        assert_eq!(rebuilt.indexed_count, 5);
        assert_eq!(
            search.search("Go 内存", None).expect("after rebuild").len(),
            1
        );
        assert_eq!(
            search
                .search("pg", None)
                .expect("alias after rebuild")
                .len(),
            1
        );

        drop(search);
        drop(decisions);
        drop(pitfalls);
        drop(skills);
        drop(projects);
        drop(db);
        fs::remove_dir_all(&root).expect("clean up");
    }
}
