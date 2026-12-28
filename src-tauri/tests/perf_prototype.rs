//! 索引重构原型实测（默认忽略）：不改生产代码，用原生 SQL 搭出候选新结构并与基线对比。
//!
//! ```bash
//! cd src-tauri && cargo test --release --test perf_prototype -- --ignored --nocapture
//! ```
//!
//! 候选结构：
//! - `search_docs`：普通表，索引文本的唯一来源，`(entity_type, entity_id)` 唯一；
//! - `search_fts`：外接内容（external content）的 trigram 索引，由触发器随 `search_docs` 自动维护；
//! - `search_grams`：无内容（contentless）trigram 索引，文本按“分隔符-字符”交错编码，
//!   使 1 字词 / 2 字词分别成为唯一的三元组，从而直接走倒排索引而非 LIKE 全表扫描。

use std::{path::PathBuf, time::Instant};

use atlas_lib::{db::DbHandle, domain::error::AppError};
use rusqlite::{
    Connection, OptionalExtension, Transaction, params, params_from_iter, types::Value,
};

/// 候选命中数上界不超过该值时走“主键逐个探测 + 排序”，否则走“按更新时间索引顺扫 + 提前终止”。
const LOOKUP_THRESHOLD: i64 = 1_500;

const FOLDER_COUNT: usize = 20;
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
const SPECIAL_CHARS: [&str; 20] = [
    "酶", "鲸", "魅", "隧", "砚", "鳄", "麟", "霄", "藕", "檀", "戮", "曦", "霾", "糯", "稷", "窖",
    "缰", "凛", "隅", "麓",
];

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
        out.push_str("本篇独角兽项目的内部记录，包含极罕见的关键词。\n\n");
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
    let dir =
        std::env::temp_dir().join(format!("atlas-proto-{tag}-{}-{nanos}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

struct Sample {
    p50: f64,
    max: f64,
}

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
        max: ms[ms.len() - 1],
    }
}

fn report(label: &str, sample: Sample) {
    println!(
        "  {label:<50} p50={:9.3} ms   max={:9.3}",
        sample.p50, sample.max
    );
}

fn file_mb(path: &std::path::Path) -> f64 {
    std::fs::metadata(path)
        .map(|meta| meta.len() as f64 / 1024.0 / 1024.0)
        .unwrap_or(0.0)
}

// ───────────────────────── 候选结构：Schema ─────────────────────────

const PROTOTYPE_DDL: &str = "
DROP TABLE search_fts;

CREATE TABLE search_docs (
    id          INTEGER PRIMARY KEY,
    entity_type TEXT NOT NULL,
    entity_id   TEXT NOT NULL,
    project_id  TEXT,
    title       TEXT NOT NULL,
    updated_at  TEXT NOT NULL DEFAULT '',
    body        TEXT NOT NULL,
    UNIQUE (entity_type, entity_id)
);
CREATE INDEX idx_search_docs_rank ON search_docs (updated_at DESC, title, entity_id);
CREATE INDEX idx_search_docs_project ON search_docs (project_id);
CREATE INDEX idx_search_docs_title ON search_docs (title COLLATE NOCASE);

CREATE VIRTUAL TABLE search_fts USING fts5 (
    title, body,
    content = 'search_docs',
    content_rowid = 'id',
    tokenize = 'trigram'
);
CREATE TRIGGER search_docs_ai AFTER INSERT ON search_docs BEGIN
    INSERT INTO search_fts (rowid, title, body) VALUES (new.id, new.title, new.body);
END;
CREATE TRIGGER search_docs_ad AFTER DELETE ON search_docs BEGIN
    INSERT INTO search_fts (search_fts, rowid, title, body)
    VALUES ('delete', old.id, old.title, old.body);
END;
CREATE TRIGGER search_docs_au AFTER UPDATE OF title, body ON search_docs BEGIN
    INSERT INTO search_fts (search_fts, rowid, title, body)
    VALUES ('delete', old.id, old.title, old.body);
    INSERT INTO search_fts (rowid, title, body) VALUES (new.id, new.title, new.body);
END;

CREATE VIRTUAL TABLE search_grams USING fts5 (
    gt, gb,
    content = '',
    contentless_delete = 1,
    tokenize = 'trigram'
);
";

// ───────────────────────── 候选结构：写入 ─────────────────────────

struct Doc<'a> {
    entity_type: &'a str,
    entity_id: &'a str,
    project_id: Option<&'a str>,
    title: &'a str,
    body: &'a str,
    updated_at: &'a str,
}

/// `␠c1␠c2␠…cn␠`：1 字词 ↔ 三元组 `␠c␠`，2 字词 ↔ 三元组 `c1␠c2`。
fn interleave(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + text.chars().count() + 2);
    out.push(' ');
    for ch in text.chars() {
        out.push(ch);
        out.push(' ');
    }
    out
}

fn insert_grams(tx: &Transaction<'_>, id: i64, title: &str, body: &str) -> Result<(), AppError> {
    tx.execute(
        "INSERT INTO search_grams (rowid, gt, gb) VALUES (?1, ?2, ?3)",
        params![id, interleave(title), interleave(body)],
    )?;
    Ok(())
}

/// 插入一条全新的索引文档（调用方保证该实体尚无索引行）。
fn insert_doc_in_tx(tx: &Transaction<'_>, doc: Doc<'_>) -> Result<(), AppError> {
    tx.execute(
        "INSERT INTO search_docs (entity_type, entity_id, project_id, title, body, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        params![
            doc.entity_type,
            doc.entity_id,
            doc.project_id,
            doc.title,
            doc.body,
            doc.updated_at
        ],
    )?;
    insert_grams(tx, tx.last_insert_rowid(), doc.title, doc.body)
}

/// 候选版 `SearchIndexer::upsert`：按唯一键定位旧行；文本未变只更新元数据，变了才重建两个索引。
fn upsert_doc(conn: &mut Connection, doc: Doc<'_>) -> Result<(), AppError> {
    let tx = conn.transaction()?;
    let old: Option<(i64, String, String)> = tx
        .query_row(
            "SELECT id, title, body FROM search_docs WHERE entity_type = ?1 AND entity_id = ?2",
            params![doc.entity_type, doc.entity_id],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )
        .optional()?;
    match &old {
        Some((_, title, body)) if *title == doc.title && *body == doc.body => {
            // 不触碰 title / body 列：AFTER UPDATE OF title, body 触发器不会生效，索引零开销
            tx.execute(
                "UPDATE search_docs SET project_id = ?1, updated_at = ?2
                 WHERE entity_type = ?3 AND entity_id = ?4",
                params![
                    doc.project_id,
                    doc.updated_at,
                    doc.entity_type,
                    doc.entity_id
                ],
            )?;
        }
        Some((id, _, _)) => {
            tx.execute("DELETE FROM search_grams WHERE rowid = ?1", params![id])?;
            tx.execute(
                "UPDATE search_docs SET project_id = ?1, title = ?2, body = ?3, updated_at = ?4
                 WHERE id = ?5",
                params![doc.project_id, doc.title, doc.body, doc.updated_at, id],
            )?;
            insert_grams(&tx, *id, doc.title, doc.body)?;
        }
        None => insert_doc_in_tx(&tx, doc)?,
    }
    tx.commit()?;
    Ok(())
}

fn delete_doc(conn: &mut Connection, entity_type: &str, entity_id: &str) -> Result<(), AppError> {
    let tx = conn.transaction()?;
    let id: Option<i64> = tx
        .query_row(
            "SELECT id FROM search_docs WHERE entity_type = ?1 AND entity_id = ?2",
            params![entity_type, entity_id],
            |row| row.get(0),
        )
        .optional()?;
    if let Some(id) = id {
        tx.execute("DELETE FROM search_grams WHERE rowid = ?1", params![id])?;
        tx.execute("DELETE FROM search_docs WHERE id = ?1", params![id])?;
    }
    tx.commit()?;
    Ok(())
}

/// 用候选结构重建全部索引（模拟生产环境中的 `rebuild_index`）。
fn rebuild(conn: &mut Connection) -> Result<usize, AppError> {
    let tx = conn.transaction()?;
    let mut count = 0usize;
    {
        let mut stmt = tx.prepare("SELECT id, title, content_md, updated_at FROM kb_notes")?;
        let notes = stmt
            .query_map([], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?,
                    row.get::<_, String>(3)?,
                ))
            })?
            .collect::<Result<Vec<_>, _>>()?;
        for (id, title, body, updated_at) in &notes {
            insert_doc_in_tx(
                &tx,
                Doc {
                    entity_type: "note",
                    entity_id: id,
                    project_id: None,
                    title,
                    body,
                    updated_at,
                },
            )?;
            count += 1;
        }
    }
    {
        let mut stmt = tx.prepare(
            "SELECT id, project_id, title, symptom_md, root_cause_md, solution_md, updated_at
             FROM pitfalls",
        )?;
        let pitfalls = stmt
            .query_map([], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?,
                    [
                        row.get::<_, String>(3)?,
                        row.get::<_, String>(4)?,
                        row.get::<_, String>(5)?,
                    ]
                    .join("\n"),
                    row.get::<_, String>(6)?,
                ))
            })?
            .collect::<Result<Vec<_>, _>>()?;
        for (id, project_id, title, body, updated_at) in &pitfalls {
            insert_doc_in_tx(
                &tx,
                Doc {
                    entity_type: "pitfall",
                    entity_id: id,
                    project_id: Some(project_id),
                    title,
                    body,
                    updated_at,
                },
            )?;
            count += 1;
        }
    }
    tx.commit()?;
    Ok(count)
}

// ───────────────────────── 候选结构：检索 ─────────────────────────

struct TokenPred {
    /// 该词命中的全部文档（标题或正文）。
    member: (String, Vec<Value>),
    /// 该词命中标题的文档。
    title: (String, Vec<Value>),
}

fn escape_fts_phrase(token: &str) -> String {
    format!("\"{}\"", token.replace('"', "\"\""))
}

fn build_token(token: &str) -> TokenPred {
    let (table, phrase) = if token.chars().count() < 3 {
        ("search_grams", escape_fts_phrase(&interleave(token)))
    } else {
        ("search_fts", escape_fts_phrase(token))
    };
    TokenPred {
        member: (
            format!("d.id IN (SELECT rowid FROM {table} WHERE {table} MATCH ?)"),
            vec![Value::Text(phrase.clone())],
        ),
        title: (
            if table == "search_grams" {
                "d.id IN (SELECT rowid FROM search_grams WHERE gt MATCH ?)".to_owned()
            } else {
                "d.id IN (SELECT rowid FROM search_fts WHERE search_fts MATCH ?)".to_owned()
            },
            vec![Value::Text(if table == "search_grams" {
                phrase.clone()
            } else {
                format!("title : {phrase}")
            })],
        ),
    }
}

fn count_hits(conn: &Connection, pred: &(String, Vec<Value>)) -> Result<i64, AppError> {
    // 把 `d.id IN (SELECT …)` 改写成 `SELECT count(*) …`：直接统计子查询本身
    let inner = pred
        .0
        .strip_prefix("d.id IN (")
        .and_then(|sql| sql.strip_suffix(')'))
        .expect("predicate shape");
    Ok(conn.query_row(
        &format!("SELECT count(*) FROM ({inner})"),
        params_from_iter(pred.1.iter()),
        |row| row.get(0),
    )?)
}

fn joined(parts: &[(String, Vec<Value>)], glue: &str) -> (String, Vec<Value>) {
    let sql = parts
        .iter()
        .map(|(s, _)| s.as_str())
        .collect::<Vec<_>>()
        .join(glue);
    let params = parts.iter().flat_map(|(_, p)| p.iter().cloned()).collect();
    (sql, params)
}

fn ids_query(conn: &Connection, sql: &str, params: &[Value]) -> Result<Vec<(i64, i64)>, AppError> {
    let mut stmt = conn.prepare(sql)?;
    let rows = stmt.query_map(params_from_iter(params.iter()), |row| {
        Ok((row.get::<_, i64>(0)?, row.get::<_, i64>(1)?))
    })?;
    Ok(rows.collect::<Result<Vec<_>, _>>()?)
}

/// 候选版检索：先按每个词的命中数上界选择策略，再分三层（标题完全相同 → 标题包含 → 仅正文）取前 limit 条。
/// 返回 `(rowid, title_hits)`，顺序即最终排序。
fn search_ids(conn: &Connection, query: &str, limit: u32) -> Result<Vec<(i64, i64)>, AppError> {
    let tokens: Vec<&str> = query.split_whitespace().collect();
    if tokens.is_empty() {
        return Ok(Vec::new());
    }
    let query = query.trim();
    let preds: Vec<TokenPred> = tokens.iter().map(|token| build_token(token)).collect();
    let members: Vec<(String, Vec<Value>)> = preds.iter().map(|p| p.member.clone()).collect();
    let titles: Vec<(String, Vec<Value>)> = preds.iter().map(|p| p.title.clone()).collect();
    let (member_sql, member_params) = joined(&members, " AND ");
    let (_, title_params) = joined(&titles, " OR ");

    let mut k_upper = i64::MAX;
    let mut t_upper = i64::MAX;
    for pred in &preds {
        k_upper = k_upper.min(count_hits(conn, &pred.member)?);
        t_upper = t_upper.min(count_hits(conn, &pred.title)?);
    }

    let limit_i = i64::from(limit.clamp(1, 200));
    let mut out: Vec<(i64, i64)> = Vec::new();

    // 第一层：标题与整个查询完全相同（大小写不敏感）
    let mut params: Vec<Value> = vec![Value::Text(query.to_owned())];
    params.extend(member_params.iter().cloned());
    params.push(Value::Integer(limit_i));
    out.extend(ids_query(
        conn,
        &format!(
            "SELECT d.id, 1 FROM search_docs d
             WHERE d.title = ? COLLATE NOCASE AND {member_sql}
             ORDER BY d.updated_at DESC, d.title, d.entity_id LIMIT ?"
        ),
        &params,
    )?);

    // 第二层：标题至少包含一个词，按“标题命中词数”从高到低分子层
    let sum_expr: String = titles
        .iter()
        .map(|(sql, _)| format!("CASE WHEN {sql} THEN 1 ELSE 0 END"))
        .collect::<Vec<_>>()
        .join(" + ");
    for hits in (1..=preds.len() as i64).rev() {
        let remaining = limit_i - out.len() as i64;
        if remaining <= 0 {
            break;
        }
        let mut params: Vec<Value> = member_params.clone();
        params.extend(title_params.iter().cloned());
        params.push(Value::Integer(hits));
        params.push(Value::Text(query.to_owned()));
        params.push(Value::Integer(remaining));
        let indexed_by = if t_upper <= LOOKUP_THRESHOLD {
            ""
        } else {
            "INDEXED BY idx_search_docs_rank"
        };
        out.extend(ids_query(
            conn,
            &format!(
                "SELECT d.id, {hits} FROM search_docs d {indexed_by}
                 WHERE {member_sql} AND ({sum_expr}) = ? AND d.title <> ? COLLATE NOCASE
                 ORDER BY d.updated_at DESC, d.title, d.entity_id LIMIT ?"
            ),
            &params,
        )?);
    }

    // 第三层：仅在正文命中
    let remaining = limit_i - out.len() as i64;
    if remaining > 0 {
        let title_any: String = titles
            .iter()
            .map(|(sql, _)| sql.clone())
            .collect::<Vec<_>>()
            .join(" OR ");
        let mut params: Vec<Value> = member_params.clone();
        params.extend(title_params.iter().cloned());
        params.push(Value::Integer(remaining));
        let indexed_by = if k_upper - t_upper <= LOOKUP_THRESHOLD {
            ""
        } else {
            "INDEXED BY idx_search_docs_rank"
        };
        out.extend(ids_query(
            conn,
            &format!(
                "SELECT d.id, 0 FROM search_docs d {indexed_by}
                 WHERE {member_sql} AND NOT ({title_any})
                 ORDER BY d.updated_at DESC, d.title, d.entity_id LIMIT ?"
            ),
            &params,
        )?);
    }
    out.truncate(limit as usize);
    Ok(out)
}

/// 取回最终结果行的完整字段（相当于基线里 search 返回 title / body / project_name）。
fn fetch_hits(
    conn: &Connection,
    ids: &[(i64, i64)],
) -> Result<Vec<(String, String, String)>, AppError> {
    let json = format!(
        "[{}]",
        ids.iter()
            .map(|(id, _)| id.to_string())
            .collect::<Vec<_>>()
            .join(",")
    );
    let mut stmt = conn.prepare(
        "SELECT d.entity_id, p.name, d.title || d.body
         FROM json_each(?1) s
         JOIN search_docs d ON d.id = s.value
         LEFT JOIN projects p ON p.id = d.project_id
         ORDER BY s.key",
    )?;
    let rows = stmt.query_map([json], |row| {
        Ok((
            row.get::<_, String>(0)?,
            row.get::<_, Option<String>>(1)?.unwrap_or_default(),
            row.get::<_, String>(2)?,
        ))
    })?;
    Ok(rows.collect::<Result<Vec<_>, _>>()?)
}

fn search(
    conn: &Connection,
    query: &str,
    limit: u32,
) -> Result<Vec<(String, String, String)>, AppError> {
    let ids = search_ids(conn, query, limit)?;
    fetch_hits(conn, &ids)
}

// ───────────────────────── 候选结构 v2：Rust 侧集合运算与排序 ─────────────────────────

fn fetch_sorted_rowids(conn: &Connection, sql: &str, phrase: &str) -> Result<Vec<i64>, AppError> {
    let mut stmt = conn.prepare_cached(sql)?;
    let mut ids: Vec<i64> = stmt
        .query_map([phrase], |row| row.get::<_, i64>(0))?
        .collect::<Result<Vec<_>, _>>()?;
    ids.sort_unstable();
    ids.dedup();
    Ok(ids)
}

fn intersect_sorted(a: &[i64], b: &[i64]) -> Vec<i64> {
    let mut out = Vec::with_capacity(a.len().min(b.len()));
    let (mut i, mut j) = (0, 0);
    while i < a.len() && j < b.len() {
        match a[i].cmp(&b[j]) {
            std::cmp::Ordering::Less => i += 1,
            std::cmp::Ordering::Greater => j += 1,
            std::cmp::Ordering::Equal => {
                out.push(a[i]);
                i += 1;
                j += 1;
            }
        }
    }
    out
}

fn rank_tier_small(
    conn: &Connection,
    ids: &[i64],
    title_hits: i64,
    limit: usize,
) -> Result<Vec<(i64, i64)>, AppError> {
    if ids.is_empty() || limit == 0 {
        return Ok(Vec::new());
    }
    let json = format!(
        "[{}]",
        ids.iter().map(i64::to_string).collect::<Vec<_>>().join(",")
    );
    let mut stmt = conn.prepare_cached(
        "SELECT d.id, d.updated_at, d.title, d.entity_id
         FROM json_each(?1) s
         JOIN search_docs d ON d.id = s.value",
    )?;
    let mut rows: Vec<(i64, String, String, String)> = stmt
        .query_map([json], |row| {
            Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?))
        })?
        .collect::<Result<Vec<_>, _>>()?;
    rows.sort_by(|a, b| {
        b.1.cmp(&a.1)
            .then_with(|| a.2.cmp(&b.2))
            .then_with(|| a.3.cmp(&b.3))
    });
    rows.truncate(limit);
    Ok(rows
        .into_iter()
        .map(|(id, _, _, _)| (id, title_hits))
        .collect())
}

fn rank_tier_via_index(
    conn: &Connection,
    ids: &[i64],
    title_hits: i64,
    limit: usize,
) -> Result<Vec<(i64, i64)>, AppError> {
    if ids.is_empty() || limit == 0 {
        return Ok(Vec::new());
    }
    // 候选集紧凑且不大时用直接探测排序；大集合沿 updated_at 覆盖索引顺扫并提前终止。
    if ids.len() <= LOOKUP_THRESHOLD as usize {
        return rank_tier_small(conn, ids, title_hits, limit);
    }
    let max_id = ids[ids.len() - 1];
    let use_bitmask = max_id >= 0 && (max_id as usize) <= 2_000_000;
    let mut out = Vec::with_capacity(limit);
    let mut stmt = conn.prepare_cached(
        "SELECT id FROM search_docs INDEXED BY idx_search_docs_rank
         ORDER BY updated_at DESC, title, entity_id",
    )?;
    let mut rows = stmt.query([])?;
    if use_bitmask {
        let mut mask = vec![false; max_id as usize + 1];
        for &id in ids {
            if id >= 0 {
                mask[id as usize] = true;
            }
        }
        while let Some(row) = rows.next()? {
            let id: i64 = row.get(0)?;
            if id >= 0 && (id as usize) < mask.len() && mask[id as usize] {
                out.push((id, title_hits));
                if out.len() >= limit {
                    break;
                }
            }
        }
    } else {
        while let Some(row) = rows.next()? {
            let id: i64 = row.get(0)?;
            if ids.binary_search(&id).is_ok() {
                out.push((id, title_hits));
                if out.len() >= limit {
                    break;
                }
            }
        }
    }
    Ok(out)
}

/// 原型 v2 检索：每个词的 rowid 集合只取一次，集合运算与分层在 Rust 侧完成。
fn search_ids_v2(conn: &Connection, query: &str, limit: u32) -> Result<Vec<(i64, i64)>, AppError> {
    let tokens: Vec<&str> = query.split_whitespace().collect();
    if tokens.is_empty() {
        return Ok(Vec::new());
    }
    let query = query.trim();
    let limit = limit.clamp(1, 200) as usize;

    let mut member_sets: Vec<Vec<i64>> = Vec::with_capacity(tokens.len());
    let mut title_sets: Vec<Vec<i64>> = Vec::with_capacity(tokens.len());
    for token in &tokens {
        let is_short = token.chars().count() < 3;
        let phrase = if is_short {
            escape_fts_phrase(&interleave(token))
        } else {
            escape_fts_phrase(token)
        };
        let member_sql = if is_short {
            "SELECT rowid FROM search_grams WHERE search_grams MATCH ?1"
        } else {
            "SELECT rowid FROM search_fts WHERE search_fts MATCH ?1"
        };
        let ids = fetch_sorted_rowids(conn, member_sql, &phrase)?;
        if ids.is_empty() {
            return Ok(Vec::new());
        }
        member_sets.push(ids);

        let (title_sql, title_phrase) = if is_short {
            ("SELECT rowid FROM search_grams WHERE gt MATCH ?1", phrase)
        } else {
            (
                "SELECT rowid FROM search_fts WHERE search_fts MATCH ?1",
                format!("title : {phrase}"),
            )
        };
        title_sets.push(fetch_sorted_rowids(conn, title_sql, &title_phrase)?);
    }

    // 从最小的集合开始求交集
    member_sets.sort_by_key(Vec::len);
    let mut all_ids = member_sets.remove(0);
    for set in &member_sets {
        all_ids = intersect_sorted(&all_ids, set);
        if all_ids.is_empty() {
            return Ok(Vec::new());
        }
    }

    // 精确标题命中走 idx_search_docs_title
    let exact_ids: Vec<i64> = {
        let mut stmt =
            conn.prepare_cached("SELECT id FROM search_docs WHERE title = ?1 COLLATE NOCASE")?;
        let mut ids: Vec<i64> = stmt
            .query_map([query], |row| row.get::<_, i64>(0))?
            .collect::<Result<Vec<_>, _>>()?;
        ids.sort_unstable();
        intersect_sorted(&ids, &all_ids)
    };

    let mut out = rank_tier_small(conn, &exact_ids, tokens.len() as i64, limit)?;
    if out.len() >= limit {
        return Ok(out);
    }

    // 按标题命中词数分组（单次双指针/二分扫描，排除已选中的精确标题）
    let mut title_cursors = vec![0usize; title_sets.len()];
    let mut exact_cursor = 0usize;
    let mut buckets: Vec<Vec<i64>> = vec![Vec::new(); tokens.len() + 1];
    for &doc_id in &all_ids {
        while exact_cursor < exact_ids.len() && exact_ids[exact_cursor] < doc_id {
            exact_cursor += 1;
        }
        if exact_cursor < exact_ids.len() && exact_ids[exact_cursor] == doc_id {
            continue;
        }
        let mut hits = 0usize;
        for (idx, set) in title_sets.iter().enumerate() {
            let cur = &mut title_cursors[idx];
            while *cur < set.len() && set[*cur] < doc_id {
                *cur += 1;
            }
            if *cur < set.len() && set[*cur] == doc_id {
                hits += 1;
            }
        }
        buckets[hits].push(doc_id);
    }

    for hits in (0..=tokens.len()).rev() {
        let remaining = limit - out.len();
        if remaining == 0 {
            break;
        }
        out.extend(rank_tier_via_index(
            conn,
            &buckets[hits],
            hits as i64,
            remaining,
        )?);
    }
    Ok(out)
}

fn search_v2(
    conn: &Connection,
    query: &str,
    limit: u32,
) -> Result<Vec<(String, String, String)>, AppError> {
    let ids = search_ids_v2(conn, query, limit)?;
    fetch_hits(conn, &ids)
}

#[test]
#[ignore = "性能原型 v2 实测，仅在需要时手动运行"]
fn measure_prototype_v2() {
    let sizes: Vec<usize> = std::env::var("ATLAS_PERF_SIZES")
        .ok()
        .and_then(|raw| {
            raw.split(',')
                .map(|part| part.trim().parse::<usize>().ok())
                .collect()
        })
        .unwrap_or_else(|| vec![1_000, 5_000, 20_000]);

    for &n in &sizes {
        let dir = fresh_dir(&format!("v2-n{n}"));
        println!(
            "\n==================== [候选结构 v2] N = {n} notes (+{} pitfalls) ====================",
            n / 10
        );
        let db = DbHandle::open(&dir).expect("open");
        let mut ids = Vec::with_capacity(n);
        seed_business_rows(&db, n, &mut ids);
        db.with_conn(|conn| {
            conn.execute_batch(PROTOTYPE_DDL)?;
            Ok::<_, AppError>(())
        })
        .expect("ddl");
        let build = Instant::now();
        let indexed = db.with_conn(rebuild).expect("rebuild");
        println!(
            "  首次建索引 {} 条，耗时 {:.1} s；atlas.db：{:.1} MB",
            indexed,
            build.elapsed().as_secs_f64(),
            file_mb(&dir.join("atlas.db"))
        );

        let pick = |i: usize| ids[(i * 7919 + 17) % ids.len()].clone();
        let stamps: Vec<String> = (0..20)
            .map(|i| format!("2027-01-{:02}T00:00:00.000Z", 1 + i % 28))
            .collect();

        println!("  [写路径]");
        report(
            "upsert 改正文（自动保存主路径）",
            time_it(20, |i| {
                let id = pick(i);
                let (title, _) = stored_note(&db, &id);
                let body = note_body(i + 100);
                let stamp = &stamps[i];
                db.with_conn(|conn| {
                    upsert_doc(
                        conn,
                        Doc {
                            entity_type: "note",
                            entity_id: &id,
                            project_id: None,
                            title: &title,
                            body: &body,
                            updated_at: stamp,
                        },
                    )
                })
                .expect("upsert")
            }),
        );

        println!("  [全局搜索 v2]");
        for (label, query) in [
            ("宽命中·长词：Rust", "Rust"),
            ("宽命中·短词 1 字：锁", "锁"),
            ("宽命中·长短混合：Rust 锁", "Rust 锁"),
            ("宽命中·长词：Kubernetes", "Kubernetes"),
            ("中命中(5%)·短词 2 字：缓存", "缓存"),
            ("中命中(5%)·短词 1 字：酶", "酶"),
            ("双短词：限流 鉴权", "限流 鉴权"),
            ("长短混合：Kubernetes 缓存", "Kubernetes 缓存"),
            ("窄命中·长词：独角兽", "独角兽"),
            ("无命中：zzqqxx", "zzqqxx"),
        ] {
            let count = db
                .with_conn(|conn| Ok::<_, AppError>(search_v2(conn, query, 40).expect("s").len()))
                .expect("count");
            report(
                &format!("{label}  → {count} 条"),
                time_it(10, |_| {
                    db.with_conn(|conn| Ok::<_, AppError>(search_v2(conn, query, 40).expect("s")))
                        .expect("conn")
                }),
            );
        }

        // 测试：清空 + rebuild 命令式批量重建 FTS 是否更快
        println!("  [索引重建对比]");
        let start = Instant::now();
        let rebuilt = db
            .with_conn(|conn| {
                let tx = conn.transaction()?;
                tx.execute_batch(
                    "DROP TRIGGER search_docs_ai;
                     DROP TRIGGER search_docs_ad;
                     DROP TRIGGER search_docs_au;
                     DELETE FROM search_docs;
                     INSERT INTO search_grams (search_grams) VALUES ('delete-all');",
                )?;
                let c = rebuild_no_trigger(&tx)?;
                tx.execute_batch(
                    "INSERT INTO search_fts (search_fts) VALUES ('rebuild');
                     CREATE TRIGGER search_docs_ai AFTER INSERT ON search_docs BEGIN
                         INSERT INTO search_fts (rowid, title, body) VALUES (new.id, new.title, new.body);
                     END;
                     CREATE TRIGGER search_docs_ad AFTER DELETE ON search_docs BEGIN
                         INSERT INTO search_fts (search_fts, rowid, title, body)
                         VALUES ('delete', old.id, old.title, old.body);
                     END;
                     CREATE TRIGGER search_docs_au AFTER UPDATE OF title, body ON search_docs BEGIN
                         INSERT INTO search_fts (search_fts, rowid, title, body)
                         VALUES ('delete', old.id, old.title, old.body);
                         INSERT INTO search_fts (rowid, title, body) VALUES (new.id, new.title, new.body);
                     END;",
                )?;
                tx.commit()?;
                Ok::<_, AppError>(c)
            })
            .expect("bulk rebuild");
        println!(
            "  bulk rebuild（去触发器 + FTS rebuild）：{} 条，耗时 {:.1} s",
            rebuilt,
            start.elapsed().as_secs_f64()
        );

        drop(db);
        let _ = std::fs::remove_dir_all(&dir);
    }
}

fn rebuild_no_trigger(tx: &Transaction<'_>) -> Result<usize, AppError> {
    let mut count = 0usize;
    {
        let mut stmt = tx.prepare("SELECT id, title, content_md, updated_at FROM kb_notes")?;
        let notes = stmt
            .query_map([], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?,
                    row.get::<_, String>(3)?,
                ))
            })?
            .collect::<Result<Vec<_>, _>>()?;
        for (id, title, body, updated_at) in &notes {
            insert_doc_in_tx(
                tx,
                Doc {
                    entity_type: "note",
                    entity_id: id,
                    project_id: None,
                    title,
                    body,
                    updated_at,
                },
            )?;
            count += 1;
        }
    }
    {
        let mut stmt = tx.prepare(
            "SELECT id, project_id, title, symptom_md, root_cause_md, solution_md, updated_at
             FROM pitfalls",
        )?;
        let pitfalls = stmt
            .query_map([], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?,
                    [
                        row.get::<_, String>(3)?,
                        row.get::<_, String>(4)?,
                        row.get::<_, String>(5)?,
                    ]
                    .join("\n"),
                    row.get::<_, String>(6)?,
                ))
            })?
            .collect::<Result<Vec<_>, _>>()?;
        for (id, project_id, title, body, updated_at) in &pitfalls {
            insert_doc_in_tx(
                tx,
                Doc {
                    entity_type: "pitfall",
                    entity_id: id,
                    project_id: Some(project_id),
                    title,
                    body,
                    updated_at,
                },
            )?;
            count += 1;
        }
    }
    Ok(count)
}

// ───────────────────────── 数据准备 ─────────────────────────

fn seed_business_rows(db: &DbHandle, notes: usize, ids: &mut Vec<String>) {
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
        tx.commit()?;
        Ok::<_, AppError>(())
    })
    .expect("seed business rows");
}

/// 读取一篇笔记当前已落盘的标题与正文（保证“仅改元数据”用例真的命中未变更分支）。
fn stored_note(db: &DbHandle, id: &str) -> (String, String) {
    db.with_conn(|conn| {
        Ok::<_, AppError>(conn.query_row(
            "SELECT title, content_md FROM kb_notes WHERE id = ?1",
            params![id],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )?)
    })
    .expect("stored note")
}

#[test]
#[ignore = "性能原型实测，仅在需要时手动运行"]
fn measure_prototype() {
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
            "\n==================== [候选结构] N = {n} notes (+{} pitfalls) ====================",
            n / 10
        );
        let db = DbHandle::open(&dir).expect("open");
        let mut ids = Vec::with_capacity(n);
        seed_business_rows(&db, n, &mut ids);
        let business_mb = file_mb(&dir.join("atlas.db"));
        db.with_conn(|conn| {
            conn.execute_batch(PROTOTYPE_DDL)?;
            Ok::<_, AppError>(())
        })
        .expect("ddl");
        let build = Instant::now();
        let indexed = db.with_conn(rebuild).expect("rebuild");
        println!(
            "  首次建索引 {} 条，耗时 {:.1} s；atlas.db：业务数据 {business_mb:.1} MB → 含索引 {:.1} MB",
            indexed,
            build.elapsed().as_secs_f64(),
            file_mb(&dir.join("atlas.db"))
        );

        let pick = |i: usize| ids[(i * 7919 + 17) % ids.len()].clone();
        let stamps: Vec<String> = (0..20)
            .map(|i| format!("2027-01-{:02}T00:00:00.000Z", 1 + i % 28))
            .collect();

        println!("  [写路径]");
        report(
            "upsert 改正文（自动保存主路径）",
            time_it(20, |i| {
                let id = pick(i);
                let (title, _) = stored_note(&db, &id);
                let body = note_body(i + 100);
                let stamp = &stamps[i];
                db.with_conn(|conn| {
                    upsert_doc(
                        conn,
                        Doc {
                            entity_type: "note",
                            entity_id: &id,
                            project_id: None,
                            title: &title,
                            body: &body,
                            updated_at: stamp,
                        },
                    )
                })
                .expect("upsert")
            }),
        );
        report(
            "upsert 仅改元数据（标题/正文未变）",
            time_it(20, |i| {
                let id = pick(i);
                let (title, body) = stored_note(&db, &id);
                let stamp = &stamps[i];
                db.with_conn(|conn| {
                    upsert_doc(
                        conn,
                        Doc {
                            entity_type: "note",
                            entity_id: &id,
                            project_id: None,
                            title: &title,
                            body: &body,
                            updated_at: stamp,
                        },
                    )
                })
                .expect("meta")
            }),
        );
        report(
            "delete_doc（删除实体）",
            time_it(20, |i| {
                db.with_conn(|conn| delete_doc(conn, "note", &pick(i)))
                    .expect("delete")
            }),
        );

        println!("  [全局搜索]");
        for (label, query) in [
            ("宽命中·长词：Rust", "Rust"),
            ("宽命中·短词 1 字：锁", "锁"),
            ("宽命中·长短混合：Rust 锁", "Rust 锁"),
            ("宽命中·长词：Kubernetes", "Kubernetes"),
            ("中命中(5%)·短词 2 字：缓存", "缓存"),
            ("中命中(5%)·短词 1 字：酶", "酶"),
            ("双短词：限流 鉴权", "限流 鉴权"),
            ("长短混合：Kubernetes 缓存", "Kubernetes 缓存"),
            ("窄命中·长词：独角兽", "独角兽"),
            ("无命中：zzqqxx", "zzqqxx"),
        ] {
            let count = db
                .with_conn(|conn| Ok::<_, AppError>(search(conn, query, 40).expect("search").len()))
                .expect("count");
            report(
                &format!("{label}  → {count} 条"),
                time_it(10, |_| {
                    db.with_conn(|conn| Ok::<_, AppError>(search(conn, query, 40).expect("search")))
                        .expect("conn")
                }),
            );
        }

        println!("  [索引重建：先清空再全量重建]");
        let start = Instant::now();
        db.with_conn(|conn| {
            conn.execute_batch(
                "DELETE FROM search_docs;
                 INSERT INTO search_grams (search_grams) VALUES ('delete-all');",
            )?;
            Ok::<_, AppError>(())
        })
        .expect("clear");
        let cleared = start.elapsed().as_secs_f64();
        let rebuilt = db.with_conn(rebuild).expect("rebuild");
        println!(
            "  rebuild_index：{} 条，清空 {:.1} s + 重建 {:.1} s = {:.1} s",
            rebuilt,
            cleared,
            start.elapsed().as_secs_f64() - cleared,
            start.elapsed().as_secs_f64()
        );

        drop(db);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
