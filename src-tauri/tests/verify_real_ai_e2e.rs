//! 真实模型（如 GLM Coding Plan）端到端验收测试（默认 `#[ignore]`，仅手动执行）。
//!
//! 从仓库根目录 `.env` 读取 `ATLAS_AI_BASE_URL`、`ATLAS_AI_MODEL`、`ATLAS_AI_API_KEY`，
//! 在隔离临时目录内通过 `AppState::init` 跑完连通性测试及全部阅读馆 AI 业务流程。
//! 严禁打印或持久化任何 API Key；测试结束自动销毁临时目录。
//!
//! 运行命令：
//! `cargo test --manifest-path src-tauri/Cargo.toml --test verify_real_ai_e2e -- --ignored --nocapture`

use std::{
    collections::HashMap,
    fs,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

use atlas_lib::{
    AppState,
    domain::{
        ai::SaveAiConfigInput,
        reading::{ArticleBlockKind, ArticleFilter, ReadingStatus},
        reading_ai::{
            AnalysisMode, ReadingDepth, SaveReadingPreferencesInput, TaskSnapshot, TaskState,
        },
        reading_learning::{CreateReadingNoteInput, ReadingNoteKind, SaveReadingTopicInput},
        reading_research::{
            AskArticleChatInput, ChatMemoryKind, ResearchKind, SaveChatMemoryInput,
        },
    },
    services::article_importer::{ExtractedArticle, html_dom::ExtractedBlock},
};
use sha2::{Digest, Sha256};
use uuid::Uuid;

struct TempDirGuard(PathBuf);

impl Drop for TempDirGuard {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn load_dotenv(path: &Path) -> HashMap<String, String> {
    let mut map = HashMap::new();
    let content = fs::read_to_string(path).expect("读取仓库根目录 .env 失败");
    for raw in content.lines() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if let Some((k, v)) = line.split_once('=') {
            let key = k.trim().to_owned();
            let val = v.trim().trim_matches('"').trim_matches('\'').to_owned();
            map.insert(key, val);
        }
    }
    map
}

fn sha256_file(path: &Path) -> String {
    let bytes = fs::read(path).expect("read file for sha256");
    hex::encode(Sha256::digest(&bytes))
}

fn wait_task(state: &AppState, task_id: &str, timeout_secs: u64) -> TaskSnapshot {
    let deadline = Instant::now() + Duration::from_secs(timeout_secs);
    loop {
        let list = state.reading_ai.list_tasks();
        if let Some(snap) = list.into_iter().find(|t| t.id == task_id)
            && snap.state.is_finished()
        {
            return snap;
        }
        if Instant::now() >= deadline {
            panic!("任务 {task_id} 在 {timeout_secs}s 内未结束");
        }
        std::thread::sleep(Duration::from_millis(250));
    }
}

fn record_outcome(
    results: &mut Vec<(&'static str, bool, u128, String)>,
    name: &'static str,
    started: Instant,
    res: Result<String, String>,
) {
    let ms = started.elapsed().as_millis();
    match res {
        Ok(detail) => {
            println!("[PASS] {name} ({ms} ms) — {detail}");
            results.push((name, true, ms, detail));
        }
        Err(err) => {
            println!("[FAIL] {name} ({ms} ms) — {err}");
            results.push((name, false, ms, err));
        }
    }
}

fn run_task_case(
    state: &AppState,
    spawn_res: atlas_lib::domain::error::AppResult<TaskSnapshot>,
    timeout_secs: u64,
) -> Result<TaskSnapshot, String> {
    let snap = spawn_res.map_err(|e| format!("提交任务失败: {e}"))?;
    let done = wait_task(state, &snap.id, timeout_secs);
    if done.state == TaskState::Completed {
        Ok(done)
    } else {
        Err(format!(
            "终态 {:?} — {}",
            done.state,
            done.error.unwrap_or(done.message)
        ))
    }
}

#[test]
#[ignore = "真实外部模型端到端验收，仅在本地配置 .env 后手动运行"]
fn verify_all_reading_ai_flows_with_real_model() {
    let repo_root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("repo root");
    let env_map = load_dotenv(&repo_root.join(".env"));
    let base_url = env_map
        .get("ATLAS_AI_BASE_URL")
        .cloned()
        .expect("缺少 ATLAS_AI_BASE_URL");
    let model = env_map
        .get("ATLAS_AI_MODEL")
        .cloned()
        .expect("缺少 ATLAS_AI_MODEL");
    let api_key = env_map
        .get("ATLAS_AI_API_KEY")
        .cloned()
        .expect("缺少 ATLAS_AI_API_KEY");
    assert!(
        !api_key.is_empty() && api_key != "your_coding_plan_api_key_here",
        "ATLAS_AI_API_KEY 未填写"
    );

    println!("=== 真实模型端到端验收 ===");
    println!("ENDPOINT: {base_url}");
    println!("MODEL:    {model}");
    println!("API_KEY:  [已从 .env 读取，长度 {}，不打印]", api_key.len());

    let tmp_dir = std::env::temp_dir().join(format!("atlas-real-ai-e2e-{}", Uuid::now_v7()));
    fs::create_dir_all(&tmp_dir).expect("create temp dir");
    let _guard = TempDirGuard(tmp_dir.clone());

    let state = AppState::init(&tmp_dir).expect("AppState::init");
    state
        .ai
        .save_config(SaveAiConfigInput {
            base_url,
            model,
            api_key: Some(api_key),
            clear_api_key: false,
            timeout_secs: Some(180),
        })
        .expect("save temp ai config");

    state
        .reading_ai
        .save_preferences(SaveReadingPreferencesInput {
            project: "Atlas 本地优先知识与阅读工具".into(),
            goal: "验证 SQLite WAL 并发安全、FTS5 检索性能与 AI 阅读分析质量".into(),
            focus: "关注工程取舍、数据一致性、并发边界与实测结论".into(),
            knowledge: "熟悉 Rust、TypeScript 与 SQLite 基础".into(),
            display_name: "验收测试者".into(),
            background: "桌面与全栈工程师".into(),
            interests: vec!["SQLite".into(), "Rust".into(), "AI Agent".into()],
            depth: ReadingDepth::Practical,
            max_import_concurrency: Some(2),
            max_analysis_concurrency: Some(2),
            request_timeout_secs: Some(180),
            max_article_chars: Some(80_000),
            max_images: Some(20),
            max_chat_input_chars: Some(24_000),
            max_chat_output_tokens: Some(16_384),
        })
        .expect("save preferences");

    let mut results: Vec<(&'static str, bool, u128, String)> = Vec::new();

    // 0. 连通性测试
    let t0 = Instant::now();
    record_outcome(
        &mut results,
        "0. 连通性测试 (test_connection)",
        t0,
        state
            .ai
            .test_connection()
            .map(|r| format!("{}ms 回复={:?}", r.latency_ms, r.reply_preview))
            .map_err(|e| e.to_string()),
    );

    // 准备隔离样本：优先导入真实 insightlens.db 副本（验证图文 + 历史资料共存）
    let real_src = Path::new(r"D:\desktop\jobs\projects\InsightLens\data\insightlens.db");
    let mut img_article_id: Option<String> = None;
    let mut other_article_id: Option<String> = None;
    if real_src.is_file() {
        let src_copy = tmp_dir.join("insightlens-copy.db");
        fs::copy(real_src, &src_copy).expect("copy real db");
        let before = sha256_file(&src_copy);
        let imp = state
            .insightlens_import
            .import(&src_copy, false)
            .expect("import copy");
        assert_eq!(sha256_file(&src_copy), before, "源库副本 SHA-256 必须不变");
        let arts = state
            .reading
            .list_articles(ArticleFilter::default())
            .expect("list articles");
        println!(
            "已从真实历史库副本导入 {} 篇文章、转化 {} 张图片（失败 {} 条）",
            arts.len(),
            imp.converted_images,
            imp.failures.len()
        );
        img_article_id = arts
            .iter()
            .filter(|a| a.image_count > 0 && a.image_count <= 4)
            .min_by_key(|a| a.image_count)
            .or_else(|| arts.iter().find(|a| a.image_count > 0))
            .map(|a| a.id.clone());
        other_article_id = arts
            .iter()
            .find(|a| Some(a.id.as_str()) != img_article_id.as_deref())
            .map(|a| a.id.clone());
    }

    // 构造两篇精炼技术文章，保证文字卡、深入分析、分类、助手、研究、比较、专题与新颖度测试稳定快速
    let art1 = state
        .reading
        .store_extracted(ExtractedArticle {
            title: "SQLite WAL 模式与并发读写实践".into(),
            author: "Atlas 测试样本".into(),
            source_url: "https://example.com/sqlite-wal-e2e".into(),
            source_domain: "example.com".into(),
            published_at: "2026-12-20".into(),
            content_hash: "e2e-wal-h1".into(),
            markdown: concat!(
                "SQLite 默认使用回滚日志模式，写事务会阻塞全部读者。\n\n",
                "开启 PRAGMA journal_mode = WAL 后，新写入先追加到独立的 -wal 文件，读者可以继续读取一致的历史快照，实现读写并发。\n\n",
                "需要注意：WAL 模式下仍只允许同一时刻一个写者，建议配合 busy_timeout = 5000ms 和 synchronous = NORMAL 平衡安全性与吞吐。\n\n",
                "备份与恢复方面，严禁在数据库运行期间直接用文件拷贝覆盖主库，否则可能留下过期 -wal/-shm 导致数据损坏。应使用 SQLite Online Backup API 生成一致性快照，恢复前排空连接池并清理残留日志。"
            ).into(),
            blocks: vec![
                ExtractedBlock { block_id: "block_0001".into(), seq: 1, kind: ArticleBlockKind::Paragraph, text: "SQLite 默认使用回滚日志模式，写事务会阻塞全部读者。".into() },
                ExtractedBlock { block_id: "block_0002".into(), seq: 2, kind: ArticleBlockKind::Paragraph, text: "开启 PRAGMA journal_mode = WAL 后，新写入先追加到独立的 -wal 文件，读者可以继续读取一致的历史快照，实现读写并发。".into() },
                ExtractedBlock { block_id: "block_0003".into(), seq: 3, kind: ArticleBlockKind::Paragraph, text: "需要注意：WAL 模式下仍只允许同一时刻一个写者，建议配合 busy_timeout = 5000ms 和 synchronous = NORMAL 平衡安全性与吞吐。".into() },
                ExtractedBlock { block_id: "block_0004".into(), seq: 4, kind: ArticleBlockKind::Paragraph, text: "备份与恢复方面，严禁在数据库运行期间直接用文件拷贝覆盖主库，否则可能留下过期 -wal/-shm 导致数据损坏。应使用 SQLite Online Backup API 生成一致性快照，恢复前排空连接池并清理残留日志。".into() },
            ],
            images: Vec::new(),
            skipped_images: 0,
            warnings: Vec::new(),
        })
        .expect("store art1")
        .article;
    let a1_id = art1.article.id.clone();
    let a1_hash = art1.article.content_hash.clone();

    let art2 = state
        .reading
        .store_extracted(ExtractedArticle {
            title: "SQLite FTS5 外接内容表与短词索引优化".into(),
            author: "Atlas 测试样本".into(),
            source_url: "https://example.com/sqlite-fts5-e2e".into(),
            source_domain: "example.com".into(),
            published_at: "2026-12-22".into(),
            content_hash: "e2e-fts-h1".into(),
            markdown: concat!(
                "FTS5 的 trigram 分词器原生支持大于等于 3 个字符的子串检索，但对 1 到 2 字的中文短词（如“锁”）无法直接命中倒排索引。\n\n",
                "如果把 entity_id 存为 FTS5 的 UNINDEXED 列，按实体删除旧索引时 SQLite 只能执行全表扫描，两万条文档下耗时从亚毫秒恶化到数十毫秒。\n\n",
                "优化方案是将正文收口到带唯一索引的普通表 search_docs，并让 FTS5 使用 content='search_docs' 外接内容表；对于短词，额外维护无内容索引表 search_grams 存储空格交错编码，使短词也走倒排索引。\n\n",
                "在两万两千条测试数据上，批量重建索引时先临时摘除触发器、批量插入再执行 rebuild，可将耗时从数分钟压降到约 10 秒。"
            ).into(),
            blocks: vec![
                ExtractedBlock { block_id: "block_0001".into(), seq: 1, kind: ArticleBlockKind::Paragraph, text: "FTS5 的 trigram 分词器原生支持大于等于 3 个字符的子串检索，但对 1 到 2 字的中文短词（如“锁”）无法直接命中倒排索引。".into() },
                ExtractedBlock { block_id: "block_0002".into(), seq: 2, kind: ArticleBlockKind::Paragraph, text: "如果把 entity_id 存为 FTS5 的 UNINDEXED 列，按实体删除旧索引时 SQLite 只能执行全表扫描，两万条文档下耗时从亚毫秒恶化到数十毫秒。".into() },
                ExtractedBlock { block_id: "block_0003".into(), seq: 3, kind: ArticleBlockKind::Paragraph, text: "优化方案是将正文收口到带唯一索引的普通表 search_docs，并让 FTS5 使用 content='search_docs' 外接内容表；对于短词，额外维护无内容索引表 search_grams 存储空格交错编码，使短词也走倒排索引。".into() },
                ExtractedBlock { block_id: "block_0004".into(), seq: 4, kind: ArticleBlockKind::Paragraph, text: "在两万两千条测试数据上，批量重建索引时先临时摘除触发器、批量插入再执行 rebuild，可将耗时从数分钟压降到约 10 秒。".into() },
            ],
            images: Vec::new(),
            skipped_images: 0,
            warnings: Vec::new(),
        })
        .expect("store art2")
        .article;
    let a2_id = art2.article.id.clone();

    // 1. 文字阅读卡
    let t = Instant::now();
    record_outcome(
        &mut results,
        "1. 文字阅读卡 (Card, 无图)",
        t,
        run_task_case(
            &state,
            state
                .reading_ai
                .start_analysis(a1_id.clone(), AnalysisMode::Card, false),
            180,
        )
        .and_then(|_| {
            let list = state
                .reading_ai
                .list_analyses(&a1_id)
                .map_err(|e| e.to_string())?;
            let latest = list.first().ok_or("未查到保存的阅读卡")?;
            Ok(format!(
                "verdict={:?} evidence={} md_len={}",
                latest.reading_verdict,
                latest.evidence.len(),
                latest.markdown.chars().count()
            ))
        }),
    );

    // 2. 图文阅读卡（使用真实历史带图文章）
    if let Some(ref img_aid) = img_article_id {
        let t = Instant::now();
        record_outcome(
            &mut results,
            "2. 图文阅读卡 (Card, 含真实图片)",
            t,
            run_task_case(
                &state,
                state
                    .reading_ai
                    .start_analysis(img_aid.clone(), AnalysisMode::Card, true),
                180,
            )
            .and_then(|_| {
                let list = state
                    .reading_ai
                    .list_analyses(img_aid)
                    .map_err(|e| e.to_string())?;
                let latest = list.first().ok_or("未查到图文阅读卡")?;
                Ok(format!(
                    "verdict={:?} images_analyzed={} evidence={} md_len={}",
                    latest.reading_verdict,
                    latest.image_count,
                    latest.evidence.len(),
                    latest.markdown.chars().count()
                ))
            }),
        );
    } else {
        println!("[SKIP] 2. 图文阅读卡 — 未找到带图样本文章");
    }

    // 3. 深入分析
    let t = Instant::now();
    record_outcome(
        &mut results,
        "3. 深入分析 (Deep)",
        t,
        run_task_case(
            &state,
            state
                .reading_ai
                .start_analysis(a1_id.clone(), AnalysisMode::Deep, false),
            240,
        )
        .and_then(|_| {
            let list = state
                .reading_ai
                .list_analyses(&a1_id)
                .map_err(|e| e.to_string())?;
            let deep = list
                .iter()
                .find(|a| a.mode == AnalysisMode::Deep)
                .ok_or("未查到深入分析")?;
            Ok(format!(
                "verdict={:?} evidence={} md_len={}",
                deep.reading_verdict,
                deep.evidence.len(),
                deep.markdown.chars().count()
            ))
        }),
    );

    // 4. 自动分类
    let t = Instant::now();
    record_outcome(
        &mut results,
        "4. 自动分类",
        t,
        run_task_case(
            &state,
            state.reading_ai.start_classification(a1_id.clone()),
            180,
        )
        .and_then(|_| {
            let cls = state
                .reading_ai
                .get_article_classification(&a1_id)
                .map_err(|e| e.to_string())?
                .ok_or("未查到分类结果")?;
            Ok(format!("category={} tags={:?}", cls.category, cls.tags))
        }),
    );

    // 5. 阅读助手第 1 轮提问 + 转存阅读笔记
    let mut turn1_id: Option<String> = None;
    let t = Instant::now();
    record_outcome(
        &mut results,
        "5. 阅读助手首轮提问 + 转存笔记",
        t,
        run_task_case(
            &state,
            state
                .reading_research
                .start_article_chat(AskArticleChatInput {
                    article_id: a1_id.clone(),
                    content_hash: a1_hash.clone(),
                    question: "WAL 模式下备份与恢复为什么严禁直接覆盖主库？需要配合什么步骤？"
                        .into(),
                    selection_block_id: Some("block_0004".into()),
                    selection_quote: Some("严禁在数据库运行期间直接用文件拷贝覆盖主库".into()),
                    analysis_id: None,
                }),
            180,
        )
        .and_then(|_| {
            let turns = state
                .reading_research
                .list_chat_turns(&a1_id)
                .map_err(|e| e.to_string())?;
            let last = turns.last().ok_or("未查到问答记录")?;
            turn1_id = Some(last.id.clone());
            let note = state
                .reading_learning
                .create_reading_note(CreateReadingNoteInput {
                    title: "WAL 安全备份要点".into(),
                    content_md: last.markdown.clone(),
                    note_kind: ReadingNoteKind::Note,
                    tags: vec!["SQLite".into()],
                    source_article_id: Some(a1_id.clone()),
                    source_block_id: None,
                    source_excerpt: None,
                    source_turn_id: Some(last.id.clone()),
                })
                .map_err(|e| format!("转存笔记失败: {e}"))?;
            Ok(format!(
                "refs={} note_id={} md_len={}",
                last.references.len(),
                note.id,
                last.markdown.chars().count()
            ))
        }),
    );

    // 6. 记忆纠正 + 连续追问
    if let Some(tid) = turn1_id {
        let t = Instant::now();
        record_outcome(
            &mut results,
            "6. 纠正记忆 + 第 2 轮连续追问",
            t,
            state
                .reading_research
                .save_chat_memory(SaveChatMemoryInput {
                    article_id: a1_id.clone(),
                    content_hash: a1_hash.clone(),
                    source_turn_id: tid.clone(),
                    kind: ChatMemoryKind::Correction,
                    content: "请注意：WAL 模式仍只允许单写者，不要写成支持多写者并发写。".into(),
                })
                .map_err(|e| e.to_string())
                .and_then(|mem| {
                    run_task_case(
                        &state,
                        state.reading_research.start_article_chat(AskArticleChatInput {
                            article_id: a1_id.clone(),
                            content_hash: a1_hash.clone(),
                            question: "结合前面的讨论，WAL 能否解决多写者并发写入问题？".into(),
                            selection_block_id: None,
                            selection_quote: None,
                            analysis_id: None,
                        }),
                        180,
                    )?;
                    let turns = state
                        .reading_research
                        .list_chat_turns(&a1_id)
                        .map_err(|e| e.to_string())?;
                    let last = turns.last().ok_or("未查到第 2 轮问答")?;
                    let used_mem = last.context_usage.memory_ids.contains(&mem.id);
                    // reading_research_service::build_chat_context_payload 在存在 correction 时保留问题与纠正内容、清空旧 answer 正文
                    let turn1_in_recalled = last.context_usage.recalled_turn_ids.contains(&tid);
                    Ok(format!(
                        "refs={} used_correction_memory={used_mem} turn1_in_recalled={turn1_in_recalled} (answer omitted when corrected)",
                        last.references.len()
                    ))
                }),
        );
    } else {
        println!("[SKIP] 6. 纠正记忆 + 连续追问 — 首轮问答未成功");
    }

    // 7. 全馆研究
    let t = Instant::now();
    record_outcome(
        &mut results,
        "7. 全馆研究",
        t,
        run_task_case(
            &state,
            state.reading_research.start_research(
                "SQLite 在 WAL 并发与 FTS5 索引方面有哪些工程注意事项？".into(),
                Vec::new(),
            ),
            240,
        )
        .and_then(|_| {
            let list = state
                .reading_research
                .list_research_reports()
                .map_err(|e| e.to_string())?;
            let first = list.first().ok_or("未查到研究报告")?;
            let detail = state
                .reading_research
                .get_research_report(&first.id)
                .map_err(|e| e.to_string())?;
            Ok(format!(
                "matches={} sources={} refs={} md_len={}",
                detail.total_matches,
                detail.source_count,
                detail.references.len(),
                detail.markdown.chars().count()
            ))
        }),
    );

    // 8. 多篇文章比较
    let t = Instant::now();
    record_outcome(
        &mut results,
        "8. 多篇文章比较 (2 篇)",
        t,
        run_task_case(
            &state,
            state.reading_research.start_research(
                "比较这两篇文章分别解决了 SQLite 的哪类瓶颈以及各自的工程代价。".into(),
                vec![a1_id.clone(), a2_id.clone()],
            ),
            240,
        )
        .and_then(|_| {
            let list = state
                .reading_research
                .list_research_reports()
                .map_err(|e| e.to_string())?;
            let cmp = list
                .iter()
                .find(|r| r.kind == ResearchKind::Compare)
                .ok_or("未查到比较报告")?;
            let detail = state
                .reading_research
                .get_research_report(&cmp.id)
                .map_err(|e| e.to_string())?;
            Ok(format!(
                "sources={} refs={} md_len={}",
                detail.source_count,
                detail.references.len(),
                detail.markdown.chars().count()
            ))
        }),
    );

    // 9. 专题问答 + 10. 新增阅读价值
    state
        .reading
        .set_reading_status(&a1_id, ReadingStatus::Read)
        .expect("mark a1 read");
    let topic = state
        .reading_learning
        .save_topic(SaveReadingTopicInput {
            id: None,
            title: "SQLite 本地优先工程实践".into(),
            goal: "梳理 SQLite WAL 与 FTS5 的关键约束和优化手段".into(),
            description: "端到端验收专题".into(),
            archived: Some(false),
            article_ids: Some(vec![a1_id.clone(), a2_id.clone()]),
        })
        .expect("save topic");
    let topic_id = topic.topic.id.clone();

    let t = Instant::now();
    record_outcome(
        &mut results,
        "9. 专题问答",
        t,
        run_task_case(
            &state,
            state.reading_learning.start_topic_qa(
                topic_id.clone(),
                "综合专题内文章，如何同时保证 SQLite 并发安全与检索效率？".into(),
            ),
            240,
        )
        .and_then(|_| {
            let reps = state
                .reading_learning
                .list_topic_reports(&topic_id)
                .map_err(|e| e.to_string())?;
            let qa = reps.first().ok_or("未查到专题问答报告")?;
            Ok(format!(
                "snap_rev={} refs={} md_len={}",
                qa.snapshot_revision,
                qa.references.len(),
                qa.markdown.chars().count()
            ))
        }),
    );

    let t = Instant::now();
    record_outcome(
        &mut results,
        "10. 新增阅读价值判断",
        t,
        run_task_case(
            &state,
            state
                .reading_learning
                .start_article_novelty(topic_id.clone(), a2_id.clone()),
            240,
        )
        .and_then(|_| {
            let reps = state
                .reading_learning
                .list_topic_reports(&topic_id)
                .map_err(|e| e.to_string())?;
            let nov = reps
                .iter()
                .find(|r| r.article_id == a2_id)
                .ok_or("未查到新增价值报告")?;
            Ok(format!(
                "findings={} priors={} md_len={}",
                nov.findings.len(),
                nov.prior_articles.len(),
                nov.markdown.chars().count()
            ))
        }),
    );

    // 11. 个人画像建议
    let _ = other_article_id;
    let t = Instant::now();
    record_outcome(
        &mut results,
        "11. 个人画像建议",
        t,
        run_task_case(
            &state,
            state.reading_learning.start_reader_profile_insight(),
            240,
        )
        .and_then(|_| {
            let insights = state
                .reading_learning
                .list_reader_insights()
                .map_err(|e| e.to_string())?;
            let latest = insights.first().ok_or("未查到画像建议")?;
            Ok(format!(
                "interests={} md_len={}",
                latest.interests.len(),
                latest.markdown.chars().count()
            ))
        }),
    );

    let passed = results.iter().filter(|(_, ok, _, _)| *ok).count();
    let failed: Vec<_> = results.iter().filter(|(_, ok, _, _)| !*ok).collect();
    println!(
        "\n=== 汇总：{passed}/{} 通过，{} 失败 ===",
        results.len(),
        failed.len()
    );
    assert!(
        failed.is_empty(),
        "存在未通过的真实模型验收项: {:?}",
        failed
            .iter()
            .map(|(n, _, _, e)| (*n, e))
            .collect::<Vec<_>>()
    );
}
