-- 版本 18（阶段 H）：InsightLens 历史库只读迁移 ID 映射表。
-- 项目/文章/专题/技术/实践互联复用既有 `entity_links` 表。

CREATE TABLE insightlens_id_map (
    entity_kind TEXT NOT NULL,
    source_id   TEXT NOT NULL,
    target_id   TEXT NOT NULL,
    source_hash TEXT NOT NULL DEFAULT '',
    created_at  TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    PRIMARY KEY (entity_kind, source_id)
);

CREATE INDEX idx_insightlens_map_target ON insightlens_id_map (entity_kind, target_id);
