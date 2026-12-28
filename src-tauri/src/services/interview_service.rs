//! 项目面试题与复习业务逻辑：CRUD、严格单项目范围、筛选与事务化全文索引。

use rusqlite::{
    Connection, OptionalExtension, Row, Transaction, params, params_from_iter, types::Value,
};
use uuid::Uuid;

use crate::db::DbHandle;
use crate::domain::{
    error::{AppError, AppResult},
    event::{DomainEvent, EventBus},
    interview::{
        CreateInterviewQuestionInput, InterviewQuestion, InterviewQuestionFilter, MasteryStatus,
        UpdateInterviewQuestionInput,
    },
    now_utc_rfc3339,
};
use crate::services::{
    search_indexer::{EntityType, SearchDoc, SearchIndexer},
    unknown_db_value,
};

const COLUMNS: &str = "id, project_id, question, category, answer_md, follow_up_md, \
                       mastery_status, created_at, updated_at";

pub struct InterviewService {
    db: DbHandle,
    events: EventBus,
}

impl InterviewService {
    pub fn new(db: DbHandle, events: EventBus) -> Self {
        Self { db, events }
    }

    /// 新建项目面试题（仅题目与所属项目必填，默认待准备 `todo`）。
    pub fn create(&self, input: CreateInterviewQuestionInput) -> AppResult<InterviewQuestion> {
        let question = input.question.trim();
        if question.is_empty() {
            return Err(AppError::Validation("面试题目不能为空".into()));
        }
        let project_id = input.project_id.trim();
        if project_id.is_empty() {
            return Err(AppError::Validation("必须指定所属项目".into()));
        }
        let category = input
            .category
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("general")
            .to_owned();
        let now = now_utc_rfc3339();
        let item = InterviewQuestion {
            id: Uuid::now_v7().to_string(),
            project_id: project_id.to_owned(),
            question: question.to_owned(),
            category,
            answer_md: input.answer_md,
            follow_up_md: input.follow_up_md,
            mastery_status: input.mastery_status.unwrap_or(MasteryStatus::Todo),
            created_at: now.clone(),
            updated_at: now,
        };

        self.db.with_conn(|conn| {
            let tx = conn.transaction()?;
            tx.execute(
                "INSERT INTO interview_questions (
                    id, project_id, question, category, answer_md, follow_up_md,
                    mastery_status, created_at, updated_at
                 ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?8)",
                params![
                    item.id,
                    item.project_id,
                    item.question,
                    item.category,
                    item.answer_md,
                    item.follow_up_md,
                    item.mastery_status.as_str(),
                    item.created_at,
                ],
            )?;
            index_interview_question(&tx, &item)?;
            tx.commit()?;
            Ok::<(), AppError>(())
        })?;

        self.events.publish(&DomainEvent::InterviewQuestionCreated {
            id: item.id.clone(),
        });
        Ok(item)
    }

    pub fn get(&self, id: &str) -> AppResult<InterviewQuestion> {
        self.db.with_conn(|conn| fetch_question(conn, id))
    }

    /// 列出单个项目内的面试题（可按分类与掌握情况筛选，按最近更新倒序）。
    pub fn list(&self, filter: InterviewQuestionFilter) -> AppResult<Vec<InterviewQuestion>> {
        let project_id = filter.project_id.trim();
        if project_id.is_empty() {
            return Err(AppError::Validation("必须指定所属项目".into()));
        }
        self.db.with_conn(|conn| {
            let mut clauses = vec!["project_id = ?".to_owned()];
            let mut values = vec![Value::Text(project_id.to_owned())];

            if let Some(category) = filter
                .category
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                clauses.push("category = ?".to_owned());
                values.push(Value::Text(category.to_owned()));
            }
            if let Some(status) = filter.mastery_status {
                clauses.push("mastery_status = ?".to_owned());
                values.push(Value::Text(status.as_str().to_owned()));
            }

            let sql = format!(
                "SELECT {COLUMNS} FROM interview_questions WHERE {} ORDER BY updated_at DESC, id ASC",
                clauses.join(" AND ")
            );
            let mut stmt = conn.prepare(&sql)?;
            let rows = stmt.query_map(params_from_iter(values), row_to_question)?;
            Ok(rows.collect::<Result<Vec<_>, _>>()?)
        })
    }

    pub fn update(
        &self,
        id: &str,
        input: UpdateInterviewQuestionInput,
    ) -> AppResult<InterviewQuestion> {
        let updated = self.db.with_conn(|conn| {
            let tx = conn.transaction()?;
            let mut item = fetch_question(&tx, id)?;

            if let Some(question) = input.question {
                let trimmed = question.trim();
                if trimmed.is_empty() {
                    return Err(AppError::Validation("面试题目不能为空".into()));
                }
                item.question = trimmed.to_owned();
            }
            if let Some(category) = input.category {
                let trimmed = category.trim();
                item.category = if trimmed.is_empty() {
                    "general".to_owned()
                } else {
                    trimmed.to_owned()
                };
            }
            if let Some(answer) = input.answer_md {
                item.answer_md = answer;
            }
            if let Some(follow_up) = input.follow_up_md {
                item.follow_up_md = follow_up;
            }
            if let Some(status) = input.mastery_status {
                item.mastery_status = status;
            }
            item.updated_at = now_utc_rfc3339();

            tx.execute(
                "UPDATE interview_questions SET
                    question = ?1, category = ?2, answer_md = ?3, follow_up_md = ?4,
                    mastery_status = ?5, updated_at = ?6
                 WHERE id = ?7",
                params![
                    item.question,
                    item.category,
                    item.answer_md,
                    item.follow_up_md,
                    item.mastery_status.as_str(),
                    item.updated_at,
                    item.id,
                ],
            )?;
            index_interview_question(&tx, &item)?;
            tx.commit()?;
            Ok::<InterviewQuestion, AppError>(item)
        })?;

        self.events.publish(&DomainEvent::InterviewQuestionUpdated {
            id: updated.id.clone(),
        });
        Ok(updated)
    }

    pub fn delete(&self, id: &str) -> AppResult<()> {
        self.db.with_conn(|conn| {
            let tx = conn.transaction()?;
            let _ = fetch_question(&tx, id)?;
            SearchIndexer::delete(&tx, EntityType::InterviewQuestion, id)?;
            tx.execute(
                "DELETE FROM entity_links WHERE
                    (source_type = 'interview_question' AND source_id = ?1)
                    OR (target_type = 'interview_question' AND target_id = ?1)",
                params![id],
            )?;
            tx.execute("DELETE FROM interview_questions WHERE id = ?1", params![id])?;
            tx.commit()?;
            Ok::<(), AppError>(())
        })?;

        self.events
            .publish(&DomainEvent::InterviewQuestionDeleted { id: id.to_owned() });
        Ok(())
    }
}

/// 供 `SearchService::rebuild_index` 复用的全量面试题索引函数（与单条写入共用内容规则）。
pub(crate) fn index_all_interview_questions(tx: &Transaction<'_>) -> AppResult<u32> {
    let mut stmt = tx.prepare(&format!("SELECT {COLUMNS} FROM interview_questions"))?;
    let mut total = 0;
    for row in stmt.query_map([], row_to_question)? {
        index_interview_question(tx, &row?)?;
        total += 1;
    }
    Ok(total)
}

pub(crate) fn index_interview_question(
    tx: &Transaction<'_>,
    item: &InterviewQuestion,
) -> AppResult<()> {
    let body = [
        item.category.as_str(),
        item.answer_md.as_str(),
        item.follow_up_md.as_str(),
    ]
    .into_iter()
    .filter(|s| !s.is_empty())
    .collect::<Vec<_>>()
    .join("\n");
    SearchIndexer::upsert(
        tx,
        SearchDoc {
            entity_type: EntityType::InterviewQuestion,
            entity_id: &item.id,
            project_id: Some(&item.project_id),
            title: &item.question,
            body: &body,
        },
    )
}

fn fetch_question(conn: &Connection, id: &str) -> AppResult<InterviewQuestion> {
    conn.query_row(
        &format!("SELECT {COLUMNS} FROM interview_questions WHERE id = ?1"),
        params![id],
        row_to_question,
    )
    .optional()?
    .ok_or_else(|| AppError::NotFound(format!("面试题不存在: {id}")))
}

fn row_to_question(row: &Row<'_>) -> rusqlite::Result<InterviewQuestion> {
    let mastery: String = row.get("mastery_status")?;
    Ok(InterviewQuestion {
        id: row.get("id")?,
        project_id: row.get("project_id")?,
        question: row.get("question")?,
        category: row.get("category")?,
        answer_md: row.get("answer_md")?,
        follow_up_md: row.get("follow_up_md")?,
        mastery_status: MasteryStatus::from_db(&mastery)
            .ok_or_else(|| unknown_db_value("掌握情况", &mastery))?,
        created_at: row.get("created_at")?,
        updated_at: row.get("updated_at")?,
    })
}

#[cfg(test)]
mod tests {
    use std::{fs, path::PathBuf};

    use super::InterviewService;
    use crate::db::DbHandle;
    use crate::domain::{
        error::AppError,
        event::EventBus,
        interview::{
            CreateInterviewQuestionInput, InterviewQuestionFilter, MasteryStatus,
            UpdateInterviewQuestionInput,
        },
    };
    use crate::services::search_service::SearchService;

    #[test]
    fn crud_project_isolation_filters_and_search_rebuild() {
        let root: PathBuf =
            std::env::temp_dir().join(format!("atlas-interview-{}", uuid::Uuid::new_v4()));
        let db = DbHandle::open(&root.join("data")).expect("open db");
        db.with_conn(|conn| {
            conn.execute(
                "INSERT INTO projects (id, name) VALUES ('p1', 'Atlas'), ('p2', 'Other')",
                [],
            )?;
            Ok::<_, AppError>(())
        })
        .expect("seed projects");

        let service = InterviewService::new(db.clone(), EventBus::new());
        let search = SearchService::new(db.clone());

        let q1 = service
            .create(CreateInterviewQuestionInput {
                project_id: "p1".into(),
                question: "为何选用 WAL 模式？".into(),
                category: Some("存储".into()),
                answer_md: "读写并发互不阻塞".into(),
                follow_up_md: "异常退出怎么恢复？".into(),
                ..Default::default()
            })
            .expect("create q1");
        assert_eq!(q1.mastery_status, MasteryStatus::Todo);

        let _q2 = service
            .create(CreateInterviewQuestionInput {
                project_id: "p2".into(),
                question: "其他项目的题目".into(),
                ..Default::default()
            })
            .expect("create q2");

        // 严格跨项目隔离
        assert_eq!(
            service
                .list(InterviewQuestionFilter {
                    project_id: "p1".into(),
                    ..Default::default()
                })
                .expect("list p1")
                .len(),
            1
        );

        let updated = service
            .update(
                &q1.id,
                UpdateInterviewQuestionInput {
                    mastery_status: Some(MasteryStatus::Mastered),
                    ..Default::default()
                },
            )
            .expect("update");
        assert_eq!(updated.mastery_status, MasteryStatus::Mastered);

        assert_eq!(
            service
                .list(InterviewQuestionFilter {
                    project_id: "p1".into(),
                    category: Some("存储".into()),
                    mastery_status: Some(MasteryStatus::Mastered),
                })
                .expect("filter")
                .len(),
            1
        );

        // 搜索与重建均覆盖面试题
        assert_eq!(search.search("读写并发", None).expect("search").len(), 1);
        search.rebuild_index().expect("rebuild");
        assert_eq!(
            search
                .search("读写并发", None)
                .expect("after rebuild")
                .len(),
            1
        );

        service.delete(&q1.id).expect("delete");
        assert!(
            search
                .search("读写并发", None)
                .expect("after delete")
                .is_empty()
        );

        drop((search, service, db));
        fs::remove_dir_all(&root).expect("clean up");
    }
}
