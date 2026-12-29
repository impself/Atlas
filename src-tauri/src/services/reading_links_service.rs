//! 阶段 H（H1–H4）：项目↔文章、项目↔专题、文章↔技术、实践记录↔踩坑/决策多对多互联服务。
//! 统一复用 `entity_links` 表（配合 `skill_service::merge` 自动迁移去重）。

use rusqlite::params;
use serde::Serialize;

use crate::db::DbHandle;
use crate::domain::{
    error::{AppError, AppResult},
    now_utc_rfc3339,
};

pub const REL_PROJECT_ARTICLE: &str = "references_article";
pub const REL_PROJECT_TOPIC: &str = "references_topic";
pub const REL_ARTICLE_SKILL: &str = "uses_skill";
pub const REL_PRACTICE_EVIDENCE: &str = "evidences_practice";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
pub struct GenericLinkItem {
    pub source_type: String,
    pub source_id: String,
    pub target_type: String,
    pub target_id: String,
    pub relation_type: String,
    pub title: String,
    pub created_at: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
pub struct SkillReadingReverseLinks {
    pub articles: Vec<GenericLinkItem>,
    pub notes: Vec<GenericLinkItem>,
    pub practice_runs: Vec<GenericLinkItem>,
}

pub struct ReadingLinksService {
    db: DbHandle,
}

impl ReadingLinksService {
    pub fn new(db: DbHandle) -> Self {
        Self { db }
    }

    pub fn link(
        &self,
        source_type: &str,
        source_id: &str,
        target_type: &str,
        target_id: &str,
        relation_type: &str,
    ) -> AppResult<()> {
        let valid = matches!(
            (source_type, target_type, relation_type),
            ("project", "article", REL_PROJECT_ARTICLE)
                | ("project", "topic", REL_PROJECT_TOPIC)
                | ("article", "skill", REL_ARTICLE_SKILL)
                | ("practice_run", "pitfall", REL_PRACTICE_EVIDENCE)
                | ("practice_run", "decision", REL_PRACTICE_EVIDENCE)
        );
        if !valid {
            return Err(AppError::Validation("不支持的关联类型组合".into()));
        }
        let now = now_utc_rfc3339();
        self.db.with_conn(|conn| {
            ensure_exists(conn, source_type, source_id)?;
            ensure_exists(conn, target_type, target_id)?;
            conn.execute(
                "INSERT OR IGNORE INTO entity_links (
                    source_type, source_id, target_type, target_id, relation_type, created_at
                 ) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![
                    source_type,
                    source_id,
                    target_type,
                    target_id,
                    relation_type,
                    &now
                ],
            )?;
            Ok(())
        })
    }

    pub fn unlink(
        &self,
        source_type: &str,
        source_id: &str,
        target_type: &str,
        target_id: &str,
        relation_type: &str,
    ) -> AppResult<()> {
        self.db.with_conn(|conn| {
            conn.execute(
                "DELETE FROM entity_links
                 WHERE source_type = ?1 AND source_id = ?2
                   AND target_type = ?3 AND target_id = ?4
                   AND relation_type = ?5",
                params![
                    source_type,
                    source_id,
                    target_type,
                    target_id,
                    relation_type
                ],
            )?;
            Ok(())
        })
    }

    pub fn list_by_source(
        &self,
        source_type: &str,
        source_id: &str,
        target_type: &str,
    ) -> AppResult<Vec<GenericLinkItem>> {
        self.db.with_conn(|conn| {
            let mut stmt = conn.prepare(
                "SELECT source_type, source_id, target_type, target_id, relation_type, created_at
                 FROM entity_links
                 WHERE source_type = ?1 AND source_id = ?2 AND target_type = ?3
                 ORDER BY created_at DESC",
            )?;
            let rows = stmt
                .query_map(params![source_type, source_id, target_type], |r| {
                    Ok((
                        r.get::<_, String>(0)?,
                        r.get::<_, String>(1)?,
                        r.get::<_, String>(2)?,
                        r.get::<_, String>(3)?,
                        r.get::<_, String>(4)?,
                        r.get::<_, String>(5)?,
                    ))
                })?
                .collect::<Result<Vec<_>, _>>()?;
            let mut out = Vec::with_capacity(rows.len());
            for (st, sid, tt, tid, rel, created_at) in rows {
                let title = lookup_title(conn, &tt, &tid).unwrap_or_else(|| tid.clone());
                out.push(GenericLinkItem {
                    source_type: st,
                    source_id: sid,
                    target_type: tt,
                    target_id: tid,
                    relation_type: rel,
                    title,
                    created_at,
                });
            }
            Ok(out)
        })
    }

    pub fn list_by_target(
        &self,
        target_type: &str,
        target_id: &str,
        source_type: &str,
    ) -> AppResult<Vec<GenericLinkItem>> {
        self.db.with_conn(|conn| {
            let mut stmt = conn.prepare(
                "SELECT source_type, source_id, target_type, target_id, relation_type, created_at
                 FROM entity_links
                 WHERE target_type = ?1 AND target_id = ?2 AND source_type = ?3
                 ORDER BY created_at DESC",
            )?;
            let rows = stmt
                .query_map(params![target_type, target_id, source_type], |r| {
                    Ok((
                        r.get::<_, String>(0)?,
                        r.get::<_, String>(1)?,
                        r.get::<_, String>(2)?,
                        r.get::<_, String>(3)?,
                        r.get::<_, String>(4)?,
                        r.get::<_, String>(5)?,
                    ))
                })?
                .collect::<Result<Vec<_>, _>>()?;
            let mut out = Vec::with_capacity(rows.len());
            for (st, sid, tt, tid, rel, created_at) in rows {
                let title = lookup_title(conn, &st, &sid).unwrap_or_else(|| sid.clone());
                out.push(GenericLinkItem {
                    source_type: st,
                    source_id: sid,
                    target_type: tt,
                    target_id: tid,
                    relation_type: rel,
                    title,
                    created_at,
                });
            }
            Ok(out)
        })
    }

    /// H3：按技术 ID 或别名反查已关联的阅读文章、知识笔记与关联实践记录。
    pub fn get_skill_reading_links(&self, skill_id: &str) -> AppResult<SkillReadingReverseLinks> {
        let articles = self.list_by_target("skill", skill_id, "article")?;
        let (notes, practice_runs) = self.db.with_conn(|conn| {
            let mut n_stmt = conn.prepare(
                "SELECT n.id, n.title, n.updated_at
                 FROM kb_note_skills ns JOIN kb_notes n ON n.id = ns.note_id
                 WHERE ns.skill_id = ?1 ORDER BY n.updated_at DESC",
            )?;
            let notes = n_stmt
                .query_map(params![skill_id], |r| {
                    Ok(GenericLinkItem {
                        source_type: "note".into(),
                        source_id: r.get(0)?,
                        target_type: "skill".into(),
                        target_id: skill_id.to_owned(),
                        relation_type: "note_skill".into(),
                        title: r.get(1)?,
                        created_at: r.get(2)?,
                    })
                })?
                .collect::<Result<Vec<_>, _>>()?;

            let mut p_stmt = conn.prepare(
                "SELECT DISTINCT p.id, p.title, p.updated_at
                 FROM practice_runs p
                 JOIN entity_links el ON el.source_type = 'article' AND el.source_id = p.source_article_id
                 WHERE el.target_type = 'skill' AND el.target_id = ?1
                 ORDER BY p.updated_at DESC",
            )?;
            let practice_runs = p_stmt
                .query_map(params![skill_id], |r| {
                    Ok(GenericLinkItem {
                        source_type: "practice_run".into(),
                        source_id: r.get(0)?,
                        target_type: "skill".into(),
                        target_id: skill_id.to_owned(),
                        relation_type: "article_skill_practice".into(),
                        title: r.get(1)?,
                        created_at: r.get(2)?,
                    })
                })?
                .collect::<Result<Vec<_>, _>>()?;
            Ok::<_, AppError>((notes, practice_runs))
        })?;

        Ok(SkillReadingReverseLinks {
            articles,
            notes,
            practice_runs,
        })
    }
}

fn ensure_exists(conn: &rusqlite::Connection, entity_type: &str, id: &str) -> AppResult<()> {
    let table = match entity_type {
        "project" => "projects",
        "article" => "articles",
        "topic" => "reading_topics",
        "skill" => "skills",
        "practice_run" => "practice_runs",
        "pitfall" => "pitfalls",
        "decision" => "decisions",
        _ => return Err(AppError::Validation(format!("未知实体类型: {entity_type}"))),
    };
    let exists: bool = conn.query_row(
        &format!("SELECT EXISTS(SELECT 1 FROM {table} WHERE id = ?1)"),
        params![id],
        |r| r.get(0),
    )?;
    if !exists {
        return Err(AppError::NotFound(format!("{entity_type} ({id}) 不存在")));
    }
    Ok(())
}

fn lookup_title(conn: &rusqlite::Connection, entity_type: &str, id: &str) -> Option<String> {
    let sql = match entity_type {
        "project" => "SELECT name FROM projects WHERE id = ?1",
        "article" => "SELECT title FROM articles WHERE id = ?1",
        "topic" => "SELECT title FROM reading_topics WHERE id = ?1",
        "skill" => "SELECT name FROM skills WHERE id = ?1",
        "practice_run" => "SELECT title FROM practice_runs WHERE id = ?1",
        "pitfall" => "SELECT title FROM pitfalls WHERE id = ?1",
        "decision" => "SELECT title FROM decisions WHERE id = ?1",
        _ => return None,
    };
    conn.query_row(sql, params![id], |r| r.get(0)).ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::{
        event::EventBus, project::CreateProjectInput, reading::ArticleBlockKind,
        skill::CreateSkillInput,
    };
    use crate::services::{
        article_importer::{ExtractedArticle, html_dom::ExtractedBlock},
        project_service::ProjectService,
        reading_service::ReadingService,
        skill_service::SkillService,
    };

    #[test]
    fn links_projects_articles_skills_and_deduplicates_on_skill_merge() {
        let dir = std::env::temp_dir().join(format!("atlas-links-h-{}", uuid::Uuid::now_v7()));
        std::fs::create_dir_all(&dir).expect("dir");
        let db = DbHandle::open(&dir).expect("db");
        let events = EventBus::new();
        let projects = ProjectService::new(db.clone(), events.clone());
        let reading = ReadingService::new(db.clone(), events.clone());
        let skills = SkillService::new(db.clone(), events);
        let links = ReadingLinksService::new(db.clone());

        let proj = projects
            .create(CreateProjectInput {
                name: "Atlas".into(),
                ..Default::default()
            })
            .expect("proj");
        let art = reading
            .store_extracted(ExtractedArticle {
                title: "SQLite 深入".into(),
                author: "作者".into(),
                source_url: "https://example.com/s".into(),
                source_domain: "example.com".into(),
                published_at: "2026-12-01".into(),
                content_hash: "h-s".into(),
                markdown: "正文".into(),
                blocks: vec![ExtractedBlock {
                    block_id: "block_0001".into(),
                    seq: 1,
                    kind: ArticleBlockKind::Paragraph,
                    text: "正文".into(),
                }],
                images: Vec::new(),
                skipped_images: 0,
                warnings: Vec::new(),
            })
            .expect("art");
        let s1 = skills
            .create(CreateSkillInput {
                name: "SQLite3".into(),
                ..Default::default()
            })
            .expect("s1");
        let s2 = skills
            .create(CreateSkillInput {
                name: "SQLite".into(),
                ..Default::default()
            })
            .expect("s2");

        links
            .link(
                "project",
                &proj.id,
                "article",
                &art.article.article.id,
                REL_PROJECT_ARTICLE,
            )
            .expect("link proj art");
        links
            .link(
                "article",
                &art.article.article.id,
                "skill",
                &s1.id,
                REL_ARTICLE_SKILL,
            )
            .expect("link art s1");
        links
            .link(
                "article",
                &art.article.article.id,
                "skill",
                &s2.id,
                REL_ARTICLE_SKILL,
            )
            .expect("link art s2");

        // 合并技术时，文章↔技术关联必须去重并指向主技术
        skills.merge(&s1.id, &s2.id).expect("merge skills");
        let rev = links
            .get_skill_reading_links(&s2.id)
            .expect("reverse links");
        assert_eq!(rev.articles.len(), 1);
        assert_eq!(rev.articles[0].source_id, art.article.article.id);
        let proj_arts = links
            .list_by_source("project", &proj.id, "article")
            .expect("proj arts");
        assert_eq!(proj_arts.len(), 1);

        let _ = std::fs::remove_dir_all(&dir);
    }
}
