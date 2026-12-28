//! Markdown 渲染器：完整项目档案、简历 STAR 素材与面试材料。

use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use crate::domain::{
    decision::{Decision, DecisionStatus},
    harvest::{Harvest, HarvestKind},
    interview::{InterviewQuestion, MasteryStatus},
    link::LinkedNoteRef,
    pitfall::{Pitfall, PitfallSeverity, PitfallStatus},
    project::{Project, ProjectSkillBadge},
};
use crate::services::asset_service::extract_asset_refs;

/// 导出模式。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize, specta::Type)]
#[serde(rename_all = "snake_case")]
pub enum ExportMode {
    Archive,
    ResumeStar,
    Interview,
}

/// 单个项目的完整导出数据集合。
pub struct ProjectExportBundle {
    pub project: Project,
    pub skills: Vec<ProjectSkillBadge>,
    pub pitfalls: Vec<Pitfall>,
    pub decisions: Vec<Decision>,
    pub harvests: Vec<Harvest>,
    pub questions: Vec<InterviewQuestion>,
    pub linked_notes: Vec<LinkedNoteRef>,
}

/// 渲染导出结果（预览与落盘共用）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
pub struct RenderedMarkdown {
    pub markdown: String,
    pub asset_refs: Vec<String>,
}

pub fn render_project_markdown(bundle: &ProjectExportBundle, mode: ExportMode) -> RenderedMarkdown {
    let markdown = match mode {
        ExportMode::Archive => render_archive(bundle),
        ExportMode::ResumeStar => render_resume_star(bundle),
        ExportMode::Interview => render_interview(bundle),
    };
    let asset_refs = extract_asset_refs(&markdown);
    RenderedMarkdown {
        markdown,
        asset_refs,
    }
}

fn render_archive(bundle: &ProjectExportBundle) -> String {
    let p = &bundle.project;
    let mut out = String::new();

    out.push_str("---\n");
    out.push_str(&format!("title: {}\n", yaml_quote(&p.name)));
    out.push_str(&format!("status: {}\n", p.status.as_str()));
    out.push_str(&format!("kind: {}\n", p.kind.as_str()));
    if let Some(start) = &p.start_date {
        out.push_str(&format!("start_date: {}\n", yaml_quote(start)));
    }
    if let Some(end) = &p.end_date {
        out.push_str(&format!("end_date: {}\n", yaml_quote(end)));
    }
    if let Some(repo) = &p.repo_url {
        out.push_str(&format!("repo_url: {}\n", yaml_quote(repo)));
    }
    if let Some(demo) = &p.demo_url {
        out.push_str(&format!("demo_url: {}\n", yaml_quote(demo)));
    }
    if !bundle.skills.is_empty() {
        let names = bundle
            .skills
            .iter()
            .map(|s| yaml_quote(&s.name))
            .collect::<Vec<_>>()
            .join(", ");
        out.push_str(&format!("skills: [{names}]\n"));
    }
    out.push_str(&format!("updated_at: {}\n", yaml_quote(&p.updated_at)));
    out.push_str("---\n\n");

    out.push_str(&format!("# {}\n\n", p.name));
    if !p.summary.trim().is_empty() {
        out.push_str(&format!("> {}\n\n", p.summary.trim()));
    }

    push_h2(&mut out, "项目概览", &p.overview_md);
    push_h2(&mut out, "个人职责", &p.responsibilities_md);
    push_h2(&mut out, "30 秒介绍", &p.intro_short_md);
    push_h2(&mut out, "3 分钟介绍", &p.intro_long_md);
    push_h2(&mut out, "简历项目描述", &p.resume_md);
    push_h2(&mut out, "技术方案与整体架构", &p.architecture_md);
    push_skills_table(&mut out, &bundle.skills);

    if !bundle.decisions.is_empty() {
        let title_map: HashMap<&str, &str> = bundle
            .decisions
            .iter()
            .map(|d| (d.id.as_str(), d.title.as_str()))
            .collect();
        out.push_str("## 架构决策（ADR）\n\n");
        for d in &bundle.decisions {
            out.push_str(&format!(
                "### {}（{} · {}）\n\n",
                d.title,
                d.decided_on,
                decision_status_label(d.status)
            ));
            if let Some(sup_id) = &d.superseded_by_id {
                let target = title_map.get(sup_id.as_str()).copied().unwrap_or(sup_id);
                out.push_str(&format!("- 已被替代：**{target}**\n\n"));
            }
            push_section(&mut out, "背景与约束", &d.context_md);
            push_section(&mut out, "备选方案", &d.alternatives_md);
            push_section(&mut out, "最终选择", &d.choice_md);
            push_section(&mut out, "权衡理由与代价", &d.rationale_md);
        }
    }

    if !bundle.pitfalls.is_empty() {
        out.push_str("## 踩坑记录\n\n");
        for f in &bundle.pitfalls {
            let focus = if f.is_interview_focus {
                " · 面试重点"
            } else {
                ""
            };
            out.push_str(&format!(
                "### {}（{} · {}{focus}）\n\n",
                f.title,
                pitfall_status_label(f.status),
                pitfall_severity_label(f.severity),
            ));
            if !f.skills.is_empty() {
                let tags = f
                    .skills
                    .iter()
                    .map(|s| s.name.as_str())
                    .collect::<Vec<_>>()
                    .join(" / ");
                out.push_str(&format!("- 关联技术栈：{tags}\n"));
            }
            if let Some(url) = &f.reference_url {
                out.push_str(&format!("- 参考锚点：{url}\n"));
            }
            if !f.skills.is_empty() || f.reference_url.is_some() {
                out.push('\n');
            }
            push_section(&mut out, "现象与报错", &f.symptom_md);
            push_section(&mut out, "排查过程", &f.investigation_md);
            push_section(&mut out, "根因分析", &f.root_cause_md);
            push_section(&mut out, "解决方案", &f.solution_md);
            push_section(&mut out, "验证结果", &f.verification_md);
        }
    }

    if !bundle.harvests.is_empty() {
        out.push_str("## 项目亮点与收获\n\n");
        for h in &bundle.harvests {
            let focus = if h.is_interview_focus {
                " · 面试重点"
            } else {
                ""
            };
            out.push_str(&format!(
                "### {}（{}{focus}）\n\n",
                h.title,
                harvest_kind_label(h.kind)
            ));
            if !h.resume_line.trim().is_empty() {
                out.push_str(&format!("- 简历描述：{}\n\n", h.resume_line.trim()));
            }
            if h.kind == HarvestKind::Star {
                push_section(&mut out, "Situation（背景与目标）", &h.star_situation_md);
                push_section(&mut out, "Task（挑战与难点）", &h.star_task_md);
                push_section(&mut out, "Action（关键行动）", &h.star_action_md);
                push_section(&mut out, "Result（结果与影响）", &h.star_result_md);
                push_section(&mut out, "证明材料", &h.evidence_md);
            } else {
                push_plain(&mut out, &h.content_md);
                push_section(&mut out, "证明材料", &h.evidence_md);
            }
        }
    }

    if !bundle.questions.is_empty() {
        out.push_str("## 面试题\n\n");
        for q in &bundle.questions {
            out.push_str(&format!(
                "### {}（{} · {}）\n\n",
                q.question,
                q.category,
                mastery_label(q.mastery_status)
            ));
            push_section(&mut out, "回答", &q.answer_md);
            push_section(&mut out, "延伸追问", &q.follow_up_md);
        }
    }

    out.trim_end().to_owned() + "\n"
}

fn render_resume_star(bundle: &ProjectExportBundle) -> String {
    let p = &bundle.project;
    let mut out = String::new();
    let period = format_period(p);
    out.push_str(&format!("## {}{period}\n\n", p.name));
    if !p.summary.trim().is_empty() {
        out.push_str(&format!("{}\n\n", p.summary.trim()));
    }
    if !bundle.skills.is_empty() {
        let stack = bundle
            .skills
            .iter()
            .map(|s| s.name.as_str())
            .collect::<Vec<_>>()
            .join(" / ");
        out.push_str(&format!("**技术栈**：{stack}\n\n"));
    }
    if !p.resume_md.trim().is_empty() {
        out.push_str("**项目简历描述**\n\n");
        out.push_str(p.resume_md.trim());
        out.push_str("\n\n");
    }

    let stars: Vec<&Harvest> = bundle
        .harvests
        .iter()
        .filter(|h| h.kind == HarvestKind::Star)
        .collect();
    if stars.is_empty() {
        if p.resume_md.trim().is_empty() {
            out.push_str("> 暂无 STAR 亮点卡片，可在项目「项目亮点」或从踩坑/决策一键提炼。\n");
        }
        return out.trim_end().to_owned() + "\n";
    }

    out.push_str("**核心亮点（STAR）**\n\n");
    for h in stars {
        out.push_str(&format!("### {}\n\n", h.title));
        if !h.resume_line.trim().is_empty() {
            out.push_str(&format!("- **简历描述**：{}\n", h.resume_line.trim()));
        }
        push_star_line(&mut out, "S", &h.star_situation_md);
        push_star_line(&mut out, "T", &h.star_task_md);
        push_star_line(&mut out, "A", &h.star_action_md);
        push_star_line(&mut out, "R", &h.star_result_md);
        out.push('\n');
    }
    out.trim_end().to_owned() + "\n"
}

/// 严格按 PRD A6 顺序输出面试材料；仅输出有内容的章节，且只包含本项目的重点记录。
fn render_interview(bundle: &ProjectExportBundle) -> String {
    let p = &bundle.project;
    let mut out = String::new();
    let period = format_period(p);
    out.push_str(&format!("# {} — 面试材料{period}\n\n", p.name));

    // ① 两种项目介绍与个人职责
    let has_intro = !p.intro_short_md.trim().is_empty()
        || !p.intro_long_md.trim().is_empty()
        || !p.responsibilities_md.trim().is_empty();
    if has_intro {
        out.push_str("## 项目介绍与个人职责\n\n");
        push_sub(&mut out, "30 秒介绍", &p.intro_short_md);
        push_sub(&mut out, "3 分钟介绍", &p.intro_long_md);
        push_sub(&mut out, "个人职责", &p.responsibilities_md);
    }

    // ② 整体架构
    push_h2(&mut out, "整体架构", &p.architecture_md);

    // ③ 技术选型及理由（本项目决策）
    if !bundle.decisions.is_empty() {
        out.push_str("## 技术选型与理由\n\n");
        for d in &bundle.decisions {
            out.push_str(&format!(
                "### {}（{} · {}）\n\n",
                d.title,
                d.decided_on,
                decision_status_label(d.status)
            ));
            push_section(&mut out, "背景与约束", &d.context_md);
            push_section(&mut out, "备选方案", &d.alternatives_md);
            push_section(&mut out, "最终选择", &d.choice_md);
            push_section(&mut out, "权衡理由与代价", &d.rationale_md);
        }
    }

    // ④ 重点亮点与证据（仅含已标记重点的亮点）
    let focus_harvests: Vec<&Harvest> = bundle
        .harvests
        .iter()
        .filter(|h| h.is_interview_focus)
        .collect();
    if !focus_harvests.is_empty() {
        out.push_str("## 重点亮点与证据\n\n");
        for h in focus_harvests {
            out.push_str(&format!("### {}\n\n", h.title));
            if !h.resume_line.trim().is_empty() {
                out.push_str(&format!("- 简历描述：{}\n\n", h.resume_line.trim()));
            }
            if h.kind == HarvestKind::Star {
                push_section(&mut out, "背景（S）", &h.star_situation_md);
                push_section(&mut out, "挑战（T）", &h.star_task_md);
                push_section(&mut out, "行动（A）", &h.star_action_md);
                push_section(&mut out, "结果（R）", &h.star_result_md);
            } else {
                push_plain(&mut out, &h.content_md);
            }
            push_section(&mut out, "证明材料", &h.evidence_md);
        }
    }

    // ⑤ 重点难题及验证结果（仅含本项目已标记重点的踩坑）
    let focus_pitfalls: Vec<&Pitfall> = bundle
        .pitfalls
        .iter()
        .filter(|f| f.is_interview_focus)
        .collect();
    if !focus_pitfalls.is_empty() {
        out.push_str("## 重点难题与验证结果\n\n");
        for f in focus_pitfalls {
            out.push_str(&format!(
                "### {}（{}）\n\n",
                f.title,
                pitfall_status_label(f.status)
            ));
            push_section(&mut out, "现象与报错", &f.symptom_md);
            push_section(&mut out, "排查过程", &f.investigation_md);
            push_section(&mut out, "根因分析", &f.root_cause_md);
            push_section(&mut out, "解决方案", &f.solution_md);
            push_section(&mut out, "验证结果", &f.verification_md);
        }
    }

    // ⑥ 本项目全部题目、回答与追问
    if !bundle.questions.is_empty() {
        out.push_str("## 面试题与回答\n\n");
        for q in &bundle.questions {
            out.push_str(&format!(
                "### {}（{} · {}）\n\n",
                q.question,
                q.category,
                mastery_label(q.mastery_status)
            ));
            push_section(&mut out, "回答", &q.answer_md);
            push_section(&mut out, "延伸追问", &q.follow_up_md);
        }
    }

    // ⑦ 关联知识清单（仅输出笔记标题与目录路径，不包含正文；按 ID 已去重）
    if !bundle.linked_notes.is_empty() {
        out.push_str("## 关联知识清单\n\n");
        for note in &bundle.linked_notes {
            out.push_str(&format!("- **{}**（{}）\n", note.title, note.folder_path));
        }
        out.push('\n');
    }

    // ⑧ 项目简历描述
    push_h2(&mut out, "项目简历描述", &p.resume_md);

    out.trim_end().to_owned() + "\n"
}

fn format_period(p: &Project) -> String {
    match (&p.start_date, &p.end_date) {
        (Some(s), Some(e)) => format!(" ({s} ~ {e})"),
        (Some(s), None) => format!(" ({s} ~ 至今)"),
        _ => String::new(),
    }
}

fn push_skills_table(out: &mut String, skills: &[ProjectSkillBadge]) {
    if skills.is_empty() {
        return;
    }
    out.push_str("## 技术栈\n\n| 技术栈 | 分类 | 角色备注 |\n| :--- | :--- | :--- |\n");
    for skill in skills {
        out.push_str(&format!(
            "| {} | {} | {} |\n",
            escape_table_cell(&skill.name),
            escape_table_cell(&skill.category),
            escape_table_cell(&skill.role_note),
        ));
    }
    out.push('\n');
}

fn push_h2(out: &mut String, heading: &str, body: &str) {
    let trimmed = body.trim();
    if trimmed.is_empty() {
        return;
    }
    out.push_str(&format!("## {heading}\n\n{trimmed}\n\n"));
}

fn push_sub(out: &mut String, heading: &str, body: &str) {
    let trimmed = body.trim();
    if trimmed.is_empty() {
        return;
    }
    out.push_str(&format!("### {heading}\n\n{trimmed}\n\n"));
}

fn push_section(out: &mut String, heading: &str, body: &str) {
    let trimmed = body.trim();
    if trimmed.is_empty() {
        return;
    }
    out.push_str(&format!("#### {heading}\n\n{trimmed}\n\n"));
}

fn push_plain(out: &mut String, body: &str) {
    let trimmed = body.trim();
    if !trimmed.is_empty() {
        out.push_str(&format!("{trimmed}\n\n"));
    }
}

fn push_star_line(out: &mut String, label: &str, body: &str) {
    let trimmed = body.trim();
    if !trimmed.is_empty() {
        out.push_str(&format!("- **{label}**：{trimmed}\n"));
    }
}

fn yaml_quote(value: &str) -> String {
    let mut out = String::with_capacity(value.len() + 2);
    out.push('"');
    for ch in value.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if c.is_control() => {
                out.push_str(&format!("\\u{:04x}", c as u32));
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

fn escape_table_cell(value: &str) -> String {
    value.replace('|', "\\|").replace('\n', " ")
}

fn decision_status_label(status: DecisionStatus) -> &'static str {
    match status {
        DecisionStatus::Proposed => "提议中",
        DecisionStatus::Accepted => "已采纳",
        DecisionStatus::Superseded => "已替代",
    }
}

fn pitfall_status_label(status: PitfallStatus) -> &'static str {
    match status {
        PitfallStatus::Open => "待定位",
        PitfallStatus::Workaround => "已绕过",
        PitfallStatus::Solved => "已解决",
    }
}

fn pitfall_severity_label(severity: PitfallSeverity) -> &'static str {
    match severity {
        PitfallSeverity::Low => "低",
        PitfallSeverity::Medium => "中",
        PitfallSeverity::High => "高",
    }
}

fn harvest_kind_label(kind: HarvestKind) -> &'static str {
    match kind {
        HarvestKind::Star => "STAR 亮点",
        HarvestKind::Milestone => "里程碑",
        HarvestKind::Reflection => "复盘",
    }
}

fn mastery_label(status: MasteryStatus) -> &'static str {
    match status {
        MasteryStatus::Todo => "待准备",
        MasteryStatus::Review => "需要复习",
        MasteryStatus::Mastered => "已掌握",
    }
}

#[cfg(test)]
mod tests {
    use super::{ExportMode, ProjectExportBundle, render_project_markdown};
    use crate::domain::{
        decision::{Decision, DecisionStatus},
        harvest::{Harvest, HarvestKind},
        interview::{InterviewQuestion, MasteryStatus},
        link::LinkedNoteRef,
        pitfall::{Pitfall, PitfallSeverity, PitfallStatus},
        project::{Project, ProjectKind, ProjectSkillBadge, ProjectStatus},
    };

    #[test]
    fn renders_archive_resume_star_and_filtered_interview_material() {
        let hash = "a".repeat(64);
        let bundle = ProjectExportBundle {
            project: Project {
                id: "p1".into(),
                name: "Atlas".into(),
                summary: "本地资产库".into(),
                overview_md: format!("架构图\n\n![arch](assets/{hash}.png)"),
                responsibilities_md: "负责存储与导出".into(),
                intro_short_md: "本地优先项目资产库".into(),
                intro_long_md: "从痛点到落地的完整阐述".into(),
                resume_md: "独立完成桌面应用架构与实现".into(),
                architecture_md: "```mermaid\nflowchart LR\n  A-->B\n```".into(),
                status: ProjectStatus::Active,
                kind: ProjectKind::Personal,
                pinned: true,
                start_date: Some("2026-10-01".into()),
                end_date: None,
                repo_url: Some("https://github.com/example/atlas".into()),
                local_repo_path: None,
                demo_url: None,
                created_at: "2026-12-26T00:00:00.000Z".into(),
                updated_at: "2026-12-26T00:00:00.000Z".into(),
            },
            skills: vec![ProjectSkillBadge {
                skill_id: "s1".into(),
                name: "Rust".into(),
                category: "backend".into(),
                color: None,
                role_note: "本地引擎".into(),
                sort_order: 0,
            }],
            pitfalls: vec![
                Pitfall {
                    id: "f1".into(),
                    project_id: Some("p1".into()),
                    project_name: Some("Atlas".into()),
                    title: "WAL 损坏".into(),
                    status: PitfallStatus::Solved,
                    severity: PitfallSeverity::High,
                    symptom_md: "页校验失败".into(),
                    investigation_md: "检查 -wal 与句柄".into(),
                    root_cause_md: "残留日志".into(),
                    solution_md: "安全恢复".into(),
                    verification_md: "恢复单测通过".into(),
                    is_interview_focus: true,
                    reference_url: None,
                    resolved_at: Some("2026-12-26T00:00:00.000Z".into()),
                    skills: Vec::new(),
                    created_at: String::new(),
                    updated_at: String::new(),
                },
                Pitfall {
                    id: "f2".into(),
                    project_id: Some("p1".into()),
                    project_name: Some("Atlas".into()),
                    title: "普通样式小问题".into(),
                    status: PitfallStatus::Open,
                    severity: PitfallSeverity::Low,
                    symptom_md: "边距偏大".into(),
                    investigation_md: String::new(),
                    root_cause_md: String::new(),
                    solution_md: String::new(),
                    verification_md: String::new(),
                    is_interview_focus: false,
                    reference_url: None,
                    resolved_at: None,
                    skills: Vec::new(),
                    created_at: String::new(),
                    updated_at: String::new(),
                },
            ],
            decisions: vec![Decision {
                id: "d1".into(),
                project_id: "p1".into(),
                title: "选用 FTS5 trigram".into(),
                status: DecisionStatus::Accepted,
                decided_on: "2026-12-25".into(),
                context_md: "需中英混搜".into(),
                alternatives_md: "全表 LIKE".into(),
                choice_md: "trigram + 短词 LIKE".into(),
                rationale_md: "兼顾速度与召回".into(),
                superseded_by_id: None,
                created_at: String::new(),
                updated_at: String::new(),
            }],
            harvests: vec![
                Harvest {
                    id: "h1".into(),
                    project_id: "p1".into(),
                    kind: HarvestKind::Star,
                    title: "构建零漏召回混合检索".into(),
                    content_md: String::new(),
                    star_situation_md: "中文短词无法命中".into(),
                    star_task_md: "支持短词与符号".into(),
                    star_action_md: "实现 Token 级混合路由".into(),
                    star_result_md: "10k 数据 < 20ms".into(),
                    evidence_md: "cargo test 测量输出".into(),
                    resume_line: "设计中英混合检索引擎，万条查询耗时低于 50ms。".into(),
                    is_interview_focus: true,
                    sources: Vec::new(),
                    created_at: String::new(),
                    updated_at: String::new(),
                },
                Harvest {
                    id: "h2".into(),
                    project_id: "p1".into(),
                    kind: HarvestKind::Reflection,
                    title: "普通复盘".into(),
                    content_md: "不应进入面试材料".into(),
                    star_situation_md: String::new(),
                    star_task_md: String::new(),
                    star_action_md: String::new(),
                    star_result_md: String::new(),
                    evidence_md: String::new(),
                    resume_line: String::new(),
                    is_interview_focus: false,
                    sources: Vec::new(),
                    created_at: String::new(),
                    updated_at: String::new(),
                },
            ],
            questions: vec![InterviewQuestion {
                id: "q1".into(),
                project_id: "p1".into(),
                question: "为何使用 WAL 模式？".into(),
                category: "存储".into(),
                answer_md: "读写互不阻塞".into(),
                follow_up_md: "如何安全恢复？".into(),
                mastery_status: MasteryStatus::Mastered,
                created_at: String::new(),
                updated_at: String::new(),
            }],
            linked_notes: vec![LinkedNoteRef {
                note_id: "n1".into(),
                title: "SQLite WAL 原理".into(),
                folder_path: "存储 / 数据库".into(),
                is_favorite: false,
            }],
        };

        let archive = render_project_markdown(&bundle, ExportMode::Archive);
        assert!(archive.markdown.contains("skills: [\"Rust\"]"));
        assert!(archive.markdown.contains("备选方案"));
        assert!(archive.markdown.contains("普通样式小问题"));
        assert!(archive.markdown.contains("为何使用 WAL 模式？"));
        assert_eq!(archive.asset_refs, vec![format!("assets/{hash}.png")]);

        let resume = render_project_markdown(&bundle, ExportMode::ResumeStar);
        assert!(resume.markdown.contains("## Atlas (2026-10-01 ~ 至今)"));
        assert!(resume.markdown.contains("独立完成桌面应用架构与实现"));
        assert!(resume.markdown.contains("**R**：10k 数据 < 20ms"));
        assert!(resume.markdown.contains("设计中英混合检索引擎"));
        assert!(!resume.markdown.contains("WAL 损坏"));

        let interview = render_project_markdown(&bundle, ExportMode::Interview);
        assert!(interview.markdown.contains("30 秒介绍"));
        assert!(interview.markdown.contains("```mermaid"));
        assert!(interview.markdown.contains("WAL 损坏"));
        assert!(interview.markdown.contains("恢复单测通过"));
        assert!(interview.markdown.contains("为何使用 WAL 模式？"));
        assert!(interview.markdown.contains("## 关联知识清单"));
        assert!(
            interview
                .markdown
                .contains("- **SQLite WAL 原理**（存储 / 数据库）")
        );
        assert!(!interview.markdown.contains("普通样式小问题"));
        assert!(!interview.markdown.contains("普通复盘"));
    }
}
