//! 项目多版本简历描述服务：CRUD + 主版本镜像同步 + 全量素材 JD 定制 STAR 多版本生成。
//!
//! 核心不变量：
//! - 同一项目至多一条 `is_active = 1`（由迁移 019 的部分唯一索引强制保证）；
//! - 切换、新增、编辑或删除主版本时，同一写事务内同步镜像 `projects.resume_md`；
//! - AI 生成仅聚合客观材料（项目档案 / 技术栈 / 决策 / 踩坑 / 亮点 / 可选本地文档），严禁编造数字。

use std::{
    collections::HashSet,
    path::{Path, PathBuf},
    sync::{Arc, atomic::AtomicBool},
    time::Duration,
};

use rusqlite::{OptionalExtension, Row, Transaction, params};
use serde::Deserialize;
use uuid::Uuid;

use crate::db::DbHandle;
use crate::domain::{
    error::{AppError, AppResult},
    now_utc_rfc3339,
    resume::{
        GenerateResumeVariantsInput, GenerateResumeVariantsResult, ProjectResumeVariant,
        ResumeMatchSummary, ResumeSourceCounts, ResumeStarBullet, ResumeStyle, ResumeVariantDraft,
        SaveResumeVariantInput, UpdateResumeVariantInput,
    },
};
use crate::services::{
    ai_service::{AiService, extract_json_block, read_safe_doc, truncate_chars},
    decision_service::DecisionService,
    harvest_service::HarvestService,
    pitfall_service::PitfallService,
    project_service::ProjectService,
    reading_ai_client::{StreamRequestConfig, complete_stream_json},
};

const MAX_CONTEXT_CHARS: usize = 28_000;
const MAX_LOCAL_DOC_CHARS: usize = 4_200;
const MAX_JD_CHARS: usize = 8_000;
const MAX_LABEL_CHARS: usize = 60;
const MAX_CONTENT_CHARS: usize = 20_000;

const RESUME_SYSTEM_PROMPT: &str = "你是字节跳动、OpenAI、Anthropic 级别团队的资深技术面试官兼顶级技术简历操盘手。\
你的任务是把候选人的真实项目材料，重塑为「简练锋利、高级感强、一眼过初筛、面试扛深挖」的大厂优质简历项目描述。\
\
必须严格遵守以下铁律：\
1. 【极度精炼，杜绝啰嗦】：简历不是说明书，面试官扫一条只有 3 秒！\
   - 项目简介严格 ≤ 35 字，一句话定调行业价值；核心技术严格 5–7 项最契合 JD 的硬核词。\
   - 每条 Bullet 严格控制在 **45–75 字**（一页纸极简版 45–60 字），只保留 **1 个核心痛点（8–15字）+ 1 套关键方案（25–35字）+ 1 个硬核结果（15–25字）**。\
   - 坚决砍掉所有次要支线、防御性补充和碎细节（如“同时支持…且在缺失时…并且还…”），那些留给面试口述展开，绝不塞进简历拖长句子！\
2. 【合理架构包装，贴合目标岗位视角】：不必死板照搬项目原貌，要在**真实技术底座可自圆其说**的前提下，将表达升维对齐目标 JD：\
   - 弱化或隐藏与目标岗不搭的形态词（例如投递服务端/Agent Infra 岗时，不要强调“桌面应用、窗口壳、Wails、Windows DPAPI、个人工具”，应包装为「Agent 运行时控制面、统一生命周期托管、独立凭据代理层、容器化沙盒执行环境、离线评测与轨迹账本平台」）。\
   - 严禁出现私有代码黑话（函数名、表名、内部模块代号、阶段编号）和自测过程数字（代码行数、单测条数、小样本 4/4、总 Token 数）。\
3. 【成稿顺滑高级，零生硬占位符】：\
   - 严禁凭空捏造不存在的 QPS/成本降幅/用户规模；只引用材料里真实站得住脚的系统级成果（如 8 路并发、800 并发写零锁冲突、百毫秒级回收、密钥零暴露、断点可恢复、结果可离线复算）。\
   - **不要在简历正文中插入丑陋的 `[待补充：...]` 破坏成稿美感**！缺少的量化指标统一放进 `missing_metrics` 字段提醒候选人后续补测，确保 `rendered_bullet` 复制就能直接投递。\
   - 禁用空洞套话（显著提升、大幅优化、熟练掌握、深入了解、负责日常开发、全面赋能）。\
4. 仅输出符合要求的纯 JSON 对象，不要附加任何解释。";

#[derive(Debug, Deserialize)]
struct RawGeneratePayload {
    #[serde(default)]
    target_role: String,
    #[serde(default)]
    variants: Vec<ResumeVariantDraft>,
    #[serde(default)]
    jd_keywords_matched: Vec<String>,
    #[serde(default)]
    jd_gaps: Vec<String>,
    #[serde(default)]
    missing_metrics: Vec<String>,
}

const SELECT_COLS: &str = "id, project_id, label, target_role, jd_text, focus_angle, content_md, match_summary_json, is_active, created_at, updated_at";

pub struct ResumeVariantService {
    db: DbHandle,
}

impl ResumeVariantService {
    pub fn new(db: DbHandle) -> Self {
        Self { db }
    }

    pub fn list(&self, project_id: &str) -> AppResult<Vec<ProjectResumeVariant>> {
        self.db.with_conn(|conn| {
            let mut stmt = conn.prepare(&format!(
                "SELECT {SELECT_COLS} FROM project_resume_variants
                 WHERE project_id = ?1
                 ORDER BY is_active DESC, updated_at DESC, id ASC"
            ))?;
            let rows = stmt
                .query_map(params![project_id], row_to_variant)?
                .collect::<Result<Vec<_>, _>>()?;
            Ok(rows)
        })
    }

    pub fn create(&self, input: SaveResumeVariantInput) -> AppResult<ProjectResumeVariant> {
        let label = clean_bounded(&input.label, "版本名称", MAX_LABEL_CHARS, true)?;
        let content_md = clean_bounded(&input.content_md, "简历内容", MAX_CONTENT_CHARS, true)?;
        let target_role = input.target_role.trim().to_owned();
        let jd_text = truncate_chars(input.jd_text.trim(), MAX_JD_CHARS);
        let focus_angle = if input.focus_angle.trim().is_empty() {
            "general".to_owned()
        } else {
            input.focus_angle.trim().to_owned()
        };
        let summary_json = serde_json::to_string(&input.match_summary)
            .map_err(|err| AppError::Internal(format!("序列化匹配摘要失败: {err}")))?;
        let now = now_utc_rfc3339();
        let id = Uuid::now_v7().to_string();

        self.db.with_conn(|conn| {
            let tx = conn.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
            let project_exists: bool = tx.query_row(
                "SELECT EXISTS(SELECT 1 FROM projects WHERE id = ?1)",
                params![&input.project_id],
                |r| r.get(0),
            )?;
            if !project_exists {
                return Err(AppError::NotFound("所属项目不存在".into()));
            }
            let has_active: bool = tx.query_row(
                "SELECT EXISTS(SELECT 1 FROM project_resume_variants WHERE project_id = ?1 AND is_active = 1)",
                params![&input.project_id],
                |r| r.get(0),
            )?;
            let make_active = input.set_active || !has_active;
            if make_active {
                // 必须先清旧主版本再插新主版本，避开 idx_project_resume_variants_active 唯一冲突
                tx.execute(
                    "UPDATE project_resume_variants SET is_active = 0 WHERE project_id = ?1 AND is_active = 1",
                    params![&input.project_id],
                )?;
            }
            tx.execute(
                "INSERT INTO project_resume_variants (
                    id, project_id, label, target_role, jd_text, focus_angle, content_md,
                    match_summary_json, is_active, created_at, updated_at
                 ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?10)",
                params![
                    &id,
                    &input.project_id,
                    &label,
                    &target_role,
                    &jd_text,
                    &focus_angle,
                    &content_md,
                    &summary_json,
                    i64::from(make_active),
                    &now,
                ],
            )?;
            if make_active {
                mirror_resume_md(&tx, &input.project_id, &content_md, &now)?;
            }
            let saved = fetch_by_id(&tx, &id)?;
            tx.commit()?;
            Ok(saved)
        })
    }

    pub fn update(
        &self,
        id: &str,
        input: UpdateResumeVariantInput,
    ) -> AppResult<ProjectResumeVariant> {
        let now = now_utc_rfc3339();
        self.db.with_conn(|conn| {
            let tx = conn.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
            let current = fetch_by_id(&tx, id)?;
            let label = match input.label {
                Some(v) => clean_bounded(&v, "版本名称", MAX_LABEL_CHARS, true)?,
                None => current.label,
            };
            let target_role = match input.target_role {
                Some(v) => v.trim().to_owned(),
                None => current.target_role,
            };
            let content_md = match input.content_md {
                Some(v) => clean_bounded(&v, "简历内容", MAX_CONTENT_CHARS, true)?,
                None => current.content_md,
            };
            tx.execute(
                "UPDATE project_resume_variants
                 SET label = ?1, target_role = ?2, content_md = ?3, updated_at = ?4
                 WHERE id = ?5",
                params![&label, &target_role, &content_md, &now, id],
            )?;
            if current.is_active {
                mirror_resume_md(&tx, &current.project_id, &content_md, &now)?;
            }
            let updated = fetch_by_id(&tx, id)?;
            tx.commit()?;
            Ok(updated)
        })
    }

    pub fn set_active(&self, id: &str) -> AppResult<ProjectResumeVariant> {
        let now = now_utc_rfc3339();
        self.db.with_conn(|conn| {
            let tx = conn.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
            let target = fetch_by_id(&tx, id)?;
            if !target.is_active {
                tx.execute(
                    "UPDATE project_resume_variants SET is_active = 0 WHERE project_id = ?1 AND is_active = 1",
                    params![&target.project_id],
                )?;
                tx.execute(
                    "UPDATE project_resume_variants SET is_active = 1, updated_at = ?1 WHERE id = ?2",
                    params![&now, id],
                )?;
            }
            mirror_resume_md(&tx, &target.project_id, &target.content_md, &now)?;
            let updated = fetch_by_id(&tx, id)?;
            tx.commit()?;
            Ok(updated)
        })
    }

    pub fn delete(&self, id: &str) -> AppResult<()> {
        let now = now_utc_rfc3339();
        self.db.with_conn(|conn| {
            let tx = conn.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
            let target = fetch_by_id(&tx, id)?;
            tx.execute("DELETE FROM project_resume_variants WHERE id = ?1", params![id])?;
            if target.is_active {
                let next: Option<(String, String)> = tx
                    .query_row(
                        "SELECT id, content_md FROM project_resume_variants
                         WHERE project_id = ?1
                         ORDER BY updated_at DESC, id ASC LIMIT 1",
                        params![&target.project_id],
                        |r| Ok((r.get(0)?, r.get(1)?)),
                    )
                    .optional()?;
                if let Some((next_id, next_md)) = next {
                    tx.execute(
                        "UPDATE project_resume_variants SET is_active = 1, updated_at = ?1 WHERE id = ?2",
                        params![&now, &next_id],
                    )?;
                    mirror_resume_md(&tx, &target.project_id, &next_md, &now)?;
                } else {
                    mirror_resume_md(&tx, &target.project_id, "", &now)?;
                }
            }
            tx.commit()?;
            Ok(())
        })
    }

    /// 聚合项目全量工程素材并结合目标岗位 JD，一次生成 3 套不同侧重点的高水准简历描述候选。
    #[allow(clippy::too_many_arguments)]
    pub fn generate_variants(
        &self,
        input: GenerateResumeVariantsInput,
        ai: &AiService,
        projects: &ProjectService,
        decisions: &DecisionService,
        pitfalls: &PitfallService,
        harvests: &HarvestService,
    ) -> AppResult<GenerateResumeVariantsResult> {
        let jd_clean = input.jd_text.trim();
        if jd_clean.is_empty() {
            return Err(AppError::Validation("请先粘贴目标岗位 JD 描述".into()));
        }
        let card = projects.get(&input.project_id)?;
        let p = &card.project;
        let decision_rows = decisions.list_for_project(&input.project_id)?;
        let pitfall_rows = pitfalls.list(crate::domain::pitfall::PitfallFilter {
            project_id: Some(input.project_id.clone()),
            ..crate::domain::pitfall::PitfallFilter::default()
        })?;
        let harvest_rows = harvests.list_for_project(&input.project_id, None)?;

        let mut sections = vec![format!("项目名称：{}", p.name)];
        if !p.summary.trim().is_empty() {
            sections.push(format!("一句话简介：{}", p.summary.trim()));
        }
        if !card.skills.is_empty() {
            let skills_text: Vec<String> = card
                .skills
                .iter()
                .map(|s| {
                    if s.role_note.trim().is_empty() {
                        s.name.clone()
                    } else {
                        format!("{}（{}）", s.name, s.role_note.trim())
                    }
                })
                .collect();
            sections.push(format!("绑定技术栈：{}", skills_text.join("、")));
        }
        if !p.overview_md.trim().is_empty() {
            sections.push(format!("项目背景与概览：\n{}", p.overview_md.trim()));
        }
        if !p.responsibilities_md.trim().is_empty() {
            sections.push(format!("个人职责记录：\n{}", p.responsibilities_md.trim()));
        }
        if !p.architecture_md.trim().is_empty() {
            sections.push(format!(
                "整体技术方案与架构：\n{}",
                p.architecture_md.trim()
            ));
        }
        if !decision_rows.is_empty() {
            let lines: Vec<String> = decision_rows
                .iter()
                .take(10)
                .map(|d| {
                    format!(
                        "- ADR「{}」（状态：{:?}）：背景={}；备选={}；决策={}；取舍={}",
                        d.title,
                        d.status,
                        truncate_chars(d.context_md.trim(), 200),
                        truncate_chars(d.alternatives_md.trim(), 180),
                        truncate_chars(d.choice_md.trim(), 260),
                        truncate_chars(d.rationale_md.trim(), 200),
                    )
                })
                .collect();
            sections.push(format!("架构决策记录（ADR）：\n{}", lines.join("\n")));
        }
        if !pitfall_rows.is_empty() {
            let lines: Vec<String> = pitfall_rows
                .iter()
                .take(10)
                .map(|f| {
                    format!(
                        "- 踩坑「{}」：现象={}；根因={}；解法={}；验证={}",
                        f.title,
                        truncate_chars(f.symptom_md.trim(), 180),
                        truncate_chars(f.root_cause_md.trim(), 200),
                        truncate_chars(f.solution_md.trim(), 240),
                        truncate_chars(f.verification_md.trim(), 160),
                    )
                })
                .collect();
            sections.push(format!("核心踩坑与故障排查：\n{}", lines.join("\n")));
        }
        if !harvest_rows.is_empty() {
            let lines: Vec<String> = harvest_rows
                .iter()
                .take(10)
                .map(|h| {
                    format!(
                        "- 亮点「{}」：S={}；T={}；A={}；R={}；证据={}",
                        h.title,
                        truncate_chars(h.star_situation_md.trim(), 160),
                        truncate_chars(h.star_task_md.trim(), 160),
                        truncate_chars(h.star_action_md.trim(), 220),
                        truncate_chars(h.star_result_md.trim(), 180),
                        truncate_chars(h.evidence_md.trim(), 160),
                    )
                })
                .collect();
            sections.push(format!("项目亮点与 STAR 沉淀：\n{}", lines.join("\n")));
        }

        let mut used_docs = Vec::new();
        let mut seen_doc_paths: HashSet<PathBuf> = HashSet::new();
        if input.include_local_docs
            && let Some(repo_path) = p.local_repo_path.as_deref()
        {
            let root = Path::new(repo_path);
            if root.is_dir() {
                for rel in [
                    "README.md",
                    "PRD.md",
                    "prd.md",
                    "arch.md",
                    "DESIGN.md",
                    "ARCHITECTURE.md",
                    "docs/PROGRESS.md",
                    "CLAUDE.md",
                ] {
                    let full = root.join(rel);
                    let canonical = std::fs::canonicalize(&full).unwrap_or_else(|_| full.clone());
                    // Windows 文件系统大小写不敏感，按规范路径去重防止 PRD.md / prd.md 重复读取
                    if !seen_doc_paths.insert(canonical) {
                        continue;
                    }
                    if let Some(text) = read_safe_doc(&full) {
                        used_docs.push(rel.to_owned());
                        sections.push(format!(
                            "本地仓库文档 `{rel}`：\n{}",
                            truncate_chars(&text, MAX_LOCAL_DOC_CHARS)
                        ));
                    }
                }
            }
        }

        let context = truncate_chars(&sections.join("\n\n"), MAX_CONTEXT_CHARS);
        let jd_bounded = truncate_chars(jd_clean, MAX_JD_CHARS);
        let context_chars = u32::try_from(context.chars().count()).unwrap_or(u32::MAX);
        let bullet_budget = match input.style {
            ResumeStyle::Standard => {
                "版本 1、2 各产出 4 条极精炼 STAR 要点（每条严格 50–75 字，最多 2–3 个短分句，严禁超过 80 字）；版本 3 为一页纸极致精简版（3 条要点，每条 45–60 字）。"
            }
            ResumeStyle::Compact => {
                "全部 3 个版本均采用一页纸极致精简版：各 3 条核心 STAR 要点，每条严格 45–60 字。"
            }
        };
        let role_hint = if input.target_role.trim().is_empty() {
            "请从 JD 自动提炼简洁的岗位名称（如：大模型 Agent 基础设施工程师）"
        } else {
            input.target_role.trim()
        };

        let user_prompt = format!(
            "目标岗位提示：{role_hint}\n\n\
            篇幅与版式要求：{bullet_budget}\n\n\
            请一次性产出 3 个定位鲜明、可直接放进大厂优质简历的精简候选版本：\n\
            1. `jd_aligned`（JD 精准投递版 · 首选）：全篇基础设施视角，紧扣目标 JD 的 Runtime/沙盒/调度/评测核心主线，弱化与岗位无关的端形态细节。\n\
            2. `architecture_depth`（系统与后端架构版）：聚焦并发调度与写锁、WAL 单写一致性、可靠 IPC 协议、凭据代理与熔断治理，供后端/Infra 面试官纵深追问。\n\
            3. `one_page_elite`（一页纸极致精简版）：提炼含金量最高的 3 条硬骨头，极致凝练，零废话，直接贴进一页纸简历。\n\n\
            硬性写作校验：\n\
            - 每条 `rendered_bullet` 必须紧扣 STAR 因果链（针对什么痛点 → 设计什么核心架构 → 达成什么系统级结果），但务必简短锋利（50–75 字），绝不堆砌修饰语和次要枝节！\n\
            - 成稿正文禁止出现内部变量名/自测数字/丑陋的 `[待补充]` 占位符，也不要暴露与目标岗位不搭的“桌面应用/窗口壳/Wails”等弱化包装的词。\n\
            - 适当向上抽象和包装表达，但必须扎根于真实技术事实，确保面试官深挖时候选人能讲清底层实现。\n\n\
            严格输出以下 JSON 结构（`situation_task`、`action`、`result` 各用 ≤ 20 字极简短语作 STAR 核对锚点）：\n\
            {{\n  \"target_role\": \"提炼或确认的目标岗位名\",\n  \"variants\": [\n    {{\n      \"label\": \"如：Agent Infra 旗舰版\",\n      \"focus_angle\": \"jd_aligned | architecture_depth | one_page_elite\",\n      \"rationale\": \"1 句话说明适用场景与包装策略\",\n      \"project_positioning\": \"一句话高维项目定位（严格 ≤ 35 字，行业通用基础设施视角）\",\n      \"tech_stack\": \"5–7 项最契合 JD 的核心技术栈，用 ` · ` 分隔\",\n      \"bullets\": [\n        {{\n          \"title\": \"4–6 字加粗亮点小标题\",\n          \"situation_task\": \"≤18字痛点/风险\",\n          \"action\": \"≤24字核心架构方案\",\n          \"result\": \"≤18字系统级成果\",\n          \"rendered_bullet\": \"严格 50–75 字（极简版 45–60 字）自然流畅的 STAR 单条成稿，不含前缀 `- **标题**：`\"\n        }}\n      ]\n    }}\n  ],\n  \"jd_keywords_matched\": [\"真实材料已覆盖的 JD 核心关键词（最多 10 项）\"],\n  \"jd_gaps\": [\"JD 重点要求但当前材料未体现的缺口（最多 5 项）\"],\n  \"missing_metrics\": [\"最值得候选人补测的 2–4 个高含金量量化指标建议\"]\n}}\n\n\
            === 目标岗位 JD ===\n{jd_bounded}\n\n\
            === 候选人真实项目材料 ===\n{context}"
        );

        // 复用流式 SSE 客户端：等待响应头与相邻分片空闲超时独立，彻底避免推理模型长输出误触全局超时
        let (endpoint, api_key, model, timeout_secs) = ai.resolve_runtime_config()?;
        // ureq 3.x 的 timeout_recv_body 为整个响应体接收总时长上限，对深度思考模型需留足 240–300s
        let body_timeout = Duration::from_secs(u64::from(timeout_secs).clamp(240, 300));
        let cfg = StreamRequestConfig {
            endpoint,
            api_key,
            model,
            header_timeout: Duration::from_secs(u64::from(timeout_secs.clamp(60, 180))),
            idle_timeout: body_timeout,
            max_tokens: None,
        };
        let cancel = Arc::new(AtomicBool::new(false));
        let raw = complete_stream_json(
            &cfg,
            RESUME_SYSTEM_PROMPT,
            &user_prompt,
            &[],
            &cancel,
            |_| {},
        )?;
        let cleaned = extract_json_block(&raw);
        let parsed: RawGeneratePayload = serde_json::from_str(cleaned).map_err(|err| {
            AppError::Internal(format!(
                "AI 返回的简历 JSON 无法解析（{err}），原始片段：{}",
                truncate_chars(raw.trim(), 200)
            ))
        })?;
        if parsed.variants.is_empty() {
            return Err(AppError::Internal(
                "AI 未返回任何简历描述版本，请重试".into(),
            ));
        }

        let variants: Vec<ResumeVariantDraft> = parsed
            .variants
            .into_iter()
            .map(normalize_variant_draft)
            .filter(|v| !v.content_md.trim().is_empty())
            .collect();
        if variants.is_empty() {
            return Err(AppError::Internal("AI 返回的简历内容为空，请重试".into()));
        }

        let target_role = if !input.target_role.trim().is_empty() {
            input.target_role.trim().to_owned()
        } else {
            parsed.target_role.trim().to_owned()
        };

        Ok(GenerateResumeVariantsResult {
            target_role,
            style: input.style,
            variants,
            jd_keywords_matched: parsed.jd_keywords_matched,
            jd_gaps: parsed.jd_gaps,
            missing_metrics: parsed.missing_metrics,
            context_chars,
            used_docs,
            source_counts: ResumeSourceCounts {
                skill_count: u32::try_from(card.skills.len()).unwrap_or(u32::MAX),
                decision_count: u32::try_from(decision_rows.len()).unwrap_or(u32::MAX),
                pitfall_count: u32::try_from(pitfall_rows.len()).unwrap_or(u32::MAX),
                harvest_count: u32::try_from(harvest_rows.len()).unwrap_or(u32::MAX),
            },
        })
    }
}

/// 统一按大厂简历排版规范从结构化 STAR 字段拼装 `content_md`，保证版式稳定且零冗余空行。
fn normalize_variant_draft(mut draft: ResumeVariantDraft) -> ResumeVariantDraft {
    if !draft.bullets.is_empty() {
        let mut lines = Vec::new();
        let pos = draft.project_positioning.trim();
        if !pos.is_empty() {
            lines.push(format!("**项目简介**：{pos}"));
        }
        let stack = draft.tech_stack.trim();
        if !stack.is_empty() {
            lines.push(format!("**核心技术**：{stack}"));
        }
        if !lines.is_empty() {
            lines.push(String::new());
        }
        for b in &draft.bullets {
            let title = b.title.trim_matches(['*', '：', ':', ' ']);
            let body = clean_bullet_body(b);
            if !title.is_empty() && !body.is_empty() {
                lines.push(format!("- **{title}**：{body}"));
            } else if !body.is_empty() {
                lines.push(format!("- {body}"));
            }
        }
        let assembled = lines.join("\n").trim().to_owned();
        if !assembled.is_empty() {
            draft.content_md = assembled;
        }
    }
    draft
}

fn clean_bullet_body(b: &ResumeStarBullet) -> String {
    let raw = b.rendered_bullet.trim();
    if !raw.is_empty() {
        return raw
            .trim_start_matches(['-', '•', '*', ' '])
            .trim()
            .to_owned();
    }
    [b.situation_task.trim(), b.action.trim(), b.result.trim()]
        .into_iter()
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join("；")
}

fn mirror_resume_md(
    tx: &Transaction<'_>,
    project_id: &str,
    content_md: &str,
    now: &str,
) -> AppResult<()> {
    tx.execute(
        "UPDATE projects SET resume_md = ?1, updated_at = ?2 WHERE id = ?3",
        params![content_md, now, project_id],
    )?;
    Ok(())
}

fn fetch_by_id(tx: &Transaction<'_>, id: &str) -> AppResult<ProjectResumeVariant> {
    tx.query_row(
        &format!("SELECT {SELECT_COLS} FROM project_resume_variants WHERE id = ?1"),
        params![id],
        row_to_variant,
    )
    .optional()?
    .ok_or_else(|| AppError::NotFound("简历版本不存在".into()))
}

fn row_to_variant(row: &Row<'_>) -> rusqlite::Result<ProjectResumeVariant> {
    let raw_summary: String = row.get(7)?;
    let match_summary: ResumeMatchSummary = serde_json::from_str(&raw_summary).unwrap_or_default();
    Ok(ProjectResumeVariant {
        id: row.get(0)?,
        project_id: row.get(1)?,
        label: row.get(2)?,
        target_role: row.get(3)?,
        jd_text: row.get(4)?,
        focus_angle: row.get(5)?,
        content_md: row.get(6)?,
        match_summary,
        is_active: row.get::<_, i64>(8)? != 0,
        created_at: row.get(9)?,
        updated_at: row.get(10)?,
    })
}

fn clean_bounded(raw: &str, field: &str, max_chars: usize, required: bool) -> AppResult<String> {
    let trimmed = raw.trim();
    if required && trimmed.is_empty() {
        return Err(AppError::Validation(format!("{field}不能为空")));
    }
    if trimmed.chars().count() > max_chars {
        return Err(AppError::Validation(format!(
            "{field}不能超过 {max_chars} 个字符"
        )));
    }
    Ok(trimmed.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::{event::EventBus, project::CreateProjectInput};

    #[test]
    fn crud_active_switch_mirrors_resume_md_and_delete_promotes_next() {
        let dir = std::env::temp_dir().join(format!("atlas-resume-var-{}", Uuid::now_v7()));
        std::fs::create_dir_all(&dir).expect("dir");
        let db = DbHandle::open(&dir).expect("db");
        let projects = ProjectService::new(db.clone(), EventBus::new());
        let svc = ResumeVariantService::new(db.clone());

        let proj = projects
            .create(CreateProjectInput {
                name: "Yuanjian".into(),
                ..CreateProjectInput::default()
            })
            .expect("create project");

        // 首个版本自动为主版本并镜像到 projects.resume_md
        let v1 = svc
            .create(SaveResumeVariantInput {
                project_id: proj.id.clone(),
                label: "Agent Infra 主线版".into(),
                target_role: "Agent Infra 工程师".into(),
                jd_text: "Agent Runtime".into(),
                focus_angle: "jd_aligned".into(),
                content_md: "版本1正文".into(),
                match_summary: ResumeMatchSummary::default(),
                set_active: false,
            })
            .expect("create v1");
        assert!(v1.is_active);
        assert_eq!(
            projects.get(&proj.id).unwrap().project.resume_md,
            "版本1正文"
        );

        // 第二版本设为备选，不影响主版本
        let v2 = svc
            .create(SaveResumeVariantInput {
                project_id: proj.id.clone(),
                label: "后端架构版".into(),
                target_role: "后端工程师".into(),
                jd_text: String::new(),
                focus_angle: "architecture_depth".into(),
                content_md: "版本2正文".into(),
                match_summary: ResumeMatchSummary::default(),
                set_active: false,
            })
            .expect("create v2");
        assert!(!v2.is_active);
        assert_eq!(
            projects.get(&proj.id).unwrap().project.resume_md,
            "版本1正文"
        );

        // 切换主版本到 v2，不得触发唯一约束冲突，并同步镜像 projects.resume_md
        let v2_active = svc.set_active(&v2.id).expect("set active v2");
        assert!(v2_active.is_active);
        assert_eq!(
            projects.get(&proj.id).unwrap().project.resume_md,
            "版本2正文"
        );
        let list = svc.list(&proj.id).expect("list");
        assert_eq!(list.iter().filter(|x| x.is_active).count(), 1);
        assert_eq!(list[0].id, v2.id);

        // 编辑主版本同步镜像 projects.resume_md
        svc.update(
            &v2.id,
            UpdateResumeVariantInput {
                label: Some("后端深度版".into()),
                target_role: None,
                content_md: Some("版本2修订后".into()),
            },
        )
        .expect("update v2");
        assert_eq!(
            projects.get(&proj.id).unwrap().project.resume_md,
            "版本2修订后"
        );

        // 删除当前主版本自动提升 v1 并同步镜像
        svc.delete(&v2.id).expect("delete v2");
        assert_eq!(
            projects.get(&proj.id).unwrap().project.resume_md,
            "版本1正文"
        );

        // 删除最后一条版本后清空镜像
        svc.delete(&v1.id).expect("delete v1");
        assert_eq!(projects.get(&proj.id).unwrap().project.resume_md, "");

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn normalize_variant_draft_assembles_clean_markdown_from_star_bullets() {
        let draft = normalize_variant_draft(ResumeVariantDraft {
            label: "测试版".into(),
            focus_angle: "jd_aligned".into(),
            rationale: "贴合岗位".into(),
            project_positioning: "面向软件工程任务的高可控 Agent 运行时平台".into(),
            tech_stack: "Go · Docker · SQLite WAL".into(),
            bullets: vec![ResumeStarBullet {
                title: "**沙盒隔离**：".into(),
                situation_task: "命令执行有逃逸风险".into(),
                action: "构建五重容器沙盒".into(),
                result: "实现百毫秒级销毁回收".into(),
                rendered_bullet: "- 针对任意命令执行风险，构建五重容器沙盒，实现百毫秒级回收。"
                    .into(),
            }],
            content_md: String::new(),
        });
        assert!(draft.content_md.contains("**项目简介**：面向软件工程任务"));
        assert!(
            draft
                .content_md
                .contains("**核心技术**：Go · Docker · SQLite WAL")
        );
        assert!(
            draft
                .content_md
                .contains("- **沙盒隔离**：针对任意命令执行风险")
        );
    }
}
