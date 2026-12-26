//! Token 级混合检索引擎与全量 FTS 索引重建（AGENTS.md 4.2）。
//!
//! 策略：
//! - 按空白符切分输入为多个查询词（Tokens）；
//! - `token.chars().count() >= 3`：双引号转义包裹后走 FTS5 `trigram` `MATCH` 子查询交集；
//! - `token.chars().count() < 3`：转义 `\`、`%`、`_` 后在同表 `search_fts` 上走 `LIKE ... ESCAPE '\'`；
//! - 多 Token 取交集过滤，按标题命中数量与完整度优先排序，并返回匹配片段。

use rusqlite::{params_from_iter, types::Value};
use serde::Serialize;

use crate::db::DbHandle;
use crate::domain::error::AppResult;
use crate::services::{
    decision_service::index_decision,
    harvest_service::index_harvest,
    pitfall_service::index_pitfall,
    project_service::index_project,
    search_indexer::EntityType,
    skill_service::{index_skill, parse_aliases},
    unknown_db_value,
};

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

    /// 执行跨 5 类实体的 Token 级混合检索。
    pub fn search(&self, query: &str, limit: Option<u32>) -> AppResult<Vec<SearchHit>> {
        let tokens: Vec<&str> = query.split_whitespace().collect();
        if tokens.is_empty() {
            return Ok(Vec::new());
        }
        let max_results = limit.unwrap_or(40).clamp(1, 200) as usize;
        let fetch_limit = (max_results * 4).max(200) as i64;

        let mut clauses = Vec::new();
        let mut values: Vec<Value> = Vec::new();
        for token in &tokens {
            if token.chars().count() >= 3 {
                clauses.push(
                    "s.rowid IN (SELECT rowid FROM search_fts WHERE search_fts MATCH ?)".to_owned(),
                );
                values.push(Value::Text(escape_fts_phrase(token)));
            } else {
                let pattern = format!("%{}%", escape_like(token));
                clauses
                    .push("(s.title LIKE ? ESCAPE '\\' OR s.body LIKE ? ESCAPE '\\')".to_owned());
                values.push(Value::Text(pattern.clone()));
                values.push(Value::Text(pattern));
            }
        }
        values.push(Value::Integer(fetch_limit));

        let sql = format!(
            "SELECT s.entity_type, s.entity_id, s.project_id, p.name AS project_name, s.title, s.body
             FROM search_fts s
             LEFT JOIN projects p ON p.id = s.project_id
             WHERE {}
             LIMIT ?",
            clauses.join(" AND ")
        );

        let mut scored = self.db.with_conn(|conn| {
            let mut stmt = conn.prepare(&sql)?;
            let rows = stmt.query_map(params_from_iter(values), |row| {
                let raw_type: String = row.get("entity_type")?;
                let entity_type = parse_entity_type(&raw_type)
                    .ok_or_else(|| unknown_db_value("检索实体类型", &raw_type))?;
                Ok((
                    entity_type,
                    row.get::<_, String>("entity_id")?,
                    row.get::<_, Option<String>>("project_id")?,
                    row.get::<_, Option<String>>("project_name")?,
                    row.get::<_, String>("title")?,
                    row.get::<_, String>("body")?,
                ))
            })?;

            let lower_tokens: Vec<String> = tokens.iter().map(|t| t.to_lowercase()).collect();
            let mut out = Vec::new();
            for row in rows {
                let (entity_type, entity_id, project_id, project_name, title, body) = row?;
                let lower_title = title.to_lowercase();
                let title_hits = lower_tokens
                    .iter()
                    .filter(|t| lower_title.contains(t.as_str()))
                    .count();
                let title_matched = title_hits > 0;
                let snippet = build_snippet(&body, &lower_tokens);
                out.push((
                    title_hits,
                    title_hits == lower_tokens.len(),
                    SearchHit {
                        entity_type,
                        entity_id,
                        project_id,
                        project_name,
                        title,
                        snippet,
                        title_matched,
                    },
                ));
            }
            Ok::<_, crate::domain::error::AppError>(out)
        })?;

        // 全部词命中标题优先，其次按标题命中数降序、类型权重、标题字典序稳定排序
        scored.sort_by(|a, b| {
            b.1.cmp(&a.1)
                .then_with(|| b.0.cmp(&a.0))
                .then_with(|| entity_rank(a.2.entity_type).cmp(&entity_rank(b.2.entity_type)))
                .then_with(|| a.2.title.cmp(&b.2.title))
        });
        scored.truncate(max_results);
        Ok(scored.into_iter().map(|(_, _, hit)| hit).collect())
    }

    /// 在单个事务内清空并全量重建 `search_fts`（覆盖全部 5 类实体）。
    pub fn rebuild_index(&self) -> AppResult<RebuildIndexResult> {
        let count = self.db.with_conn(|conn| {
            let tx = conn.transaction()?;
            tx.execute("DELETE FROM search_fts", [])?;
            let mut total: u32 = 0;

            // 1. Projects
            {
                let mut stmt = tx.prepare(
                    "SELECT id, name, summary, overview_md, status, kind, pinned, start_date,
                            end_date, repo_url, local_repo_path, demo_url, created_at, updated_at
                     FROM projects",
                )?;
                let projects = stmt
                    .query_map([], |row| {
                        Ok(crate::domain::project::Project {
                            id: row.get("id")?,
                            name: row.get("name")?,
                            summary: row.get("summary")?,
                            overview_md: row.get("overview_md")?,
                            status: crate::domain::project::ProjectStatus::Idea,
                            kind: crate::domain::project::ProjectKind::Personal,
                            pinned: false,
                            start_date: None,
                            end_date: None,
                            repo_url: None,
                            local_repo_path: None,
                            demo_url: None,
                            created_at: String::new(),
                            updated_at: String::new(),
                        })
                    })?
                    .collect::<Result<Vec<_>, _>>()?;
                for project in &projects {
                    index_project(&tx, project)?;
                    total += 1;
                }
            }

            // 2. Skills（包含别名文本，保障搜索 "pg" 命中 "PostgreSQL"）
            {
                let mut stmt = tx.prepare(
                    "SELECT id, name, aliases_json FROM skills",
                )?;
                let skills = stmt
                    .query_map([], |row| {
                        let aliases_json: String = row.get("aliases_json")?;
                        Ok(crate::domain::skill::Skill {
                            id: row.get("id")?,
                            name: row.get("name")?,
                            aliases: parse_aliases(&aliases_json),
                            category: crate::domain::skill::SkillCategory::Other,
                            color: None,
                            proficiency: crate::domain::skill::SkillProficiency::Learning,
                            created_at: String::new(),
                            updated_at: String::new(),
                        })
                    })?
                    .collect::<Result<Vec<_>, _>>()?;
                for skill in &skills {
                    index_skill(&tx, skill)?;
                    total += 1;
                }
            }

            // 3. Pitfalls（复用 Pitfall 索引构造）
            {
                let mut stmt = tx.prepare(
                    "SELECT id, project_id, title, symptom_md, root_cause_md, solution_md, reference_url
                     FROM pitfalls",
                )?;
                let pitfalls = stmt
                    .query_map([], |row| {
                        Ok(crate::domain::pitfall::Pitfall {
                            id: row.get("id")?,
                            project_id: row.get("project_id")?,
                            project_name: None,
                            title: row.get("title")?,
                            status: crate::domain::pitfall::PitfallStatus::Open,
                            severity: crate::domain::pitfall::PitfallSeverity::Medium,
                            symptom_md: row.get("symptom_md")?,
                            root_cause_md: row.get("root_cause_md")?,
                            solution_md: row.get("solution_md")?,
                            reference_url: row.get("reference_url")?,
                            resolved_at: None,
                            skills: Vec::new(),
                            created_at: String::new(),
                            updated_at: String::new(),
                        })
                    })?
                    .collect::<Result<Vec<_>, _>>()?;
                for pitfall in &pitfalls {
                    index_pitfall(&tx, pitfall)?;
                    total += 1;
                }
            }

            // 4. Decisions
            {
                let mut stmt = tx.prepare(
                    "SELECT id, project_id, title, status, decided_on, context_md,
                            alternatives_md, choice_md, rationale_md, superseded_by_id,
                            created_at, updated_at
                     FROM decisions",
                )?;
                let decisions = stmt
                    .query_map([], crate::services::decision_service::row_to_decision)?
                    .collect::<Result<Vec<_>, _>>()?;
                for decision in &decisions {
                    index_decision(&tx, decision)?;
                    total += 1;
                }
            }

            // 5. Harvests
            {
                let mut stmt = tx.prepare(
                    "SELECT id, project_id, kind, title, content_md, star_situation_md,
                            star_task_md, star_action_md, star_result_md, created_at, updated_at
                     FROM harvests",
                )?;
                let harvests = stmt
                    .query_map([], crate::services::harvest_service::row_to_harvest)?
                    .collect::<Result<Vec<_>, _>>()?;
                for harvest in &harvests {
                    index_harvest(&tx, harvest)?;
                    total += 1;
                }
            }

            tx.commit()?;
            Ok::<u32, crate::domain::error::AppError>(total)
        })?;
        Ok(RebuildIndexResult {
            indexed_count: count,
        })
    }
}

fn escape_fts_phrase(token: &str) -> String {
    format!("\"{}\"", token.replace('"', "\"\""))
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

fn parse_entity_type(value: &str) -> Option<EntityType> {
    Some(match value {
        "project" => EntityType::Project,
        "pitfall" => EntityType::Pitfall,
        "decision" => EntityType::Decision,
        "harvest" => EntityType::Harvest,
        "skill" => EntityType::Skill,
        _ => return None,
    })
}

const fn entity_rank(t: EntityType) -> u8 {
    match t {
        EntityType::Project => 0,
        EntityType::Pitfall => 1,
        EntityType::Decision => 2,
        EntityType::Harvest => 3,
        EntityType::Skill => 4,
    }
}

/// 在正文里截取包含首个命中词的紧凑预览片段（按字符边界切片，绝不劈开 UTF-8）。
fn build_snippet(body: &str, lower_tokens: &[String]) -> String {
    let compact = body.split_whitespace().collect::<Vec<_>>().join(" ");
    if compact.is_empty() {
        return String::new();
    }
    let lower_compact = compact.to_lowercase();
    let match_char_idx = lower_tokens
        .iter()
        .filter_map(|t| {
            lower_compact
                .find(t.as_str())
                .map(|byte_pos| lower_compact[..byte_pos].chars().count())
        })
        .min()
        .unwrap_or(0);

    let chars: Vec<char> = compact.chars().collect();
    let start = match_char_idx.saturating_sub(28);
    let end = (start + 96).min(chars.len());
    let mut snippet: String = chars[start..end].iter().collect();
    if start > 0 {
        snippet.insert(0, '…');
    }
    if end < chars.len() {
        snippet.push('…');
    }
    snippet
}

#[cfg(test)]
mod tests {
    use std::{fs, path::PathBuf};

    use super::SearchService;
    use crate::db::DbHandle;
    use crate::domain::{
        decision::CreateDecisionInput, error::AppError, event::EventBus,
        pitfall::CreatePitfallInput, project::CreateProjectInput, skill::CreateSkillInput,
    };
    use crate::services::{
        decision_service::DecisionService, pitfall_service::PitfallService,
        project_service::ProjectService, skill_service::SkillService,
    };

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
                symptom_md: "error: \"foo_bar\" 进度 100%".into(),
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
        assert_eq!(
            search
                .search(r#"error: "foo_bar""#, None)
                .expect("双引号与下划线")
                .len(),
            1
        );
        assert_eq!(search.search("pg", None).expect("别名").len(), 1);
        assert!(search.search("   ", None).expect("空串").is_empty());

        // 清空索引后验证全量重建
        db.with_conn(|conn| {
            conn.execute("DELETE FROM search_fts", [])?;
            Ok::<_, AppError>(())
        })
        .expect("wipe fts");
        assert!(
            search
                .search("Go 内存", None)
                .expect("empty after wipe")
                .is_empty()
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
