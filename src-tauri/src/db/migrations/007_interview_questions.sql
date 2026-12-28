-- 007_interview_questions.sql — A5.1：新增项目面试题表（随所属项目级联删除）

CREATE TABLE interview_questions (
    id             TEXT PRIMARY KEY NOT NULL,              -- UUIDv7
    project_id     TEXT NOT NULL REFERENCES projects (id) ON DELETE CASCADE,
    question       TEXT NOT NULL,
    category       TEXT NOT NULL DEFAULT 'general',
    answer_md      TEXT NOT NULL DEFAULT '',
    follow_up_md   TEXT NOT NULL DEFAULT '',
    mastery_status TEXT NOT NULL DEFAULT 'todo',           -- todo | review | mastered
    created_at     TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    updated_at     TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now'))
);

CREATE INDEX idx_interview_questions_project_updated
    ON interview_questions (project_id, updated_at);
CREATE INDEX idx_interview_questions_project_mastery
    ON interview_questions (project_id, mastery_status);
