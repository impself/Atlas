//! 领域错误：services 与 commands 的统一错误类型。

use serde::Serialize;

use crate::db::DbError;

/// 带 `code` 判别标签的错误枚举。
///
/// 经 IPC 序列化后形如 `{ "code": "not_found", "message": "..." }`，
/// 前端按 `code` 穷举处理；`message` 面向用户展示，因此各变体的文案都写成完整可读的句子。
#[derive(Debug, thiserror::Error, Serialize, specta::Type)]
#[serde(tag = "code", content = "message", rename_all = "snake_case")]
pub enum AppError {
    /// 业务校验未通过，例如名称为空。
    #[error("{0}")]
    Validation(String),
    /// 指定的实体不存在。
    #[error("{0}")]
    NotFound(String),
    /// 与现有数据冲突，例如技能名重复。
    #[error("{0}")]
    Conflict(String),
    /// 数据库访问失败。
    #[error("数据库错误: {0}")]
    Db(String),
    /// 用户取消或退出中止的任务。
    #[error("{0}")]
    Cancelled(String),
    /// 未归入以上类别的内部错误。
    #[error("内部错误: {0}")]
    Internal(String),
}

/// services 与 commands 统一使用的结果类型。
pub type AppResult<T> = Result<T, AppError>;

impl From<DbError> for AppError {
    fn from(err: DbError) -> Self {
        Self::Db(err.to_string())
    }
}

impl From<rusqlite::Error> for AppError {
    fn from(err: rusqlite::Error) -> Self {
        Self::Db(err.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::{AppError, AppResult};
    use crate::db::DbError;

    #[test]
    fn errors_serialize_with_a_code_tag_for_exhaustive_handling() {
        let json = serde_json::to_value(AppError::NotFound("项目 p1 不存在".into())).unwrap();
        assert_eq!(
            json,
            serde_json::json!({ "code": "not_found", "message": "项目 p1 不存在" })
        );

        let json = serde_json::to_value(AppError::Validation("名称不能为空".into())).unwrap();
        assert_eq!(
            json,
            serde_json::json!({ "code": "validation", "message": "名称不能为空" })
        );
    }

    #[test]
    fn lower_layer_errors_convert_automatically_for_the_question_mark_operator() {
        // 在返回 AppResult 的函数里写 `?` 时，编译器靠这两个 From 实现完成自动包装
        fn uses_db_error() -> AppResult<()> {
            Err(DbError::CorruptSnapshot("bad snapshot".into()))?
        }
        assert!(
            matches!(uses_db_error(), Err(AppError::Db(message)) if message.contains("bad snapshot"))
        );

        let io = DbError::Io(std::io::Error::other("disk full"));
        assert!(matches!(AppError::from(io), AppError::Db(_)));

        let sqlite = rusqlite::Error::InvalidQuery;
        assert!(matches!(AppError::from(sqlite), AppError::Db(_)));
    }

    #[test]
    fn app_error_is_exportable_to_typescript() {
        // 编译期断言：AppError 必须能被 specta 导出为 TS 类型
        fn assert_specta_type<T: specta::Type>() {}
        assert_specta_type::<AppError>();
    }

    #[test]
    fn every_variant_has_a_readable_message() {
        let errors = [
            AppError::Validation("x".into()),
            AppError::NotFound("x".into()),
            AppError::Conflict("x".into()),
            AppError::Db("x".into()),
            AppError::Cancelled("x".into()),
            AppError::Internal("x".into()),
        ];
        for err in errors {
            assert!(!err.to_string().is_empty(), "{err:?}");
        }
    }
}
