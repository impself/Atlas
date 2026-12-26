//! 本地图片资产管理：SHA-256 内容寻址去重、相对路径引用提取与孤儿图片清理。

use std::{
    collections::HashSet,
    fs,
    path::{Path, PathBuf},
};

use rusqlite::Connection;
use serde::Serialize;
use sha2::{Digest, Sha256};

use crate::db::DbHandle;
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

    /// 扫描 `$APPDATA/assets/` 下未被任何 Markdown 正文引用的图片文件。
    pub fn scan_orphans(&self) -> AppResult<Vec<OrphanAsset>> {
        let dir = self.assets_dir();
        if !dir.is_dir() {
            return Ok(Vec::new());
        }
        let referenced = self.db.with_conn(collect_all_referenced_assets)?;
        list_orphan_files(&dir, &referenced)
    }

    /// 清理所有未被任何 Markdown 字段引用的孤儿图片。
    pub fn cleanup_orphans(&self) -> AppResult<OrphanCleanupResult> {
        let dir = self.assets_dir();
        if !dir.is_dir() {
            return Ok(OrphanCleanupResult {
                deleted_count: 0,
                reclaimed_bytes: 0.0,
                deleted_paths: Vec::new(),
            });
        }
        let referenced = self.db.with_conn(collect_all_referenced_assets)?;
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

fn collect_all_referenced_assets(conn: &mut Connection) -> AppResult<HashSet<String>> {
    let mut set = HashSet::new();
    let queries = [
        "SELECT overview_md FROM projects WHERE overview_md LIKE '%assets/%'",
        "SELECT symptom_md || '\n' || root_cause_md || '\n' || solution_md FROM pitfalls",
        "SELECT context_md || '\n' || alternatives_md || '\n' || choice_md || '\n' || rationale_md FROM decisions",
        "SELECT content_md || '\n' || star_situation_md || '\n' || star_task_md || '\n' || star_action_md || '\n' || star_result_md FROM harvests",
    ];
    for sql in queries {
        let mut stmt = conn.prepare(sql)?;
        let rows = stmt.query_map([], |row| row.get::<_, String>(0))?;
        for row in rows {
            let text = row?;
            for r in extract_asset_refs(&text) {
                set.insert(r);
            }
        }
    }
    Ok(set)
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
}
