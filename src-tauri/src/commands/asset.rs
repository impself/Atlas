//! 本地图片资产保存与孤儿图片清理 Commands。

use std::sync::Arc;

use crate::AppState;
use crate::commands::run_blocking;
use crate::domain::error::{AppError, AppResult};
use crate::services::asset_service::{OrphanAsset, OrphanCleanupResult};

#[tauri::command]
pub async fn save_image_asset(
    state: tauri::State<'_, AppState>,
    bytes: Vec<u8>,
    ext_hint: Option<String>,
) -> AppResult<String> {
    let assets = Arc::clone(&state.assets);
    run_blocking(move || assets.save_image(&bytes, ext_hint.as_deref())).await
}

/// 原始二进制 IPC 上传通道（绕开 JSON 数字数组膨胀，直接接收 `ArrayBuffer` / `Uint8Array`）。
#[tauri::command]
pub async fn save_image_asset_raw(
    state: tauri::State<'_, AppState>,
    request: tauri::ipc::Request<'_>,
) -> AppResult<String> {
    let bytes = match request.body() {
        tauri::ipc::InvokeBody::Raw(raw) => raw.clone(),
        tauri::ipc::InvokeBody::Json(_) => {
            return Err(AppError::Validation(
                "图片上传必须使用原始二进制字节流".into(),
            ));
        }
    };
    let ext_hint = request
        .headers()
        .get("x-ext-hint")
        .and_then(|value| value.to_str().ok())
        .map(str::to_owned);
    let assets = Arc::clone(&state.assets);
    run_blocking(move || assets.save_image(&bytes, ext_hint.as_deref())).await
}

#[tauri::command]
pub async fn scan_orphan_assets(state: tauri::State<'_, AppState>) -> AppResult<Vec<OrphanAsset>> {
    let assets = Arc::clone(&state.assets);
    run_blocking(move || assets.scan_orphans()).await
}

#[tauri::command]
pub async fn cleanup_orphan_assets(
    state: tauri::State<'_, AppState>,
) -> AppResult<OrphanCleanupResult> {
    let assets = Arc::clone(&state.assets);
    run_blocking(move || assets.cleanup_orphans()).await
}
