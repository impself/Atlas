//! 阅读馆流式 AI 客户端（对齐 InsightLens `internal/model/client.go`）：
//! - 允许 http/https，禁凭据/查询参数/片段/自动重定向；
//! - `stream: true` + `response_format: json_object`，逐行读取 SSE；
//! - 单事件与累计响应体上限 4 MiB；等待响应头与空闲读超时独立；
//! - 支持取消标志、思考增量回调、多模态图片 base64 分片及错误脱敏。

use std::{
    io::{BufRead, BufReader},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

use serde::{Serialize, de::DeserializeOwned};
use serde_json::{Value, json};

use crate::domain::error::{AppError, AppResult};

pub const MAX_STREAM_BYTES: usize = 4 * 1024 * 1024;
const MAX_ERROR_DETAIL_BYTES: usize = 400;

#[derive(Debug, Clone)]
pub struct ImageAttachment {
    pub image_id: String,
    pub data_url: String,
}

#[derive(Debug, Clone)]
pub struct StreamRequestConfig {
    pub endpoint: String,
    pub api_key: String,
    pub model: String,
    pub header_timeout: Duration,
    pub idle_timeout: Duration,
    pub max_tokens: Option<u32>,
}

/// 生成不含敏感密钥的截断错误摘要。
pub fn sanitize_error_text(raw: &str, api_key: &str) -> String {
    let mut cleaned = raw.trim().to_owned();
    if !api_key.is_empty() {
        cleaned = cleaned.replace(api_key, "[已隐藏]");
    }
    if cleaned.len() > MAX_ERROR_DETAIL_BYTES {
        let mut cut = MAX_ERROR_DETAIL_BYTES;
        while cut > 0 && !cleaned.is_char_boundary(cut) {
            cut -= 1;
        }
        format!("{}…（已截断）", &cleaned[..cut])
    } else {
        cleaned
    }
}

/// 组装带可选静态图片分片的 OpenAI Chat Completions 流式请求体。
pub fn build_stream_body(
    model: &str,
    system_prompt: &str,
    user_text: &str,
    images: &[ImageAttachment],
    max_tokens: Option<u32>,
) -> Value {
    let user_content = if images.is_empty() {
        Value::String(user_text.to_owned())
    } else {
        let mut parts = Vec::with_capacity(1 + images.len() * 2);
        parts.push(json!({ "type": "text", "text": user_text }));
        for img in images {
            parts.push(json!({ "type": "text", "text": format!("图片 {}", img.image_id) }));
            parts.push(json!({
                "type": "image_url",
                "image_url": { "url": img.data_url, "detail": "auto" }
            }));
        }
        Value::Array(parts)
    };

    let mut body = json!({
        "model": model,
        "stream": true,
        "response_format": { "type": "json_object" },
        "messages": [
            { "role": "system", "content": system_prompt },
            { "role": "user", "content": user_content }
        ]
    });
    if let Some(limit) = max_tokens
        && limit > 0
        && let Some(obj) = body.as_object_mut()
    {
        obj.insert("max_tokens".into(), Value::from(limit));
    }
    body
}

/// 构建独立等待响应头与读取空闲超时的 `ureq::Agent`（禁用重定向，使用系统根证书）。
pub fn build_streaming_agent(header_timeout: Duration, idle_timeout: Duration) -> ureq::Agent {
    let tls = ureq::tls::TlsConfig::builder()
        .provider(ureq::tls::TlsProvider::NativeTls)
        .root_certs(ureq::tls::RootCerts::PlatformVerifier)
        .build();
    ureq::Agent::config_builder()
        .tls_config(tls)
        .http_status_as_error(false)
        .max_redirects(0)
        .timeout_connect(Some(header_timeout))
        .timeout_send_request(Some(header_timeout))
        .timeout_recv_response(Some(header_timeout))
        .timeout_recv_body(Some(idle_timeout))
        .build()
        .into()
}

/// 执行流式 Chat Completions 请求，回调思考增量并返回完整 JSON 文本。
pub fn complete_stream_json<F>(
    cfg: &StreamRequestConfig,
    system_prompt: &str,
    user_text: &str,
    images: &[ImageAttachment],
    cancel: &Arc<AtomicBool>,
    mut on_reasoning: F,
) -> AppResult<String>
where
    F: FnMut(&str),
{
    if cancel.load(Ordering::Relaxed) {
        return Err(AppError::Cancelled("任务已取消".into()));
    }

    let agent = build_streaming_agent(cfg.header_timeout, cfg.idle_timeout);
    let body = build_stream_body(&cfg.model, system_prompt, user_text, images, cfg.max_tokens);
    let mut req = agent
        .post(&cfg.endpoint)
        .header("Content-Type", "application/json")
        .header("Accept", "text/event-stream");
    if !cfg.api_key.is_empty() {
        req = req.header("Authorization", &format!("Bearer {}", cfg.api_key));
    }

    let mut resp = req.send_json(&body).map_err(|err| {
        if cancel.load(Ordering::Relaxed) {
            AppError::Cancelled("任务已取消".into())
        } else {
            AppError::Internal(format!(
                "模型请求失败：{}",
                sanitize_error_text(&err.to_string(), &cfg.api_key)
            ))
        }
    })?;

    let status = resp.status().as_u16();
    if (300..400).contains(&status) {
        return Err(AppError::Validation(format!(
            "模型接口返回重定向（{status}），已拒绝跟随重定向以保护凭据"
        )));
    }
    if !(200..300).contains(&status) {
        let raw_err = resp
            .body_mut()
            .with_config()
            .limit(MAX_ERROR_DETAIL_BYTES as u64 * 8)
            .read_to_string()
            .unwrap_or_default();
        let detail = serde_json::from_str::<Value>(&raw_err)
            .ok()
            .and_then(|v| {
                v.pointer("/error/message")
                    .and_then(Value::as_str)
                    .map(str::to_owned)
            })
            .unwrap_or(raw_err);
        let safe = sanitize_error_text(&detail, &cfg.api_key);
        return Err(AppError::Internal(if safe.is_empty() {
            format!("模型服务拒绝请求（状态码 {status}）")
        } else {
            format!("模型服务拒绝请求（{status}）：{safe}")
        }));
    }

    let reader = BufReader::new(resp.body_mut().as_reader());
    parse_sse_stream(reader, &cfg.api_key, cancel, &mut on_reasoning)
}

/// 解析 SSE 字节流（独立抽离以便离线单测覆盖断流、超限、拒绝、思考流、取消等场景）。
pub fn parse_sse_stream<R: BufRead, F>(
    mut reader: R,
    api_key: &str,
    cancel: &Arc<AtomicBool>,
    mut on_reasoning: F,
) -> AppResult<String>
where
    F: FnMut(&str),
{
    let mut line = String::new();
    let mut data_buf = String::new();
    let mut content = String::new();
    let mut total_bytes = 0usize;
    let mut finish_reason: Option<String> = None;
    let mut saw_done = false;
    let mut saw_reasoning = false;

    loop {
        if cancel.load(Ordering::Relaxed) {
            return Err(AppError::Cancelled("任务已取消".into()));
        }
        line.clear();
        let read = reader.read_line(&mut line).map_err(|err| {
            if cancel.load(Ordering::Relaxed) {
                AppError::Cancelled("任务已取消".into())
            } else {
                AppError::Internal(format!(
                    "模型流式读取中断或超时：{}",
                    sanitize_error_text(&err.to_string(), api_key)
                ))
            }
        })?;
        if read == 0 {
            if !data_buf.is_empty() {
                process_sse_event(
                    &data_buf,
                    api_key,
                    &mut content,
                    &mut finish_reason,
                    &mut saw_done,
                    &mut saw_reasoning,
                    &mut on_reasoning,
                )?;
            }
            break;
        }
        total_bytes = total_bytes.saturating_add(read);
        if total_bytes > MAX_STREAM_BYTES {
            return Err(AppError::Internal(
                "模型响应超过 4 MB 安全上限，已中止".into(),
            ));
        }

        let trimmed = line.trim_end_matches(&['\r', '\n'][..]);
        if trimmed.is_empty() {
            if !data_buf.is_empty() {
                process_sse_event(
                    &data_buf,
                    api_key,
                    &mut content,
                    &mut finish_reason,
                    &mut saw_done,
                    &mut saw_reasoning,
                    &mut on_reasoning,
                )?;
                data_buf.clear();
                if saw_done {
                    break;
                }
            }
            continue;
        }
        if let Some(payload) = trimmed.strip_prefix("data:") {
            let chunk = payload.strip_prefix(' ').unwrap_or(payload);
            if !data_buf.is_empty() {
                data_buf.push('\n');
            }
            data_buf.push_str(chunk);
            if data_buf.len() > MAX_STREAM_BYTES {
                return Err(AppError::Internal("单个 SSE 事件超过 4 MB 上限".into()));
            }
        }
    }

    if let Some(reason) = finish_reason.as_deref()
        && reason == "length"
    {
        return Err(AppError::Internal(
            if content.trim().is_empty() && saw_reasoning {
                "模型思考过程耗尽输出上限，正文为空，请提高输出上限或重试".into()
            } else {
                "模型输出被长度上限截断，请提高输出上限或缩小输入范围".into()
            },
        ));
    }
    if content.trim().is_empty() {
        return Err(AppError::Internal("模型未返回有效内容或响应不完整".into()));
    }
    Ok(content)
}

fn process_sse_event<F>(
    raw: &str,
    api_key: &str,
    content: &mut String,
    finish_reason: &mut Option<String>,
    saw_done: &mut bool,
    saw_reasoning: &mut bool,
    on_reasoning: &mut F,
) -> AppResult<()>
where
    F: FnMut(&str),
{
    let trimmed = raw.trim();
    if trimmed == "[DONE]" {
        *saw_done = true;
        return Ok(());
    }
    if trimmed.is_empty() {
        return Ok(());
    }
    let val: Value = serde_json::from_str(trimmed).map_err(|_| {
        AppError::Internal(format!(
            "模型流式响应包含无效 JSON：{}",
            sanitize_error_text(trimmed, api_key)
        ))
    })?;
    if let Some(err_msg) = val.pointer("/error/message").and_then(Value::as_str) {
        return Err(AppError::Internal(format!(
            "模型返回错误：{}",
            sanitize_error_text(err_msg, api_key)
        )));
    }
    if let Some(choices) = val.get("choices").and_then(Value::as_array)
        && let Some(first) = choices.first()
    {
        if let Some(refusal) = first.pointer("/delta/refusal").and_then(Value::as_str)
            && !refusal.is_empty()
        {
            return Err(AppError::Validation(format!(
                "模型拒绝了本次请求：{}",
                sanitize_error_text(refusal, api_key)
            )));
        }
        if let Some(reasoning) = first
            .pointer("/delta/reasoning_content")
            .and_then(Value::as_str)
            && !reasoning.is_empty()
        {
            *saw_reasoning = true;
            on_reasoning(reasoning);
        }
        if let Some(delta) = first.pointer("/delta/content").and_then(Value::as_str)
            && !delta.is_empty()
        {
            content.push_str(delta);
            if content.len() > MAX_STREAM_BYTES {
                return Err(AppError::Internal("模型输出正文超过 4 MB 上限".into()));
            }
        }
        if let Some(reason) = first.get("finish_reason").and_then(Value::as_str)
            && !reason.is_empty()
        {
            *finish_reason = Some(reason.to_owned());
        }
    }
    Ok(())
}

/// 严格 JSON 解析：去除可能残留的空白，直接交由 `#[serde(deny_unknown_fields)]` 结构体反序列化。
pub fn parse_strict_json<T: DeserializeOwned>(raw: &str, label: &str) -> AppResult<T> {
    serde_json::from_str::<T>(raw.trim())
        .map_err(|err| AppError::Validation(format!("{label}未遵循规定 JSON 结构：{err}")))
}

/// 宽松提取 JSON 对象仅用于无 `deny_unknown_fields` 的兼容回退（E7 严禁调用）。
#[allow(dead_code)]
#[derive(Serialize)]
pub struct EmptyObject {}

#[cfg(test)]
mod tests {
    use std::io::Cursor;

    use super::*;

    #[test]
    fn parses_sse_stream_with_reasoning_content_and_done() {
        let sse = concat!(
            "data: {\"choices\":[{\"delta\":{\"reasoning_content\":\"思考1\"}}]}\n\n",
            "data: {\"choices\":[{\"delta\":{\"content\":\"{\\\"ok\\\":\"}}]}\n\n",
            "data: {\"choices\":[{\"delta\":{\"content\":\"true}\"},\"finish_reason\":\"stop\"}]}\n\n",
            "data: [DONE]\n\n"
        );
        let cancel = Arc::new(AtomicBool::new(false));
        let mut reasoning = String::new();
        let out = parse_sse_stream(Cursor::new(sse), "sk-secret", &cancel, |chunk| {
            reasoning.push_str(chunk);
        })
        .expect("ok");
        assert_eq!(reasoning, "思考1");
        assert_eq!(out, "{\"ok\":true}");
    }

    #[test]
    fn rejects_truncation_refusal_and_cancellation() {
        let cancel = Arc::new(AtomicBool::new(false));
        let truncated = "data: {\"choices\":[{\"delta\":{\"reasoning_content\":\"想\"},\"finish_reason\":\"length\"}]}\n\n";
        let err = parse_sse_stream(Cursor::new(truncated), "sk-1", &cancel, |_| {}).unwrap_err();
        assert!(err.to_string().contains("耗尽"));

        let refused = "data: {\"choices\":[{\"delta\":{\"refusal\":\"policy\"}}]}\n\n";
        let err2 = parse_sse_stream(Cursor::new(refused), "sk-1", &cancel, |_| {}).unwrap_err();
        assert!(err2.to_string().contains("拒绝"));

        let cancelled = Arc::new(AtomicBool::new(true));
        let err3 =
            parse_sse_stream(Cursor::new(truncated), "sk-1", &cancelled, |_| {}).unwrap_err();
        assert!(matches!(err3, AppError::Cancelled(_)));
    }

    #[test]
    fn sanitizes_api_key_and_truncates_long_errors() {
        let long = format!("oops sk-secret-123 {}", "x".repeat(600));
        let safe = sanitize_error_text(&long, "sk-secret-123");
        assert!(!safe.contains("sk-secret-123"));
        assert!(safe.contains("[已隐藏]"));
        assert!(safe.contains("截断"));
    }
}
