//! 本地图片资产保存与孤儿图片清理 Commands。

use crate::AppState;
use crate::domain::error::AppResult;
use crate::services::asset_service::{OrphanAsset, OrphanCleanupResult};

#[tauri::command]
pub fn save_image_asset(
    state: tauri::State<'_, AppState>,
    bytes: Vec<u8>,
    ext_hint: Option<String>,
) -> AppResult<String> {
    state.assets.save_image(&bytes, ext_hint.as_deref())
}

#[tauri::command]
pub fn scan_orphan_assets(state: tauri::State<'_, AppState>) -> AppResult<Vec<OrphanAsset>> {
    state.assets.scan_orphans()
}

#[tauri::command]
pub fn cleanup_orphan_assets(state: tauri::State<'_, AppState>) -> AppResult<OrphanCleanupResult> {
    state.assets.cleanup_orphans()
}
