-- 版本 19：项目多版本简历描述表（支持按不同岗位 JD 维护多个版本）。
-- 设为主版本（is_active = 1）时由服务层在同一事务内镜像同步到 projects.resume_md，兼容既有导出。

CREATE TABLE project_resume_variants (
    id                 TEXT PRIMARY KEY,
    project_id         TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
    label              TEXT NOT NULL,
    target_role        TEXT NOT NULL DEFAULT '',
    jd_text            TEXT NOT NULL DEFAULT '',
    focus_angle        TEXT NOT NULL DEFAULT 'general',
    content_md         TEXT NOT NULL DEFAULT '',
    match_summary_json TEXT NOT NULL DEFAULT '{}' CHECK (json_valid(match_summary_json)),
    is_active          INTEGER NOT NULL DEFAULT 0 CHECK (is_active IN (0, 1)),
    created_at         TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    updated_at         TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now'))
);

CREATE INDEX idx_project_resume_variants_project
    ON project_resume_variants (project_id, updated_at DESC, id ASC);

-- 数据库层硬不变量：同一个项目最多允许一条主版本记录。
CREATE UNIQUE INDEX idx_project_resume_variants_active
    ON project_resume_variants (project_id)
    WHERE is_active = 1;
