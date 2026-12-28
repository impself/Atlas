-- 006_harvest_evidence.sql — A4.1：为项目亮点增加证明材料、单条简历描述与面试重点标记

ALTER TABLE harvests ADD COLUMN evidence_md TEXT NOT NULL DEFAULT '';
ALTER TABLE harvests ADD COLUMN resume_line TEXT NOT NULL DEFAULT '';
ALTER TABLE harvests ADD COLUMN is_interview_focus INTEGER NOT NULL DEFAULT 0;
