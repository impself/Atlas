-- 001_core_tables.sql — 基础表：projects / skills / project_skills / entity_links
-- 约定（AGENTS.md 4.1）：
--   * 主键统一 UUIDv7，存为 TEXT，由应用层生成；
--   * 时间戳统一 UTC RFC3339（如 2026-12-26T03:10:22.123Z），格式一致才能直接按字符串排序；
--   * PRAGMA 不写进迁移脚本，由连接池对每个连接统一注入。
-- 已合入后本文件严禁修改；表结构变更请新增下一个版本号的脚本。

CREATE TABLE projects (
    id              TEXT PRIMARY KEY NOT NULL,              -- UUIDv7
    name            TEXT NOT NULL,
    summary         TEXT NOT NULL DEFAULT '',               -- 一句话简介
    overview_md     TEXT NOT NULL DEFAULT '',               -- 概览正文，GFM Markdown 单一真源
    status          TEXT NOT NULL DEFAULT 'idea',           -- idea | active | shipped | maintenance | archived
    kind            TEXT NOT NULL DEFAULT 'personal',       -- 定位：personal | work | opensource | learning
    pinned          INTEGER NOT NULL DEFAULT 0,             -- 是否置顶：0 / 1
    start_date      TEXT,                                  -- YYYY-MM-DD，可空
    end_date        TEXT,
    repo_url        TEXT,
    local_repo_path TEXT,
    demo_url        TEXT,
    created_at      TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    updated_at      TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now'))
);

-- 列表页按「状态 / 定位」筛选并按最近更新排序
CREATE INDEX idx_projects_status_updated ON projects (status, updated_at);
CREATE INDEX idx_projects_kind_updated   ON projects (kind, updated_at);

CREATE TABLE skills (
    id           TEXT PRIMARY KEY NOT NULL,                 -- UUIDv7
    name         TEXT NOT NULL COLLATE NOCASE UNIQUE,      -- 名称大小写不敏感唯一
    aliases_json TEXT NOT NULL DEFAULT '[]'
                 CHECK (json_valid(aliases_json)),         -- 别名 JSON 数组，如 ["pg", "postgres"]
    category     TEXT NOT NULL DEFAULT 'other',            -- frontend | backend | database | infra | ai | desktop | tool | other
    color        TEXT,                                     -- 自定义标签色，未设置为 NULL
    proficiency  TEXT NOT NULL DEFAULT 'learning',         -- wishlist | learning | practicing | proficient
    created_at   TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    updated_at   TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now'))
);

CREATE TABLE project_skills (
    project_id  TEXT NOT NULL REFERENCES projects (id) ON DELETE CASCADE,
    skill_id    TEXT NOT NULL REFERENCES skills (id) ON DELETE CASCADE,
    role_note   TEXT NOT NULL DEFAULT '',                  -- 角色备注，如「本地后端」
    sort_order  INTEGER NOT NULL DEFAULT 0,
    PRIMARY KEY (project_id, skill_id)
);

-- 联合主键只覆盖 project_id 前缀；级联删除技能和「某技术栈用于哪些项目」的反查都靠这个索引
CREATE INDEX idx_project_skills_skill ON project_skills (skill_id);

-- 通用实体关联（多态引用，无法建外键），为 v0.3 的多父 DAG 预留
CREATE TABLE entity_links (
    source_type   TEXT NOT NULL,                           -- project | skill | pitfall | decision | harvest
    source_id     TEXT NOT NULL,
    target_type   TEXT NOT NULL,
    target_id     TEXT NOT NULL,
    relation_type TEXT NOT NULL,                           -- 关系类型，如 relates_to / prerequisite
    created_at    TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    PRIMARY KEY (source_type, source_id, target_type, target_id, relation_type)
);

-- 反向索引，支持「谁引用了我」
CREATE INDEX idx_entity_links_target ON entity_links (target_type, target_id);
