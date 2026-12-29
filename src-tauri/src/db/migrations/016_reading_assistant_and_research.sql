-- 版本 16（阶段 F）：单篇阅读助手对话、文章记忆与全馆研究 / 多篇比较报告。

CREATE TABLE article_chat_turns (
    id                 TEXT PRIMARY KEY,
    article_id         TEXT NOT NULL REFERENCES articles(id) ON DELETE CASCADE,
    content_hash       TEXT NOT NULL,
    question           TEXT NOT NULL,
    selection_block_id TEXT NOT NULL DEFAULT '',
    selection_quote    TEXT NOT NULL DEFAULT '',
    analysis_id        TEXT NOT NULL DEFAULT '',
    markdown           TEXT NOT NULL,
    references_json    TEXT NOT NULL DEFAULT '[]',
    context_usage_json TEXT NOT NULL DEFAULT '{}',
    model_name         TEXT NOT NULL DEFAULT '',
    created_at         TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now'))
);

CREATE INDEX idx_chat_turns_article ON article_chat_turns (article_id, content_hash, created_at ASC);

CREATE TABLE article_chat_memories (
    id             TEXT PRIMARY KEY,
    article_id     TEXT NOT NULL REFERENCES articles(id) ON DELETE CASCADE,
    content_hash   TEXT NOT NULL,
    source_turn_id TEXT NOT NULL REFERENCES article_chat_turns(id) ON DELETE CASCADE,
    kind           TEXT NOT NULL CHECK (kind IN ('note', 'correction', 'mastered')),
    content        TEXT NOT NULL,
    created_at     TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    updated_at     TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    UNIQUE (article_id, content_hash, source_turn_id, kind)
);

CREATE INDEX idx_chat_memories_article ON article_chat_memories (article_id, content_hash);

CREATE TABLE research_reports (
    id                   TEXT PRIMARY KEY,
    kind                 TEXT NOT NULL CHECK (kind IN ('research', 'compare')),
    question             TEXT NOT NULL,
    keywords_json        TEXT NOT NULL DEFAULT '[]',
    total_matches        INTEGER NOT NULL DEFAULT 0,
    source_count         INTEGER NOT NULL DEFAULT 0,
    article_ids_json     TEXT NOT NULL DEFAULT '[]',
    markdown             TEXT NOT NULL,
    references_json      TEXT NOT NULL DEFAULT '[]',
    reading_context_json TEXT NOT NULL DEFAULT '{}',
    model_name           TEXT NOT NULL DEFAULT '',
    created_at           TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now'))
);

CREATE INDEX idx_research_reports_created ON research_reports (created_at DESC);
