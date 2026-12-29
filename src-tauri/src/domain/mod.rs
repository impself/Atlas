//! 领域层：与框架和存储无关的核心模型、错误与事件。

pub mod ai;
pub mod career;
pub mod decision;
pub mod error;
pub mod event;
pub mod harvest;
pub mod interview;
pub mod kb;
pub mod link;
pub mod pitfall;
pub mod project;
pub mod project_import;
pub mod prompt;
pub mod reading;
pub mod reading_ai;
pub mod reading_learning;
pub mod reading_research;
pub mod resume;
pub mod skill;

/// 当前 UTC 日期（`YYYY-MM-DD`），用于 ADR 默认决策日期。
pub fn today_utc_date() -> String {
    chrono::Utc::now().format("%Y-%m-%d").to_string()
}

/// 当前 UTC 时间，格式与数据库默认值一致（如 `2026-12-26T03:10:22.123Z`）。
/// 所有写操作的时间戳都从这里取，保证格式统一、可直接按字符串排序。
pub fn now_utc_rfc3339() -> String {
    chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true)
}

/// 校验严格的 `YYYY-MM-DD` 日历日期（拒绝 `2026-13-40` 或非 ISO 字符串）。
pub fn validate_iso_date(raw: &str, field_label: &str) -> error::AppResult<String> {
    let trimmed = raw.trim();
    if trimmed.len() != 10 {
        return Err(error::AppError::Validation(format!(
            "{field_label}必须为 YYYY-MM-DD 格式"
        )));
    }
    chrono::NaiveDate::parse_from_str(trimmed, "%Y-%m-%d").map_err(|_| {
        error::AppError::Validation(format!("{field_label}不是有效日期（需 YYYY-MM-DD）"))
    })?;
    Ok(trimmed.to_owned())
}

/// 校验起止日期区间：两者均存在时要求 `start <= end`。
pub fn validate_date_range(start: Option<&str>, end: Option<&str>) -> error::AppResult<()> {
    if let (Some(s), Some(e)) = (start, end)
        && s > e
    {
        return Err(error::AppError::Validation(
            "结束日期不能早于开始日期".into(),
        ));
    }
    Ok(())
}

/// 判断字符串（去除扩展名后缀后）是否命中 Windows 保留设备名。
fn is_windows_reserved_name(stem: &str) -> bool {
    let base = stem.split('.').next().unwrap_or(stem).trim_end();
    matches!(
        base.to_ascii_uppercase().as_str(),
        "CON"
            | "PRN"
            | "AUX"
            | "NUL"
            | "COM1"
            | "COM2"
            | "COM3"
            | "COM4"
            | "COM5"
            | "COM6"
            | "COM7"
            | "COM8"
            | "COM9"
            | "LPT1"
            | "LPT2"
            | "LPT3"
            | "LPT4"
            | "LPT5"
            | "LPT6"
            | "LPT7"
            | "LPT8"
            | "LPT9"
    )
}

/// 将任意标题清洗为跨平台安全的文件/目录名（过滤非法字符、转义 Windows 保留名、按字符限长）。
pub fn sanitize_file_stem(name: &str, fallback: &str) -> String {
    const MAX_STEM_CHARS: usize = 64;
    let cleaned: String = name
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || matches!(c, '-' | '_' | ' ') {
                c
            } else {
                '-'
            }
        })
        .take(MAX_STEM_CHARS)
        .collect();
    let trimmed = cleaned
        .trim()
        .trim_end_matches([' ', '.'])
        .trim_matches('.');
    if trimmed.is_empty() || trimmed.chars().all(|c| c == '-') {
        return fallback.to_owned();
    }
    if is_windows_reserved_name(trimmed) {
        format!("_{trimmed}")
    } else {
        trimmed.to_owned()
    }
}

#[cfg(test)]
mod tests {
    use super::{sanitize_file_stem, validate_date_range, validate_iso_date};

    #[test]
    fn sanitizes_reserved_names_and_truncates_length() {
        assert_eq!(sanitize_file_stem("CON", "fallback"), "_CON");
        assert_eq!(sanitize_file_stem("nul", "fallback"), "_nul");
        assert_eq!(sanitize_file_stem("nul.txt", "fallback"), "nul-txt");
        assert_eq!(sanitize_file_stem("///...", "fallback"), "fallback");
        let long = "笔记".repeat(50);
        assert_eq!(sanitize_file_stem(&long, "fallback").chars().count(), 64);
    }

    #[test]
    fn validates_iso_dates_and_ranges() {
        assert_eq!(
            validate_iso_date("2026-12-28", "日期").expect("valid"),
            "2026-12-28"
        );
        assert!(validate_iso_date("2026-02-30", "日期").is_err());
        assert!(validate_iso_date("2026/12/28", "日期").is_err());
        assert!(validate_date_range(Some("2026-05-01"), Some("2026-04-01")).is_err());
        assert!(validate_date_range(Some("2026-04-01"), Some("2026-04-01")).is_ok());
    }
}
