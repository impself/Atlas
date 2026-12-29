//! 项目与知识库互联服务（阶段 C）：复用 `entity_links` 维护引用与来源追溯。
//!
//! 关系类型约定：
//! - `references_note`: `project | decision | interview_question | note -> note`
//! - `derived_from`: `pitfall -> note`（踩坑整理为独立笔记）

use std::collections::{BTreeMap, HashSet};

use rusqlite::{Connection, OptionalExtension, params};
use uuid::Uuid;

use crate::db::DbHandle;
use crate::domain::{
    error::{AppError, AppResult},
    event::{DomainEvent, EventBus},
    kb::KbNote,
    link::{
        BacklinkItem, LinkedNoteRef, NoteBacklinks, NoteInterviewRoundBacklink, NoteLinkSourceType,
    },
    now_utc_rfc3339,
};
use crate::services::{
    clean_nullable,
    kb_service::{build_folder_path_map, reindex_note_by_id},
};

pub const REL_REFERENCES_NOTE: &str = "references_note";
pub const REL_DERIVED_FROM: &str = "derived_from";

pub struct LinkService {
    db: DbHandle,
    events: EventBus,
}

impl LinkService {
    pub fn new(db: DbHandle, events: EventBus) -> Self {
        Self { db, events }
    }

    /// 添加实体到已有笔记的引用（去重幂等；禁止笔记引用自身）。
    pub fn add_note_reference(
        &self,
        source_type: NoteLinkSourceType,
        source_id: &str,
        note_id: &str,
    ) -> AppResult<()> {
        if source_type == NoteLinkSourceType::Note && source_id == note_id {
            return Err(AppError::Validation("笔记不能引用自身".into()));
        }
        self.db.with_conn(|conn| {
            ensure_source_exists(conn, source_type, source_id)?;
            ensure_note_exists(conn, note_id)?;
            conn.execute(
                "INSERT OR IGNORE INTO entity_links (
                    source_type, source_id, target_type, target_id, relation_type, created_at
                 ) VALUES (?1, ?2, 'note', ?3, ?4, ?5)",
                params![
                    source_type.as_str(),
                    source_id,
                    note_id,
                    REL_REFERENCES_NOTE,
                    now_utc_rfc3339(),
                ],
            )?;
            Ok::<(), AppError>(())
        })?;
        Ok(())
    }

    /// 解除引用关系（双方原文均完整保留）。
    pub fn remove_note_reference(
        &self,
        source_type: NoteLinkSourceType,
        source_id: &str,
        note_id: &str,
    ) -> AppResult<()> {
        self.db.with_conn(|conn| {
            conn.execute(
                "DELETE FROM entity_links
                 WHERE source_type = ?1 AND source_id = ?2
                   AND target_type = 'note' AND target_id = ?3
                   AND relation_type = ?4",
                params![
                    source_type.as_str(),
                    source_id,
                    note_id,
                    REL_REFERENCES_NOTE
                ],
            )?;
            Ok::<(), AppError>(())
        })
    }

    /// 查询某实体（项目 / 决策 / 面试题 / 笔记）引用的全部有效笔记。
    pub fn list_referenced_notes(
        &self,
        source_type: NoteLinkSourceType,
        source_id: &str,
    ) -> AppResult<Vec<LinkedNoteRef>> {
        self.db
            .with_conn(|conn| fetch_referenced_notes(conn, source_type, source_id))
    }

    /// 查询某篇笔记的完整双向引用（改名/移动/删除后实时按稳定 ID 反映）。
    pub fn get_note_backlinks(&self, note_id: &str) -> AppResult<NoteBacklinks> {
        self.db.with_conn(|conn| {
            ensure_note_exists(conn, note_id)?;
            let folder_paths = build_folder_path_map(conn)?;

            let mut p_stmt = conn.prepare(
                "SELECT p.id, p.name
                 FROM entity_links el
                 JOIN projects p ON p.id = el.source_id
                 WHERE el.source_type = 'project' AND el.target_type = 'note'
                   AND el.target_id = ?1 AND el.relation_type = ?2
                 ORDER BY p.name ASC",
            )?;
            let projects = p_stmt
                .query_map(params![note_id, REL_REFERENCES_NOTE], |r| {
                    Ok(BacklinkItem {
                        entity_id: r.get(0)?,
                        title: r.get(1)?,
                        project_id: Some(r.get(0)?),
                        project_name: Some(r.get(1)?),
                        folder_path: None,
                    })
                })?
                .collect::<Result<Vec<_>, _>>()?;

            let mut d_stmt = conn.prepare(
                "SELECT d.id, d.title, d.project_id, p.name
                 FROM entity_links el
                 JOIN decisions d ON d.id = el.source_id
                 JOIN projects p ON p.id = d.project_id
                 WHERE el.source_type = 'decision' AND el.target_type = 'note'
                   AND el.target_id = ?1 AND el.relation_type = ?2
                 ORDER BY d.updated_at DESC",
            )?;
            let decisions = d_stmt
                .query_map(params![note_id, REL_REFERENCES_NOTE], |r| {
                    Ok(BacklinkItem {
                        entity_id: r.get(0)?,
                        title: r.get(1)?,
                        project_id: Some(r.get(2)?),
                        project_name: Some(r.get(3)?),
                        folder_path: None,
                    })
                })?
                .collect::<Result<Vec<_>, _>>()?;

            let mut q_stmt = conn.prepare(
                "SELECT q.id, q.question, q.project_id, p.name
                 FROM entity_links el
                 JOIN interview_questions q ON q.id = el.source_id
                 JOIN projects p ON p.id = q.project_id
                 WHERE el.source_type = 'interview_question' AND el.target_type = 'note'
                   AND el.target_id = ?1 AND el.relation_type = ?2
                 ORDER BY q.updated_at DESC",
            )?;
            let interview_questions = q_stmt
                .query_map(params![note_id, REL_REFERENCES_NOTE], |r| {
                    Ok(BacklinkItem {
                        entity_id: r.get(0)?,
                        title: r.get(1)?,
                        project_id: Some(r.get(2)?),
                        project_name: Some(r.get(3)?),
                        folder_path: None,
                    })
                })?
                .collect::<Result<Vec<_>, _>>()?;

            let mut f_stmt = conn.prepare(
                "SELECT f.id, f.title, f.project_id, p.name
                 FROM entity_links el
                 JOIN pitfalls f ON f.id = el.source_id
                 LEFT JOIN projects p ON p.id = f.project_id
                 WHERE el.source_type = 'pitfall' AND el.target_type = 'note'
                   AND el.target_id = ?1 AND el.relation_type = ?2
                 ORDER BY f.updated_at DESC",
            )?;
            let source_pitfalls = f_stmt
                .query_map(params![note_id, REL_DERIVED_FROM], |r| {
                    Ok(BacklinkItem {
                        entity_id: r.get(0)?,
                        title: r.get(1)?,
                        project_id: r.get(2)?,
                        project_name: r.get(3)?,
                        folder_path: None,
                    })
                })?
                .collect::<Result<Vec<_>, _>>()?;

            let mut n_stmt = conn.prepare(
                "SELECT n.id, n.title, n.folder_id
                 FROM entity_links el
                 JOIN kb_notes n ON n.id = el.source_id
                 WHERE el.source_type = 'note' AND el.target_type = 'note'
                   AND el.target_id = ?1 AND el.relation_type = ?2
                 ORDER BY n.updated_at DESC",
            )?;
            let referenced_by_notes = n_stmt
                .query_map(params![note_id, REL_REFERENCES_NOTE], |r| {
                    let fid: Option<String> = r.get(2)?;
                    let folder_path = fid
                        .as_deref()
                        .and_then(|id| folder_paths.get(id))
                        .cloned()
                        .unwrap_or_else(|| "根目录".to_owned());
                    Ok(BacklinkItem {
                        entity_id: r.get(0)?,
                        title: r.get(1)?,
                        project_id: None,
                        project_name: None,
                        folder_path: Some(folder_path),
                    })
                })?
                .collect::<Result<Vec<_>, _>>()?;

            let mut ir_stmt = conn.prepare(
                "SELECT r.id, r.round_name, a.id, a.company, a.role_title
                 FROM job_interview_rounds r
                 JOIN job_applications a ON a.id = r.application_id
                 WHERE r.note_id = ?1
                 ORDER BY a.updated_at DESC, r.sort_order ASC, r.created_at ASC",
            )?;
            let interview_rounds = ir_stmt
                .query_map(params![note_id], |r| {
                    Ok(NoteInterviewRoundBacklink {
                        round_id: r.get(0)?,
                        round_name: r.get(1)?,
                        application_id: r.get(2)?,
                        company: r.get(3)?,
                        role_title: r.get(4)?,
                    })
                })?
                .collect::<Result<Vec<_>, _>>()?;

            let references_notes = fetch_referenced_notes(conn, NoteLinkSourceType::Note, note_id)?;

            Ok(NoteBacklinks {
                projects,
                decisions,
                interview_questions,
                interview_rounds,
                source_pitfalls,
                referenced_by_notes,
                references_notes,
            })
        })
    }

    /// 从踩坑记录在同一事务内整理生成一篇可独立编辑的知识库笔记，保留来源关系与图片相对路径。
    pub fn extract_note_from_pitfall(
        &self,
        pitfall_id: &str,
        target_folder_id: Option<String>,
        custom_title: Option<String>,
    ) -> AppResult<KbNote> {
        let created = self.db.with_conn(|conn| {
            let tx = conn.transaction()?;
            let (title_orig, symptom, investigation, root_cause, solution, verification, ref_url): (
                String,
                String,
                String,
                String,
                String,
                String,
                Option<String>,
            ) = tx
                .query_row(
                    "SELECT title, symptom_md, investigation_md, root_cause_md,
                            solution_md, verification_md, reference_url
                     FROM pitfalls WHERE id = ?1",
                    params![pitfall_id],
                    |r| {
                        Ok((
                            r.get(0)?,
                            r.get(1)?,
                            r.get(2)?,
                            r.get(3)?,
                            r.get(4)?,
                            r.get(5)?,
                            r.get(6)?,
                        ))
                    },
                )
                .optional()?
                .ok_or_else(|| AppError::NotFound(format!("踩坑记录不存在: {pitfall_id}")))?;

            let folder_id = clean_nullable(target_folder_id);
            if let Some(ref fid) = folder_id {
                let exists: Option<String> = tx
                    .query_row(
                        "SELECT id FROM kb_folders WHERE id = ?1",
                        params![fid],
                        |r| r.get(0),
                    )
                    .optional()?;
                if exists.is_none() {
                    return Err(AppError::NotFound(format!("目标目录不存在: {fid}")));
                }
            }

            let note_title = clean_nullable(custom_title).unwrap_or_else(|| title_orig.clone());
            if note_title.trim().is_empty() {
                return Err(AppError::Validation("笔记标题不能为空".into()));
            }

            let mut sections = Vec::new();
            if !symptom.trim().is_empty() {
                sections.push(format!("## 现象与报错\n\n{}", symptom.trim()));
            }
            if !investigation.trim().is_empty() {
                sections.push(format!("## 排查过程\n\n{}", investigation.trim()));
            }
            if !root_cause.trim().is_empty() {
                sections.push(format!("## 根因分析\n\n{}", root_cause.trim()));
            }
            if !solution.trim().is_empty() {
                sections.push(format!("## 解决方案\n\n{}", solution.trim()));
            }
            if !verification.trim().is_empty() {
                sections.push(format!("## 验证结果\n\n{}", verification.trim()));
            }
            if let Some(url) = ref_url.as_deref().filter(|s| !s.trim().is_empty()) {
                sections.push(format!("## 参考锚点\n\n- {url}"));
            }
            let content_md = sections.join("\n\n");

            let note_id = Uuid::now_v7().to_string();
            let now = now_utc_rfc3339();
            tx.execute(
                "INSERT INTO kb_notes (id, folder_id, title, content_md, is_favorite, last_accessed_at, created_at, updated_at)
                 VALUES (?1, ?2, ?3, ?4, 0, NULL, ?5, ?5)",
                params![note_id, folder_id, note_title.trim(), content_md, now],
            )?;

            // 继承踩坑已关联的技术标签
            tx.execute(
                "INSERT OR IGNORE INTO kb_note_skills (note_id, skill_id)
                 SELECT ?1, skill_id FROM pitfall_skills WHERE pitfall_id = ?2",
                params![note_id, pitfall_id],
            )?;

            // 记录来源关系（pitfall -> note, derived_from）
            tx.execute(
                "INSERT OR IGNORE INTO entity_links (
                    source_type, source_id, target_type, target_id, relation_type, created_at
                 ) VALUES ('pitfall', ?1, 'note', ?2, ?3, ?4)",
                params![pitfall_id, note_id, REL_DERIVED_FROM, now],
            )?;

            reindex_note_by_id(&tx, &note_id)?;
            let loaded = fetch_note_summary(&tx, &note_id)?;
            tx.commit()?;
            Ok::<KbNote, AppError>(loaded)
        })?;

        self.events.publish(&DomainEvent::KbNoteCreated {
            id: created.id.clone(),
        });
        Ok(created)
    }

    /// 查询某条踩坑已经整理出的笔记列表（便于在抽屉中直接返回打开）。
    pub fn list_derived_notes_from_pitfall(
        &self,
        pitfall_id: &str,
    ) -> AppResult<Vec<LinkedNoteRef>> {
        self.db.with_conn(|conn| {
            let folder_paths = build_folder_path_map(conn)?;
            let mut stmt = conn.prepare(
                "SELECT n.id, n.title, n.folder_id, n.is_favorite
                 FROM entity_links el
                 JOIN kb_notes n ON n.id = el.target_id
                 WHERE el.source_type = 'pitfall' AND el.source_id = ?1
                   AND el.target_type = 'note' AND el.relation_type = ?2
                 ORDER BY n.updated_at DESC",
            )?;
            let rows = stmt.query_map(params![pitfall_id, REL_DERIVED_FROM], |r| {
                let fid: Option<String> = r.get(2)?;
                let folder_path = fid
                    .as_deref()
                    .and_then(|id| folder_paths.get(id))
                    .cloned()
                    .unwrap_or_else(|| "根目录".to_owned());
                Ok(LinkedNoteRef {
                    note_id: r.get(0)?,
                    title: r.get(1)?,
                    folder_path,
                    is_favorite: r.get(3)?,
                })
            })?;
            Ok(rows.collect::<Result<Vec<_>, _>>()?)
        })
    }

    /// 供面试材料导出第 ⑦ 节复用：聚合项目本身、决策与面试题引用的笔记，按笔记 ID 去重。
    pub fn list_project_linked_notes_dedup(
        &self,
        project_id: &str,
    ) -> AppResult<Vec<LinkedNoteRef>> {
        self.db.with_conn(|conn| {
            let folder_paths = build_folder_path_map(conn)?;
            let mut stmt = conn.prepare(
                "SELECT DISTINCT n.id, n.title, n.folder_id, n.is_favorite
                 FROM entity_links el
                 JOIN kb_notes n ON n.id = el.target_id
                 WHERE el.target_type = 'note' AND el.relation_type = ?2
                   AND (
                       (el.source_type = 'project' AND el.source_id = ?1)
                       OR (el.source_type = 'decision' AND el.source_id IN (SELECT id FROM decisions WHERE project_id = ?1))
                       OR (el.source_type = 'interview_question' AND el.source_id IN (SELECT id FROM interview_questions WHERE project_id = ?1))
                   )",
            )?;
            let mut seen = HashSet::new();
            let mut dedup: BTreeMap<(String, String, String), LinkedNoteRef> = BTreeMap::new();
            let rows = stmt.query_map(params![project_id, REL_REFERENCES_NOTE], |r| {
                let id: String = r.get(0)?;
                let title: String = r.get(1)?;
                let fid: Option<String> = r.get(2)?;
                let is_favorite: bool = r.get(3)?;
                let folder_path = fid
                    .as_deref()
                    .and_then(|key| folder_paths.get(key))
                    .cloned()
                    .unwrap_or_else(|| "根目录".to_owned());
                Ok(LinkedNoteRef {
                    note_id: id,
                    title,
                    folder_path,
                    is_favorite,
                })
            })?;
            for row in rows {
                let item = row?;
                if seen.insert(item.note_id.clone()) {
                    let key = (
                        item.folder_path.clone(),
                        item.title.clone(),
                        item.note_id.clone(),
                    );
                    dedup.insert(key, item);
                }
            }
            Ok(dedup.into_values().collect())
        })
    }
}

fn fetch_referenced_notes(
    conn: &Connection,
    source_type: NoteLinkSourceType,
    source_id: &str,
) -> AppResult<Vec<LinkedNoteRef>> {
    let folder_paths = build_folder_path_map(conn)?;
    let mut stmt = conn.prepare(
        "SELECT n.id, n.title, n.folder_id, n.is_favorite
         FROM entity_links el
         JOIN kb_notes n ON n.id = el.target_id
         WHERE el.source_type = ?1 AND el.source_id = ?2
           AND el.target_type = 'note' AND el.relation_type = ?3
         ORDER BY n.updated_at DESC, n.title ASC",
    )?;
    let rows = stmt.query_map(
        params![source_type.as_str(), source_id, REL_REFERENCES_NOTE],
        |r| {
            let fid: Option<String> = r.get(2)?;
            let folder_path = fid
                .as_deref()
                .and_then(|id| folder_paths.get(id))
                .cloned()
                .unwrap_or_else(|| "根目录".to_owned());
            Ok(LinkedNoteRef {
                note_id: r.get(0)?,
                title: r.get(1)?,
                folder_path,
                is_favorite: r.get(3)?,
            })
        },
    )?;
    Ok(rows.collect::<Result<Vec<_>, _>>()?)
}

fn ensure_note_exists(conn: &Connection, note_id: &str) -> AppResult<()> {
    let found: Option<String> = conn
        .query_row(
            "SELECT id FROM kb_notes WHERE id = ?1",
            params![note_id],
            |r| r.get(0),
        )
        .optional()?;
    if found.is_none() {
        return Err(AppError::NotFound(format!("笔记不存在: {note_id}")));
    }
    Ok(())
}

fn ensure_source_exists(
    conn: &Connection,
    source_type: NoteLinkSourceType,
    source_id: &str,
) -> AppResult<()> {
    let sql = match source_type {
        NoteLinkSourceType::Project => "SELECT id FROM projects WHERE id = ?1",
        NoteLinkSourceType::Decision => "SELECT id FROM decisions WHERE id = ?1",
        NoteLinkSourceType::InterviewQuestion => "SELECT id FROM interview_questions WHERE id = ?1",
        NoteLinkSourceType::Note => "SELECT id FROM kb_notes WHERE id = ?1",
    };
    let found: Option<String> = conn
        .query_row(sql, params![source_id], |r| r.get(0))
        .optional()?;
    if found.is_none() {
        return Err(AppError::NotFound(format!(
            "源记录不存在: {}:{source_id}",
            source_type.as_str()
        )));
    }
    Ok(())
}

fn fetch_note_summary(conn: &Connection, id: &str) -> AppResult<KbNote> {
    let folder_paths = build_folder_path_map(conn)?;
    let mut note = conn.query_row(
        "SELECT id, folder_id, title, content_md, is_favorite, last_accessed_at, created_at, updated_at
         FROM kb_notes WHERE id = ?1",
        params![id],
        |r| {
            Ok(KbNote {
                id: r.get(0)?,
                folder_id: r.get(1)?,
                folder_path: String::new(),
                title: r.get(2)?,
                content_md: r.get(3)?,
                is_favorite: r.get(4)?,
                last_accessed_at: r.get(5)?,
                skills: Vec::new(),
                created_at: r.get(6)?,
                updated_at: r.get(7)?,
            })
        },
    )?;
    note.folder_path = note
        .folder_id
        .as_deref()
        .and_then(|fid| folder_paths.get(fid))
        .cloned()
        .unwrap_or_else(|| "根目录".to_owned());
    let mut stmt = conn.prepare(
        "SELECT s.id, s.name, s.color
         FROM kb_note_skills ns
         JOIN skills s ON s.id = ns.skill_id
         WHERE ns.note_id = ?1
         ORDER BY s.name ASC",
    )?;
    note.skills = stmt
        .query_map(params![id], |r| {
            Ok(crate::domain::pitfall::PitfallSkillRef {
                skill_id: r.get(0)?,
                name: r.get(1)?,
                color: r.get(2)?,
            })
        })?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(note)
}

#[cfg(test)]
mod tests {
    use std::{fs, path::PathBuf};

    use super::LinkService;
    use crate::db::DbHandle;
    use crate::domain::{
        decision::CreateDecisionInput,
        error::AppError,
        event::EventBus,
        interview::CreateInterviewQuestionInput,
        kb::{CreateKbFolderInput, CreateKbNoteInput, UpdateKbNoteInput},
        link::NoteLinkSourceType,
        pitfall::{CreatePitfallInput, UpdatePitfallInput},
        project::CreateProjectInput,
        skill::CreateSkillInput,
    };
    use crate::services::{
        asset_service::AssetService, decision_service::DecisionService,
        interview_service::InterviewService, kb_service::KbService,
        pitfall_service::PitfallService, project_service::ProjectService,
        search_service::SearchService, skill_service::SkillService,
    };

    const PNG_BYTES: &[u8] = &[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A, 4, 5, 6];

    #[test]
    fn references_backlinks_extract_note_alias_search_and_cascade_cleanup() {
        let root: PathBuf =
            std::env::temp_dir().join(format!("atlas-links-{}", uuid::Uuid::new_v4()));
        let db = DbHandle::open(&root.join("data")).expect("open db");
        let events = EventBus::new();
        let projects = ProjectService::new(db.clone(), events.clone());
        let decisions = DecisionService::new(db.clone(), events.clone());
        let interviews = InterviewService::new(db.clone(), events.clone());
        let pitfalls = PitfallService::new(db.clone(), events.clone());
        let skills = SkillService::new(db.clone(), events.clone());
        let kb = KbService::new(db.clone(), events.clone());
        let links = LinkService::new(db.clone(), events);
        let search = SearchService::new(db.clone());
        let assets = AssetService::new(db.clone());

        let img_rel = assets.save_image(PNG_BYTES, None).expect("save img");
        let p1 = projects
            .create(CreateProjectInput {
                name: "Atlas".into(),
                ..Default::default()
            })
            .expect("p1");
        let p2 = projects
            .create(CreateProjectInput {
                name: "Yuanjian".into(),
                ..Default::default()
            })
            .expect("p2");
        let d1 = decisions
            .create(CreateDecisionInput {
                project_id: p1.id.clone(),
                title: "使用 WAL 模式".into(),
                ..Default::default()
            })
            .expect("d1");
        let q1 = interviews
            .create(CreateInterviewQuestionInput {
                project_id: p1.id.clone(),
                question: "如何避免写锁阻塞？".into(),
                ..Default::default()
            })
            .expect("q1");
        let pg = skills
            .create(CreateSkillInput {
                name: "PostgreSQL".into(),
                aliases: vec!["pg".into()],
                ..Default::default()
            })
            .expect("pg");
        let dir_a = kb
            .create_folder(CreateKbFolderInput {
                parent_id: None,
                name: "存储原理".into(),
            })
            .expect("dir");
        let note_a = kb
            .create_note(CreateKbNoteInput {
                folder_id: None,
                title: "WAL 与 MVCC".into(),
                content_md: "原正文".into(),
                skill_ids: vec![pg.id.clone()],
            })
            .expect("note_a");
        let note_b = kb
            .create_note(CreateKbNoteInput {
                folder_id: None,
                title: "并发控制总览".into(),
                content_md: "包含连接池调优".into(),
                skill_ids: vec![pg.id.clone()],
            })
            .expect("note_b");

        // C1: 项目、决策、面试题引用同一篇笔记（重复添加幂等）
        links
            .add_note_reference(NoteLinkSourceType::Project, &p1.id, &note_a.id)
            .expect("p1->a");
        links
            .add_note_reference(NoteLinkSourceType::Project, &p1.id, &note_a.id)
            .expect("dup ok");
        links
            .add_note_reference(NoteLinkSourceType::Project, &p2.id, &note_a.id)
            .expect("p2->a");
        links
            .add_note_reference(NoteLinkSourceType::Decision, &d1.id, &note_a.id)
            .expect("d1->a");
        links
            .add_note_reference(NoteLinkSourceType::InterviewQuestion, &q1.id, &note_a.id)
            .expect("q1->a");
        assert_eq!(
            links
                .list_referenced_notes(NoteLinkSourceType::Project, &p1.id)
                .expect("p1 refs")
                .len(),
            1
        );

        // C3.5: 面试导出聚合去重仅输出 1 次
        let dedup = links
            .list_project_linked_notes_dedup(&p1.id)
            .expect("dedup");
        assert_eq!(dedup.len(), 1);
        assert_eq!(dedup[0].note_id, note_a.id);

        // C3.1: 笔记间互引（禁自引）
        assert!(matches!(
            links.add_note_reference(NoteLinkSourceType::Note, &note_a.id, &note_a.id),
            Err(AppError::Validation(_))
        ));
        links
            .add_note_reference(NoteLinkSourceType::Note, &note_b.id, &note_a.id)
            .expect("b->a");

        // 改名并移动笔记后，反向与正向查询实时反映新标题与新目录
        kb.update_note(
            &note_a.id,
            UpdateKbNoteInput {
                title: Some("SQLite WAL 深入".into()),
                folder_id: Some(dir_a.id.clone()),
                ..Default::default()
            },
        )
        .expect("move a");
        let bl = links.get_note_backlinks(&note_a.id).expect("backlinks");
        assert_eq!(bl.projects.len(), 2);
        assert_eq!(bl.decisions.len(), 1);
        assert_eq!(bl.interview_questions.len(), 1);
        assert_eq!(bl.referenced_by_notes.len(), 1);
        assert_eq!(
            links
                .list_referenced_notes(NoteLinkSourceType::Project, &p1.id)
                .expect("updated")[0]
                .folder_path,
            "存储原理"
        );

        // C2: 从踩坑整理为独立笔记（含图片与技术标签），两边可独立编辑
        let pitfall = pitfalls
            .create(CreatePitfallInput {
                project_id: Some(p1.id.clone()),
                title: "连接池打满".into(),
                symptom_md: format!("报错超时 ![s]({img_rel})"),
                investigation_md: "查看连接池等待队列".into(),
                root_cause_md: "长事务未及时释放".into(),
                solution_md: "缩短事务并限制并发".into(),
                verification_md: "压测恢复正常".into(),
                skill_ids: vec![pg.id.clone()],
                ..Default::default()
            })
            .expect("pitfall");
        let derived = links
            .extract_note_from_pitfall(&pitfall.id, Some(dir_a.id), Some("连接池治理笔记".into()))
            .expect("extract");
        assert!(derived.content_md.contains(&img_rel));
        assert!(derived.content_md.contains("查看连接池等待队列"));
        assert_eq!(derived.skills.len(), 1);
        let derived_list = links
            .list_derived_notes_from_pitfall(&pitfall.id)
            .expect("derived list");
        assert_eq!(derived_list.len(), 1);
        let derived_bl = links.get_note_backlinks(&derived.id).expect("derived bl");
        assert_eq!(derived_bl.source_pitfalls.len(), 1);

        // C3.2: 仅通过标签关联 PostgreSQL、正文含“连接池”的踩坑和笔记均可被 `pg 连接池` 命中
        let hits = search.search("pg 连接池", None).expect("combo");
        assert!(hits.iter().any(|h| h.entity_type
            == crate::services::search_indexer::EntityType::Pitfall
            && h.entity_id == pitfall.id));
        assert!(hits.iter().any(|h| h.entity_type
            == crate::services::search_indexer::EntityType::Note
            && h.entity_id == note_b.id));
        // 合并技术后再搜索 + 重建索引后结果一致
        let postgres_v2 = skills
            .create(CreateSkillInput {
                name: "PostgresV2".into(),
                ..Default::default()
            })
            .expect("pg2");
        skills.merge(&pg.id, &postgres_v2.id).expect("merge");
        let hits_after_merge = search.search("pg 连接池", None).expect("after merge");
        assert!(hits_after_merge.iter().any(|h| h.entity_id == pitfall.id));
        assert!(hits_after_merge.iter().any(|h| h.entity_id == note_b.id));
        search.rebuild_index().expect("rebuild");
        let hits_after_rebuild = search.search("pg 连接池", None).expect("after rebuild");
        assert!(hits_after_rebuild.iter().any(|h| h.entity_id == pitfall.id));
        assert!(hits_after_rebuild.iter().any(|h| h.entity_id == note_b.id));

        // 两边独立编辑互不干扰
        pitfalls
            .update(
                &pitfall.id,
                UpdatePitfallInput {
                    solution_md: Some("踩坑独有修改".into()),
                    ..Default::default()
                },
            )
            .expect("edit pitfall");
        assert!(
            !kb.get_note(&derived.id)
                .expect("note")
                .content_md
                .contains("踩坑独有修改")
        );

        // 解除 p2 引用、删除 p1、删除来源踩坑 -> 独立笔记与有效引用仍保留，失效关联自动清除
        links
            .remove_note_reference(NoteLinkSourceType::Project, &p2.id, &note_a.id)
            .expect("unlink p2");
        projects.delete(&p1.id).expect("delete p1");
        assert_eq!(
            links
                .get_note_backlinks(&note_a.id)
                .expect("after p1")
                .projects
                .len(),
            0
        );
        assert_eq!(
            links
                .get_note_backlinks(&note_a.id)
                .expect("after p1")
                .referenced_by_notes
                .len(),
            1
        );
        assert!(kb.get_note(&derived.id).is_ok());
        assert!(
            links
                .get_note_backlinks(&derived.id)
                .expect("after pitfall cascade")
                .source_pitfalls
                .is_empty()
        );

        drop((
            assets, search, links, kb, skills, pitfalls, interviews, decisions, projects, db,
        ));
        fs::remove_dir_all(&root).expect("clean up");
    }
}
