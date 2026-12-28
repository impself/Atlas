-- 版本 13：重构全文索引结构（search_docs + 外接 search_fts + 无内容 search_grams），
-- 消除 UNINDEXED 列删除全表扫描、重建平方级耗时与短词 LIKE 全表扫描。
DROP TABLE search_fts;

CREATE TABLE search_docs (
    id          INTEGER PRIMARY KEY,
    entity_type TEXT NOT NULL,
    entity_id   TEXT NOT NULL,
    project_id  TEXT,
    title       TEXT NOT NULL,
    updated_at  TEXT NOT NULL DEFAULT '',
    body        TEXT NOT NULL,
    UNIQUE (entity_type, entity_id)
);

CREATE INDEX idx_search_docs_rank ON search_docs (updated_at DESC, title, entity_id);
CREATE INDEX idx_search_docs_project ON search_docs (project_id);
CREATE INDEX idx_search_docs_title ON search_docs (title COLLATE NOCASE);

CREATE VIRTUAL TABLE search_fts USING fts5 (
    title, body,
    content = 'search_docs',
    content_rowid = 'id',
    tokenize = 'trigram'
);

CREATE TRIGGER search_docs_ai AFTER INSERT ON search_docs BEGIN
    INSERT INTO search_fts (rowid, title, body) VALUES (new.id, new.title, new.body);
END;

CREATE TRIGGER search_docs_ad AFTER DELETE ON search_docs BEGIN
    INSERT INTO search_fts (search_fts, rowid, title, body)
    VALUES ('delete', old.id, old.title, old.body);
END;

CREATE TRIGGER search_docs_au AFTER UPDATE OF title, body ON search_docs BEGIN
    INSERT INTO search_fts (search_fts, rowid, title, body)
    VALUES ('delete', old.id, old.title, old.body);
    INSERT INTO search_fts (rowid, title, body) VALUES (new.id, new.title, new.body);
END;

-- 将文本交错编码为 ` c1 c2 ... `，使 1 字词 / 2 字词成为唯一三元组，直接走倒排索引。
CREATE VIRTUAL TABLE search_grams USING fts5 (
    gt, gb,
    content = '',
    contentless_delete = 1,
    tokenize = 'trigram'
);
