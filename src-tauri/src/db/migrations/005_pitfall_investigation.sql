-- 005_pitfall_investigation.sql — A3.1：为踩坑记录增加排查过程、验证结果与面试重点标记

ALTER TABLE pitfalls ADD COLUMN investigation_md TEXT NOT NULL DEFAULT '';
ALTER TABLE pitfalls ADD COLUMN verification_md TEXT NOT NULL DEFAULT '';
ALTER TABLE pitfalls ADD COLUMN is_interview_focus INTEGER NOT NULL DEFAULT 0;
