//! 本地图片资产管理：SHA-256 内容寻址去重、相对路径引用提取与孤儿图片清理。

use std::{
    collections::HashSet,
    fs,
    path::{Path, PathBuf},
};

use rusqlite::{Connection, OpenFlags};
use serde::Serialize;
use sha2::{Digest, Sha256};

use crate::db::{DbHandle, backup::Slot};
use crate::domain::error::{AppError, AppResult};

/// 本地图片目录名，位于 `$APPDATA/assets/`。
pub const ASSET_DIR_NAME: &str = "assets";
/// 单张图片大小上限（20 MB）。
const MAX_IMAGE_BYTES: usize = 20 * 1024 * 1024;
const ALLOWED_EXTS: &[&str] = &["png", "jpg", "jpeg", "webp", "gif"];

/// 未被任何 Markdown 字段引用的孤儿图片信息。
#[derive(Debug, Clone, PartialEq, Serialize, specta::Type)]
pub struct OrphanAsset {
    pub rel_path: String,
    pub size_bytes: f64,
}

/// 孤儿图片清理结果。
#[derive(Debug, Clone, PartialEq, Serialize, specta::Type)]
pub struct OrphanCleanupResult {
    pub deleted_count: u32,
    pub reclaimed_bytes: f64,
    pub deleted_paths: Vec<String>,
}

pub struct AssetService {
    db: DbHandle,
}

impl AssetService {
    pub fn new(db: DbHandle) -> Self {
        Self { db }
    }

    pub fn assets_dir(&self) -> PathBuf {
        self.db.data_dir().join(ASSET_DIR_NAME)
    }

    /// 校验图片格式与大小，按 SHA-256 哈希去重写入 `$APPDATA/assets/<hash>.<ext>`，返回相对路径。
    pub fn save_image(&self, bytes: &[u8], ext_hint: Option<&str>) -> AppResult<String> {
        if bytes.is_empty() {
            return Err(AppError::Validation("图片内容不能为空".into()));
        }
        if bytes.len() > MAX_IMAGE_BYTES {
            return Err(AppError::Validation("单张图片不能超过 20 MB".into()));
        }
        let ext = detect_image_ext(bytes, ext_hint)?;
        let hash = hex::encode(Sha256::digest(bytes));
        let filename = format!("{hash}.{ext}");
        let dir = self.assets_dir();
        fs::create_dir_all(&dir)
            .map_err(|err| AppError::Internal(format!("创建图片目录失败: {err}")))?;
        let target = dir.join(&filename);

        if !target.exists() {
            let staging = dir.join(format!("{filename}.tmp"));
            fs::write(&staging, bytes)
                .map_err(|err| AppError::Internal(format!("写入临时图片失败: {err}")))?;
            if let Err(err) = fs::rename(&staging, &target) {
                let _ = fs::remove_file(&staging);
                return Err(AppError::Internal(format!("落盘图片失败: {err}")));
            }
        }
        Ok(format!("{ASSET_DIR_NAME}/{filename}"))
    }

    /// 校验图片格式与自定义大小上限，按 SHA-256 去重写入 `$APPDATA/assets/<hash>.<ext>`，
    /// 返回 `(rel_path, mime, created_new)`；`created_new` 仅在本次新建磁盘文件时为 `true`，
    /// 供事务回滚安全清理而不误删既有共享图片。
    pub(crate) fn save_image_checked(
        &self,
        bytes: &[u8],
        ext_hint: Option<&str>,
        max_bytes: usize,
        max_pixels: u64,
    ) -> AppResult<(String, &'static str, bool)> {
        if bytes.is_empty() {
            return Err(AppError::Validation("图片内容不能为空".into()));
        }
        if bytes.len() > max_bytes {
            return Err(AppError::Validation(format!(
                "单张图片不能超过 {} MB",
                max_bytes / (1024 * 1024)
            )));
        }
        let ext = detect_image_ext(bytes, ext_hint)?;
        if ext == "gif" {
            validate_single_frame_gif(bytes, max_pixels).map_err(AppError::Validation)?;
        } else {
            check_image_dimensions(ext, bytes, max_pixels).map_err(AppError::Validation)?;
        }
        let mime = match ext {
            "png" => "image/png",
            "jpg" | "jpeg" => "image/jpeg",
            "webp" => "image/webp",
            "gif" => "image/gif",
            _ => return Err(AppError::Validation("不支持的图片格式".into())),
        };
        let hash = hex::encode(Sha256::digest(bytes));
        let filename = format!("{hash}.{ext}");
        let dir = self.assets_dir();
        fs::create_dir_all(&dir)
            .map_err(|err| AppError::Internal(format!("创建图片目录失败: {err}")))?;
        let target = dir.join(&filename);
        let mut created_new = false;
        if !target.exists() {
            let staging = dir.join(format!("{filename}.tmp"));
            fs::write(&staging, bytes)
                .map_err(|err| AppError::Internal(format!("写入临时图片失败: {err}")))?;
            if let Err(err) = fs::rename(&staging, &target) {
                let _ = fs::remove_file(&staging);
                return Err(AppError::Internal(format!("落盘图片失败: {err}")));
            }
            created_new = true;
        }
        Ok((format!("{ASSET_DIR_NAME}/{filename}"), mime, created_new))
    }

    /// 扫描当前数据库和保留快照均未引用的图片。
    pub fn scan_orphans(&self) -> AppResult<Vec<OrphanAsset>> {
        let dir = self.assets_dir();
        if !dir.is_dir() {
            return Ok(Vec::new());
        }
        let referenced = self.referenced_assets()?;
        list_orphan_files(&dir, &referenced)
    }

    /// 清理当前数据库和保留快照均未引用的图片。
    pub fn cleanup_orphans(&self) -> AppResult<OrphanCleanupResult> {
        let dir = self.assets_dir();
        if !dir.is_dir() {
            return Ok(OrphanCleanupResult {
                deleted_count: 0,
                reclaimed_bytes: 0.0,
                deleted_paths: Vec::new(),
            });
        }
        let referenced = self.referenced_assets()?;
        let orphans = list_orphan_files(&dir, &referenced)?;
        let mut deleted_paths = Vec::new();
        let mut reclaimed_bytes = 0.0_f64;

        for orphan in orphans {
            let filename = match orphan.rel_path.strip_prefix("assets/") {
                Some(name) if is_safe_single_segment(name) => name,
                _ => continue,
            };
            let full_path = dir.join(filename);
            if full_path.is_file() {
                fs::remove_file(&full_path)
                    .map_err(|err| AppError::Internal(format!("删除孤儿图片失败: {err}")))?;
                reclaimed_bytes += orphan.size_bytes;
                deleted_paths.push(orphan.rel_path);
            }
        }
        Ok(OrphanCleanupResult {
            deleted_count: deleted_paths.len() as u32,
            reclaimed_bytes,
            deleted_paths,
        })
    }

    fn referenced_assets(&self) -> AppResult<HashSet<String>> {
        let mut paths = HashSet::new();
        self.db
            .with_conn(|conn| collect_referenced_assets(conn, &mut paths))?;
        let backups = self.db.backups();
        for slot in Slot::ALL {
            for path in backups.list(slot)? {
                let checked = Connection::open_with_flags(&path, OpenFlags::SQLITE_OPEN_READ_ONLY)
                    .map_err(AppError::from)
                    .and_then(|conn| collect_referenced_assets(&conn, &mut paths));
                checked.map_err(|err| {
                    AppError::Internal(format!("无法检查快照 {} 的图片引用: {err}", path.display()))
                })?;
            }
        }
        Ok(paths)
    }
}

/// 判断是否为允许的单个文件名片段（无路径分隔符、不含 `..`）。
pub fn is_safe_single_segment(name: &str) -> bool {
    !name.is_empty()
        && !name.contains('/')
        && !name.contains('\\')
        && !name.contains("..")
        && !name.contains(':')
}

/// 校验扩展名是否在图片白名单内。
pub fn is_allowed_image_ext(ext: &str) -> bool {
    ALLOWED_EXTS.contains(&ext.to_ascii_lowercase().as_str())
}

/// 从 Markdown 文本中提取所有合法的相对路径引用 `assets/<64位hex>.<ext>`（去重并保持首次出现顺序）。
pub fn extract_asset_refs(text: &str) -> Vec<String> {
    let mut refs = Vec::new();
    let mut seen = HashSet::new();
    let bytes = text.as_bytes();
    let marker = b"assets/";
    let mut idx = 0;

    while idx + marker.len() < bytes.len() {
        if &bytes[idx..idx + marker.len()] != marker {
            idx += 1;
            continue;
        }
        // 拒绝前接 URL 或路径段（如 `https://x/assets/...` 或 `../assets/...`）
        if idx > 0 {
            let prev = bytes[idx - 1];
            if prev.is_ascii_alphanumeric()
                || matches!(prev, b'/' | b'\\' | b'.' | b':' | b'_' | b'-')
            {
                idx += marker.len();
                continue;
            }
        }
        let hash_start = idx + marker.len();
        let hash_end = hash_start + 64;
        if hash_end + 2 > bytes.len() {
            break;
        }
        let hash_slice = &bytes[hash_start..hash_end];
        if !hash_slice
            .iter()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(b))
        {
            idx += marker.len();
            continue;
        }
        if bytes[hash_end] != b'.' {
            idx += marker.len();
            continue;
        }
        let ext_start = hash_end + 1;
        let mut ext_end = ext_start;
        while ext_end < bytes.len() && bytes[ext_end].is_ascii_alphanumeric() {
            ext_end += 1;
        }
        let ext = &text[ext_start..ext_end];
        if is_allowed_image_ext(ext) {
            let rel = text[idx..ext_end].to_owned();
            if seen.insert(rel.clone()) {
                refs.push(rel);
            }
        }
        idx = ext_end;
    }
    refs
}

/// 优先按魔数识别真实图片格式；魔数不匹配时拒绝（防止把任意脚本伪装成图片扩展名）。
fn detect_image_ext(bytes: &[u8], _ext_hint: Option<&str>) -> AppResult<&'static str> {
    if bytes.starts_with(&[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]) {
        return Ok("png");
    }
    if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        return Ok("jpg");
    }
    if bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a") {
        return Ok("gif");
    }
    if bytes.len() >= 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        return Ok("webp");
    }
    Err(AppError::Validation(
        "不支持的图片格式，仅支持 PNG / JPEG / WebP / GIF".into(),
    ))
}

/// 校验 GIF 文件头与帧数：仅允许单帧静态 GIF，并检查每一帧的宽高与像素上限（防图片炸弹）。
pub(crate) fn validate_single_frame_gif(bytes: &[u8], max_pixels: u64) -> Result<(), String> {
    if bytes.len() < 14 || (!bytes.starts_with(b"GIF87a") && !bytes.starts_with(b"GIF89a")) {
        return Err("无效的 GIF 文件头".into());
    }
    let width = u64::from(u16::from_le_bytes([bytes[6], bytes[7]]));
    let height = u64::from(u16::from_le_bytes([bytes[8], bytes[9]]));
    if width == 0 || height == 0 || width.saturating_mul(height) > max_pixels {
        return Err("GIF 图片尺寸异常或超过像素上限".into());
    }
    let mut pos = 13usize;
    let packed = bytes[10];
    if packed & 0x80 != 0 {
        let gct_size = 3usize << ((packed & 0x07) + 1);
        pos = pos.saturating_add(gct_size);
    }
    let mut frames = 0usize;
    while pos < bytes.len() {
        match bytes[pos] {
            0x3B => break,
            0x21 => {
                // 扩展块：跳过 label 与全部 sub-blocks
                pos = pos.saturating_add(2);
                while pos < bytes.len() {
                    let sub_len = usize::from(bytes[pos]);
                    pos = pos.saturating_add(1);
                    if sub_len == 0 {
                        break;
                    }
                    pos = pos.saturating_add(sub_len);
                }
            }
            0x2C => {
                frames += 1;
                if frames > 1 {
                    return Err("暂不支持动态 GIF 图片".into());
                }
                if pos + 10 > bytes.len() {
                    return Err("GIF 图像描述符截断".into());
                }
                let fw = u64::from(u16::from_le_bytes([bytes[pos + 5], bytes[pos + 6]]));
                let fh = u64::from(u16::from_le_bytes([bytes[pos + 7], bytes[pos + 8]]));
                if fw == 0 || fh == 0 || fw.saturating_mul(fh) > max_pixels {
                    return Err("GIF 帧尺寸异常或超过像素上限".into());
                }
                let ipacked = bytes[pos + 9];
                pos = pos.saturating_add(10);
                if ipacked & 0x80 != 0 {
                    let lct_size = 3usize << ((ipacked & 0x07) + 1);
                    pos = pos.saturating_add(lct_size);
                }
                // LZW minimum code size
                pos = pos.saturating_add(1);
                while pos < bytes.len() {
                    let sub_len = usize::from(bytes[pos]);
                    pos = pos.saturating_add(1);
                    if sub_len == 0 {
                        break;
                    }
                    pos = pos.saturating_add(sub_len);
                }
            }
            _ => break,
        }
    }
    if frames != 1 {
        return Err("GIF 图片缺少有效静态帧或包含多帧动画".into());
    }
    Ok(())
}

/// 读取 PNG/JPEG/WebP 头部宽高，校验像素总数未超 `max_pixels`。
pub(crate) fn check_image_dimensions(
    ext: &str,
    bytes: &[u8],
    max_pixels: u64,
) -> Result<(), String> {
    let dims: Option<(u64, u64)> = match ext {
        "png" if bytes.len() >= 24 && &bytes[12..16] == b"IHDR" => {
            let w = u64::from(u32::from_be_bytes([
                bytes[16], bytes[17], bytes[18], bytes[19],
            ]));
            let h = u64::from(u32::from_be_bytes([
                bytes[20], bytes[21], bytes[22], bytes[23],
            ]));
            Some((w, h))
        }
        "jpg" | "jpeg" => parse_jpeg_dimensions(bytes),
        "webp" => parse_webp_dimensions(bytes),
        _ => None,
    };
    if let Some((w, h)) = dims
        && (w == 0 || h == 0 || w.saturating_mul(h) > max_pixels)
    {
        return Err(format!("图片尺寸 ({w}×{h}) 异常或超过像素上限"));
    }
    Ok(())
}

fn parse_jpeg_dimensions(bytes: &[u8]) -> Option<(u64, u64)> {
    if bytes.len() < 4 || bytes[0] != 0xFF || bytes[1] != 0xD8 {
        return None;
    }
    let mut i = 2usize;
    while i + 3 < bytes.len() {
        if bytes[i] != 0xFF {
            i += 1;
            continue;
        }
        while i < bytes.len() && bytes[i] == 0xFF {
            i += 1;
        }
        if i >= bytes.len() {
            return None;
        }
        let marker = bytes[i];
        i += 1;
        if marker == 0xD9 || marker == 0xDA {
            return None;
        }
        if (0xD0..=0xD7).contains(&marker) || marker == 0x01 {
            continue;
        }
        if i + 2 > bytes.len() {
            return None;
        }
        let seg_len = usize::from(u16::from_be_bytes([bytes[i], bytes[i + 1]]));
        if seg_len < 2 || i + seg_len > bytes.len() {
            return None;
        }
        if matches!(
            marker,
            0xC0..=0xC3 | 0xC5..=0xC7 | 0xC9..=0xCB | 0xCD..=0xCF
        ) && seg_len >= 7
        {
            let h = u64::from(u16::from_be_bytes([bytes[i + 3], bytes[i + 4]]));
            let w = u64::from(u16::from_be_bytes([bytes[i + 5], bytes[i + 6]]));
            return Some((w, h));
        }
        i += seg_len;
    }
    None
}

fn parse_webp_dimensions(bytes: &[u8]) -> Option<(u64, u64)> {
    if bytes.len() < 30 || &bytes[0..4] != b"RIFF" || &bytes[8..12] != b"WEBP" {
        return None;
    }
    match &bytes[12..16] {
        b"VP8X" if bytes.len() >= 30 => {
            let w = u64::from(u32::from_le_bytes([bytes[24], bytes[25], bytes[26], 0])) + 1;
            let h = u64::from(u32::from_le_bytes([bytes[27], bytes[28], bytes[29], 0])) + 1;
            Some((w, h))
        }
        b"VP8L" if bytes.len() >= 25 => {
            let bits = u32::from_le_bytes([bytes[21], bytes[22], bytes[23], bytes[24]]);
            let w = u64::from((bits & 0x3FFF) + 1);
            let h = u64::from(((bits >> 14) & 0x3FFF) + 1);
            Some((w, h))
        }
        b"VP8 " if bytes.len() >= 30 => {
            let w = u64::from(u16::from_le_bytes([bytes[26], bytes[27]]) & 0x3FFF);
            let h = u64::from(u16::from_le_bytes([bytes[28], bytes[29]]) & 0x3FFF);
            Some((w, h))
        }
        _ => None,
    }
}

fn collect_referenced_assets(conn: &Connection, paths: &mut HashSet<String>) -> AppResult<()> {
    let project_fields = if conn.column_exists(None, "projects", "architecture_md")? {
        "SELECT overview_md || '\n' || responsibilities_md || '\n' || intro_short_md ||
                '\n' || intro_long_md || '\n' || resume_md || '\n' || architecture_md
         FROM projects
         WHERE overview_md LIKE '%assets/%' OR responsibilities_md LIKE '%assets/%'
            OR intro_short_md LIKE '%assets/%' OR intro_long_md LIKE '%assets/%'
            OR resume_md LIKE '%assets/%' OR architecture_md LIKE '%assets/%'"
    } else if conn.column_exists(None, "projects", "responsibilities_md")? {
        "SELECT overview_md || '\n' || responsibilities_md || '\n' || intro_short_md ||
                '\n' || intro_long_md || '\n' || resume_md
         FROM projects
         WHERE overview_md LIKE '%assets/%' OR responsibilities_md LIKE '%assets/%'
            OR intro_short_md LIKE '%assets/%' OR intro_long_md LIKE '%assets/%'
            OR resume_md LIKE '%assets/%'"
    } else {
        "SELECT overview_md FROM projects WHERE overview_md LIKE '%assets/%'"
    };
    let pitfall_fields = if conn.column_exists(None, "pitfalls", "investigation_md")? {
        "SELECT symptom_md || '\n' || investigation_md || '\n' || root_cause_md ||
                '\n' || solution_md || '\n' || verification_md
         FROM pitfalls
         WHERE symptom_md LIKE '%assets/%' OR investigation_md LIKE '%assets/%'
            OR root_cause_md LIKE '%assets/%' OR solution_md LIKE '%assets/%'
            OR verification_md LIKE '%assets/%'"
    } else {
        "SELECT symptom_md || '\n' || root_cause_md || '\n' || solution_md
         FROM pitfalls
         WHERE symptom_md LIKE '%assets/%' OR root_cause_md LIKE '%assets/%'
            OR solution_md LIKE '%assets/%'"
    };
    let harvest_fields = if conn.column_exists(None, "harvests", "evidence_md")? {
        "SELECT content_md || '\n' || star_situation_md || '\n' || star_task_md ||
                '\n' || star_action_md || '\n' || star_result_md || '\n' || evidence_md
         FROM harvests
         WHERE content_md LIKE '%assets/%' OR star_situation_md LIKE '%assets/%'
            OR star_task_md LIKE '%assets/%' OR star_action_md LIKE '%assets/%'
            OR star_result_md LIKE '%assets/%' OR evidence_md LIKE '%assets/%'"
    } else {
        "SELECT content_md || '\n' || star_situation_md || '\n' || star_task_md ||
                '\n' || star_action_md || '\n' || star_result_md
         FROM harvests
         WHERE content_md LIKE '%assets/%' OR star_situation_md LIKE '%assets/%'
            OR star_task_md LIKE '%assets/%' OR star_action_md LIKE '%assets/%'
            OR star_result_md LIKE '%assets/%'"
    };
    let queries = [
        ("projects", project_fields),
        ("pitfalls", pitfall_fields),
        (
            "decisions",
            "SELECT context_md || '\n' || alternatives_md || '\n' || choice_md || '\n' || rationale_md
             FROM decisions
             WHERE context_md LIKE '%assets/%' OR alternatives_md LIKE '%assets/%'
                OR choice_md LIKE '%assets/%' OR rationale_md LIKE '%assets/%'",
        ),
        ("harvests", harvest_fields),
        (
            "interview_questions",
            "SELECT answer_md || '\n' || follow_up_md
             FROM interview_questions
             WHERE answer_md LIKE '%assets/%' OR follow_up_md LIKE '%assets/%'",
        ),
        (
            "kb_notes",
            "SELECT content_md FROM kb_notes WHERE content_md LIKE '%assets/%'",
        ),
        (
            "articles",
            "SELECT markdown FROM articles WHERE markdown LIKE '%assets/%'",
        ),
        (
            "article_images",
            "SELECT rel_path FROM article_images WHERE rel_path LIKE 'assets/%'",
        ),
        (
            "job_applications",
            "SELECT jd_md || '\n' || notes_md
             FROM job_applications
             WHERE jd_md LIKE '%assets/%' OR notes_md LIKE '%assets/%'",
        ),
    ];
    for (table, sql) in queries {
        // 迁移前快照可能还没有新增的表。
        if !conn.table_exists(None, table)? {
            continue;
        }
        let mut stmt = conn.prepare(sql)?;
        let rows = stmt.query_map([], |row| row.get::<_, String>(0))?;
        for row in rows {
            paths.extend(extract_asset_refs(&row?));
        }
    }
    Ok(())
}

fn list_orphan_files(dir: &Path, referenced: &HashSet<String>) -> AppResult<Vec<OrphanAsset>> {
    let entries =
        fs::read_dir(dir).map_err(|err| AppError::Internal(format!("读取图片目录失败: {err}")))?;
    let mut orphans = Vec::new();
    for entry in entries {
        let entry = entry.map_err(|err| AppError::Internal(format!("读取目录项失败: {err}")))?;
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        if name.ends_with(".tmp") {
            continue;
        }
        let rel_path = format!("{ASSET_DIR_NAME}/{name}");
        if !referenced.contains(&rel_path) {
            let size_bytes = entry
                .metadata()
                .map_err(|err| AppError::Internal(format!("读取文件元数据失败: {err}")))?
                .len() as f64;
            orphans.push(OrphanAsset {
                rel_path,
                size_bytes,
            });
        }
    }
    orphans.sort_by(|a, b| a.rel_path.cmp(&b.rel_path));
    Ok(orphans)
}

#[cfg(test)]
mod tests {
    use std::{fs, path::PathBuf};

    use super::{AssetService, extract_asset_refs};
    use crate::db::DbHandle;
    use crate::domain::error::AppError;

    const PNG_BYTES: &[u8] = &[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A, 1, 2, 3, 4];

    fn with_asset_env(run: impl FnOnce(&AssetService, &DbHandle)) {
        let root: PathBuf =
            std::env::temp_dir().join(format!("atlas-asset-{}", uuid::Uuid::new_v4()));
        let db = DbHandle::open(&root.join("data")).expect("open db");
        let service = AssetService::new(db.clone());
        run(&service, &db);
        drop(service);
        drop(db);
        fs::remove_dir_all(&root).expect("clean up");
    }

    #[test]
    fn extract_refs_finds_only_valid_relative_asset_paths() {
        let hash_a = "a".repeat(64);
        let hash_b = "b".repeat(64);
        let md = format!(
            "![ok](assets/{hash_a}.png)\n\
             ![dup](assets/{hash_a}.png)\n\
             ![abs](https://example.com/assets/{hash_b}.png)\n\
             ![trav](../assets/{hash_b}.png)\n\
             ![svg](assets/{hash_b}.svg)\n\
             ![good2](assets/{hash_b}.webp)"
        );
        assert_eq!(
            extract_asset_refs(&md),
            vec![
                format!("assets/{hash_a}.png"),
                format!("assets/{hash_b}.webp")
            ]
        );
    }

    #[test]
    fn save_deduplicates_rejects_spoofed_bytes_and_cleans_orphans() {
        with_asset_env(|service, db| {
            let p1 = service
                .save_image(PNG_BYTES, Some("jpg"))
                .expect("save png");
            let p2 = service.save_image(PNG_BYTES, None).expect("dedup png");
            assert_eq!(p1, p2);
            assert!(p1.ends_with(".png"), "应按魔数识别真实格式");

            assert!(matches!(
                service.save_image(b"<svg></svg>", Some("png")),
                Err(AppError::Validation(_))
            ));

            let other = &[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A, 9, 9, 9];
            let orphan_rel = service.save_image(other, None).expect("save orphan");

            db.with_conn(|conn| {
                conn.execute(
                    "INSERT INTO projects (id, name, overview_md) VALUES ('p1', 'Atlas', ?1)",
                    [format!("![shot]({p1})")],
                )?;
                Ok::<_, AppError>(())
            })
            .expect("seed project");

            let orphans = service.scan_orphans().expect("scan");
            assert_eq!(orphans.len(), 1);
            assert_eq!(orphans[0].rel_path, orphan_rel);

            let cleaned = service.cleanup_orphans().expect("clean");
            assert_eq!(cleaned.deleted_count, 1);
            assert!(service.scan_orphans().expect("scan after").is_empty());
        });
    }

    #[test]
    fn cleanup_preserves_images_referenced_by_recoverable_snapshots() {
        use crate::services::backup_service::BackupService;
        use rusqlite::Connection;

        with_asset_env(|service, db| {
            let screenshot = include_bytes!("../../icons/32x32.png");
            let current = service
                .save_image(screenshot, None)
                .expect("save screenshot");
            let older = service
                .save_image(include_bytes!("../../icons/128x128.png"), None)
                .expect("save older screenshot");
            let orphan = service
                .save_image(include_bytes!("../../icons/128x128@2x.png"), None)
                .expect("save unused screenshot");
            let overview = format!("![截图]({current})");
            db.with_conn(|conn| {
                conn.execute(
                    "INSERT INTO projects (id, name, intro_long_md) VALUES ('p1', 'Atlas', ?1)",
                    [&overview],
                )?;
                Ok::<_, AppError>(())
            })
            .expect("create project");

            let snapshots = BackupService::new(db.clone());
            let manual = snapshots.create_manual_snapshot().expect("manual snapshot");
            let legacy_dir = db.data_dir().join("backups/pre-migration");
            fs::create_dir_all(&legacy_dir).expect("create older snapshot directory");
            let mut legacy = Connection::open(legacy_dir.join("atlas-20261201-000000.db"))
                .expect("open version one snapshot");
            crate::db::migrations::all()
                .to_version(&mut legacy, 1)
                .expect("version one schema");
            legacy
                .execute(
                    "INSERT INTO projects (id, name, overview_md) VALUES ('p2', '旧项目', ?1)",
                    [format!("![旧截图]({older})")],
                )
                .expect("add version one reference");
            drop(legacy);

            db.with_conn(|conn| {
                conn.execute("UPDATE projects SET intro_long_md = '' WHERE id = 'p1'", [])?;
                Ok::<_, AppError>(())
            })
            .expect("remove live reference");

            let scanned = service.scan_orphans().expect("scan images");
            assert_eq!(scanned.len(), 1);
            assert_eq!(scanned[0].rel_path, orphan);
            assert_eq!(
                service
                    .cleanup_orphans()
                    .expect("clean images")
                    .deleted_paths,
                [orphan]
            );
            assert!(db.data_dir().join(older).is_file());

            snapshots
                .restore_snapshot("manual", &manual)
                .expect("restore snapshot");
            let restored = db
                .with_conn(|conn| {
                    Ok::<String, AppError>(conn.query_row(
                        "SELECT intro_long_md FROM projects WHERE id = 'p1'",
                        [],
                        |row| row.get(0),
                    )?)
                })
                .expect("read restored project");
            assert_eq!(restored, overview);
            assert_eq!(
                fs::read(db.data_dir().join(current)).expect("read restored screenshot"),
                screenshot
            );
        });
    }
}
