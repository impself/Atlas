//! 收获与里程碑（含强类型 STAR 卡片）业务逻辑。

use rusqlite::{Connection, OptionalExtension, Row, Transaction, params};
use uuid::Uuid;

use crate::db::DbHandle;
use crate::domain::{
    error::{AppError, AppResult},
    event::{DomainEvent, EventBus},
    harvest::{CreateHarvestInput, Harvest, HarvestKind, UpdateHarvestInput},
    now_utc_rfc3339,
};
use crate::services::{
    search_indexer::{EntityType, SearchDoc, SearchIndexer},
    unknown_db_value,
};

const COLUMNS: &str = "id, project_id, kind, title, content_md, star_situation_md, \
                       star_task_md, star_action_md, star_result_md, created_at, updated_at";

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
            return Err(AppError::Validation("收获标题不能为空".into()));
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
            let rows = match kind {
                Some(k) => stmt.query_map(params![project_id, k.as_str()], row_to_harvest)?,
                None => stmt.query_map(params![project_id], row_to_harvest)?,
            };
            Ok(rows.collect::<Result<Vec<_>, _>>()?)
        })
    }

    pub fn update(&self, id: &str, input: UpdateHarvestInput) -> AppResult<Harvest> {
        let updated = self.db.with_conn(|conn| {
            let tx = conn.transaction()?;
            let mut harvest = fetch_harvest(&tx, id)?;

            if let Some(title) = input.title {
                let trimmed = title.trim();
                if trimmed.is_empty() {
                    return Err(AppError::Validation("收获标题不能为空".into()));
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
            harvest.updated_at = now_utc_rfc3339();

            tx.execute(
                "UPDATE harvests SET
                    kind = ?1, title = ?2, content_md = ?3, star_situation_md = ?4,
                    star_task_md = ?5, star_action_md = ?6, star_result_md = ?7, updated_at = ?8
                 WHERE id = ?9",
                params![
                    harvest.kind.as_str(),
                    harvest.title,
                    harvest.content_md,
                    harvest.star_situation_md,
                    harvest.star_task_md,
                    harvest.star_action_md,
                    harvest.star_result_md,
                    harvest.updated_at,
                    harvest.id,
                ],
            )?;
            index_harvest(&tx, &harvest)?;
            tx.commit()?;
            Ok::<Harvest, AppError>(harvest)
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
            created_at, updated_at
         ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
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
            harvest.created_at,
            harvest.updated_at,
        ],
    )?;
    index_harvest(tx, harvest)
}

pub(crate) fn index_harvest(tx: &Transaction<'_>, harvest: &Harvest) -> AppResult<()> {
    let body = [
        harvest.content_md.as_str(),
        harvest.star_situation_md.as_str(),
        harvest.star_task_md.as_str(),
        harvest.star_action_md.as_str(),
        harvest.star_result_md.as_str(),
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
            body: &body,
        },
    )
}

fn fetch_harvest(conn: &Connection, id: &str) -> AppResult<Harvest> {
    conn.query_row(
        &format!("SELECT {COLUMNS} FROM harvests WHERE id = ?1"),
        params![id],
        row_to_harvest,
    )
    .optional()?
    .ok_or_else(|| AppError::NotFound(format!("收获记录不存在: {id}")))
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
        created_at: row.get("created_at")?,
        updated_at: row.get("updated_at")?,
    })
}
