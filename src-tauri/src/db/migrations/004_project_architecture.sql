-- 004_project_architecture.sql — A2.1：为项目增加独立的技术方案与整体架构正文字段
-- 原有 overview_md 保持原样，由用户自行整理其中的架构内容。

ALTER TABLE projects ADD COLUMN architecture_md TEXT NOT NULL DEFAULT '';
