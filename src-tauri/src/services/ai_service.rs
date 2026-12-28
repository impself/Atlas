//! AI 辅助分析服务：通过任意 OpenAI Chat Completions 兼容端点执行只读辅助推理。
//!
//! 核心不变量：
//! - API Key 仅存 `$APPDATA/ai-config.json`，不进 `atlas.db` 或 `.zip` 归档，永不以明文回传前端；
//! - 所有 Prompt 严格限制「仅依据提供材料作答，严禁编造数字/成果，缺失内容标记 `[待补充]`」；
//! - 所有输出均为草稿，必须经用户人工确认后再写入业务数据库。

use std::{
    fs,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

use serde::{Deserialize, Serialize, de::DeserializeOwned};

use crate::db::DbHandle;
use crate::domain::{
    ai::{
        AiConfigView, AiHarvestPolish, AiInterviewReview, AiNoteAnalysis, AiPitfallAnalysis,
        AiProjectAnalysis, AiPromptOptimize, AiTestResult, SaveAiConfigInput,
    },
    error::{AppError, AppResult},
};
use crate::services::{
    interview_service::InterviewService, kb_service::KbService, pitfall_service::PitfallService,
    project_service::ProjectService, prompt_service::PromptService, skill_service::SkillService,
};

const CONFIG_FILE_NAME: &str = "ai-config.json";
const DEFAULT_BASE_URL: &str = "https://api.deepseek.com/v1";
const DEFAULT_MODEL: &str = "deepseek-chat";
const DEFAULT_TIMEOUT_SECS: u32 = 60;
const MAX_CONTEXT_CHARS: usize = 12_000;
const MAX_DOC_READ_BYTES: u64 = 64 * 1024;

const SYSTEM_GUARD: &str = "你是 Atlas 本地工程知识库的技术写作与面试教练助手。\
规则：\
1. 全程使用简洁、专业、直接的简体中文输出。\
2. 严格依据用户提供的客观材料分析，严禁编造任何未出现的性能数字、百分比、用户量、收益或业务成果。\
3. 材料中缺失但有价值的信息，明确用 `[待补充]` 标注提醒用户核实填写。\
4. 仅输出符合要求的纯 JSON 对象，不要附加额外解释或无关字段。";

#[derive(Debug, Clone, Serialize, Deserialize)]
struct StoredAiConfig {
    base_url: String,
    model: String,
    api_key: String,
    timeout_secs: u32,
}

impl Default for StoredAiConfig {
    fn default() -> Self {
        Self {
            base_url: DEFAULT_BASE_URL.to_owned(),
            model: DEFAULT_MODEL.to_owned(),
            api_key: String::new(),
            timeout_secs: DEFAULT_TIMEOUT_SECS,
        }
    }
}

pub struct AiService {
    config_path: PathBuf,
    db: DbHandle,
}

impl AiService {
    pub fn new(data_dir: &Path, db: DbHandle) -> Self {
        Self {
            config_path: data_dir.join(CONFIG_FILE_NAME),
            db,
        }
    }

    pub fn get_config(&self) -> AiConfigView {
        let stored = self.load_stored();
        let (effective_key, from_env) = resolve_api_key(&stored.api_key);
        let has_key = !effective_key.is_empty();
        let is_local = is_localhost_url(&stored.base_url);
        AiConfigView {
            ready: !stored.base_url.trim().is_empty()
                && !stored.model.trim().is_empty()
                && (has_key || is_local),
            base_url: stored.base_url,
            model: stored.model,
            timeout_secs: stored.timeout_secs,
            has_api_key: has_key,
            api_key_masked: mask_secret(&effective_key),
            key_from_env: from_env,
        }
    }

    pub fn save_config(&self, input: SaveAiConfigInput) -> AppResult<AiConfigView> {
        let base_url = input.base_url.trim().trim_end_matches('/').to_owned();
        if base_url.is_empty()
            || (!base_url.starts_with("http://") && !base_url.starts_with("https://"))
        {
            return Err(AppError::Validation(
                "API 地址必须以 http:// 或 https:// 开头".into(),
            ));
        }
        let model = input.model.trim().to_owned();
        if model.is_empty() {
            return Err(AppError::Validation("模型名称不能为空".into()));
        }
        let mut stored = self.load_stored();
        stored.base_url = base_url;
        stored.model = model;
        stored.timeout_secs = input
            .timeout_secs
            .unwrap_or(DEFAULT_TIMEOUT_SECS)
            .clamp(10, 180);

        if input.clear_api_key {
            stored.api_key.clear();
        } else if let Some(new_key) = input.api_key {
            let trimmed = new_key.trim();
            if !trimmed.is_empty() {
                stored.api_key = trimmed.to_owned();
            }
        }

        if let Some(parent) = self.config_path.parent() {
            fs::create_dir_all(parent)
                .map_err(|err| AppError::Internal(format!("创建 AI 配置目录失败: {err}")))?;
        }
        let json = serde_json::to_string_pretty(&stored)
            .map_err(|err| AppError::Internal(format!("序列化 AI 配置失败: {err}")))?;
        fs::write(&self.config_path, json.as_bytes())
            .map_err(|err| AppError::Internal(format!("保存 AI 配置失败: {err}")))?;
        Ok(self.get_config())
    }

    pub fn test_connection(&self) -> AppResult<AiTestResult> {
        let started = Instant::now();
        let reply = self.call_chat(
            "你是一个连通性测试助手，仅回复简短中文。",
            "请回复：连接正常",
            64,
        )?;
        let elapsed = u32::try_from(started.elapsed().as_millis()).unwrap_or(u32::MAX);
        let stored = self.load_stored();
        Ok(AiTestResult {
            model: stored.model,
            latency_ms: elapsed,
            reply_preview: truncate_chars(reply.trim(), 80),
        })
    }

    /// ① 项目深度分析：读取当前项目档案 + 可选本地仓库文档，生成口述/职责/简历草稿。
    pub fn analyze_project(
        &self,
        project_id: &str,
        include_local_docs: bool,
        projects: &ProjectService,
    ) -> AppResult<AiProjectAnalysis> {
        let card = projects.get(project_id)?;
        let p = card.project;
        let skill_names: Vec<String> = card.skills.iter().map(|s| s.name.clone()).collect();

        let mut sections = vec![format!("项目名称：{}", p.name)];
        if !p.summary.trim().is_empty() {
            sections.push(format!("一句话简介：{}", p.summary.trim()));
        }
        if !skill_names.is_empty() {
            sections.push(format!("技术栈：{}", skill_names.join("、")));
        }
        if !p.overview_md.trim().is_empty() {
            sections.push(format!("项目概览：\n{}", p.overview_md.trim()));
        }
        if !p.architecture_md.trim().is_empty() {
            sections.push(format!("技术方案与架构：\n{}", p.architecture_md.trim()));
        }

        let mut used_docs = Vec::new();
        if include_local_docs && let Some(repo_path) = p.local_repo_path.as_deref() {
            let root = Path::new(repo_path);
            if root.is_dir() {
                for rel in [
                    "README.md",
                    "prd.md",
                    "PRD.md",
                    "arch.md",
                    "DESIGN.md",
                    "docs/PROGRESS.md",
                ] {
                    if let Some(text) = read_safe_doc(&root.join(rel)) {
                        used_docs.push(rel.to_owned());
                        sections.push(format!(
                            "本地文档 `{rel}`：\n{}",
                            truncate_chars(&text, 2400)
                        ));
                    }
                }
            }
        }

        let context = truncate_chars(&sections.join("\n\n"), MAX_CONTEXT_CHARS);
        let context_chars = u32::try_from(context.chars().count()).unwrap_or(u32::MAX);

        let prompt = format!(
            "请基于以下真实项目材料，输出用于面试准备与简历整理的草稿 JSON：\n\
            {{\"responsibilities_md\":\"个人职责建议框架（提醒用户核实边界）\",\
            \"intro_short_md\":\"30秒项目介绍（3-4句口语化表达）\",\
            \"intro_long_md\":\"3分钟项目介绍（背景/架构/关键实现/结果占位）\",\
            \"resume_md\":\"简历项目描述（2-4条，强动词开头，未出现的指标写[待补充实测数据]）\",\
            \"notes\":[\"需用户重点补充或核实的事项\"]}}\n\n材料如下：\n{context}"
        );
        let mut parsed: AiProjectAnalysis = self.call_chat_json(&prompt, 1400)?;
        parsed.context_chars = context_chars;
        parsed.used_docs = used_docs;
        Ok(parsed)
    }

    /// ② 踩坑复盘：提炼口述要点与候选面试追问。
    pub fn analyze_pitfall(
        &self,
        pitfall_id: &str,
        pitfalls: &PitfallService,
    ) -> AppResult<AiPitfallAnalysis> {
        let f = pitfalls.get(pitfall_id)?;
        let context = truncate_chars(
            &[
                format!("标题：{}", f.title),
                format!("现象：\n{}", f.symptom_md),
                format!("排查过程：\n{}", f.investigation_md),
                format!("根因：\n{}", f.root_cause_md),
                format!("解法：\n{}", f.solution_md),
                format!("验证结果：\n{}", f.verification_md),
            ]
            .join("\n\n"),
            MAX_CONTEXT_CHARS,
        );
        let prompt = format!(
            "请基于以下排错记录，提炼适合面试讲述的要点及 2-3 道高概率延伸追问。输出 JSON：\n\
            {{\"summary_points\":[\"口述要点\"],\
            \"suggested_questions\":[{{\"question\":\"追问\",\"category\":\"分类（如并发/存储/架构/可靠性）\",\"answer_outline_md\":\"基于已知事实的回答要点，缺失写[待补充]\"}}]}}\n\n记录：\n{context}"
        );
        self.call_chat_json(&prompt, 1200)
    }

    /// ③ 亮点润色：输出多角度的单条简历描述候选，忠实事实不编造数字。
    pub fn polish_harvest(
        &self,
        harvest_id: &str,
        harvests: &crate::services::harvest_service::HarvestService,
    ) -> AppResult<AiHarvestPolish> {
        let h = harvests.get(harvest_id)?;
        let context = truncate_chars(
            &[
                format!("标题：{}", h.title),
                format!("已有单条描述：{}", h.resume_line),
                format!("S（背景）：{}", h.star_situation_md),
                format!("T（挑战）：{}", h.star_task_md),
                format!("A（行动）：{}", h.star_action_md),
                format!("R（结果）：{}", h.star_result_md),
                format!("证明材料：{}", h.evidence_md),
                format!("补充正文：{}", h.content_md),
            ]
            .join("\n\n"),
            MAX_CONTEXT_CHARS,
        );
        let prompt = format!(
            "请根据以下真实项目亮点材料，生成 3 条不同侧重点（如技术深度/工程可靠性/架构取舍）的单条简历描述候选，严禁编造数字。输出 JSON：\n\
            {{\"candidates\":[{{\"focus\":\"侧重点\",\"line\":\"一句话简历描述\"}}],\
            \"missing_evidence\":[\"建议补充核实的量化证据或事实\"]}}\n\n材料：\n{context}"
        );
        self.call_chat_json(&prompt, 900)
    }

    /// ④ 面试模拟点评：诊断回答结构、深度与证据缺口。
    pub fn review_interview_answer(
        &self,
        question_id: &str,
        interviews: &InterviewService,
    ) -> AppResult<AiInterviewReview> {
        let q = interviews.get(question_id)?;
        let context = truncate_chars(
            &format!(
                "题目：{}\n分类：{}\n当前回答：\n{}\n已有延伸追问：\n{}",
                q.question, q.category, q.answer_md, q.follow_up_md
            ),
            MAX_CONTEXT_CHARS,
        );
        let prompt = format!(
            "请作为资深面试官点评以下回答草稿（若回答为空，直接给出作答结构建议）。输出 JSON：\n\
            {{\"verdict\":\"一句话总评（如：结构清晰但缺少验证边界）\",\
            \"strengths\":[\"亮点\"],\
            \"gaps\":[\"缺口或待补证据\"],\
            \"improved_outline_md\":\"优化后的 Markdown 回答提纲（仅基于已有事实，缺失写[待补充]）\",\
            \"follow_ups\":[\"2条犀利追问\"]}}\n\n内容：\n{context}"
        );
        self.call_chat_json(&prompt, 1200)
    }

    /// ⑤ 知识库长文整理：生成摘要、自测问题并从已有技术栈词典中推荐标签。
    pub fn analyze_note(
        &self,
        note_id: &str,
        kb: &KbService,
        skills: &SkillService,
    ) -> AppResult<AiNoteAnalysis> {
        let note = kb.get_note(note_id)?;
        let all_skills = skills.list()?;
        let skill_catalog: Vec<String> = all_skills
            .iter()
            .map(|s| format!("{} (id:{})", s.skill.name, s.skill.id))
            .collect();
        let context = truncate_chars(
            &format!("标题：{}\n正文：\n{}", note.title, note.content_md),
            MAX_CONTEXT_CHARS,
        );
        let catalog_text = truncate_chars(&skill_catalog.join("；"), 2000);
        let prompt = format!(
            "请整理以下技术笔记，提炼核心摘要、3 个自测问题，并仅从给定「已有技术词典」中挑选强相关的技术名称（最多 5 个）。输出 JSON：\n\
            {{\"summary_md\":\"Markdown 核心摘要（3-5条要点）\",\
            \"self_test_questions\":[\"自测题\"],\
            \"suggested_skill_names\":[\"严格匹配词典中的技术名称\"]}}\n\n已有技术词典：{catalog_text}\n\n笔记：\n{context}"
        );
        let mut parsed: AiNoteAnalysis = self.call_chat_json(&prompt, 1000)?;

        let mut matched_ids = Vec::new();
        let mut matched_names = Vec::new();
        for raw_name in &parsed.suggested_skill_names {
            let needle = raw_name.trim().to_lowercase();
            if let Some(found) = all_skills.iter().find(|s| {
                s.skill.name.to_lowercase() == needle
                    || s.skill.aliases.iter().any(|a| a.to_lowercase() == needle)
            }) && !matched_ids.contains(&found.skill.id)
            {
                matched_ids.push(found.skill.id.clone());
                matched_names.push(found.skill.name.clone());
            }
        }
        parsed.suggested_skill_ids = matched_ids;
        parsed.suggested_skill_names = matched_names;
        Ok(parsed)
    }

    /// ⑥ 提示词优化：在完整保留原有 `{{变量}}` 占位符的前提下优化结构、约束与输出格式。
    pub fn optimize_prompt(
        &self,
        prompt_id: &str,
        prompts: &PromptService,
    ) -> AppResult<AiPromptOptimize> {
        let p = prompts.get_prompt(prompt_id)?;
        let context = truncate_chars(
            &format!(
                "标题：{}\n标签：{}\n正文：\n{}",
                p.title,
                p.tags.join("、"),
                p.content
            ),
            MAX_CONTEXT_CHARS,
        );
        let prompt = format!(
            "请优化以下 AI 提示词，使其角色清晰、指令明确、约束具体、输出格式可控，并且必须原样保留所有 `{{{{变量名}}}}` 占位符不改动或删减。输出 JSON：\n\
            {{\"optimized_content\":\"优化后的完整纯文本提示词\",\"improvements\":[\"改进说明\"],\"detected_variables\":[\"保留的变量名\"]}}\n\n原提示词：\n{context}"
        );
        self.call_chat_json(&prompt, 1600)
    }

    fn call_chat_json<T: DeserializeOwned>(
        &self,
        user_prompt: &str,
        max_tokens: u32,
    ) -> AppResult<T> {
        let raw = self.call_chat(SYSTEM_GUARD, user_prompt, max_tokens)?;
        let cleaned = extract_json_block(&raw);
        serde_json::from_str::<T>(cleaned).map_err(|err| {
            AppError::Internal(format!(
                "AI 返回的 JSON 无法解析（{err}），原始片段：{}",
                truncate_chars(raw.trim(), 200)
            ))
        })
    }

    fn call_chat(
        &self,
        system_prompt: &str,
        user_prompt: &str,
        max_tokens: u32,
    ) -> AppResult<String> {
        let stored = self.load_stored();
        let (api_key, _) = resolve_api_key(&stored.api_key);
        let is_local = is_localhost_url(&stored.base_url);
        if api_key.is_empty() && !is_local {
            return Err(AppError::Validation(
                "尚未配置 AI API Key。请前往「数据备份与设置 → AI 助手」填写，或使用本地 Ollama 端点。".into(),
            ));
        }

        let endpoint = format!(
            "{}/chat/completions",
            stored.base_url.trim().trim_end_matches('/')
        );
        let body = serde_json::json!({
            "model": stored.model,
            "temperature": 0.3,
            "max_tokens": max_tokens,
            "messages": [
                { "role": "system", "content": system_prompt },
                { "role": "user", "content": user_prompt },
            ]
        });

        let timeout = Duration::from_secs(u64::from(stored.timeout_secs.clamp(10, 180)));
        let agent = build_ai_agent(timeout);

        let mut req = agent
            .post(&endpoint)
            .header("Content-Type", "application/json");
        if !api_key.is_empty() {
            req = req.header("Authorization", &format!("Bearer {api_key}"));
        }

        let mut resp = req.send_json(&body).map_err(|err| map_ureq_error(&err))?;
        let text = resp
            .body_mut()
            .read_to_string()
            .map_err(|err| AppError::Internal(format!("读取 AI 响应失败: {err}")))?;
        let value: serde_json::Value = serde_json::from_str(&text)
            .map_err(|err| AppError::Internal(format!("解析 AI 响应 JSON 失败: {err}")))?;
        value
            .pointer("/choices/0/message/content")
            .and_then(serde_json::Value::as_str)
            .map(str::to_owned)
            .ok_or_else(|| AppError::Internal("AI 响应缺少 choices[0].message.content 字段".into()))
    }

    fn load_stored(&self) -> StoredAiConfig {
        let Ok(text) = fs::read_to_string(&self.config_path) else {
            return StoredAiConfig::default();
        };
        serde_json::from_str(&text).unwrap_or_default()
    }

    /// 供测试确认与数据库路径隔离。
    #[cfg(test)]
    fn config_path(&self) -> &Path {
        &self.config_path
    }

    /// 占位保持引用生命周期清晰。
    #[allow(dead_code)]
    pub(crate) fn _db(&self) -> &DbHandle {
        &self.db
    }
}

fn build_ai_agent(timeout: Duration) -> ureq::Agent {
    // ureq 3.x 默认 TlsProvider 是 Rustls；本仓库关闭了 rustls 特性以避开 Windows MinGW 下 aws-lc-rs，
    // 必须显式切换到 NativeTls，并通过 PlatformVerifier 使用系统根证书存储。
    let tls = ureq::tls::TlsConfig::builder()
        .provider(ureq::tls::TlsProvider::NativeTls)
        .root_certs(ureq::tls::RootCerts::PlatformVerifier)
        .build();
    ureq::Agent::config_builder()
        .tls_config(tls)
        .timeout_global(Some(timeout))
        .build()
        .into()
}

fn resolve_api_key(stored_key: &str) -> (String, bool) {
    let trimmed = stored_key.trim();
    if !trimmed.is_empty() {
        return (trimmed.to_owned(), false);
    }
    for var in ["ATLAS_AI_API_KEY", "OPENAI_API_KEY"] {
        if let Ok(val) = std::env::var(var)
            && !val.trim().is_empty()
        {
            return (val.trim().to_owned(), true);
        }
    }
    (String::new(), false)
}

fn is_localhost_url(url: &str) -> bool {
    let lower = url.trim().to_ascii_lowercase();
    lower.starts_with("http://localhost") || lower.starts_with("http://127.0.0.1")
}

fn mask_secret(secret: &str) -> String {
    let trimmed = secret.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    let count = trimmed.chars().count();
    if count <= 6 {
        return "••••••".to_owned();
    }
    let suffix: String = trimmed.chars().skip(count - 4).collect();
    format!("••••••{suffix}")
}

fn map_ureq_error(err: &ureq::Error) -> AppError {
    match err {
        ureq::Error::StatusCode(401) | ureq::Error::StatusCode(403) => {
            AppError::Validation("AI 鉴权失败（401/403），请检查 API Key 是否有效。".into())
        }
        ureq::Error::StatusCode(404) => AppError::Validation(
            "AI 接口地址不存在（404），请确认 Base URL 是否包含 `/v1` 且模型名正确。".into(),
        ),
        ureq::Error::StatusCode(429) => {
            AppError::Internal("AI 服务触发限流（429），请稍后重试。".into())
        }
        ureq::Error::StatusCode(code) => {
            AppError::Internal(format!("AI 接口返回错误状态码：{code}"))
        }
        ureq::Error::Timeout(_) => {
            AppError::Internal("AI 请求超时，可在设置中调大超时秒数或缩短输入。".into())
        }
        other => AppError::Internal(format!("无法连接 AI 服务：{other}")),
    }
}

/// 剥离模型常附加的 ` ```json ... ``` ` 代码围栏并截取首个 JSON 对象范围。
pub(crate) fn extract_json_block(raw: &str) -> &str {
    let trimmed = raw.trim();
    let without_fence = if let Some(rest) = trimmed.strip_prefix("```") {
        let after_lang = rest.find('\n').map_or(rest, |idx| &rest[idx + 1..]);
        after_lang
            .trim()
            .strip_suffix("```")
            .unwrap_or(after_lang)
            .trim()
    } else {
        trimmed
    };
    if let (Some(start), Some(end)) = (without_fence.find('{'), without_fence.rfind('}'))
        && end >= start
    {
        &without_fence[start..=end]
    } else {
        without_fence
    }
}

fn read_safe_doc(path: &Path) -> Option<String> {
    let name = path.file_name()?.to_string_lossy().to_ascii_lowercase();
    if name == ".env"
        || name.starts_with(".env.")
        || name.ends_with(".pem")
        || name.ends_with(".key")
    {
        return None;
    }
    let meta = fs::metadata(path).ok()?;
    if !meta.is_file() || meta.len() > MAX_DOC_READ_BYTES {
        return None;
    }
    fs::read_to_string(path).ok()
}

fn truncate_chars(text: &str, max_chars: usize) -> String {
    let mut chars = text.chars();
    let prefix: String = chars.by_ref().take(max_chars).collect();
    if chars.next().is_some() {
        format!("{prefix}…")
    } else {
        prefix
    }
}

#[cfg(test)]
mod tests {
    use std::{fs, path::PathBuf, time::Duration};

    use super::{AiService, build_ai_agent, extract_json_block, mask_secret};
    use crate::db::DbHandle;
    use crate::domain::ai::SaveAiConfigInput;

    #[test]
    fn builds_agent_with_native_tls_and_platform_roots() {
        let agent = build_ai_agent(Duration::from_secs(15));
        let tls = agent.config().tls_config();
        assert_eq!(tls.provider(), ureq::tls::TlsProvider::NativeTls);
        assert!(matches!(
            tls.root_certs(),
            ureq::tls::RootCerts::PlatformVerifier
        ));
        assert_eq!(
            agent.config().timeouts().global,
            Some(Duration::from_secs(15))
        );
    }

    #[test]
    fn extracts_json_from_fenced_and_noisy_output() {
        let raw = "好的，结果如下：\n```json\n{\"verdict\":\"不错\"}\n```\n祝你好运！";
        assert_eq!(extract_json_block(raw), "{\"verdict\":\"不错\"}");
        assert_eq!(extract_json_block("{\"a\":1}"), "{\"a\":1}");
    }

    #[test]
    fn masks_and_preserves_api_key_outside_sqlite() {
        assert_eq!(mask_secret(""), "");
        assert_eq!(mask_secret("abc"), "••••••");
        assert_eq!(mask_secret("sk-1234567890abcd"), "••••••abcd");

        let root: PathBuf = std::env::temp_dir().join(format!("atlas-ai-{}", uuid::Uuid::new_v4()));
        let db = DbHandle::open(&root.join("data")).expect("open db");
        let ai = AiService::new(&root.join("data"), db.clone());
        assert_eq!(ai.config_path().file_name().unwrap(), "ai-config.json");

        let saved = ai
            .save_config(SaveAiConfigInput {
                base_url: "https://api.deepseek.com/v1/".into(),
                model: "deepseek-chat".into(),
                api_key: Some("sk-secret-value-9876".into()),
                clear_api_key: false,
                timeout_secs: Some(45),
            })
            .expect("save");
        assert!(saved.has_api_key);
        assert!(saved.ready);
        assert_eq!(saved.api_key_masked, "••••••9876");
        assert_eq!(saved.base_url, "https://api.deepseek.com/v1");

        // 留空 api_key 更新模型时必须保留既有密钥
        let updated = ai
            .save_config(SaveAiConfigInput {
                base_url: "https://api.deepseek.com/v1".into(),
                model: "deepseek-reasoner".into(),
                api_key: Some("   ".into()),
                clear_api_key: false,
                timeout_secs: None,
            })
            .expect("update");
        assert!(updated.has_api_key);
        assert_eq!(updated.api_key_masked, "••••••9876");

        let cleared = ai
            .save_config(SaveAiConfigInput {
                base_url: "http://localhost:11434/v1".into(),
                model: "qwen2.5:7b".into(),
                api_key: None,
                clear_api_key: true,
                timeout_secs: Some(30),
            })
            .expect("clear");
        assert!(!cleared.has_api_key);
        assert!(cleared.ready, "本地 Ollama 端点免 Key 也应视为就绪");

        drop((ai, db));
        fs::remove_dir_all(&root).expect("cleanup");
    }
}
