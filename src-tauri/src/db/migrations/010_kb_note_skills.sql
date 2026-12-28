-- 010_kb_note_skills.sql — B3.1：笔记与技术栈多对多关联表

CREATE TABLE kb_note_skills (
    note_id  TEXT NOT NULL REFERENCES kb_notes (id) ON DELETE CASCADE,
    skill_id TEXT NOT NULL REFERENCES skills (id) ON DELETE CASCADE,
    PRIMARY KEY (note_id, skill_id)
);

CREATE INDEX idx_kb_note_skills_skill ON kb_note_skills (skill_id);
