//! 求职投递业务逻辑：投递 CRUD、项目与简历版本绑定、多轮面试管理与知识库「面经」单事务联动。

use std::collections::{HashMap, HashSet};

use rusqlite::{
    Connection, OptionalExtension, Transaction, params, params_from_iter, types::Value,
};
use uuid::Uuid;

use crate::db::DbHandle;
use crate::domain::{
    career::{
        ApplicationProjectBindingInput, ApplicationProjectBrief, ApplicationProjectView,
        CreateInterviewRoundInput, CreateJobApplicationInput, InterviewRoundResult,
        JobApplicationDetail, JobApplicationFilter, JobApplicationStatus, JobApplicationSummary,
        JobInterviewRoundView, ProjectApplicationBacklink, UpdateInterviewRoundInput,
        UpdateJobApplicationInput,
    },
    error::{AppError, AppResult},
    event::{DomainEvent, EventBus},
    kb::KbNote,
    now_utc_rfc3339, validate_iso_date,
};
use crate::services::{
    clean_nullable,
    kb_service::{build_folder_path_map, reindex_note_by_id},
    link_service::REL_REFERENCES_NOTE,
    search_indexer::{EntityType, SearchDoc, SearchIndexer},
    unknown_db_value,
};

const INTERVIEW_NOTE_FOLDER_NAME: &str = "面经";
const INTERVIEW_NOTE_TEMPLATE: &str = "\
## 面试概况

## 项目深挖

## 基础知识与八股

## 算法与手撕

## 复盘与待补齐
";

pub struct CareerService {
    db: DbHandle,
    events: EventBus,
}

impl CareerService {
    pub fn new(db: DbHandle, events: EventBus) -> Self {
        Self { db, events }
    }

    pub fn list_applications(
        &self,
        filter: JobApplicationFilter,
    ) -> AppResult<Vec<JobApplicationSummary>> {
        self.db.with_conn(|conn| {
            let mut clauses: Vec<String> = Vec::new();
            let mut values: Vec<Value> = Vec::new();

            if let Some(status) = filter.status {
                clauses.push("a.status = ?".to_owned());
                values.push(Value::Text(status.as_str().to_owned()));
            }
            if let Some(channel) = filter
                .channel
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                clauses.push("a.channel = ?".to_owned());
                values.push(Value::Text(channel.to_owned()));
            }
            if let Some(query) = filter
                .query
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                for token in query.split_whitespace() {
                    let pattern = format!("%{}%", escape_like(token));
                    clauses.push(
                        "(a.company LIKE ? ESCAPE '\\' OR a.role_title LIKE ? ESCAPE '\\' \
                          OR a.city LIKE ? ESCAPE '\\' OR a.channel LIKE ? ESCAPE '\\' \
                          OR a.resume_note LIKE ? ESCAPE '\\' OR a.jd_md LIKE ? ESCAPE '\\' \
                          OR a.notes_md LIKE ? ESCAPE '\\' \
                          OR EXISTS (SELECT 1 FROM job_application_projects ap \
                                     JOIN projects p ON p.id = ap.project_id \
                                     WHERE ap.application_id = a.id AND p.name LIKE ? ESCAPE '\\'))"
                            .to_owned(),
                    );
                    for _ in 0..8 {
                        values.push(Value::Text(pattern.clone()));
                    }
                }
            }

            let where_sql = if clauses.is_empty() {
                String::new()
            } else {
                format!("WHERE {}", clauses.join(" AND "))
            };
            let sql = format!(
                "SELECT a.id, a.company, a.role_title, a.city, a.channel, a.job_url,
                        a.resume_note, a.status, a.applied_on, a.created_at, a.updated_at
                 FROM job_applications a
                 {where_sql}
                 ORDER BY a.updated_at DESC, a.id ASC"
            );
            let mut stmt = conn.prepare(&sql)?;
            let mut items = stmt
                .query_map(params_from_iter(values), |row| {
                    let raw_status: String = row.get(7)?;
                    let status = JobApplicationStatus::from_db(&raw_status)
                        .ok_or_else(|| unknown_db_value("投递状态", &raw_status))?;
                    Ok(JobApplicationSummary {
                        id: row.get(0)?,
                        company: row.get(1)?,
                        role_title: row.get(2)?,
                        city: row.get(3)?,
                        channel: row.get(4)?,
                        job_url: row.get(5)?,
                        resume_note: row.get(6)?,
                        status,
                        applied_on: row.get(8)?,
                        projects: Vec::new(),
                        latest_round: None,
                        round_count: 0,
                        note_count: 0,
                        created_at: row.get(9)?,
                        updated_at: row.get(10)?,
                    })
                })?
                .collect::<Result<Vec<_>, _>>()?;

            if !items.is_empty() {
                let mut projects_map = fetch_all_project_briefs(conn)?;
                let round_stats = fetch_all_round_stats(conn)?;
                for item in &mut items {
                    if let Some(proj) = projects_map.remove(&item.id) {
                        item.projects = proj;
                    }
                    if let Some(stats) = round_stats.get(&item.id) {
                        item.latest_round = stats.latest_round.clone();
                        item.round_count = stats.round_count;
                        item.note_count = stats.note_count;
                    }
                }
            }
            Ok(items)
        })
    }

    pub fn get_application(&self, id: &str) -> AppResult<JobApplicationDetail> {
        self.db.with_conn(|conn| fetch_application_detail(conn, id))
    }

    pub fn create_application(
        &self,
        input: CreateJobApplicationInput,
    ) -> AppResult<JobApplicationDetail> {
        let company = require_non_empty(&input.company, "公司名称")?;
        let role_title = require_non_empty(&input.role_title, "岗位名称")?;
        let applied_on = match clean_nullable(input.applied_on) {
            Some(raw) => Some(validate_iso_date(&raw, "投递日期")?),
            None => None,
        };
        let status = input.status.unwrap_or(JobApplicationStatus::Applied);
        let id = Uuid::now_v7().to_string();
        let now = now_utc_rfc3339();

        let detail = self.db.with_conn(|conn| {
            let tx = conn.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
            tx.execute(
                "INSERT INTO job_applications (
                    id, company, role_title, city, channel, job_url, resume_note,
                    status, applied_on, jd_md, notes_md, created_at, updated_at
                 ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?12)",
                params![
                    id,
                    company,
                    role_title,
                    input.city.unwrap_or_default().trim(),
                    input.channel.unwrap_or_default().trim(),
                    input.job_url.unwrap_or_default().trim(),
                    input.resume_note.unwrap_or_default().trim(),
                    status.as_str(),
                    applied_on,
                    input.jd_md.unwrap_or_default(),
                    input.notes_md.unwrap_or_default(),
                    now,
                ],
            )?;
            if let Some(bindings) = input.projects {
                replace_application_projects(&tx, &id, &bindings, &now)?;
            }
            reindex_application_in_tx(&tx, &id)?;
            let loaded = fetch_application_detail(&tx, &id)?;
            tx.commit()?;
            Ok::<JobApplicationDetail, AppError>(loaded)
        })?;

        self.events.publish(&DomainEvent::JobApplicationCreated {
            id: detail.id.clone(),
        });
        Ok(detail)
    }

    pub fn update_application(
        &self,
        id: &str,
        input: UpdateJobApplicationInput,
    ) -> AppResult<JobApplicationDetail> {
        let now = now_utc_rfc3339();
        let detail = self.db.with_conn(|conn| {
            let tx = conn.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
            let mut current = fetch_application_detail(&tx, id)?;

            if let Some(company) = input.company {
                current.company = require_non_empty(&company, "公司名称")?;
            }
            if let Some(role_title) = input.role_title {
                current.role_title = require_non_empty(&role_title, "岗位名称")?;
            }
            if let Some(city) = input.city {
                current.city = city.trim().to_owned();
            }
            if let Some(channel) = input.channel {
                current.channel = channel.trim().to_owned();
            }
            if let Some(job_url) = input.job_url {
                current.job_url = job_url.trim().to_owned();
            }
            if let Some(resume_note) = input.resume_note {
                current.resume_note = resume_note.trim().to_owned();
            }
            if let Some(status) = input.status {
                current.status = status;
            }
            if input.applied_on.is_some() {
                current.applied_on = match clean_nullable(input.applied_on) {
                    Some(raw) => Some(validate_iso_date(&raw, "投递日期")?),
                    None => None,
                };
            }
            if let Some(jd_md) = input.jd_md {
                current.jd_md = jd_md;
            }
            if let Some(notes_md) = input.notes_md {
                current.notes_md = notes_md;
            }

            tx.execute(
                "UPDATE job_applications SET
                    company = ?1, role_title = ?2, city = ?3, channel = ?4, job_url = ?5,
                    resume_note = ?6, status = ?7, applied_on = ?8, jd_md = ?9, notes_md = ?10,
                    updated_at = ?11
                 WHERE id = ?12",
                params![
                    current.company,
                    current.role_title,
                    current.city,
                    current.channel,
                    current.job_url,
                    current.resume_note,
                    current.status.as_str(),
                    current.applied_on,
                    current.jd_md,
                    current.notes_md,
                    now,
                    id,
                ],
            )?;
            reindex_application_in_tx(&tx, id)?;
            let loaded = fetch_application_detail(&tx, id)?;
            tx.commit()?;
            Ok::<JobApplicationDetail, AppError>(loaded)
        })?;

        self.events.publish(&DomainEvent::JobApplicationUpdated {
            id: detail.id.clone(),
        });
        Ok(detail)
    }

    pub fn set_application_projects(
        &self,
        application_id: &str,
        projects: Vec<ApplicationProjectBindingInput>,
    ) -> AppResult<JobApplicationDetail> {
        let now = now_utc_rfc3339();
        let detail = self.db.with_conn(|conn| {
            let tx = conn.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
            ensure_application_exists(&tx, application_id)?;
            replace_application_projects(&tx, application_id, &projects, &now)?;
            touch_application(&tx, application_id, &now)?;
            reindex_application_in_tx(&tx, application_id)?;
            let loaded = fetch_application_detail(&tx, application_id)?;
            tx.commit()?;
            Ok::<JobApplicationDetail, AppError>(loaded)
        })?;

        self.events.publish(&DomainEvent::JobApplicationUpdated {
            id: detail.id.clone(),
        });
        Ok(detail)
    }

    pub fn delete_application(&self, id: &str) -> AppResult<()> {
        self.db.with_conn(|conn| {
            let tx = conn.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
            ensure_application_exists(&tx, id)?;
            SearchIndexer::delete(&tx, EntityType::JobApplication, id)?;
            // 外键级联删除关联项目与面试轮次；kb_notes 面经笔记完整保留
            tx.execute("DELETE FROM job_applications WHERE id = ?1", params![id])?;
            tx.commit()?;
            Ok::<(), AppError>(())
        })?;

        self.events
            .publish(&DomainEvent::JobApplicationDeleted { id: id.to_owned() });
        Ok(())
    }

    pub fn create_interview_round(
        &self,
        input: CreateInterviewRoundInput,
    ) -> AppResult<JobInterviewRoundView> {
        let round_name = require_non_empty(&input.round_name, "面试轮次名称")?;
        let application_id = require_non_empty(&input.application_id, "所属投递")?;
        let result = input.result.unwrap_or(InterviewRoundResult::Pending);
        let scheduled_at = clean_nullable(input.scheduled_at);
        let summary = input.summary.unwrap_or_default().trim().to_owned();
        let now = now_utc_rfc3339();
        let id = Uuid::now_v7().to_string();

        let view = self.db.with_conn(|conn| {
            let tx = conn.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
            ensure_application_exists(&tx, &application_id)?;
            let next_order: i32 = tx.query_row(
                "SELECT COALESCE(MAX(sort_order) + 1, 0) FROM job_interview_rounds WHERE application_id = ?1",
                params![&application_id],
                |r| r.get(0),
            )?;
            tx.execute(
                "INSERT INTO job_interview_rounds (
                    id, application_id, round_name, scheduled_at, result, summary,
                    note_id, sort_order, created_at, updated_at
                 ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, NULL, ?7, ?8, ?8)",
                params![
                    id,
                    application_id,
                    round_name,
                    scheduled_at,
                    result.as_str(),
                    summary,
                    next_order,
                    now,
                ],
            )?;
            touch_application(&tx, &application_id, &now)?;
            reindex_application_in_tx(&tx, &application_id)?;
            let loaded = fetch_round_view(&tx, &id)?;
            tx.commit()?;
            Ok::<JobInterviewRoundView, AppError>(loaded)
        })?;

        self.events.publish(&DomainEvent::JobApplicationUpdated {
            id: view.application_id.clone(),
        });
        Ok(view)
    }

    pub fn update_interview_round(
        &self,
        id: &str,
        input: UpdateInterviewRoundInput,
    ) -> AppResult<JobInterviewRoundView> {
        let now = now_utc_rfc3339();
        let view = self.db.with_conn(|conn| {
            let tx = conn.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
            let mut current = fetch_round_view(&tx, id)?;

            if let Some(round_name) = input.round_name {
                current.round_name = require_non_empty(&round_name, "面试轮次名称")?;
            }
            if input.scheduled_at.is_some() {
                current.scheduled_at = clean_nullable(input.scheduled_at);
            }
            if let Some(result) = input.result {
                current.result = result;
            }
            if let Some(summary) = input.summary {
                current.summary = summary.trim().to_owned();
            }
            if let Some(sort_order) = input.sort_order {
                current.sort_order = sort_order;
            }

            tx.execute(
                "UPDATE job_interview_rounds SET
                    round_name = ?1, scheduled_at = ?2, result = ?3, summary = ?4,
                    sort_order = ?5, updated_at = ?6
                 WHERE id = ?7",
                params![
                    current.round_name,
                    current.scheduled_at,
                    current.result.as_str(),
                    current.summary,
                    current.sort_order,
                    now,
                    id,
                ],
            )?;
            touch_application(&tx, &current.application_id, &now)?;
            reindex_application_in_tx(&tx, &current.application_id)?;
            let loaded = fetch_round_view(&tx, id)?;
            tx.commit()?;
            Ok::<JobInterviewRoundView, AppError>(loaded)
        })?;

        self.events.publish(&DomainEvent::JobApplicationUpdated {
            id: view.application_id.clone(),
        });
        Ok(view)
    }

    pub fn delete_interview_round(&self, id: &str) -> AppResult<()> {
        let now = now_utc_rfc3339();
        let application_id = self.db.with_conn(|conn| {
            let tx = conn.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
            let app_id: String = tx
                .query_row(
                    "SELECT application_id FROM job_interview_rounds WHERE id = ?1",
                    params![id],
                    |r| r.get(0),
                )
                .optional()?
                .ok_or_else(|| AppError::NotFound(format!("面试轮次不存在: {id}")))?;
            tx.execute(
                "DELETE FROM job_interview_rounds WHERE id = ?1",
                params![id],
            )?;
            touch_application(&tx, &app_id, &now)?;
            reindex_application_in_tx(&tx, &app_id)?;
            tx.commit()?;
            Ok::<String, AppError>(app_id)
        })?;

        self.events
            .publish(&DomainEvent::JobApplicationUpdated { id: application_id });
        Ok(())
    }

    /// 在单个写事务内串联「面经」文件夹、标准知识库笔记、当前面试轮次与关联项目双向引用。
    pub fn create_round_interview_note(
        &self,
        round_id: &str,
        custom_title: Option<String>,
    ) -> AppResult<KbNote> {
        let now = now_utc_rfc3339();
        let (note, application_id) = self.db.with_conn(|conn| {
            let tx = conn.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
            let (app_id, round_name, existing_note_id, company, role_title): (
                String,
                String,
                Option<String>,
                String,
                String,
            ) = tx
                .query_row(
                    "SELECT r.application_id, r.round_name, r.note_id, a.company, a.role_title
                     FROM job_interview_rounds r
                     JOIN job_applications a ON a.id = r.application_id
                     WHERE r.id = ?1",
                    params![round_id],
                    |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
                )
                .optional()?
                .ok_or_else(|| AppError::NotFound(format!("面试轮次不存在: {round_id}")))?;

            if existing_note_id.is_some() {
                return Err(AppError::Conflict(
                    "该面试轮次已关联面经笔记，请先解绑后再新建".into(),
                ));
            }

            // 1. 查找根目录「面经」文件夹；不存在则自动创建
            let folder_id = find_or_create_interview_folder(&tx, &now)?;

            // 2. 创建预填结构的标准 Markdown 笔记并同步写入搜索索引
            let title = clean_nullable(custom_title)
                .unwrap_or_else(|| format!("{company} - {role_title} - {round_name}面经"));
            let note_id = Uuid::now_v7().to_string();
            tx.execute(
                "INSERT INTO kb_notes (
                    id, folder_id, title, content_md, is_favorite, last_accessed_at, created_at, updated_at
                 ) VALUES (?1, ?2, ?3, ?4, 0, NULL, ?5, ?5)",
                params![note_id, folder_id, title, INTERVIEW_NOTE_TEMPLATE, now],
            )?;
            reindex_note_by_id(&tx, &note_id)?;

            // 3. 回写当前面试轮次的 note_id
            tx.execute(
                "UPDATE job_interview_rounds SET note_id = ?1, updated_at = ?2 WHERE id = ?3",
                params![note_id, now, round_id],
            )?;

            // 4. 自动为该投递关联的所有项目建立 references_note 双向引用
            link_application_projects_to_note(&tx, &app_id, &note_id, &now)?;
            touch_application(&tx, &app_id, &now)?;
            reindex_application_in_tx(&tx, &app_id)?;

            let folder_paths = build_folder_path_map(&tx)?;
            let folder_path = folder_paths
                .get(&folder_id)
                .cloned()
                .unwrap_or_else(|| INTERVIEW_NOTE_FOLDER_NAME.to_owned());
            let loaded = KbNote {
                id: note_id,
                folder_id: Some(folder_id),
                folder_path,
                title,
                content_md: INTERVIEW_NOTE_TEMPLATE.to_owned(),
                is_favorite: false,
                last_accessed_at: None,
                skills: Vec::new(),
                created_at: now.clone(),
                updated_at: now,
            };
            tx.commit()?;
            Ok::<(KbNote, String), AppError>((loaded, app_id))
        })?;

        self.events.publish(&DomainEvent::KbNoteCreated {
            id: note.id.clone(),
        });
        self.events
            .publish(&DomainEvent::JobApplicationUpdated { id: application_id });
        Ok(note)
    }

    /// 将面试轮次绑定到一篇已有的知识库笔记，并同步为关联项目建立引用。
    pub fn bind_round_existing_note(
        &self,
        round_id: &str,
        note_id: &str,
    ) -> AppResult<JobInterviewRoundView> {
        let now = now_utc_rfc3339();
        let view = self.db.with_conn(|conn| {
            let tx = conn.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
            let note_exists: bool = tx.query_row(
                "SELECT EXISTS(SELECT 1 FROM kb_notes WHERE id = ?1)",
                params![note_id],
                |r| r.get(0),
            )?;
            if !note_exists {
                return Err(AppError::NotFound(format!("笔记不存在: {note_id}")));
            }
            let app_id: String = tx
                .query_row(
                    "SELECT application_id FROM job_interview_rounds WHERE id = ?1",
                    params![round_id],
                    |r| r.get(0),
                )
                .optional()?
                .ok_or_else(|| AppError::NotFound(format!("面试轮次不存在: {round_id}")))?;
            tx.execute(
                "UPDATE job_interview_rounds SET note_id = ?1, updated_at = ?2 WHERE id = ?3",
                params![note_id, now, round_id],
            )?;
            link_application_projects_to_note(&tx, &app_id, note_id, &now)?;
            touch_application(&tx, &app_id, &now)?;
            reindex_application_in_tx(&tx, &app_id)?;
            let loaded = fetch_round_view(&tx, round_id)?;
            tx.commit()?;
            Ok::<JobInterviewRoundView, AppError>(loaded)
        })?;

        self.events.publish(&DomainEvent::JobApplicationUpdated {
            id: view.application_id.clone(),
        });
        Ok(view)
    }

    /// 解除面试轮次与面经笔记的绑定（仅置 NULL，原笔记完整保留）。
    pub fn unbind_round_note(&self, round_id: &str) -> AppResult<JobInterviewRoundView> {
        let now = now_utc_rfc3339();
        let view = self.db.with_conn(|conn| {
            let tx = conn.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
            let app_id: String = tx
                .query_row(
                    "SELECT application_id FROM job_interview_rounds WHERE id = ?1",
                    params![round_id],
                    |r| r.get(0),
                )
                .optional()?
                .ok_or_else(|| AppError::NotFound(format!("面试轮次不存在: {round_id}")))?;
            tx.execute(
                "UPDATE job_interview_rounds SET note_id = NULL, updated_at = ?1 WHERE id = ?2",
                params![now, round_id],
            )?;
            touch_application(&tx, &app_id, &now)?;
            reindex_application_in_tx(&tx, &app_id)?;
            let loaded = fetch_round_view(&tx, round_id)?;
            tx.commit()?;
            Ok::<JobInterviewRoundView, AppError>(loaded)
        })?;

        self.events.publish(&DomainEvent::JobApplicationUpdated {
            id: view.application_id.clone(),
        });
        Ok(view)
    }

    /// 按项目反查关联的全部求职投递摘要。
    pub fn list_project_applications(
        &self,
        project_id: &str,
    ) -> AppResult<Vec<ProjectApplicationBacklink>> {
        self.db.with_conn(|conn| {
            let mut stmt = conn.prepare(
                "SELECT a.id, a.company, a.role_title, a.status,
                        COALESCE(v.label, av.label) AS variant_label, a.updated_at
                 FROM job_application_projects ap
                 JOIN job_applications a ON a.id = ap.application_id
                 LEFT JOIN project_resume_variants v ON v.id = ap.variant_id
                 LEFT JOIN project_resume_variants av
                   ON av.project_id = ap.project_id AND av.is_active = 1
                 WHERE ap.project_id = ?1
                 ORDER BY a.updated_at DESC, a.id ASC",
            )?;
            let rows = stmt.query_map(params![project_id], |r| {
                let raw_status: String = r.get(3)?;
                let status = JobApplicationStatus::from_db(&raw_status)
                    .ok_or_else(|| unknown_db_value("投递状态", &raw_status))?;
                Ok(ProjectApplicationBacklink {
                    application_id: r.get(0)?,
                    company: r.get(1)?,
                    role_title: r.get(2)?,
                    status,
                    variant_label: r.get(4)?,
                    updated_at: r.get(5)?,
                })
            })?;
            Ok(rows.collect::<Result<Vec<_>, _>>()?)
        })
    }
}

/// 供 `SearchService::rebuild_index` 复用的全量投递重建索引函数（批量拉取关联项目与面试轮次）。
pub(crate) fn index_all_applications(tx: &Transaction<'_>) -> AppResult<u32> {
    let mut projects_by_app: HashMap<String, Vec<String>> = HashMap::new();
    {
        let mut stmt = tx.prepare(
            "SELECT ap.application_id, p.name
             FROM job_application_projects ap
             JOIN projects p ON p.id = ap.project_id
             ORDER BY ap.sort_order ASC, ap.created_at ASC",
        )?;
        let rows = stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?;
        for row in rows {
            let (app_id, name) = row?;
            projects_by_app.entry(app_id).or_default().push(name);
        }
    }

    let mut rounds_by_app: HashMap<String, Vec<String>> = HashMap::new();
    {
        let mut stmt = tx.prepare(
            "SELECT application_id, round_name, summary
             FROM job_interview_rounds
             ORDER BY sort_order ASC, created_at ASC",
        )?;
        let rows = stmt.query_map([], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
            ))
        })?;
        for row in rows {
            let (app_id, round_name, summary) = row?;
            let entry = rounds_by_app.entry(app_id).or_default();
            entry.push(round_name);
            if !summary.is_empty() {
                entry.push(summary);
            }
        }
    }

    let mut stmt = tx.prepare(
        "SELECT id, company, role_title, city, channel, resume_note, jd_md, notes_md, updated_at
         FROM job_applications",
    )?;
    let rows = stmt
        .query_map([], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, String>(3)?,
                r.get::<_, String>(4)?,
                r.get::<_, String>(5)?,
                r.get::<_, String>(6)?,
                r.get::<_, String>(7)?,
                r.get::<_, String>(8)?,
            ))
        })?
        .collect::<Result<Vec<_>, _>>()?;

    let mut total = 0;
    for (id, company, role_title, city, channel, resume_note, jd_md, notes_md, updated_at) in rows {
        let title = format!("{company} · {role_title}");
        let mut parts: Vec<String> = [city, channel, resume_note, jd_md, notes_md]
            .into_iter()
            .filter(|s| !s.is_empty())
            .collect();
        if let Some(proj_names) = projects_by_app.remove(&id) {
            parts.extend(proj_names);
        }
        if let Some(round_texts) = rounds_by_app.remove(&id) {
            parts.extend(round_texts);
        }
        let body = parts.join("\n");
        SearchIndexer::insert_fresh(
            tx,
            SearchDoc {
                entity_type: EntityType::JobApplication,
                entity_id: &id,
                project_id: None,
                title: &title,
                updated_at: &updated_at,
                body: &body,
            },
        )?;
        total += 1;
    }
    Ok(total)
}

struct IndexableAppRow {
    company: String,
    role_title: String,
    city: String,
    channel: String,
    resume_note: String,
    jd_md: String,
    notes_md: String,
    updated_at: String,
}

struct RoundStats {
    latest_round: Option<String>,
    round_count: u32,
    note_count: u32,
}

fn reindex_application_in_tx(tx: &Transaction<'_>, id: &str) -> AppResult<()> {
    let row: Option<IndexableAppRow> = tx
        .query_row(
            "SELECT company, role_title, city, channel, resume_note, jd_md, notes_md, updated_at
             FROM job_applications WHERE id = ?1",
            params![id],
            |r| {
                Ok(IndexableAppRow {
                    company: r.get(0)?,
                    role_title: r.get(1)?,
                    city: r.get(2)?,
                    channel: r.get(3)?,
                    resume_note: r.get(4)?,
                    jd_md: r.get(5)?,
                    notes_md: r.get(6)?,
                    updated_at: r.get(7)?,
                })
            },
        )
        .optional()?;
    let Some(app) = row else {
        return Ok(());
    };

    let mut parts: Vec<String> = [
        app.city,
        app.channel,
        app.resume_note,
        app.jd_md,
        app.notes_md,
    ]
    .into_iter()
    .filter(|s| !s.is_empty())
    .collect();
    {
        let mut stmt = tx.prepare(
            "SELECT p.name
             FROM job_application_projects ap
             JOIN projects p ON p.id = ap.project_id
             WHERE ap.application_id = ?1
             ORDER BY ap.sort_order ASC, ap.created_at ASC",
        )?;
        let names = stmt
            .query_map(params![id], |r| r.get::<_, String>(0))?
            .collect::<Result<Vec<_>, _>>()?;
        parts.extend(names);
    }
    {
        let mut stmt = tx.prepare(
            "SELECT round_name, summary
             FROM job_interview_rounds
             WHERE application_id = ?1
             ORDER BY sort_order ASC, created_at ASC",
        )?;
        let rounds = stmt
            .query_map(params![id], |r| {
                Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
            })?
            .collect::<Result<Vec<_>, _>>()?;
        for (name, summary) in rounds {
            parts.push(name);
            if !summary.is_empty() {
                parts.push(summary);
            }
        }
    }

    let title = format!("{} · {}", app.company, app.role_title);
    let body = parts.join("\n");
    SearchIndexer::upsert(
        tx,
        SearchDoc {
            entity_type: EntityType::JobApplication,
            entity_id: id,
            project_id: None,
            title: &title,
            updated_at: &app.updated_at,
            body: &body,
        },
    )
}

fn find_or_create_interview_folder(tx: &Transaction<'_>, now: &str) -> AppResult<String> {
    let existing: Option<String> = tx
        .query_row(
            "SELECT id FROM kb_folders
             WHERE parent_id IS NULL AND name = ?1
             ORDER BY sort_order ASC, created_at ASC LIMIT 1",
            params![INTERVIEW_NOTE_FOLDER_NAME],
            |r| r.get(0),
        )
        .optional()?;
    if let Some(id) = existing {
        return Ok(id);
    }
    let id = Uuid::now_v7().to_string();
    tx.execute(
        "INSERT INTO kb_folders (id, parent_id, name, sort_order, created_at, updated_at)
         VALUES (?1, NULL, ?2, 0, ?3, ?3)",
        params![id, INTERVIEW_NOTE_FOLDER_NAME, now],
    )?;
    Ok(id)
}

fn link_application_projects_to_note(
    tx: &Transaction<'_>,
    application_id: &str,
    note_id: &str,
    now: &str,
) -> AppResult<()> {
    let project_ids: Vec<String> = {
        let mut stmt = tx.prepare(
            "SELECT project_id FROM job_application_projects
             WHERE application_id = ?1
             ORDER BY sort_order ASC, created_at ASC",
        )?;
        let rows = stmt.query_map(params![application_id], |r| r.get::<_, String>(0))?;
        rows.collect::<Result<Vec<_>, _>>()?
    };
    let mut insert = tx.prepare_cached(
        "INSERT OR IGNORE INTO entity_links (
            source_type, source_id, target_type, target_id, relation_type, created_at
         ) VALUES ('project', ?1, 'note', ?2, ?3, ?4)",
    )?;
    for project_id in project_ids {
        insert.execute(params![project_id, note_id, REL_REFERENCES_NOTE, now])?;
    }
    Ok(())
}

fn replace_application_projects(
    tx: &Transaction<'_>,
    application_id: &str,
    bindings: &[ApplicationProjectBindingInput],
    now: &str,
) -> AppResult<()> {
    tx.execute(
        "DELETE FROM job_application_projects WHERE application_id = ?1",
        params![application_id],
    )?;
    let mut seen = HashSet::new();
    let mut sort_order: i32 = 0;
    for binding in bindings {
        let project_id = binding.project_id.trim();
        if project_id.is_empty() || !seen.insert(project_id.to_owned()) {
            continue;
        }
        let project_exists: bool = tx.query_row(
            "SELECT EXISTS(SELECT 1 FROM projects WHERE id = ?1)",
            params![project_id],
            |r| r.get(0),
        )?;
        if !project_exists {
            return Err(AppError::Validation(format!(
                "关联的项目不存在: {project_id}"
            )));
        }
        let variant_id = clean_nullable(binding.variant_id.clone());
        if let Some(ref vid) = variant_id {
            let valid_variant: bool = tx.query_row(
                "SELECT EXISTS(SELECT 1 FROM project_resume_variants WHERE id = ?1 AND project_id = ?2)",
                params![vid, project_id],
                |r| r.get(0),
            )?;
            if !valid_variant {
                return Err(AppError::Validation(
                    "所选简历版本不存在或不属于该项目".into(),
                ));
            }
        }
        tx.execute(
            "INSERT INTO job_application_projects (
                application_id, project_id, variant_id, sort_order, created_at
             ) VALUES (?1, ?2, ?3, ?4, ?5)",
            params![application_id, project_id, variant_id, sort_order, now],
        )?;
        sort_order += 1;
    }
    Ok(())
}

fn fetch_application_detail(conn: &Connection, id: &str) -> AppResult<JobApplicationDetail> {
    let mut detail = conn
        .query_row(
            "SELECT id, company, role_title, city, channel, job_url, resume_note,
                    status, applied_on, jd_md, notes_md, created_at, updated_at
             FROM job_applications WHERE id = ?1",
            params![id],
            |r| {
                let raw_status: String = r.get(7)?;
                let status = JobApplicationStatus::from_db(&raw_status)
                    .ok_or_else(|| unknown_db_value("投递状态", &raw_status))?;
                Ok(JobApplicationDetail {
                    id: r.get(0)?,
                    company: r.get(1)?,
                    role_title: r.get(2)?,
                    city: r.get(3)?,
                    channel: r.get(4)?,
                    job_url: r.get(5)?,
                    resume_note: r.get(6)?,
                    status,
                    applied_on: r.get(8)?,
                    jd_md: r.get(9)?,
                    notes_md: r.get(10)?,
                    projects: Vec::new(),
                    rounds: Vec::new(),
                    created_at: r.get(11)?,
                    updated_at: r.get(12)?,
                })
            },
        )
        .optional()?
        .ok_or_else(|| AppError::NotFound(format!("投递记录不存在: {id}")))?;

    // 解析顺序：显式绑定 variant_id -> 该项目默认激活变体 -> projects.resume_md
    let mut p_stmt = conn.prepare(
        "SELECT ap.project_id, p.name, ap.variant_id,
                COALESCE(v.label, av.label) AS variant_label,
                COALESCE(v.content_md, av.content_md, p.resume_md) AS resolved_resume_md
         FROM job_application_projects ap
         JOIN projects p ON p.id = ap.project_id
         LEFT JOIN project_resume_variants v ON v.id = ap.variant_id
         LEFT JOIN project_resume_variants av
           ON av.project_id = ap.project_id AND av.is_active = 1
         WHERE ap.application_id = ?1
         ORDER BY ap.sort_order ASC, ap.created_at ASC",
    )?;
    detail.projects = p_stmt
        .query_map(params![id], |r| {
            Ok(ApplicationProjectView {
                project_id: r.get(0)?,
                project_name: r.get(1)?,
                variant_id: r.get(2)?,
                variant_label: r.get(3)?,
                resolved_resume_md: r.get(4)?,
            })
        })?
        .collect::<Result<Vec<_>, _>>()?;

    let folder_paths = build_folder_path_map(conn)?;
    let mut r_stmt = conn.prepare(
        "SELECT r.id, r.application_id, r.round_name, r.scheduled_at, r.result, r.summary,
                r.note_id, n.title, n.folder_id, r.sort_order, r.updated_at
         FROM job_interview_rounds r
         LEFT JOIN kb_notes n ON n.id = r.note_id
         WHERE r.application_id = ?1
         ORDER BY r.sort_order ASC, r.created_at ASC, r.id ASC",
    )?;
    detail.rounds = r_stmt
        .query_map(params![id], |r| {
            let raw_result: String = r.get(4)?;
            let result = InterviewRoundResult::from_db(&raw_result)
                .ok_or_else(|| unknown_db_value("面试轮次结果", &raw_result))?;
            let note_id: Option<String> = r.get(6)?;
            let folder_id: Option<String> = r.get(8)?;
            let note_folder_path = note_id.as_ref().map(|_| {
                folder_id
                    .as_deref()
                    .and_then(|fid| folder_paths.get(fid))
                    .cloned()
                    .unwrap_or_else(|| "根目录".to_owned())
            });
            Ok(JobInterviewRoundView {
                id: r.get(0)?,
                application_id: r.get(1)?,
                round_name: r.get(2)?,
                scheduled_at: r.get(3)?,
                result,
                summary: r.get(5)?,
                note_id,
                note_title: r.get(7)?,
                note_folder_path,
                sort_order: r.get(9)?,
                updated_at: r.get(10)?,
            })
        })?
        .collect::<Result<Vec<_>, _>>()?;

    Ok(detail)
}

fn fetch_round_view(conn: &Connection, round_id: &str) -> AppResult<JobInterviewRoundView> {
    let folder_paths = build_folder_path_map(conn)?;
    conn.query_row(
        "SELECT r.id, r.application_id, r.round_name, r.scheduled_at, r.result, r.summary,
                r.note_id, n.title, n.folder_id, r.sort_order, r.updated_at
         FROM job_interview_rounds r
         LEFT JOIN kb_notes n ON n.id = r.note_id
         WHERE r.id = ?1",
        params![round_id],
        |r| {
            let raw_result: String = r.get(4)?;
            let result = InterviewRoundResult::from_db(&raw_result)
                .ok_or_else(|| unknown_db_value("面试轮次结果", &raw_result))?;
            let note_id: Option<String> = r.get(6)?;
            let folder_id: Option<String> = r.get(8)?;
            let note_folder_path = note_id.as_ref().map(|_| {
                folder_id
                    .as_deref()
                    .and_then(|fid| folder_paths.get(fid))
                    .cloned()
                    .unwrap_or_else(|| "根目录".to_owned())
            });
            Ok(JobInterviewRoundView {
                id: r.get(0)?,
                application_id: r.get(1)?,
                round_name: r.get(2)?,
                scheduled_at: r.get(3)?,
                result,
                summary: r.get(5)?,
                note_id,
                note_title: r.get(7)?,
                note_folder_path,
                sort_order: r.get(9)?,
                updated_at: r.get(10)?,
            })
        },
    )
    .optional()?
    .ok_or_else(|| AppError::NotFound(format!("面试轮次不存在: {round_id}")))
}

fn fetch_all_project_briefs(
    conn: &Connection,
) -> AppResult<HashMap<String, Vec<ApplicationProjectBrief>>> {
    let mut stmt = conn.prepare(
        "SELECT ap.application_id, ap.project_id, p.name, ap.variant_id,
                COALESCE(v.label, av.label) AS variant_label
         FROM job_application_projects ap
         JOIN projects p ON p.id = ap.project_id
         LEFT JOIN project_resume_variants v ON v.id = ap.variant_id
         LEFT JOIN project_resume_variants av
           ON av.project_id = ap.project_id AND av.is_active = 1
         ORDER BY ap.sort_order ASC, ap.created_at ASC",
    )?;
    let mut map: HashMap<String, Vec<ApplicationProjectBrief>> = HashMap::new();
    let rows = stmt.query_map([], |r| {
        Ok((
            r.get::<_, String>(0)?,
            ApplicationProjectBrief {
                project_id: r.get(1)?,
                project_name: r.get(2)?,
                variant_id: r.get(3)?,
                variant_label: r.get(4)?,
            },
        ))
    })?;
    for row in rows {
        let (app_id, brief) = row?;
        map.entry(app_id).or_default().push(brief);
    }
    Ok(map)
}

fn fetch_all_round_stats(conn: &Connection) -> AppResult<HashMap<String, RoundStats>> {
    let mut stmt = conn.prepare(
        "SELECT application_id, round_name, note_id
         FROM job_interview_rounds
         ORDER BY sort_order ASC, created_at ASC, id ASC",
    )?;
    let mut map: HashMap<String, RoundStats> = HashMap::new();
    let rows = stmt.query_map([], |r| {
        Ok((
            r.get::<_, String>(0)?,
            r.get::<_, String>(1)?,
            r.get::<_, Option<String>>(2)?,
        ))
    })?;
    for row in rows {
        let (app_id, round_name, note_id) = row?;
        let entry = map.entry(app_id).or_insert(RoundStats {
            latest_round: None,
            round_count: 0,
            note_count: 0,
        });
        entry.latest_round = Some(round_name);
        entry.round_count = entry.round_count.saturating_add(1);
        if note_id.is_some() {
            entry.note_count = entry.note_count.saturating_add(1);
        }
    }
    Ok(map)
}

fn ensure_application_exists(conn: &Connection, id: &str) -> AppResult<()> {
    let exists: bool = conn.query_row(
        "SELECT EXISTS(SELECT 1 FROM job_applications WHERE id = ?1)",
        params![id],
        |r| r.get(0),
    )?;
    if !exists {
        return Err(AppError::NotFound(format!("投递记录不存在: {id}")));
    }
    Ok(())
}

fn touch_application(tx: &Transaction<'_>, id: &str, now: &str) -> AppResult<()> {
    tx.execute(
        "UPDATE job_applications SET updated_at = ?1 WHERE id = ?2",
        params![now, id],
    )?;
    Ok(())
}

fn require_non_empty(raw: &str, label: &str) -> AppResult<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(AppError::Validation(format!("{label}不能为空")));
    }
    Ok(trimmed.to_owned())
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
    use std::{fs, path::PathBuf};

    use super::CareerService;
    use crate::db::DbHandle;
    use crate::domain::{
        career::{
            ApplicationProjectBindingInput, CreateInterviewRoundInput, CreateJobApplicationInput,
            InterviewRoundResult, JobApplicationFilter, JobApplicationStatus,
            UpdateInterviewRoundInput, UpdateJobApplicationInput,
        },
        error::AppError,
        event::EventBus,
        kb::CreateKbNoteInput,
        project::CreateProjectInput,
        resume::SaveResumeVariantInput,
    };
    use crate::services::{
        asset_service::AssetService, kb_service::KbService, link_service::LinkService,
        project_service::ProjectService, resume_variant_service::ResumeVariantService,
        search_indexer::EntityType, search_service::SearchService,
    };

    const PNG_BYTES: &[u8] = &[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A, 8, 8, 8];

    #[test]
    fn career_end_to_end_links_kb_projects_search_and_asset_protection() {
        let root: PathBuf =
            std::env::temp_dir().join(format!("atlas-career-{}", uuid::Uuid::new_v4()));
        let db = DbHandle::open(&root.join("data")).expect("open db");
        let events = EventBus::new();

        let projects = ProjectService::new(db.clone(), events.clone());
        let variants = ResumeVariantService::new(db.clone());
        let kb = KbService::new(db.clone(), events.clone());
        let links = LinkService::new(db.clone(), events.clone());
        let career = CareerService::new(db.clone(), events);
        let search = SearchService::new(db.clone());
        let assets = AssetService::new(db.clone());

        let jd_img = assets.save_image(PNG_BYTES, None).expect("save img");

        let p1 = projects
            .create(CreateProjectInput {
                name: "Atlas 核心".into(),
                ..Default::default()
            })
            .expect("p1");
        let p2 = projects
            .create(CreateProjectInput {
                name: "Yuanjian 平台".into(),
                ..Default::default()
            })
            .expect("p2");
        let v_default = variants
            .create(SaveResumeVariantInput {
                project_id: p1.id.clone(),
                label: "默认主版本".into(),
                target_role: "后端".into(),
                jd_text: String::new(),
                focus_angle: "general".into(),
                content_md: "默认项目描述".into(),
                match_summary: Default::default(),
                set_active: true,
            })
            .expect("v_default");
        let v_infra = variants
            .create(SaveResumeVariantInput {
                project_id: p1.id.clone(),
                label: "Infra 定制版".into(),
                target_role: "Agent Infra".into(),
                jd_text: String::new(),
                focus_angle: "jd_aligned".into(),
                content_md: "针对 Infra 的项目描述".into(),
                match_summary: Default::default(),
                set_active: false,
            })
            .expect("v_infra");

        // 创建投递时绑定项目：p1 指定非默认变体，p2 不指定则回退默认/projects.resume_md
        assert!(matches!(
            career.create_application(CreateJobApplicationInput {
                company: "字节".into(),
                role_title: "Infra 研发".into(),
                applied_on: Some("2026-13-40".into()),
                ..Default::default()
            }),
            Err(AppError::Validation(_))
        ));
        let app = career
            .create_application(CreateJobApplicationInput {
                company: "字节跳动".into(),
                role_title: "Agent Infra 研发".into(),
                city: Some("北京".into()),
                channel: Some("官网内推".into()),
                resume_note: Some("2026-12 后端简历 v3".into()),
                status: Some(JobApplicationStatus::Interview),
                applied_on: Some("2026-12-29".into()),
                jd_md: Some(format!("熟悉 Rust 与 SQLite ![jd]({jd_img})")),
                notes_md: Some("重点关注并发控制".into()),
                projects: Some(vec![
                    ApplicationProjectBindingInput {
                        project_id: p1.id.clone(),
                        variant_id: Some(v_infra.id.clone()),
                    },
                    ApplicationProjectBindingInput {
                        project_id: p2.id.clone(),
                        variant_id: None,
                    },
                ]),
                ..Default::default()
            })
            .expect("create app");
        assert_eq!(app.projects.len(), 2);
        assert_eq!(app.projects[0].resolved_resume_md, "针对 Infra 的项目描述");
        assert_eq!(
            app.projects[0].variant_label.as_deref(),
            Some("Infra 定制版")
        );

        // AssetService 必须保护投递 jd_md 中的图片不被当作孤儿删除
        assert!(
            !assets
                .scan_orphans()
                .expect("orphans")
                .iter()
                .any(|o| o.rel_path == jd_img)
        );

        // 全局搜索与重建均能命中投递记录（包括短词与关联项目名）
        assert!(
            search
                .search("字节 Rust", None)
                .expect("search")
                .iter()
                .any(|h| h.entity_type == EntityType::JobApplication && h.entity_id == app.id)
        );
        search.rebuild_index().expect("rebuild");
        assert!(
            search
                .search("Yuanjian", None)
                .expect("search by project")
                .iter()
                .any(|h| h.entity_type == EntityType::JobApplication && h.entity_id == app.id)
        );

        // 删除指定变体后，投递关联自动置 NULL 并回退项目默认激活变体
        variants.delete(&v_infra.id).expect("delete variant");
        let after_del_variant = career.get_application(&app.id).expect("reload");
        assert_eq!(after_del_variant.projects[0].variant_id, None);
        assert_eq!(
            after_del_variant.projects[0].variant_label.as_deref(),
            Some(v_default.label.as_str())
        );
        assert_eq!(
            after_del_variant.projects[0].resolved_resume_md,
            "默认项目描述"
        );

        // 项目详情页反查投递
        let backlinks = career.list_project_applications(&p1.id).expect("proj apps");
        assert_eq!(backlinks.len(), 1);
        assert_eq!(backlinks[0].application_id, app.id);

        // 面试轮次 + 一键创建知识库「面经」笔记并自动打通项目双向引用
        let r1 = career
            .create_interview_round(CreateInterviewRoundInput {
                application_id: app.id.clone(),
                round_name: "一面".into(),
                scheduled_at: Some("2026-12-30 14:00".into()),
                result: Some(InterviewRoundResult::Pending),
                summary: Some("待准备".into()),
            })
            .expect("r1");
        let note = career
            .create_round_interview_note(&r1.id, None)
            .expect("create interview note");
        assert_eq!(note.folder_path, "面经");
        assert!(note.title.contains("字节跳动") && note.title.contains("一面面经"));
        assert!(note.content_md.contains("## 项目深挖"));

        // 重复创建必须拦截
        assert!(matches!(
            career.create_round_interview_note(&r1.id, None),
            Err(AppError::Conflict(_))
        ));

        // 再次给二面新建面经不得创建第二个「面经」文件夹
        let r2 = career
            .create_interview_round(CreateInterviewRoundInput {
                application_id: app.id.clone(),
                round_name: "二面".into(),
                ..Default::default()
            })
            .expect("r2");
        let note2 = career
            .create_round_interview_note(&r2.id, Some("自定义二面复盘".into()))
            .expect("note2");
        let folders = kb.list_folders().expect("folders");
        assert_eq!(folders.iter().filter(|f| f.name == "面经").count(), 1);
        assert_eq!(note2.title, "自定义二面复盘");

        // 笔记反向引用应同时包含面试轮次与关联的两个项目
        let note_bl = links.get_note_backlinks(&note.id).expect("note backlinks");
        assert_eq!(note_bl.interview_rounds.len(), 1);
        assert_eq!(note_bl.interview_rounds[0].round_id, r1.id);
        assert_eq!(note_bl.interview_rounds[0].company, "字节跳动");
        assert_eq!(note_bl.projects.len(), 2);

        // 搜索应能命中新建的面经笔记
        assert!(
            search
                .search("一面面经", None)
                .expect("search note")
                .iter()
                .any(|h| h.entity_type == EntityType::Note && h.entity_id == note.id)
        );

        // 更新轮次与投递摘要计数
        career
            .update_interview_round(
                &r1.id,
                UpdateInterviewRoundInput {
                    result: Some(InterviewRoundResult::Passed),
                    summary: Some("深挖连接池与事务".into()),
                    ..Default::default()
                },
            )
            .expect("update round");
        let list = career
            .list_applications(JobApplicationFilter {
                query: Some("连接池".into()),
                status: Some(JobApplicationStatus::Interview),
                channel: None,
            })
            .expect("list");
        // 注：query 不扫 rounds，改用公司名查询校验 summary 字段计数
        assert!(list.is_empty());
        // 全局搜索应同步命中轮次简评
        assert!(
            search
                .search("连接池", None)
                .expect("search round summary")
                .iter()
                .any(|h| h.entity_type == EntityType::JobApplication && h.entity_id == app.id)
        );
        let listed = career
            .list_applications(JobApplicationFilter {
                query: Some("字节".into()),
                ..Default::default()
            })
            .expect("list by company");
        assert_eq!(listed.len(), 1);
        assert_eq!(listed[0].round_count, 2);
        assert_eq!(listed[0].note_count, 2);
        assert_eq!(listed[0].latest_round.as_deref(), Some("二面"));

        // 解绑后可绑定已有笔记
        let extra_note = kb
            .create_note(CreateKbNoteInput {
                title: "已有八股笔记".into(),
                content_md: "内容".into(),
                ..Default::default()
            })
            .expect("extra note");
        let unbound = career.unbind_round_note(&r2.id).expect("unbind");
        assert_eq!(unbound.note_id, None);
        assert!(kb.get_note(&note2.id).is_ok());
        let rebound = career
            .bind_round_existing_note(&r2.id, &extra_note.id)
            .expect("bind");
        assert_eq!(rebound.note_id.as_deref(), Some(extra_note.id.as_str()));

        // 更新投递状态并测试删除投递保留全部面经笔记且清理搜索索引
        let updated = career
            .update_application(
                &app.id,
                UpdateJobApplicationInput {
                    status: Some(JobApplicationStatus::Offer),
                    applied_on: Some(String::new()),
                    ..Default::default()
                },
            )
            .expect("update app");
        assert_eq!(updated.status, JobApplicationStatus::Offer);
        assert_eq!(updated.applied_on, None);

        career.delete_application(&app.id).expect("delete app");
        assert!(matches!(
            career.get_application(&app.id),
            Err(AppError::NotFound(_))
        ));
        assert!(
            !search
                .search("字节跳动", None)
                .expect("after delete")
                .iter()
                .any(|h| h.entity_id == app.id)
        );
        // 知识库中的三篇笔记必须完整保留
        assert!(kb.get_note(&note.id).is_ok());
        assert!(kb.get_note(&note2.id).is_ok());
        assert!(kb.get_note(&extra_note.id).is_ok());
        assert_eq!(
            links
                .get_note_backlinks(&note.id)
                .expect("after app delete")
                .interview_rounds
                .len(),
            0
        );

        drop((assets, search, career, links, kb, variants, projects, db));
        fs::remove_dir_all(&root).expect("clean up");
    }
}
