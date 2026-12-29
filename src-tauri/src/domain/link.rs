//! 项目与知识库互联领域模型（复用 `entity_links` 表，零额外迁移）。

use serde::{Deserialize, Serialize};

/// 可主动引用知识笔记的来源实体类型。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize, specta::Type)]
#[serde(rename_all = "snake_case")]
pub enum NoteLinkSourceType {
    Project,
    Decision,
    InterviewQuestion,
    Note,
}

impl NoteLinkSourceType {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Project => "project",
            Self::Decision => "decision",
            Self::InterviewQuestion => "interview_question",
            Self::Note => "note",
        }
    }
}

/// 被某个实体引用的笔记摘要（用于列表展示与面试导出第 ⑦ 节）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
pub struct LinkedNoteRef {
    pub note_id: String,
    pub title: String,
    pub folder_path: String,
    pub is_favorite: bool,
}

/// 反向引用中的一条来源记录（项目 / 决策 / 面试题 / 来源踩坑 / 相关笔记）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
pub struct BacklinkItem {
    pub entity_id: String,
    pub title: String,
    pub project_id: Option<String>,
    pub project_name: Option<String>,
    pub folder_path: Option<String>,
}

/// 反向引用中的一条面试轮次来源（面经 ⇄ 投递抽屉）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
pub struct NoteInterviewRoundBacklink {
    pub round_id: String,
    pub round_name: String,
    pub application_id: String,
    pub company: String,
    pub role_title: String,
}

/// 某篇笔记的完整双向引用视图。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
pub struct NoteBacklinks {
    pub projects: Vec<BacklinkItem>,
    pub decisions: Vec<BacklinkItem>,
    pub interview_questions: Vec<BacklinkItem>,
    /// 指向本笔记作为面经的求职面试轮次。
    pub interview_rounds: Vec<NoteInterviewRoundBacklink>,
    /// 通过「从踩坑整理为笔记」创建的原始踩坑记录。
    pub source_pitfalls: Vec<BacklinkItem>,
    /// 引用了本笔记的其他笔记。
    pub referenced_by_notes: Vec<BacklinkItem>,
    /// 本笔记主动引用的其他笔记。
    pub references_notes: Vec<LinkedNoteRef>,
}
