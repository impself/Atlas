//! 个人知识库业务逻辑：多级目录、独立笔记、技术标签、收藏/最近访问、Markdown 导入导出。

use std::{
    collections::{HashMap, HashSet},
    fs,
    path::{Path, PathBuf},
};

use rusqlite::{
    Connection, OptionalExtension, Row, Transaction, params, params_from_iter, types::Value,
};
use uuid::Uuid;

use crate::db::DbHandle;
use crate::domain::{
    error::{AppError, AppResult},
    event::{DomainEvent, EventBus},
    kb::{
        CreateKbFolderInput, CreateKbNoteInput, KbExportResult, KbFolder, KbImportResult, KbNote,
        KbNoteFilter, KbNoteSort, UpdateKbFolderInput, UpdateKbNoteInput,
    },
    now_utc_rfc3339,
    pitfall::PitfallSkillRef,
    sanitize_file_stem,
};
use crate::services::{
    asset_service::{ASSET_DIR_NAME, AssetService, extract_asset_refs, is_safe_single_segment},
    clean_nullable,
    search_indexer::{EntityType, SearchDoc, SearchIndexer},
    skill_service::parse_aliases,
};

const FOLDER_COLUMNS: &str = "id, parent_id, name, sort_order, created_at, updated_at";
const NOTE_COLUMNS: &str =
    "id, folder_id, title, content_md, is_favorite, last_accessed_at, created_at, updated_at";

pub struct KbService {
    db: DbHandle,
    events: EventBus,
    assets: AssetService,
}

impl KbService {
    pub fn new(db: DbHandle, events: EventBus) -> Self {
        let assets = AssetService::new(db.clone());
        Self { db, events, assets }
    }

    // ─────────────────────────── 目录 ───────────────────────────

    pub fn create_folder(&self, input: CreateKbFolderInput) -> AppResult<KbFolder> {
        let name = input.name.trim();
        if name.is_empty() {
            return Err(AppError::Validation("文件夹名称不能为空".into()));
        }
        let parent_id = clean_nullable(input.parent_id);
        let now = now_utc_rfc3339();
        let folder = KbFolder {
            id: Uuid::now_v7().to_string(),
            parent_id,
            name: name.to_owned(),
            sort_order: 0,
            created_at: now.clone(),
            updated_at: now,
        };
        self.db.with_conn(|conn| {
            if let Some(pid) = &folder.parent_id {
                let _ = fetch_folder(conn, pid)?;
            }
            conn.execute(
                "INSERT INTO kb_folders (id, parent_id, name, sort_order, created_at, updated_at)
                 VALUES (?1, ?2, ?3, 0, ?4, ?4)",
                params![folder.id, folder.parent_id, folder.name, folder.created_at],
            )?;
            Ok::<(), AppError>(())
        })?;
        self.events.publish(&DomainEvent::KbFolderCreated {
            id: folder.id.clone(),
        });
        Ok(folder)
    }

    pub fn list_folders(&self) -> AppResult<Vec<KbFolder>> {
        self.db.with_conn(|conn| {
            let mut stmt = conn.prepare(&format!(
                "SELECT {FOLDER_COLUMNS} FROM kb_folders ORDER BY sort_order ASC, name ASC"
            ))?;
            let rows = stmt.query_map([], row_to_folder)?;
            Ok(rows.collect::<Result<Vec<_>, _>>()?)
        })
    }

    pub fn update_folder(&self, id: &str, input: UpdateKbFolderInput) -> AppResult<KbFolder> {
        let updated = self.db.with_conn(|conn| {
            let tx = conn.transaction()?;
            let mut folder = fetch_folder(&tx, id)?;

            if let Some(name) = input.name {
                let trimmed = name.trim();
                if trimmed.is_empty() {
                    return Err(AppError::Validation("文件夹名称不能为空".into()));
                }
                folder.name = trimmed.to_owned();
            }
            if input.parent_id.is_some() {
                let next_parent = clean_nullable(input.parent_id);
                if next_parent.as_deref() == Some(id) {
                    return Err(AppError::Validation("不能将文件夹移入自身".into()));
                }
                if let Some(ref pid) = next_parent {
                    let _ = fetch_folder(&tx, pid)?;
                    if is_descendant(&tx, id, pid)? {
                        return Err(AppError::Validation("不能将文件夹移入其子目录".into()));
                    }
                }
                folder.parent_id = next_parent;
            }
            if let Some(sort_order) = input.sort_order {
                folder.sort_order = sort_order;
            }
            folder.updated_at = now_utc_rfc3339();

            tx.execute(
                "UPDATE kb_folders SET parent_id = ?1, name = ?2, sort_order = ?3, updated_at = ?4
                 WHERE id = ?5",
                params![
                    folder.parent_id,
                    folder.name,
                    folder.sort_order,
                    folder.updated_at,
                    folder.id
                ],
            )?;
            tx.commit()?;
            Ok::<KbFolder, AppError>(folder)
        })?;
        self.events.publish(&DomainEvent::KbFolderUpdated {
            id: updated.id.clone(),
        });
        Ok(updated)
    }

    /// 仅允许删除空文件夹；若含子目录或笔记则保留原内容并报错提示。
    pub fn delete_folder(&self, id: &str) -> AppResult<()> {
        self.db.with_conn(|conn| {
            let tx = conn.transaction()?;
            let _ = fetch_folder(&tx, id)?;
            let child_folders: i64 = tx.query_row(
                "SELECT count(*) FROM kb_folders WHERE parent_id = ?1",
                params![id],
                |row| row.get(0),
            )?;
            let child_notes: i64 = tx.query_row(
                "SELECT count(*) FROM kb_notes WHERE folder_id = ?1",
                params![id],
                |row| row.get(0),
            )?;
            if child_folders > 0 || child_notes > 0 {
                return Err(AppError::Conflict(
                    "文件夹非空，请先移出其中的子文件夹和笔记后再删除".into(),
                ));
            }
            tx.execute("DELETE FROM kb_folders WHERE id = ?1", params![id])?;
            tx.commit()?;
            Ok::<(), AppError>(())
        })?;
        self.events
            .publish(&DomainEvent::KbFolderDeleted { id: id.to_owned() });
        Ok(())
    }

    // ─────────────────────────── 笔记 ───────────────────────────

    pub fn create_note(&self, input: CreateKbNoteInput) -> AppResult<KbNote> {
        let title = input.title.trim();
        if title.is_empty() {
            return Err(AppError::Validation("笔记标题不能为空".into()));
        }
        let folder_id = clean_nullable(input.folder_id);
        let now = now_utc_rfc3339();
        let id = Uuid::now_v7().to_string();

        let note = self.db.with_conn(|conn| {
            let tx = conn.transaction()?;
            if let Some(ref fid) = folder_id {
                let _ = fetch_folder(&tx, fid)?;
            }
            tx.execute(
                "INSERT INTO kb_notes (id, folder_id, title, content_md, is_favorite, created_at, updated_at)
                 VALUES (?1, ?2, ?3, ?4, 0, ?5, ?5)",
                params![id, folder_id, title, input.content_md, now],
            )?;
            replace_note_skills(&tx, &id, &input.skill_ids)?;
            let loaded = fetch_note(&tx, &id)?;
            index_note_in_tx(&tx, &loaded)?;
            tx.commit()?;
            Ok::<KbNote, AppError>(loaded)
        })?;

        self.events.publish(&DomainEvent::KbNoteCreated {
            id: note.id.clone(),
        });
        Ok(note)
    }

    pub fn get_note(&self, id: &str) -> AppResult<KbNote> {
        self.db.with_conn(|conn| fetch_note(conn, id))
    }

    /// 仅更新最近访问时间，不改变内容编辑时间 `updated_at`（PRD B3）。
    pub fn mark_note_accessed(&self, id: &str) -> AppResult<()> {
        let now = now_utc_rfc3339();
        let changed = self.db.with_conn(|conn| {
            Ok::<usize, AppError>(conn.execute(
                "UPDATE kb_notes SET last_accessed_at = ?1 WHERE id = ?2",
                params![now, id],
            )?)
        })?;
        if changed == 0 {
            return Err(AppError::NotFound(format!("笔记不存在: {id}")));
        }
        Ok(())
    }

    pub fn list_notes(&self, filter: KbNoteFilter) -> AppResult<Vec<KbNote>> {
        self.db.with_conn(|conn| {
            let mut clauses = Vec::new();
            let mut values: Vec<Value> = Vec::new();

            if filter.root_only {
                clauses.push("n.folder_id IS NULL".to_owned());
            } else if let Some(fid) = filter
                .folder_id
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                clauses.push("n.folder_id = ?".to_owned());
                values.push(Value::Text(fid.to_owned()));
            }
            if filter.favorite_only {
                clauses.push("n.is_favorite = 1".to_owned());
            }
            if let Some(sid) = filter
                .skill_id
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                clauses.push(
                    "EXISTS (SELECT 1 FROM kb_note_skills ns WHERE ns.note_id = n.id AND ns.skill_id = ?)"
                        .to_owned(),
                );
                values.push(Value::Text(sid.to_owned()));
            }
            if let Some(q) = filter.query.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
                for token in q.split_whitespace() {
                    let pattern = format!("%{}%", escape_like(token));
                    clauses.push(
                        "(n.title LIKE ? ESCAPE '\\' OR n.content_md LIKE ? ESCAPE '\\' \
                          OR EXISTS (SELECT 1 FROM kb_note_skills ns JOIN skills s ON s.id = ns.skill_id \
                                     WHERE ns.note_id = n.id AND (s.name LIKE ? ESCAPE '\\' OR s.aliases_json LIKE ? ESCAPE '\\')))"
                            .to_owned(),
                    );
                    values.push(Value::Text(pattern.clone()));
                    values.push(Value::Text(pattern.clone()));
                    values.push(Value::Text(pattern.clone()));
                    values.push(Value::Text(pattern));
                }
            }
            if matches!(filter.sort, Some(KbNoteSort::AccessedDesc)) {
                clauses.push("n.last_accessed_at IS NOT NULL".to_owned());
            }

            let where_sql = if clauses.is_empty() {
                String::new()
            } else {
                format!("WHERE {}", clauses.join(" AND "))
            };
            let order_sql = match filter.sort.unwrap_or(KbNoteSort::UpdatedDesc) {
                KbNoteSort::UpdatedDesc => "ORDER BY n.updated_at DESC, n.id ASC",
                KbNoteSort::AccessedDesc => "ORDER BY n.last_accessed_at DESC, n.id ASC",
            };
            let sql = format!(
                "SELECT n.id, n.folder_id, n.title, '' AS content_md,
                        n.is_favorite, n.last_accessed_at, n.created_at, n.updated_at
                 FROM kb_notes n {where_sql} {order_sql}"
            );
            let mut stmt = conn.prepare(&sql)?;
            let mut notes = stmt
                .query_map(params_from_iter(values), row_to_note)?
                .collect::<Result<Vec<_>, _>>()?;

            let folder_paths = build_folder_path_map(conn)?;
            let mut skills_map = fetch_all_note_skills(conn)?;
            for note in &mut notes {
                note.folder_path = note
                    .folder_id
                    .as_deref()
                    .and_then(|fid| folder_paths.get(fid))
                    .cloned()
                    .unwrap_or_else(|| "根目录".to_owned());
                note.skills = skills_map.remove(&note.id).unwrap_or_default();
            }
            Ok(notes)
        })
    }

    pub fn update_note(&self, id: &str, input: UpdateKbNoteInput) -> AppResult<KbNote> {
        let updated = self.db.with_conn(|conn| {
            let tx = conn.transaction()?;
            let mut note = fetch_note(&tx, id)?;
            // 仅改收藏标记时不刷新内容编辑时间（提前记录标记，避免后面 move 字段后无法借用）
            let content_touched = input.title.is_some()
                || input.content_md.is_some()
                || input.folder_id.is_some()
                || input.skill_ids.is_some();

            if input.folder_id.is_some() {
                let next_folder = clean_nullable(input.folder_id);
                if let Some(ref fid) = next_folder {
                    let _ = fetch_folder(&tx, fid)?;
                }
                note.folder_id = next_folder;
            }
            if let Some(title) = input.title {
                let trimmed = title.trim();
                if trimmed.is_empty() {
                    return Err(AppError::Validation("笔记标题不能为空".into()));
                }
                note.title = trimmed.to_owned();
            }
            if let Some(content) = input.content_md {
                note.content_md = content;
            }
            if let Some(fav) = input.is_favorite {
                note.is_favorite = fav;
            }
            if content_touched {
                note.updated_at = now_utc_rfc3339();
            }

            tx.execute(
                "UPDATE kb_notes SET folder_id = ?1, title = ?2, content_md = ?3,
                                     is_favorite = ?4, updated_at = ?5
                 WHERE id = ?6",
                params![
                    note.folder_id,
                    note.title,
                    note.content_md,
                    note.is_favorite,
                    note.updated_at,
                    note.id,
                ],
            )?;
            if let Some(skill_ids) = &input.skill_ids {
                replace_note_skills(&tx, id, skill_ids)?;
            }
            let loaded = fetch_note(&tx, id)?;
            index_note_in_tx(&tx, &loaded)?;
            tx.commit()?;
            Ok::<KbNote, AppError>(loaded)
        })?;

        self.events.publish(&DomainEvent::KbNoteUpdated {
            id: updated.id.clone(),
        });
        Ok(updated)
    }

    pub fn delete_note(&self, id: &str) -> AppResult<()> {
        self.db.with_conn(|conn| {
            let tx = conn.transaction()?;
            let _ = fetch_note(&tx, id)?;
            SearchIndexer::delete(&tx, EntityType::Note, id)?;
            tx.execute(
                "DELETE FROM entity_links WHERE
                    (source_type = 'note' AND source_id = ?1)
                    OR (target_type = 'note' AND target_id = ?1)",
                params![id],
            )?;
            // 笔记被专题引用时，下面的级联删除会改变专题成员：同步递增专题版本，
            // 与「手动移除笔记成员」保持一致，否则历史报告的快照版本会失真
            if tx.table_exists(None, "topic_notes")? {
                tx.execute(
                    "UPDATE reading_topics SET revision = revision + 1, updated_at = ?2
                     WHERE id IN (SELECT topic_id FROM topic_notes WHERE note_id = ?1)",
                    params![id, now_utc_rfc3339()],
                )?;
            }
            tx.execute("DELETE FROM kb_notes WHERE id = ?1", params![id])?;
            tx.commit()?;
            Ok::<(), AppError>(())
        })?;
        self.events
            .publish(&DomainEvent::KbNoteDeleted { id: id.to_owned() });
        Ok(())
    }

    // ─────────────────────────── 导入导出 ───────────────────────────

    /// 导入单个 Markdown 文件至指定目录：复制可读取的本地相对路径图片并去重，缺图保留原引用，重名自动改名不覆盖。
    pub fn import_markdown_file(
        &self,
        file_path: &Path,
        target_folder_id: Option<String>,
    ) -> AppResult<KbImportResult> {
        if !file_path.is_file() {
            return Err(AppError::NotFound(format!(
                "文件不存在: {}",
                file_path.display()
            )));
        }
        let root_dir = file_path
            .parent()
            .ok_or_else(|| AppError::Validation("无法定位导入文件所在目录".into()))?;
        let mut result = KbImportResult {
            imported_count: 0,
            created_note_ids: Vec::new(),
            renamed_files: Vec::new(),
            skipped_files: Vec::new(),
            missing_images: Vec::new(),
        };
        self.import_one_file(
            file_path,
            root_dir,
            clean_nullable(target_folder_id),
            &mut result,
        )?;
        Ok(result)
    }

    /// 递归导入目录内的全部 Markdown 文件，保留多级目录层次，不修改任何源文件。
    pub fn import_markdown_dir(
        &self,
        dir_path: &Path,
        target_folder_id: Option<String>,
    ) -> AppResult<KbImportResult> {
        if !dir_path.is_dir() {
            return Err(AppError::NotFound(format!(
                "目录不存在: {}",
                dir_path.display()
            )));
        }
        let root_canonical = dir_path
            .canonicalize()
            .map_err(|err| AppError::Internal(format!("解析目录失败: {err}")))?;
        let mut result = KbImportResult {
            imported_count: 0,
            created_note_ids: Vec::new(),
            renamed_files: Vec::new(),
            skipped_files: Vec::new(),
            missing_images: Vec::new(),
        };
        let parent_id = clean_nullable(target_folder_id);
        let top_name = dir_path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("导入资料");
        let top_folder = self.create_folder(CreateKbFolderInput {
            parent_id,
            name: top_name.to_owned(),
        })?;
        self.import_dir_recursive(dir_path, &root_canonical, &top_folder.id, &mut result)?;
        Ok(result)
    }

    /// 导出单篇笔记为 Markdown（目标已存在时拒绝静默覆盖；含图时复制引用的 `assets/` 子集）。
    pub fn export_note_markdown(
        &self,
        note_id: &str,
        dest_path: &Path,
        include_assets: bool,
    ) -> AppResult<KbExportResult> {
        let note = self.get_note(note_id)?;
        let target_md = if include_assets {
            let safe = sanitize_stem(&note.title);
            dest_path.join(format!("{safe}.md"))
        } else {
            dest_path.to_path_buf()
        };
        if target_md.exists() {
            return Err(AppError::Conflict(format!(
                "目标文件已存在，已取消以避免覆盖: {}",
                target_md.display()
            )));
        }
        if let Some(parent) = target_md.parent() {
            fs::create_dir_all(parent)
                .map_err(|err| AppError::Internal(format!("创建导出目录失败: {err}")))?;
        }
        fs::write(&target_md, note.content_md.as_bytes())
            .map_err(|err| AppError::Internal(format!("写入笔记失败: {err}")))?;

        let copied_assets = if include_assets {
            copy_referenced_assets(&self.assets.assets_dir(), dest_path, &note.content_md)?
        } else {
            0
        };
        Ok(KbExportResult {
            output_path: target_md.display().to_string(),
            exported_count: 1,
            copied_assets,
        })
    }

    /// 导出指定知识库目录（含子目录层次与引用图片）：
    /// 仅读取目标子树笔记、先写同级暂存目录再原子切换（失败零残留），并处理清洗重名与保留名。
    pub fn export_folder_markdown(
        &self,
        folder_id: Option<String>,
        dest_dir: &Path,
    ) -> AppResult<KbExportResult> {
        let folders = self.list_folders()?;
        let root_id = clean_nullable(folder_id);
        let export_root = match root_id.as_deref() {
            Some(fid) => {
                let folder = folders
                    .iter()
                    .find(|f| f.id == fid)
                    .ok_or_else(|| AppError::NotFound(format!("文件夹不存在: {fid}")))?;
                dest_dir.join(sanitize_file_stem(&folder.name, "untitled"))
            }
            None => dest_dir.join("Atlas-知识库"),
        };
        if export_root.exists() {
            return Err(AppError::Conflict(format!(
                "目标导出目录已存在，已中止导出避免覆盖: {}",
                export_root.display()
            )));
        }

        // 仅收集目标子树的文件夹 ID 与对应笔记正文，避免全库扫描加载
        let subtree_ids: Option<Vec<String>> = root_id.as_deref().map(|fid| {
            let mut collected = Vec::new();
            let mut stack = vec![fid.to_owned()];
            while let Some(cur) = stack.pop() {
                collected.push(cur.clone());
                for child in folders
                    .iter()
                    .filter(|f| f.parent_id.as_deref() == Some(cur.as_str()))
                {
                    stack.push(child.id.clone());
                }
            }
            collected
        });
        let target_notes: Vec<(Option<String>, String, String)> = self.db.with_conn(|conn| {
            match subtree_ids {
                None => {
                    let mut stmt =
                        conn.prepare("SELECT folder_id, title, content_md FROM kb_notes")?;
                    let rows = stmt.query_map([], |row| {
                        Ok((
                            row.get::<_, Option<String>>(0)?,
                            row.get::<_, String>(1)?,
                            row.get::<_, String>(2)?,
                        ))
                    })?;
                    Ok::<_, AppError>(rows.collect::<Result<Vec<_>, _>>()?)
                }
                Some(ref ids) => {
                    let placeholders = std::iter::repeat_n("?", ids.len())
                        .collect::<Vec<_>>()
                        .join(", ");
                    let sql = format!(
                        "SELECT folder_id, title, content_md FROM kb_notes WHERE folder_id IN ({placeholders})"
                    );
                    let mut stmt = conn.prepare(&sql)?;
                    let rows = stmt.query_map(params_from_iter(ids.iter()), |row| {
                        Ok((
                            row.get::<_, Option<String>>(0)?,
                            row.get::<_, String>(1)?,
                            row.get::<_, String>(2)?,
                        ))
                    })?;
                    Ok(rows.collect::<Result<Vec<_>, _>>()?)
                }
            }
        })?;

        fs::create_dir_all(dest_dir)
            .map_err(|err| AppError::Internal(format!("创建导出父目录失败: {err}")))?;
        let staging_root = dest_dir.join(format!(".atlas-kb-export-{}", Uuid::new_v4()));
        let write_result = (|| -> AppResult<(u32, u32)> {
            fs::create_dir_all(&staging_root)
                .map_err(|err| AppError::Internal(format!("创建导出暂存目录失败: {err}")))?;
            let mut exported_count: u32 = 0;
            let mut copied_assets: u32 = 0;
            let assets_src = self.assets.assets_dir();

            let mut stack: Vec<(Option<String>, PathBuf)> = vec![(root_id, staging_root.clone())];
            while let Some((current_fid, current_dir)) = stack.pop() {
                fs::create_dir_all(&current_dir)
                    .map_err(|err| AppError::Internal(format!("创建子目录失败: {err}")))?;
                let mut used_names: HashSet<String> = HashSet::new();
                for (_, title, content_md) in target_notes
                    .iter()
                    .filter(|(fid, _, _)| *fid == current_fid)
                {
                    let stem = unique_sanitized_name(
                        &sanitize_file_stem(title, "untitled"),
                        &mut used_names,
                        ".md",
                    );
                    let file_path = current_dir.join(format!("{stem}.md"));
                    fs::write(&file_path, content_md.as_bytes())
                        .map_err(|err| AppError::Internal(format!("写入笔记失败: {err}")))?;
                    copied_assets += copy_referenced_assets(&assets_src, &current_dir, content_md)?;
                    exported_count += 1;
                }
                let mut used_dirs: HashSet<String> = HashSet::new();
                for child in folders.iter().filter(|f| f.parent_id == current_fid) {
                    let dir_name = unique_sanitized_name(
                        &sanitize_file_stem(&child.name, "untitled"),
                        &mut used_dirs,
                        "",
                    );
                    stack.push((Some(child.id.clone()), current_dir.join(dir_name)));
                }
            }
            fs::rename(&staging_root, &export_root)
                .map_err(|err| AppError::Internal(format!("保存导出目录失败: {err}")))?;
            Ok((exported_count, copied_assets))
        })();

        if write_result.is_err() {
            let _ = fs::remove_dir_all(&staging_root);
        }
        let (exported_count, copied_assets) = write_result?;

        Ok(KbExportResult {
            output_path: export_root.display().to_string(),
            exported_count,
            copied_assets,
        })
    }

    fn import_dir_recursive(
        &self,
        dir: &Path,
        root_canonical: &Path,
        folder_id: &str,
        result: &mut KbImportResult,
    ) -> AppResult<()> {
        let mut entries: Vec<_> = fs::read_dir(dir)
            .map_err(|err| AppError::Internal(format!("读取导入目录失败: {err}")))?
            .collect::<Result<Vec<_>, _>>()
            .map_err(|err| AppError::Internal(format!("读取目录项失败: {err}")))?;
        entries.sort_by_key(|e| e.file_name());

        for entry in entries {
            let path = entry.path();
            if path.is_dir() {
                let name = path
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or("未命名目录");
                if name.starts_with('.') || name.eq_ignore_ascii_case("assets") {
                    continue;
                }
                let sub = self.create_folder(CreateKbFolderInput {
                    parent_id: Some(folder_id.to_owned()),
                    name: name.to_owned(),
                })?;
                self.import_dir_recursive(&path, root_canonical, &sub.id, result)?;
            } else if path.is_file() {
                let is_md = path.extension().and_then(|e| e.to_str()).is_some_and(|e| {
                    e.eq_ignore_ascii_case("md") || e.eq_ignore_ascii_case("markdown")
                });
                if !is_md {
                    result.skipped_files.push(path.display().to_string());
                    continue;
                }
                self.import_one_file(&path, root_canonical, Some(folder_id.to_owned()), result)?;
            }
        }
        Ok(())
    }

    fn import_one_file(
        &self,
        file_path: &Path,
        root_dir: &Path,
        folder_id: Option<String>,
        result: &mut KbImportResult,
    ) -> AppResult<()> {
        let raw_md = match fs::read_to_string(file_path) {
            Ok(text) => text,
            Err(_) => {
                result.skipped_files.push(file_path.display().to_string());
                return Ok(());
            }
        };
        let raw_title = file_path
            .file_stem()
            .and_then(|n| n.to_str())
            .unwrap_or("未命名笔记")
            .trim();
        let base_title = if raw_title.is_empty() {
            "未命名笔记"
        } else {
            raw_title
        };
        let final_title = self.disambiguate_title(folder_id.as_deref(), base_title)?;
        if final_title != base_title {
            result
                .renamed_files
                .push(format!("{base_title} → {final_title}"));
        }

        let base_dir = file_path.parent().unwrap_or(root_dir);
        let rewritten_md = rewrite_images_on_import(
            &raw_md,
            base_dir,
            root_dir,
            &self.assets,
            &mut result.missing_images,
        );

        let created = self.create_note(CreateKbNoteInput {
            folder_id,
            title: final_title,
            content_md: rewritten_md,
            skill_ids: Vec::new(),
        })?;
        result.imported_count += 1;
        result.created_note_ids.push(created.id);
        Ok(())
    }

    fn disambiguate_title(&self, folder_id: Option<&str>, base: &str) -> AppResult<String> {
        let existing: HashSet<String> = self.db.with_conn(|conn| {
            let mut titles = HashSet::new();
            let mut stmt = match folder_id {
                Some(_) => conn.prepare("SELECT title FROM kb_notes WHERE folder_id = ?1")?,
                None => conn.prepare("SELECT title FROM kb_notes WHERE folder_id IS NULL")?,
            };
            let collected: Vec<String> = match folder_id {
                Some(fid) => stmt
                    .query_map(params![fid], |r| r.get::<_, String>(0))?
                    .collect::<Result<_, _>>()?,
                None => stmt
                    .query_map([], |r| r.get::<_, String>(0))?
                    .collect::<Result<_, _>>()?,
            };
            titles.extend(collected);
            Ok::<_, AppError>(titles)
        })?;
        if !existing.contains(base) {
            return Ok(base.to_owned());
        }
        let mut idx = 2;
        loop {
            let candidate = format!("{base} ({idx})");
            if !existing.contains(&candidate) {
                return Ok(candidate);
            }
            idx += 1;
        }
    }
}

/// 供 `SearchService::rebuild_index` 复用的全量笔记索引函数（批量拉取技能与别名，消除 2N+1 查询）。
pub(crate) fn index_all_notes(tx: &Transaction<'_>) -> AppResult<u32> {
    let mut skills_by_note: HashMap<String, Vec<String>> = HashMap::new();
    {
        let mut skill_stmt = tx.prepare(
            "SELECT ns.note_id, s.name, s.aliases_json
             FROM kb_note_skills ns
             JOIN skills s ON s.id = ns.skill_id",
        )?;
        let rows = skill_stmt.query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
            ))
        })?;
        for row in rows {
            let (note_id, name, aliases_json) = row?;
            let bucket = skills_by_note.entry(note_id).or_default();
            bucket.push(name);
            bucket.extend(parse_aliases(&aliases_json));
        }
    }

    let mut stmt = tx.prepare(&format!("SELECT {NOTE_COLUMNS} FROM kb_notes"))?;
    let notes = stmt
        .query_map([], row_to_note)?
        .collect::<Result<Vec<_>, _>>()?;
    let mut total = 0;
    for note in &notes {
        let mut parts = Vec::new();
        if !note.content_md.is_empty() {
            parts.push(note.content_md.clone());
        }
        if let Some(extra) = skills_by_note.remove(&note.id) {
            parts.extend(extra);
        }
        let body = parts.join("\n");
        SearchIndexer::insert_fresh(
            tx,
            SearchDoc {
                entity_type: EntityType::Note,
                entity_id: &note.id,
                project_id: None,
                title: &note.title,
                updated_at: &note.updated_at,
                body: &body,
            },
        )?;
        total += 1;
    }
    Ok(total)
}

/// 按 ID 在当前事务内重新索引单篇笔记（供技能删除与 `LinkService` 复用）。
pub(crate) fn reindex_note_by_id(tx: &Transaction<'_>, note_id: &str) -> AppResult<()> {
    let mut stmt = tx.prepare(&format!(
        "SELECT {NOTE_COLUMNS} FROM kb_notes WHERE id = ?1"
    ))?;
    if let Some(note) = stmt.query_map(params![note_id], row_to_note)?.next() {
        index_note_in_tx(tx, &note?)?;
    }
    Ok(())
}

/// 当技能名称或别名更新/合并时，在同一事务内重建所有关联笔记的 FTS 文档（保证 `pg 连接池` 始终一致）。
pub(crate) fn reindex_notes_for_skill(tx: &Transaction<'_>, skill_id: &str) -> AppResult<()> {
    let mut stmt = tx.prepare(
        "SELECT n.id, n.folder_id, n.title, n.content_md, n.is_favorite,
                n.last_accessed_at, n.created_at, n.updated_at
         FROM kb_notes n
         JOIN kb_note_skills ns ON ns.note_id = n.id
         WHERE ns.skill_id = ?1",
    )?;
    let notes = stmt
        .query_map(params![skill_id], row_to_note)?
        .collect::<Result<Vec<_>, _>>()?;
    for note in &notes {
        index_note_in_tx(tx, note)?;
    }
    Ok(())
}

/// 把笔记正文及所有绑定技术栈的名称 + 别名一起写入 `search_fts`。
pub(crate) fn index_note_in_tx(tx: &Transaction<'_>, note: &KbNote) -> AppResult<()> {
    let mut skill_stmt = tx.prepare(
        "SELECT s.name, s.aliases_json
         FROM kb_note_skills ns
         JOIN skills s ON s.id = ns.skill_id
         WHERE ns.note_id = ?1",
    )?;
    let mut parts = Vec::new();
    if !note.content_md.is_empty() {
        parts.push(note.content_md.clone());
    }
    let rows = skill_stmt.query_map(params![&note.id], |row| {
        Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
    })?;
    for row in rows {
        let (name, aliases_json) = row?;
        parts.push(name);
        parts.extend(parse_aliases(&aliases_json));
    }
    let body = parts.join("\n");
    SearchIndexer::upsert(
        tx,
        SearchDoc {
            entity_type: EntityType::Note,
            entity_id: &note.id,
            project_id: None,
            title: &note.title,
            updated_at: &note.updated_at,
            body: &body,
        },
    )
}

/// 计算所有目录的 `"父 / 子"` 展示路径映射（供列表、搜索与技术词典反查复用）。
pub(crate) fn build_folder_path_map(conn: &Connection) -> AppResult<HashMap<String, String>> {
    let mut stmt = conn.prepare("SELECT id, parent_id, name FROM kb_folders")?;
    let mut meta: HashMap<String, (Option<String>, String)> = HashMap::new();
    let rows = stmt.query_map([], |row| {
        Ok((
            row.get::<_, String>(0)?,
            (row.get::<_, Option<String>>(1)?, row.get::<_, String>(2)?),
        ))
    })?;
    for row in rows {
        let (id, pair) = row?;
        meta.insert(id, pair);
    }
    let mut out = HashMap::new();
    for id in meta.keys() {
        let mut chain = Vec::new();
        let mut cursor = Some(id.as_str());
        let mut visited = HashSet::new();
        while let Some(cid) = cursor {
            if !visited.insert(cid) {
                break;
            }
            if let Some((parent, name)) = meta.get(cid) {
                chain.push(name.as_str());
                cursor = parent.as_deref();
            } else {
                break;
            }
        }
        chain.reverse();
        out.insert(id.clone(), chain.join(" / "));
    }
    Ok(out)
}

fn fetch_folder(conn: &Connection, id: &str) -> AppResult<KbFolder> {
    conn.query_row(
        &format!("SELECT {FOLDER_COLUMNS} FROM kb_folders WHERE id = ?1"),
        params![id],
        row_to_folder,
    )
    .optional()?
    .ok_or_else(|| AppError::NotFound(format!("文件夹不存在: {id}")))
}

fn is_descendant(conn: &Connection, ancestor_id: &str, candidate_id: &str) -> AppResult<bool> {
    let mut cursor = Some(candidate_id.to_owned());
    let mut visited = HashSet::new();
    while let Some(cid) = cursor {
        if !visited.insert(cid.clone()) {
            break;
        }
        if cid == ancestor_id {
            return Ok(true);
        }
        cursor = conn
            .query_row(
                "SELECT parent_id FROM kb_folders WHERE id = ?1",
                params![cid],
                |row| row.get::<_, Option<String>>(0),
            )
            .optional()?
            .flatten();
    }
    Ok(false)
}

fn fetch_note(conn: &Connection, id: &str) -> AppResult<KbNote> {
    let mut note = conn
        .query_row(
            &format!("SELECT {NOTE_COLUMNS} FROM kb_notes WHERE id = ?1"),
            params![id],
            row_to_note,
        )
        .optional()?
        .ok_or_else(|| AppError::NotFound(format!("笔记不存在: {id}")))?;
    let paths = build_folder_path_map(conn)?;
    note.folder_path = note
        .folder_id
        .as_deref()
        .and_then(|fid| paths.get(fid))
        .cloned()
        .unwrap_or_else(|| "根目录".to_owned());
    note.skills = fetch_single_note_skills(conn, id)?;
    Ok(note)
}

fn fetch_single_note_skills(conn: &Connection, note_id: &str) -> AppResult<Vec<PitfallSkillRef>> {
    let mut stmt = conn.prepare(
        "SELECT s.id, s.name, s.color
         FROM kb_note_skills ns
         JOIN skills s ON s.id = ns.skill_id
         WHERE ns.note_id = ?1
         ORDER BY s.name ASC",
    )?;
    let rows = stmt.query_map(params![note_id], |row| {
        Ok(PitfallSkillRef {
            skill_id: row.get("id")?,
            name: row.get("name")?,
            color: row.get("color")?,
        })
    })?;
    Ok(rows.collect::<Result<Vec<_>, _>>()?)
}

fn fetch_all_note_skills(conn: &Connection) -> AppResult<HashMap<String, Vec<PitfallSkillRef>>> {
    let mut stmt = conn.prepare(
        "SELECT ns.note_id, s.id, s.name, s.color
         FROM kb_note_skills ns
         JOIN skills s ON s.id = ns.skill_id
         ORDER BY s.name ASC",
    )?;
    let mut map: HashMap<String, Vec<PitfallSkillRef>> = HashMap::new();
    let rows = stmt.query_map([], |row| {
        Ok((
            row.get::<_, String>("note_id")?,
            PitfallSkillRef {
                skill_id: row.get("id")?,
                name: row.get("name")?,
                color: row.get("color")?,
            },
        ))
    })?;
    for row in rows {
        let (nid, sref) = row?;
        map.entry(nid).or_default().push(sref);
    }
    Ok(map)
}

fn replace_note_skills(tx: &Transaction<'_>, note_id: &str, skill_ids: &[String]) -> AppResult<()> {
    tx.execute(
        "DELETE FROM kb_note_skills WHERE note_id = ?1",
        params![note_id],
    )?;
    let mut seen = HashSet::new();
    for raw in skill_ids {
        let sid = raw.trim();
        if sid.is_empty() || !seen.insert(sid) {
            continue;
        }
        let exists: i64 = tx.query_row(
            "SELECT count(*) FROM skills WHERE id = ?1",
            params![sid],
            |row| row.get(0),
        )?;
        if exists == 0 {
            return Err(AppError::Validation(format!(
                "关联的技能已不存在（{sid}），请刷新标签后重试"
            )));
        }
        tx.execute(
            "INSERT INTO kb_note_skills (note_id, skill_id) VALUES (?1, ?2)",
            params![note_id, sid],
        )?;
    }
    Ok(())
}

fn row_to_folder(row: &Row<'_>) -> rusqlite::Result<KbFolder> {
    Ok(KbFolder {
        id: row.get("id")?,
        parent_id: row.get("parent_id")?,
        name: row.get("name")?,
        sort_order: row.get("sort_order")?,
        created_at: row.get("created_at")?,
        updated_at: row.get("updated_at")?,
    })
}

fn row_to_note(row: &Row<'_>) -> rusqlite::Result<KbNote> {
    Ok(KbNote {
        id: row.get("id")?,
        folder_id: row.get("folder_id")?,
        folder_path: String::new(),
        title: row.get("title")?,
        content_md: row.get("content_md")?,
        is_favorite: row.get("is_favorite")?,
        last_accessed_at: row.get("last_accessed_at")?,
        skills: Vec::new(),
        created_at: row.get("created_at")?,
        updated_at: row.get("updated_at")?,
    })
}

fn copy_referenced_assets(src_dir: &Path, dest_dir: &Path, md: &str) -> AppResult<u32> {
    let refs = extract_asset_refs(md);
    if refs.is_empty() {
        return Ok(0);
    }
    let out_assets = dest_dir.join(ASSET_DIR_NAME);
    let mut copied = 0;
    for rel in refs {
        if let Some(name) = rel.strip_prefix("assets/")
            && is_safe_single_segment(name)
        {
            let src = src_dir.join(name);
            if src.is_file() {
                fs::create_dir_all(&out_assets)
                    .map_err(|err| AppError::Internal(format!("创建图片导出目录失败: {err}")))?;
                let target = out_assets.join(name);
                if !target.exists() {
                    fs::copy(&src, &target)
                        .map_err(|err| AppError::Internal(format!("复制图片失败: {err}")))?;
                    copied += 1;
                }
            }
        }
    }
    Ok(copied)
}

/// 解析 `![alt](target)` 中的相对本地图片路径，复制入 `$APPDATA/assets/` 并改写引用；缺失图片保留原文并上报。
fn rewrite_images_on_import(
    md: &str,
    base_dir: &Path,
    root_dir: &Path,
    assets: &AssetService,
    missing: &mut Vec<String>,
) -> String {
    let root_canon = root_dir.canonicalize().ok();
    let mut out = String::with_capacity(md.len());
    let mut cursor = 0;
    while let Some(rel_start) = md[cursor..].find("![") {
        let abs_start = cursor + rel_start;
        out.push_str(&md[cursor..abs_start]);
        let Some(alt_end_rel) = md[abs_start + 2..].find("](") else {
            out.push_str(&md[abs_start..]);
            return out;
        };
        let url_start = abs_start + 2 + alt_end_rel + 2;
        let Some(url_end_rel) = md[url_start..].find(')') else {
            out.push_str(&md[abs_start..]);
            return out;
        };
        let url_end = url_start + url_end_rel;
        let raw_inner = md[url_start..url_end].trim();
        let target_raw = raw_inner
            .split_whitespace()
            .next()
            .unwrap_or("")
            .trim_matches(|c| c == '<' || c == '>');
        let suffix = &raw_inner[raw_inner
            .find(target_raw)
            .map(|p| p + target_raw.len())
            .unwrap_or(raw_inner.len())..];

        let should_skip = target_raw.is_empty()
            || target_raw.starts_with("http://")
            || target_raw.starts_with("https://")
            || target_raw.starts_with("data:")
            || target_raw.starts_with("asset:")
            || target_raw.starts_with('#');

        if should_skip {
            out.push_str(&md[abs_start..=url_end]);
            cursor = url_end + 1;
            continue;
        }

        // 若是导出目录中既有的 assets/<hash>.<ext> 引用：优先从导入目录复制，若目标库已存在则沿用，否则记录缺失
        let is_atlas_ref = !extract_asset_refs(target_raw).is_empty();

        let resolved = base_dir.join(target_raw);
        let safe_path = resolved.canonicalize().ok().filter(|canon| {
            canon.is_file()
                && root_canon
                    .as_ref()
                    .is_some_and(|root| canon.starts_with(root))
        });
        match safe_path.and_then(|p| fs::read(&p).ok().map(|bytes| (p, bytes))) {
            Some((path, bytes)) => {
                let ext_hint = path.extension().and_then(|e| e.to_str());
                match assets.save_image(&bytes, ext_hint) {
                    Ok(rel) => {
                        out.push_str(&md[abs_start..url_start]);
                        out.push_str(&rel);
                        out.push_str(suffix);
                        out.push(')');
                    }
                    Err(_) => {
                        missing.push(target_raw.to_owned());
                        out.push_str(&md[abs_start..=url_end]);
                    }
                }
            }
            None => {
                let already_present = is_atlas_ref
                    && target_raw
                        .strip_prefix("assets/")
                        .is_some_and(|name| assets.assets_dir().join(name).is_file());
                if !already_present {
                    missing.push(target_raw.to_owned());
                }
                out.push_str(&md[abs_start..=url_end]);
            }
        }
        cursor = url_end + 1;
    }
    out.push_str(&md[cursor..]);
    out
}

fn unique_sanitized_name(base: &str, used: &mut HashSet<String>, suffix: &str) -> String {
    let key = format!("{base}{suffix}").to_lowercase();
    if used.insert(key) {
        return base.to_owned();
    }
    let mut idx = 2usize;
    loop {
        let candidate = format!("{base} ({idx})");
        if used.insert(format!("{candidate}{suffix}").to_lowercase()) {
            return candidate;
        }
        idx += 1;
    }
}

fn sanitize_stem(name: &str) -> String {
    sanitize_file_stem(name, "untitled")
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

    use super::KbService;
    use crate::db::DbHandle;
    use crate::domain::{
        error::AppError,
        event::EventBus,
        kb::{
            CreateKbFolderInput, CreateKbNoteInput, KbNoteFilter, KbNoteSort, UpdateKbFolderInput,
            UpdateKbNoteInput,
        },
        skill::CreateSkillInput,
    };
    use crate::services::{search_service::SearchService, skill_service::SkillService};

    const PNG_BYTES: &[u8] = &[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A, 1, 2, 3, 4];

    #[test]
    fn folders_notes_access_time_skill_alias_search_and_md_import_export() {
        let root: PathBuf = std::env::temp_dir().join(format!("atlas-kb-{}", uuid::Uuid::new_v4()));
        let db = DbHandle::open(&root.join("data")).expect("open db");
        let events = EventBus::new();
        let kb = KbService::new(db.clone(), events.clone());
        let skills = SkillService::new(db.clone(), events);
        let search = SearchService::new(db.clone());

        let f1 = kb
            .create_folder(CreateKbFolderInput {
                parent_id: None,
                name: "后端".into(),
            })
            .expect("f1");
        let f2 = kb
            .create_folder(CreateKbFolderInput {
                parent_id: Some(f1.id.clone()),
                name: "数据库".into(),
            })
            .expect("f2");

        // 禁止移入自身或子目录
        assert!(matches!(
            kb.update_folder(
                &f1.id,
                UpdateKbFolderInput {
                    parent_id: Some(f1.id.clone()),
                    ..Default::default()
                },
            ),
            Err(AppError::Validation(_))
        ));
        assert!(matches!(
            kb.update_folder(
                &f1.id,
                UpdateKbFolderInput {
                    parent_id: Some(f2.id.clone()),
                    ..Default::default()
                },
            ),
            Err(AppError::Validation(_))
        ));
        // 非空目录拒绝删除
        assert!(matches!(
            kb.delete_folder(&f1.id),
            Err(AppError::Conflict(_))
        ));

        let pg = skills
            .create(CreateSkillInput {
                name: "PostgreSQL".into(),
                aliases: vec!["pg".into()],
                ..Default::default()
            })
            .expect("pg");
        let note = kb
            .create_note(CreateKbNoteInput {
                folder_id: Some(f2.id.clone()),
                title: "事务隔离".into(),
                content_md: "使用连接池控制并发上限".into(),
                skill_ids: vec![pg.id.clone()],
            })
            .expect("note");
        assert_eq!(note.folder_path, "后端 / 数据库");

        // 访问不改变编辑时间
        let before_updated = note.updated_at.clone();
        kb.mark_note_accessed(&note.id).expect("access");
        let accessed = kb.get_note(&note.id).expect("get");
        assert!(accessed.last_accessed_at.is_some());
        assert_eq!(accessed.updated_at, before_updated);
        assert_eq!(
            kb.list_notes(KbNoteFilter {
                sort: Some(KbNoteSort::AccessedDesc),
                ..Default::default()
            })
            .expect("recent")
            .len(),
            1
        );

        // C3.2: 仅通过标签关联 PostgreSQL、正文含“连接池”，支持 `pg 连接池` 命中
        assert_eq!(search.search("pg 连接池", None).expect("combo").len(), 1);
        search.rebuild_index().expect("rebuild");
        assert_eq!(
            search
                .search("pg 连接池", None)
                .expect("combo rebuilt")
                .len(),
            1
        );

        // 收藏不影响编辑时间，取消收藏后仍保留笔记
        let fav = kb
            .update_note(
                &note.id,
                UpdateKbNoteInput {
                    is_favorite: Some(true),
                    ..Default::default()
                },
            )
            .expect("fav");
        assert!(fav.is_favorite);
        assert_eq!(fav.updated_at, before_updated);

        // Markdown 导入（含图片复制、缺图保留、重名自动改名）
        let src_dir = root.join("src_md");
        fs::create_dir_all(src_dir.join("img")).expect("img dir");
        fs::write(src_dir.join("img/pic.png"), PNG_BYTES).expect("png");
        fs::write(
            src_dir.join("事务隔离.md"),
            "本地图 ![ok](img/pic.png) 缺图 ![miss](img/gone.png)",
        )
        .expect("md");
        let imp = kb
            .import_markdown_file(&src_dir.join("事务隔离.md"), Some(f2.id.clone()))
            .expect("import");
        assert_eq!(imp.imported_count, 1);
        assert_eq!(imp.renamed_files.len(), 1);
        assert_eq!(imp.missing_images, vec!["img/gone.png"]);
        let imported_note = kb.get_note(&imp.created_note_ids[0]).expect("imported");
        assert!(imported_note.content_md.contains("assets/"));
        assert!(imported_note.content_md.contains("img/gone.png"));

        // 导出目录（含图片）且拒绝静默覆盖
        let out_dir = root.join("exported");
        let exp = kb
            .export_folder_markdown(Some(f1.id.clone()), &out_dir)
            .expect("export");
        assert_eq!(exp.exported_count, 2);
        assert_eq!(exp.copied_assets, 1);
        assert!(matches!(
            kb.export_folder_markdown(Some(f1.id.clone()), &out_dir),
            Err(AppError::Conflict(_))
        ));

        // 清洗后同名笔记（"a/b" 与 "a:b"）自动消歧，且重新导入导出目录能保留/复制 assets/ 图片
        let collision_dir = kb
            .create_folder(CreateKbFolderInput {
                parent_id: None,
                name: "CON".into(),
            })
            .expect("reserved dir");
        kb.create_note(CreateKbNoteInput {
            folder_id: Some(collision_dir.id.clone()),
            title: "a/b".into(),
            content_md: "first".into(),
            skill_ids: vec![],
        })
        .expect("n1");
        kb.create_note(CreateKbNoteInput {
            folder_id: Some(collision_dir.id.clone()),
            title: "a:b".into(),
            content_md: "second".into(),
            skill_ids: vec![],
        })
        .expect("n2");
        let col_out = root.join("exported_col");
        let col_exp = kb
            .export_folder_markdown(Some(collision_dir.id), &col_out)
            .expect("export collision");
        assert_eq!(col_exp.exported_count, 2);
        assert!(col_out.join("_CON").join("a-b.md").is_file());
        assert!(col_out.join("_CON").join("a-b (2).md").is_file());

        // 技能证据包含关联笔记
        let ev = skills.get_evidence(&pg.id).expect("evidence");
        assert_eq!(ev.notes.len(), 1);
        assert_eq!(ev.notes[0].folder_path, "后端 / 数据库");

        drop((search, skills, kb, db));
        fs::remove_dir_all(&root).expect("clean up");
    }
}
