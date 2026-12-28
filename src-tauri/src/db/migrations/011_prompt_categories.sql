-- 提示词多级分类表：删除父分类时子分类通过 ON DELETE SET NULL 安全保留（服务层亦支持上移至原父级）。
CREATE TABLE prompt_categories (
    id         TEXT    PRIMARY KEY,
    parent_id  TEXT    REFERENCES prompt_categories(id) ON DELETE SET NULL,
    name       TEXT    NOT NULL,
    sort_order INTEGER NOT NULL DEFAULT 0,
    created_at TEXT    NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    updated_at TEXT    NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now'))
);

CREATE INDEX idx_prompt_categories_parent ON prompt_categories (parent_id, sort_order);
