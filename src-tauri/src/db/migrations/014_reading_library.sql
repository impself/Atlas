-- 版本 14（阶段 D）：阅读馆核心表（articles、article_blocks、article_images、article_reading_states）。
-- 所有主键使用 UUIDv7，持久化时间戳使用 UTC RFC3339，图片仅保存 Atlas 相对路径 `assets/<hash>.<ext>`。

CREATE TABLE articles (
    id                    TEXT PRIMARY KEY,
    title                 TEXT NOT NULL,
    author                TEXT NOT NULL DEFAULT '',
    source_url            TEXT NOT NULL,
    source_domain         TEXT NOT NULL DEFAULT '',
    published_at          TEXT NOT NULL DEFAULT '',
    content_hash          TEXT NOT NULL,
    original_content_hash TEXT,
    markdown              TEXT NOT NULL,
    image_count           INTEGER NOT NULL DEFAULT 0,
    created_at            TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    UNIQUE (source_url, content_hash)
);

CREATE INDEX idx_articles_created ON articles (created_at DESC, id ASC);
CREATE INDEX idx_articles_source ON articles (source_url, created_at DESC);
CREATE INDEX idx_articles_domain ON articles (source_domain);

CREATE TABLE article_blocks (
    article_id TEXT NOT NULL REFERENCES articles(id) ON DELETE CASCADE,
    block_id   TEXT NOT NULL,
    seq        INTEGER NOT NULL,
    kind       TEXT NOT NULL CHECK (kind IN ('heading', 'code', 'table', 'paragraph', 'image')),
    text       TEXT NOT NULL,
    PRIMARY KEY (article_id, block_id)
);

CREATE INDEX idx_article_blocks_seq ON article_blocks (article_id, seq);

CREATE TABLE article_images (
    article_id TEXT NOT NULL REFERENCES articles(id) ON DELETE CASCADE,
    image_id   TEXT NOT NULL,
    source_url TEXT NOT NULL DEFAULT '',
    alt        TEXT NOT NULL DEFAULT '',
    mime       TEXT NOT NULL,
    rel_path   TEXT NOT NULL,
    PRIMARY KEY (article_id, image_id)
);

CREATE TABLE article_reading_states (
    article_id   TEXT PRIMARY KEY REFERENCES articles(id) ON DELETE CASCADE,
    favorited_at TEXT,
    status       TEXT NOT NULL DEFAULT 'unread' CHECK (status IN ('unread', 'reading', 'read', 'revisit')),
    updated_at   TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now'))
);
