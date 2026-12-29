//! 业务逻辑层：事务管理、全文索引同步与领域事件派发。

use rusqlite::{ErrorCode, types::Type};

use crate::domain::error::AppError;

pub mod ai_service;
pub mod article_importer;
pub mod asset_service;
pub mod backup_service;
pub mod career_service;
pub mod decision_service;
pub mod harvest_service;
pub mod insightlens_import_service;
pub mod interview_service;
pub mod kb_service;
pub mod link_service;
pub mod pitfall_service;
pub mod project_import_service;
pub mod project_service;
pub mod prompt_service;
pub mod reading_ai_client;
pub mod reading_ai_service;
pub mod reading_learning_service;
pub mod reading_links_service;
pub mod reading_research_service;
pub mod reading_service;
pub mod resume_variant_service;
pub mod search_indexer;
pub mod search_service;
pub mod skill_service;
pub mod task_manager;

/// 数据库中出现 Rust 枚举不认识的值时构造统一错误（避免猜默认值掩盖脏数据）。
pub(crate) fn unknown_db_value(field: &str, value: &str) -> rusqlite::Error {
    rusqlite::Error::FromSqlConversionFailure(
        0,
        Type::Text,
        format!("数据库中存在未知的{field}: {value}").into(),
    )
}

/// 清理可空文本补丁值：去除前后空白，空串归一为 `None`（即 SQL `NULL`）。
pub(crate) fn clean_nullable(value: Option<String>) -> Option<String> {
    value
        .map(|text| text.trim().to_owned())
        .filter(|text| !text.is_empty())
}

/// 判断 SQLite 错误是否由唯一/外键/CHECK 等约束触发。
pub(crate) fn is_constraint_violation(err: &rusqlite::Error) -> bool {
    matches!(
        err,
        rusqlite::Error::SqliteFailure(inner, _) if inner.code == ErrorCode::ConstraintViolation
    )
}

/// 把唯一约束冲突映射为可读的 `AppError::Conflict`，其余走通用 `From`。
pub(crate) fn map_conflict(err: rusqlite::Error, message: impl Into<String>) -> AppError {
    if is_constraint_violation(&err) {
        AppError::Conflict(message.into())
    } else {
        AppError::from(err)
    }
}
