//! 阅读馆网页与微信公众号文章导入模块（SSR/公网校验、HTML5 解析、Markdown 与片段提取）。

pub mod extract;
pub mod html_dom;
pub mod network;

pub use extract::{
    ExtractedArticle, ExtractedImage, ImportLimits, extract_html_article, import_from_url,
};
pub use network::canonical_source_url;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::DbHandle;
    use crate::services::asset_service::AssetService;
    use network::{validate_public_image_url, validate_wechat_image_url};

    struct TempDb {
        dir: std::path::PathBuf,
        db: DbHandle,
    }

    impl TempDb {
        fn new(label: &str) -> Self {
            let dir = std::env::temp_dir()
                .join(format!("atlas-importer-{label}-{}", uuid::Uuid::now_v7()));
            std::fs::create_dir_all(&dir).expect("temp dir");
            let db = DbHandle::open(&dir).expect("db");
            Self { dir, db }
        }
    }

    impl Drop for TempDb {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.dir);
        }
    }

    #[test]
    fn canonical_url_enforces_public_https_without_home_or_credentials() {
        let u = canonical_source_url("https://example.com/posts/1#section").expect("ok");
        assert_eq!(u.as_str(), "https://example.com/posts/1");

        assert!(canonical_source_url("http://example.com/posts/1").is_err());
        assert!(canonical_source_url("https://example.com/").is_err());
        assert!(canonical_source_url("https://user:pass@example.com/a").is_err());
        assert!(canonical_source_url("https://example.com:8443/a").is_err());
        assert!(canonical_source_url("https://localhost/a").is_err());
        assert!(canonical_source_url("https://127.0.0.1/a").is_err());
        assert!(canonical_source_url("https://192.168.1.1/a").is_err());
        assert!(canonical_source_url("https://[::1]/a").is_err());
        assert!(canonical_source_url("https://169.254.169.254/latest/meta-data").is_err());

        assert!(validate_wechat_image_url("https://mmbiz.qpic.cn/mmbiz_png/abc").is_ok());
        assert!(validate_wechat_image_url("https://evil.example.com/a.png").is_err());
        assert!(validate_public_image_url("https://cdn.example.com/a.png").is_ok());
    }

    #[test]
    fn extracts_wechat_and_webpage_articles_with_deterministic_hash() {
        let env = TempDb::new("extract");
        let assets = AssetService::new(env.db.clone());
        let limits = ImportLimits::default();

        let wechat_html = r#"
        <html><head><title>fallback</title></head><body>
          <h1 id="activity-name">深入理解 Rust 所有权</h1>
          <a id="js_name">技术团队</a>
          <em id="publish_time">2026-12-01</em>
          <div id="js_content">
            <p>第一段讨论所有权与借用检查器如何消除数据竞争。</p>
            <pre><code>fn main() { println!("hi"); }</code></pre>
            <div class="js_ad_link">广告忽略</div>
          </div>
        </body></html>"#;

        let a1 = extract_html_article(
            "https://mp.weixin.qq.com/s/test123",
            wechat_html,
            true,
            &assets,
            &limits,
            false,
        )
        .expect("wechat ok");
        let a2 = extract_html_article(
            "https://mp.weixin.qq.com/s/test123#frag",
            wechat_html,
            true,
            &assets,
            &limits,
            false,
        )
        .expect("wechat ok 2");
        assert_eq!(a1.title, "深入理解 Rust 所有权");
        assert_eq!(a1.author, "技术团队");
        assert_eq!(a1.content_hash, a2.content_hash);
        assert!(!a1.markdown.contains("广告忽略"));
        assert!(a1.blocks.iter().any(|b| b.block_id == "block_0001"));

        // 缺少 #js_content 提示可能触发验证
        let missing = extract_html_article(
            "https://mp.weixin.qq.com/s/verify",
            "<html><body>环境异常</body></html>",
            true,
            &assets,
            &limits,
            false,
        );
        assert!(missing.unwrap_err().to_string().contains("验证"));

        // 通用网页提取排除导航并解析相对链接、表格与代码
        let long_para = "Rust 的编译器通过静态借用分析确保并发程序安全，避免悬垂引用和二次释放，\
            同时配合无畏并发理念显著降低了线上故障排查成本，适合长期维护的桌面与基础架构软件。";
        let web_html = format!(
            r#"<html><head><title>Web Guide</title></head><body>
              <nav><a href="/home">首页</a><a href="/about">关于</a></nav>
              <article>
                <h1>系统设计笔记</h1>
                <p>{long_para}{long_para}{long_para}</p>
                <p>参考 <a href="../docs/spec.html">规范文档</a></p>
                <table><thead><tr><th>项</th><th>值</th></tr></thead><tbody><tr><td>模式</td><td>WAL</td></tr></tbody></table>
                <pre><code>let x = 1;</code></pre>
              </article>
            </body></html>"#
        );
        let w = extract_html_article(
            "https://docs.example.com/guide/intro.html",
            &web_html,
            false,
            &assets,
            &limits,
            false,
        )
        .expect("webpage ok");
        assert_eq!(w.title, "系统设计笔记");
        assert!(!w.markdown.contains("首页"));
        assert!(
            w.markdown
                .contains("https://docs.example.com/docs/spec.html")
        );
        assert!(w.markdown.contains("| 模式 | WAL |"));
    }

    #[test]
    fn rejects_animated_gif_and_article_over_limit() {
        let env = TempDb::new("limits");
        let assets = AssetService::new(env.db.clone());

        // 含两个 0x2C image descriptor 的 GIF89a 伪动图字节
        let animated_gif: Vec<u8> = vec![
            b'G', b'I', b'F', b'8', b'9', b'a', 1, 0, 1, 0, 0, 0, 0, 0x2C, 0, 0, 0, 0, 1, 0, 1, 0,
            0, 0x02, 0x00, 0x2C, 0, 0, 0, 0, 1, 0, 1, 0, 0, 0x02, 0x00, 0x3B,
        ];
        assert!(
            assets
                .save_image_checked(&animated_gif, Some("gif"), 1024 * 1024, 25_000_000)
                .is_err()
        );

        let limits = ImportLimits {
            max_article_chars: 10,
            ..ImportLimits::default()
        };
        let err = extract_html_article(
            "https://mp.weixin.qq.com/s/long",
            r#"<html><body><div id="js_content"><p>这是一段超过十个字符的微信测试正文内容。</p></div></body></html>"#,
            true,
            &assets,
            &limits,
            false,
        );
        assert!(err.is_err());
    }
}
