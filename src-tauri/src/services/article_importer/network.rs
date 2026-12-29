//! 文章与图片抓取网络层：严格 HTTPS、公网地址校验、SSRF / DNS 重绑定拦截与逐跳重定向复检。

use std::{
    io::Read,
    net::{IpAddr, ToSocketAddrs},
    time::Duration,
};

use url::Url;

use crate::domain::error::{AppError, AppResult};

pub const MAX_REDIRECTS: usize = 10;
pub const MAX_HTML_BYTES: usize = 32 * 1024 * 1024;
const DEFAULT_USER_AGENT: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36";

/// 规范化文章来源链接（对齐 InsightLens `canonicalSourceURL`）：
/// 仅允许公开 HTTPS、禁止凭据/端口/空路径或根首页、域名小写、移除 `#fragment`。
pub fn canonical_source_url(raw: &str) -> AppResult<Url> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(AppError::Validation("文章链接不能为空".into()));
    }
    let mut parsed = Url::parse(trimmed)
        .map_err(|err| AppError::Validation(format!("无效的文章链接: {err}")))?;
    if !parsed.scheme().eq_ignore_ascii_case("https") {
        return Err(AppError::Validation("仅支持公开 HTTPS 文章链接".into()));
    }
    if !parsed.username().is_empty() || parsed.password().is_some() {
        return Err(AppError::Validation("文章链接不得包含账号凭据".into()));
    }
    if parsed.port().is_some() {
        return Err(AppError::Validation("文章链接不得包含自定义端口".into()));
    }
    let path = parsed.path();
    if path.is_empty() || path == "/" {
        return Err(AppError::Validation(
            "请输入具体文章页面链接，不能仅填写网站首页".into(),
        ));
    }
    let host = parsed
        .host_str()
        .ok_or_else(|| AppError::Validation("文章链接缺少主机名".into()))?
        .to_owned();
    if !is_public_host(&host) {
        return Err(AppError::Validation(format!("拒绝访问非公开地址: {host}")));
    }
    parsed.set_fragment(None);
    Ok(parsed)
}

/// 规范化通用网页图片链接（仅允许公开 HTTPS、无凭据、无端口）。
pub fn validate_public_image_url(raw: &str) -> AppResult<Url> {
    let parsed = Url::parse(raw.trim())
        .map_err(|err| AppError::Validation(format!("无效的图片链接: {err}")))?;
    if !parsed.scheme().eq_ignore_ascii_case("https") {
        return Err(AppError::Validation("仅支持公开 HTTPS 图片链接".into()));
    }
    if !parsed.username().is_empty() || parsed.password().is_some() {
        return Err(AppError::Validation("图片链接不得包含账号凭据".into()));
    }
    if parsed.port().is_some() {
        return Err(AppError::Validation("图片链接不得包含自定义端口".into()));
    }
    let host = parsed
        .host_str()
        .ok_or_else(|| AppError::Validation("图片链接缺少主机名".into()))?;
    if !is_public_host(host) {
        return Err(AppError::Validation(format!(
            "拒绝访问非公开图片地址: {host}"
        )));
    }
    Ok(parsed)
}

/// 校验微信公众号图床白名单（仅允许 `mp.weixin.qq.com`、`*.qpic.cn`、`*.qlogo.cn`）。
pub fn validate_wechat_image_url(raw: &str) -> AppResult<Url> {
    let parsed = validate_public_image_url(raw)?;
    let host = parsed
        .host_str()
        .unwrap_or("")
        .trim_end_matches('.')
        .to_ascii_lowercase();
    let allowed = host == "mp.weixin.qq.com"
        || host == "qpic.cn"
        || host.ends_with(".qpic.cn")
        || host == "qlogo.cn"
        || host.ends_with(".qlogo.cn");
    if !allowed {
        return Err(AppError::Validation(format!(
            "微信公众号图片域名不在白名单内: {host}"
        )));
    }
    Ok(parsed)
}

/// 判断主机名或 IP 字面量是否为可访问公网地址。
pub fn is_public_host(raw_host: &str) -> bool {
    let host = raw_host
        .trim()
        .trim_start_matches('[')
        .trim_end_matches(']')
        .trim_end_matches('.')
        .to_ascii_lowercase();
    if host.is_empty() {
        return false;
    }
    if let Ok(ip) = host.parse::<IpAddr>() {
        return !is_blocked_ip(ip);
    }
    !(host == "localhost"
        || host.ends_with(".localhost")
        || host.ends_with(".local")
        || host.ends_with(".internal"))
}

pub fn is_blocked_ip(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => {
            v4.is_unspecified()
                || v4.is_loopback()
                || v4.is_private()
                || v4.is_link_local()
                || v4.is_multicast()
                || v4.is_broadcast()
                || v4.is_documentation()
        }
        IpAddr::V6(v6) => {
            if let Some(mapped) = v6.to_ipv4_mapped() {
                return is_blocked_ip(IpAddr::V4(mapped));
            }
            let seg0 = v6.segments()[0];
            let is_ula = (seg0 & 0xFE00) == 0xFC00;
            let is_link_local = (seg0 & 0xFFC0) == 0xFE80;
            v6.is_unspecified() || v6.is_loopback() || v6.is_multicast() || is_ula || is_link_local
        }
    }
}

/// 对目标域名执行 DNS 解析，确认全部 IP 均为公网地址（防 DNS 指向内网）。
fn verify_dns_public(url: &Url) -> AppResult<()> {
    let host = url
        .host_str()
        .ok_or_else(|| AppError::Validation("链接缺少主机名".into()))?;
    if !is_public_host(host) {
        return Err(AppError::Validation(format!("拒绝访问非公开地址: {host}")));
    }
    if host
        .trim_start_matches('[')
        .trim_end_matches(']')
        .parse::<IpAddr>()
        .is_ok()
    {
        return Ok(());
    }
    let addrs = (host, 443)
        .to_socket_addrs()
        .map_err(|err| AppError::Internal(format!("域名解析失败 ({host}): {err}")))?;
    let mut saw_any = false;
    for addr in addrs {
        saw_any = true;
        if is_blocked_ip(addr.ip()) {
            return Err(AppError::Validation(format!(
                "拒绝访问解析到内网或保留地址的域名: {host}"
            )));
        }
    }
    if !saw_any {
        return Err(AppError::Internal(format!("域名未返回可用地址: {host}")));
    }
    Ok(())
}

pub struct FetchedResponse {
    pub final_url: Url,
    pub content_type: String,
    pub body: Vec<u8>,
}

/// 受 SSRF 保护的公开 HTTPS GET，手动逐跳校验最多 `MAX_REDIRECTS` 次重定向。
pub fn fetch_public_bytes<F>(
    initial_url: Url,
    max_bytes: usize,
    timeout: Duration,
    referer: Option<&str>,
    validate_hop: F,
) -> AppResult<FetchedResponse>
where
    F: Fn(&str) -> AppResult<Url>,
{
    let tls = ureq::tls::TlsConfig::builder()
        .provider(ureq::tls::TlsProvider::NativeTls)
        .root_certs(ureq::tls::RootCerts::PlatformVerifier)
        .build();
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .tls_config(tls)
        .http_status_as_error(false)
        .max_redirects(0)
        .timeout_global(Some(timeout))
        .build()
        .into();

    let mut current = initial_url;
    for hop in 0..=MAX_REDIRECTS {
        verify_dns_public(&current)?;
        let mut req = agent
            .get(current.as_str())
            .header("User-Agent", DEFAULT_USER_AGENT)
            .header(
                "Accept",
                "text/html,application/xhtml+xml,image/avif,image/webp,image/png,image/jpeg,image/gif,*/*;q=0.8",
            );
        if let Some(ref_url) = referer {
            req = req.header("Referer", ref_url);
        }
        let mut resp = req
            .call()
            .map_err(|err| AppError::Internal(format!("网络请求失败: {err}")))?;
        let status = resp.status().as_u16();
        if matches!(status, 301 | 302 | 303 | 307 | 308) {
            if hop >= MAX_REDIRECTS {
                return Err(AppError::Validation("页面重定向次数超过 10 次上限".into()));
            }
            let location = resp
                .headers()
                .get("location")
                .and_then(|v| v.to_str().ok())
                .ok_or_else(|| AppError::Validation("重定向响应缺少 Location 地址".into()))?;
            let joined = current
                .join(location)
                .map_err(|err| AppError::Validation(format!("无效的重定向地址: {err}")))?;
            current = validate_hop(joined.as_str())?;
            continue;
        }
        if status != 200 {
            return Err(AppError::Validation(format!(
                "目标地址返回状态码 {status}，无法获取完整内容"
            )));
        }
        let content_type = resp
            .headers()
            .get("content-type")
            .and_then(|v| v.to_str().ok())
            .unwrap_or("")
            .to_owned();
        let mut limited = resp.body_mut().as_reader().take((max_bytes as u64) + 1);
        let mut body = Vec::new();
        limited
            .read_to_end(&mut body)
            .map_err(|err| AppError::Internal(format!("读取响应内容失败: {err}")))?;
        if body.len() > max_bytes {
            return Err(AppError::Validation(format!(
                "响应体积超过上限（{} MB）",
                max_bytes / (1024 * 1024)
            )));
        }
        return Ok(FetchedResponse {
            final_url: current,
            content_type,
            body,
        });
    }
    Err(AppError::Validation("重定向次数超限".into()))
}
