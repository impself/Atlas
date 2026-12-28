//! 提示词管理业务逻辑：多级分类、自由标签、收藏/置顶、使用计数、FTS 同步与 `prompt-vault` 无损迁移。

use std::{
    collections::{BTreeMap, HashMap, HashSet},
    path::Path,
};

use rusqlite::{
    Connection, OpenFlags, OptionalExtension, Row, Transaction, params, params_from_iter,
    types::Value,
};
use uuid::Uuid;

use crate::db::DbHandle;
use crate::domain::{
    error::{AppError, AppResult},
    event::{DomainEvent, EventBus},
    now_utc_rfc3339,
    prompt::{
        CreatePromptCategoryInput, CreatePromptInput, Prompt, PromptCategory, PromptFilter,
        PromptImportResult, PromptSort, PromptTagStat, UpdatePromptCategoryInput,
        UpdatePromptInput,
    },
};
use crate::services::{
    clean_nullable,
    search_indexer::{EntityType, SearchDoc, SearchIndexer},
};

const CAT_COLUMNS: &str = "id, parent_id, name, sort_order, created_at, updated_at";
const PROMPT_COLUMNS: &str = "id, category_id, title, content, tags_json, is_favorite, \
                              is_pinned, usage_count, last_used_at, sort_order, created_at, updated_at";

pub struct PromptService {
    db: DbHandle,
    events: EventBus,
}

impl PromptService {
    pub fn new(db: DbHandle, events: EventBus) -> Self {
        Self { db, events }
    }

    // ─────────────────────────── 分类 CRUD ───────────────────────────

    pub fn create_category(&self, input: CreatePromptCategoryInput) -> AppResult<PromptCategory> {
        let name = input.name.trim();
        if name.is_empty() {
            return Err(AppError::Validation("分类名称不能为空".into()));
        }
        let parent_id = clean_nullable(input.parent_id);
        let now = now_utc_rfc3339();
        let id = Uuid::now_v7().to_string();

        let created = self.db.with_conn(|conn| {
            let tx = conn.transaction()?;
            if let Some(ref pid) = parent_id {
                let _ = fetch_category(&tx, pid)?;
            }
            let next_order: i32 = tx.query_row(
                "SELECT COALESCE(MAX(sort_order), -1) + 1 FROM prompt_categories",
                [],
                |r| r.get(0),
            )?;
            let cat = PromptCategory {
                id: id.clone(),
                parent_id: parent_id.clone(),
                name: name.to_owned(),
                sort_order: next_order,
                created_at: now.clone(),
                updated_at: now.clone(),
            };
            tx.execute(
                "INSERT INTO prompt_categories (id, parent_id, name, sort_order, created_at, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?5)",
                params![cat.id, cat.parent_id, cat.name, cat.sort_order, cat.created_at],
            )?;
            tx.commit()?;
            Ok::<PromptCategory, AppError>(cat)
        })?;

        self.events.publish(&DomainEvent::PromptCategoryCreated {
            id: created.id.clone(),
        });
        Ok(created)
    }

    pub fn list_categories(&self) -> AppResult<Vec<PromptCategory>> {
        self.db.with_conn(|conn| {
            let mut stmt = conn.prepare(&format!(
                "SELECT {CAT_COLUMNS} FROM prompt_categories ORDER BY sort_order ASC, name ASC"
            ))?;
            let rows = stmt.query_map([], row_to_category)?;
            Ok(rows.collect::<Result<Vec<_>, _>>()?)
        })
    }

    pub fn update_category(
        &self,
        id: &str,
        input: UpdatePromptCategoryInput,
    ) -> AppResult<PromptCategory> {
        let updated = self.db.with_conn(|conn| {
            let tx = conn.transaction()?;
            let mut cat = fetch_category(&tx, id)?;

            if let Some(name) = input.name {
                let trimmed = name.trim();
                if trimmed.is_empty() {
                    return Err(AppError::Validation("分类名称不能为空".into()));
                }
                cat.name = trimmed.to_owned();
            }
            if input.parent_id.is_some() {
                let next_parent = clean_nullable(input.parent_id);
                if let Some(ref pid) = next_parent {
                    if pid == id {
                        return Err(AppError::Validation("不能将分类移动到自身".into()));
                    }
                    let _ = fetch_category(&tx, pid)?;
                    if is_descendant(&tx, id, pid)? {
                        return Err(AppError::Validation("不能将分类移动到其子分类下".into()));
                    }
                }
                cat.parent_id = next_parent;
            }
            if let Some(order) = input.sort_order {
                cat.sort_order = order;
            }
            cat.updated_at = now_utc_rfc3339();

            tx.execute(
                "UPDATE prompt_categories
                 SET parent_id = ?1, name = ?2, sort_order = ?3, updated_at = ?4
                 WHERE id = ?5",
                params![
                    cat.parent_id,
                    cat.name,
                    cat.sort_order,
                    cat.updated_at,
                    cat.id
                ],
            )?;
            // 分类改名或移动后同步重索引受影响的提示词（包含子树分类路径）
            reindex_all_prompts_in_tx(&tx)?;
            tx.commit()?;
            Ok::<PromptCategory, AppError>(cat)
        })?;

        self.events.publish(&DomainEvent::PromptCategoryUpdated {
            id: updated.id.clone(),
        });
        Ok(updated)
    }

    /// 删除分类：保留全部提示词并自动归入「未分类」，子分类上移至原父级避免孤立断链。
    pub fn delete_category(&self, id: &str) -> AppResult<()> {
        self.db.with_conn(|conn| {
            let tx = conn.transaction()?;
            let target = fetch_category(&tx, id)?;
            tx.execute(
                "UPDATE prompt_categories SET parent_id = ?1 WHERE parent_id = ?2",
                params![target.parent_id, id],
            )?;
            // prompts.category_id 外键为 ON DELETE SET NULL，删前无需手动删提示词
            tx.execute("DELETE FROM prompt_categories WHERE id = ?1", params![id])?;
            reindex_all_prompts_in_tx(&tx)?;
            tx.commit()?;
            Ok::<(), AppError>(())
        })?;

        self.events
            .publish(&DomainEvent::PromptCategoryDeleted { id: id.to_owned() });
        Ok(())
    }

    // ─────────────────────────── 提示词 CRUD ───────────────────────────

    pub fn create_prompt(&self, input: CreatePromptInput) -> AppResult<Prompt> {
        let title = input.title.trim();
        if title.is_empty() {
            return Err(AppError::Validation("提示词标题不能为空".into()));
        }
        let category_id = clean_nullable(input.category_id);
        let tags = normalize_tags(input.tags);
        let tags_json = serialize_tags(&tags)?;
        let now = now_utc_rfc3339();
        let id = Uuid::now_v7().to_string();

        let created = self.db.with_conn(|conn| {
            let tx = conn.transaction()?;
            if let Some(ref cid) = category_id {
                let _ = fetch_category(&tx, cid)?;
            }
            let next_order: i32 = tx.query_row(
                "SELECT COALESCE(MAX(sort_order), -1) + 1 FROM prompts",
                [],
                |r| r.get(0),
            )?;
            tx.execute(
                "INSERT INTO prompts (
                    id, category_id, title, content, tags_json, is_favorite, is_pinned,
                    usage_count, last_used_at, sort_order, created_at, updated_at
                 ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, 0, NULL, ?8, ?9, ?9)",
                params![
                    id,
                    category_id,
                    title,
                    input.content,
                    tags_json,
                    input.is_favorite,
                    input.is_pinned,
                    next_order,
                    now,
                ],
            )?;
            let loaded = fetch_prompt(&tx, &id)?;
            let paths = build_category_path_map(&tx)?;
            index_prompt_in_tx(&tx, &loaded, &paths)?;
            tx.commit()?;
            Ok::<Prompt, AppError>(loaded)
        })?;

        self.events.publish(&DomainEvent::PromptCreated {
            id: created.id.clone(),
        });
        Ok(created)
    }

    pub fn get_prompt(&self, id: &str) -> AppResult<Prompt> {
        self.db.with_conn(|conn| fetch_prompt(conn, id))
    }

    pub fn list_prompts(&self, filter: PromptFilter) -> AppResult<Vec<Prompt>> {
        self.db.with_conn(|conn| {
            let paths = build_category_path_map(conn)?;
            let mut clauses = Vec::new();
            let mut values: Vec<Value> = Vec::new();

            if filter.uncategorized_only {
                clauses.push("category_id IS NULL".to_owned());
            } else if let Some(cid) = filter
                .category_id
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                let subtree = collect_category_subtree(conn, cid)?;
                let placeholders = std::iter::repeat_n("?", subtree.len())
                    .collect::<Vec<_>>()
                    .join(", ");
                clauses.push(format!("category_id IN ({placeholders})"));
                for id in subtree {
                    values.push(Value::Text(id));
                }
            }
            if filter.favorite_only {
                clauses.push("is_favorite = 1".to_owned());
            }
            if filter.recent_used_only {
                clauses.push("last_used_at IS NOT NULL".to_owned());
            }
            if let Some(want_tag) = filter
                .tag
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                clauses.push(
                    "EXISTS (SELECT 1 FROM json_each(tags_json) WHERE lower(value) = ?)".to_owned(),
                );
                values.push(Value::Text(want_tag.to_lowercase()));
            }
            if let Some(raw_q) = filter.query.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
                for token in raw_q.split_whitespace() {
                    let lower_tok = token.to_lowercase();
                    let pattern = format!("%{}%", escape_like_prompt(token));
                    let mut cat_matches: Vec<String> = paths
                        .iter()
                        .filter(|(_, p)| p.to_lowercase().contains(&lower_tok))
                        .map(|(cid, _)| cid.clone())
                        .collect();
                    cat_matches.sort();
                    if cat_matches.is_empty() {
                        clauses.push(
                            "(title LIKE ? ESCAPE '\\' OR content LIKE ? ESCAPE '\\' OR tags_json LIKE ? ESCAPE '\\')"
                                .to_owned(),
                        );
                        values.push(Value::Text(pattern.clone()));
                        values.push(Value::Text(pattern.clone()));
                        values.push(Value::Text(pattern));
                    } else {
                        let ph = std::iter::repeat_n("?", cat_matches.len())
                            .collect::<Vec<_>>()
                            .join(", ");
                        clauses.push(format!(
                            "(title LIKE ? ESCAPE '\\' OR content LIKE ? ESCAPE '\\' OR tags_json LIKE ? ESCAPE '\\' OR category_id IN ({ph}))"
                        ));
                        values.push(Value::Text(pattern.clone()));
                        values.push(Value::Text(pattern.clone()));
                        values.push(Value::Text(pattern));
                        for cid in cat_matches {
                            values.push(Value::Text(cid));
                        }
                    }
                }
            }

            let where_sql = if clauses.is_empty() {
                String::new()
            } else {
                format!("WHERE {}", clauses.join(" AND "))
            };
            let order_sql = match filter.sort.unwrap_or(PromptSort::UpdatedDesc) {
                PromptSort::UpdatedDesc => "ORDER BY is_pinned DESC, updated_at DESC, id ASC",
                PromptSort::LastUsedDesc => {
                    "ORDER BY is_pinned DESC, (last_used_at IS NULL) ASC, last_used_at DESC, updated_at DESC, id ASC"
                }
                PromptSort::UsageDesc => {
                    "ORDER BY is_pinned DESC, usage_count DESC, updated_at DESC, id ASC"
                }
            };
            let sql = format!("SELECT {PROMPT_COLUMNS} FROM prompts {where_sql} {order_sql}");
            let mut stmt = conn.prepare(&sql)?;
            let mut items = stmt
                .query_map(params_from_iter(values), row_to_prompt)?
                .collect::<Result<Vec<_>, _>>()?;

            for item in &mut items {
                item.category_path = item
                    .category_id
                    .as_deref()
                    .and_then(|cid| paths.get(cid))
                    .cloned()
                    .unwrap_or_else(|| "未分类".to_owned());
            }
            Ok(items)
        })
    }

    pub fn list_tag_stats(&self) -> AppResult<Vec<PromptTagStat>> {
        self.db.with_conn(|conn| {
            let mut stmt = conn.prepare("SELECT tags_json FROM prompts")?;
            let mut counts: BTreeMap<String, u32> = BTreeMap::new();
            for row in stmt.query_map([], |r| r.get::<_, String>(0))? {
                for tag in parse_tags(&row?) {
                    *counts.entry(tag).or_insert(0) += 1;
                }
            }
            let mut stats: Vec<PromptTagStat> = counts
                .into_iter()
                .map(|(tag, count)| PromptTagStat { tag, count })
                .collect();
            stats.sort_by(|a, b| b.count.cmp(&a.count).then_with(|| a.tag.cmp(&b.tag)));
            Ok(stats)
        })
    }

    pub fn update_prompt(&self, id: &str, input: UpdatePromptInput) -> AppResult<Prompt> {
        let updated = self.db.with_conn(|conn| {
            let tx = conn.transaction()?;
            let mut prompt = fetch_prompt(&tx, id)?;
            // 仅切换收藏/置顶时不刷新编辑时间（先判定再 move 字段）
            let content_touched = input.category_id.is_some()
                || input.title.is_some()
                || input.content.is_some()
                || input.tags.is_some();

            if input.category_id.is_some() {
                let next_cat = clean_nullable(input.category_id);
                if let Some(ref cid) = next_cat {
                    let _ = fetch_category(&tx, cid)?;
                }
                prompt.category_id = next_cat;
            }
            if let Some(title) = input.title {
                let trimmed = title.trim();
                if trimmed.is_empty() {
                    return Err(AppError::Validation("提示词标题不能为空".into()));
                }
                prompt.title = trimmed.to_owned();
            }
            if let Some(content) = input.content {
                prompt.content = content;
            }
            if let Some(tags) = input.tags {
                prompt.tags = normalize_tags(tags);
            }
            if let Some(fav) = input.is_favorite {
                prompt.is_favorite = fav;
            }
            if let Some(pinned) = input.is_pinned {
                prompt.is_pinned = pinned;
            }
            if content_touched {
                prompt.updated_at = now_utc_rfc3339();
            }
            let tags_json = serialize_tags(&prompt.tags)?;

            tx.execute(
                "UPDATE prompts
                 SET category_id = ?1, title = ?2, content = ?3, tags_json = ?4,
                     is_favorite = ?5, is_pinned = ?6, updated_at = ?7
                 WHERE id = ?8",
                params![
                    prompt.category_id,
                    prompt.title,
                    prompt.content,
                    tags_json,
                    prompt.is_favorite,
                    prompt.is_pinned,
                    prompt.updated_at,
                    prompt.id,
                ],
            )?;
            let loaded = fetch_prompt(&tx, id)?;
            let paths = build_category_path_map(&tx)?;
            index_prompt_in_tx(&tx, &loaded, &paths)?;
            tx.commit()?;
            Ok::<Prompt, AppError>(loaded)
        })?;

        self.events.publish(&DomainEvent::PromptUpdated {
            id: updated.id.clone(),
        });
        Ok(updated)
    }

    /// 原子记录一次复制/使用：累加 `usage_count` 并更新 `last_used_at`（不改动 `updated_at`）。
    pub fn record_prompt_used(&self, id: &str) -> AppResult<Prompt> {
        let updated = self.db.with_conn(|conn| {
            let now = now_utc_rfc3339();
            let changed = conn.execute(
                "UPDATE prompts SET usage_count = usage_count + 1, last_used_at = ?1 WHERE id = ?2",
                params![now, id],
            )?;
            if changed == 0 {
                return Err(AppError::NotFound(format!("提示词不存在: {id}")));
            }
            fetch_prompt(conn, id)
        })?;
        Ok(updated)
    }

    pub fn duplicate_prompt(&self, id: &str) -> AppResult<Prompt> {
        let original = self.get_prompt(id)?;
        self.create_prompt(CreatePromptInput {
            category_id: original.category_id,
            title: format!("{}（副本）", original.title),
            content: original.content,
            tags: original.tags,
            is_favorite: false,
            is_pinned: false,
        })
    }

    pub fn delete_prompt(&self, id: &str) -> AppResult<()> {
        self.db.with_conn(|conn| {
            let tx = conn.transaction()?;
            let _ = fetch_prompt(&tx, id)?;
            SearchIndexer::delete(&tx, EntityType::Prompt, id)?;
            tx.execute(
                "DELETE FROM entity_links WHERE
                    (source_type = 'prompt' AND source_id = ?1)
                    OR (target_type = 'prompt' AND target_id = ?1)",
                params![id],
            )?;
            tx.execute("DELETE FROM prompts WHERE id = ?1", params![id])?;
            tx.commit()?;
            Ok::<(), AppError>(())
        })?;
        self.events
            .publish(&DomainEvent::PromptDeleted { id: id.to_owned() });
        Ok(())
    }

    /// 只读打开原 `prompt-vault` SQLite 数据库（`promptvault.db`），幂等无损迁入分类与提示词。
    pub fn import_from_prompt_vault_db(&self, db_path: &Path) -> AppResult<PromptImportResult> {
        if !db_path.is_file() {
            return Err(AppError::NotFound(format!(
                "找不到数据源文件: {}",
                db_path.display()
            )));
        }
        let flags = OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX;
        let src = Connection::open_with_flags(db_path, flags)
            .map_err(|err| AppError::Validation(format!("无法只读打开 promptvault.db: {err}")))?;

        let src_categories: Vec<(String, String, Option<String>, i32)> = {
            let mut stmt = src
                .prepare("SELECT id, name, parent_id, sort_order FROM categories ORDER BY sort_order ASC")
                .map_err(|err| AppError::Validation(format!("读取源分类表失败: {err}")))?;
            stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?
                .collect::<Result<Vec<_>, _>>()?
        };

        let src_prompts: Vec<SrcPromptRow> = {
            let has_pinned: bool = src
                .column_exists(None, "prompts", "is_pinned")
                .unwrap_or(false);
            let sql = if has_pinned {
                "SELECT id, category, title, content, tags_json, is_favorite, is_pinned,
                        usage_count, last_used_at, sort_order, created_at, updated_at
                 FROM prompts"
            } else {
                "SELECT id, category, title, content, tags_json, is_favorite, 0,
                        usage_count, last_used_at, sort_order, created_at, updated_at
                 FROM prompts"
            };
            let mut stmt = src
                .prepare(sql)
                .map_err(|err| AppError::Validation(format!("读取源提示词表失败: {err}")))?;
            stmt.query_map([], |r| {
                Ok(SrcPromptRow {
                    id: r.get(0)?,
                    category_id: r.get(1)?,
                    title: r.get(2)?,
                    content: r.get(3)?,
                    tags_json: r.get(4)?,
                    is_favorite: r.get(5)?,
                    is_pinned: r.get(6)?,
                    usage_count: r.get(7)?,
                    last_used_at: r.get(8)?,
                    sort_order: r.get(9)?,
                    created_at: r.get(10)?,
                    updated_at: r.get(11)?,
                })
            })?
            .collect::<Result<Vec<_>, _>>()?
        };

        let mut result = PromptImportResult {
            imported_categories: 0,
            skipped_categories: 0,
            imported_prompts: 0,
            skipped_prompts: 0,
        };

        self.db.with_conn(|conn| {
            let tx = conn.transaction()?;
            let now = now_utc_rfc3339();
            // 先按无 parent 插入全部新分类，再统一回填 parent_id，彻底免疫父子顺序颠倒导致的外键失败
            let mut cat_ids: HashSet<String> = {
                let mut stmt = tx.prepare("SELECT id FROM prompt_categories")?;
                stmt.query_map([], |r| r.get::<_, String>(0))?
                    .collect::<Result<HashSet<_>, _>>()?
            };
            for (id, name, _, sort_order) in &src_categories {
                if cat_ids.contains(id) {
                    result.skipped_categories += 1;
                    continue;
                }
                tx.execute(
                    "INSERT INTO prompt_categories (id, parent_id, name, sort_order, created_at, updated_at)
                     VALUES (?1, NULL, ?2, ?3, ?4, ?4)",
                    params![id, name.trim(), sort_order, now],
                )?;
                cat_ids.insert(id.clone());
                result.imported_categories += 1;
            }
            for (id, _, parent_id, _) in &src_categories {
                if let Some(pid) = parent_id.as_deref().filter(|p| cat_ids.contains(*p) && *p != id) {
                    // 防止源库中的多跳环（如 A -> B -> A）破坏分类树
                    if is_descendant(&tx, id, pid)? {
                        continue;
                    }
                    tx.execute(
                        "UPDATE prompt_categories SET parent_id = ?1 WHERE id = ?2 AND parent_id IS NULL",
                        params![pid, id],
                    )?;
                }
            }

            let existing_prompts: HashSet<String> = {
                let mut stmt = tx.prepare("SELECT id FROM prompts")?;
                stmt.query_map([], |r| r.get::<_, String>(0))?
                    .collect::<Result<HashSet<_>, _>>()?
            };
            for row in src_prompts {
                if existing_prompts.contains(&row.id) {
                    result.skipped_prompts += 1;
                    continue;
                }
                let valid_cat = row.category_id.filter(|cid| cat_ids.contains(cid));
                let tags = normalize_tags(parse_tags(&row.tags_json));
                let tags_json = serialize_tags(&tags)?;
                tx.execute(
                    "INSERT INTO prompts (
                        id, category_id, title, content, tags_json, is_favorite, is_pinned,
                        usage_count, last_used_at, sort_order, created_at, updated_at
                     ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)",
                    params![
                        row.id,
                        valid_cat,
                        row.title.trim(),
                        row.content,
                        tags_json,
                        row.is_favorite,
                        row.is_pinned,
                        row.usage_count,
                        row.last_used_at,
                        row.sort_order,
                        row.created_at,
                        row.updated_at,
                    ],
                )?;
                result.imported_prompts += 1;
            }

            reindex_all_prompts_in_tx(&tx)?;
            tx.commit()?;
            Ok::<(), AppError>(())
        })?;

        Ok(result)
    }
}

struct SrcPromptRow {
    id: String,
    category_id: Option<String>,
    title: String,
    content: String,
    tags_json: String,
    is_favorite: bool,
    is_pinned: bool,
    usage_count: i32,
    last_used_at: Option<String>,
    sort_order: i32,
    created_at: String,
    updated_at: String,
}

/// 供 `SearchService::rebuild_index` 复用的全量提示词索引函数。
pub(crate) fn index_all_prompts(tx: &Transaction<'_>) -> AppResult<u32> {
    let paths = build_category_path_map(tx)?;
    let mut stmt = tx.prepare(&format!("SELECT {PROMPT_COLUMNS} FROM prompts"))?;
    let prompts = stmt
        .query_map([], row_to_prompt)?
        .collect::<Result<Vec<_>, _>>()?;
    let mut total = 0;
    for prompt in &prompts {
        index_prompt_in_tx(tx, prompt, &paths)?;
        total += 1;
    }
    Ok(total)
}

fn reindex_all_prompts_in_tx(tx: &Transaction<'_>) -> AppResult<()> {
    SearchIndexer::delete_by_type(tx, EntityType::Prompt)?;
    let _ = index_all_prompts(tx)?;
    Ok(())
}

fn index_prompt_in_tx(
    tx: &Transaction<'_>,
    prompt: &Prompt,
    paths: &HashMap<String, String>,
) -> AppResult<()> {
    let cat_path = prompt
        .category_id
        .as_deref()
        .and_then(|cid| paths.get(cid))
        .map(String::as_str)
        .unwrap_or("未分类");
    let body = [prompt.content.as_str(), &prompt.tags.join(" "), cat_path]
        .into_iter()
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join("\n");
    SearchIndexer::upsert(
        tx,
        SearchDoc {
            entity_type: EntityType::Prompt,
            entity_id: &prompt.id,
            project_id: None,
            title: &prompt.title,
            updated_at: &prompt.updated_at,
            body: &body,
        },
    )
}

pub(crate) fn build_category_path_map(conn: &Connection) -> AppResult<HashMap<String, String>> {
    let mut stmt = conn.prepare("SELECT id, parent_id, name FROM prompt_categories")?;
    let mut meta: HashMap<String, (Option<String>, String)> = HashMap::new();
    for row in stmt.query_map([], |r| {
        Ok((
            r.get::<_, String>(0)?,
            (r.get::<_, Option<String>>(1)?, r.get::<_, String>(2)?),
        ))
    })? {
        let (id, pair) = row?;
        meta.insert(id, pair);
    }
    let mut out = HashMap::new();
    for id in meta.keys() {
        let mut chain = Vec::new();
        let mut cursor = Some(id.as_str());
        let mut visited = HashSet::new();
        while let Some(cid) = cursor {
            if !visited.insert(cid) {
                break;
            }
            if let Some((parent, name)) = meta.get(cid) {
                chain.push(name.as_str());
                cursor = parent.as_deref();
            } else {
                break;
            }
        }
        chain.reverse();
        out.insert(id.clone(), chain.join(" / "));
    }
    Ok(out)
}

fn collect_category_subtree(conn: &Connection, root_id: &str) -> AppResult<Vec<String>> {
    let mut stmt = conn.prepare("SELECT id, parent_id FROM prompt_categories")?;
    let pairs: Vec<(String, Option<String>)> = stmt
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<Result<Vec<_>, _>>()?;
    let mut result = vec![root_id.to_owned()];
    let mut seen = HashSet::new();
    seen.insert(root_id.to_owned());
    let mut idx = 0;
    while idx < result.len() {
        let cur = result[idx].clone();
        idx += 1;
        for (id, parent) in &pairs {
            if parent.as_deref() == Some(cur.as_str()) && seen.insert(id.clone()) {
                result.push(id.clone());
            }
        }
    }
    Ok(result)
}

fn is_descendant(conn: &Connection, ancestor_id: &str, candidate_id: &str) -> AppResult<bool> {
    let subtree = collect_category_subtree(conn, ancestor_id)?;
    Ok(subtree.iter().any(|id| id == candidate_id))
}

fn fetch_category(conn: &Connection, id: &str) -> AppResult<PromptCategory> {
    conn.query_row(
        &format!("SELECT {CAT_COLUMNS} FROM prompt_categories WHERE id = ?1"),
        params![id],
        row_to_category,
    )
    .optional()?
    .ok_or_else(|| AppError::NotFound(format!("提示词分类不存在: {id}")))
}

fn fetch_prompt(conn: &Connection, id: &str) -> AppResult<Prompt> {
    let paths = build_category_path_map(conn)?;
    let mut prompt = conn
        .query_row(
            &format!("SELECT {PROMPT_COLUMNS} FROM prompts WHERE id = ?1"),
            params![id],
            row_to_prompt,
        )
        .optional()?
        .ok_or_else(|| AppError::NotFound(format!("提示词不存在: {id}")))?;
    prompt.category_path = prompt
        .category_id
        .as_deref()
        .and_then(|cid| paths.get(cid))
        .cloned()
        .unwrap_or_else(|| "未分类".to_owned());
    Ok(prompt)
}

fn row_to_category(row: &Row<'_>) -> rusqlite::Result<PromptCategory> {
    Ok(PromptCategory {
        id: row.get("id")?,
        parent_id: row.get("parent_id")?,
        name: row.get("name")?,
        sort_order: row.get("sort_order")?,
        created_at: row.get("created_at")?,
        updated_at: row.get("updated_at")?,
    })
}

fn row_to_prompt(row: &Row<'_>) -> rusqlite::Result<Prompt> {
    let tags_json: String = row.get("tags_json")?;
    Ok(Prompt {
        id: row.get("id")?,
        category_id: row.get("category_id")?,
        category_path: String::new(),
        title: row.get("title")?,
        content: row.get("content")?,
        tags: parse_tags(&tags_json),
        is_favorite: row.get("is_favorite")?,
        is_pinned: row.get("is_pinned")?,
        usage_count: row.get("usage_count")?,
        last_used_at: row.get("last_used_at")?,
        sort_order: row.get("sort_order")?,
        created_at: row.get("created_at")?,
        updated_at: row.get("updated_at")?,
    })
}

fn escape_like_prompt(token: &str) -> String {
    let mut out = String::with_capacity(token.len());
    for ch in token.chars() {
        if matches!(ch, '\\' | '%' | '_') {
            out.push('\\');
        }
        out.push(ch);
    }
    out
}

pub(crate) fn parse_tags(json: &str) -> Vec<String> {
    serde_json::from_str::<Vec<String>>(json).unwrap_or_default()
}

fn serialize_tags(tags: &[String]) -> AppResult<String> {
    serde_json::to_string(tags).map_err(|err| AppError::Internal(format!("序列化标签失败: {err}")))
}

fn normalize_tags(raw: Vec<String>) -> Vec<String> {
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for item in raw {
        let trimmed = item.trim();
        if trimmed.is_empty() {
            continue;
        }
        if seen.insert(trimmed.to_lowercase()) {
            out.push(trimmed.to_owned());
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use std::{fs, path::Path, path::PathBuf};

    use super::PromptService;
    use crate::db::DbHandle;
    use crate::domain::{
        error::AppError,
        event::EventBus,
        prompt::{
            CreatePromptCategoryInput, CreatePromptInput, PromptFilter, UpdatePromptCategoryInput,
            UpdatePromptInput,
        },
    };
    use crate::services::search_service::SearchService;

    #[test]
    fn categories_prompts_usage_delete_preservation_and_search() {
        let root: PathBuf =
            std::env::temp_dir().join(format!("atlas-prompt-{}", uuid::Uuid::new_v4()));
        let db = DbHandle::open(&root.join("data")).expect("open db");
        let service = PromptService::new(db.clone(), EventBus::new());
        let search = SearchService::new(db.clone());

        let parent = service
            .create_category(CreatePromptCategoryInput {
                parent_id: None,
                name: "通用".into(),
            })
            .expect("parent");
        let child = service
            .create_category(CreatePromptCategoryInput {
                parent_id: Some(parent.id.clone()),
                name: "心法".into(),
            })
            .expect("child");

        // 防环校验
        assert!(matches!(
            service.update_category(
                &parent.id,
                UpdatePromptCategoryInput {
                    parent_id: Some(child.id.clone()),
                    ..Default::default()
                },
            ),
            Err(AppError::Validation(_))
        ));

        let prompt = service
            .create_prompt(CreatePromptInput {
                category_id: Some(child.id.clone()),
                title: "代码审查".into(),
                content: "请审查 {{代码}} 的并发边界".into(),
                tags: vec!["Rust".into(), "rust".into(), "审查".into()],
                ..Default::default()
            })
            .expect("prompt");
        assert_eq!(prompt.tags, vec!["Rust", "审查"]);
        assert_eq!(prompt.category_path, "通用 / 心法");

        // 按父分类可包含子分类提示词
        assert_eq!(
            service
                .list_prompts(PromptFilter {
                    category_id: Some(parent.id.clone()),
                    ..Default::default()
                })
                .expect("subtree")
                .len(),
            1
        );

        // 收藏与使用次数不影响 updated_at
        let before_updated = prompt.updated_at.clone();
        let fav = service
            .update_prompt(
                &prompt.id,
                UpdatePromptInput {
                    is_favorite: Some(true),
                    ..Default::default()
                },
            )
            .expect("fav");
        assert!(fav.is_favorite);
        assert_eq!(fav.updated_at, before_updated);

        let used = service.record_prompt_used(&prompt.id).expect("used");
        assert_eq!(used.usage_count, 1);
        assert!(used.last_used_at.is_some());
        assert_eq!(used.updated_at, before_updated);

        // 全局搜索与重建均能命中提示词
        assert_eq!(search.search("并发边界", None).expect("fts").len(), 1);
        search.rebuild_index().expect("rebuild");
        assert_eq!(
            search.search("并发边界", None).expect("fts rebuilt").len(),
            1
        );

        // 删除子分类时保留提示词并归入未分类
        service.delete_category(&child.id).expect("del cat");
        let after = service.get_prompt(&prompt.id).expect("still exists");
        assert_eq!(after.category_id, None);
        assert_eq!(after.category_path, "未分类");

        drop((search, service, db));
        fs::remove_dir_all(&root).expect("cleanup");
    }

    #[test]
    fn imports_real_prompt_vault_db_idempotently_when_present() {
        let src_db = Path::new(r"D:\desktop\xd\prompt-tools\data\promptvault.db");
        if !src_db.is_file() {
            return;
        }
        let root: PathBuf =
            std::env::temp_dir().join(format!("atlas-pv-import-{}", uuid::Uuid::new_v4()));
        let db = DbHandle::open(&root.join("data")).expect("open db");
        let service = PromptService::new(db.clone(), EventBus::new());

        let first = service.import_from_prompt_vault_db(src_db).expect("first");
        assert_eq!(first.imported_categories, 8);
        assert_eq!(first.imported_prompts, 61);
        assert_eq!(
            service
                .list_prompts(PromptFilter {
                    favorite_only: true,
                    ..Default::default()
                })
                .expect("favs")
                .len(),
            12
        );
        assert_eq!(
            service
                .list_prompts(PromptFilter {
                    uncategorized_only: true,
                    ..Default::default()
                })
                .expect("uncat")
                .len(),
            4
        );

        // 二次导入完全幂等
        let second = service.import_from_prompt_vault_db(src_db).expect("second");
        assert_eq!(second.imported_categories, 0);
        assert_eq!(second.imported_prompts, 0);
        assert_eq!(second.skipped_prompts, 61);

        drop((service, db));
        fs::remove_dir_all(&root).expect("cleanup");
    }

    #[test]
    fn import_breaks_two_hop_category_cycles() {
        let root =
            std::env::temp_dir().join(format!("atlas-prompt-cycle-{}", uuid::Uuid::new_v4()));
        let db = DbHandle::open(&root.join("data")).expect("open");
        let service = PromptService::new(db.clone(), EventBus::new());
        let src_db = root.join("cycle.db");
        {
            let conn = rusqlite::Connection::open(&src_db).expect("open src");
            conn.execute_batch(
                "CREATE TABLE categories (id TEXT PRIMARY KEY, name TEXT NOT NULL, parent_id TEXT, sort_order INTEGER NOT NULL);
                 CREATE TABLE prompts (id TEXT PRIMARY KEY, category TEXT, title TEXT NOT NULL, content TEXT NOT NULL, tags_json TEXT NOT NULL, is_favorite INTEGER NOT NULL, usage_count INTEGER NOT NULL, last_used_at TEXT, sort_order INTEGER NOT NULL, created_at TEXT NOT NULL, updated_at TEXT NOT NULL);
                 INSERT INTO categories VALUES ('a', 'A', 'b', 0), ('b', 'B', 'a', 1);",
            )
            .expect("seed cycle");
        }
        let imp = service
            .import_from_prompt_vault_db(&src_db)
            .expect("import");
        assert_eq!(imp.imported_categories, 2);
        let cats = service.list_categories().expect("cats");
        let rooted = cats.iter().filter(|c| c.parent_id.is_none()).count();
        assert!(rooted >= 1, "导入必须打断 A->B->A 环路，至少有一个根节点");

        drop((service, db));
        fs::remove_dir_all(&root).expect("cleanup");
    }
}
