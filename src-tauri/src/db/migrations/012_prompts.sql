-- 提示词主表：纯文本正文，自由标签以 JSON 数组持久化；
-- 删除分类时通过 ON DELETE SET NULL 完整保留提示词并自动归入「未分类」。
CREATE TABLE prompts (
    id           TEXT    PRIMARY KEY,
    category_id  TEXT    REFERENCES prompt_categories(id) ON DELETE SET NULL,
    title        TEXT    NOT NULL,
    content      TEXT    NOT NULL DEFAULT '',
    tags_json    TEXT    NOT NULL DEFAULT '[]' CHECK (json_valid(tags_json)),
    is_favorite  INTEGER NOT NULL DEFAULT 0,
    is_pinned    INTEGER NOT NULL DEFAULT 0,
    usage_count  INTEGER NOT NULL DEFAULT 0,
    last_used_at TEXT,
    sort_order   INTEGER NOT NULL DEFAULT 0,
    created_at   TEXT    NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    updated_at   TEXT    NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now'))
);

CREATE INDEX idx_prompts_category ON prompts (category_id);
CREATE INDEX idx_prompts_updated ON prompts (updated_at DESC);
CREATE INDEX idx_prompts_last_used ON prompts (last_used_at DESC);
