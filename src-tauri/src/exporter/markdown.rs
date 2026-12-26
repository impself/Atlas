//! Markdown 渲染器：完整项目档案与简历 STAR 素材。

use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use crate::domain::{
    decision::{Decision, DecisionStatus},
    harvest::{Harvest, HarvestKind},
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
}

/// 单个项目的完整导出数据集合。
pub struct ProjectExportBundle {
    pub project: Project,
    pub skills: Vec<ProjectSkillBadge>,
    pub pitfalls: Vec<Pitfall>,
    pub decisions: Vec<Decision>,
    pub harvests: Vec<Harvest>,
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

    // YAML Frontmatter
    out.push_str("---\n");
    out.push_str(&format!("title: {}\n", yaml_quote(&p.name)));
    out.push_str(&format!("status: {}\n", p.status.as_str()));
    out.push_str(&format!("kind: {}\n", p.kind.as_str()));
    if let Some(start) = &p.start_date {
        out.push_str(&format!("start_date: {start}\n"));
    }
    if let Some(end) = &p.end_date {
        out.push_str(&format!("end_date: {end}\n"));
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
    out.push_str(&format!("updated_at: {}\n", p.updated_at));
    out.push_str("---\n\n");

    out.push_str(&format!("# {}\n\n", p.name));
    if !p.summary.trim().is_empty() {
        out.push_str(&format!("> {}\n\n", p.summary.trim()));
    }

    if !bundle.skills.is_empty() {
        out.push_str("## 技术栈\n\n| 技术栈 | 分类 | 角色备注 |\n| :--- | :--- | :--- |\n");
        for skill in &bundle.skills {
            out.push_str(&format!(
                "| {} | {} | {} |\n",
                escape_table_cell(&skill.name),
                escape_table_cell(&skill.category),
                escape_table_cell(&skill.role_note),
            ));
        }
        out.push('\n');
    }

    if !p.overview_md.trim().is_empty() {
        out.push_str("## 项目概览\n\n");
        out.push_str(p.overview_md.trim());
        out.push_str("\n\n");
    }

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
            out.push_str(&format!(
                "### {}（{} · {}）\n\n",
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
            push_section(&mut out, "根因分析", &f.root_cause_md);
            push_section(&mut out, "解决方案", &f.solution_md);
        }
    }

    if !bundle.harvests.is_empty() {
        out.push_str("## 收获与里程碑\n\n");
        for h in &bundle.harvests {
            out.push_str(&format!(
                "### {}（{}）\n\n",
                h.title,
                harvest_kind_label(h.kind)
            ));
            if h.kind == HarvestKind::Star {
                push_section(&mut out, "Situation（背景与目标）", &h.star_situation_md);
                push_section(&mut out, "Task（挑战与难点）", &h.star_task_md);
                push_section(&mut out, "Action（关键行动）", &h.star_action_md);
                push_section(&mut out, "Result（结果与影响）", &h.star_result_md);
            } else {
                push_plain(&mut out, &h.content_md);
            }
        }
    }

    out.trim_end().to_owned() + "\n"
}

fn render_resume_star(bundle: &ProjectExportBundle) -> String {
    let p = &bundle.project;
    let mut out = String::new();
    let period = match (&p.start_date, &p.end_date) {
        (Some(s), Some(e)) => format!(" ({s} ~ {e})"),
        (Some(s), None) => format!(" ({s} ~ 至今)"),
        _ => String::new(),
    };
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

    let stars: Vec<&Harvest> = bundle
        .harvests
        .iter()
        .filter(|h| h.kind == HarvestKind::Star)
        .collect();
    if stars.is_empty() {
        out.push_str("> 暂无 STAR 亮点卡片，可在项目「收获与里程碑」或从踩坑/ADR 一键提炼。\n");
        return out;
    }

    out.push_str("**核心亮点（STAR）**\n\n");
    for h in stars {
        out.push_str(&format!("### {}\n\n", h.title));
        push_star_line(&mut out, "S", &h.star_situation_md);
        push_star_line(&mut out, "T", &h.star_task_md);
        push_star_line(&mut out, "A", &h.star_action_md);
        push_star_line(&mut out, "R", &h.star_result_md);
        out.push('\n');
    }
    out.trim_end().to_owned() + "\n"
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
    format!("\"{}\"", value.replace('\\', "\\\\").replace('"', "\\\""))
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

#[cfg(test)]
mod tests {
    use super::{ExportMode, ProjectExportBundle, render_project_markdown};
    use crate::domain::{
        decision::{Decision, DecisionStatus},
        harvest::{Harvest, HarvestKind},
        pitfall::{Pitfall, PitfallSeverity, PitfallStatus},
        project::{Project, ProjectKind, ProjectSkillBadge, ProjectStatus},
    };

    #[test]
    fn renders_archive_with_asset_refs_and_resume_star() {
        let hash = "a".repeat(64);
        let bundle = ProjectExportBundle {
            project: Project {
                id: "p1".into(),
                name: "Atlas".into(),
                summary: "本地资产库".into(),
                overview_md: format!("架构图\n\n![arch](assets/{hash}.png)"),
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
            pitfalls: vec![Pitfall {
                id: "f1".into(),
                project_id: Some("p1".into()),
                project_name: Some("Atlas".into()),
                title: "WAL 损坏".into(),
                status: PitfallStatus::Solved,
                severity: PitfallSeverity::High,
                symptom_md: "页校验失败".into(),
                root_cause_md: "残留日志".into(),
                solution_md: "安全恢复".into(),
                reference_url: None,
                resolved_at: Some("2026-12-26T00:00:00.000Z".into()),
                skills: Vec::new(),
                created_at: String::new(),
                updated_at: String::new(),
            }],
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
            harvests: vec![Harvest {
                id: "h1".into(),
                project_id: "p1".into(),
                kind: HarvestKind::Star,
                title: "构建零漏召回混合检索".into(),
                content_md: String::new(),
                star_situation_md: "中文短词无法命中".into(),
                star_task_md: "支持短词与符号".into(),
                star_action_md: "实现 Token 级混合路由".into(),
                star_result_md: "10k 数据 < 20ms".into(),
                created_at: String::new(),
                updated_at: String::new(),
            }],
        };

        let archive = render_project_markdown(&bundle, ExportMode::Archive);
        assert!(archive.markdown.contains("skills: [\"Rust\"]"));
        assert!(archive.markdown.contains("备选方案"));
        assert_eq!(archive.asset_refs, vec![format!("assets/{hash}.png")]);

        let resume = render_project_markdown(&bundle, ExportMode::ResumeStar);
        assert!(resume.markdown.contains("## Atlas (2026-10-01 ~ 至今)"));
        assert!(resume.markdown.contains("**R**：10k 数据 < 20ms"));
        assert!(!resume.markdown.contains("WAL 损坏"));
    }
}
