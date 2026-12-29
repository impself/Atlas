//! 导出与归档服务：单项目 MD（含图片子集）、全量 `.zip` 归档导入导出、可读全量 JSON 导出。

use std::{
    fs::{self, File},
    io::Read,
    path::{Component, Path, PathBuf},
    time::Duration,
};

use rusqlite::{Connection, backup::Backup};
use serde::Serialize;
use zip::{CompressionMethod, ZipArchive, ZipWriter, write::SimpleFileOptions};

use crate::db::{DB_FILE_NAME, DbHandle};
use crate::domain::{
    error::{AppError, AppResult},
    interview::InterviewQuestionFilter,
    pitfall::PitfallFilter,
    sanitize_file_stem,
};
use crate::exporter::markdown::{
    ExportMode, ProjectExportBundle, RenderedMarkdown, render_project_markdown,
};
use crate::services::{
    asset_service::{ASSET_DIR_NAME, is_allowed_image_ext, is_safe_single_segment},
    decision_service::DecisionService,
    harvest_service::HarvestService,
    interview_service::InterviewService,
    link_service::LinkService,
    pitfall_service::PitfallService,
    project_service::ProjectService,
};

const MAX_ZIP_TOTAL_BYTES: u64 = 512 * 1024 * 1024;
const MAX_ZIP_DB_BYTES: u64 = 256 * 1024 * 1024;
const MAX_ZIP_ASSET_BYTES: u64 = 25 * 1024 * 1024;

/// 归档导入结果。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
pub struct ImportZipResult {
    pub restored_assets: u32,
    pub warnings: Vec<String>,
}

/// 项目导出结果。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
pub struct ExportProjectResult {
    pub output_path: String,
    pub copied_assets: u32,
}

pub struct ExportService {
    db: DbHandle,
    projects: std::sync::Arc<ProjectService>,
    pitfalls: std::sync::Arc<PitfallService>,
    decisions: std::sync::Arc<DecisionService>,
    harvests: std::sync::Arc<HarvestService>,
    interviews: std::sync::Arc<InterviewService>,
    links: std::sync::Arc<LinkService>,
}

impl ExportService {
    pub fn new(
        db: DbHandle,
        projects: std::sync::Arc<ProjectService>,
        pitfalls: std::sync::Arc<PitfallService>,
        decisions: std::sync::Arc<DecisionService>,
        harvests: std::sync::Arc<HarvestService>,
        interviews: std::sync::Arc<InterviewService>,
        links: std::sync::Arc<LinkService>,
    ) -> Self {
        Self {
            db,
            projects,
            pitfalls,
            decisions,
            harvests,
            interviews,
            links,
        }
    }

    pub fn preview_project_markdown(
        &self,
        project_id: &str,
        mode: ExportMode,
    ) -> AppResult<RenderedMarkdown> {
        let bundle = self.load_bundle(project_id)?;
        Ok(render_project_markdown(&bundle, mode))
    }

    /// 导出项目 Markdown：单文件模式直接写入 `dest_path`；含图片模式在 `dest_path` 目录下写入
    /// `<安全项目名>.md` 与引用的 `assets/<hash>.<ext>` 子集。
    pub fn export_project_markdown(
        &self,
        project_id: &str,
        mode: ExportMode,
        dest_path: &Path,
        include_assets: bool,
    ) -> AppResult<ExportProjectResult> {
        let bundle = self.load_bundle(project_id)?;
        let rendered = render_project_markdown(&bundle, mode);

        if !include_assets {
            if let Some(parent) = dest_path.parent() {
                fs::create_dir_all(parent)
                    .map_err(|err| AppError::Internal(format!("创建导出目录失败: {err}")))?;
            }
            fs::write(dest_path, rendered.markdown.as_bytes())
                .map_err(|err| AppError::Internal(format!("写入 Markdown 文件失败: {err}")))?;
            return Ok(ExportProjectResult {
                output_path: dest_path.display().to_string(),
                copied_assets: 0,
            });
        }

        let dir_name = sanitize_file_stem(&bundle.project.name, "atlas-project");
        let export_dir = dest_path.join(&dir_name);
        fs::create_dir_all(&export_dir)
            .map_err(|err| AppError::Internal(format!("创建导出目录失败: {err}")))?;
        let suffix = match mode {
            ExportMode::Archive => "archive",
            ExportMode::ResumeStar => "resume-star",
            ExportMode::Interview => "interview",
        };
        let md_path = export_dir.join(format!("{dir_name}-{suffix}.md"));
        fs::write(&md_path, rendered.markdown.as_bytes())
            .map_err(|err| AppError::Internal(format!("写入 Markdown 文件失败: {err}")))?;

        let source_assets = self.db.data_dir().join(ASSET_DIR_NAME);
        let mut copied_assets: u32 = 0;
        if !rendered.asset_refs.is_empty() {
            let dest_assets = export_dir.join(ASSET_DIR_NAME);
            fs::create_dir_all(&dest_assets)
                .map_err(|err| AppError::Internal(format!("创建图片导出目录失败: {err}")))?;
            for rel in &rendered.asset_refs {
                if let Some(file_name) = rel.strip_prefix("assets/")
                    && is_safe_single_segment(file_name)
                {
                    let src = source_assets.join(file_name);
                    if src.is_file() {
                        fs::copy(&src, dest_assets.join(file_name)).map_err(|err| {
                            AppError::Internal(format!("复制引用图片失败: {err}"))
                        })?;
                        copied_assets += 1;
                    }
                }
            }
        }

        Ok(ExportProjectResult {
            output_path: md_path.display().to_string(),
            copied_assets,
        })
    }

    /// 导出包含一致性 `atlas.db` 快照与全部 `assets/` 的 `.zip` 归档包。
    pub fn export_full_zip(&self, dest_zip: &Path) -> AppResult<String> {
        if let Some(parent) = dest_zip.parent() {
            fs::create_dir_all(parent)
                .map_err(|err| AppError::Internal(format!("创建归档目录失败: {err}")))?;
        }
        let temp_dir = TempDirGuard::new("atlas-zip-out")?;
        let snap_path = temp_dir.path().join(DB_FILE_NAME);
        let mut staging_name = dest_zip.as_os_str().to_os_string();
        staging_name.push(".tmp");
        let staging_zip = PathBuf::from(staging_name);

        let result = (|| -> AppResult<()> {
            // 通过 SQLite Online Backup API 生成一致性快照，避免 WAL 脏页
            self.db.with_conn(|source| {
                let mut destination = Connection::open(&snap_path)?;
                let backup = Backup::new(source, &mut destination)?;
                backup.run_to_completion(256, Duration::from_millis(5), None)?;
                Ok::<(), AppError>(())
            })?;

            let file = File::create(&staging_zip)
                .map_err(|err| AppError::Internal(format!("创建归档文件失败: {err}")))?;
            let mut zip = ZipWriter::new(file);
            let options =
                SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);

            write_file_to_zip(&mut zip, DB_FILE_NAME, &snap_path, options)?;

            let assets_dir = self.db.data_dir().join(ASSET_DIR_NAME);
            if assets_dir.is_dir() {
                for entry in fs::read_dir(&assets_dir)
                    .map_err(|err| AppError::Internal(format!("读取图片目录失败: {err}")))?
                {
                    let entry = entry
                        .map_err(|err| AppError::Internal(format!("读取图片项失败: {err}")))?;
                    let path = entry.path();
                    if !path.is_file() {
                        continue;
                    }
                    let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
                        continue;
                    };
                    if name.ends_with(".tmp") || !is_safe_single_segment(name) {
                        continue;
                    }
                    let entry_name = format!("{ASSET_DIR_NAME}/{name}");
                    write_file_to_zip(&mut zip, &entry_name, &path, options)?;
                }
            }
            zip.finish()
                .map_err(|err| AppError::Internal(format!("写入归档尾失败: {err}")))?;
            fs::rename(&staging_zip, dest_zip)
                .map_err(|err| AppError::Internal(format!("保存归档文件失败: {err}")))?;
            Ok(())
        })();

        if result.is_err() {
            let _ = fs::remove_file(&staging_zip);
        }
        result?;
        Ok(dest_zip.display().to_string())
    }

    /// 安全导入 `.zip` 全量归档包（严格防 zip-slip、校验 SQLite 完整性与核心表、排空连接池后原子替换）。
    pub fn import_full_zip(&self, zip_path: &Path) -> AppResult<ImportZipResult> {
        if !zip_path.is_file() {
            return Err(AppError::NotFound(format!(
                "归档文件不存在: {}",
                zip_path.display()
            )));
        }
        let _temp_dir = TempDirGuard::new("atlas-zip-in")?;
        let staged_assets = _temp_dir.path().join(ASSET_DIR_NAME);
        let staged_db = _temp_dir.path().join(DB_FILE_NAME);
        fs::create_dir_all(&staged_assets)
            .map_err(|err| AppError::Internal(format!("创建解压目录失败: {err}")))?;

        let file = File::open(zip_path)
            .map_err(|err| AppError::Internal(format!("打开归档文件失败: {err}")))?;
        let mut archive = ZipArchive::new(file)
            .map_err(|err| AppError::Validation(format!("无效的 zip 归档文件: {err}")))?;

        let mut total_bytes: u64 = 0;
        let mut has_db = false;
        let mut asset_count: u32 = 0;

        for idx in 0..archive.len() {
            let mut entry = archive
                .by_index(idx)
                .map_err(|err| AppError::Validation(format!("读取归档条目失败: {err}")))?;
            if entry.is_dir() {
                continue;
            }
            let raw_name = entry
                .name()
                .map_err(|err| AppError::Validation(format!("读取归档文件名失败: {err}")))?
                .replace('\\', "/");
            validate_zip_entry_path(&raw_name)?;

            let (dest_path, max_size) = if raw_name == DB_FILE_NAME {
                has_db = true;
                (staged_db.clone(), MAX_ZIP_DB_BYTES)
            } else if let Some(file_name) = raw_name.strip_prefix("assets/") {
                asset_count += 1;
                (staged_assets.join(file_name), MAX_ZIP_ASSET_BYTES)
            } else {
                return Err(AppError::Validation(format!(
                    "归档包含未授权路径: {raw_name}"
                )));
            };

            let written = copy_limited(&mut entry, &dest_path, max_size)?;
            total_bytes = total_bytes.saturating_add(written);
            if total_bytes > MAX_ZIP_TOTAL_BYTES {
                return Err(AppError::Validation("归档解压体积超过 512 MB 上限".into()));
            }
        }

        if !has_db {
            return Err(AppError::Validation("归档中缺少 atlas.db".into()));
        }
        crate::db::backup::verify_atlas_db_file(&staged_db)
            .map_err(|err| AppError::Validation(format!("归档数据库校验未通过: {err}")))?;

        let data_dir = self.db.data_dir().to_path_buf();
        let mut preserved_assets_note: Option<String> = None;
        let mut warnings = self.db.replace_with(|backups, live_db| {
            // 先在同盘暂存新图片，若拷贝失败直接退出而不触碰主库与现有图片
            let staged_dir = stage_assets_dir(&data_dir, &staged_assets)
                .map_err(|err| crate::db::DbError::Io(std::io::Error::other(err.to_string())))?;

            // 恢复前的保护快照单独保存，保留迁移前快照配额；也作为双阶段切换失败的回滚源
            let rollback_db = if live_db.is_file() {
                Some(backups.manual(live_db)?)
            } else {
                None
            };

            if let Err(err) = backups.restore(&staged_db, live_db) {
                let _ = fs::remove_dir_all(&staged_dir);
                return Err(err);
            }

            // 换图失败时回滚数据库，保证库与图片始终处于同一状态
            match swap_staged_assets(&data_dir, &staged_dir) {
                Ok(Some(backup_path)) => {
                    let name = backup_path
                        .file_name()
                        .and_then(|n| n.to_str())
                        .unwrap_or("assets-before-import");
                    preserved_assets_note =
                        Some(format!("原图片目录已保留至 backups/{name}（未自动删除）"));
                    Ok(())
                }
                Ok(None) => Ok(()),
                Err(err) => {
                    if let Some(prev) = rollback_db.as_deref() {
                        let _ = backups.restore(prev, live_db);
                    }
                    Err(crate::db::DbError::Io(std::io::Error::other(
                        err.to_string(),
                    )))
                }
            }
        })?;
        if let Some(note) = preserved_assets_note {
            warnings.push(note);
        }

        Ok(ImportZipResult {
            restored_assets: asset_count,
            warnings,
        })
    }

    /// 导出可读的全量 JSON 归档（覆盖全部核心业务表）。
    pub fn export_full_json(&self, dest_path: &Path) -> AppResult<String> {
        let json = self.db.with_conn(|conn| {
            let dump = serde_json::json!({
                "format": "atlas-json-v1",
                "exported_at": crate::domain::now_utc_rfc3339(),
                "projects": query_table_json(conn, "projects")?,
                "skills": query_table_json(conn, "skills")?,
                "project_skills": query_table_json(conn, "project_skills")?,
                "pitfalls": query_table_json(conn, "pitfalls")?,
                "pitfall_skills": query_table_json(conn, "pitfall_skills")?,
                "decisions": query_table_json(conn, "decisions")?,
                "harvests": query_table_json(conn, "harvests")?,
                "interview_questions": query_table_json(conn, "interview_questions")?,
                "kb_folders": query_table_json(conn, "kb_folders")?,
                "kb_notes": query_table_json(conn, "kb_notes")?,
                "kb_note_skills": query_table_json(conn, "kb_note_skills")?,
                "prompt_categories": query_table_json(conn, "prompt_categories")?,
                "prompts": query_table_json(conn, "prompts")?,
                "entity_links": query_table_json(conn, "entity_links")?,
                "articles": query_table_json(conn, "articles")?,
                "article_blocks": query_table_json(conn, "article_blocks")?,
                "article_images": query_table_json(conn, "article_images")?,
                "article_reading_states": query_table_json(conn, "article_reading_states")?,
                "reading_preferences": query_table_json(conn, "reading_preferences")?,
                "reading_feedback": query_table_json(conn, "reading_feedback")?,
                "article_analyses": query_table_json(conn, "article_analyses")?,
                "article_classifications": query_table_json(conn, "article_classifications")?,
                "article_tags": query_table_json(conn, "article_tags")?,
                "tag_aliases": query_table_json(conn, "tag_aliases")?,
                "tag_relations": query_table_json(conn, "tag_relations")?,
                "tag_merge_suggestions": query_table_json(conn, "tag_merge_suggestions")?,
                "article_chat_turns": query_table_json(conn, "article_chat_turns")?,
                "article_chat_memories": query_table_json(conn, "article_chat_memories")?,
                "research_reports": query_table_json(conn, "research_reports")?,
                "practice_runs": query_table_json(conn, "practice_runs")?,
                "reading_topics": query_table_json(conn, "reading_topics")?,
                "topic_articles": query_table_json(conn, "topic_articles")?,
                "topic_notes": query_table_json(conn, "topic_notes")?,
                "topic_reports": query_table_json(conn, "topic_reports")?,
                "reader_insights": query_table_json(conn, "reader_insights")?,
                "insightlens_id_map": query_table_json(conn, "insightlens_id_map")?,
                "project_resume_variants": query_table_json(conn, "project_resume_variants")?,
            });
            serde_json::to_string_pretty(&dump)
                .map_err(|err| AppError::Internal(format!("序列化 JSON 失败: {err}")))
        })?;
        if let Some(parent) = dest_path.parent() {
            fs::create_dir_all(parent)
                .map_err(|err| AppError::Internal(format!("创建导出目录失败: {err}")))?;
        }
        fs::write(dest_path, json.as_bytes())
            .map_err(|err| AppError::Internal(format!("写入 JSON 文件失败: {err}")))?;
        Ok(dest_path.display().to_string())
    }

    fn load_bundle(&self, project_id: &str) -> AppResult<ProjectExportBundle> {
        let card = self.projects.get(project_id)?;
        let pitfalls = self.pitfalls.list(PitfallFilter {
            project_id: Some(project_id.to_owned()),
            ..Default::default()
        })?;
        let decisions = self.decisions.list_for_project(project_id)?;
        let harvests = self.harvests.list_for_project(project_id, None)?;
        let questions = self.interviews.list(InterviewQuestionFilter {
            project_id: project_id.to_owned(),
            ..Default::default()
        })?;
        let linked_notes = self.links.list_project_linked_notes_dedup(project_id)?;
        Ok(ProjectExportBundle {
            project: card.project,
            skills: card.skills,
            pitfalls,
            decisions,
            harvests,
            questions,
            linked_notes,
        })
    }
}

fn validate_zip_entry_path(raw: &str) -> AppResult<()> {
    if raw.is_empty() || raw.starts_with('/') || raw.contains(':') || raw.contains('\0') {
        return Err(AppError::Validation(format!("非法归档路径: {raw}")));
    }
    let path = Path::new(raw);
    for component in path.components() {
        if !matches!(component, Component::Normal(_)) {
            return Err(AppError::Validation(format!("检测到非法路径跳转: {raw}")));
        }
    }
    if raw == DB_FILE_NAME {
        return Ok(());
    }
    if let Some(name) = raw.strip_prefix("assets/")
        && is_safe_single_segment(name)
        && Path::new(name)
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(is_allowed_image_ext)
    {
        return Ok(());
    }
    Err(AppError::Validation(format!("归档包含不支持的文件: {raw}")))
}

fn copy_limited(reader: &mut impl Read, dest: &Path, max_bytes: u64) -> AppResult<u64> {
    let mut out =
        File::create(dest).map_err(|err| AppError::Internal(format!("创建解压文件失败: {err}")))?;
    let mut limited = reader.take(max_bytes + 1);
    let written = std::io::copy(&mut limited, &mut out)
        .map_err(|err| AppError::Internal(format!("写入解压文件失败: {err}")))?;
    if written > max_bytes {
        let _ = fs::remove_file(dest);
        return Err(AppError::Validation("归档内单个文件超出大小上限".into()));
    }
    Ok(written)
}

struct TempDirGuard(PathBuf);

impl TempDirGuard {
    fn new(prefix: &str) -> AppResult<Self> {
        let dir = std::env::temp_dir().join(format!("{prefix}-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&dir)
            .map_err(|err| AppError::Internal(format!("创建临时目录失败: {err}")))?;
        Ok(Self(dir))
    }

    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempDirGuard {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// 在同级目录先拷贝到 `assets.staging`，不触碰现存数据库与图片目录。
fn stage_assets_dir(data_dir: &Path, staged_assets: &Path) -> AppResult<PathBuf> {
    let staging = data_dir.join("assets.staging");
    let _ = fs::remove_dir_all(&staging);
    fs::create_dir_all(&staging)
        .map_err(|err| AppError::Internal(format!("创建图片暂存目录失败: {err}")))?;

    if staged_assets.is_dir() {
        for entry in fs::read_dir(staged_assets)
            .map_err(|err| AppError::Internal(format!("读取解压图片目录失败: {err}")))?
        {
            let entry =
                entry.map_err(|err| AppError::Internal(format!("读取解压图片项失败: {err}")))?;
            let path = entry.path();
            if path.is_file()
                && let Some(name) = path.file_name()
                && let Err(err) = fs::copy(&path, staging.join(name))
            {
                let _ = fs::remove_dir_all(&staging);
                return Err(AppError::Internal(format!("暂存图片失败: {err}")));
            }
        }
    }
    Ok(staging)
}

/// 原子交换 `assets.staging` -> `assets`，并将旧图片目录移入 `backups/` 留存（绝不直接删除）。
fn swap_staged_assets(data_dir: &Path, staging: &Path) -> AppResult<Option<PathBuf>> {
    let live_assets = data_dir.join(ASSET_DIR_NAME);
    let backups_dir = data_dir.join("backups");
    let backup_dest = backups_dir.join(format!(
        "assets-before-import-{}",
        chrono::Utc::now().format("%Y%m%d-%H%M%S%.6f")
    ));

    let had_live = live_assets.exists();
    if had_live {
        fs::create_dir_all(&backups_dir)
            .map_err(|err| AppError::Internal(format!("创建图片备份目录失败: {err}")))?;
        if let Err(err) = fs::rename(&live_assets, &backup_dest) {
            let _ = fs::remove_dir_all(staging);
            return Err(AppError::Internal(format!("备份旧图片目录失败: {err}")));
        }
    }
    if let Err(err) = fs::rename(staging, &live_assets) {
        if had_live {
            let _ = fs::rename(&backup_dest, &live_assets);
        }
        let _ = fs::remove_dir_all(staging);
        return Err(AppError::Internal(format!("替换图片目录失败: {err}")));
    }
    Ok(had_live.then_some(backup_dest))
}

fn write_file_to_zip(
    zip: &mut ZipWriter<File>,
    entry_name: &str,
    path: &Path,
    options: SimpleFileOptions,
) -> AppResult<()> {
    zip.start_file(entry_name, options)
        .map_err(|err| AppError::Internal(format!("创建归档条目失败: {err}")))?;
    let mut file =
        File::open(path).map_err(|err| AppError::Internal(format!("读取待归档文件失败: {err}")))?;
    std::io::copy(&mut file, zip)
        .map_err(|err| AppError::Internal(format!("写入归档数据失败: {err}")))?;
    Ok(())
}

fn query_table_json(conn: &Connection, table: &str) -> AppResult<Vec<serde_json::Value>> {
    let mut stmt = conn.prepare(&format!("SELECT * FROM {table}"))?;
    let col_names: Vec<String> = stmt.column_names().map(str::to_owned).collect();
    let rows = stmt.query_map([], |row| {
        let mut obj = serde_json::Map::new();
        for (idx, name) in col_names.iter().enumerate() {
            let val = match row.get_ref(idx)? {
                rusqlite::types::ValueRef::Null => serde_json::Value::Null,
                rusqlite::types::ValueRef::Integer(i) => serde_json::json!(i),
                rusqlite::types::ValueRef::Real(f) => serde_json::json!(f),
                rusqlite::types::ValueRef::Text(t) => {
                    serde_json::json!(String::from_utf8_lossy(t).into_owned())
                }
                rusqlite::types::ValueRef::Blob(b) => serde_json::json!(hex::encode(b)),
            };
            obj.insert(name.clone(), val);
        }
        Ok(serde_json::Value::Object(obj))
    })?;
    Ok(rows.collect::<Result<Vec<_>, _>>()?)
}

#[cfg(test)]
mod tests {
    use std::{fs, io::Write, path::PathBuf, sync::Arc};

    use rusqlite::Connection;
    use zip::{ZipWriter, write::SimpleFileOptions};

    use super::{ExportService, validate_zip_entry_path};
    use crate::db::{DbHandle, backup::Slot};
    use crate::domain::{error::AppError, event::EventBus, project::CreateProjectInput};
    use crate::exporter::markdown::ExportMode;
    use crate::services::{
        asset_service::AssetService, decision_service::DecisionService,
        harvest_service::HarvestService, interview_service::InterviewService,
        kb_service::KbService, link_service::LinkService, pitfall_service::PitfallService,
        project_service::ProjectService, skill_service::SkillService,
    };

    const PNG_BYTES: &[u8] = &[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A, 7, 7, 7];

    #[test]
    fn zip_entry_validator_blocks_traversal_and_unexpected_files() {
        assert!(validate_zip_entry_path("atlas.db").is_ok());
        assert!(validate_zip_entry_path("assets/abc.png").is_ok());
        assert!(validate_zip_entry_path("../atlas.db").is_err());
        assert!(validate_zip_entry_path("assets/../../evil.png").is_err());
        assert!(validate_zip_entry_path("assets/evil.svg").is_err());
        assert!(validate_zip_entry_path("C:/windows/atlas.db").is_err());
        assert!(validate_zip_entry_path("random.txt").is_err());
    }

    #[test]
    fn full_zip_round_trip_restores_db_and_assets_and_exports_json() {
        let root: PathBuf =
            std::env::temp_dir().join(format!("atlas-export-{}", uuid::Uuid::new_v4()));
        let db = DbHandle::open(&root.join("data")).expect("open db");
        let events = EventBus::new();
        let projects = Arc::new(ProjectService::new(db.clone(), events.clone()));
        let pitfalls = Arc::new(PitfallService::new(db.clone(), events.clone()));
        let decisions = Arc::new(DecisionService::new(db.clone(), events.clone()));
        let harvests = Arc::new(HarvestService::new(db.clone(), events.clone()));
        let interviews = Arc::new(InterviewService::new(db.clone(), events.clone()));
        let links = Arc::new(LinkService::new(db.clone(), events.clone()));
        let skills = SkillService::new(db.clone(), events.clone());
        let kb = KbService::new(db.clone(), events);
        let assets = AssetService::new(db.clone());
        let exporter = ExportService::new(
            db.clone(),
            Arc::clone(&projects),
            Arc::clone(&pitfalls),
            Arc::clone(&decisions),
            Arc::clone(&harvests),
            Arc::clone(&interviews),
            Arc::clone(&links),
        );

        let img_rel = assets.save_image(PNG_BYTES, None).expect("save img");
        let p1 = projects
            .create(CreateProjectInput {
                name: "原始项目".into(),
                summary: "归档前".into(),
                ..Default::default()
            })
            .expect("create");
        projects
            .update(
                &p1.id,
                crate::domain::project::UpdateProjectInput {
                    overview_md: Some(format!("![img]({img_rel})")),
                    architecture_md: Some("```mermaid\nflowchart LR\nA-->B\n```".into()),
                    ..Default::default()
                },
            )
            .expect("update");
        let pitfall = pitfalls
            .create(crate::domain::pitfall::CreatePitfallInput {
                project_id: Some(p1.id.clone()),
                title: "归档测试难题".into(),
                is_interview_focus: true,
                verification_md: "单测通过".into(),
                ..Default::default()
            })
            .expect("pitfall");
        let star = pitfalls
            .extract_star_harvest(&pitfall.id, None)
            .expect("extract star");
        let question = interviews
            .create(crate::domain::interview::CreateInterviewQuestionInput {
                project_id: p1.id.clone(),
                question: "归档恢复后掌握度还在吗？".into(),
                category: Some("可靠性".into()),
                mastery_status: Some(crate::domain::interview::MasteryStatus::Mastered),
                ..Default::default()
            })
            .expect("question");
        let note_img_rel = assets
            .save_image(
                &[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A, 9, 9, 9],
                None,
            )
            .expect("save note img");
        let pg = skills
            .create(crate::domain::skill::CreateSkillInput {
                name: "PostgreSQL".into(),
                aliases: vec!["pg".into()],
                ..Default::default()
            })
            .expect("skill");
        let kb_dir = kb
            .create_folder(crate::domain::kb::CreateKbFolderInput {
                parent_id: None,
                name: "数据库专题".into(),
            })
            .expect("kb folder");
        let kb_note = kb
            .create_note(crate::domain::kb::CreateKbNoteInput {
                folder_id: Some(kb_dir.id.clone()),
                title: "归档笔记".into(),
                content_md: format!("![note]({note_img_rel})"),
                skill_ids: vec![pg.id.clone()],
            })
            .expect("kb note");
        kb.update_note(
            &kb_note.id,
            crate::domain::kb::UpdateKbNoteInput {
                is_favorite: Some(true),
                ..Default::default()
            },
        )
        .expect("favorite note");
        // 仅被笔记引用的图片也不得被孤儿清理删除
        let orphans = assets.scan_orphans().expect("orphans");
        assert!(!orphans.iter().any(|o| o.rel_path == note_img_rel));

        let zip_path = root.join("backup.zip");
        exporter.export_full_zip(&zip_path).expect("export zip");

        let exported_md = exporter
            .export_project_markdown(&p1.id, ExportMode::Archive, &root.join("out"), true)
            .expect("export md");
        assert_eq!(exported_md.copied_assets, 1);

        let json_path = root.join("dump.json");
        exporter.export_full_json(&json_path).expect("export json");
        let json_text = fs::read_to_string(&json_path).expect("read");
        assert!(json_text.contains("原始项目"));
        assert!(json_text.contains("归档恢复后掌握度还在吗？"));
        assert!(json_text.contains("数据库专题"));
        assert!(json_text.contains("归档笔记"));

        // 修改数据并删除本地图片，模拟误删后从 zip 完整恢复
        projects
            .create(CreateProjectInput {
                name: "归档后新增".into(),
                ..Default::default()
            })
            .expect("p2");
        fs::remove_dir_all(root.join("data").join("assets")).expect("rm assets");

        let imported = exporter.import_full_zip(&zip_path).expect("import zip");
        let backups = db.backups();
        assert_eq!(
            backups
                .list(Slot::Manual)
                .expect("protection snapshot")
                .len(),
            1
        );
        assert!(
            backups
                .list(Slot::PreMigration)
                .expect("migration snapshots")
                .is_empty()
        );
        assert_eq!(imported.restored_assets, 2);
        let names: Vec<String> = projects
            .list()
            .expect("list")
            .into_iter()
            .map(|p| p.name)
            .collect();
        assert_eq!(names, ["原始项目"]);
        assert!(root.join("data").join(&img_rel).is_file());
        assert!(root.join("data").join(&note_img_rel).is_file());
        let restored_note = kb.get_note(&kb_note.id).expect("restored note");
        assert!(restored_note.is_favorite);
        assert_eq!(restored_note.folder_path, "数据库专题");
        assert_eq!(restored_note.skills.len(), 1);
        assert_eq!(restored_note.skills[0].skill_id, pg.id);
        let restored_q = interviews.get(&question.id).expect("restored question");
        assert_eq!(
            restored_q.mastery_status,
            crate::domain::interview::MasteryStatus::Mastered
        );
        let restored_star = harvests.get(&star.id).expect("restored star");
        assert_eq!(restored_star.sources.len(), 1);
        assert_eq!(restored_star.sources[0].source_id, pitfall.id);

        // 构造含 zip-slip 条目的恶意包，必须拒绝
        let evil_zip = root.join("evil.zip");
        {
            let mut z = ZipWriter::new(fs::File::create(&evil_zip).expect("create evil"));
            z.start_file("../escape.txt", SimpleFileOptions::default())
                .expect("start");
            z.write_all(b"boom").expect("write");
            z.finish().expect("finish");
        }
        assert!(matches!(
            exporter.import_full_zip(&evil_zip),
            Err(AppError::Validation(_))
        ));

        // 构造一个“恰好有 projects 表但不是 Atlas 结构”的外来库，必须拒绝导入
        let fake_db = root.join("fake.db");
        {
            let conn = Connection::open(&fake_db).expect("open fake");
            conn.execute("CREATE TABLE projects (id TEXT PRIMARY KEY, foo TEXT)", [])
                .expect("create fake projects");
            conn.pragma_update(None, "user_version", 1_i64)
                .expect("set version");
        }
        let fake_zip = root.join("fake.zip");
        {
            let mut z = ZipWriter::new(fs::File::create(&fake_zip).expect("create fake zip"));
            let bytes = fs::read(&fake_db).expect("read fake db");
            z.start_file("atlas.db", SimpleFileOptions::default())
                .expect("start fake db");
            z.write_all(&bytes).expect("write fake db");
            z.finish().expect("finish fake zip");
        }
        assert!(matches!(
            exporter.import_full_zip(&fake_zip),
            Err(AppError::Validation(_))
        ));

        // 构造高版本不兼容库，必须拒绝导入
        let future_db = root.join("future.db");
        {
            let conn = Connection::open(&future_db).expect("open future");
            conn.execute("CREATE TABLE projects (id TEXT PRIMARY KEY)", [])
                .expect("create table");
            conn.pragma_update(None, "user_version", 999_i64)
                .expect("set future version");
        }
        let future_zip = root.join("future.zip");
        {
            let mut z = ZipWriter::new(fs::File::create(&future_zip).expect("create future zip"));
            let bytes = fs::read(&future_db).expect("read future db");
            z.start_file("atlas.db", SimpleFileOptions::default())
                .expect("start future db");
            z.write_all(&bytes).expect("write future db");
            z.finish().expect("finish future zip");
        }
        assert!(matches!(
            exporter.import_full_zip(&future_zip),
            Err(AppError::Validation(_))
        ));

        // 导入较旧归档前新增的本地图片必须被保留到 backups/assets-before-import-*，不得直接删除
        let local_only_img = assets
            .save_image(
                &[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A, 4, 2, 4, 2],
                None,
            )
            .expect("save local only img");
        let local_only_name = local_only_img
            .strip_prefix("assets/")
            .expect("strip assets prefix");
        let second_import = exporter.import_full_zip(&zip_path).expect("second import");
        assert!(
            second_import
                .warnings
                .iter()
                .any(|w| w.contains("assets-before-import-"))
        );
        let preserved = fs::read_dir(root.join("data").join("backups"))
            .expect("read backups")
            .filter_map(Result::ok)
            .map(|e| e.path())
            .find(|p| {
                p.file_name()
                    .and_then(|n| n.to_str())
                    .is_some_and(|n| n.starts_with("assets-before-import-"))
            })
            .expect("preserved assets backup dir");
        assert!(preserved.join(local_only_name).is_file());

        drop(exporter);
        drop(assets);
        drop(kb);
        drop(skills);
        drop(links);
        drop(interviews);
        drop(harvests);
        drop(decisions);
        drop(pitfalls);
        drop(projects);
        drop(db);
        fs::remove_dir_all(&root).expect("clean up");
    }
}
