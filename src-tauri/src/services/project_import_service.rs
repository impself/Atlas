//! 本地项目文件夹只读解析服务（零新依赖、零写入源目录、严禁读取 `.env` 与密钥）。
//!
//! 产出的 `ProjectFolderScan` 既服务于新建项目时的确定性一键预填，
//! 也为未来 AI 自动分析插件保留了结构化的 `detected_docs` 上下文清单。

use std::{
    collections::HashSet,
    fs,
    path::{Path, PathBuf},
    process::Command,
};

use rusqlite::{OptionalExtension, params};
use uuid::Uuid;

use crate::domain::{
    error::{AppError, AppResult},
    now_utc_rfc3339,
    project::{Project, ProjectKind, ProjectStatus},
    project_import::{DetectedDoc, DetectedSkill, ImportProjectFromFolderInput, ProjectFolderScan},
    skill::{Skill, SkillCategory, SkillProficiency},
    validate_date_range, validate_iso_date,
};
use crate::services::{
    clean_nullable,
    project_service::{ProjectService, index_project},
    skill_service::{SkillService, find_exact_by_name_or_alias, index_skill},
};

const MAX_READ_BYTES: u64 = 128 * 1024;
const MAX_OVERVIEW_CHARS: usize = 6000;
const MAX_ARCH_CHARS: usize = 8000;
const MAX_SUMMARY_CHARS: usize = 160;
const SKIP_DIRS: &[&str] = &[
    ".git",
    "node_modules",
    "target",
    "dist",
    "build",
    "vendor",
    ".next",
    ".venv",
    "__pycache__",
    "openCode",
];

/// 只读扫描指定本地项目目录，生成可供预览与编辑的项目档案草稿。
pub fn scan_folder(dir_path: &Path) -> AppResult<ProjectFolderScan> {
    if !dir_path.is_dir() {
        return Err(AppError::NotFound(format!(
            "目录不存在或无法访问: {}",
            dir_path.display()
        )));
    }
    let canonical = dir_path
        .canonicalize()
        .unwrap_or_else(|_| dir_path.to_path_buf());
    let local_repo_path = normalize_windows_verbatim(canonical.to_string_lossy().into_owned());

    let dir_name = dir_path
        .file_name()
        .and_then(|n| n.to_str())
        .filter(|s| !s.trim().is_empty())
        .unwrap_or("未命名项目")
        .to_owned();

    let readme = read_first_existing(dir_path, &["README.md", "readme.md", "README.MD"]);
    let name = readme
        .as_ref()
        .and_then(|(_, text)| extract_first_h1(text))
        .unwrap_or(dir_name);
    let summary = readme
        .as_ref()
        .and_then(|(_, text)| extract_summary_paragraph(text))
        .unwrap_or_default();

    let arch = read_first_existing(
        dir_path,
        &[
            "arch.md",
            "ARCHITECTURE.md",
            "architecture.md",
            "docs/architecture.md",
            "docs/arch.md",
        ],
    );
    let (architecture_md, architecture_source) = match arch {
        Some((rel, text)) => {
            let truncated = truncate_chars(text.trim(), MAX_ARCH_CHARS);
            (
                format!("> 初始内容导入自 `{rel}`，可继续补充或交由 AI 梳理。\n\n{truncated}"),
                Some(rel),
            )
        }
        None => (String::new(), None),
    };

    let detected_docs = collect_key_docs(dir_path);
    let overview_md = build_overview_md(readme.as_ref(), &detected_docs);

    let repo_url = read_git_origin_url(dir_path);
    let (start_date, end_date) = read_git_date_range(dir_path);

    let mut detected_skills = Vec::new();
    let mut seen_skills = HashSet::new();
    scan_manifests(
        dir_path,
        dir_path,
        0,
        &mut detected_skills,
        &mut seen_skills,
    );
    if dir_path.join(".github").join("workflows").is_dir() {
        push_skill(
            &mut detected_skills,
            &mut seen_skills,
            "GitHub Actions",
            SkillCategory::Infra,
            ".github/workflows",
        );
    }

    let missing_fields = vec![
        "个人职责（需由用户补充或确认）".to_owned(),
        "30 秒 / 3 分钟口述介绍（后续可接入 AI 基于文档生成草稿）".to_owned(),
        "简历项目描述与量化结果（须由用户核实）".to_owned(),
        "踩坑排查过程、项目亮点与面试题".to_owned(),
        "Demo / 线上访问地址（如适用）".to_owned(),
    ];

    Ok(ProjectFolderScan {
        local_repo_path,
        name,
        summary,
        overview_md,
        architecture_md,
        architecture_source,
        repo_url,
        start_date,
        end_date,
        suggested_status: ProjectStatus::Active,
        suggested_kind: ProjectKind::Personal,
        detected_skills,
        detected_docs,
        missing_fields,
    })
}

/// 按用户确认的预览草稿在单个 SQLite 事务内创建项目并绑定技术栈（防重复导入与半成品残留）。
pub fn import_from_folder(
    input: ImportProjectFromFolderInput,
    projects: &ProjectService,
    _skills: &SkillService,
) -> AppResult<Project> {
    let name = input.name.trim();
    if name.is_empty() {
        return Err(AppError::Validation("项目名称不能为空".into()));
    }
    let start_date = match clean_nullable(input.start_date) {
        Some(raw) => Some(validate_iso_date(&raw, "开始日期")?),
        None => None,
    };
    let end_date = match clean_nullable(input.end_date) {
        Some(raw) => Some(validate_iso_date(&raw, "结束日期")?),
        None => None,
    };
    validate_date_range(start_date.as_deref(), end_date.as_deref())?;

    let local_repo_path = clean_nullable(Some(input.local_repo_path));
    let repo_url = clean_nullable(input.repo_url);
    let now = now_utc_rfc3339();
    let project = Project {
        id: Uuid::now_v7().to_string(),
        name: name.to_owned(),
        summary: input.summary.trim().to_owned(),
        overview_md: input.overview_md,
        responsibilities_md: String::new(),
        intro_short_md: String::new(),
        intro_long_md: String::new(),
        resume_md: String::new(),
        architecture_md: input.architecture_md,
        status: input.status.unwrap_or(ProjectStatus::Idea),
        kind: input.kind.unwrap_or(ProjectKind::Personal),
        pinned: false,
        start_date,
        end_date,
        repo_url,
        local_repo_path,
        demo_url: None,
        created_at: now.clone(),
        updated_at: now,
    };

    projects.db().with_conn(|conn| {
        let tx = conn.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        if let Some(ref repo_path) = project.local_repo_path {
            let duplicate: Option<String> = tx
                .query_row(
                    "SELECT name FROM projects WHERE local_repo_path = ?1 LIMIT 1",
                    params![repo_path],
                    |row| row.get(0),
                )
                .optional()?;
            if let Some(existing_name) = duplicate {
                return Err(AppError::Conflict(format!(
                    "该本地仓库已导入为项目「{existing_name}」，请勿重复导入"
                )));
            }
        }

        tx.execute(
            "INSERT INTO projects (
                id, name, summary, overview_md, architecture_md, status, kind, pinned,
                start_date, end_date, repo_url, local_repo_path, created_at, updated_at
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, 0, ?8, ?9, ?10, ?11, ?12, ?12)",
            params![
                project.id,
                project.name,
                project.summary,
                project.overview_md,
                project.architecture_md,
                project.status.as_str(),
                project.kind.as_str(),
                project.start_date,
                project.end_date,
                project.repo_url,
                project.local_repo_path,
                project.created_at,
            ],
        )?;
        index_project(&tx, &project)?;

        let mut next_order: i32 = 0;
        for skill_draft in input.skills {
            let skill_name = skill_draft.name.trim();
            if skill_name.is_empty() {
                continue;
            }
            let lower = skill_name.to_lowercase();
            let skill = match find_exact_by_name_or_alias(&tx, &lower)? {
                Some(existing) => existing,
                None => {
                    let created_skill = Skill {
                        id: Uuid::now_v7().to_string(),
                        name: skill_name.to_owned(),
                        aliases: Vec::new(),
                        category: skill_draft.category,
                        color: None,
                        proficiency: SkillProficiency::Learning,
                        created_at: project.created_at.clone(),
                        updated_at: project.created_at.clone(),
                    };
                    tx.execute(
                        "INSERT INTO skills (id, name, aliases_json, category, color, proficiency, created_at, updated_at)
                         VALUES (?1, ?2, '[]', ?3, NULL, ?4, ?5, ?5)",
                        params![
                            created_skill.id,
                            created_skill.name,
                            created_skill.category.as_str(),
                            created_skill.proficiency.as_str(),
                            created_skill.created_at,
                        ],
                    )?;
                    index_skill(&tx, &created_skill)?;
                    created_skill
                }
            };
            let note = if skill_draft.source_hint.trim().is_empty() {
                String::new()
            } else {
                format!("识别自 {}", skill_draft.source_hint.trim())
            };
            tx.execute(
                "INSERT INTO project_skills (project_id, skill_id, role_note, sort_order)
                 VALUES (?1, ?2, ?3, ?4)
                 ON CONFLICT(project_id, skill_id) DO NOTHING",
                params![project.id, skill.id, note, next_order],
            )?;
            next_order += 1;
        }
        tx.commit()?;
        Ok::<(), AppError>(())
    })?;

    projects.publish_created(project.id.clone());
    Ok(project)
}

fn read_safe_text(path: &Path) -> Option<String> {
    let file_name = path.file_name()?.to_string_lossy().to_ascii_lowercase();
    // 硬性跳过敏感文件，避免误读取密钥或环境变量
    if file_name == ".env"
        || file_name.starts_with(".env.")
        || file_name.ends_with(".pem")
        || file_name.ends_with(".key")
    {
        return None;
    }
    let meta = fs::metadata(path).ok()?;
    if !meta.is_file() || meta.len() > MAX_READ_BYTES {
        return None;
    }
    fs::read_to_string(path).ok()
}

fn read_first_existing(root: &Path, candidates: &[&str]) -> Option<(String, String)> {
    for rel in candidates {
        let full = root.join(rel);
        if let Some(text) = read_safe_text(&full) {
            return Some(((*rel).to_owned(), text));
        }
    }
    None
}

fn extract_first_h1(md: &str) -> Option<String> {
    for line in md.lines() {
        let trimmed = line.trim();
        if let Some(rest) = trimmed.strip_prefix("# ") {
            let clean = rest.trim();
            if !clean.is_empty() {
                return Some(clean.to_owned());
            }
        }
    }
    None
}

fn extract_summary_paragraph(md: &str) -> Option<String> {
    let mut in_fence = false;
    let mut buf = Vec::new();
    for line in md.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with("```") || trimmed.starts_with("~~~") {
            in_fence = !in_fence;
            continue;
        }
        if in_fence {
            continue;
        }
        if trimmed.is_empty() {
            if !buf.is_empty() {
                break;
            }
            continue;
        }
        if trimmed.starts_with('#')
            || trimmed.starts_with("![")
            || trimmed.starts_with('|')
            || trimmed.starts_with('-')
            || trimmed.starts_with('*')
            || trimmed.starts_with('>')
        {
            if !buf.is_empty() {
                break;
            }
            continue;
        }
        buf.push(trimmed);
    }
    if buf.is_empty() {
        return None;
    }
    let joined = buf.join(" ").replace("**", "").replace('`', "");
    Some(truncate_chars(&joined, MAX_SUMMARY_CHARS))
}

fn build_overview_md(readme: Option<&(String, String)>, docs: &[DetectedDoc]) -> String {
    let mut parts = Vec::new();
    if let Some((rel, text)) = readme {
        let body = truncate_chars(text.trim(), MAX_OVERVIEW_CHARS);
        parts.push(format!(
            "> 初始内容导入自 `{rel}`，可根据实际情况增删修改。\n\n{body}"
        ));
    }
    if !docs.is_empty() {
        let mut table = String::from(
            "## 已发现的关键文档（后续可供 AI 自动分析读取）\n\n| 文档路径 | 大小 |\n| :--- | :--- |\n",
        );
        for doc in docs.iter().take(20) {
            let kb = (f64::from(doc.size_bytes) / 1024.0).max(0.1);
            table.push_str(&format!("| `{}` | {kb:.1} KB |\n", doc.rel_path));
        }
        parts.push(table);
    }
    parts.join("\n\n")
}

fn collect_key_docs(root: &Path) -> Vec<DetectedDoc> {
    let mut docs = Vec::new();
    let mut seen = HashSet::new();
    let root_candidates = [
        "README.md",
        "prd.md",
        "PRD.md",
        "arch.md",
        "ARCHITECTURE.md",
        "DESIGN.md",
        "AGENTS.md",
        "HANDOFF.md",
        "CHANGELOG.md",
    ];
    for rel in root_candidates {
        let path = root.join(rel);
        if path.is_file() && seen.insert(rel.to_ascii_lowercase()) {
            push_doc(&mut docs, root, &path);
        }
    }
    let docs_dir = root.join("docs");
    if docs_dir.is_dir() {
        walk_docs(root, &docs_dir, 0, &mut docs, &mut seen);
    }
    docs.sort_by(|a, b| a.rel_path.cmp(&b.rel_path));
    docs
}

fn walk_docs(
    root: &Path,
    dir: &Path,
    depth: usize,
    out: &mut Vec<DetectedDoc>,
    seen: &mut HashSet<String>,
) {
    if depth > 2 || out.len() >= 40 {
        return;
    }
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    let mut paths: Vec<PathBuf> = entries.filter_map(|e| e.ok().map(|v| v.path())).collect();
    paths.sort();
    for path in paths {
        if out.len() >= 40 {
            return;
        }
        if path.is_dir() {
            if let Some(name) = path.file_name().and_then(|n| n.to_str())
                && !SKIP_DIRS.contains(&name)
            {
                walk_docs(root, &path, depth + 1, out, seen);
            }
            continue;
        }
        if path
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case("md"))
        {
            let rel = to_rel_slash(root, &path);
            if seen.insert(rel.to_ascii_lowercase()) {
                push_doc(out, root, &path);
            }
        }
    }
}

fn push_doc(out: &mut Vec<DetectedDoc>, root: &Path, path: &Path) {
    let Ok(meta) = fs::metadata(path) else {
        return;
    };
    let size_bytes = u32::try_from(meta.len()).unwrap_or(u32::MAX);
    out.push(DetectedDoc {
        rel_path: to_rel_slash(root, path),
        size_bytes,
    });
}

fn scan_manifests(
    root: &Path,
    dir: &Path,
    depth: usize,
    out: &mut Vec<DetectedSkill>,
    seen: &mut HashSet<String>,
) {
    if depth > 1 {
        return;
    }
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    let mut subdirs = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        if path.is_dir() {
            if depth == 0 && !name.starts_with('.') && !SKIP_DIRS.contains(&name) {
                subdirs.push(path);
            }
            continue;
        }
        let rel = to_rel_slash(root, &path);
        match name {
            "go.mod" => {
                if let Some(text) = read_safe_text(&path) {
                    parse_go_mod(&text, &rel, out, seen);
                }
            }
            "Cargo.toml" => {
                if let Some(text) = read_safe_text(&path) {
                    parse_cargo_toml(&text, &rel, out, seen);
                }
            }
            "package.json" => {
                if let Some(text) = read_safe_text(&path) {
                    parse_package_json(&text, &rel, out, seen);
                }
            }
            "pyproject.toml" | "requirements.txt" => {
                if let Some(text) = read_safe_text(&path) {
                    parse_python_manifest(&text, &rel, out, seen);
                }
            }
            "Dockerfile" | "docker-compose.yml" | "docker-compose.yaml" => {
                push_skill(out, seen, "Docker", SkillCategory::Infra, &rel);
            }
            "pom.xml" | "build.gradle" | "build.gradle.kts" => {
                push_skill(out, seen, "Java", SkillCategory::Backend, &rel);
            }
            _ => {}
        }
    }
    subdirs.sort();
    for sub in subdirs {
        scan_manifests(root, &sub, depth + 1, out, seen);
    }
}

fn parse_go_mod(text: &str, rel: &str, out: &mut Vec<DetectedSkill>, seen: &mut HashSet<String>) {
    push_skill(out, seen, "Go", SkillCategory::Backend, rel);
    let lower = text.to_ascii_lowercase();
    let rules = [
        ("wailsapp/wails", "Wails", SkillCategory::Desktop),
        ("go-sqlite3", "SQLite", SkillCategory::Database),
        ("modernc.org/sqlite", "SQLite", SkillCategory::Database),
        ("go-tree-sitter", "tree-sitter", SkillCategory::Tool),
        ("gin-gonic/gin", "Gin", SkillCategory::Backend),
        ("gorilla/websocket", "WebSocket", SkillCategory::Backend),
        ("coder/websocket", "WebSocket", SkillCategory::Backend),
        ("pgx", "PostgreSQL", SkillCategory::Database),
        ("go-redis", "Redis", SkillCategory::Database),
    ];
    for (needle, name, cat) in rules {
        if lower.contains(needle) {
            push_skill(out, seen, name, cat, rel);
        }
    }
}

fn parse_cargo_toml(
    text: &str,
    rel: &str,
    out: &mut Vec<DetectedSkill>,
    seen: &mut HashSet<String>,
) {
    push_skill(out, seen, "Rust", SkillCategory::Backend, rel);
    let lower = text.to_ascii_lowercase();
    let rules = [
        ("tauri", "Tauri", SkillCategory::Desktop),
        ("rusqlite", "SQLite", SkillCategory::Database),
        ("sqlx", "SQLx", SkillCategory::Database),
        ("tokio", "Tokio", SkillCategory::Backend),
        ("axum", "Axum", SkillCategory::Backend),
        ("serde", "Serde", SkillCategory::Tool),
    ];
    for (needle, name, cat) in rules {
        if lower.contains(needle) {
            push_skill(out, seen, name, cat, rel);
        }
    }
}

fn parse_package_json(
    text: &str,
    rel: &str,
    out: &mut Vec<DetectedSkill>,
    seen: &mut HashSet<String>,
) {
    let Ok(val) = serde_json::from_str::<serde_json::Value>(text) else {
        return;
    };
    let mut deps = HashSet::new();
    for section in ["dependencies", "devDependencies"] {
        if let Some(obj) = val.get(section).and_then(serde_json::Value::as_object) {
            for key in obj.keys() {
                deps.insert(key.to_ascii_lowercase());
            }
        }
    }
    let rules = [
        ("react", "React", SkillCategory::Frontend),
        ("typescript", "TypeScript", SkillCategory::Frontend),
        ("vite", "Vite", SkillCategory::Tool),
        ("tailwindcss", "Tailwind CSS", SkillCategory::Frontend),
        ("next", "Next.js", SkillCategory::Frontend),
        ("vue", "Vue", SkillCategory::Frontend),
        ("zustand", "Zustand", SkillCategory::Frontend),
        ("radix-ui", "Radix UI", SkillCategory::Frontend),
        (
            "@tanstack/react-query",
            "React Query",
            SkillCategory::Frontend,
        ),
        ("@tiptap/core", "Tiptap", SkillCategory::Frontend),
        ("monaco-editor", "Monaco Editor", SkillCategory::Frontend),
        ("@xterm/xterm", "xterm.js", SkillCategory::Frontend),
        ("motion", "Motion", SkillCategory::Frontend),
        ("framer-motion", "Motion", SkillCategory::Frontend),
        ("mermaid", "Mermaid", SkillCategory::Tool),
        ("express", "Node.js", SkillCategory::Backend),
        ("better-sqlite3", "SQLite", SkillCategory::Database),
    ];
    for (pkg, name, cat) in rules {
        if deps.contains(pkg) {
            push_skill(out, seen, name, cat, rel);
        }
    }
}

fn parse_python_manifest(
    text: &str,
    rel: &str,
    out: &mut Vec<DetectedSkill>,
    seen: &mut HashSet<String>,
) {
    push_skill(out, seen, "Python", SkillCategory::Backend, rel);
    let lower = text.to_ascii_lowercase();
    let rules = [
        ("fastapi", "FastAPI", SkillCategory::Backend),
        ("django", "Django", SkillCategory::Backend),
        ("flask", "Flask", SkillCategory::Backend),
        ("torch", "PyTorch", SkillCategory::Ai),
        ("sqlalchemy", "SQLAlchemy", SkillCategory::Database),
    ];
    for (needle, name, cat) in rules {
        if lower.contains(needle) {
            push_skill(out, seen, name, cat, rel);
        }
    }
}

fn push_skill(
    out: &mut Vec<DetectedSkill>,
    seen: &mut HashSet<String>,
    name: &str,
    category: SkillCategory,
    source_hint: &str,
) {
    if seen.insert(name.to_ascii_lowercase()) {
        out.push(DetectedSkill {
            name: name.to_owned(),
            category,
            source_hint: source_hint.to_owned(),
        });
    }
}

/// 纯文件读取 `.git/config` 解析 `origin` 远程 URL（不强依赖系统已安装 git）。
fn read_git_origin_url(root: &Path) -> Option<String> {
    let config = read_safe_text(&root.join(".git").join("config"))?;
    let mut in_origin = false;
    for line in config.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with('[') {
            in_origin = trimmed.eq_ignore_ascii_case("[remote \"origin\"]");
            continue;
        }
        if in_origin
            && let Some(raw) = trimmed.strip_prefix("url")
            && let Some(url) = raw.trim_start().strip_prefix('=')
        {
            let cleaned = url.trim();
            if cleaned.is_empty() {
                return None;
            }
            if let Some(rest) = cleaned.strip_prefix("git@github.com:") {
                return Some(format!(
                    "https://github.com/{}",
                    rest.trim_end_matches(".git")
                ));
            }
            return Some(cleaned.to_owned());
        }
    }
    None
}

/// 尝试调用本机 `git log` 读取首末次提交日期（无 git 或非 git 目录时静默返回 `None`）。
fn read_git_date_range(root: &Path) -> (Option<String>, Option<String>) {
    if !root.join(".git").exists() {
        return (None, None);
    }
    let output = Command::new("git")
        .arg("-C")
        .arg(root)
        .args(["log", "--format=%cs"])
        .output();
    let Ok(out) = output else {
        return (None, None);
    };
    if !out.status.success() {
        return (None, None);
    }
    let text = String::from_utf8_lossy(&out.stdout);
    let mut dates = text.lines().map(str::trim).filter(|l| l.len() == 10);
    let latest = dates.next().map(str::to_owned);
    let earliest = dates
        .next_back()
        .map(str::to_owned)
        .or_else(|| latest.clone());
    (earliest, latest)
}

fn to_rel_slash(root: &Path, path: &Path) -> String {
    path.strip_prefix(root)
        .unwrap_or(path)
        .to_string_lossy()
        .replace('\\', "/")
}

fn normalize_windows_verbatim(path: String) -> String {
    path.strip_prefix(r"\\?\")
        .map(str::to_owned)
        .unwrap_or(path)
}

fn truncate_chars(text: &str, max_chars: usize) -> String {
    let mut chars = text.chars();
    let prefix: String = chars.by_ref().take(max_chars).collect();
    if chars.next().is_some() {
        format!("{prefix}\n\n…（内容较长已截断，完整原文请点击顶部「本地目录」查看）")
    } else {
        prefix
    }
}

#[cfg(test)]
mod tests {
    use std::{fs, path::Path, path::PathBuf};

    use super::{import_from_folder, scan_folder};
    use crate::db::DbHandle;
    use crate::domain::{
        event::EventBus, project_import::ImportProjectFromFolderInput, skill::SkillCategory,
    };
    use crate::services::{project_service::ProjectService, skill_service::SkillService};

    #[test]
    fn scans_fixture_repo_skips_secrets_and_imports_project_with_skills() {
        let root: PathBuf =
            std::env::temp_dir().join(format!("atlas-folder-import-{}", uuid::Uuid::new_v4()));
        let repo = root.join("sample-app");
        fs::create_dir_all(repo.join("frontend")).expect("frontend dir");
        fs::create_dir_all(repo.join(".git")).expect("git dir");
        fs::create_dir_all(repo.join("docs")).expect("docs dir");

        fs::write(
            repo.join("README.md"),
            "# Sample App\n\n面向工程师的 **本地** 示例工作台。\n",
        )
        .expect("readme");
        fs::write(repo.join("arch.md"), "## 分层\n\n控制面 + 前端。\n").expect("arch");
        fs::write(repo.join("docs/PROGRESS.md"), "# 进度\n").expect("progress");
        fs::write(repo.join(".env"), "SECRET_TOKEN=must-never-leak\n").expect("env");
        fs::write(
            repo.join(".git/config"),
            "[remote \"origin\"]\n\turl = git@github.com:demo/sample-app.git\n",
        )
        .expect("git config");
        fs::write(
            repo.join("go.mod"),
            "module sample\n\nrequire github.com/wailsapp/wails/v3 v3.1.0\n",
        )
        .expect("go.mod");
        fs::write(
            repo.join("frontend/package.json"),
            r#"{"dependencies":{"react":"19.0.0","typescript":"5.8.0","vite":"6.0.0"}}"#,
        )
        .expect("pkg");

        let scan = scan_folder(&repo).expect("scan");
        assert_eq!(scan.name, "Sample App");
        assert_eq!(scan.summary, "面向工程师的 本地 示例工作台。");
        assert_eq!(
            scan.repo_url.as_deref(),
            Some("https://github.com/demo/sample-app")
        );
        assert!(scan.architecture_md.contains("控制面 + 前端"));
        assert!(!scan.overview_md.contains("must-never-leak"));
        assert!(
            !scan
                .detected_docs
                .iter()
                .any(|d| d.rel_path.contains(".env"))
        );
        assert!(scan.detected_skills.iter().any(|s| s.name == "Go"));
        assert!(
            scan.detected_skills
                .iter()
                .any(|s| s.name == "Wails" && s.category == SkillCategory::Desktop)
        );
        assert!(scan.detected_skills.iter().any(|s| s.name == "React"));

        // 真正写入 SQLite 并绑定识别到的技能
        let db = DbHandle::open(&root.join("atlas-data")).expect("open db");
        let events = EventBus::new();
        let projects = ProjectService::new(db.clone(), events.clone());
        let skills = SkillService::new(db.clone(), events);
        let imported = import_from_folder(
            ImportProjectFromFolderInput {
                local_repo_path: scan.local_repo_path,
                name: scan.name,
                summary: scan.summary,
                overview_md: scan.overview_md,
                architecture_md: scan.architecture_md,
                status: Some(scan.suggested_status),
                kind: Some(scan.suggested_kind),
                repo_url: scan.repo_url,
                start_date: scan.start_date,
                end_date: scan.end_date,
                skills: scan.detected_skills,
            },
            &projects,
            &skills,
        )
        .expect("import");

        let card = projects.get(&imported.id).expect("get card");
        assert_eq!(card.project.name, "Sample App");
        assert!(card.skills.iter().any(|s| s.name == "Wails"));
        assert!(card.project.overview_md.contains("Sample App"));

        drop((skills, projects, db));
        fs::remove_dir_all(&root).expect("cleanup");
    }

    #[test]
    fn scans_real_yuanjian_repo_when_present_read_only() {
        let yuanjian = Path::new(r"D:\desktop\jobs\projects\yuanjian");
        if !yuanjian.is_dir() {
            return;
        }
        let scan = scan_folder(yuanjian).expect("scan yuanjian");
        assert_eq!(scan.name, "Yuanjian");
        assert!(
            scan.repo_url
                .as_deref()
                .is_some_and(|u| u.contains("github.com/impself/jianyuan"))
        );
        assert!(scan.start_date.is_some());
        assert!(scan.end_date.is_some());
        assert!(scan.architecture_source.as_deref() == Some("arch.md"));
        assert!(!scan.overview_md.contains("API_KEY="));
        for expected in ["Go", "Wails", "SQLite", "React", "TypeScript", "Vite"] {
            assert!(
                scan.detected_skills.iter().any(|s| s.name == expected),
                "expected skill {expected} in {:?}",
                scan.detected_skills
            );
        }
        assert!(scan.detected_docs.iter().any(|d| d.rel_path == "prd.md"));
        assert!(scan.detected_docs.iter().any(|d| d.rel_path == "arch.md"));
        assert!(scan.detected_docs.iter().any(|d| d.rel_path == "DESIGN.md"));
    }
}
