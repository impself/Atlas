//! 收获与项目亮点（含强类型 STAR 四列、证明材料、单条简历描述与来源追溯）业务逻辑。

use std::collections::HashMap;

use rusqlite::{Connection, OptionalExtension, Row, Transaction, params};
use uuid::Uuid;

use crate::db::DbHandle;
use crate::domain::{
    error::{AppError, AppResult},
    event::{DomainEvent, EventBus},
    harvest::{CreateHarvestInput, Harvest, HarvestKind, HarvestSource, UpdateHarvestInput},
    now_utc_rfc3339,
};
use crate::services::{
    search_indexer::{EntityType, SearchDoc, SearchIndexer},
    unknown_db_value,
};

const COLUMNS: &str = "id, project_id, kind, title, content_md, star_situation_md, \
                       star_task_md, star_action_md, star_result_md, \
                       evidence_md, resume_line, is_interview_focus, created_at, updated_at";

pub const RELATION_DERIVED_FROM: &str = "derived_from";

pub struct HarvestService {
    db: DbHandle,
    events: EventBus,
}

impl HarvestService {
    pub fn new(db: DbHandle, events: EventBus) -> Self {
        Self { db, events }
    }

    pub fn create(&self, input: CreateHarvestInput) -> AppResult<Harvest> {
        let title = input.title.trim();
        if title.is_empty() {
            return Err(AppError::Validation("亮点标题不能为空".into()));
        }
        let now = now_utc_rfc3339();
        let harvest = Harvest {
            id: Uuid::now_v7().to_string(),
            project_id: input.project_id.trim().to_owned(),
            kind: input.kind.unwrap_or(HarvestKind::Star),
            title: title.to_owned(),
            content_md: input.content_md,
            star_situation_md: input.star_situation_md,
            star_task_md: input.star_task_md,
            star_action_md: input.star_action_md,
            star_result_md: input.star_result_md,
            evidence_md: input.evidence_md,
            resume_line: input.resume_line.trim().to_owned(),
            is_interview_focus: input.is_interview_focus,
            sources: Vec::new(),
            created_at: now.clone(),
            updated_at: now,
        };
        if harvest.project_id.is_empty() {
            return Err(AppError::Validation("必须指定所属项目".into()));
        }

        self.db.with_conn(|conn| {
            let tx = conn.transaction()?;
            insert_harvest_in_tx(&tx, &harvest)?;
            tx.commit()?;
            Ok::<(), AppError>(())
        })?;

        self.events.publish(&DomainEvent::HarvestCreated {
            id: harvest.id.clone(),
        });
        Ok(harvest)
    }

    pub fn get(&self, id: &str) -> AppResult<Harvest> {
        self.db.with_conn(|conn| fetch_harvest(conn, id))
    }

    pub fn list_for_project(
        &self,
        project_id: &str,
        kind: Option<HarvestKind>,
    ) -> AppResult<Vec<Harvest>> {
        self.db.with_conn(|conn| {
            let sql = match kind {
                Some(_) => format!(
                    "SELECT {COLUMNS} FROM harvests WHERE project_id = ?1 AND kind = ?2 ORDER BY created_at DESC"
                ),
                None => format!(
                    "SELECT {COLUMNS} FROM harvests WHERE project_id = ?1 ORDER BY created_at DESC"
                ),
            };
            let mut stmt = conn.prepare(&sql)?;
            let mut items = match kind {
                Some(k) => stmt
                    .query_map(params![project_id, k.as_str()], row_to_harvest)?
                    .collect::<Result<Vec<_>, _>>()?,
                None => stmt
                    .query_map(params![project_id], row_to_harvest)?
                    .collect::<Result<Vec<_>, _>>()?,
            };
            let mut sources_map = fetch_sources_for_project(conn, project_id)?;
            for item in &mut items {
                item.sources = sources_map.remove(&item.id).unwrap_or_default();
            }
            Ok(items)
        })
    }

    pub fn update(&self, id: &str, input: UpdateHarvestInput) -> AppResult<Harvest> {
        let updated = self.db.with_conn(|conn| {
            let tx = conn.transaction()?;
            let mut harvest = fetch_harvest(&tx, id)?;

            if let Some(title) = input.title {
                let trimmed = title.trim();
                if trimmed.is_empty() {
                    return Err(AppError::Validation("亮点标题不能为空".into()));
                }
                harvest.title = trimmed.to_owned();
            }
            if let Some(kind) = input.kind {
                harvest.kind = kind;
            }
            if let Some(v) = input.content_md {
                harvest.content_md = v;
            }
            if let Some(v) = input.star_situation_md {
                harvest.star_situation_md = v;
            }
            if let Some(v) = input.star_task_md {
                harvest.star_task_md = v;
            }
            if let Some(v) = input.star_action_md {
                harvest.star_action_md = v;
            }
            if let Some(v) = input.star_result_md {
                harvest.star_result_md = v;
            }
            if let Some(v) = input.evidence_md {
                harvest.evidence_md = v;
            }
            if let Some(v) = input.resume_line {
                harvest.resume_line = v.trim().to_owned();
            }
            if let Some(focus) = input.is_interview_focus {
                harvest.is_interview_focus = focus;
            }
            harvest.updated_at = now_utc_rfc3339();

            tx.execute(
                "UPDATE harvests SET
                    kind = ?1, title = ?2, content_md = ?3, star_situation_md = ?4,
                    star_task_md = ?5, star_action_md = ?6, star_result_md = ?7,
                    evidence_md = ?8, resume_line = ?9, is_interview_focus = ?10, updated_at = ?11
                 WHERE id = ?12",
                params![
                    harvest.kind.as_str(),
                    harvest.title,
                    harvest.content_md,
                    harvest.star_situation_md,
                    harvest.star_task_md,
                    harvest.star_action_md,
                    harvest.star_result_md,
                    harvest.evidence_md,
                    harvest.resume_line,
                    harvest.is_interview_focus,
                    harvest.updated_at,
                    harvest.id,
                ],
            )?;
            index_harvest(&tx, &harvest)?;
            let loaded = fetch_harvest(&tx, &harvest.id)?;
            tx.commit()?;
            Ok::<Harvest, AppError>(loaded)
        })?;

        self.events.publish(&DomainEvent::HarvestUpdated {
            id: updated.id.clone(),
        });
        Ok(updated)
    }

    pub fn delete(&self, id: &str) -> AppResult<()> {
        self.db.with_conn(|conn| {
            let tx = conn.transaction()?;
            let _ = fetch_harvest(&tx, id)?;
            SearchIndexer::delete(&tx, EntityType::Harvest, id)?;
            tx.execute(
                "DELETE FROM entity_links WHERE
                    (source_type = 'harvest' AND source_id = ?1)
                    OR (target_type = 'harvest' AND target_id = ?1)",
                params![id],
            )?;
            tx.execute("DELETE FROM harvests WHERE id = ?1", params![id])?;
            tx.commit()?;
            Ok::<(), AppError>(())
        })?;

        self.events
            .publish(&DomainEvent::HarvestDeleted { id: id.to_owned() });
        Ok(())
    }
}

/// 在调用方事务内写入一条收获并同步全文索引（供踩坑/ADR 一键提炼复用）。
pub(crate) fn insert_harvest_in_tx(tx: &Transaction<'_>, harvest: &Harvest) -> AppResult<()> {
    tx.execute(
        "INSERT INTO harvests (
            id, project_id, kind, title, content_md,
            star_situation_md, star_task_md, star_action_md, star_result_md,
            evidence_md, resume_line, is_interview_focus, created_at, updated_at
         ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14)",
        params![
            harvest.id,
            harvest.project_id,
            harvest.kind.as_str(),
            harvest.title,
            harvest.content_md,
            harvest.star_situation_md,
            harvest.star_task_md,
            harvest.star_action_md,
            harvest.star_result_md,
            harvest.evidence_md,
            harvest.resume_line,
            harvest.is_interview_focus,
            harvest.created_at,
            harvest.updated_at,
        ],
    )?;
    index_harvest(tx, harvest)
}

/// 在提炼事务内记录 `source -> harvest` 的 `derived_from` 来源关系。
pub(crate) fn link_harvest_source(
    tx: &Transaction<'_>,
    source_type: &str,
    source_id: &str,
    harvest_id: &str,
) -> AppResult<()> {
    tx.execute(
        "INSERT OR IGNORE INTO entity_links (
            source_type, source_id, target_type, target_id, relation_type
         ) VALUES (?1, ?2, 'harvest', ?3, ?4)",
        params![source_type, source_id, harvest_id, RELATION_DERIVED_FROM],
    )?;
    Ok(())
}

pub(crate) fn index_harvest(tx: &Transaction<'_>, harvest: &Harvest) -> AppResult<()> {
    let body = [
        harvest.content_md.as_str(),
        harvest.star_situation_md.as_str(),
        harvest.star_task_md.as_str(),
        harvest.star_action_md.as_str(),
        harvest.star_result_md.as_str(),
        harvest.evidence_md.as_str(),
        harvest.resume_line.as_str(),
    ]
    .into_iter()
    .filter(|s| !s.is_empty())
    .collect::<Vec<_>>()
    .join("\n");
    SearchIndexer::upsert(
        tx,
        SearchDoc {
            entity_type: EntityType::Harvest,
            entity_id: &harvest.id,
            project_id: Some(&harvest.project_id),
            title: &harvest.title,
            updated_at: &harvest.updated_at,
            body: &body,
        },
    )
}

pub(crate) fn fetch_harvest_in_tx(conn: &Connection, id: &str) -> AppResult<Harvest> {
    fetch_harvest(conn, id)
}

fn fetch_harvest(conn: &Connection, id: &str) -> AppResult<Harvest> {
    let mut harvest = conn
        .query_row(
            &format!("SELECT {COLUMNS} FROM harvests WHERE id = ?1"),
            params![id],
            row_to_harvest,
        )
        .optional()?
        .ok_or_else(|| AppError::NotFound(format!("亮点记录不存在: {id}")))?;
    harvest.sources = fetch_single_harvest_sources(conn, id)?;
    Ok(harvest)
}

fn fetch_single_harvest_sources(
    conn: &Connection,
    harvest_id: &str,
) -> AppResult<Vec<HarvestSource>> {
    let mut stmt = conn.prepare(
        "SELECT el.source_type, el.source_id,
                CASE el.source_type
                    WHEN 'pitfall' THEN f.title
                    WHEN 'decision' THEN d.title
                END AS title,
                CASE el.source_type
                    WHEN 'pitfall' THEN f.project_id
                    WHEN 'decision' THEN d.project_id
                END AS project_id
         FROM entity_links el
         LEFT JOIN pitfalls f ON el.source_type = 'pitfall' AND f.id = el.source_id
         LEFT JOIN decisions d ON el.source_type = 'decision' AND d.id = el.source_id
         WHERE el.target_type = 'harvest'
           AND el.target_id = ?1
           AND el.relation_type = ?2
           AND (f.id IS NOT NULL OR d.id IS NOT NULL)
         ORDER BY el.created_at ASC",
    )?;
    let rows = stmt.query_map(params![harvest_id, RELATION_DERIVED_FROM], |row| {
        Ok(HarvestSource {
            source_type: row.get("source_type")?,
            source_id: row.get("source_id")?,
            title: row.get("title")?,
            project_id: row.get("project_id")?,
        })
    })?;
    Ok(rows.collect::<Result<Vec<_>, _>>()?)
}

fn fetch_sources_for_project(
    conn: &Connection,
    project_id: &str,
) -> AppResult<HashMap<String, Vec<HarvestSource>>> {
    let mut stmt = conn.prepare(
        "SELECT el.target_id AS harvest_id, el.source_type, el.source_id,
                CASE el.source_type
                    WHEN 'pitfall' THEN f.title
                    WHEN 'decision' THEN d.title
                END AS title,
                CASE el.source_type
                    WHEN 'pitfall' THEN f.project_id
                    WHEN 'decision' THEN d.project_id
                END AS project_id
         FROM entity_links el
         JOIN harvests h ON el.target_type = 'harvest' AND h.id = el.target_id
         LEFT JOIN pitfalls f ON el.source_type = 'pitfall' AND f.id = el.source_id
         LEFT JOIN decisions d ON el.source_type = 'decision' AND d.id = el.source_id
         WHERE h.project_id = ?1
           AND el.relation_type = ?2
           AND (f.id IS NOT NULL OR d.id IS NOT NULL)
         ORDER BY el.created_at ASC",
    )?;
    let mut map: HashMap<String, Vec<HarvestSource>> = HashMap::new();
    let rows = stmt.query_map(params![project_id, RELATION_DERIVED_FROM], |row| {
        Ok((
            row.get::<_, String>("harvest_id")?,
            HarvestSource {
                source_type: row.get("source_type")?,
                source_id: row.get("source_id")?,
                title: row.get("title")?,
                project_id: row.get("project_id")?,
            },
        ))
    })?;
    for row in rows {
        let (harvest_id, source) = row?;
        map.entry(harvest_id).or_default().push(source);
    }
    Ok(map)
}

pub(crate) fn row_to_harvest(row: &Row<'_>) -> rusqlite::Result<Harvest> {
    let kind: String = row.get("kind")?;
    Ok(Harvest {
        id: row.get("id")?,
        project_id: row.get("project_id")?,
        kind: HarvestKind::from_db(&kind).ok_or_else(|| unknown_db_value("收获类型", &kind))?,
        title: row.get("title")?,
        content_md: row.get("content_md")?,
        star_situation_md: row.get("star_situation_md")?,
        star_task_md: row.get("star_task_md")?,
        star_action_md: row.get("star_action_md")?,
        star_result_md: row.get("star_result_md")?,
        evidence_md: row.get("evidence_md")?,
        resume_line: row.get("resume_line")?,
        is_interview_focus: row.get("is_interview_focus")?,
        sources: Vec::new(),
        created_at: row.get("created_at")?,
        updated_at: row.get("updated_at")?,
    })
}
