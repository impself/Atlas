//! 技术栈词典业务逻辑：CRUD、别名匹配、项目绑定、实战证据反查与事务化技能合并。

use std::collections::{HashMap, HashSet};

use rusqlite::{Connection, OptionalExtension, Row, Transaction, params};
use uuid::Uuid;

use crate::db::DbHandle;
use crate::domain::{
    error::{AppError, AppResult},
    event::{DomainEvent, EventBus},
    now_utc_rfc3339,
    skill::{
        CreateSkillInput, Skill, SkillCategory, SkillEvidence, SkillEvidenceNote,
        SkillEvidencePitfall, SkillEvidenceProject, SkillProficiency, SkillSummary,
        UpdateSkillInput,
    },
};
use crate::services::{
    clean_nullable, map_conflict,
    search_indexer::{EntityType, SearchDoc, SearchIndexer},
    unknown_db_value,
};

const COLUMNS: &str =
    "id, name, aliases_json, category, color, proficiency, created_at, updated_at";

pub struct SkillService {
    db: DbHandle,
    events: EventBus,
}

impl SkillService {
    pub fn new(db: DbHandle, events: EventBus) -> Self {
        Self { db, events }
    }

    /// 新建技能；名称大小写不敏感查重（同时检查现有别名冲突）。
    pub fn create(&self, input: CreateSkillInput) -> AppResult<Skill> {
        let name = input.name.trim();
        if name.is_empty() {
            return Err(AppError::Validation("技能名称不能为空".into()));
        }
        let aliases = normalize_aliases(name, input.aliases);
        let now = now_utc_rfc3339();
        let skill = Skill {
            id: Uuid::now_v7().to_string(),
            name: name.to_owned(),
            aliases,
            category: input.category.unwrap_or(SkillCategory::Other),
            color: clean_nullable(input.color),
            proficiency: input.proficiency.unwrap_or(SkillProficiency::Learning),
            created_at: now.clone(),
            updated_at: now,
        };

        self.db.with_conn(|conn| {
            let tx = conn.transaction()?;
            let aliases_json = serialize_aliases(&skill.aliases)?;
            tx.execute(
                "INSERT INTO skills (id, name, aliases_json, category, color, proficiency, created_at, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?7)",
                params![
                    skill.id,
                    skill.name,
                    aliases_json,
                    skill.category.as_str(),
                    skill.color,
                    skill.proficiency.as_str(),
                    skill.created_at,
                ],
            )
            .map_err(|err| map_conflict(err, format!("技能已存在: {}", skill.name)))?;
            index_skill(&tx, &skill)?;
            crate::services::kb_service::reindex_notes_for_skill(&tx, &skill.id)?;
            crate::services::pitfall_service::reindex_pitfalls_for_skill(&tx, &skill.id)?;
            tx.commit()?;
            Ok::<(), AppError>(())
        })?;

        self.events.publish(&DomainEvent::SkillCreated {
            id: skill.id.clone(),
        });
        Ok(skill)
    }

    /// 列出全部技能及关联项目/踩坑计数。
    pub fn list(&self) -> AppResult<Vec<SkillSummary>> {
        self.db.with_conn(|conn| {
            let mut stmt = conn.prepare(&format!(
                "SELECT {COLUMNS} FROM skills ORDER BY category ASC, name ASC"
            ))?;
            let skills = stmt
                .query_map([], row_to_skill)?
                .collect::<Result<Vec<_>, _>>()?;
            let project_counts = count_by_skill(
                conn,
                "SELECT skill_id, count(*) FROM project_skills GROUP BY skill_id",
            )?;
            let pitfall_counts = count_by_skill(
                conn,
                "SELECT skill_id, count(*) FROM pitfall_skills GROUP BY skill_id",
            )?;

            Ok(skills
                .into_iter()
                .map(|skill| {
                    let project_count = project_counts.get(&skill.id).copied().unwrap_or(0);
                    let pitfall_count = pitfall_counts.get(&skill.id).copied().unwrap_or(0);
                    SkillSummary {
                        skill,
                        project_count,
                        pitfall_count,
                    }
                })
                .collect())
        })
    }

    /// 模糊匹配技能名称与别名（大小写不敏感）。
    pub fn search_matching(&self, query: &str) -> AppResult<Vec<Skill>> {
        let needle = query.trim().to_lowercase();
        self.db.with_conn(|conn| {
            let mut stmt =
                conn.prepare(&format!("SELECT {COLUMNS} FROM skills ORDER BY name ASC"))?;
            let skills = stmt
                .query_map([], row_to_skill)?
                .collect::<Result<Vec<_>, _>>()?;
            if needle.is_empty() {
                return Ok(skills);
            }
            Ok(skills
                .into_iter()
                .filter(|skill| {
                    skill.name.to_lowercase().contains(&needle)
                        || skill
                            .aliases
                            .iter()
                            .any(|alias| alias.to_lowercase().contains(&needle))
                })
                .collect())
        })
    }

    /// 实战证据反查：使用某技能的全部项目与踩坑记录。
    pub fn get_evidence(&self, skill_id: &str) -> AppResult<SkillEvidence> {
        self.db.with_conn(|conn| {
            let skill = fetch_skill(conn, skill_id)?;

            let mut p_stmt = conn.prepare(
                "SELECT p.id, p.name, p.status, ps.role_note
                 FROM project_skills ps
                 JOIN projects p ON p.id = ps.project_id
                 WHERE ps.skill_id = ?1
                 ORDER BY p.pinned DESC, p.updated_at DESC",
            )?;
            let projects = p_stmt
                .query_map(params![skill_id], |row| {
                    Ok(SkillEvidenceProject {
                        id: row.get("id")?,
                        name: row.get("name")?,
                        status: row.get("status")?,
                        role_note: row.get("role_note")?,
                    })
                })?
                .collect::<Result<Vec<_>, _>>()?;

            let mut f_stmt = conn.prepare(
                "SELECT f.id, f.project_id, p.name AS project_name, f.title, f.status, f.severity
                 FROM pitfall_skills fs
                 JOIN pitfalls f ON f.id = fs.pitfall_id
                 LEFT JOIN projects p ON p.id = f.project_id
                 WHERE fs.skill_id = ?1
                 ORDER BY f.updated_at DESC",
            )?;
            let pitfalls = f_stmt
                .query_map(params![skill_id], |row| {
                    Ok(SkillEvidencePitfall {
                        id: row.get("id")?,
                        project_id: row.get("project_id")?,
                        project_name: row.get("project_name")?,
                        title: row.get("title")?,
                        status: row.get("status")?,
                        severity: row.get("severity")?,
                    })
                })?
                .collect::<Result<Vec<_>, _>>()?;

            let folder_paths = crate::services::kb_service::build_folder_path_map(conn)?;
            let mut n_stmt = conn.prepare(
                "SELECT n.id, n.title, n.folder_id
                 FROM kb_note_skills ns
                 JOIN kb_notes n ON n.id = ns.note_id
                 WHERE ns.skill_id = ?1
                 ORDER BY n.updated_at DESC",
            )?;
            let notes = n_stmt
                .query_map(params![skill_id], |row| {
                    let folder_id: Option<String> = row.get("folder_id")?;
                    let folder_path = folder_id
                        .as_deref()
                        .and_then(|fid| folder_paths.get(fid))
                        .cloned()
                        .unwrap_or_else(|| "根目录".to_owned());
                    Ok(SkillEvidenceNote {
                        id: row.get("id")?,
                        title: row.get("title")?,
                        folder_path,
                    })
                })?
                .collect::<Result<Vec<_>, _>>()?;

            Ok(SkillEvidence {
                skill,
                projects,
                pitfalls,
                notes,
            })
        })
    }

    /// 更新技能元数据并同步 `search_fts`。
    pub fn update(&self, id: &str, input: UpdateSkillInput) -> AppResult<Skill> {
        let updated = self.db.with_conn(|conn| {
            let tx = conn.transaction()?;
            let mut skill = fetch_skill(&tx, id)?;

            if let Some(name) = input.name {
                let trimmed = name.trim();
                if trimmed.is_empty() {
                    return Err(AppError::Validation("技能名称不能为空".into()));
                }
                skill.name = trimmed.to_owned();
            }
            if let Some(aliases) = input.aliases {
                skill.aliases = normalize_aliases(&skill.name, aliases);
            } else {
                skill.aliases = normalize_aliases(&skill.name, skill.aliases);
            }
            if let Some(category) = input.category {
                skill.category = category;
            }
            if input.color.is_some() {
                skill.color = clean_nullable(input.color);
            }
            if let Some(proficiency) = input.proficiency {
                skill.proficiency = proficiency;
            }
            skill.updated_at = now_utc_rfc3339();
            let aliases_json = serialize_aliases(&skill.aliases)?;

            tx.execute(
                "UPDATE skills SET name = ?1, aliases_json = ?2, category = ?3, color = ?4,
                                   proficiency = ?5, updated_at = ?6 WHERE id = ?7",
                params![
                    skill.name,
                    aliases_json,
                    skill.category.as_str(),
                    skill.color,
                    skill.proficiency.as_str(),
                    skill.updated_at,
                    skill.id,
                ],
            )
            .map_err(|err| map_conflict(err, format!("技能名称已存在: {}", skill.name)))?;
            index_skill(&tx, &skill)?;
            crate::services::kb_service::reindex_notes_for_skill(&tx, &skill.id)?;
            crate::services::pitfall_service::reindex_pitfalls_for_skill(&tx, &skill.id)?;
            tx.commit()?;
            Ok::<Skill, AppError>(skill)
        })?;

        self.events.publish(&DomainEvent::SkillUpdated {
            id: updated.id.clone(),
        });
        Ok(updated)
    }

    /// 删除技能，并同步清理 `search_fts` 与 `entity_links`。
    pub fn delete(&self, id: &str) -> AppResult<()> {
        self.db.with_conn(|conn| {
            let tx = conn.transaction()?;
            let _ = fetch_skill(&tx, id)?;
            SearchIndexer::delete(&tx, EntityType::Skill, id)?;
            tx.execute(
                "DELETE FROM entity_links WHERE
                    (source_type = 'skill' AND source_id = ?1)
                    OR (target_type = 'skill' AND target_id = ?1)",
                params![id],
            )?;
            let mut affected_notes = Vec::new();
            {
                let mut stmt =
                    tx.prepare("SELECT note_id FROM kb_note_skills WHERE skill_id = ?1")?;
                for row in stmt.query_map(params![id], |r| r.get::<_, String>(0))? {
                    affected_notes.push(row?);
                }
            }
            let mut affected_pitfalls = Vec::new();
            {
                let mut stmt =
                    tx.prepare("SELECT pitfall_id FROM pitfall_skills WHERE skill_id = ?1")?;
                for row in stmt.query_map(params![id], |r| r.get::<_, String>(0))? {
                    affected_pitfalls.push(row?);
                }
            }
            tx.execute("DELETE FROM skills WHERE id = ?1", params![id])?;
            for note_id in affected_notes {
                crate::services::kb_service::reindex_note_by_id(&tx, &note_id)?;
            }
            for pitfall_id in affected_pitfalls {
                crate::services::pitfall_service::reindex_pitfall_by_id(&tx, &pitfall_id)?;
            }
            tx.commit()?;
            Ok::<(), AppError>(())
        })?;

        self.events
            .publish(&DomainEvent::SkillDeleted { id: id.to_owned() });
        Ok(())
    }

    /// 为项目绑定已有技能（幂等；若已绑定则更新角色备注）。
    pub fn bind_to_project(
        &self,
        project_id: &str,
        skill_id: &str,
        role_note: &str,
    ) -> AppResult<()> {
        let role_note = role_note.trim();
        self.db.with_conn(|conn| {
            let tx = conn.transaction()?;
            let next_order: i32 = tx.query_row(
                "SELECT COALESCE(MAX(sort_order), -1) + 1 FROM project_skills WHERE project_id = ?1",
                params![project_id],
                |row| row.get(0),
            )?;
            tx.execute(
                "INSERT INTO project_skills (project_id, skill_id, role_note, sort_order)
                 VALUES (?1, ?2, ?3, ?4)
                 ON CONFLICT(project_id, skill_id) DO UPDATE SET role_note = excluded.role_note",
                params![project_id, skill_id, role_note, next_order],
            )
            .map_err(|err| map_skill_fk_error(err, project_id, skill_id))?;
            tx.commit()?;
            Ok::<(), AppError>(())
        })?;
        self.events.publish(&DomainEvent::ProjectUpdated {
            id: project_id.to_owned(),
        });
        Ok(())
    }

    /// 按输入名称查找（大小写不敏感匹配名称或别名）；若不存在则立即创建并绑定到项目。
    pub fn create_and_bind_to_project(
        &self,
        project_id: &str,
        raw_name: &str,
        role_note: &str,
    ) -> AppResult<Skill> {
        let name = raw_name.trim();
        if name.is_empty() {
            return Err(AppError::Validation("技能名称不能为空".into()));
        }
        let lower = name.to_lowercase();
        let (skill, created) = self.db.with_conn(|conn| {
            let tx = conn.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
            let existing = find_exact_by_name_or_alias(&tx, &lower)?;
            let (skill, created) = match existing {
                Some(skill) => (skill, false),
                None => {
                    let now = now_utc_rfc3339();
                    let skill = Skill {
                        id: Uuid::now_v7().to_string(),
                        name: name.to_owned(),
                        aliases: Vec::new(),
                        category: SkillCategory::Other,
                        color: None,
                        proficiency: SkillProficiency::Learning,
                        created_at: now.clone(),
                        updated_at: now,
                    };
                    match tx.execute(
                        "INSERT INTO skills (id, name, aliases_json, category, color, proficiency, created_at, updated_at)
                         VALUES (?1, ?2, '[]', ?3, NULL, ?4, ?5, ?5)",
                        params![
                            skill.id,
                            skill.name,
                            skill.category.as_str(),
                            skill.proficiency.as_str(),
                            skill.created_at,
                        ],
                    ) {
                        Ok(_) => {
                            index_skill(&tx, &skill)?;
                            (skill, true)
                        }
                        Err(err) if is_unique_violation(&err) => {
                            if let Some(found) = find_exact_by_name_or_alias(&tx, &lower)? {
                                (found, false)
                            } else {
                                return Err(AppError::Conflict(format!(
                                    "技能名称已存在: {name}"
                                )));
                            }
                        }
                        Err(err) => return Err(err.into()),
                    }
                }
            };
            let next_order: i32 = tx.query_row(
                "SELECT COALESCE(MAX(sort_order), -1) + 1 FROM project_skills WHERE project_id = ?1",
                params![project_id],
                |row| row.get(0),
            )?;
            tx.execute(
                "INSERT INTO project_skills (project_id, skill_id, role_note, sort_order)
                 VALUES (?1, ?2, ?3, ?4)
                 ON CONFLICT(project_id, skill_id) DO NOTHING",
                params![project_id, skill.id, role_note.trim(), next_order],
            )
            .map_err(|err| map_skill_fk_error(err, project_id, &skill.id))?;
            tx.commit()?;
            Ok::<(Skill, bool), AppError>((skill, created))
        })?;

        if created {
            self.events.publish(&DomainEvent::SkillCreated {
                id: skill.id.clone(),
            });
        }
        self.events.publish(&DomainEvent::ProjectUpdated {
            id: project_id.to_owned(),
        });
        Ok(skill)
    }

    /// 解除项目与技能的绑定。
    pub fn unbind_from_project(&self, project_id: &str, skill_id: &str) -> AppResult<()> {
        self.db.with_conn(|conn| {
            conn.execute(
                "DELETE FROM project_skills WHERE project_id = ?1 AND skill_id = ?2",
                params![project_id, skill_id],
            )?;
            Ok::<(), AppError>(())
        })?;
        self.events.publish(&DomainEvent::ProjectUpdated {
            id: project_id.to_owned(),
        });
        Ok(())
    }

    /// 更新项目绑定技能的角色备注。
    pub fn update_project_skill_note(
        &self,
        project_id: &str,
        skill_id: &str,
        role_note: &str,
    ) -> AppResult<()> {
        let changed = self.db.with_conn(|conn| {
            Ok::<usize, AppError>(conn.execute(
                "UPDATE project_skills SET role_note = ?1 WHERE project_id = ?2 AND skill_id = ?3",
                params![role_note.trim(), project_id, skill_id],
            )?)
        })?;
        if changed == 0 {
            return Err(AppError::NotFound("该项目未绑定此技术栈".into()));
        }
        self.events.publish(&DomainEvent::ProjectUpdated {
            id: project_id.to_owned(),
        });
        Ok(())
    }

    /// 事务化技能合并：把 `source_id` 合并进 `target_id`，自动将旧名与别名沉淀至目标别名列表，
    /// 迁移全部 `project_skills` / `pitfall_skills` 关联并同步 `search_fts`。
    pub fn merge(&self, source_id: &str, target_id: &str) -> AppResult<Skill> {
        if source_id == target_id {
            return Err(AppError::Validation("不能将技能合并到其自身".into()));
        }
        let merged = self.db.with_conn(|conn| {
            let tx = conn.transaction()?;
            let source = fetch_skill(&tx, source_id)?;
            let mut target = fetch_skill(&tx, target_id)?;

            // 将源技能名称及其全部别名并入目标技能别名（大小写不敏感去重，排除目标主名）
            let mut combined = target.aliases;
            combined.push(source.name);
            combined.extend(source.aliases);
            target.aliases = normalize_aliases(&target.name, combined);
            target.updated_at = now_utc_rfc3339();
            let aliases_json = serialize_aliases(&target.aliases)?;

            tx.execute(
                "UPDATE skills SET aliases_json = ?1, updated_at = ?2 WHERE id = ?3",
                params![aliases_json, target.updated_at, target.id],
            )?;

            // 若目标技能在同项目中的 role_note 为空而源技能有值，先保留源备注再迁入
            tx.execute(
                "UPDATE project_skills AS tgt
                 SET role_note = (
                    SELECT src.role_note FROM project_skills src
                    WHERE src.project_id = tgt.project_id AND src.skill_id = ?1
                 )
                 WHERE tgt.skill_id = ?2
                   AND tgt.role_note = ''
                   AND EXISTS (
                       SELECT 1 FROM project_skills src
                       WHERE src.project_id = tgt.project_id AND src.skill_id = ?1 AND src.role_note != ''
                   )",
                params![source_id, target_id],
            )?;
            tx.execute(
                "INSERT OR IGNORE INTO project_skills (project_id, skill_id, role_note, sort_order)
                 SELECT project_id, ?2, role_note, sort_order FROM project_skills WHERE skill_id = ?1",
                params![source_id, target_id],
            )?;
            tx.execute(
                "DELETE FROM project_skills WHERE skill_id = ?1",
                params![source_id],
            )?;

            tx.execute(
                "INSERT OR IGNORE INTO pitfall_skills (pitfall_id, skill_id)
                 SELECT pitfall_id, ?2 FROM pitfall_skills WHERE skill_id = ?1",
                params![source_id, target_id],
            )?;
            tx.execute(
                "DELETE FROM pitfall_skills WHERE skill_id = ?1",
                params![source_id],
            )?;

            tx.execute(
                "INSERT OR IGNORE INTO kb_note_skills (note_id, skill_id)
                 SELECT note_id, ?2 FROM kb_note_skills WHERE skill_id = ?1",
                params![source_id, target_id],
            )?;
            tx.execute(
                "DELETE FROM kb_note_skills WHERE skill_id = ?1",
                params![source_id],
            )?;

            // 迁移通用 entity_links（防止重复主键报错，且排除产生指向自身的自环行）
            tx.execute(
                "INSERT OR IGNORE INTO entity_links (source_type, source_id, target_type, target_id, relation_type, created_at)
                 SELECT source_type, ?2, target_type, target_id, relation_type, created_at
                 FROM entity_links
                 WHERE source_type = 'skill' AND source_id = ?1
                   AND NOT (target_type = 'skill' AND target_id IN (?1, ?2))",
                params![source_id, target_id],
            )?;
            tx.execute(
                "INSERT OR IGNORE INTO entity_links (source_type, source_id, target_type, target_id, relation_type, created_at)
                 SELECT source_type, source_id, target_type, ?2, relation_type, created_at
                 FROM entity_links
                 WHERE target_type = 'skill' AND target_id = ?1
                   AND NOT (source_type = 'skill' AND source_id IN (?1, ?2))",
                params![source_id, target_id],
            )?;
            tx.execute(
                "DELETE FROM entity_links WHERE
                    (source_type = 'skill' AND source_id = ?1)
                    OR (target_type = 'skill' AND target_id = ?1)",
                params![source_id],
            )?;

            index_skill(&tx, &target)?;
            crate::services::kb_service::reindex_notes_for_skill(&tx, &target.id)?;
            crate::services::pitfall_service::reindex_pitfalls_for_skill(&tx, &target.id)?;
            SearchIndexer::delete(&tx, EntityType::Skill, source_id)?;
            tx.execute("DELETE FROM skills WHERE id = ?1", params![source_id])?;
            tx.commit()?;
            Ok::<Skill, AppError>(target)
        })?;

        self.events.publish(&DomainEvent::SkillMerged {
            from_id: source_id.to_owned(),
            to_id: merged.id.clone(),
        });
        Ok(merged)
    }
}

pub(crate) fn index_skill(tx: &Transaction<'_>, skill: &Skill) -> AppResult<()> {
    let body = skill.aliases.join(" ");
    SearchIndexer::upsert(
        tx,
        SearchDoc {
            entity_type: EntityType::Skill,
            entity_id: &skill.id,
            project_id: None,
            title: &skill.name,
            updated_at: &skill.updated_at,
            body: &body,
        },
    )
}

fn is_unique_violation(err: &rusqlite::Error) -> bool {
    matches!(
        err,
        rusqlite::Error::SqliteFailure(e, _)
            if e.code == rusqlite::ErrorCode::ConstraintViolation
                && (e.extended_code == 2067 || e.extended_code == 1555)
    )
}

fn map_skill_fk_error(err: rusqlite::Error, project_id: &str, skill_id: &str) -> AppError {
    if matches!(
        &err,
        rusqlite::Error::SqliteFailure(e, _) if e.code == rusqlite::ErrorCode::ConstraintViolation
    ) {
        return AppError::NotFound(format!(
            "关联的项目或技能已不存在（project={project_id}, skill={skill_id}）"
        ));
    }
    err.into()
}

pub(crate) fn find_exact_by_name_or_alias(
    conn: &Connection,
    lower_name: &str,
) -> AppResult<Option<Skill>> {
    let mut stmt = conn.prepare(&format!("SELECT {COLUMNS} FROM skills"))?;
    let skills = stmt
        .query_map([], row_to_skill)?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(skills.into_iter().find(|skill| {
        skill.name.to_lowercase() == lower_name
            || skill
                .aliases
                .iter()
                .any(|alias| alias.to_lowercase() == lower_name)
    }))
}

fn fetch_skill(conn: &Connection, id: &str) -> AppResult<Skill> {
    conn.query_row(
        &format!("SELECT {COLUMNS} FROM skills WHERE id = ?1"),
        params![id],
        row_to_skill,
    )
    .optional()?
    .ok_or_else(|| AppError::NotFound(format!("技能不存在: {id}")))
}

fn count_by_skill(conn: &Connection, sql: &str) -> AppResult<HashMap<String, u32>> {
    let mut stmt = conn.prepare(sql)?;
    let rows = stmt.query_map([], |row| {
        Ok((row.get::<_, String>(0)?, row.get::<_, u32>(1)?))
    })?;
    let mut map = HashMap::new();
    for row in rows {
        let (id, cnt) = row?;
        map.insert(id, cnt);
    }
    Ok(map)
}

fn normalize_aliases(main_name: &str, aliases: Vec<String>) -> Vec<String> {
    let main_lower = main_name.trim().to_lowercase();
    let mut seen = HashSet::new();
    seen.insert(main_lower);
    let mut result = Vec::new();
    for raw in aliases {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            continue;
        }
        let lower = trimmed.to_lowercase();
        if seen.insert(lower) {
            result.push(trimmed.to_owned());
        }
    }
    result
}

fn serialize_aliases(aliases: &[String]) -> AppResult<String> {
    serde_json::to_string(aliases)
        .map_err(|err| AppError::Internal(format!("序列化技能别名失败: {err}")))
}

pub(crate) fn parse_aliases(json: &str) -> Vec<String> {
    serde_json::from_str::<Vec<String>>(json).unwrap_or_default()
}

fn row_to_skill(row: &Row<'_>) -> rusqlite::Result<Skill> {
    let aliases_json: String = row.get("aliases_json")?;
    let category: String = row.get("category")?;
    let proficiency: String = row.get("proficiency")?;
    Ok(Skill {
        id: row.get("id")?,
        name: row.get("name")?,
        aliases: parse_aliases(&aliases_json),
        category: SkillCategory::from_db(&category)
            .ok_or_else(|| unknown_db_value("技能分类", &category))?,
        color: row.get("color")?,
        proficiency: SkillProficiency::from_db(&proficiency)
            .ok_or_else(|| unknown_db_value("技能熟练度", &proficiency))?,
        created_at: row.get("created_at")?,
        updated_at: row.get("updated_at")?,
    })
}

#[cfg(test)]
mod tests {
    use std::{fs, path::PathBuf};

    use super::{CreateSkillInput, SkillService};
    use crate::db::DbHandle;
    use crate::domain::{
        error::AppError,
        event::EventBus,
        skill::{SkillCategory, SkillProficiency},
    };

    fn with_skill_env(run: impl FnOnce(&SkillService, &DbHandle)) {
        let root: PathBuf =
            std::env::temp_dir().join(format!("atlas-skill-{}", uuid::Uuid::new_v4()));
        let db = DbHandle::open(&root.join("data")).expect("open db");
        let service = SkillService::new(db.clone(), EventBus::new());
        run(&service, &db);
        drop(service);
        drop(db);
        fs::remove_dir_all(&root).expect("clean up");
    }

    #[test]
    fn merge_moves_links_preserves_role_note_and_records_old_name_as_alias() {
        with_skill_env(|service, db| {
            let postgres = service
                .create(CreateSkillInput {
                    name: "Postgres".into(),
                    aliases: vec!["pg".into(), "POSTGRES".into()],
                    category: Some(SkillCategory::Database),
                    ..Default::default()
                })
                .expect("create source");
            let postgresql = service
                .create(CreateSkillInput {
                    name: "PostgreSQL".into(),
                    aliases: vec!["psql".into()],
                    category: Some(SkillCategory::Database),
                    proficiency: Some(SkillProficiency::Proficient),
                    ..Default::default()
                })
                .expect("create target");

            db.with_conn(|conn| {
                conn.execute("INSERT INTO projects (id, name) VALUES ('p1', 'Atlas'), ('p2', 'Docs')", [])?;
                conn.execute("INSERT INTO pitfalls (id, project_id, title) VALUES ('f1', 'p1', '连接池')", [])?;
                conn.execute(
                    "INSERT INTO project_skills (project_id, skill_id, role_note) VALUES ('p1', ?1, '主库'), ('p2', ?1, '备库')",
                    [&postgres.id],
                )?;
                conn.execute(
                    "INSERT INTO project_skills (project_id, skill_id, role_note) VALUES ('p1', ?1, '')",
                    [&postgresql.id],
                )?;
                conn.execute(
                    "INSERT INTO pitfall_skills (pitfall_id, skill_id) VALUES ('f1', ?1)",
                    [&postgres.id],
                )?;
                Ok::<_, AppError>(())
            })
            .expect("seed");

            let merged = service.merge(&postgres.id, &postgresql.id).expect("merge");
            assert_eq!(merged.name, "PostgreSQL");
            assert!(merged.aliases.contains(&"psql".to_owned()));
            assert!(merged.aliases.contains(&"Postgres".to_owned()));
            assert!(merged.aliases.contains(&"pg".to_owned()));

            let evidence = service.get_evidence(&postgresql.id).expect("evidence");
            assert_eq!(evidence.projects.len(), 2);
            let p1 = evidence.projects.iter().find(|p| p.id == "p1").expect("p1");
            assert_eq!(p1.role_note, "主库", "目标备注为空时应继承源备注");
            assert_eq!(evidence.pitfalls.len(), 1);

            // 旧技能已删除且 FTS 中可按旧名命中新技能
            assert!(matches!(
                service.get_evidence(&postgres.id),
                Err(AppError::NotFound(_))
            ));
            let fts_id: String = db
                .with_conn(|conn| {
                    Ok::<_, AppError>(conn.query_row(
                        "SELECT d.entity_id
                         FROM search_fts
                         JOIN search_docs d ON d.id = search_fts.rowid
                         WHERE search_fts MATCH '\"Postgres\"'",
                        [],
                        |row| row.get(0),
                    )?)
                })
                .expect("fts hit");
            assert_eq!(fts_id, postgresql.id);
        });
    }

    #[test]
    fn create_and_bind_reuses_existing_skill_matched_by_alias() {
        with_skill_env(|service, db| {
            db.with_conn(|conn| {
                conn.execute("INSERT INTO projects (id, name) VALUES ('p1', 'Atlas')", [])?;
                Ok::<_, AppError>(())
            })
            .expect("project");
            let pg = service
                .create(CreateSkillInput {
                    name: "PostgreSQL".into(),
                    aliases: vec!["pg".into()],
                    ..Default::default()
                })
                .expect("pg");
            let bound = service
                .create_and_bind_to_project("p1", "PG", "主数据库")
                .expect("reuse by alias");
            assert_eq!(bound.id, pg.id);
            assert_eq!(service.list().expect("list").len(), 1);
        });
    }

    #[test]
    fn duplicate_name_returns_conflict_error() {
        with_skill_env(|service, _| {
            service
                .create(CreateSkillInput {
                    name: "Rust".into(),
                    ..Default::default()
                })
                .expect("first");
            let err = service
                .create(CreateSkillInput {
                    name: "rust".into(),
                    ..Default::default()
                })
                .expect_err("dup");
            assert!(matches!(err, AppError::Conflict(_)));
        });
    }

    #[test]
    fn merge_prevents_self_loops_and_bind_reports_missing_skill() {
        with_skill_env(|service, db| {
            let a = service
                .create(CreateSkillInput {
                    name: "SkillA".into(),
                    ..Default::default()
                })
                .expect("a");
            let b = service
                .create(CreateSkillInput {
                    name: "SkillB".into(),
                    ..Default::default()
                })
                .expect("b");
            db.with_conn(|conn| {
                conn.execute("INSERT INTO projects (id, name) VALUES ('p1', 'Atlas')", [])?;
                conn.execute(
                    "INSERT INTO entity_links (source_type, source_id, target_type, target_id, relation_type)
                     VALUES ('skill', ?1, 'skill', ?2, 'relates_to')",
                    rusqlite::params![&a.id, &b.id],
                )?;
                Ok::<_, AppError>(())
            })
            .expect("seed link");

            service.merge(&a.id, &b.id).expect("merge");
            let self_loops: i64 = db
                .with_conn(|conn| {
                    Ok::<_, AppError>(conn.query_row(
                        "SELECT count(*) FROM entity_links
                         WHERE source_type = 'skill' AND target_type = 'skill' AND source_id = target_id",
                        [],
                        |r| r.get(0),
                    )?)
                })
                .expect("count self loops");
            assert_eq!(self_loops, 0);

            assert!(matches!(
                service.bind_to_project("p1", "missing-skill", ""),
                Err(AppError::NotFound(_))
            ));
        });
    }
}
