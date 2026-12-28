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
    interview_service::index_all_interview_questions,
    kb_service::index_all_notes,
    pitfall_service::index_pitfall,
    project_service::index_all_projects,
    prompt_service::index_all_prompts,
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
        let (sql, values) = ranked_search_query(&tokens, query.trim(), limit.unwrap_or(40));
        let lower_tokens: Vec<String> = tokens.iter().map(|token| token.to_lowercase()).collect();
        self.db.with_conn(|conn| {
            let mut stmt = conn.prepare(&sql)?;
            let rows = stmt.query_map(params_from_iter(values), |row| {
                let raw_type: String = row.get("entity_type")?;
                let entity_type = parse_entity_type(&raw_type)
                    .ok_or_else(|| unknown_db_value("检索实体类型", &raw_type))?;
                let body: String = row.get("body")?;
                Ok(SearchHit {
                    entity_type,
                    entity_id: row.get("entity_id")?,
                    project_id: row.get("project_id")?,
                    project_name: row.get("project_name")?,
                    title: row.get("title")?,
                    snippet: build_snippet(&body, &lower_tokens),
                    title_matched: row.get::<_, i64>("title_hits")? > 0,
                })
            })?;
            Ok(rows.collect::<Result<_, _>>()?)
        })
    }

    /// 在单个事务内清空并全量重建 `search_fts`（覆盖全部 5 类实体）。
    pub fn rebuild_index(&self) -> AppResult<RebuildIndexResult> {
        let count = self.db.with_conn(|conn| {
            let tx = conn.transaction()?;
            tx.execute("DELETE FROM search_fts", [])?;
            let mut total = index_all_projects(&tx)?;

            // 2. Skills（包含别名文本，保障搜索 "pg" 命中 "PostgreSQL"）
            {
                let mut stmt = tx.prepare("SELECT id, name, aliases_json FROM skills")?;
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
                    "SELECT id, project_id, title, symptom_md, investigation_md,
                            root_cause_md, solution_md, verification_md, reference_url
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
                            investigation_md: row.get("investigation_md")?,
                            root_cause_md: row.get("root_cause_md")?,
                            solution_md: row.get("solution_md")?,
                            verification_md: row.get("verification_md")?,
                            is_interview_focus: false,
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
                            star_task_md, star_action_md, star_result_md,
                            evidence_md, resume_line, is_interview_focus, created_at, updated_at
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

            // 6. Interview questions（复用面试题服务索引规则）
            total += index_all_interview_questions(&tx)?;

            // 7. Personal knowledge base notes（含技术栈名称与别名）
            total += index_all_notes(&tx)?;

            // 8. Prompts（含分类路径与自由标签）
            total += index_all_prompts(&tx)?;

            tx.commit()?;
            Ok::<u32, crate::domain::error::AppError>(total)
        })?;
        Ok(RebuildIndexResult {
            indexed_count: count,
        })
    }
}

fn ranked_search_query(tokens: &[&str], query: &str, limit: u32) -> (String, Vec<Value>) {
    const MATCH: &str = "(s.rowid IN (SELECT rowid FROM search_fts WHERE search_fts MATCH ?))";
    const TITLE_LIKE: &str = "(s.title LIKE ? ESCAPE '\\')";
    let mut title_hits = Vec::new();
    let mut filters = Vec::new();
    let mut fts_phrases = Vec::new();
    let mut title_values = Vec::new();
    let mut filter_values = Vec::new();
    for token in tokens {
        if token.chars().count() >= 3 {
            let phrase = escape_fts_phrase(token);
            title_hits.push(MATCH);
            title_values.push(Value::Text(format!("title : {phrase}")));
            fts_phrases.push(phrase);
        } else {
            let pattern = format!("%{}%", escape_like(token));
            title_hits.push(TITLE_LIKE);
            filters.push("(s.title LIKE ? ESCAPE '\\' OR s.body LIKE ? ESCAPE '\\')");
            title_values.push(Value::Text(pattern.clone()));
            filter_values.push(Value::Text(pattern.clone()));
            filter_values.push(Value::Text(pattern));
        }
    }
    if !fts_phrases.is_empty() {
        filters.push("search_fts MATCH ?");
        filter_values.push(Value::Text(fts_phrases.join(" AND ")));
    }
    // 排序需要覆盖所有命中记录，最后才限制返回数量。
    let sql = format!(
        "SELECT s.entity_type, s.entity_id, s.project_id, p.name AS project_name, s.title, s.body,
                ({}) AS title_hits
         FROM search_fts s
         LEFT JOIN projects p ON p.id = s.project_id
         WHERE {}
         ORDER BY (s.title = ? COLLATE NOCASE) DESC, title_hits DESC,
                  CASE s.entity_type
                    WHEN 'project' THEN p.updated_at
                    WHEN 'pitfall' THEN (SELECT updated_at FROM pitfalls WHERE id = s.entity_id)
                    WHEN 'decision' THEN (SELECT updated_at FROM decisions WHERE id = s.entity_id)
                    WHEN 'harvest' THEN (SELECT updated_at FROM harvests WHERE id = s.entity_id)
                    WHEN 'skill' THEN (SELECT updated_at FROM skills WHERE id = s.entity_id)
                    WHEN 'interview_question' THEN (SELECT updated_at FROM interview_questions WHERE id = s.entity_id)
                    WHEN 'note' THEN (SELECT updated_at FROM kb_notes WHERE id = s.entity_id)
         WHEN 'prompt' THEN (SELECT updated_at FROM prompts WHERE id = s.entity_id)
                  END DESC,
                  s.title, s.entity_id
         LIMIT ?",
        title_hits.join(" + "),
        filters.join(" AND "),
    );
    title_values.extend(filter_values);
    title_values.push(Value::Text(query.to_owned()));
    title_values.push(Value::Integer(i64::from(limit.clamp(1, 200))));
    (sql, title_values)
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
        "interview_question" => EntityType::InterviewQuestion,
        "note" => EntityType::Note,
        "prompt" => EntityType::Prompt,
        _ => return None,
    })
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
    use std::{fs, path::PathBuf, time::Instant};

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
                    ('z-partial', 'Rust 锁实验', '2026-12-28T09:00:00.000Z');
                 INSERT INTO search_fts (entity_type, entity_id, title, body)
                 SELECT 'pitfall', id, title, symptom_md FROM pitfalls ORDER BY id;",
            )?;
            tx.commit()?;
            Ok::<_, AppError>(())
        })
        .expect("seed real sqlite records and index");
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
