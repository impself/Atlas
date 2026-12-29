-- 版本 20：极简求职投递、关联项目与多轮面试记录（面经复用 kb_notes）

CREATE TABLE job_applications (
    id          TEXT PRIMARY KEY,
    company     TEXT NOT NULL,
    role_title  TEXT NOT NULL,
    city        TEXT NOT NULL DEFAULT '',
    channel     TEXT NOT NULL DEFAULT '',
    job_url     TEXT NOT NULL DEFAULT '',
    resume_note TEXT NOT NULL DEFAULT '',
    status      TEXT NOT NULL DEFAULT 'applied',
    applied_on  TEXT,
    jd_md       TEXT NOT NULL DEFAULT '',
    notes_md    TEXT NOT NULL DEFAULT '',
    created_at  TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    updated_at  TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now'))
);
CREATE INDEX idx_job_applications_status_updated
    ON job_applications (status, updated_at DESC, id ASC);

-- 投递关联的 Atlas 项目及当时选用的单项目简历描述版本
CREATE TABLE job_application_projects (
    application_id TEXT NOT NULL REFERENCES job_applications(id) ON DELETE CASCADE,
    project_id     TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
    variant_id     TEXT REFERENCES project_resume_variants(id) ON DELETE SET NULL,
    sort_order     INTEGER NOT NULL DEFAULT 0,
    created_at     TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    PRIMARY KEY (application_id, project_id)
);
CREATE INDEX idx_job_application_projects_project
    ON job_application_projects (project_id);

-- 单条投递下的多轮面试情况；面经直接指向 kb_notes（删笔记自动置 NULL，删投递绝不删笔记）
CREATE TABLE job_interview_rounds (
    id             TEXT PRIMARY KEY,
    application_id TEXT NOT NULL REFERENCES job_applications(id) ON DELETE CASCADE,
    round_name     TEXT NOT NULL,
    scheduled_at   TEXT,
    result         TEXT NOT NULL DEFAULT 'pending',
    summary        TEXT NOT NULL DEFAULT '',
    note_id        TEXT REFERENCES kb_notes(id) ON DELETE SET NULL,
    sort_order     INTEGER NOT NULL DEFAULT 0,
    created_at     TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    updated_at     TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now'))
);
CREATE INDEX idx_job_interview_rounds_app
    ON job_interview_rounds (application_id, sort_order ASC, created_at ASC);
CREATE INDEX idx_job_interview_rounds_note
    ON job_interview_rounds (note_id) WHERE note_id IS NOT NULL;
