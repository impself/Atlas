//! 使用本机正式库中的 Yuanjian 真实项目材料与用户提供的「大模型 Agent 基础设施」JD，
//! 在隔离临时目录内只读调用 `ResumeVariantService::generate_variants` 预览 3 个版本效果。
//! 默认 `#[ignore]`；严禁修改正式库、严禁打印 API Key。

use std::{
    collections::HashMap,
    fs,
    path::{Path, PathBuf},
};

use atlas_lib::{
    db::DbHandle,
    domain::{
        ai::SaveAiConfigInput,
        event::EventBus,
        resume::{GenerateResumeVariantsInput, ResumeStyle},
    },
    services::{
        ai_service::AiService, decision_service::DecisionService, harvest_service::HarvestService,
        pitfall_service::PitfallService, project_service::ProjectService,
        resume_variant_service::ResumeVariantService,
    },
};
use uuid::Uuid;

struct TempDirGuard(PathBuf);

impl Drop for TempDirGuard {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn load_dotenv(path: &Path) -> HashMap<String, String> {
    let mut map = HashMap::new();
    let content = fs::read_to_string(path).expect("读取 .env 失败");
    for raw in content.lines() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if let Some((k, v)) = line.split_once('=') {
            map.insert(
                k.trim().to_owned(),
                v.trim().trim_matches('"').trim_matches('\'').to_owned(),
            );
        }
    }
    map
}

const AGENT_INFRA_JD: &str = r#"岗位描述
面向大模型 Agent 的训练、评测与运行场景，建设稳定、高效、可扩展的基础设施，覆盖执行环境、任务调度、数据与镜像流水线、自动化评测及开发者工具，支持 Agent 在软件工程、终端操作等复杂任务中的规模化运行。
岗位职责
根据经验与能力，参与或负责以下方向：
Agent Runtime 与沙盒环境：设计和开发 Agent 执行环境，完善命令执行、文件操作、会话管理、环境隔离及资源回收机制，支持多轮交互与长时间任务运行。
任务调度与集群基础设施：建设容器化任务运行平台，优化并发调度、资源分配、镜像预热、缓存复用及故障恢复，提升任务吞吐与资源利用率。
环境与数据流水线：建设任务数据接入、镜像构建与分发、依赖管理、环境校验及版本管理流程，保障任务运行的一致性与可复现性。
Agent 评测平台：建设可扩展的评测框架，支持多类任务、Agent 和模型接入，完善测试执行、结果解析、轨迹采集与质量校验，保障评测结果可信。
SDK 与开发者工具：设计统一的服务接口、SDK 和命令行工具，打通模型、Agent、执行环境与评测服务，提升实验接入与批量运行效率。
稳定性与性能优化：完善日志、指标、链路追踪及故障诊断体系，持续优化任务成功率、启动延迟、运行成本与系统可维护性。
职位要求
任职要求
具备扎实的编程能力，不限编程语言，能够开展后端服务或系统工具的设计与开发。
掌握操作系统、计算机网络、数据结构等基础知识，理解进程管理、文件系统、并发编程与网络通信。
熟悉 Linux 开发环境及 Git 工作流，具备代码阅读、问题复现、故障定位和方案验证能力。
具备良好的工程习惯，重视功能设计、安全边界、性能评估与自动化测试。
对大模型 Agent 及其基础设施有持续兴趣或实践经验，理解模型调用、工具执行、环境交互与结果反馈的基本链路。
具备清晰的技术表达与协作能力，能够围绕实际问题推进方案落地。
加分项
熟悉 Claude Code 等前沿 Coding Agent Harness，了解其工具执行、上下文管理、权限控制与扩展机制，具有深度使用或集成开发经验。
具有 Docker、Kubernetes、容器运行时、沙盒隔离或集群调度相关经验。
具有分布式任务系统、工作流引擎、缓存系统、存储系统或 CI/CD 平台研发经验。
具有 Coding Agent、工具调用、运行轨迹采集或 Agent 框架开发经验。
熟悉 SWE-bench、Terminal-Bench 等评测体系，具有自动化测试、评测框架或数据质量保障经验。
了解大模型训练、强化学习中的环境交互、并行采样、轨迹管理或奖励反馈流程。
具有开源项目贡献，或在性能优化、稳定性治理、复杂故障排查方面有实际成果。"#;

#[test]
#[ignore = "真实模型生成 Yuanjian 简历预览，仅手动执行"]
fn preview_yuanjian_agent_infra_resume_variants() {
    let appdata = std::env::var("APPDATA").expect("APPDATA");
    let formal_db = PathBuf::from(appdata)
        .join("com.atlas.desktop")
        .join("atlas.db");
    assert!(formal_db.is_file(), "未找到正式库 {:?}", formal_db);

    // 拷贝正式库副本到临时目录，绝不修改用户正式库！
    let tmp_dir = std::env::temp_dir().join(format!("atlas-yuanjian-resume-{}", Uuid::now_v7()));
    fs::create_dir_all(&tmp_dir).expect("temp dir");
    let _guard = TempDirGuard(tmp_dir.clone());
    fs::copy(&formal_db, tmp_dir.join("atlas.db")).expect("copy formal db");

    let repo_root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("repo root");
    let env_map = load_dotenv(&repo_root.join(".env"));
    let base_url = env_map.get("ATLAS_AI_BASE_URL").cloned().expect("base_url");
    let model = env_map.get("ATLAS_AI_MODEL").cloned().expect("model");
    let api_key = env_map.get("ATLAS_AI_API_KEY").cloned().expect("api_key");

    let db = DbHandle::open(&tmp_dir).expect("open temp copy");
    let events = EventBus::new();
    let projects = ProjectService::new(db.clone(), events.clone());
    let decisions = DecisionService::new(db.clone(), events.clone());
    let pitfalls = PitfallService::new(db.clone(), events.clone());
    let harvests = HarvestService::new(db.clone(), events);
    let ai = AiService::new(&tmp_dir, db.clone());
    let resumes = ResumeVariantService::new(db);

    ai.save_config(SaveAiConfigInput {
        base_url,
        model: model.clone(),
        api_key: Some(api_key),
        clear_api_key: false,
        timeout_secs: Some(180),
    })
    .expect("save temp ai config");

    let list = projects
        .list_cards(Default::default())
        .expect("list projects");
    let yuanjian = list
        .iter()
        .find(|p| p.project.name.eq_ignore_ascii_case("yuanjian"))
        .expect("未找到 Yuanjian 项目");

    println!(
        "=== 使用项目: {} | 模型: {model} ===",
        yuanjian.project.name
    );
    let res = resumes
        .generate_variants(
            GenerateResumeVariantsInput {
                project_id: yuanjian.project.id.clone(),
                target_role: "大模型 Agent 基础设施工程师".into(),
                jd_text: AGENT_INFRA_JD.into(),
                style: ResumeStyle::Standard,
                include_local_docs: true,
            },
            &ai,
            &projects,
            &decisions,
            &pitfalls,
            &harvests,
        )
        .expect("generate variants");

    println!(
        "发送上下文: {} 字符 | 读取本地文档: {:?} | 资产计数: {:?}",
        res.context_chars, res.used_docs, res.source_counts
    );
    println!("JD 已匹配关键词: {:?}", res.jd_keywords_matched);
    println!("JD 缺口: {:?}", res.jd_gaps);
    println!("建议补测指标: {:?}", res.missing_metrics);
    for (idx, v) in res.variants.iter().enumerate() {
        println!(
            "\n--- 版本 {}: {} ({}) ---\n写稿理由: {}\n\n{}\n",
            idx + 1,
            v.label,
            v.focus_angle,
            v.rationale,
            v.content_md
        );
        for (bi, b) in v.bullets.iter().enumerate() {
            println!(
                "  [STAR #{} {}]\n    S/T: {}\n    A:   {}\n    R:   {}",
                bi + 1,
                b.title,
                b.situation_task,
                b.action,
                b.result
            );
        }
    }
}
