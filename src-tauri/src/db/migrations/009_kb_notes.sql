-- 009_kb_notes.sql — B1.5：独立知识库笔记表（支持根目录与跨目录同名）

CREATE TABLE kb_notes (
    id               TEXT PRIMARY KEY NOT NULL,        -- UUIDv7
    folder_id        TEXT REFERENCES kb_folders (id) ON DELETE RESTRICT,
    title            TEXT NOT NULL,
    content_md       TEXT NOT NULL DEFAULT '',
    is_favorite      INTEGER NOT NULL DEFAULT 0,
    last_accessed_at TEXT,                             -- 仅打开阅读时更新，不影响 updated_at
    created_at       TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    updated_at       TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now'))
);

CREATE INDEX idx_kb_notes_folder_updated ON kb_notes (folder_id, updated_at);
CREATE INDEX idx_kb_notes_favorite ON kb_notes (is_favorite, updated_at);
CREATE INDEX idx_kb_notes_accessed ON kb_notes (last_accessed_at);
