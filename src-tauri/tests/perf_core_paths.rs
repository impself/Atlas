//! 核心路径性能实测（默认忽略，不进入常规 `cargo test`）：
//!
//! ```bash
//! cd src-tauri && cargo test --release --test perf_core_paths -- --ignored --nocapture
//! ```
//!
//! 覆盖：全局搜索（长词 FTS / 短词 LIKE / 混合）、编辑自动保存写入（`update_note`）、
//! 单条读取、列表加载、踩坑更新与全量索引重建，并打印关键 SQL 的执行计划。
//! 数据规模由环境变量 `ATLAS_PERF_SIZES` 控制（逗号分隔，默认 `1000,5000,20000`），
//! 用来观察各路径随规模的伸缩趋势。

use std::{path::PathBuf, time::Instant};

use atlas_lib::{
    db::DbHandle,
    domain::{
        error::AppError,
        event::EventBus,
        kb::{KbNoteFilter, UpdateKbNoteInput},
        pitfall::{PitfallFilter, UpdatePitfallInput},
    },
    services::{
        kb_service::KbService, pitfall_service::PitfallService, search_service::SearchService,
    },
};
use rusqlite::{Connection, ToSql, params, types::ValueRef};

const FOLDER_COUNT: usize = 20;
/// 专题段落的关键词：每篇笔记按序号命中其中一个，约占全集 5%，用于模拟“中等命中面”的查询。
const SPECIAL_BIGRAMS: [&str; 20] = [
    "队列",
    "缓存",
    "事务",
    "索引",
    "序列化",
    "鉴权",
    "限流",
    "熔断",
    "灰度",
    "编排",
    "调度",
    "迁移",
    "压缩",
    "加密",
    "哈希",
    "分片",
    "副本",
    "选举",
    "共识",
    "路由",
];
/// 与上面一一对应的生僻单字，用于模拟“单字短词”查询。
const SPECIAL_CHARS: [&str; 20] = [
    "酶", "鲸", "魅", "隧", "砚", "鳄", "麟", "霄", "藕", "檀", "戮", "曦", "霾", "糯", "稷", "窖",
    "缰", "凛", "隅", "麓",
];
const PARAGRAPHS: [&str; 8] = [
    "## 背景\n这个模块负责把本地 SQLite 的写入与全文索引保持同步，任何实体写操作都必须在同一个事务里完成索引更新，否则会出现业务数据已改而搜索还是旧内容的漂移。",
    "## Rust 所有权\nRust 把所有权与借用检查放在编译期：要么多个只读引用，要么唯一可变引用。`&T` / `&mut T` 可以理解为编译期零开销的读写锁，消除了数据竞争这一整类运行时 Bug。",
    "## 锁竞争\n标准库的 `Mutex` 在高并发下会出现锁等待与优先级反转，改用读写锁或分片锁后，比较读写延迟并记录复现条件，锁的持有时间要尽量短。",
    "## Go 内存\nGo 的内存分配器按对象大小分级，逃逸分析决定了变量落在栈还是堆；`sync.Pool` 可以降低高并发下的分配压力，但要注意内存泄漏与 GC 抖动。",
    "## PostgreSQL\nPostgreSQL 的 MVCC 让读写互不阻塞，`pg` 的 WAL 先写日志再择机合并回主文件；连接池的上限要结合 `max_connections` 与业务峰值来定，vacuum 不能被长期阻塞。",
    "## Tauri IPC\nTauri v2 的 Command 通过 tauri-specta 导出强类型绑定，前端不手写 DTO；`convertFileSrc` 把相对路径图片转成可展示的 URL，数据库只存 `assets/<hash>.png`。",
    "## 排查记录\n现象是偶发的 `database is locked`，根因是另一条连接持有了写事务且 busy_timeout 太短；解决后补充了回归测试与验证步骤，并在面试重点里标记了这个问题。",
    "## 小结\n本地优先的个人知识库需要关注三件事：数据不丢（自动保存与热备）、搜索要快（Token 级混合检索）、迁移要稳（迁移前强备与安全恢复）。",
];

/// 与 `search_service::ranked_search_query` 的 ORDER BY 尾部保持一致；
/// `limit` 为字面量，供 EXPLAIN QUERY PLAN 使用（EXPLAIN 需要完整可执行的语句）。
fn order_tail(limit: u32) -> String {
    format!(
        "CASE s.entity_type
            WHEN 'project' THEN p.updated_at
            WHEN 'pitfall' THEN (SELECT updated_at FROM pitfalls WHERE id = s.entity_id)
            WHEN 'decision' THEN (SELECT updated_at FROM decisions WHERE id = s.entity_id)
            WHEN 'harvest' THEN (SELECT updated_at FROM harvests WHERE id = s.entity_id)
            WHEN 'skill' THEN (SELECT updated_at FROM skills WHERE id = s.entity_id)
            WHEN 'interview_question' THEN (SELECT updated_at FROM interview_questions WHERE id = s.entity_id)
            WHEN 'note' THEN (SELECT updated_at FROM kb_notes WHERE id = s.entity_id)
            WHEN 'prompt' THEN (SELECT updated_at FROM prompts WHERE id = s.entity_id)
        END DESC, s.title, s.entity_id LIMIT {limit}"
    )
}

/// 生成一条约 2.6 KB 的中英混排 Markdown 正文（内容随序号变化）：
/// 6 段通用内容（几乎每篇都有）+ 1 段专题内容（约 5% 的笔记共享同一专题）。
fn note_body(i: usize) -> String {
    let mut out = String::with_capacity(2700);
    for offset in 0..6 {
        out.push_str(PARAGRAPHS[(i + offset) % PARAGRAPHS.len()]);
        out.push_str("\n\n");
    }
    let special = i % SPECIAL_BIGRAMS.len();
    out.push_str(&format!(
        "## 专题{}\n本篇专门讨论 {} 相关问题，其中会出现生僻字 {} 用于验证短词检索，以及 Kubernetes Ingress 网关的配置细节。\n\n",
        special, SPECIAL_BIGRAMS[special], SPECIAL_CHARS[special]
    ));
    if i.is_multiple_of(4_000) {
        out.push_str("本篇是独角兽项目的内部记录，包含极罕见的关键词。\n\n");
    }
    out.push_str(&format!("记录编号 {i}，用于性能基线的填充内容。\n"));
    out
}

fn note_title(i: usize) -> String {
    let topic = PARAGRAPHS[i % PARAGRAPHS.len()]
        .lines()
        .next()
        .unwrap_or("")
        .trim_start_matches("# ")
        .to_owned();
    format!("笔记 {i:06} {topic}")
}

fn fresh_dir(tag: &str) -> PathBuf {
    use std::time::{SystemTime, UNIX_EPOCH};
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("system clock")
        .as_nanos();
    let dir = std::env::temp_dir().join(format!("atlas-perf-{tag}-{}-{nanos}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

struct Sample {
    p50: f64,
    min: f64,
    max: f64,
}

/// 逐次执行 `f` 并计时（忽略返回值），返回毫秒级的 p50 / min / max。
fn time_it<R>(iters: usize, mut f: impl FnMut(usize) -> R) -> Sample {
    let mut ms = Vec::with_capacity(iters);
    for i in 0..iters {
        let start = Instant::now();
        let _ = f(i);
        ms.push(start.elapsed().as_secs_f64() * 1000.0);
    }
    ms.sort_by(f64::total_cmp);
    Sample {
        p50: ms[ms.len() / 2],
        min: ms[0],
        max: ms[ms.len() - 1],
    }
}

fn report(label: &str, sample: Sample) {
    println!(
        "  {label:<50} p50={:9.3} ms   min={:9.3}   max={:9.3}",
        sample.p50, sample.min, sample.max
    );
}

fn explain(conn: &Connection, label: &str, sql: &str) {
    println!("  EXPLAIN QUERY PLAN · {label}");
    let mut stmt = conn
        .prepare(&format!("EXPLAIN QUERY PLAN {sql}"))
        .expect("prepare explain");
    let rows = stmt
        .query_map([], |row| row.get::<_, String>(3))
        .expect("run explain");
    for row in rows {
        println!("      {}", row.expect("plan row"));
    }
}

/// 单条语句在独立事务内计时后回滚：数据保持不变，重复 `iters` 次取平均。
fn stmt_avg_ms(db: &DbHandle, sql: &str, params: &[&dyn ToSql], iters: usize) -> f64 {
    let mut total = 0.0;
    for _ in 0..iters {
        let ms = db
            .with_conn(|conn| {
                let tx = conn.transaction()?;
                let start = Instant::now();
                tx.execute(sql, params)?;
                let elapsed = start.elapsed().as_secs_f64() * 1000.0;
                tx.rollback()?;
                Ok::<f64, AppError>(elapsed)
            })
            .expect("statement must succeed");
        total += ms;
    }
    total / iters as f64
}

/// 查询计时：遍历全部结果行并把每一列都读成文本（强制真正取出正文），返回（平均毫秒, 行数）。
fn query_avg_ms(db: &DbHandle, sql: &str, params: &[&dyn ToSql], iters: usize) -> (f64, usize) {
    let mut total = 0.0;
    let mut rows = 0;
    for _ in 0..iters {
        let (ms, count) = db
            .with_conn(|conn| {
                let start = Instant::now();
                let mut stmt = conn.prepare(sql)?;
                let ncols = stmt.column_count();
                let mut count = 0usize;
                let mut rows = stmt.query(params)?;
                while let Some(row) = rows.next()? {
                    for col in 0..ncols {
                        // 强制把每一列真正读出来（尤其是 body），避免 SQLite 惰性求值让计时失真
                        let _text = match row.get_ref(col)? {
                            ValueRef::Text(bytes) => String::from_utf8_lossy(bytes).into_owned(),
                            ValueRef::Null => String::new(),
                            other => format!("{other:?}"),
                        };
                    }
                    count += 1;
                }
                Ok::<(f64, usize), AppError>((start.elapsed().as_secs_f64() * 1000.0, count))
            })
            .expect("query must succeed");
        total += ms;
        rows = count;
    }
    (total / iters as f64, rows)
}

fn as_sample(avg: f64) -> Sample {
    Sample {
        p50: avg,
        min: avg,
        max: avg,
    }
}

/// 批量写入 N 条笔记与 N/10 条踩坑，并同步写入 `search_fts`（等价于 `index_note_in_tx` 的产物）。
fn seed(db: &DbHandle, notes: usize, ids: &mut Vec<String>) {
    db.with_conn(|conn| {
        let tx = conn.transaction()?;
        for f in 0..FOLDER_COUNT {
            tx.execute(
                "INSERT INTO kb_folders (id, parent_id, name, sort_order, created_at, updated_at)
                 VALUES (?1, NULL, ?2, ?3, '2026-01-01T00:00:00.000Z', '2026-01-01T00:00:00.000Z')",
                params![format!("folder-{f:03}"), format!("目录 {f:03}"), f as i32],
            )?;
        }
        tx.execute(
            "INSERT INTO projects (id, name, updated_at)
             VALUES ('project-1', 'Atlas', '2026-12-01T00:00:00.000Z')",
            [],
        )?;
        let mut note_stmt = tx.prepare(
            "INSERT INTO kb_notes (id, folder_id, title, content_md, is_favorite, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, 0, ?5, ?5)",
        )?;
        let mut pitfall_stmt = tx.prepare(
            "INSERT INTO pitfalls (id, project_id, title, symptom_md, root_cause_md, solution_md, updated_at)
             VALUES (?1, 'project-1', ?2, ?3, ?4, ?5, '2026-12-20T10:00:00.000Z')",
        )?;
        for i in 0..notes {
            let id = format!("note-{i:08}");
            let stamp = format!("2026-{:02}-{:02}T00:00:00.000Z", 1 + i % 12, 1 + i % 28);
            note_stmt.execute(params![
                id,
                format!("folder-{:03}", i % FOLDER_COUNT),
                note_title(i),
                note_body(i),
                stamp
            ])?;
            ids.push(id);
            if i % 10 == 0 {
                pitfall_stmt.execute(params![
                    format!("pitfall-{i:08}"),
                    format!("踩坑 {i:08} {}", note_title(i + 3)),
                    note_body(i + 1),
                    note_body(i + 2),
                    note_body(i + 4),
                ])?;
            }
        }
        drop(note_stmt);
        drop(pitfall_stmt);
        tx.execute(
            "INSERT INTO search_fts (entity_type, entity_id, project_id, title, body)
             SELECT 'note', id, NULL, title, content_md FROM kb_notes",
            [],
        )?;
        tx.execute(
            "INSERT INTO search_fts (entity_type, entity_id, project_id, title, body)
             SELECT 'pitfall', id, project_id, title,
                    symptom_md || char(10) || root_cause_md || char(10) || solution_md
             FROM pitfalls",
            [],
        )?;
        tx.commit()?;
        Ok::<_, AppError>(())
    })
    .expect("seed");
}

fn file_mb(path: &std::path::Path) -> f64 {
    std::fs::metadata(path)
        .map(|meta| meta.len() as f64 / 1024.0 / 1024.0)
        .unwrap_or(0.0)
}

#[test]
#[ignore = "性能基线实测，仅在需要时手动运行"]
fn measure_core_paths() {
    let sizes: Vec<usize> = std::env::var("ATLAS_PERF_SIZES")
        .ok()
        .and_then(|raw| {
            raw.split(',')
                .map(|part| part.trim().parse::<usize>().ok())
                .collect()
        })
        .unwrap_or_else(|| vec![1_000, 5_000, 20_000]);

    for &n in &sizes {
        let dir = fresh_dir(&format!("n{n}"));
        println!(
            "\n==================== N = {n} notes (+{} pitfalls) ====================",
            n / 10
        );
        let seed_start = Instant::now();
        let db = DbHandle::open(&dir).expect("open");
        let mut ids = Vec::with_capacity(n);
        seed(&db, n, &mut ids);
        println!(
            "  seed 耗时 {:.1} s；atlas.db={:.1} MB",
            seed_start.elapsed().as_secs_f64(),
            file_mb(&dir.join("atlas.db"))
        );

        let events = EventBus::new();
        let kb = KbService::new(db.clone(), events.clone());
        let pitfalls = PitfallService::new(db.clone(), events.clone());
        let search = SearchService::new(db.clone());
        let pick = |i: usize| ids[(i * 7919 + 17) % ids.len()].clone();

        println!("  [读路径]");
        report(
            "get_note（单条读取）",
            time_it(30, |i| kb.get_note(&pick(i)).expect("get")),
        );
        report(
            "list_notes（默认排序，全量）",
            time_it(5, |_| kb.list_notes(KbNoteFilter::default()).expect("list")),
        );
        report(
            "list_pitfalls（默认）",
            time_it(5, |_| {
                pitfalls.list(PitfallFilter::default()).expect("list")
            }),
        );

        println!("  [全局搜索 SearchService::search]");
        for (label, query) in [
            ("宽命中·长词 FTS：Rust", "Rust"),
            ("宽命中·短词 LIKE：锁", "锁"),
            ("宽命中·长短混合：Rust 锁", "Rust 锁"),
            ("中命中(5%)·长词 FTS：Kubernetes", "Kubernetes"),
            ("中命中(5%)·短词 LIKE：缓存", "缓存"),
            ("中命中(5%)·短词 LIKE：酶", "酶"),
            ("中命中(5%)·双短词 LIKE：限流 鉴权", "限流 鉴权"),
            ("中命中·长短混合：Kubernetes 缓存", "Kubernetes 缓存"),
            ("窄命中·长词 FTS：独角兽", "独角兽"),
            ("无命中：zzqqxx", "zzqqxx"),
        ] {
            let hits = search.search(query, None).expect("search").len();
            let sample = time_it(10, |_| search.search(query, None).expect("search"));
            report(&format!("{label}  → {hits} 条命中"), sample);
        }

        println!("  [写路径]");
        report(
            "update_note 改正文（自动保存主路径）",
            time_it(20, |i| {
                kb.update_note(
                    &pick(i),
                    UpdateKbNoteInput {
                        content_md: Some(note_body(i + 100)),
                        ..Default::default()
                    },
                )
                .expect("update")
            }),
        );
        report(
            "update_note 仅切收藏（不改正文）",
            time_it(20, |i| {
                kb.update_note(
                    &pick(i),
                    UpdateKbNoteInput {
                        is_favorite: Some(i % 2 == 0),
                        ..Default::default()
                    },
                )
                .expect("favorite")
            }),
        );
        report(
            "update_pitfall 改解决方案",
            time_it(10, |i| {
                pitfalls
                    .update(
                        &format!("pitfall-{:08}", i * 10),
                        UpdatePitfallInput {
                            solution_md: Some(note_body(i + 7)),
                            ..Default::default()
                        },
                    )
                    .expect("pitfall update")
            }),
        );

        println!("  [写路径分段拆解：单条语句计时后回滚]");
        let sample_id = ids[n / 2].clone();
        let body = note_body(3);
        report(
            "UPDATE kb_notes（业务行本身）",
            as_sample(stmt_avg_ms(
                &db,
                "UPDATE kb_notes SET content_md = ?1 WHERE id = ?2",
                &[&body, &sample_id],
                10,
            )),
        );
        report(
            "DELETE search_fts WHERE entity_type AND entity_id（现状）",
            as_sample(stmt_avg_ms(
                &db,
                "DELETE FROM search_fts WHERE entity_type = 'note' AND entity_id = ?1",
                &[&sample_id],
                10,
            )),
        );
        report(
            "INSERT INTO search_fts（现状）",
            as_sample(stmt_avg_ms(
                &db,
                "INSERT INTO search_fts (entity_type, entity_id, project_id, title, body)
                 VALUES ('note', ?1, NULL, ?2, ?3)",
                &[&sample_id, &"sample title", &body],
                10,
            )),
        );
        let sample_rowid: i64 = db
            .with_conn(|conn| {
                Ok::<i64, AppError>(conn.query_row(
                    "SELECT rowid FROM search_fts WHERE entity_type = 'note' AND entity_id = ?1",
                    params![&sample_id],
                    |row| row.get(0),
                )?)
            })
            .expect("rowid");
        report(
            "DELETE search_fts WHERE rowid = ?（对照：按 rowid 删）",
            as_sample(stmt_avg_ms(
                &db,
                "DELETE FROM search_fts WHERE rowid = ?1",
                &[&sample_rowid],
                10,
            )),
        );

        println!("  [搜索分段拆解：短词「锁」的 LIKE 扫描]");
        let like = "%锁%";
        let title_hits_expr = "(s.title LIKE ?1 ESCAPE '\\')";
        let filter = "(s.title LIKE ?2 ESCAPE '\\' OR s.body LIKE ?3 ESCAPE '\\')";
        let (ms, n) = query_avg_ms(
            &db,
            &format!("SELECT count(*) FROM search_fts s WHERE {filter}"),
            &[&like, &like, &like],
            5,
        );
        report(
            &format!("└ 仅扫描计数 count(*)（{n} 行命中）"),
            as_sample(ms),
        );
        let (ms, _) = query_avg_ms(
            &db,
            &format!(
                "SELECT s.entity_id FROM search_fts s WHERE {filter}
                 ORDER BY ({title_hits_expr}) DESC, s.title, s.entity_id LIMIT 40"
            ),
            &[&like, &like, &like],
            5,
        );
        report("└ 过滤 + 排序取前 40（不取 body）", as_sample(ms));
        let (ms, _) = query_avg_ms(
            &db,
            &format!(
                "SELECT s.entity_id, s.title, s.body FROM search_fts s WHERE {filter}
                 ORDER BY ({title_hits_expr}) DESC, s.title, s.entity_id LIMIT 40"
            ),
            &[&like, &like, &like],
            5,
        );
        report("└ 过滤 + 排序取前 40（含 body 列）", as_sample(ms));
        let (ms, _) = query_avg_ms(
            &db,
            &format!(
                "SELECT s.entity_id FROM search_fts s
                 LEFT JOIN projects p ON p.id = s.project_id
                 WHERE {filter}
                 ORDER BY ({title_hits_expr}) DESC, CASE s.entity_type
                     WHEN 'note' THEN (SELECT updated_at FROM kb_notes WHERE id = s.entity_id)
                     ELSE p.updated_at END DESC, s.title, s.entity_id LIMIT 40"
            ),
            &[&like, &like, &like],
            5,
        );
        report(
            "└ 过滤 + 排序取前 40（含 updated_at 相关子查询）",
            as_sample(ms),
        );

        db.with_conn(|conn| {
            // EXPLAIN 需要完整可执行的语句，因此这里用字面量代替绑定参数
            explain(
                conn,
                "短词 LIKE 搜索（锁）",
                &format!(
                    "SELECT s.entity_type, s.entity_id, s.project_id, p.name AS project_name, s.title, s.body,
                            (s.title LIKE '%锁%' ESCAPE '\\') AS title_hits
                     FROM search_fts s
                     LEFT JOIN projects p ON p.id = s.project_id
                     WHERE (s.title LIKE '%锁%' ESCAPE '\\' OR s.body LIKE '%锁%' ESCAPE '\\')
                     ORDER BY (s.title = '锁' COLLATE NOCASE) DESC, title_hits DESC, {}",
                    order_tail(40)
                ),
            );
            explain(
                conn,
                "长词 FTS 搜索（Rust）",
                &format!(
                    "SELECT s.entity_type, s.entity_id, s.project_id, p.name AS project_name, s.title, s.body,
                            (s.rowid IN (SELECT rowid FROM search_fts WHERE search_fts MATCH 'title : \"Rust\"')) AS title_hits
                     FROM search_fts s
                     LEFT JOIN projects p ON p.id = s.project_id
                     WHERE search_fts MATCH '\"Rust\"'
                     ORDER BY (s.title = 'Rust' COLLATE NOCASE) DESC, title_hits DESC, {}",
                    order_tail(40)
                ),
            );
            explain(
                conn,
                "索引行删除",
                "DELETE FROM search_fts WHERE entity_type = 'note' AND entity_id = 'note-00000000'",
            );
            Ok::<_, AppError>(())
        })
        .expect("explain");

        if n <= 10_000 {
            let start = Instant::now();
            let rebuilt = search.rebuild_index().expect("rebuild");
            println!(
                "  rebuild_index：{} 条，耗时 {:.1} s",
                rebuilt.indexed_count,
                start.elapsed().as_secs_f64()
            );
        }

        drop((search, pitfalls, kb, events));
        drop(db);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
