//! 阶段 H6：InsightLens 历史数据库只读迁移导入器。
//!
//! 关键安全保证：
//! - 源库始终以 `SQLITE_OPEN_READ_ONLY` + `PRAGMA query_only = ON` 打开，严禁初始化或升级源库；
//! - 识别 `user_version` 9、8（自动回填 `article_tags`）及 0（校验实际表结构），未知版本直接拒绝；
//! - 预览不写入 Atlas；确认导入前自动创建 Atlas 手动备份；
//! - 内嵌 `data:` 图片解码校验并去重落盘 `$APPDATA/assets/`，记录本次新建文件列表供失败回滚清理；
//! - 全部 21 张业务表按引用顺序在单个 Atlas SQLite 事务内写入并记录 `insightlens_id_map`，
//!   支持幂等重导且不覆盖已编辑的 Atlas 记录；同时同步更新 `search_docs`。
//! - 旧版 Atlas 导入留下的残留（图片私有协议引用、报告未关联、引文保留源库 ID 与多余字段）
//!   在重导时**就地修复**：沿用原编号、不改用户编辑的正文，且仅在字段确有变化时才写入。

use std::{
    collections::{HashMap, HashSet},
    fs,
    path::{Path, PathBuf},
};

use base64::Engine;
use rusqlite::{Connection, OpenFlags, OptionalExtension, Transaction, params};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use uuid::Uuid;

use crate::db::{DbHandle, backup::Backups};
use crate::domain::{
    error::{AppError, AppResult},
    now_utc_rfc3339,
    reading::ArticleBlockKind,
};
use crate::services::{
    article_importer::extract::DEFAULT_MAX_IMAGE_PIXELS,
    asset_service::AssetService,
    search_indexer::{EntityType, SearchDoc, SearchIndexer},
};

const MAX_SOURCE_IMAGE_BYTES: usize = 10 * 1024 * 1024;
const REQUIRED_CORE_SOURCE_TABLES: &[&str] = &[
    "articles",
    "analyses",
    "favorites",
    "article_classifications",
    "reading_preferences",
    "reading_feedback",
];

#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
pub struct ImportEntityStat {
    pub category: String,
    pub read: u32,
    pub inserted: u32,
    pub reused: u32,
    pub skipped: u32,
    pub failed: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
pub struct InsightLensPreview {
    pub source_path: String,
    pub user_version: u32,
    pub has_profile_conflict: bool,
    pub counts: Vec<ImportEntityStat>,
    pub warnings: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
pub struct InsightLensImportResult {
    pub backup_file: String,
    pub converted_images: u32,
    pub stats: Vec<ImportEntityStat>,
    pub warnings: Vec<String>,
    pub failures: Vec<String>,
}

#[derive(Debug, Default, Deserialize)]
struct LegacyArticleDoc {
    #[serde(default)]
    markdown: String,
    #[serde(default)]
    published_at: String,
    #[serde(default, alias = "publishedAt")]
    published_at_camel: String,
    #[serde(default)]
    blocks: Vec<LegacyBlock>,
    #[serde(default)]
    images: Vec<LegacyImage>,
}

#[derive(Debug, Default, Deserialize)]
struct LegacyBlock {
    #[serde(default)]
    id: String,
    #[serde(default)]
    kind: String,
    #[serde(default)]
    text: String,
}

#[derive(Debug, Default, Deserialize)]
struct LegacyImage {
    #[serde(default)]
    id: String,
    #[serde(default)]
    url: String,
    #[serde(default)]
    alt: String,
    #[serde(default)]
    mime: String,
    #[serde(default, alias = "dataUrl")]
    data_url: String,
}

pub struct InsightLensImportService {
    db: DbHandle,
}

impl InsightLensImportService {
    pub fn new(db: DbHandle) -> Self {
        Self { db }
    }

    pub fn preview(&self, source_db_path: &Path) -> AppResult<InsightLensPreview> {
        let conn = open_source_readonly(source_db_path)?;
        let (version, mut warnings) = inspect_source_schema(&conn)?;
        if version == 8 {
            warnings
                .push("检测到版本 8 历史库，导入时将按 v8→v9 规则自动从分类回填标签索引".into());
        }
        let counts = count_source_entities(&conn)?;
        let has_src_prefs: bool = conn.query_row(
            "SELECT EXISTS(SELECT 1 FROM reading_preferences WHERE id = 1)",
            [],
            |r| r.get(0),
        )?;
        let has_dst_prefs: bool = self.db.with_conn(|c| {
            c.query_row(
                "SELECT EXISTS(SELECT 1 FROM reading_preferences WHERE id = 1)",
                [],
                |r| r.get(0),
            )
            .map_err(AppError::from)
        })?;
        Ok(InsightLensPreview {
            source_path: source_db_path.display().to_string(),
            user_version: version,
            has_profile_conflict: has_src_prefs && has_dst_prefs,
            counts,
            warnings,
        })
    }

    pub fn import(
        &self,
        source_db_path: &Path,
        overwrite_profile: bool,
    ) -> AppResult<InsightLensImportResult> {
        let src = open_source_readonly(source_db_path)?;
        let (version, mut warnings) = inspect_source_schema(&src)?;
        if version == 8 {
            warnings.push("已按 v8→v9 规则从文章分类回填标签索引".into());
        }

        // 导入前先创建 Atlas 手动保护快照
        let live_db = self.db.data_dir().join("atlas.db");
        let backup_path = Backups::new(self.db.data_dir())
            .manual(&live_db)
            .map_err(|e| AppError::Internal(format!("导入前备份失败: {e}")))?;
        let backup_file = backup_path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("backup")
            .to_owned();

        let assets = AssetService::new(self.db.clone());
        let assets_dir = self.db.data_dir().join("assets");
        let mut created_asset_files: Vec<PathBuf> = Vec::new();
        let mut failures: Vec<String> = Vec::new();
        let mut stats: Vec<ImportEntityStat> = Vec::new();
        // 闭包内按引用累计，事务提交后再汇总成提示；失败回滚时整体丢弃，不会误报
        let mut repairs = RepairLog::default();

        let run_result = self.db.with_conn(|dst| {
            let tx = dst.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;

            // 1. 文章 + 片段 + 图片 + 收藏 + 状态
            let (articles, img_converted, art_stat) = import_articles(
                &src,
                &tx,
                &assets,
                &assets_dir,
                &mut created_asset_files,
                &mut failures,
                &mut repairs,
            )?;
            let article_map = articles.ids;
            stats.push(art_stat);

            stats.push(import_favorites_and_states(
                &src,
                &tx,
                &article_map,
                &articles.new_ids,
            )?);
            stats.push(import_classifications_and_tags(&src, &tx, &article_map)?);
            stats.push(import_tag_metadata(&src, &tx)?);
            stats.push(import_preferences(&src, &tx, overwrite_profile)?);
            stats.push(import_feedback(&src, &tx, &article_map)?);
            let (analysis_map, an_stat) =
                import_analyses(&src, &tx, &article_map, &mut failures, &mut repairs)?;
            stats.push(an_stat);
            let (turn_map, turn_stat) =
                import_chat_turns(&src, &tx, &article_map, &analysis_map, &mut repairs)?;
            stats.push(turn_stat);
            stats.push(import_chat_memories(&src, &tx, &article_map, &turn_map)?);
            stats.push(import_research_reports(
                &src,
                &tx,
                &article_map,
                &mut repairs,
            )?);
            let (notes, note_stat) = import_reading_notes(&src, &tx, &article_map, &turn_map)?;
            let note_map = notes.ids;
            stats.push(note_stat);
            stats.push(import_practice_runs(&src, &tx, &note_map, &article_map)?);
            let (topic_map, topic_stat) = import_topics(
                &src,
                &tx,
                &article_map,
                &note_map,
                &articles.new_ids,
                &notes.new_ids,
            )?;
            stats.push(topic_stat);
            stats.push(import_topic_reports(
                &src,
                &tx,
                &topic_map,
                &article_map,
                &note_map,
                &mut repairs,
            )?);
            stats.push(import_reader_insights(&src, &tx)?);

            tx.commit()?;
            Ok::<u32, AppError>(img_converted)
        });

        match run_result {
            Ok(converted_images) => {
                let repaired = repairs.articles + repairs.reports;
                if repaired > 0 {
                    warnings.push(format!(
                        "检测到旧版导入的残留数据，已就地修复 {repaired} 条记录（图片地址、报告关联与引文），原编号与编辑内容保持不变"
                    ));
                }
                Ok(InsightLensImportResult {
                    backup_file,
                    converted_images,
                    stats,
                    warnings,
                    failures,
                })
            }
            Err(err) => {
                // 数据库事务已回滚，清理本次独有的新建图片文件（保留原有共享图片）
                for path in created_asset_files {
                    let _ = fs::remove_file(path);
                }
                Err(err)
            }
        }
    }
}

fn open_source_readonly(path: &Path) -> AppResult<Connection> {
    if !path.is_file() {
        return Err(AppError::NotFound(format!(
            "InsightLens 数据库不存在: {}",
            path.display()
        )));
    }
    let conn = Connection::open_with_flags(
        path,
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )
    .map_err(|err| AppError::Validation(format!("无法以只读方式打开源库: {err}")))?;
    let _ = conn.pragma_update(None, "query_only", "ON");
    Ok(conn)
}

fn inspect_source_schema(conn: &Connection) -> AppResult<(u32, Vec<String>)> {
    let ver: i64 = conn.query_row("PRAGMA user_version", [], |r| r.get(0))?;
    if !matches!(ver, 0 | 8 | 9) {
        return Err(AppError::Validation(format!(
            "不支持的 InsightLens 数据库版本: {ver}（仅支持版本 0、8 或 9）"
        )));
    }
    let integrity: String = conn.query_row("PRAGMA integrity_check", [], |r| r.get(0))?;
    if !integrity.eq_ignore_ascii_case("ok") {
        return Err(AppError::Validation(format!(
            "源数据库完整性校验未通过: {integrity}"
        )));
    }
    for table in REQUIRED_CORE_SOURCE_TABLES {
        let exists = conn.table_exists(None, *table)?;
        if !exists {
            return Err(AppError::Validation(format!(
                "源数据库缺少核心表 `{table}`，不是受支持的 InsightLens 历史库"
            )));
        }
    }
    Ok((ver as u32, Vec::new()))
}

fn count_source_entities(conn: &Connection) -> AppResult<Vec<ImportEntityStat>> {
    let tables = [
        ("文章", "articles"),
        ("分析报告", "analyses"),
        ("收藏", "favorites"),
        ("分类", "article_classifications"),
        ("阅读状态", "article_reading_states"),
        ("阅读反馈", "reading_feedback"),
        ("对话记录", "article_chat_turns"),
        ("对话记忆", "article_chat_memories"),
        ("研究报告", "research_reports"),
        ("阅读笔记", "reading_notes"),
        ("实践记录", "practice_runs"),
        ("学习专题", "reading_topics"),
        ("专题报告", "topic_reports"),
        ("画像建议", "reader_insights"),
    ];
    let mut out = Vec::new();
    for (label, table) in tables {
        let count: i64 = if conn.table_exists(None, table)? {
            conn.query_row(&format!("SELECT COUNT(*) FROM {table}"), [], |r| r.get(0))?
        } else {
            0
        };
        out.push(ImportEntityStat {
            category: label.to_owned(),
            read: count.max(0) as u32,
            inserted: 0,
            reused: 0,
            skipped: 0,
            failed: 0,
        });
    }
    Ok(out)
}

fn lookup_map(tx: &Transaction<'_>, kind: &str, source_id: &str) -> AppResult<Option<String>> {
    let target: Option<String> = tx
        .query_row(
            "SELECT target_id FROM insightlens_id_map WHERE entity_kind = ?1 AND source_id = ?2",
            params![kind, source_id],
            |r| r.get(0),
        )
        .optional()?;
    let Some(tid) = target else {
        return Ok(None);
    };
    let table = match kind {
        "article" => Some("articles"),
        "analysis" => Some("article_analyses"),
        "chat_turn" => Some("article_chat_turns"),
        "chat_memory" => Some("article_chat_memories"),
        "research" => Some("research_reports"),
        "note" => Some("kb_notes"),
        "practice_run" => Some("practice_runs"),
        "topic" => Some("reading_topics"),
        "topic_report" => Some("topic_reports"),
        "insight" => Some("reader_insights"),
        _ => None,
    };
    if let Some(tbl) = table {
        let alive: bool = tx.query_row(
            &format!("SELECT EXISTS(SELECT 1 FROM {tbl} WHERE id = ?1)"),
            params![&tid],
            |r| r.get(0),
        )?;
        if !alive {
            // 目标实体已被用户删除，清除悬空映射以允许安全重导，避免外键约束报错
            tx.execute(
                "DELETE FROM insightlens_id_map WHERE entity_kind = ?1 AND source_id = ?2",
                params![kind, source_id],
            )?;
            return Ok(None);
        }
    }
    Ok(Some(tid))
}

fn record_map(
    tx: &Transaction<'_>,
    kind: &str,
    source_id: &str,
    target_id: &str,
    source_hash: &str,
) -> AppResult<()> {
    tx.execute(
        "INSERT OR REPLACE INTO insightlens_id_map (entity_kind, source_id, target_id, source_hash, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5)",
        params![kind, source_id, target_id, source_hash, now_utc_rfc3339()],
    )?;
    Ok(())
}

struct ImportedArticles {
    ids: HashMap<String, String>,
    /// 本轮新插入的文章 ID：只有这些文章的收藏/阅读状态/专题成员允许由源库决定
    new_ids: HashSet<String>,
}

struct ImportedNotes {
    ids: HashMap<String, String>,
    new_ids: HashSet<String>,
}

/// 本轮重导时就地修复的旧版残留记录数，仅用于向用户说明发生了什么。
#[derive(Default)]
struct RepairLog {
    articles: u32,
    reports: u32,
}

fn import_articles(
    src: &Connection,
    tx: &Transaction<'_>,
    assets: &AssetService,
    assets_dir: &Path,
    created_files: &mut Vec<PathBuf>,
    failures: &mut Vec<String>,
    repairs: &mut RepairLog,
) -> AppResult<(ImportedArticles, u32, ImportEntityStat)> {
    let mut stat = ImportEntityStat {
        category: "文章".into(),
        read: 0,
        inserted: 0,
        reused: 0,
        skipped: 0,
        failed: 0,
    };
    let mut id_map = HashMap::new();
    let mut new_ids = HashSet::new();
    let mut converted_images = 0u32;

    let mut stmt = src.prepare(
        "SELECT id, title, author, source_url, content_hash, created_at, document_json
         FROM articles ORDER BY created_at ASC",
    )?;
    let rows = stmt.query_map([], |r| {
        Ok((
            r.get::<_, String>(0)?,
            r.get::<_, String>(1)?,
            r.get::<_, String>(2)?,
            r.get::<_, String>(3)?,
            r.get::<_, String>(4)?,
            r.get::<_, String>(5)?,
            r.get::<_, String>(6)?,
        ))
    })?;

    for row in rows {
        let (src_id, title, author, source_url, orig_hash, created_at, doc_json) = row?;
        stat.read += 1;

        if let Some(existing) = lookup_map(tx, "article", &src_id)? {
            repairs.articles += u32::from(repair_article_image_links(tx, &existing)?);
            id_map.insert(src_id, existing);
            stat.reused += 1;
            continue;
        }
        // 按 (source_url, original_content_hash) 或 (source_url, content_hash) 复用已导入版本
        let existing_by_hash: Option<String> = tx
            .query_row(
                "SELECT id FROM articles
                 WHERE source_url = ?1 AND (original_content_hash = ?2 OR content_hash = ?2)
                 LIMIT 1",
                params![&source_url, &orig_hash],
                |r| r.get(0),
            )
            .optional()?;
        if let Some(eid) = existing_by_hash {
            record_map(tx, "article", &src_id, &eid, &orig_hash)?;
            repairs.articles += u32::from(repair_article_image_links(tx, &eid)?);
            id_map.insert(src_id, eid);
            stat.reused += 1;
            continue;
        }

        let doc: LegacyArticleDoc = match serde_json::from_str(&doc_json) {
            Ok(d) => d,
            Err(e) => {
                stat.failed += 1;
                failures.push(format!("文章 {title} JSON 解析失败: {e}"));
                continue;
            }
        };

        let mut markdown = doc.markdown;
        let mut img_records = Vec::new();
        for img in doc.images {
            if let Some((bytes, ext_hint)) = decode_data_url(&img.data_url) {
                match assets.save_image_checked(
                    &bytes,
                    ext_hint,
                    MAX_SOURCE_IMAGE_BYTES,
                    DEFAULT_MAX_IMAGE_PIXELS,
                ) {
                    Ok((rel_path, mime, created_new)) => {
                        let filename = rel_path.strip_prefix("assets/").unwrap_or("");
                        // 仅登记本次独立新建的图片文件，事务失败回滚时绝不误删既有共享图片
                        if created_new && !filename.is_empty() {
                            let full = assets_dir.join(filename);
                            if !created_files.contains(&full) {
                                created_files.push(full);
                            }
                        }
                        let stable_id = if img.id.is_empty() {
                            format!("img_{:04}", img_records.len() + 1)
                        } else {
                            img.id.clone()
                        };
                        // 替换 InsightLens 私有引用协议 `insightlens-image:<id>` 及内嵌 data URL / 原始 URL
                        let il_ref = format!("insightlens-image:{stable_id}");
                        markdown = markdown.replace(&il_ref, &rel_path);
                        if !img.data_url.is_empty() {
                            markdown = markdown.replace(&img.data_url, &rel_path);
                        }
                        if !img.url.is_empty() {
                            markdown = markdown.replace(&img.url, &rel_path);
                        }
                        converted_images += 1;
                        img_records.push((
                            stable_id,
                            img.url,
                            img.alt,
                            if img.mime.is_empty() {
                                mime.to_owned()
                            } else {
                                img.mime
                            },
                            rel_path,
                        ));
                    }
                    Err(e) => failures.push(format!("文章 {title} 图片转换失败: {e}")),
                }
            }
        }

        let domain = url::Url::parse(&source_url)
            .ok()
            .and_then(|u| u.host_str().map(|s| s.to_ascii_lowercase()))
            .unwrap_or_default();
        let published_at = if !doc.published_at.is_empty() {
            doc.published_at
        } else {
            doc.published_at_camel
        };
        let atlas_hash = hex::encode(Sha256::digest(
            format!("{title}\n{author}\n{markdown}").as_bytes(),
        ));
        let new_id = Uuid::now_v7().to_string();

        tx.execute(
            "INSERT INTO articles (
                id, title, author, source_url, source_domain, published_at,
                content_hash, original_content_hash, markdown, image_count, created_at
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
            params![
                &new_id,
                &title,
                &author,
                &source_url,
                &domain,
                &published_at,
                &atlas_hash,
                &orig_hash,
                &markdown,
                img_records.len() as i64,
                &created_at,
            ],
        )?;

        for (seq, b) in doc.blocks.into_iter().enumerate() {
            let block_id = if b.id.is_empty() {
                format!("block_{:04}", seq + 1)
            } else {
                b.id
            };
            let kind = ArticleBlockKind::parse(&b.kind).unwrap_or(ArticleBlockKind::Paragraph);
            tx.execute(
                "INSERT OR IGNORE INTO article_blocks (article_id, block_id, seq, kind, text)
                 VALUES (?1, ?2, ?3, ?4, ?5)",
                params![&new_id, &block_id, (seq + 1) as i64, kind.as_str(), &b.text],
            )?;
        }
        for (image_id, url, alt, mime, rel_path) in img_records {
            tx.execute(
                "INSERT OR IGNORE INTO article_images (article_id, image_id, source_url, alt, mime, rel_path)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![&new_id, &image_id, &url, &alt, &mime, &rel_path],
            )?;
        }
        tx.execute(
            "INSERT OR IGNORE INTO article_reading_states (article_id, favorited_at, status, updated_at)
             VALUES (?1, NULL, 'unread', ?2)",
            params![&new_id, &created_at],
        )?;

        let search_body = format!("{author}\n{domain}\n{markdown}");
        SearchIndexer::upsert(
            tx,
            SearchDoc {
                entity_type: EntityType::Article,
                entity_id: &new_id,
                project_id: None,
                title: &title,
                updated_at: &created_at,
                body: &search_body,
            },
        )?;

        record_map(tx, "article", &src_id, &new_id, &orig_hash)?;
        new_ids.insert(new_id.clone());
        id_map.insert(src_id, new_id);
        stat.inserted += 1;
    }

    Ok((
        ImportedArticles {
            ids: id_map,
            new_ids,
        },
        converted_images,
        stat,
    ))
}

/// 修复旧版导入残留：把正文里的 InsightLens 私有图片协议 `insightlens-image:<id>` 换成
/// `article_images` 已登记的 `assets/<hash>.<ext>` 相对路径，返回是否实际改动。
///
/// 刻意沿用原 `content_hash`（内容版本号）：只改图片地址不算新版本，
/// 历史笔记与问答仍对应同一版本，不会集体误报「原文已更新」。
fn repair_article_image_links(tx: &Transaction<'_>, id: &str) -> AppResult<bool> {
    let row = tx
        .query_row(
            "SELECT markdown, title, author, source_domain, created_at FROM articles
             WHERE id = ?1 AND instr(markdown, 'insightlens-image:') > 0",
            [id],
            |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, String>(3)?,
                    r.get::<_, String>(4)?,
                ))
            },
        )
        .optional()?;
    let Some((original, title, author, domain, created_at)) = row else {
        return Ok(false);
    };
    let mut markdown = original.clone();
    // 按 image_id 长度降序替换，避免 `image_1` 误伤 `image_10` 的前缀
    let mut images = tx.prepare(
        "SELECT image_id, rel_path FROM article_images WHERE article_id = ?1
         ORDER BY length(image_id) DESC",
    )?;
    for row in images.query_map([id], |r| {
        Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
    })? {
        let (image_id, path) = row?;
        // 只认合法的相对路径：登记缺失时宁可保留原引用等下次修复，也不写入坏链接
        if path.starts_with("assets/") {
            markdown = markdown.replace(&format!("insightlens-image:{image_id}"), &path);
        }
    }
    if markdown == original {
        return Ok(false);
    }
    tx.execute(
        "UPDATE articles SET markdown = ?1 WHERE id = ?2",
        params![&markdown, id],
    )?;
    SearchIndexer::upsert(
        tx,
        SearchDoc {
            entity_type: EntityType::Article,
            entity_id: id,
            project_id: None,
            title: &title,
            updated_at: &created_at,
            body: &format!("{author}\n{domain}\n{markdown}"),
        },
    )?;
    Ok(true)
}

fn decode_data_url(raw: &str) -> Option<(Vec<u8>, Option<&'static str>)> {
    let rest = raw.strip_prefix("data:")?;
    let (meta, b64) = rest.split_once(',')?;
    if !meta.contains(";base64") {
        return None;
    }
    let ext = if meta.contains("image/png") {
        Some("png")
    } else if meta.contains("image/jpeg") || meta.contains("image/jpg") {
        Some("jpg")
    } else if meta.contains("image/webp") {
        Some("webp")
    } else if meta.contains("image/gif") {
        Some("gif")
    } else {
        None
    };
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(b64.trim())
        .ok()?;
    Some((bytes, ext))
}

fn import_favorites_and_states(
    src: &Connection,
    tx: &Transaction<'_>,
    article_map: &HashMap<String, String>,
    new_articles: &HashSet<String>,
) -> AppResult<ImportEntityStat> {
    let mut stat = ImportEntityStat {
        category: "收藏与状态".into(),
        ..empty_stat("")
    };
    let mut fav_stmt = src.prepare("SELECT article_id, created_at FROM favorites")?;
    for row in fav_stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))? {
        let (sid, ts) = row?;
        stat.read += 1;
        let Some(aid) = article_map.get(&sid) else {
            stat.skipped += 1;
            continue;
        };
        if !new_articles.contains(aid) {
            stat.reused += 1;
            continue;
        }
        tx.execute(
            "INSERT INTO article_reading_states (article_id, favorited_at, status, updated_at)
             VALUES (?1, ?2, 'unread', ?2)
             ON CONFLICT(article_id) DO UPDATE SET favorited_at = COALESCE(article_reading_states.favorited_at, excluded.favorited_at)",
            params![aid, &ts],
        )?;
        stat.inserted += 1;
    }
    if src.table_exists(None, "article_reading_states")? {
        let mut st_stmt =
            src.prepare("SELECT article_id, status, updated_at FROM article_reading_states")?;
        for row in st_stmt.query_map([], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
            ))
        })? {
            let (sid, status, ts) = row?;
            stat.read += 1;
            let Some(aid) = article_map.get(&sid) else {
                stat.skipped += 1;
                continue;
            };
            if !matches!(status.as_str(), "unread" | "reading" | "read" | "revisit") {
                stat.skipped += 1;
                continue;
            }
            if !new_articles.contains(aid) {
                stat.reused += 1;
                continue;
            }
            tx.execute(
                "UPDATE article_reading_states SET status = ?2, updated_at = ?3 WHERE article_id = ?1",
                params![aid, &status, &ts],
            )?;
            stat.inserted += 1;
        }
    }
    Ok(stat)
}

fn import_classifications_and_tags(
    src: &Connection,
    tx: &Transaction<'_>,
    article_map: &HashMap<String, String>,
) -> AppResult<ImportEntityStat> {
    let mut stat = empty_stat("分类与标签");
    let now = now_utc_rfc3339();
    let mut stmt =
        src.prepare("SELECT article_id, category, tags_json, manual FROM article_classifications")?;
    for row in stmt.query_map([], |r| {
        Ok((
            r.get::<_, String>(0)?,
            r.get::<_, String>(1)?,
            r.get::<_, String>(2)?,
            r.get::<_, i64>(3)?,
        ))
    })? {
        let (sid, category, tags_json, manual) = row?;
        stat.read += 1;
        let Some(aid) = article_map.get(&sid) else {
            stat.skipped += 1;
            continue;
        };
        let inserted = tx.execute(
            "INSERT OR IGNORE INTO article_classifications (article_id, category, tags_json, manual, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5)",
            params![aid, &category, &tags_json, manual, &now],
        )?;
        // 同时按 v8→v9 回填 article_tags
        if let Ok(tags) = serde_json::from_str::<Vec<String>>(&tags_json) {
            for tag in tags {
                let t = tag.trim();
                if !t.is_empty() {
                    tx.execute(
                        "INSERT OR IGNORE INTO article_tags (article_id, tag) VALUES (?1, ?2)",
                        params![aid, t],
                    )?;
                }
            }
        }
        if inserted > 0 {
            stat.inserted += 1;
        } else {
            stat.reused += 1;
        }
    }
    if src.table_exists(None, "article_tags")? {
        let mut t_stmt = src.prepare("SELECT article_id, tag FROM article_tags")?;
        for row in t_stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))? {
            let (sid, tag) = row?;
            if let Some(aid) = article_map.get(&sid)
                && !tag.trim().is_empty()
            {
                tx.execute(
                    "INSERT OR IGNORE INTO article_tags (article_id, tag) VALUES (?1, ?2)",
                    params![aid, tag.trim()],
                )?;
            }
        }
    }
    Ok(stat)
}

fn import_tag_metadata(src: &Connection, tx: &Transaction<'_>) -> AppResult<ImportEntityStat> {
    let mut stat = empty_stat("标签元数据");
    if src.table_exists(None, "tag_aliases")? {
        let mut s = src.prepare("SELECT alias, canonical, created_at FROM tag_aliases")?;
        for r in s.query_map([], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
            ))
        })? {
            let (a, c, ts) = r?;
            stat.read += 1;
            if tx.execute(
                "INSERT OR IGNORE INTO tag_aliases (alias, canonical, created_at) VALUES (?1, ?2, ?3)",
                params![a, c, ts],
            )? > 0 {
                stat.inserted += 1;
            } else {
                stat.reused += 1;
            }
        }
    }
    if src.table_exists(None, "tag_relations")? {
        let mut s = src.prepare("SELECT tag, parent, created_at FROM tag_relations")?;
        for r in s.query_map([], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
            ))
        })? {
            let (t, p, ts) = r?;
            stat.read += 1;
            if tx.execute(
                "INSERT OR IGNORE INTO tag_relations (tag, parent, created_at) VALUES (?1, ?2, ?3)",
                params![t, p, ts],
            )? > 0
            {
                stat.inserted += 1;
            } else {
                stat.reused += 1;
            }
        }
    }
    if src.table_exists(None, "tag_merge_suggestions")? {
        let mut s =
            src.prepare("SELECT alias, canonical, reason, created_at FROM tag_merge_suggestions")?;
        for r in s.query_map([], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, String>(3)?,
            ))
        })? {
            let (a, c, reason, ts) = r?;
            stat.read += 1;
            if tx.execute(
                "INSERT OR IGNORE INTO tag_merge_suggestions (alias, canonical, reason, created_at) VALUES (?1, ?2, ?3, ?4)",
                params![a, c, reason, ts],
            )? > 0 {
                stat.inserted += 1;
            } else {
                stat.reused += 1;
            }
        }
    }
    Ok(stat)
}

fn import_preferences(
    src: &Connection,
    tx: &Transaction<'_>,
    overwrite_profile: bool,
) -> AppResult<ImportEntityStat> {
    let mut stat = empty_stat("个人画像设置");
    let raw: Option<String> = src
        .query_row(
            "SELECT document_json FROM reading_preferences WHERE id = 1",
            [],
            |r| r.get(0),
        )
        .optional()?;
    let Some(doc_json) = raw else {
        return Ok(stat);
    };
    stat.read = 1;
    let exists: bool = tx.query_row(
        "SELECT EXISTS(SELECT 1 FROM reading_preferences WHERE id = 1)",
        [],
        |r| r.get(0),
    )?;
    if exists && !overwrite_profile {
        stat.skipped = 1;
        return Ok(stat);
    }
    let val: serde_json::Value = serde_json::from_str(&doc_json).unwrap_or_default();
    let get_s = |k: &str| val.get(k).and_then(serde_json::Value::as_str).unwrap_or("");
    let interests_json = val
        .get("interests")
        .map(|v| serde_json::to_string(v).unwrap_or_else(|_| "[]".into()))
        .unwrap_or_else(|| "[]".into());
    let depth = match get_s("depth") {
        "beginner" | "practical" | "advanced" => get_s("depth"),
        _ => "practical",
    };
    tx.execute(
        "INSERT INTO reading_preferences (id, project, goal, focus, knowledge, display_name, background, interests_json, depth, updated_at)
         VALUES (1, ?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)
         ON CONFLICT(id) DO UPDATE SET
            project = excluded.project, goal = excluded.goal, focus = excluded.focus,
            knowledge = excluded.knowledge, display_name = excluded.display_name,
            background = excluded.background, interests_json = excluded.interests_json,
            depth = excluded.depth, updated_at = excluded.updated_at",
        params![
            get_s("project"),
            get_s("goal"),
            get_s("focus"),
            get_s("knowledge"),
            get_s("displayName"),
            get_s("background"),
            interests_json,
            depth,
            now_utc_rfc3339()
        ],
    )?;
    stat.inserted = 1;
    Ok(stat)
}

fn import_feedback(
    src: &Connection,
    tx: &Transaction<'_>,
    article_map: &HashMap<String, String>,
) -> AppResult<ImportEntityStat> {
    let mut stat = empty_stat("阅读反馈");
    let mut stmt =
        src.prepare("SELECT article_id, updated_at, document_json FROM reading_feedback")?;
    for r in stmt.query_map([], |r| {
        Ok((
            r.get::<_, String>(0)?,
            r.get::<_, String>(1)?,
            r.get::<_, String>(2)?,
        ))
    })? {
        let (sid, ts, doc) = r?;
        stat.read += 1;
        let Some(aid) = article_map.get(&sid) else {
            stat.skipped += 1;
            continue;
        };
        let v: serde_json::Value = serde_json::from_str(&doc).unwrap_or_default();
        let rating = v
            .get("rating")
            .and_then(serde_json::Value::as_str)
            .unwrap_or("useful");
        if !matches!(rating, "useful" | "not_useful" | "misjudged" | "mastered") {
            stat.skipped += 1;
            continue;
        }
        let note = v
            .get("note")
            .and_then(serde_json::Value::as_str)
            .unwrap_or("");
        if tx.execute(
            "INSERT OR IGNORE INTO reading_feedback (article_id, rating, note, updated_at) VALUES (?1, ?2, ?3, ?4)",
            params![aid, rating, note, ts],
        )? > 0 {
            stat.inserted += 1;
        } else {
            stat.reused += 1;
        }
    }
    Ok(stat)
}

fn import_analyses(
    src: &Connection,
    tx: &Transaction<'_>,
    article_map: &HashMap<String, String>,
    failures: &mut Vec<String>,
    repairs: &mut RepairLog,
) -> AppResult<(HashMap<String, String>, ImportEntityStat)> {
    let mut stat = empty_stat("分析报告");
    let mut map = HashMap::new();
    let mut stmt = src.prepare(
        "SELECT id, article_id, created_at, verdict, reason, document_json FROM analyses",
    )?;
    for r in stmt.query_map([], |r| {
        Ok((
            r.get::<_, String>(0)?,
            r.get::<_, String>(1)?,
            r.get::<_, String>(2)?,
            r.get::<_, String>(3)?,
            r.get::<_, String>(4)?,
            r.get::<_, String>(5)?,
        ))
    })? {
        let (sid, src_aid, ts, verdict, reason, doc) = r?;
        stat.read += 1;
        let Some(aid) = article_map.get(&src_aid) else {
            stat.skipped += 1;
            continue;
        };
        let v: serde_json::Value = match serde_json::from_str(&doc) {
            Ok(val) => val,
            Err(e) => {
                stat.failed += 1;
                failures.push(format!("报告 {sid} 解析失败: {e}"));
                continue;
            }
        };
        // 旧版无模式报告统一按完整报告 deep 读取
        let mode = match v.get("mode").and_then(serde_json::Value::as_str) {
            Some("card") => "card",
            _ => "deep",
        };
        let new_id = Uuid::now_v7().to_string();
        let hash: String = tx.query_row(
            "SELECT content_hash FROM articles WHERE id = ?1",
            params![aid],
            |r| r.get(0),
        )?;
        let markdown = v
            .get("markdown")
            .and_then(serde_json::Value::as_str)
            .unwrap_or("");
        let evidence_json = v
            .get("evidence")
            .map(|x| x.to_string())
            .unwrap_or_else(|| "[]".into());
        let assessment_json = v
            .get("assessment")
            .map(|x| x.to_string())
            .unwrap_or_else(|| "{}".into());
        let class_json = v
            .get("classification")
            .map(|x| x.to_string())
            .unwrap_or_else(|| "{}".into());
        let ctx_json = v
            .get("readingContext")
            .map(|x| x.to_string())
            .unwrap_or_else(|| "{}".into());
        let model = v
            .get("modelName")
            .and_then(serde_json::Value::as_str)
            .unwrap_or("");
        // 真实 InsightLens 源字段为 imagesAnalyzed，兼容兜底 imageCount
        let img_count = v
            .get("imagesAnalyzed")
            .or_else(|| v.get("imageCount"))
            .and_then(serde_json::Value::as_i64)
            .unwrap_or(0);
        if let Some(eid) = lookup_map(tx, "analysis", &sid)? {
            // 旧版导入漏存图片分析数：仅当确有差异才改写，正常数据重导零写入
            repairs.reports += tx.execute(
                "UPDATE article_analyses SET image_count = ?1 WHERE id = ?2 AND image_count <> ?1",
                params![img_count, &eid],
            )? as u32;
            map.insert(sid, eid);
            stat.reused += 1;
            continue;
        }

        tx.execute(
            "INSERT INTO article_analyses (
                id, article_id, content_hash, mode, reading_verdict, reason, markdown,
                evidence_json, assessment_json, classification_json, reading_context_json,
                model_name, image_count, created_at
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14)",
            params![
                &new_id,
                aid,
                &hash,
                mode,
                &verdict,
                &reason,
                markdown,
                evidence_json,
                assessment_json,
                class_json,
                ctx_json,
                model,
                img_count,
                &ts
            ],
        )?;
        record_map(tx, "analysis", &sid, &new_id, "")?;
        map.insert(sid, new_id);
        stat.inserted += 1;
    }
    Ok((map, stat))
}

fn import_chat_turns(
    src: &Connection,
    tx: &Transaction<'_>,
    article_map: &HashMap<String, String>,
    analysis_map: &HashMap<String, String>,
    repairs: &mut RepairLog,
) -> AppResult<(HashMap<String, String>, ImportEntityStat)> {
    let mut stat = empty_stat("对话记录");
    let mut map = HashMap::new();
    if !src.table_exists(None, "article_chat_turns")? {
        return Ok((map, stat));
    }
    let mut stmt = src.prepare(
        "SELECT id, article_id, content_hash, created_at, document_json FROM article_chat_turns",
    )?;
    for r in stmt.query_map([], |r| {
        Ok((
            r.get::<_, String>(0)?,
            r.get::<_, String>(1)?,
            r.get::<_, String>(2)?,
            r.get::<_, String>(3)?,
            r.get::<_, String>(4)?,
        ))
    })? {
        let (sid, src_aid, orig_hash, ts, doc) = r?;
        stat.read += 1;
        let Some(aid) = article_map.get(&src_aid) else {
            stat.skipped += 1;
            continue;
        };
        // 对齐 Atlas 文章当前指纹，确保迁移后的旧对话能进入同版本连续追问
        let atlas_hash: String = tx.query_row(
            "SELECT content_hash FROM articles WHERE id = ?1",
            params![aid],
            |r| r.get(0),
        )?;
        let v: serde_json::Value = serde_json::from_str(&doc).unwrap_or_default();
        let src_analysis_id = v
            .get("analysisId")
            .and_then(serde_json::Value::as_str)
            .unwrap_or("");
        let mapped_analysis_id = analysis_map
            .get(src_analysis_id)
            .map(String::as_str)
            .unwrap_or("");
        let mapped_refs = remap_references(v.get("references"), article_map);
        if let Some(eid) = lookup_map(tx, "chat_turn", &sid)? {
            // 旧版导入把源库 ID 与多余字段原样写进引文，导致严格反序列化整体失败；
            // 这里按源库重新对齐指纹、关联报告与引文，但只在确有差异时写入
            repairs.reports += tx.execute(
                "UPDATE article_chat_turns
                 SET content_hash = ?1, analysis_id = ?2, references_json = ?3
                 WHERE id = ?4
                   AND (content_hash <> ?1 OR analysis_id <> ?2 OR references_json <> ?3)",
                params![&atlas_hash, mapped_analysis_id, &mapped_refs, &eid],
            )? as u32;
            map.insert(sid, eid);
            stat.reused += 1;
            continue;
        }
        let new_id = Uuid::now_v7().to_string();
        tx.execute(
            "INSERT INTO article_chat_turns (
                id, article_id, content_hash, question, selection_block_id, selection_quote,
                analysis_id, markdown, references_json, context_usage_json, model_name, created_at
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)",
            params![
                &new_id,
                aid,
                &atlas_hash,
                v.get("question")
                    .and_then(serde_json::Value::as_str)
                    .unwrap_or(""),
                v.pointer("/selection/blockId")
                    .and_then(serde_json::Value::as_str)
                    .unwrap_or(""),
                v.pointer("/selection/quote")
                    .and_then(serde_json::Value::as_str)
                    .unwrap_or(""),
                mapped_analysis_id,
                v.get("markdown")
                    .and_then(serde_json::Value::as_str)
                    .unwrap_or(""),
                mapped_refs,
                v.get("contextUsage")
                    .map(|x| x.to_string())
                    .unwrap_or_else(|| "{}".into()),
                v.get("modelName")
                    .and_then(serde_json::Value::as_str)
                    .unwrap_or(""),
                &ts
            ],
        )?;
        record_map(tx, "chat_turn", &sid, &new_id, &orig_hash)?;
        map.insert(sid, new_id);
        stat.inserted += 1;
    }
    Ok((map, stat))
}

fn import_chat_memories(
    src: &Connection,
    tx: &Transaction<'_>,
    article_map: &HashMap<String, String>,
    turn_map: &HashMap<String, String>,
) -> AppResult<ImportEntityStat> {
    let mut stat = empty_stat("对话记忆");
    if !src.table_exists(None, "article_chat_memories")? {
        return Ok(stat);
    }
    let mut stmt = src.prepare(
        "SELECT id, article_id, content_hash, source_turn_id, kind, created_at, updated_at, document_json
         FROM article_chat_memories",
    )?;
    for r in stmt.query_map([], |r| {
        Ok((
            r.get::<_, String>(0)?,
            r.get::<_, String>(1)?,
            r.get::<_, String>(2)?,
            r.get::<_, String>(3)?,
            r.get::<_, String>(4)?,
            r.get::<_, String>(5)?,
            r.get::<_, String>(6)?,
            r.get::<_, String>(7)?,
        ))
    })? {
        let (sid, src_aid, hash, src_tid, kind, c_ts, u_ts, doc) = r?;
        stat.read += 1;
        if lookup_map(tx, "chat_memory", &sid)?.is_some() {
            stat.reused += 1;
            continue;
        }
        let (Some(aid), Some(tid)) = (article_map.get(&src_aid), turn_map.get(&src_tid)) else {
            stat.skipped += 1;
            continue;
        };
        let atlas_hash: String = tx.query_row(
            "SELECT content_hash FROM articles WHERE id = ?1",
            params![aid],
            |r| r.get(0),
        )?;
        let v: serde_json::Value = serde_json::from_str(&doc).unwrap_or_default();
        let content = v
            .get("content")
            .and_then(serde_json::Value::as_str)
            .unwrap_or("");
        let new_id = Uuid::now_v7().to_string();
        if tx.execute(
            "INSERT OR IGNORE INTO article_chat_memories (id, article_id, content_hash, source_turn_id, kind, content, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            params![&new_id, aid, &atlas_hash, tid, &kind, content, &c_ts, &u_ts],
        )? > 0 {
            record_map(tx, "chat_memory", &sid, &new_id, &hash)?;
            stat.inserted += 1;
        } else {
            stat.reused += 1;
        }
    }
    Ok(stat)
}

fn import_research_reports(
    src: &Connection,
    tx: &Transaction<'_>,
    article_map: &HashMap<String, String>,
    repairs: &mut RepairLog,
) -> AppResult<ImportEntityStat> {
    let mut stat = empty_stat("研究报告");
    if !src.table_exists(None, "research_reports")? {
        return Ok(stat);
    }
    let mut stmt =
        src.prepare("SELECT id, kind, question, created_at, document_json FROM research_reports")?;
    for r in stmt.query_map([], |r| {
        Ok((
            r.get::<_, String>(0)?,
            r.get::<_, String>(1)?,
            r.get::<_, String>(2)?,
            r.get::<_, String>(3)?,
            r.get::<_, String>(4)?,
        ))
    })? {
        let (sid, kind, q, ts, doc) = r?;
        stat.read += 1;
        let v: serde_json::Value = serde_json::from_str(&doc).unwrap_or_default();
        let mapped_refs = remap_references(v.get("references"), article_map);
        let article_ids_json = extract_ref_article_ids(&mapped_refs);
        if let Some(eid) = lookup_map(tx, "research", &sid)? {
            // 文章被删除后重导会换新编号：引文必须跟着重映射，否则点击会落到「文章不存在」
            repairs.reports += tx.execute(
                "UPDATE research_reports SET references_json = ?1, article_ids_json = ?2
                 WHERE id = ?3 AND (references_json <> ?1 OR article_ids_json <> ?2)",
                params![&mapped_refs, &article_ids_json, &eid],
            )? as u32;
            stat.reused += 1;
            continue;
        }
        let new_id = Uuid::now_v7().to_string();
        tx.execute(
            "INSERT INTO research_reports (id, kind, question, keywords_json, total_matches, source_count, article_ids_json, markdown, references_json, reading_context_json, model_name, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)",
            params![
                &new_id,
                &kind,
                &q,
                v.get("keywords").map(|x| x.to_string()).unwrap_or_else(|| "[]".into()),
                v.get("totalMatches").and_then(serde_json::Value::as_i64).unwrap_or(0),
                v.get("sourceCount").and_then(serde_json::Value::as_i64).unwrap_or(0),
                article_ids_json,
                v.get("markdown").and_then(serde_json::Value::as_str).unwrap_or(""),
                mapped_refs,
                v.get("readingContext").map(|x| x.to_string()).unwrap_or_else(|| "{}".into()),
                v.get("modelName").and_then(serde_json::Value::as_str).unwrap_or(""),
                &ts,
            ],
        )?;
        record_map(tx, "research", &sid, &new_id, "")?;
        stat.inserted += 1;
    }
    Ok(stat)
}

fn import_reading_notes(
    src: &Connection,
    tx: &Transaction<'_>,
    article_map: &HashMap<String, String>,
    turn_map: &HashMap<String, String>,
) -> AppResult<(ImportedNotes, ImportEntityStat)> {
    let mut stat = empty_stat("阅读笔记");
    let mut notes = ImportedNotes {
        ids: HashMap::new(),
        new_ids: HashSet::new(),
    };
    if !src.table_exists(None, "reading_notes")? {
        return Ok((notes, stat));
    }
    let mut stmt = src.prepare(
        "SELECT id, article_id, content_hash, title, kind, completed, pinned, tags_json, revision, created_at, updated_at, document_json
         FROM reading_notes",
    )?;
    for r in stmt.query_map([], |r| {
        Ok((
            r.get::<_, String>(0)?,
            r.get::<_, String>(1)?,
            r.get::<_, String>(2)?,
            r.get::<_, String>(3)?,
            r.get::<_, String>(4)?,
            r.get::<_, i64>(5)?,
            r.get::<_, i64>(6)?,
            r.get::<_, String>(7)?,
            r.get::<_, i64>(8)?,
            r.get::<_, String>(9)?,
            r.get::<_, String>(10)?,
            r.get::<_, String>(11)?,
        ))
    })? {
        let (sid, src_aid, hash, title, kind, completed, pinned, tags_json, rev, c_ts, u_ts, doc) =
            r?;
        stat.read += 1;
        if let Some(eid) = lookup_map(tx, "note", &sid)? {
            notes.ids.insert(sid, eid);
            stat.reused += 1;
            continue;
        }
        let mapped_aid = article_map.get(&src_aid).map(String::as_str);
        let effective_hash = if let Some(aid) = mapped_aid {
            tx.query_row(
                "SELECT content_hash FROM articles WHERE id = ?1",
                params![aid],
                |r| r.get::<_, String>(0),
            )
            .unwrap_or_else(|_| hash.clone())
        } else {
            hash.clone()
        };
        let v: serde_json::Value = serde_json::from_str(&doc).unwrap_or_default();
        let src_turn_old = v
            .get("sourceTurnId")
            .and_then(serde_json::Value::as_str)
            .unwrap_or("");
        let mapped_turn = turn_map.get(src_turn_old).map(String::as_str).unwrap_or("");
        let content_md = v
            .get("markdown")
            .and_then(serde_json::Value::as_str)
            .unwrap_or("");
        let excerpt = v
            .get("sourceExcerpt")
            .and_then(serde_json::Value::as_str)
            .unwrap_or("");
        let new_id = Uuid::now_v7().to_string();

        tx.execute(
            "INSERT INTO kb_notes (
                id, folder_id, title, content_md, is_favorite, note_kind,
                source_article_id, source_content_hash, source_url, source_title,
                source_block_id, source_turn_id, source_excerpt, source_question,
                tags_json, completed, revision, created_at, updated_at
             ) VALUES (?1, NULL, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18)",
            params![
                &new_id,
                &title,
                content_md,
                pinned,
                &kind,
                mapped_aid,
                &effective_hash,
                v.get("sourceUrl").and_then(serde_json::Value::as_str).unwrap_or(""),
                v.get("sourceTitle").and_then(serde_json::Value::as_str).unwrap_or(""),
                v.get("sourceBlockId").and_then(serde_json::Value::as_str).unwrap_or(""),
                mapped_turn,
                excerpt,
                v.get("sourceQuestion").and_then(serde_json::Value::as_str).unwrap_or(""),
                &tags_json,
                completed,
                rev.max(1),
                &c_ts,
                &u_ts,
            ],
        )?;
        let body = format!("{excerpt}\n{content_md}");
        SearchIndexer::upsert(
            tx,
            SearchDoc {
                entity_type: EntityType::Note,
                entity_id: &new_id,
                project_id: None,
                title: &title,
                updated_at: &u_ts,
                body: &body,
            },
        )?;
        record_map(tx, "note", &sid, &new_id, &hash)?;
        notes.new_ids.insert(new_id.clone());
        notes.ids.insert(sid, new_id);
        stat.inserted += 1;
    }
    Ok((notes, stat))
}

fn import_practice_runs(
    src: &Connection,
    tx: &Transaction<'_>,
    note_map: &HashMap<String, String>,
    article_map: &HashMap<String, String>,
) -> AppResult<ImportEntityStat> {
    let mut stat = empty_stat("实践记录");
    if !src.table_exists(None, "practice_runs")? {
        return Ok(stat);
    }
    let mut stmt = src.prepare(
        "SELECT id, note_id, status, revision, updated_at, document_json FROM practice_runs",
    )?;
    for r in stmt.query_map([], |r| {
        Ok((
            r.get::<_, String>(0)?,
            r.get::<_, String>(1)?,
            r.get::<_, String>(2)?,
            r.get::<_, i64>(3)?,
            r.get::<_, String>(4)?,
            r.get::<_, String>(5)?,
        ))
    })? {
        let (sid, src_nid, status, rev, ts, doc) = r?;
        stat.read += 1;
        if lookup_map(tx, "practice_run", &sid)?.is_some() {
            stat.reused += 1;
            continue;
        }
        let Some(nid) = note_map.get(&src_nid) else {
            stat.skipped += 1;
            continue;
        };
        let v: serde_json::Value = serde_json::from_str(&doc).unwrap_or_default();
        let src_aid = v
            .get("articleId")
            .and_then(serde_json::Value::as_str)
            .unwrap_or("");
        let mapped_aid = article_map.get(src_aid).map(String::as_str);
        let mapped_hash = if let Some(aid) = mapped_aid {
            tx.query_row(
                "SELECT content_hash FROM articles WHERE id = ?1",
                params![aid],
                |r| r.get::<_, String>(0),
            )
            .unwrap_or_default()
        } else {
            String::new()
        };
        let confirmed = v
            .get("confirmed")
            .and_then(serde_json::Value::as_bool)
            .unwrap_or(false);
        let confirmed_at = v.get("confirmedAt").and_then(serde_json::Value::as_str);
        let new_id = Uuid::now_v7().to_string();
        tx.execute(
            "INSERT INTO practice_runs (id, note_id, source_article_id, source_content_hash, title, environment, steps, expected, actual, evidence, conclusion, status, confirmed, confirmed_at, revision, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?16)",
            params![
                &new_id,
                nid,
                mapped_aid,
                &mapped_hash,
                v.get("title").and_then(serde_json::Value::as_str).unwrap_or("实践记录"),
                v.get("environment").and_then(serde_json::Value::as_str).unwrap_or(""),
                v.get("steps").and_then(serde_json::Value::as_str).unwrap_or(""),
                v.get("expected").and_then(serde_json::Value::as_str).unwrap_or(""),
                v.get("actual").and_then(serde_json::Value::as_str).unwrap_or(""),
                v.get("evidence").and_then(serde_json::Value::as_str).unwrap_or(""),
                v.get("conclusion").and_then(serde_json::Value::as_str).unwrap_or(""),
                &status,
                i64::from(confirmed),
                confirmed_at,
                rev.max(1),
                &ts
            ],
        )?;
        record_map(tx, "practice_run", &sid, &new_id, "")?;
        stat.inserted += 1;
    }
    Ok(stat)
}

fn import_topics(
    src: &Connection,
    tx: &Transaction<'_>,
    article_map: &HashMap<String, String>,
    note_map: &HashMap<String, String>,
    new_article_ids: &HashSet<String>,
    new_note_ids: &HashSet<String>,
) -> AppResult<(HashMap<String, String>, ImportEntityStat)> {
    let mut stat = empty_stat("学习专题");
    let mut map = HashMap::new();
    let mut new_topics = HashSet::new();
    if !src.table_exists(None, "reading_topics")? {
        return Ok((map, stat));
    }
    let mut stmt = src.prepare(
        "SELECT id, title, archived, revision, updated_at, document_json FROM reading_topics",
    )?;
    for r in stmt.query_map([], |r| {
        Ok((
            r.get::<_, String>(0)?,
            r.get::<_, String>(1)?,
            r.get::<_, i64>(2)?,
            r.get::<_, i64>(3)?,
            r.get::<_, String>(4)?,
            r.get::<_, String>(5)?,
        ))
    })? {
        let (sid, title, archived, rev, ts, doc) = r?;
        stat.read += 1;
        if let Some(eid) = lookup_map(tx, "topic", &sid)? {
            map.insert(sid, eid);
            stat.reused += 1;
            continue;
        }
        let v: serde_json::Value = serde_json::from_str(&doc).unwrap_or_default();
        let goal = v
            .get("goal")
            .and_then(serde_json::Value::as_str)
            .unwrap_or("");
        let desc = v
            .get("description")
            .and_then(serde_json::Value::as_str)
            .unwrap_or("");
        let new_id = Uuid::now_v7().to_string();
        tx.execute(
            "INSERT INTO reading_topics (id, title, goal, description, archived, revision, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?7)",
            params![&new_id, &title, goal, desc, archived, rev.max(1), &ts],
        )?;
        let body = format!("{goal}\n{desc}");
        SearchIndexer::upsert(
            tx,
            SearchDoc {
                entity_type: EntityType::Topic,
                entity_id: &new_id,
                project_id: None,
                title: &title,
                updated_at: &ts,
                body: &body,
            },
        )?;
        record_map(tx, "topic", &sid, &new_id, "")?;
        new_topics.insert(new_id.clone());
        map.insert(sid, new_id);
        stat.inserted += 1;
    }

    if src.table_exists(None, "topic_articles")? {
        let mut s = src.prepare("SELECT topic_id, article_id FROM topic_articles")?;
        for r in s.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))? {
            let (st, sa) = r?;
            if let (Some(nt), Some(na)) = (map.get(&st), article_map.get(&sa)) {
                add_topic_member(
                    tx,
                    "topic_articles",
                    "article_id",
                    nt,
                    na,
                    new_topics.contains(nt),
                    new_article_ids.contains(na),
                )?;
            }
        }
    }
    if src.table_exists(None, "topic_notes")? {
        let mut s = src.prepare("SELECT topic_id, note_id FROM topic_notes")?;
        for r in s.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))? {
            let (st, sn) = r?;
            if let (Some(nt), Some(nn)) = (map.get(&st), note_map.get(&sn)) {
                add_topic_member(
                    tx,
                    "topic_notes",
                    "note_id",
                    nt,
                    nn,
                    new_topics.contains(nt),
                    new_note_ids.contains(nn),
                )?;
            }
        }
    }
    Ok((map, stat))
}

/// 补齐专题成员。新专题全量加入；**已有专题只加入本轮新导入的成员**：
/// 旧成员在本轮被复用（不在 new 集合里），用户主动移除过的关系不会被重导恢复。
/// 已有专题的成员确实变化时递增其版本，让历史报告的快照版本可比对。
fn add_topic_member(
    tx: &Transaction<'_>,
    table: &str,
    member_column: &str,
    topic_id: &str,
    member_id: &str,
    topic_is_new: bool,
    member_is_new: bool,
) -> AppResult<()> {
    if !topic_is_new && !member_is_new {
        return Ok(());
    }
    let now = now_utc_rfc3339();
    // 表名与列名来自上方调用点的字面量常量，成员 ID 才走参数绑定
    let inserted = tx.execute(
        &format!(
            "INSERT OR IGNORE INTO {table} (topic_id, {member_column}, added_at)
             VALUES (?1, ?2, ?3)"
        ),
        params![topic_id, member_id, &now],
    )?;
    if inserted > 0 && !topic_is_new {
        tx.execute(
            "UPDATE reading_topics SET revision = revision + 1, updated_at = ?1 WHERE id = ?2",
            params![&now, topic_id],
        )?;
    }
    Ok(())
}

fn import_topic_reports(
    src: &Connection,
    tx: &Transaction<'_>,
    topic_map: &HashMap<String, String>,
    article_map: &HashMap<String, String>,
    note_map: &HashMap<String, String>,
    repairs: &mut RepairLog,
) -> AppResult<ImportEntityStat> {
    let mut stat = empty_stat("专题报告");
    if !src.table_exists(None, "topic_reports")? {
        return Ok(stat);
    }
    let mut stmt = src.prepare(
        "SELECT id, topic_id, kind, article_id, created_at, document_json FROM topic_reports",
    )?;
    for r in stmt.query_map([], |r| {
        Ok((
            r.get::<_, String>(0)?,
            r.get::<_, String>(1)?,
            r.get::<_, String>(2)?,
            r.get::<_, String>(3)?,
            r.get::<_, String>(4)?,
            r.get::<_, String>(5)?,
        ))
    })? {
        let (sid, src_tid, kind, src_aid, ts, doc) = r?;
        stat.read += 1;
        let Some(tid) = topic_map.get(&src_tid) else {
            stat.skipped += 1;
            continue;
        };
        let mapped_aid = article_map.get(&src_aid).map(String::as_str).unwrap_or("");
        let v: serde_json::Value = serde_json::from_str(&doc).unwrap_or_default();
        let mapped_refs = remap_references(v.get("references"), article_map);
        let mapped_notes: Vec<String> = v
            .get("usedNoteIds")
            .and_then(serde_json::Value::as_array)
            .map(|arr| {
                arr.iter()
                    .filter_map(|x| x.as_str())
                    .filter_map(|old| note_map.get(old).cloned())
                    .collect()
            })
            .or_else(|| {
                v.get("notes")
                    .and_then(serde_json::Value::as_array)
                    .map(|arr| {
                        arr.iter()
                            .filter_map(|item| item.get("id").and_then(serde_json::Value::as_str))
                            .filter_map(|old| note_map.get(old).cloned())
                            .collect()
                    })
            })
            .unwrap_or_default();
        let snap_rev = v
            .pointer("/topic/revision")
            .or_else(|| v.get("snapshotRevision"))
            .and_then(serde_json::Value::as_i64)
            .unwrap_or(1)
            .max(1);
        let mapped_priors = remap_priors(v.get("priors"), article_map);
        let mapped_notes = serde_json::to_string(&mapped_notes)
            .map_err(|e| AppError::Internal(format!("写入专题报告引用失败：{e}")))?;
        if let Some(eid) = lookup_map(tx, "topic_report", &sid)? {
            // 与研究报告同理：引文、前置文章与笔记引用都按当前编号重映射，快照版本对齐源库
            repairs.reports += tx.execute(
                "UPDATE topic_reports
                 SET article_id = ?1, references_json = ?2, prior_articles_json = ?3,
                     used_note_ids_json = ?4, snapshot_revision = ?5
                 WHERE id = ?6
                   AND (article_id <> ?1 OR references_json <> ?2 OR prior_articles_json <> ?3
                        OR used_note_ids_json <> ?4 OR snapshot_revision <> ?5)",
                params![
                    mapped_aid,
                    &mapped_refs,
                    &mapped_priors,
                    &mapped_notes,
                    snap_rev,
                    &eid
                ],
            )? as u32;
            stat.reused += 1;
            continue;
        }
        let new_id = Uuid::now_v7().to_string();
        tx.execute(
            "INSERT INTO topic_reports (id, topic_id, kind, article_id, question, markdown, references_json, findings_json, prior_articles_json, used_note_ids_json, reading_context_json, snapshot_revision, model_name, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14)",
            params![
                &new_id,
                tid,
                &kind,
                mapped_aid,
                v.get("question").and_then(serde_json::Value::as_str).unwrap_or(""),
                v.get("markdown").and_then(serde_json::Value::as_str).unwrap_or(""),
                mapped_refs,
                v.get("findings").map(|x| x.to_string()).unwrap_or_else(|| "[]".into()),
                mapped_priors,
                mapped_notes,
                v.get("readingContext").map(|x| x.to_string()).unwrap_or_else(|| "{}".into()),
                snap_rev,
                v.get("modelName").and_then(serde_json::Value::as_str).unwrap_or(""),
                &ts,
            ],
        )?;
        record_map(tx, "topic_report", &sid, &new_id, "")?;
        stat.inserted += 1;
    }
    Ok(stat)
}

fn import_reader_insights(src: &Connection, tx: &Transaction<'_>) -> AppResult<ImportEntityStat> {
    let mut stat = empty_stat("画像建议");
    if !src.table_exists(None, "reader_insights")? {
        return Ok(stat);
    }
    let mut stmt = src.prepare("SELECT id, created_at, document_json FROM reader_insights")?;
    for r in stmt.query_map([], |r| {
        Ok((
            r.get::<_, String>(0)?,
            r.get::<_, String>(1)?,
            r.get::<_, String>(2)?,
        ))
    })? {
        let (sid, ts, doc) = r?;
        stat.read += 1;
        if lookup_map(tx, "insight", &sid)?.is_some() {
            stat.reused += 1;
            continue;
        }
        let v: serde_json::Value = serde_json::from_str(&doc).unwrap_or_default();
        let new_id = Uuid::now_v7().to_string();
        tx.execute(
            "INSERT INTO reader_insights (id, markdown, interests_json, input_snapshot_json, model_name, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![
                &new_id,
                v.get("markdown").and_then(serde_json::Value::as_str).unwrap_or(""),
                v.get("interests").map(|x| x.to_string()).unwrap_or_else(|| "[]".into()),
                v.get("snapshot").map(|x| x.to_string()).unwrap_or_else(|| "{}".into()),
                v.get("modelName").and_then(serde_json::Value::as_str).unwrap_or(""),
                &ts
            ],
        )?;
        record_map(tx, "insight", &sid, &new_id, "")?;
        stat.inserted += 1;
    }
    Ok(stat)
}

/// 规范化历史引文：映射 `articleId` 并剥离源库多余元数据（如 `contentHash`/`title`/`sourceUrl`/`text`），
/// 确保严格契合 Atlas `SourceReference { articleId, blockId, quote, note }` 四字段契约。
fn remap_references(
    raw: Option<&serde_json::Value>,
    article_map: &HashMap<String, String>,
) -> String {
    let Some(arr) = raw.and_then(serde_json::Value::as_array) else {
        return "[]".into();
    };
    let mapped: Vec<serde_json::Value> = arr
        .iter()
        .filter_map(|item| {
            let obj = item.as_object()?;
            let old_aid = obj
                .get("articleId")
                .and_then(serde_json::Value::as_str)
                .unwrap_or("");
            let mapped_aid = article_map
                .get(old_aid)
                .map(String::as_str)
                .unwrap_or(old_aid);
            let block_id = obj
                .get("blockId")
                .and_then(serde_json::Value::as_str)
                .unwrap_or("");
            let quote = obj
                .get("quote")
                .and_then(serde_json::Value::as_str)
                .unwrap_or("");
            let note = obj
                .get("note")
                .and_then(serde_json::Value::as_str)
                .unwrap_or("");
            Some(serde_json::json!({
                "articleId": mapped_aid,
                "blockId": block_id,
                "quote": quote,
                "note": note,
            }))
        })
        .collect();
    serde_json::to_string(&mapped).unwrap_or_else(|_| "[]".into())
}

fn extract_ref_article_ids(mapped_refs_json: &str) -> String {
    let Ok(arr) = serde_json::from_str::<Vec<serde_json::Value>>(mapped_refs_json) else {
        return "[]".into();
    };
    let mut ids: Vec<String> = Vec::new();
    for item in arr {
        if let Some(aid) = item.get("articleId").and_then(serde_json::Value::as_str)
            && !aid.is_empty()
            && !ids.iter().any(|x| x == aid)
        {
            ids.push(aid.to_owned());
        }
    }
    serde_json::to_string(&ids).unwrap_or_else(|_| "[]".into())
}

fn remap_priors(raw: Option<&serde_json::Value>, article_map: &HashMap<String, String>) -> String {
    let Some(arr) = raw.and_then(serde_json::Value::as_array) else {
        return "[]".into();
    };
    let mapped: Vec<serde_json::Value> = arr
        .iter()
        .filter_map(|item| {
            let obj = item.as_object()?;
            let old_aid = obj
                .get("articleId")
                .and_then(serde_json::Value::as_str)
                .unwrap_or("");
            let mapped_aid = article_map
                .get(old_aid)
                .map(String::as_str)
                .unwrap_or(old_aid);
            Some(serde_json::json!({
                "article_id": mapped_aid,
                "title": obj.get("title").and_then(serde_json::Value::as_str).unwrap_or(""),
                "basis": obj.get("basis").and_then(serde_json::Value::as_str).unwrap_or(""),
            }))
        })
        .collect();
    serde_json::to_string(&mapped).unwrap_or_else(|_| "[]".into())
}

fn empty_stat(category: &str) -> ImportEntityStat {
    ImportEntityStat {
        category: category.to_owned(),
        read: 0,
        inserted: 0,
        reused: 0,
        skipped: 0,
        failed: 0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::{event::EventBus, reading_ai::SourceReference};
    use crate::services::reading_service::ReadingService;

    fn sha256_file(path: &Path) -> String {
        let bytes = fs::read(path).expect("read");
        hex::encode(Sha256::digest(&bytes))
    }

    fn one_text(conn: &Connection, sql: &str) -> String {
        conn.query_row(sql, [], |r| r.get(0)).expect("one text row")
    }

    fn one_int(conn: &Connection, sql: &str) -> i64 {
        conn.query_row(sql, [], |r| r.get(0)).expect("one int row")
    }

    fn create_mock_insightlens_db(path: &Path, user_version: i64) {
        let conn = Connection::open(path).expect("create mock db");
        conn.execute_batch(&format!(
            "PRAGMA user_version = {user_version};
            CREATE TABLE articles (id TEXT PRIMARY KEY, title TEXT, author TEXT, source_url TEXT, content_hash TEXT, created_at TEXT, image_count INTEGER, document_json TEXT);
            CREATE TABLE analyses (id TEXT PRIMARY KEY, article_id TEXT, created_at TEXT, verdict TEXT, reason TEXT, document_json TEXT);
            CREATE TABLE favorites (article_id TEXT PRIMARY KEY, created_at TEXT);
            CREATE TABLE article_classifications (article_id TEXT PRIMARY KEY, category TEXT, tags_json TEXT, manual INTEGER);
            CREATE TABLE reading_preferences (id INTEGER PRIMARY KEY, document_json TEXT);
            CREATE TABLE reading_feedback (article_id TEXT PRIMARY KEY, updated_at TEXT, document_json TEXT);
            CREATE TABLE article_chat_turns (id TEXT PRIMARY KEY, article_id TEXT, content_hash TEXT, created_at TEXT, document_json TEXT);
            CREATE TABLE article_chat_memories (id TEXT PRIMARY KEY, article_id TEXT, content_hash TEXT, source_turn_id TEXT, kind TEXT, created_at TEXT, updated_at TEXT, document_json TEXT);
            CREATE TABLE research_reports (id TEXT PRIMARY KEY, kind TEXT, question TEXT, created_at TEXT, document_json TEXT);
            CREATE TABLE reading_notes (id TEXT PRIMARY KEY, article_id TEXT, content_hash TEXT, title TEXT, kind TEXT, completed INTEGER, pinned INTEGER, tags_json TEXT, revision INTEGER, created_at TEXT, updated_at TEXT, document_json TEXT);
            CREATE TABLE article_reading_states (article_id TEXT PRIMARY KEY, status TEXT, updated_at TEXT);
            CREATE TABLE reader_insights (id TEXT PRIMARY KEY, created_at TEXT, document_json TEXT);
            CREATE TABLE reading_topics (id TEXT PRIMARY KEY, title TEXT, archived INTEGER, revision INTEGER, updated_at TEXT, document_json TEXT);
            CREATE TABLE topic_articles (topic_id TEXT, article_id TEXT);
            CREATE TABLE topic_notes (topic_id TEXT, note_id TEXT);
            CREATE TABLE topic_reports (id TEXT PRIMARY KEY, topic_id TEXT, kind TEXT, article_id TEXT, created_at TEXT, document_json TEXT);
            CREATE TABLE practice_runs (id TEXT PRIMARY KEY, note_id TEXT, status TEXT, revision INTEGER, updated_at TEXT, document_json TEXT);
            CREATE TABLE article_tags (article_id TEXT, tag TEXT);"
        ))
        .expect("schema");

        // 1x1 PNG base64
        let png_b64 = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==";
        let data_url = format!("data:image/png;base64,{png_b64}");
        let doc = serde_json::json!({
            "markdown": format!("正文内容 ![图]({data_url})"),
            "blocks": [{ "id": "block_0001", "kind": "paragraph", "text": "正文内容" }],
            "images": [{ "id": "img_1", "url": "https://img.example.com/1.png", "alt": "图", "mime": "image/png", "dataUrl": data_url }]
        });
        conn.execute(
            "INSERT INTO articles VALUES ('il-a1', '旧库文章', '作者', 'https://example.com/old', 'orig-h1', '2026-10-01T00:00:00Z', 1, ?1)",
            params![doc.to_string()],
        )
        .expect("insert art");
        conn.execute(
            "INSERT INTO favorites VALUES ('il-a1', '2026-10-02T00:00:00Z')",
            [],
        )
        .expect("fav");
        conn.execute(
            "INSERT INTO article_classifications VALUES ('il-a1', 'architecture', '[\"Rust\",\"WAL\"]', 1)",
            [],
        )
        .expect("cls");
        conn.execute(
            "INSERT INTO analyses VALUES ('il-an1', 'il-a1', '2026-10-03T00:00:00Z', 'read', '值得读', '{\"markdown\":\"报告正文\",\"imagesAnalyzed\":1}')",
            [],
        )
        .expect("analysis");
        conn.execute(
            "INSERT INTO article_reading_states VALUES ('il-a1', 'read', '2026-10-03T00:00:00Z')",
            [],
        )
        .expect("state");
        conn.execute(
            "INSERT INTO article_chat_turns VALUES ('il-t1', 'il-a1', 'orig-h1', '2026-10-03T00:00:00Z',
                '{\"question\":\"问\",\"markdown\":\"答\",\"analysisId\":\"il-an1\",\"references\":[{\"articleId\":\"il-a1\",\"blockId\":\"block_0001\",\"quote\":\"正文内容\",\"note\":\"依据\"}]}')",
            [],
        )
        .expect("chat turn");
        conn.execute(
            "INSERT INTO research_reports VALUES ('il-r1', 'research', '研究问题', '2026-10-03T00:00:00Z',
                '{\"markdown\":\"研究正文\",\"references\":[{\"articleId\":\"il-a1\",\"blockId\":\"block_0001\",\"quote\":\"正文内容\",\"note\":\"依据\"}]}')",
            [],
        )
        .expect("research");
        conn.execute(
            "INSERT INTO topic_reports VALUES ('il-tr1', 'il-tp1', 'qa', 'il-a1', '2026-10-06T00:00:00Z',
                '{\"question\":\"专题问\",\"markdown\":\"专题答\",\"topic\":{\"revision\":2},\"references\":[{\"articleId\":\"il-a1\",\"blockId\":\"block_0001\",\"quote\":\"正文内容\",\"note\":\"依据\"}]}')",
            [],
        )
        .expect("topic report");
        conn.execute(
            "INSERT INTO reading_preferences VALUES (1, '{\"goal\":\"深入 Rust\"}')",
            [],
        )
        .expect("prefs");
        conn.execute(
            "INSERT INTO reading_notes VALUES ('il-n1', 'il-a1', 'orig-h1', '旧笔记', 'action', 0, 1, '[\"SQLite\"]', 1, '2026-10-04T00:00:00Z', '2026-10-04T00:00:00Z', '{\"markdown\":\"步骤\"}')",
            [],
        )
        .expect("note");
        conn.execute(
            "INSERT INTO practice_runs VALUES ('il-pr1', 'il-n1', 'verified', 1, '2026-10-05T00:00:00Z', '{\"title\":\"验证1\",\"confirmed\":true,\"articleId\":\"il-a1\"}')",
            [],
        )
        .expect("pr");
        conn.execute(
            "INSERT INTO reading_topics VALUES ('il-tp1', '旧专题', 0, 1, '2026-10-06T00:00:00Z', '{\"goal\":\"目标\"}')",
            [],
        )
        .expect("topic");
        conn.execute("INSERT INTO topic_articles VALUES ('il-tp1', 'il-a1')", [])
            .expect("ta");
        conn.execute("INSERT INTO topic_notes VALUES ('il-tp1', 'il-n1')", [])
            .expect("tn");
    }

    #[test]
    fn readonly_import_preserves_source_sha256_converts_images_and_is_idempotent() {
        let dir = std::env::temp_dir().join(format!("atlas-il-import-{}", Uuid::now_v7()));
        fs::create_dir_all(&dir).expect("dir");
        let src_path = dir.join("insightlens.db");
        create_mock_insightlens_db(&src_path, 8);
        let before_sha = sha256_file(&src_path);

        let db = DbHandle::open(&dir.join("atlas")).expect("atlas db");
        let importer = InsightLensImportService::new(db.clone());

        let preview = importer.preview(&src_path).expect("preview");
        assert_eq!(preview.user_version, 8);
        assert!(!preview.warnings.is_empty());

        let res1 = importer.import(&src_path, true).expect("import 1");
        assert_eq!(res1.converted_images, 1);
        assert_eq!(sha256_file(&src_path), before_sha, "源库 SHA-256 不得变化");

        // 验证 v8→v9 回填与图片转相对路径
        db.with_conn(|c| {
            let tag_count: i64 =
                c.query_row("SELECT COUNT(*) FROM article_tags", [], |r| r.get(0))?;
            assert_eq!(tag_count, 2);
            let md: String =
                c.query_row("SELECT markdown FROM articles LIMIT 1", [], |r| r.get(0))?;
            assert!(md.contains("assets/"));
            assert!(!md.contains("data:image/png;base64"));
            Ok::<_, AppError>(())
        })
        .expect("check imported");

        // 第二次重导必须幂等复用零重复
        let res2 = importer.import(&src_path, false).expect("import 2");
        let art_stat2 = res2.stats.iter().find(|s| s.category == "文章").unwrap();
        assert_eq!(art_stat2.inserted, 0);
        assert_eq!(art_stat2.reused, 1);
        assert_eq!(sha256_file(&src_path), before_sha);

        // 用户主动修改状态（如已读改回未读）后重导，必须保留用户状态且不报新增
        let first_aid: String = db
            .with_conn(|c| {
                c.query_row("SELECT id FROM articles LIMIT 1", [], |r| r.get(0))
                    .map_err(AppError::from)
            })
            .expect("aid");
        db.with_conn(|c| {
            c.execute(
                "UPDATE article_reading_states SET status = 'unread' WHERE article_id = ?1",
                params![&first_aid],
            )?;
            Ok::<_, AppError>(())
        })
        .expect("set unread");
        let res3 = importer.import(&src_path, false).expect("import 3");
        let st_stat3 = res3
            .stats
            .iter()
            .find(|s| s.category == "收藏与状态")
            .unwrap();
        assert_eq!(st_stat3.inserted, 0);
        let status_after: String = db
            .with_conn(|c| {
                c.query_row(
                    "SELECT status FROM article_reading_states WHERE article_id = ?1",
                    params![&first_aid],
                    |r| r.get(0),
                )
                .map_err(AppError::from)
            })
            .expect("status");
        assert_eq!(status_after, "unread", "重导不得覆盖用户主动改回的未读状态");

        // 删除已导入文章后重导不得触发外键约束错误
        db.with_conn(|c| {
            c.execute("DELETE FROM articles WHERE id = ?1", params![&first_aid])?;
            Ok::<_, AppError>(())
        })
        .expect("delete imported article");
        let res4 = importer
            .import(&src_path, false)
            .expect("reimport after delete");
        let art_stat4 = res4.stats.iter().find(|s| s.category == "文章").unwrap();
        assert_eq!(art_stat4.inserted, 1);

        // 未知版本必须拒开
        let bad_path = dir.join("future.db");
        create_mock_insightlens_db(&bad_path, 99);
        assert!(importer.preview(&bad_path).is_err());

        let _ = fs::remove_dir_all(&dir);
    }

    /// 复现真实旧归档的残留形态，验证重导就地修复：编号不变、用户修改不被覆盖、
    /// 删除文章后引文跟着新编号走。全程使用模拟库，不依赖本机是否存在真实源库。
    #[test]
    fn reimport_repairs_legacy_rows_in_place_and_keeps_user_changes() {
        let dir = std::env::temp_dir().join(format!("atlas-il-repair-{}", Uuid::now_v7()));
        fs::create_dir_all(&dir).expect("dir");
        let src_path = dir.join("insightlens.db");
        create_mock_insightlens_db(&src_path, 9);
        let db = DbHandle::open(&dir.join("atlas")).expect("atlas db");
        let importer = InsightLensImportService::new(db.clone());

        // 首次导入：源库「已读」必须落在新文章上（回归用例：曾因先建默认未读行而被跳过）
        importer.import(&src_path, true).expect("import 1");
        let (aid, content_hash) = db
            .with_conn(|c| {
                assert_eq!(
                    one_text(c, "SELECT status FROM article_reading_states"),
                    "read"
                );
                Ok::<_, AppError>((
                    one_text(c, "SELECT id FROM articles"),
                    one_text(c, "SELECT content_hash FROM articles"),
                ))
            })
            .expect("first import state");

        // 模拟旧版 Atlas 写出的残留（形态取自真实旧归档）
        let legacy_refs = r#"[{"articleId":"il-a1","blockId":"block_0001","quote":"正文内容","note":"依据","contentHash":"x","title":"多余字段"}]"#;
        db.with_conn(|c| {
            let rel = one_text(c, "SELECT rel_path FROM article_images");
            c.execute(
                "UPDATE articles SET markdown = replace(markdown, ?1, 'insightlens-image:img_1')",
                params![rel],
            )?;
            c.execute("UPDATE article_analyses SET image_count = 0", [])?;
            c.execute(
                "UPDATE article_chat_turns
                 SET analysis_id = '', content_hash = 'stale', references_json = ?1",
                params![legacy_refs],
            )?;
            c.execute(
                "UPDATE research_reports SET article_ids_json = '[]', references_json = ?1",
                params![legacy_refs],
            )?;
            c.execute(
                "UPDATE topic_reports SET snapshot_revision = 1, references_json = ?1",
                params![legacy_refs],
            )?;
            Ok::<_, AppError>(())
        })
        .expect("simulate legacy rows");

        let repaired = importer.import(&src_path, false).expect("import 2");
        assert!(
            repaired
                .warnings
                .iter()
                .any(|w| w.contains("已就地修复 5 条记录")),
            "应报告修复了文章/报告/问答/研究/专题共 5 条: {:?}",
            repaired.warnings
        );
        db.with_conn(|c| {
            let md = one_text(c, "SELECT markdown FROM articles");
            assert!(
                md.contains("assets/") && !md.contains("insightlens-image:"),
                "{md}"
            );
            // 只改图片地址不产生新版本：指纹与所有编号都保持不变
            assert_eq!(
                one_text(c, "SELECT content_hash FROM articles"),
                content_hash
            );
            assert_eq!(one_text(c, "SELECT id FROM articles"), aid);
            assert_eq!(one_int(c, "SELECT image_count FROM article_analyses"), 1);
            let refs: Vec<SourceReference> =
                serde_json::from_str(&one_text(c, "SELECT references_json FROM research_reports"))
                    .expect("严格四字段反序列化");
            assert_eq!(refs.len(), 1);
            assert_eq!(
                (refs[0].article_id.as_str(), refs[0].block_id.as_str()),
                (aid.as_str(), "block_0001")
            );
            assert_eq!(
                one_text(c, "SELECT article_ids_json FROM research_reports"),
                format!("[\"{aid}\"]")
            );
            let (linked, same_hash): (String, bool) = c.query_row(
                "SELECT t.analysis_id, t.content_hash = a.content_hash
                 FROM article_chat_turns t JOIN articles a ON a.id = t.article_id",
                [],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )?;
            assert!(same_hash, "问答指纹须对齐文章当前指纹");
            assert_eq!(
                linked,
                one_text(c, "SELECT id FROM article_analyses"),
                "问答须关联到对应报告"
            );
            assert_eq!(one_int(c, "SELECT snapshot_revision FROM topic_reports"), 2);
            Ok::<_, AppError>(())
        })
        .expect("verify repaired rows");

        // 数据正常后再重导：幂等，不再产生修复写入与提示
        let clean = importer.import(&src_path, false).expect("import 3");
        assert!(
            !clean.warnings.iter().any(|w| w.contains("就地修复")),
            "{:?}",
            clean.warnings
        );

        // 删除文章：级联移出专题必须递增专题版本（成员变了，历史报告快照才可比对）
        ReadingService::new(db.clone(), EventBus::new())
            .delete_article(&aid)
            .expect("delete article");
        assert_eq!(
            db.with_conn(|c| Ok::<_, AppError>(one_int(c, "SELECT revision FROM reading_topics")))
                .expect("revision"),
            2,
            "删除成员文章后专题版本应递增"
        );

        // 删除后重导：文章换新编号，研究报告引文必须跟着指向新编号且片段可定位
        importer.import(&src_path, false).expect("import 4");
        db.with_conn(|c| {
            let new_aid = one_text(c, "SELECT id FROM articles");
            assert_ne!(new_aid, aid, "被删除的文章重导会获得新编号");
            let refs: Vec<SourceReference> =
                serde_json::from_str(&one_text(c, "SELECT references_json FROM research_reports"))
                    .expect("parse refs");
            assert_eq!(refs[0].article_id, new_aid, "引文须跟随新编号");
            let block_exists: bool = c.query_row(
                "SELECT EXISTS(SELECT 1 FROM article_blocks WHERE article_id = ?1 AND block_id = ?2)",
                params![new_aid, refs[0].block_id],
                |r| r.get(0),
            )?;
            assert!(block_exists, "引文片段须能在新文章中定位");
            // 重导回来的文章属于「本轮新文章」：重新加入来源专题并递增版本
            assert_eq!(one_int(c, "SELECT COUNT(*) FROM topic_articles"), 1);
            assert_eq!(one_int(c, "SELECT revision FROM reading_topics"), 3);
            Ok::<_, AppError>(())
        })
        .expect("verify refs follow reimported article");

        // 用户主动改回未读并把文章移出专题：之后任何重导都不得覆盖这两项修改
        db.with_conn(|c| {
            c.execute("UPDATE article_reading_states SET status = 'unread'", [])?;
            c.execute("DELETE FROM topic_articles", [])?;
            Ok::<_, AppError>(())
        })
        .expect("user edits");
        importer.import(&src_path, false).expect("import 5");
        db.with_conn(|c| {
            assert_eq!(
                one_text(c, "SELECT status FROM article_reading_states"),
                "unread"
            );
            assert_eq!(
                one_int(c, "SELECT COUNT(*) FROM topic_articles"),
                0,
                "不得恢复用户移出的成员"
            );
            assert_eq!(
                one_int(c, "SELECT revision FROM reading_topics"),
                3,
                "成员未变则版本不变"
            );
            Ok::<_, AppError>(())
        })
        .expect("verify user changes kept");

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn real_insightlens_db_copy_imports_all_images_refs_and_links_when_present() {
        let real_src = Path::new(r"D:\desktop\jobs\projects\InsightLens\data\insightlens.db");
        if !real_src.is_file() {
            return;
        }
        let dir = std::env::temp_dir().join(format!("atlas-real-il-{}", Uuid::now_v7()));
        fs::create_dir_all(&dir).expect("dir");
        let src_copy = dir.join("insightlens.db");
        fs::copy(real_src, &src_copy).expect("copy real db");
        let before_sha = sha256_file(&src_copy);

        let db = DbHandle::open(&dir.join("atlas")).expect("atlas db");
        let importer = InsightLensImportService::new(db.clone());
        let res = importer.import(&src_copy, true).expect("import real copy");
        assert_eq!(sha256_file(&src_copy), before_sha, "源库副本 SHA-256 不变");
        assert!(
            res.failures.is_empty(),
            "不应有转换失败: {:?}",
            res.failures
        );

        db.with_conn(|c| {
            let unmapped_imgs: i64 = c.query_row(
                "SELECT COUNT(*) FROM articles WHERE markdown LIKE '%insightlens-image:%'",
                [],
                |r| r.get(0),
            )?;
            assert_eq!(unmapped_imgs, 0, "全部 insightlens-image: 引用必须已转换");

            let img_counts_sum: i64 = c.query_row(
                "SELECT COALESCE(SUM(image_count), 0) FROM article_analyses",
                [],
                |r| r.get(0),
            )?;
            assert_eq!(img_counts_sum, 57, "分析图片数合计须对齐源库 57");

            let linked_turns: i64 = c.query_row(
                "SELECT COUNT(*) FROM article_chat_turns WHERE analysis_id <> ''",
                [],
                |r| r.get(0),
            )?;
            assert_eq!(linked_turns, 2, "历史问答应关联到对应的新分析报告 ID");

            let valid_hash_turns: i64 = c.query_row(
                "SELECT COUNT(*) FROM article_chat_turns t JOIN articles a ON a.id = t.article_id WHERE t.content_hash = a.content_hash",
                [],
                |r| r.get(0),
            )?;
            assert_eq!(valid_hash_turns, 2, "历史问答指纹须对齐 Atlas 文章指纹");

            let chat_refs: usize = {
                let mut s = c.prepare("SELECT references_json FROM article_chat_turns")?;
                let mut total = 0usize;
                for r in s.query_map([], |r| r.get::<_, String>(0))? {
                    let v: Vec<crate::domain::reading_ai::SourceReference> =
                        serde_json::from_str(&r?).expect("strict SourceReference parse");
                    total += v.len();
                }
                total
            };
            assert_eq!(chat_refs, 5, "历史问答 5 条引文应全部可读");

            let research_refs: usize = {
                let mut s = c.prepare("SELECT references_json FROM research_reports")?;
                let mut total = 0usize;
                for r in s.query_map([], |r| r.get::<_, String>(0))? {
                    let v: Vec<crate::domain::reading_ai::SourceReference> =
                        serde_json::from_str(&r?).expect("strict SourceReference parse");
                    total += v.len();
                }
                total
            };
            assert_eq!(research_refs, 9, "历史研究 9 条引文应全部可读");

            let (topic_rev, topic_refs): (i64, usize) = c.query_row(
                "SELECT snapshot_revision, references_json FROM topic_reports LIMIT 1",
                [],
                |r| {
                    let rev: i64 = r.get(0)?;
                    let raw: String = r.get(1)?;
                    let v: Vec<crate::domain::reading_ai::SourceReference> =
                        serde_json::from_str(&raw).expect("strict SourceReference parse");
                    Ok((rev, v.len()))
                },
            )?;
            assert_eq!(topic_rev, 2, "专题快照版本须保留源版本 2");
            assert_eq!(topic_refs, 12, "专题报告 12 条引文应全部可读");
            Ok::<_, AppError>(())
        })
        .expect("verify real migrated db");

        let (article_id, topic_id, member_id) = db
            .with_conn(|c| {
                let article_id: String = c.query_row(
                    "SELECT article_id FROM article_reading_states WHERE status = 'read'",
                    [],
                    |r| r.get(0),
                )?;
                let (topic_id, member_id) = c.query_row(
                    "SELECT topic_id, article_id FROM topic_articles LIMIT 1",
                    [],
                    |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)),
                )?;
                c.execute(
                    "UPDATE article_reading_states SET status = 'unread' WHERE article_id = ?1",
                    [&article_id],
                )?;
                c.execute(
                    "DELETE FROM topic_articles WHERE topic_id = ?1 AND article_id = ?2",
                    params![&topic_id, &member_id],
                )?;
                Ok::<_, AppError>((article_id, topic_id, member_id))
            })
            .expect("首次导入应保留已读状态");
        importer.import(&src_copy, false).expect("再次导入");
        db.with_conn(|c| {
            let (status, member_restored): (String, bool) = c.query_row(
                "SELECT status, EXISTS(SELECT 1 FROM topic_articles
                   WHERE topic_id = ?2 AND article_id = ?3)
                 FROM article_reading_states WHERE article_id = ?1",
                params![&article_id, &topic_id, &member_id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )?;
            assert_eq!(status, "unread");
            assert!(!member_restored);
            Ok::<_, AppError>(())
        })
        .expect("再次导入应保留阅读状态与专题成员修改");
        assert_eq!(sha256_file(&src_copy), before_sha);

        let _ = fs::remove_dir_all(&dir);
    }
}
