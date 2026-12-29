-- 版本 15（阶段 E）：AI 阅读分析、背景设置、阅读反馈、分类与标签图谱。
-- 所有新表沿用 UTC RFC3339 时间戳与外键约束；删除文章时级联清理其分析、反馈、分类与标签映射。

CREATE TABLE reading_preferences (
    id                       INTEGER PRIMARY KEY CHECK (id = 1),
    project                  TEXT NOT NULL DEFAULT '',
    goal                     TEXT NOT NULL DEFAULT '',
    focus                    TEXT NOT NULL DEFAULT '',
    knowledge                TEXT NOT NULL DEFAULT '',
    display_name             TEXT NOT NULL DEFAULT '',
    background               TEXT NOT NULL DEFAULT '',
    interests_json           TEXT NOT NULL DEFAULT '[]',
    depth                    TEXT NOT NULL DEFAULT 'practical' CHECK (depth IN ('beginner', 'practical', 'advanced')),
    max_import_concurrency   INTEGER NOT NULL DEFAULT 2,
    max_analysis_concurrency INTEGER NOT NULL DEFAULT 2,
    request_timeout_secs     INTEGER NOT NULL DEFAULT 180,
    max_article_chars        INTEGER NOT NULL DEFAULT 80000,
    max_images               INTEGER NOT NULL DEFAULT 20,
    max_chat_input_chars     INTEGER NOT NULL DEFAULT 24000,
    max_chat_output_tokens   INTEGER NOT NULL DEFAULT 16384,
    updated_at               TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now'))
);

CREATE TABLE reading_feedback (
    article_id TEXT PRIMARY KEY REFERENCES articles(id) ON DELETE CASCADE,
    rating     TEXT NOT NULL CHECK (rating IN ('useful', 'not_useful', 'misjudged', 'mastered')),
    note       TEXT NOT NULL DEFAULT '',
    updated_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now'))
);

CREATE INDEX idx_reading_feedback_updated ON reading_feedback (updated_at DESC);

CREATE TABLE article_analyses (
    id                   TEXT PRIMARY KEY,
    article_id           TEXT NOT NULL REFERENCES articles(id) ON DELETE CASCADE,
    content_hash         TEXT NOT NULL,
    mode                 TEXT NOT NULL CHECK (mode IN ('card', 'deep')),
    reading_verdict      TEXT NOT NULL CHECK (reading_verdict IN ('read', 'skim', 'skip')),
    reason               TEXT NOT NULL,
    markdown             TEXT NOT NULL,
    evidence_json        TEXT NOT NULL,
    assessment_json      TEXT NOT NULL,
    classification_json  TEXT NOT NULL,
    reading_context_json TEXT NOT NULL,
    model_name           TEXT NOT NULL,
    image_count          INTEGER NOT NULL DEFAULT 0,
    created_at           TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now'))
);

CREATE INDEX idx_article_analyses_article ON article_analyses (article_id, created_at DESC);

CREATE TABLE article_classifications (
    article_id TEXT PRIMARY KEY REFERENCES articles(id) ON DELETE CASCADE,
    category   TEXT NOT NULL CHECK (category <> ''),
    tags_json  TEXT NOT NULL DEFAULT '[]',
    manual     INTEGER NOT NULL DEFAULT 0 CHECK (manual IN (0, 1)),
    updated_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now'))
);

CREATE TABLE article_tags (
    article_id TEXT NOT NULL REFERENCES articles(id) ON DELETE CASCADE,
    tag        TEXT NOT NULL,
    PRIMARY KEY (article_id, tag)
);

CREATE INDEX idx_article_tags_tag ON article_tags (tag);

CREATE TABLE tag_aliases (
    alias      TEXT PRIMARY KEY,
    canonical  TEXT NOT NULL,
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now'))
);

CREATE TABLE tag_relations (
    tag        TEXT PRIMARY KEY,
    parent     TEXT NOT NULL,
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now'))
);

CREATE TABLE tag_merge_suggestions (
    alias      TEXT NOT NULL,
    canonical  TEXT NOT NULL,
    reason     TEXT NOT NULL DEFAULT '',
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    PRIMARY KEY (alias, canonical)
);
