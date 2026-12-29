-- 版本 17（阶段 G）：阅读笔记扩展字段（兼容原 kb_notes）、实践验证记录、学习专题与个人画像历史。

ALTER TABLE kb_notes ADD COLUMN note_kind TEXT NOT NULL DEFAULT 'general'
    CHECK (note_kind IN ('general', 'note', 'question', 'action'));
ALTER TABLE kb_notes ADD COLUMN source_article_id TEXT;
ALTER TABLE kb_notes ADD COLUMN source_content_hash TEXT NOT NULL DEFAULT '';
ALTER TABLE kb_notes ADD COLUMN source_url TEXT NOT NULL DEFAULT '';
ALTER TABLE kb_notes ADD COLUMN source_title TEXT NOT NULL DEFAULT '';
ALTER TABLE kb_notes ADD COLUMN source_block_id TEXT NOT NULL DEFAULT '';
ALTER TABLE kb_notes ADD COLUMN source_turn_id TEXT NOT NULL DEFAULT '';
ALTER TABLE kb_notes ADD COLUMN source_excerpt TEXT NOT NULL DEFAULT '';
ALTER TABLE kb_notes ADD COLUMN source_question TEXT NOT NULL DEFAULT '';
ALTER TABLE kb_notes ADD COLUMN tags_json TEXT NOT NULL DEFAULT '[]';
ALTER TABLE kb_notes ADD COLUMN completed INTEGER NOT NULL DEFAULT 0 CHECK (completed IN (0, 1));
ALTER TABLE kb_notes ADD COLUMN revision INTEGER NOT NULL DEFAULT 1;

CREATE INDEX idx_kb_notes_kind_updated ON kb_notes (note_kind, is_favorite DESC, updated_at DESC);
CREATE INDEX idx_kb_notes_source_article ON kb_notes (source_article_id);

CREATE TABLE practice_runs (
    id                  TEXT PRIMARY KEY,
    note_id             TEXT NOT NULL REFERENCES kb_notes(id) ON DELETE CASCADE,
    source_article_id   TEXT,
    source_content_hash TEXT NOT NULL DEFAULT '',
    title               TEXT NOT NULL,
    environment         TEXT NOT NULL DEFAULT '',
    steps               TEXT NOT NULL DEFAULT '',
    expected            TEXT NOT NULL DEFAULT '',
    actual              TEXT NOT NULL DEFAULT '',
    evidence            TEXT NOT NULL DEFAULT '',
    conclusion          TEXT NOT NULL DEFAULT '',
    status              TEXT NOT NULL CHECK (status IN ('draft', 'running', 'verified', 'failed')),
    confirmed           INTEGER NOT NULL DEFAULT 0 CHECK (confirmed IN (0, 1)),
    confirmed_at        TEXT,
    revision            INTEGER NOT NULL DEFAULT 1,
    created_at          TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    updated_at          TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now'))
);

CREATE INDEX idx_practice_runs_note ON practice_runs (note_id, updated_at DESC);

CREATE TABLE reading_topics (
    id          TEXT PRIMARY KEY,
    title       TEXT NOT NULL,
    goal        TEXT NOT NULL DEFAULT '',
    description TEXT NOT NULL DEFAULT '',
    archived    INTEGER NOT NULL DEFAULT 0 CHECK (archived IN (0, 1)),
    revision    INTEGER NOT NULL DEFAULT 1,
    created_at  TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    updated_at  TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now'))
);

CREATE INDEX idx_reading_topics_updated ON reading_topics (archived, updated_at DESC);

CREATE TABLE topic_articles (
    topic_id   TEXT NOT NULL REFERENCES reading_topics(id) ON DELETE CASCADE,
    article_id TEXT NOT NULL REFERENCES articles(id) ON DELETE CASCADE,
    added_at   TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    PRIMARY KEY (topic_id, article_id)
);

CREATE INDEX idx_topic_articles_article ON topic_articles (article_id);

CREATE TABLE topic_notes (
    topic_id TEXT NOT NULL REFERENCES reading_topics(id) ON DELETE CASCADE,
    note_id  TEXT NOT NULL REFERENCES kb_notes(id) ON DELETE CASCADE,
    added_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    PRIMARY KEY (topic_id, note_id)
);

CREATE INDEX idx_topic_notes_note ON topic_notes (note_id);

CREATE TABLE topic_reports (
    id                   TEXT PRIMARY KEY,
    topic_id             TEXT NOT NULL REFERENCES reading_topics(id) ON DELETE CASCADE,
    kind                 TEXT NOT NULL CHECK (kind IN ('qa', 'novelty')),
    article_id           TEXT NOT NULL DEFAULT '',
    question             TEXT NOT NULL DEFAULT '',
    markdown             TEXT NOT NULL,
    references_json      TEXT NOT NULL DEFAULT '[]',
    findings_json        TEXT NOT NULL DEFAULT '[]',
    prior_articles_json  TEXT NOT NULL DEFAULT '[]',
    used_note_ids_json   TEXT NOT NULL DEFAULT '[]',
    reading_context_json TEXT NOT NULL DEFAULT '{}',
    snapshot_revision    INTEGER NOT NULL DEFAULT 1,
    model_name           TEXT NOT NULL DEFAULT '',
    created_at           TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now'))
);

CREATE INDEX idx_topic_reports_topic ON topic_reports (topic_id, created_at DESC);

CREATE TABLE reader_insights (
    id                   TEXT PRIMARY KEY,
    markdown             TEXT NOT NULL,
    interests_json       TEXT NOT NULL DEFAULT '[]',
    input_snapshot_json  TEXT NOT NULL DEFAULT '{}',
    model_name           TEXT NOT NULL DEFAULT '',
    created_at           TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now'))
);

CREATE INDEX idx_reader_insights_created ON reader_insights (created_at DESC);
