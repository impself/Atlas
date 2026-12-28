-- 008_kb_folders.sql — B1.1：独立知识库多级目录表

CREATE TABLE kb_folders (
    id         TEXT PRIMARY KEY NOT NULL,              -- UUIDv7
    parent_id  TEXT REFERENCES kb_folders (id) ON DELETE RESTRICT,
    name       TEXT NOT NULL,
    sort_order INTEGER NOT NULL DEFAULT 0,
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    updated_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now'))
);

CREATE INDEX idx_kb_folders_parent ON kb_folders (parent_id, sort_order, name);
