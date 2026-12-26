//! 领域层：与框架和存储无关的核心模型、错误与事件。

pub mod error;
pub mod event;
pub mod project;

/// 当前 UTC 时间，格式与数据库默认值一致（如 `2026-12-26T03:10:22.123Z`）。
/// 所有写操作的时间戳都从这里取，保证格式统一、可直接按字符串排序。
pub fn now_utc_rfc3339() -> String {
    chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true)
}
