//! AI 辅助分析领域模型（支持任意 OpenAI Chat Completions 兼容端点）。
//!
//! API Key 仅存本机 `$APPDATA/ai-config.json`，不写入 `atlas.db`、不进入 `.zip` / `.json` 归档，
//! 且任何返回给前端的模型均只包含脱敏掩码。

use serde::{Deserialize, Serialize};

/// 返回给前端的脱敏配置视图。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
pub struct AiConfigView {
    pub base_url: String,
    pub model: String,
    pub timeout_secs: u32,
    pub has_api_key: bool,
    pub api_key_masked: String,
    /// `true` 表示当前生效的密钥来自环境变量 `ATLAS_AI_API_KEY` 或 `OPENAI_API_KEY`。
    pub key_from_env: bool,
    pub ready: bool,
}

/// 更新 AI 配置输入（`api_key` 为 `None` 或空串时保留已有密钥；`clear_api_key: true` 显式清空）。
#[derive(Debug, Clone, Default, Deserialize, specta::Type)]
pub struct SaveAiConfigInput {
    pub base_url: String,
    pub model: String,
    #[serde(default)]
    pub api_key: Option<String>,
    #[serde(default)]
    pub clear_api_key: bool,
    #[serde(default)]
    pub timeout_secs: Option<u32>,
}

/// 连通性测试结果。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
pub struct AiTestResult {
    pub model: String,
    pub latency_ms: u32,
    pub reply_preview: String,
}

/// ① 项目深度分析草稿（基于项目已有材料与可选的本地仓库文档，严格禁止编造指标）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
pub struct AiProjectAnalysis {
    pub responsibilities_md: String,
    pub intro_short_md: String,
    pub intro_long_md: String,
    pub resume_md: String,
    #[serde(default)]
    pub notes: Vec<String>,
    /// 本次实际发送给模型的上下文字符数（向用户透明披露）。
    #[serde(default)]
    pub context_chars: u32,
    #[serde(default)]
    pub used_docs: Vec<String>,
}

/// 踩坑复盘生成的候选面试追问。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
pub struct AiSuggestedQuestion {
    pub question: String,
    pub category: String,
    pub answer_outline_md: String,
}

/// ② 踩坑复盘与面试追问提炼结果。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
pub struct AiPitfallAnalysis {
    #[serde(default)]
    pub summary_points: Vec<String>,
    #[serde(default)]
    pub suggested_questions: Vec<AiSuggestedQuestion>,
}

/// ③ 项目亮点单条简历描述候选。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
pub struct AiResumeCandidate {
    pub focus: String,
    pub line: String,
}

/// ③ 项目亮点简历表述润色结果。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
pub struct AiHarvestPolish {
    #[serde(default)]
    pub candidates: Vec<AiResumeCandidate>,
    #[serde(default)]
    pub missing_evidence: Vec<String>,
}

/// ④ 面试回答点评结果。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
pub struct AiInterviewReview {
    pub verdict: String,
    #[serde(default)]
    pub strengths: Vec<String>,
    #[serde(default)]
    pub gaps: Vec<String>,
    pub improved_outline_md: String,
    #[serde(default)]
    pub follow_ups: Vec<String>,
}

/// ⑤ 知识库长文整理与标签推荐结果。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
pub struct AiNoteAnalysis {
    pub summary_md: String,
    #[serde(default)]
    pub self_test_questions: Vec<String>,
    #[serde(default)]
    pub suggested_skill_ids: Vec<String>,
    #[serde(default)]
    pub suggested_skill_names: Vec<String>,
}

/// ⑥ 提示词优化建议结果（预览对比后由用户决定是否采纳）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
pub struct AiPromptOptimize {
    pub optimized_content: String,
    #[serde(default)]
    pub improvements: Vec<String>,
    #[serde(default)]
    pub detected_variables: Vec<String>,
}
