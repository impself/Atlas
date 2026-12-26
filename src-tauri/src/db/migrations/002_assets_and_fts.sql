-- 002_assets_and_fts.sql — 资产表：pitfalls / pitfall_skills / decisions / harvests，以及全文索引表 search_fts
-- 约定同 001：UUIDv7 主键、UTC RFC3339 时间戳、PRAGMA 不写进脚本。
-- 删除项目会级联删除其全部资产；踩坑允许无归属项目（project_id 为 NULL）。

CREATE TABLE pitfalls (
    id            TEXT PRIMARY KEY NOT NULL,              -- UUIDv7
    project_id    TEXT REFERENCES projects (id) ON DELETE CASCADE,  -- 可空：允许无归属项目的独立排错记录
    title         TEXT NOT NULL,
    status        TEXT NOT NULL DEFAULT 'open',           -- open | workaround | solved
    severity      TEXT NOT NULL DEFAULT 'medium',         -- low | medium | high
    symptom_md    TEXT NOT NULL DEFAULT '',               -- 现象与报错
    root_cause_md TEXT NOT NULL DEFAULT '',               -- 根因分析，open 状态允许为空，定位后补全
    solution_md   TEXT NOT NULL DEFAULT '',               -- 解决方案，解决后补全
    reference_url TEXT,                                   -- 参考链接或代码锚点（Commit / PR / Issue）
    resolved_at   TEXT,                                   -- 状态切为 solved 时记录，UTC RFC3339
    created_at    TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    updated_at    TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now'))
);

-- 「全局踩坑库」按状态筛选并按最近更新排序
CREATE INDEX idx_pitfalls_status_updated ON pitfalls (status, updated_at);
-- 项目内「踩坑库 Tab」按项目取列表
CREATE INDEX idx_pitfalls_project_updated ON pitfalls (project_id, updated_at);

CREATE TABLE pitfall_skills (
    pitfall_id TEXT NOT NULL REFERENCES pitfalls (id) ON DELETE CASCADE,
    skill_id   TEXT NOT NULL REFERENCES skills (id) ON DELETE CASCADE,
    PRIMARY KEY (pitfall_id, skill_id)
);

-- 技术栈「实战证据反查」：某技术栈下的全部踩坑
CREATE INDEX idx_pitfall_skills_skill ON pitfall_skills (skill_id);

CREATE TABLE decisions (
    id               TEXT PRIMARY KEY NOT NULL,           -- UUIDv7
    project_id       TEXT NOT NULL REFERENCES projects (id) ON DELETE CASCADE,
    title            TEXT NOT NULL,
    status           TEXT NOT NULL DEFAULT 'proposed',    -- proposed | accepted | superseded
    decided_on       TEXT NOT NULL,                       -- 决策日期 YYYY-MM-DD，卡片流按此倒序
    context_md       TEXT NOT NULL DEFAULT '',            -- 面临抉择与约束
    alternatives_md  TEXT NOT NULL DEFAULT '',            -- 考虑过的备选方案
    choice_md        TEXT NOT NULL DEFAULT '',            -- 最终选择
    rationale_md     TEXT NOT NULL DEFAULT '',            -- 权衡理由与代价
    -- 替代它的新决策；替代者被删除时仅清空链接，旧决策保留
    superseded_by_id TEXT REFERENCES decisions (id) ON DELETE SET NULL,
    created_at       TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    updated_at       TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now'))
);

CREATE INDEX idx_decisions_project_decided ON decisions (project_id, decided_on);

CREATE TABLE harvests (
    id                TEXT PRIMARY KEY NOT NULL,          -- UUIDv7
    project_id        TEXT NOT NULL REFERENCES projects (id) ON DELETE CASCADE,
    kind              TEXT NOT NULL DEFAULT 'reflection', -- star | milestone | reflection
    title             TEXT NOT NULL,
    content_md        TEXT NOT NULL DEFAULT '',           -- milestone / reflection 的正文
    star_situation_md TEXT NOT NULL DEFAULT '',           -- S - 背景与目标
    star_task_md      TEXT NOT NULL DEFAULT '',           -- T - 核心挑战与难点
    star_action_md    TEXT NOT NULL DEFAULT '',           -- A - 关键技术行动
    star_result_md    TEXT NOT NULL DEFAULT '',           -- R - 量化结果与影响
    created_at        TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    updated_at        TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now'))
);

CREATE INDEX idx_harvests_project_created ON harvests (project_id, created_at);

-- 全文索引。FTS5 + trigram 分词：按每 3 个字符的滑动窗口建倒排索引，因此中英文都能做子串检索。
-- UNINDEXED 列不参与分词，只作过滤与回显用的元数据；title / body 存归一化后的可检索文本。
-- 行由 SearchIndexer 在业务写事务内同步维护（AGENTS.md 4.2）；虚拟表不支持后续加列，字段在此一次定清。
CREATE VIRTUAL TABLE search_fts USING fts5 (
    entity_type UNINDEXED,   -- project | pitfall | decision | harvest | skill
    entity_id   UNINDEXED,
    project_id  UNINDEXED,   -- 所属项目；无归属（如 skill）时为 NULL
    title,
    body,
    tokenize = 'trigram'
);
