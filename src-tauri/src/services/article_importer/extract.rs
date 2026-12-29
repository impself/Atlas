//! 文章正文提取（微信公众号 + 通用技术博客/文档站）、图片去重落盘与版本指纹计算。

use std::{
    collections::HashSet,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

use serde::Serialize;
use sha2::{Digest, Sha256};
use url::Url;

use crate::domain::error::{AppError, AppResult};
use crate::services::asset_service::AssetService;

use super::html_dom::{ArenaDom, ExtractedBlock, NodeId, dom_to_markdown, extract_blocks};
use super::network::{
    MAX_HTML_BYTES, canonical_source_url, fetch_public_bytes, validate_public_image_url,
    validate_wechat_image_url,
};

pub const DEFAULT_MAX_ARTICLE_CHARS: usize = 80_000;
pub const DEFAULT_MAX_IMAGES: usize = 20;
pub const DEFAULT_MAX_IMAGE_BYTES: usize = 5 * 1024 * 1024;
pub const DEFAULT_MAX_TOTAL_IMAGE_BYTES: usize = 25 * 1024 * 1024;
pub const DEFAULT_MAX_IMAGE_PIXELS: u64 = 25_000_000;
const MIN_WEBPAGE_BODY_CHARS: usize = 200;

#[derive(Debug, Clone)]
pub struct ImportLimits {
    pub max_article_chars: usize,
    pub max_images: usize,
    pub max_image_bytes: usize,
    pub max_total_image_bytes: usize,
    pub max_image_pixels: u64,
    pub timeout: Duration,
}

impl Default for ImportLimits {
    fn default() -> Self {
        Self {
            max_article_chars: DEFAULT_MAX_ARTICLE_CHARS,
            max_images: DEFAULT_MAX_IMAGES,
            max_image_bytes: DEFAULT_MAX_IMAGE_BYTES,
            max_total_image_bytes: DEFAULT_MAX_TOTAL_IMAGE_BYTES,
            max_image_pixels: DEFAULT_MAX_IMAGE_PIXELS,
            timeout: Duration::from_secs(60),
        }
    }
}

#[derive(Debug, Clone)]
pub struct ExtractedImage {
    pub image_id: String,
    pub source_url: String,
    pub alt: String,
    pub mime: String,
    pub rel_path: String,
}

#[derive(Debug, Clone)]
pub struct ExtractedArticle {
    pub title: String,
    pub author: String,
    pub source_url: String,
    pub source_domain: String,
    pub published_at: String,
    pub content_hash: String,
    pub markdown: String,
    pub blocks: Vec<ExtractedBlock>,
    pub images: Vec<ExtractedImage>,
    pub skipped_images: u32,
    pub warnings: Vec<String>,
}

/// 参与 `content_hash` 计算的图片摘要（使用 Atlas 相对路径保证跨机器确定性）。
#[derive(Serialize)]
struct HashImage<'a> {
    id: &'a str,
    url: &'a str,
    alt: &'a str,
    mime: &'a str,
    rel_path: &'a str,
}

#[derive(Serialize)]
struct HashPayload<'a> {
    title: &'a str,
    author: &'a str,
    markdown: &'a str,
    images: &'a [HashImage<'a>],
}

/// 从公开 HTTPS URL 下载并提取完整离线文章。
pub fn import_from_url(
    raw_url: &str,
    assets: &AssetService,
    limits: &ImportLimits,
) -> AppResult<ExtractedArticle> {
    import_from_url_with_cancel(raw_url, assets, limits, None)
}

/// 支持协作取消的 URL 导入入口（在抓取前、抓取后与每张图片下载前检查取消标志）。
pub fn import_from_url_with_cancel(
    raw_url: &str,
    assets: &AssetService,
    limits: &ImportLimits,
    cancel: Option<&Arc<AtomicBool>>,
) -> AppResult<ExtractedArticle> {
    if cancel.is_some_and(|c| c.load(Ordering::Relaxed)) {
        return Err(AppError::Cancelled("任务已取消".into()));
    }
    let canonical = canonical_source_url(raw_url)?;
    let resp = fetch_public_bytes(
        canonical.clone(),
        MAX_HTML_BYTES,
        limits.timeout,
        None,
        canonical_source_url,
    )?;
    if cancel.is_some_and(|c| c.load(Ordering::Relaxed)) {
        return Err(AppError::Cancelled("任务已取消".into()));
    }
    let ct_lower = resp.content_type.to_ascii_lowercase();
    if !ct_lower.is_empty()
        && !ct_lower.contains("text/html")
        && !ct_lower.contains("application/xhtml")
    {
        return Err(AppError::Validation(format!(
            "目标地址不是 HTML 网页（Content-Type: {}）",
            resp.content_type
        )));
    }
    let html = String::from_utf8(resp.body)
        .map_err(|_| AppError::Validation("页面不是有效的 UTF-8 编码 HTML".into()))?;
    let final_url_str = resp.final_url.as_str();
    let is_wechat = resp
        .final_url
        .host_str()
        .is_some_and(|h| h.eq_ignore_ascii_case("mp.weixin.qq.com"));

    extract_html_article_with_cancel(
        final_url_str,
        &html,
        is_wechat,
        assets,
        limits,
        true,
        cancel,
    )
}

/// 从已获取的 HTML 文本提取文章（供真实导入与无网单测共用）。
pub fn extract_html_article(
    source_url: &str,
    html: &str,
    is_wechat: bool,
    assets: &AssetService,
    limits: &ImportLimits,
    download_images: bool,
) -> AppResult<ExtractedArticle> {
    extract_html_article_with_cancel(
        source_url,
        html,
        is_wechat,
        assets,
        limits,
        download_images,
        None,
    )
}

pub fn extract_html_article_with_cancel(
    source_url: &str,
    html: &str,
    is_wechat: bool,
    assets: &AssetService,
    limits: &ImportLimits,
    download_images: bool,
    cancel: Option<&Arc<AtomicBool>>,
) -> AppResult<ExtractedArticle> {
    let canonical = canonical_source_url(source_url)?;
    let source_domain = canonical.host_str().unwrap_or("").to_ascii_lowercase();
    let dom = ArenaDom::parse(html);

    let (title, author, published_at, content_root, skip_nodes) = if is_wechat {
        extract_wechat_container(&dom)?
    } else {
        extract_webpage_container(&dom)?
    };

    let clean_text = dom.clean_text(content_root, &skip_nodes);
    let plain_chars = clean_text.chars().count();
    if plain_chars == 0 {
        return Err(AppError::Validation("提取到的文章正文为空".into()));
    }
    if plain_chars > limits.max_article_chars {
        return Err(AppError::Validation(format!(
            "文章正文共 {plain_chars} 个字符，超过上限 {} 个字符",
            limits.max_article_chars
        )));
    }

    // 处理正文中的静态图片（微信严格校验图床与下载失败；通用网页单图失败可跳过）
    let img_nodes = dom.find_all(content_root, &|id| {
        !skip_nodes.contains(&id) && dom.tag(id).as_deref() == Some("img")
    });
    if img_nodes.len() > limits.max_images {
        return Err(AppError::Validation(format!(
            "文章包含 {} 张图片，超过单篇上限 {}",
            img_nodes.len(),
            limits.max_images
        )));
    }

    let mut images = Vec::new();
    let mut warnings = Vec::new();
    let mut skipped_images: u32 = 0;
    let mut total_img_bytes: usize = 0;

    for (idx, img_node) in img_nodes.into_iter().enumerate() {
        if cancel.is_some_and(|c| c.load(Ordering::Relaxed)) {
            return Err(AppError::Cancelled("任务已取消".into()));
        }
        let image_id = format!("image_{:03}", idx + 1);
        let alt = dom
            .attr(img_node, "alt")
            .unwrap_or_default()
            .trim()
            .to_owned();
        if !download_images {
            skipped_images += 1;
            continue;
        }
        let raw_src = pick_image_url(&dom, img_node, is_wechat);
        let Some(raw_src) = raw_src else {
            if is_wechat {
                return Err(AppError::Validation("微信文章存在缺少地址的图片".into()));
            }
            skipped_images += 1;
            continue;
        };
        let resolved_str = canonical
            .join(raw_src.trim())
            .map(|u| u.to_string())
            .unwrap_or_else(|_| raw_src.clone());

        let checked_url = if is_wechat {
            validate_wechat_image_url(&resolved_str)
        } else {
            validate_public_image_url(&resolved_str)
        };
        let img_url = match checked_url {
            Ok(u) => u,
            Err(err) => {
                if is_wechat {
                    return Err(err);
                }
                skipped_images += 1;
                warnings.push(format!("跳过无效图片 {image_id}: {err}"));
                continue;
            }
        };

        let remaining = limits.max_total_image_bytes.saturating_sub(total_img_bytes);
        if remaining == 0 {
            return Err(AppError::Validation(format!(
                "文章图片总大小超过上限 {} MB",
                limits.max_total_image_bytes / (1024 * 1024)
            )));
        }
        let per_limit = limits.max_image_bytes.min(remaining);
        let fetched = fetch_public_bytes(
            img_url.clone(),
            per_limit,
            limits.timeout,
            Some(canonical.as_str()),
            if is_wechat {
                validate_wechat_image_url
            } else {
                validate_public_image_url
            },
        );
        let fetched = match fetched {
            Ok(r) => r,
            Err(err) => {
                // 超限错误始终中止整篇；微信图片下载失败中止整篇
                let msg = err.to_string();
                if msg.contains("超过上限") || is_wechat {
                    return Err(err);
                }
                skipped_images += 1;
                warnings.push(format!("跳过下载失败的图片 {image_id}: {msg}"));
                continue;
            }
        };
        let ext_hint = image_ext_from_url_or_ct(&fetched.final_url, &fetched.content_type);
        match assets.save_image_checked(
            &fetched.body,
            ext_hint,
            limits.max_image_bytes,
            limits.max_image_pixels,
        ) {
            Ok((rel_path, mime, _created_new)) => {
                total_img_bytes = total_img_bytes.saturating_add(fetched.body.len());
                dom.set_attr(img_node, "data-atlas-image-id", image_id.clone());
                dom.set_attr(img_node, "data-atlas-image-rel", rel_path.clone());
                images.push(ExtractedImage {
                    image_id,
                    source_url: img_url.to_string(),
                    alt,
                    mime: mime.to_owned(),
                    rel_path,
                });
            }
            Err(err) => {
                let placeholder = if alt.is_empty() {
                    format!("[不支持的图片 {image_id}：已忽略]")
                } else {
                    format!("[不支持的图片 {image_id}（{alt}）：已忽略]")
                };
                dom.set_attr(img_node, "data-atlas-image-placeholder", placeholder);
                skipped_images += 1;
                warnings.push(format!("图片 {image_id} 未保存: {err}"));
            }
        }
    }

    let markdown = dom_to_markdown(&dom, content_root, &skip_nodes, canonical.as_str());
    let md_chars = markdown.chars().count();
    if md_chars == 0 {
        return Err(AppError::Validation("转换后的 Markdown 正文为空".into()));
    }
    if md_chars > limits.max_article_chars {
        return Err(AppError::Validation(format!(
            "转换后的 Markdown 共 {md_chars} 个字符，超过上限 {} 个字符",
            limits.max_article_chars
        )));
    }

    let blocks = extract_blocks(&dom, content_root, &skip_nodes);
    let hash_images: Vec<HashImage<'_>> = images
        .iter()
        .map(|img| HashImage {
            id: &img.image_id,
            url: &img.source_url,
            alt: &img.alt,
            mime: &img.mime,
            rel_path: &img.rel_path,
        })
        .collect();
    let payload_json = serde_json::to_string(&HashPayload {
        title: &title,
        author: &author,
        markdown: &markdown,
        images: &hash_images,
    })
    .map_err(|err| AppError::Internal(format!("计算文章指纹失败: {err}")))?;
    let content_hash = hex::encode(Sha256::digest(payload_json.as_bytes()));

    Ok(ExtractedArticle {
        title,
        author,
        source_url: canonical.to_string(),
        source_domain,
        published_at,
        content_hash,
        markdown,
        blocks,
        images,
        skipped_images,
        warnings,
    })
}

fn extract_wechat_container(
    dom: &ArenaDom,
) -> AppResult<(String, String, String, NodeId, HashSet<NodeId>)> {
    let Some(content_root) = dom.find_by_id("js_content") else {
        return Err(AppError::Validation(
            "未能找到微信公众号正文区域（可能触发了访问验证、文章已删除或页面结构变更）".into(),
        ));
    };
    let mut skip = HashSet::new();
    for id in dom.find_all(content_root, &|n| {
        matches!(
            dom.tag(n).as_deref(),
            Some("script" | "style" | "noscript" | "iframe")
        ) || dom.has_class(n, "js_ad_link")
            || dom.has_class(n, "weapp_display_element")
            || dom.attr(n, "data-type").as_deref() == Some("ad")
    }) {
        skip.insert(id);
    }

    let title = first_text(
        dom,
        &[
            dom.find_by_id("activity-name"),
            find_first_by_class(dom, "rich_media_title"),
            find_meta(dom, "property", "og:title"),
            find_first_tag(dom, "title"),
        ],
    )
    .unwrap_or_else(|| "未命名微信文章".into());

    let author = first_text(
        dom,
        &[
            dom.find_by_id("js_author_name"),
            dom.find_by_id("js_name"),
            find_first_by_class(dom, "rich_media_meta_nickname"),
        ],
    )
    .unwrap_or_default();

    let published_at = first_text(
        dom,
        &[
            dom.find_by_id("publish_time"),
            dom.find_by_id("js_publish_time"),
        ],
    )
    .unwrap_or_default();

    Ok((title, author, published_at, content_root, skip))
}

fn extract_webpage_container(
    dom: &ArenaDom,
) -> AppResult<(String, String, String, NodeId, HashSet<NodeId>)> {
    let mut skip = HashSet::new();
    for id in dom.find_all(dom.document(), &|n| {
        matches!(
            dom.tag(n).as_deref(),
            Some(
                "script"
                    | "style"
                    | "noscript"
                    | "iframe"
                    | "nav"
                    | "footer"
                    | "aside"
                    | "form"
                    | "button"
            )
        ) || dom.attr(n, "role").as_deref() == Some("navigation")
    }) {
        skip.insert(id);
    }

    let is_article_meta = find_meta_value(dom, "property", "og:type")
        .is_some_and(|v| v.eq_ignore_ascii_case("article"));

    let mut chosen: Option<NodeId> = None;
    let selectors: &[&dyn Fn(NodeId) -> bool] = &[
        &|n| dom.tag(n).as_deref() == Some("article"),
        &|n| dom.attr(n, "itemprop").as_deref() == Some("articleBody"),
        &|n| dom.has_class(n, "post-content"),
        &|n| dom.has_class(n, "article-content"),
        &|n| dom.has_class(n, "entry-content"),
        &|n| dom.has_class(n, "markdown-body"),
        &|n| dom.tag(n).as_deref() == Some("main"),
    ];

    for matcher in selectors {
        let mut best_in_group: Option<(NodeId, usize)> = None;
        for cand in dom.find_all(dom.document(), matcher) {
            if skip.contains(&cand) {
                continue;
            }
            let text = dom.clean_text(cand, &skip);
            let char_count = text.chars().filter(|c| !c.is_whitespace()).count();
            if char_count < MIN_WEBPAGE_BODY_CHARS {
                continue;
            }
            let link_chars = dom.link_text_len(cand, &skip);
            let density = (link_chars as f64) / (char_count.max(1) as f64);
            if density >= 0.5 {
                continue;
            }
            if !is_article_meta {
                best_in_group = Some((cand, char_count));
                break;
            }
            if best_in_group.is_none_or(|(_, prev)| char_count > prev) {
                best_in_group = Some((cand, char_count));
            }
        }
        if let Some((node, _)) = best_in_group {
            chosen = Some(node);
            break;
        }
    }

    // 兜底可读性打分（无 nav/header/footer/aside 祖先、linkDensity <= 0.6）
    if chosen.is_none() {
        let mut best: Option<(NodeId, f64)> = None;
        for cand in dom.find_all(dom.document(), &|n| {
            matches!(
                dom.tag(n).as_deref(),
                Some("article" | "main" | "div" | "section" | "td")
            )
        }) {
            if skip.contains(&cand)
                || dom.has_ancestor_tag(cand, &["nav", "header", "footer", "aside"])
            {
                continue;
            }
            let score = readability_score(dom, cand, &skip);
            if score > 0.0 && best.is_none_or(|(_, s)| score > s) {
                best = Some((cand, score));
            }
        }
        if let Some((mut node, mut best_score)) = best {
            // 向得分 >= 0.8 * best 的子节点收敛，避免把整页外壳带入
            loop {
                let mut next_child = None;
                for c in dom.children(node) {
                    if skip.contains(&c) {
                        continue;
                    }
                    let sc = readability_score(dom, c, &skip);
                    if sc >= best_score * 0.8 {
                        next_child = Some((c, sc));
                        break;
                    }
                }
                match next_child {
                    Some((c, sc)) => {
                        node = c;
                        best_score = sc;
                    }
                    None => break,
                }
            }
            chosen = Some(node);
        }
    }

    let content_root = chosen.ok_or_else(|| {
        AppError::Validation("未能识别网页正文区域（正文过短、链接密度过高或需登录验证）".into())
    })?;

    let title = find_meta_value(dom, "property", "og:title")
        .or_else(|| find_meta_value(dom, "name", "twitter:title"))
        .or_else(|| {
            first_text(
                dom,
                &[find_first_tag(dom, "h1"), find_first_tag(dom, "title")],
            )
        })
        .unwrap_or_else(|| "未命名网页文章".into());

    let author = find_meta_value(dom, "name", "author")
        .or_else(|| {
            let rel = dom
                .find_all(dom.document(), &|n| {
                    dom.attr(n, "rel").as_deref() == Some("author")
                        || dom.attr(n, "itemprop").as_deref() == Some("author")
                })
                .into_iter()
                .next();
            first_text(dom, &[rel])
        })
        .unwrap_or_default();

    let published_at = dom
        .find_all(dom.document(), &|n| dom.tag(n).as_deref() == Some("time"))
        .into_iter()
        .find_map(|n| dom.attr(n, "datetime"))
        .or_else(|| find_meta_value(dom, "property", "article:published_time"))
        .or_else(|| find_meta_value(dom, "name", "date"))
        .unwrap_or_default();

    Ok((title, author, published_at, content_root, skip))
}

fn readability_score(dom: &ArenaDom, node: NodeId, skip: &HashSet<NodeId>) -> f64 {
    let text = dom.clean_text(node, skip);
    let chars = text.chars().filter(|c| !c.is_whitespace()).count();
    if chars < MIN_WEBPAGE_BODY_CHARS {
        return 0.0;
    }
    let link_chars = dom.link_text_len(node, skip);
    let density = (link_chars as f64) / (chars.max(1) as f64);
    if density > 0.6 {
        return 0.0;
    }
    let punct = text
        .chars()
        .filter(|c| {
            matches!(
                c,
                '。' | '，' | '；' | '：' | '.' | ',' | ';' | ':' | '!' | '?'
            )
        })
        .count();
    (chars as f64) * (1.0 - density) + (punct as f64) * 2.0
}

fn pick_image_url(dom: &ArenaDom, img_node: NodeId, is_wechat: bool) -> Option<String> {
    let attrs: &[&str] = if is_wechat {
        &["data-src", "src"]
    } else {
        &[
            "data-src",
            "data-original",
            "data-lazy-src",
            "srcset",
            "src",
        ]
    };
    for attr in attrs {
        if let Some(val) = dom.attr(img_node, attr) {
            let trimmed = val.trim();
            if trimmed.is_empty() {
                continue;
            }
            if *attr == "srcset" {
                let first = trimmed.split(',').next().unwrap_or("").trim();
                let url_part = first.split_whitespace().next().unwrap_or("").trim();
                if !url_part.is_empty() {
                    return Some(url_part.to_owned());
                }
            } else {
                return Some(trimmed.to_owned());
            }
        }
    }
    None
}

fn image_ext_from_url_or_ct(url: &Url, content_type: &str) -> Option<&'static str> {
    let ct = content_type.to_ascii_lowercase();
    if ct.contains("png") {
        return Some("png");
    }
    if ct.contains("jpeg") || ct.contains("jpg") {
        return Some("jpg");
    }
    if ct.contains("webp") {
        return Some("webp");
    }
    if ct.contains("gif") {
        return Some("gif");
    }
    let path = url.path().to_ascii_lowercase();
    if path.ends_with(".png") {
        Some("png")
    } else if path.ends_with(".jpg") || path.ends_with(".jpeg") {
        Some("jpg")
    } else if path.ends_with(".webp") {
        Some("webp")
    } else if path.ends_with(".gif") {
        Some("gif")
    } else {
        None
    }
}

fn find_first_tag(dom: &ArenaDom, tag: &str) -> Option<NodeId> {
    dom.find_all(dom.document(), &|n| dom.tag(n).as_deref() == Some(tag))
        .into_iter()
        .next()
}

fn find_first_by_class(dom: &ArenaDom, class_name: &str) -> Option<NodeId> {
    dom.find_all(dom.document(), &|n| dom.has_class(n, class_name))
        .into_iter()
        .next()
}

fn find_meta(dom: &ArenaDom, attr_name: &str, attr_val: &str) -> Option<NodeId> {
    dom.find_all(dom.document(), &|n| {
        dom.tag(n).as_deref() == Some("meta")
            && dom
                .attr(n, attr_name)
                .is_some_and(|v| v.eq_ignore_ascii_case(attr_val))
    })
    .into_iter()
    .next()
}

fn find_meta_value(dom: &ArenaDom, attr_name: &str, attr_val: &str) -> Option<String> {
    let node = find_meta(dom, attr_name, attr_val)?;
    dom.attr(node, "content")
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty())
}

fn first_text(dom: &ArenaDom, candidates: &[Option<NodeId>]) -> Option<String> {
    let empty_skip = HashSet::new();
    for cand in candidates.iter().flatten() {
        let text = if dom.tag(*cand).as_deref() == Some("meta") {
            dom.attr(*cand, "content").unwrap_or_default()
        } else {
            dom.clean_text(*cand, &empty_skip)
        };
        let compact = text.split_whitespace().collect::<Vec<_>>().join(" ");
        if !compact.is_empty() {
            return Some(compact);
        }
    }
    None
}
