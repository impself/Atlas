//! 项目多版本简历描述领域模型（按岗位 JD 定制与版本持久化）。

use serde::{Deserialize, Serialize};

/// 生成简历描述时的版式风格。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "snake_case")]
pub enum ResumeStyle {
    /// 标准大厂版：一句话定位 + 核心技术栈 + 3–5 条「加粗短标题：STAR」Bullet。
    #[default]
    Standard,
    /// 一页纸极简版：2–3 条高密度 Bullet。
    Compact,
}

/// 聚合生成时实际引用的项目素材计数（向用户透明披露）。
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize, specta::Type)]
pub struct ResumeSourceCounts {
    pub skill_count: u32,
    pub decision_count: u32,
    pub pitfall_count: u32,
    pub harvest_count: u32,
}

/// 单份版本的 JD 匹配与生成元数据快照（持久化于 `match_summary_json`）。
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize, specta::Type)]
pub struct ResumeMatchSummary {
    #[serde(default)]
    pub target_role: String,
    #[serde(default)]
    pub style: ResumeStyle,
    #[serde(default)]
    pub rationale: String,
    #[serde(default)]
    pub jd_keywords_matched: Vec<String>,
    #[serde(default)]
    pub jd_gaps: Vec<String>,
    #[serde(default)]
    pub missing_metrics: Vec<String>,
    #[serde(default)]
    pub context_chars: u32,
    #[serde(default)]
    pub used_docs: Vec<String>,
    #[serde(default)]
    pub source_counts: ResumeSourceCounts,
}

/// 持久化在 `project_resume_variants` 表中的单个简历版本。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
pub struct ProjectResumeVariant {
    pub id: String,
    pub project_id: String,
    pub label: String,
    pub target_role: String,
    pub jd_text: String,
    pub focus_angle: String,
    pub content_md: String,
    pub match_summary: ResumeMatchSummary,
    pub is_active: bool,
    pub created_at: String,
    pub updated_at: String,
}

/// 新建 / 另存简历版本输入。
#[derive(Debug, Clone, Deserialize, specta::Type)]
pub struct SaveResumeVariantInput {
    pub project_id: String,
    pub label: String,
    #[serde(default)]
    pub target_role: String,
    #[serde(default)]
    pub jd_text: String,
    #[serde(default)]
    pub focus_angle: String,
    pub content_md: String,
    #[serde(default)]
    pub match_summary: ResumeMatchSummary,
    #[serde(default)]
    pub set_active: bool,
}

/// 更新既有简历版本输入。
#[derive(Debug, Clone, Deserialize, specta::Type)]
pub struct UpdateResumeVariantInput {
    #[serde(default)]
    pub label: Option<String>,
    #[serde(default)]
    pub target_role: Option<String>,
    #[serde(default)]
    pub content_md: Option<String>,
}

/// 按岗位 JD 生成多版本简历描述的请求参数。
#[derive(Debug, Clone, Deserialize, specta::Type)]
pub struct GenerateResumeVariantsInput {
    pub project_id: String,
    #[serde(default)]
    pub target_role: String,
    pub jd_text: String,
    #[serde(default)]
    pub style: ResumeStyle,
    #[serde(default)]
    pub include_local_docs: bool,
}

/// 单条严格遵循 STAR 法则的简历项目要点（极简 S/A/R 锚点 + 流畅简历成稿）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
pub struct ResumeStarBullet {
    /// 4–8 字精炼加粗小标题（面向面试官视角，禁用内部函数名）。
    pub title: String,
    /// Situation & Task 简明锚点（≤ 25 字：面临的痛点/风险/约束）。
    pub situation_task: String,
    /// Action 简明锚点（≤ 30 字：主导设计的架构与取舍）。
    pub action: String,
    /// Result 简明锚点（≤ 25 字：系统级收益或 `[待补充：...]`）。
    pub result: String,
    /// 融合成自然流畅、无生硬 S/T/A/R 标签的大厂简历单条成稿（70–105 字）。
    pub rendered_bullet: String,
}

/// AI 生成的单个候选版本（经用户审阅确认后再保存入库）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
pub struct ResumeVariantDraft {
    pub label: String,
    #[serde(default)]
    pub focus_angle: String,
    #[serde(default)]
    pub rationale: String,
    /// 一句话项目定位（行业视角，禁用内部代号）。
    #[serde(default)]
    pub project_positioning: String,
    /// 精炼且对齐 JD 的核心技术栈（6–9 项）。
    #[serde(default)]
    pub tech_stack: String,
    /// 结构化 STAR 要点列表，既支撑严谨成稿也可辅助面试追问准备。
    #[serde(default)]
    pub bullets: Vec<ResumeStarBullet>,
    /// 最终可直接复制粘贴进简历的 Markdown 成稿。
    #[serde(default)]
    pub content_md: String,
}

/// 按 JD 生成多版本简历描述的完整响应。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
pub struct GenerateResumeVariantsResult {
    #[serde(default)]
    pub target_role: String,
    #[serde(default)]
    pub style: ResumeStyle,
    #[serde(default)]
    pub variants: Vec<ResumeVariantDraft>,
    #[serde(default)]
    pub jd_keywords_matched: Vec<String>,
    #[serde(default)]
    pub jd_gaps: Vec<String>,
    #[serde(default)]
    pub missing_metrics: Vec<String>,
    #[serde(default)]
    pub context_chars: u32,
    #[serde(default)]
    pub used_docs: Vec<String>,
    #[serde(default)]
    pub source_counts: ResumeSourceCounts,
}
