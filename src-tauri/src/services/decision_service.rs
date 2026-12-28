//! 轻量 MADR 架构决策业务逻辑。

use rusqlite::{Connection, OptionalExtension, Row, Transaction, params};
use uuid::Uuid;

use crate::db::DbHandle;
use crate::domain::{
    decision::{CreateDecisionInput, Decision, DecisionStatus, UpdateDecisionInput},
    error::{AppError, AppResult},
    event::{DomainEvent, EventBus},
    harvest::{Harvest, HarvestKind},
    now_utc_rfc3339, today_utc_date,
};
use crate::services::{
    clean_nullable,
    harvest_service::{insert_harvest_in_tx, link_harvest_source},
    search_indexer::{EntityType, SearchDoc, SearchIndexer},
    unknown_db_value,
};

const COLUMNS: &str = "id, project_id, title, status, decided_on, context_md, alternatives_md, \
                       choice_md, rationale_md, superseded_by_id, created_at, updated_at";

pub struct DecisionService {
    db: DbHandle,
    events: EventBus,
}

impl DecisionService {
    pub fn new(db: DbHandle, events: EventBus) -> Self {
        Self { db, events }
    }

    pub fn create(&self, input: CreateDecisionInput) -> AppResult<Decision> {
        let title = input.title.trim();
        if title.is_empty() {
            return Err(AppError::Validation("决策标题不能为空".into()));
        }
        let project_id = input.project_id.trim();
        if project_id.is_empty() {
            return Err(AppError::Validation("必须指定所属项目".into()));
        }
        let now = now_utc_rfc3339();
        let decided_on = match clean_nullable(input.decided_on) {
            Some(raw) => crate::domain::validate_iso_date(&raw, "决策日期")?,
            None => today_utc_date(),
        };
        let decision = Decision {
            id: Uuid::now_v7().to_string(),
            project_id: project_id.to_owned(),
            title: title.to_owned(),
            status: input.status.unwrap_or(DecisionStatus::Proposed),
            decided_on,
            context_md: input.context_md,
            alternatives_md: input.alternatives_md,
            choice_md: input.choice_md,
            rationale_md: input.rationale_md,
            superseded_by_id: clean_nullable(input.superseded_by_id),
            created_at: now.clone(),
            updated_at: now,
        };

        self.db.with_conn(|conn| {
            let tx = conn.transaction()?;
            tx.execute(
                "INSERT INTO decisions (
                    id, project_id, title, status, decided_on, context_md, alternatives_md,
                    choice_md, rationale_md, superseded_by_id, created_at, updated_at
                 ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?11)",
                params![
                    decision.id,
                    decision.project_id,
                    decision.title,
                    decision.status.as_str(),
                    decision.decided_on,
                    decision.context_md,
                    decision.alternatives_md,
                    decision.choice_md,
                    decision.rationale_md,
                    decision.superseded_by_id,
                    decision.created_at,
                ],
            )?;
            index_decision(&tx, &decision)?;
            tx.commit()?;
            Ok::<(), AppError>(())
        })?;

        self.events.publish(&DomainEvent::DecisionCreated {
            id: decision.id.clone(),
        });
        Ok(decision)
    }

    pub fn get(&self, id: &str) -> AppResult<Decision> {
        self.db.with_conn(|conn| fetch_decision(conn, id))
    }

    pub fn list_for_project(&self, project_id: &str) -> AppResult<Vec<Decision>> {
        self.db.with_conn(|conn| {
            let mut stmt = conn.prepare(&format!(
                "SELECT {COLUMNS} FROM decisions WHERE project_id = ?1
                 ORDER BY decided_on DESC, updated_at DESC"
            ))?;
            let rows = stmt.query_map(params![project_id], row_to_decision)?;
            Ok(rows.collect::<Result<Vec<_>, _>>()?)
        })
    }

    pub fn update(&self, id: &str, input: UpdateDecisionInput) -> AppResult<Decision> {
        let updated = self.db.with_conn(|conn| {
            let tx = conn.transaction()?;
            let mut decision = fetch_decision(&tx, id)?;

            if let Some(title) = input.title {
                let trimmed = title.trim();
                if trimmed.is_empty() {
                    return Err(AppError::Validation("决策标题不能为空".into()));
                }
                decision.title = trimmed.to_owned();
            }
            if let Some(status) = input.status {
                decision.status = status;
            }
            if let Some(raw_date) = input.decided_on {
                let trimmed = raw_date.trim();
                if trimmed.is_empty() {
                    return Err(AppError::Validation("决策日期不能为空".into()));
                }
                decision.decided_on = crate::domain::validate_iso_date(trimmed, "决策日期")?;
            }
            if let Some(v) = input.context_md {
                decision.context_md = v;
            }
            if let Some(v) = input.alternatives_md {
                decision.alternatives_md = v;
            }
            if let Some(v) = input.choice_md {
                decision.choice_md = v;
            }
            if let Some(v) = input.rationale_md {
                decision.rationale_md = v;
            }
            if input.superseded_by_id.is_some() {
                let next_id = clean_nullable(input.superseded_by_id);
                if next_id.as_deref() == Some(id) {
                    return Err(AppError::Validation("决策不能被自身替代".into()));
                }
                decision.superseded_by_id = next_id;
            }
            decision.updated_at = now_utc_rfc3339();

            tx.execute(
                "UPDATE decisions SET
                    title = ?1, status = ?2, decided_on = ?3, context_md = ?4,
                    alternatives_md = ?5, choice_md = ?6, rationale_md = ?7,
                    superseded_by_id = ?8, updated_at = ?9
                 WHERE id = ?10",
                params![
                    decision.title,
                    decision.status.as_str(),
                    decision.decided_on,
                    decision.context_md,
                    decision.alternatives_md,
                    decision.choice_md,
                    decision.rationale_md,
                    decision.superseded_by_id,
                    decision.updated_at,
                    decision.id,
                ],
            )?;
            index_decision(&tx, &decision)?;
            tx.commit()?;
            Ok::<Decision, AppError>(decision)
        })?;

        self.events.publish(&DomainEvent::DecisionUpdated {
            id: updated.id.clone(),
        });
        Ok(updated)
    }

    pub fn delete(&self, id: &str) -> AppResult<()> {
        self.db.with_conn(|conn| {
            let tx = conn.transaction()?;
            let _ = fetch_decision(&tx, id)?;
            SearchIndexer::delete(&tx, EntityType::Decision, id)?;
            tx.execute(
                "DELETE FROM entity_links WHERE
                    (source_type = 'decision' AND source_id = ?1)
                    OR (target_type = 'decision' AND target_id = ?1)",
                params![id],
            )?;
            tx.execute("DELETE FROM decisions WHERE id = ?1", params![id])?;
            tx.commit()?;
            Ok::<(), AppError>(())
        })?;

        self.events
            .publish(&DomainEvent::DecisionDeleted { id: id.to_owned() });
        Ok(())
    }

    /// 从高价值 ADR 一键提炼生成 STAR 收获草稿（幂等去重：已提炼过则返回既有亮点）。
    pub fn extract_star_harvest(&self, decision_id: &str) -> AppResult<Harvest> {
        let (harvest, created) = self.db.with_conn(|conn| {
            let tx = conn.transaction()?;
            let decision = fetch_decision(&tx, decision_id)?;
            let existing_id: Option<String> = tx
                .query_row(
                    "SELECT target_id FROM entity_links
                     WHERE source_type = 'decision' AND source_id = ?1
                       AND target_type = 'harvest' AND relation_type = 'derived_from'
                     LIMIT 1",
                    params![&decision.id],
                    |row| row.get(0),
                )
                .optional()?;
            if let Some(hid) = existing_id
                && let Ok(existing) =
                    crate::services::harvest_service::fetch_harvest_in_tx(&tx, &hid)
            {
                return Ok::<(Harvest, bool), AppError>((existing, false));
            }
            let action = [
                (!decision.choice_md.trim().is_empty())
                    .then(|| format!("**最终选择**\n{}", decision.choice_md.trim())),
                (!decision.rationale_md.trim().is_empty())
                    .then(|| format!("**权衡理由与代价**\n{}", decision.rationale_md.trim())),
            ]
            .into_iter()
            .flatten()
            .collect::<Vec<_>>()
            .join("\n\n");

            let now = now_utc_rfc3339();
            let draft = Harvest {
                id: Uuid::now_v7().to_string(),
                project_id: decision.project_id.clone(),
                kind: HarvestKind::Star,
                title: format!("架构决策：{}", decision.title),
                content_md: String::new(),
                star_situation_md: decision.context_md,
                star_task_md: decision.alternatives_md,
                star_action_md: action,
                star_result_md: String::new(),
                evidence_md: String::new(),
                resume_line: String::new(),
                is_interview_focus: false,
                sources: Vec::new(),
                created_at: now.clone(),
                updated_at: now,
            };
            insert_harvest_in_tx(&tx, &draft)?;
            link_harvest_source(&tx, "decision", &decision.id, &draft.id)?;
            tx.commit()?;
            let mut loaded = draft;
            loaded.sources.push(crate::domain::harvest::HarvestSource {
                source_type: "decision".to_owned(),
                source_id: decision.id,
                title: decision.title,
                project_id: Some(decision.project_id),
            });
            Ok::<(Harvest, bool), AppError>((loaded, true))
        })?;

        if created {
            self.events.publish(&DomainEvent::HarvestCreated {
                id: harvest.id.clone(),
            });
        }
        Ok(harvest)
    }
}

pub(crate) fn index_decision(tx: &Transaction<'_>, decision: &Decision) -> AppResult<()> {
    let body = [
        decision.context_md.as_str(),
        decision.alternatives_md.as_str(),
        decision.choice_md.as_str(),
        decision.rationale_md.as_str(),
    ]
    .into_iter()
    .filter(|s| !s.is_empty())
    .collect::<Vec<_>>()
    .join("\n");
    SearchIndexer::upsert(
        tx,
        SearchDoc {
            entity_type: EntityType::Decision,
            entity_id: &decision.id,
            project_id: Some(&decision.project_id),
            title: &decision.title,
            updated_at: &decision.updated_at,
            body: &body,
        },
    )
}

fn fetch_decision(conn: &Connection, id: &str) -> AppResult<Decision> {
    conn.query_row(
        &format!("SELECT {COLUMNS} FROM decisions WHERE id = ?1"),
        params![id],
        row_to_decision,
    )
    .optional()?
    .ok_or_else(|| AppError::NotFound(format!("架构决策不存在: {id}")))
}

pub(crate) fn row_to_decision(row: &Row<'_>) -> rusqlite::Result<Decision> {
    let status: String = row.get("status")?;
    Ok(Decision {
        id: row.get("id")?,
        project_id: row.get("project_id")?,
        title: row.get("title")?,
        status: DecisionStatus::from_db(&status)
            .ok_or_else(|| unknown_db_value("决策状态", &status))?,
        decided_on: row.get("decided_on")?,
        context_md: row.get("context_md")?,
        alternatives_md: row.get("alternatives_md")?,
        choice_md: row.get("choice_md")?,
        rationale_md: row.get("rationale_md")?,
        superseded_by_id: row.get("superseded_by_id")?,
        created_at: row.get("created_at")?,
        updated_at: row.get("updated_at")?,
    })
}

#[cfg(test)]
mod tests {
    use std::{fs, path::PathBuf};

    use super::{CreateDecisionInput, DecisionService};
    use crate::db::DbHandle;
    use crate::domain::{
        decision::{DecisionStatus, UpdateDecisionInput},
        error::AppError,
        event::EventBus,
    };

    #[test]
    fn decision_rejects_self_supersede_and_extracts_star() {
        let root: PathBuf =
            std::env::temp_dir().join(format!("atlas-adr-{}", uuid::Uuid::new_v4()));
        let db = DbHandle::open(&root.join("data")).expect("open db");
        let service = DecisionService::new(db.clone(), EventBus::new());
        db.with_conn(|conn| {
            conn.execute("INSERT INTO projects (id, name) VALUES ('p1', 'Atlas')", [])?;
            Ok::<_, AppError>(())
        })
        .expect("project");

        let d1 = service
            .create(CreateDecisionInput {
                project_id: "p1".into(),
                title: "采用纯 Markdown 单一真源".into(),
                context_md: "双格式易漂移".into(),
                alternatives_md: "ProseMirror JSON + MD".into(),
                choice_md: "Tiptap v3 @tiptap/markdown".into(),
                rationale_md: "导出与外部 MCP 同源".into(),
                ..Default::default()
            })
            .expect("create");
        assert!(matches!(
            service.update(
                &d1.id,
                UpdateDecisionInput {
                    superseded_by_id: Some(d1.id.clone()),
                    status: Some(DecisionStatus::Superseded),
                    ..Default::default()
                },
            ),
            Err(AppError::Validation(_))
        ));

        let star = service.extract_star_harvest(&d1.id).expect("star");
        assert!(star.star_task_md.contains("ProseMirror JSON"));
        assert!(star.star_action_md.contains("Tiptap v3"));

        // 幂等去重：再次提炼返回同一条亮点
        let star_again = service.extract_star_harvest(&d1.id).expect("star again");
        assert_eq!(star_again.id, star.id);

        // 清空或非法日期必须被拒绝，不得静默保留旧值
        assert!(matches!(
            service.update(
                &d1.id,
                UpdateDecisionInput {
                    decided_on: Some("   ".into()),
                    ..Default::default()
                },
            ),
            Err(AppError::Validation(_))
        ));
        assert!(matches!(
            service.update(
                &d1.id,
                UpdateDecisionInput {
                    decided_on: Some("2026-02-30".into()),
                    ..Default::default()
                },
            ),
            Err(AppError::Validation(_))
        ));

        drop(service);
        drop(db);
        fs::remove_dir_all(&root).expect("clean up");
    }
}
