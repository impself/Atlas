//! FTS5 trigram 能力实验：验证“分隔符交错编码”能否让 1–2 字短词走索引（索引重构的设计依据）。
//!
//! ```bash
//! cd src-tauri && cargo test --release --test trigram_probe -- --nocapture
//! ```

use rusqlite::{Connection, ToSql};

/// 把文本编码为 `␠c1␠c2␠…cn␠`：任意 1 字词对应唯一三元组 `␠c␠`，任意 2 字词对应唯一三元组 `c1␠c2`。
fn interleave(text: &str, sep: char) -> String {
    let mut out = String::with_capacity(text.len() + text.chars().count() * 4 + 4);
    out.push(sep);
    for ch in text.chars() {
        out.push(ch);
        out.push(sep);
    }
    out
}

fn hits(conn: &Connection, sql: &str, p: &[&dyn ToSql]) -> String {
    let mut stmt = match conn.prepare(sql) {
        Ok(stmt) => stmt,
        Err(err) => return format!("PREPARE ERROR: {err}"),
    };
    let mut rows = match stmt.query(p) {
        Ok(rows) => rows,
        Err(err) => return format!("QUERY ERROR: {err}"),
    };
    let mut out = Vec::new();
    while let Some(row) = rows.next().expect("row") {
        out.push(row.get::<_, i64>(0).expect("rowid"));
    }
    format!("{out:?}")
}

fn open(sep: char, ddl: &str) -> Connection {
    let conn = Connection::open_in_memory().expect("open");
    conn.execute_batch(ddl).expect("create");
    let docs = [
        (1, "内存\n\nGo 内存泄漏与 mutex poisoned"),
        (2, "锁\n\n标准库的锁等待"),
        (3, "Rust\n\nownership and borrowing cargo CARGO"),
        (4, "笔记\n\nPostgreSQL 连接池 pg"),
        (5, "内\n\n内"),
        (6, "ab\n\n"),
    ];
    for (id, text) in docs {
        conn.execute(
            "INSERT INTO grams (rowid, g) VALUES (?1, ?2)",
            rusqlite::params![id, interleave(text, sep)],
        )
        .expect("insert");
    }
    conn
}

fn probe_with(sep: char, sep_name: &str, ddl: &str) {
    let conn = open(sep, ddl);
    let q = |phrase: &str| -> String {
        hits(
            &conn,
            "SELECT rowid FROM grams WHERE grams MATCH ?1 ORDER BY rowid",
            &[&format!("\"{}\"", interleave(phrase, sep))],
        )
    };

    println!("\n================ 分隔符 = {sep_name} ================");
    println!("  sqlite_version = {}", {
        let v: String = conn
            .query_row("SELECT sqlite_version()", [], |r| r.get(0))
            .expect("version");
        v
    });
    println!("  [1 字词 → 三元组 ␠c␠]");
    println!("    {:<14} {}", "内", q("内"));
    println!("    {:<14} {}", "锁", q("锁"));
    println!("    {:<14} {}", "a", q("a"));
    println!("    {:<14} {}", "z（应空）", q("z"));
    println!("  [2 字词 → 三元组 c1␠c2]");
    println!("    {:<14} {}", "内存", q("内存"));
    println!("    {:<14} {}", "Go", q("Go"));
    println!("    {:<14} {}", "go（小写）", q("go"));
    println!("    {:<14} {}", "pg", q("pg"));
    println!("    {:<14} {}", "ab", q("ab"));
    println!("    {:<14} {}", "存泄（不应相邻命中）", q("存泄"));
    println!("  [3 字及以上词]");
    println!("    {:<14} {}", "内存泄", q("内存泄"));
    println!("    {:<14} {}", "cargo", q("cargo"));
    println!("    {:<14} {}", "CARGO", q("CARGO"));

    println!("  [按 rowid 删除（'delete' 命令）]");
    let old = interleave("内存\n\nGo 内存泄漏与 mutex poisoned", sep);
    match conn.execute(
        "INSERT INTO grams (grams, rowid, g) VALUES ('delete', 1, ?1)",
        rusqlite::params![old],
    ) {
        Ok(_) => println!("    删除命令执行成功"),
        Err(err) => println!("    DELETE ERROR: {err}"),
    }
    println!("    删除 rowid=1 后再查「内存」: {}", q("内存"));
    println!("    删除 rowid=1 后再查「内」:   {}", q("内"));

    let both = format!(
        "\"{}\" AND \"{}\"",
        interleave("内", sep),
        interleave("存", sep)
    );
    println!(
        "    内 AND 存: {}",
        hits(
            &conn,
            "SELECT rowid FROM grams WHERE grams MATCH ?1 ORDER BY rowid",
            &[&both]
        )
    );
}

#[test]
fn probe() {
    // 先单独确认哪种 DDL 能建表，避免 vtab 构造失败时看不到具体原因
    let variants: [(&str, &str); 4] = [
        (
            "contentless + contentless_delete + trigram",
            "CREATE VIRTUAL TABLE grams USING fts5(g, content='', contentless_delete=1, tokenize='trigram');",
        ),
        (
            "contentless + trigram（无 contentless_delete）",
            "CREATE VIRTUAL TABLE grams USING fts5(g, content='', tokenize='trigram');",
        ),
        (
            "普通表 + trigram",
            "CREATE VIRTUAL TABLE grams USING fts5(g, tokenize='trigram');",
        ),
        (
            "contentless + contentless_delete（默认分词器）",
            "CREATE VIRTUAL TABLE grams USING fts5(g, content='', contentless_delete=1);",
        ),
    ];
    for (label, ddl) in variants {
        let conn = Connection::open_in_memory().expect("open");
        let version: String = conn
            .query_row("SELECT sqlite_version()", [], |r| r.get(0))
            .expect("version");
        match conn.execute_batch(ddl) {
            Ok(()) => println!("OK   {label}  (sqlite {version})"),
            Err(err) => println!("FAIL {label}: {err}"),
        }
    }

    let ddl = "CREATE VIRTUAL TABLE grams USING fts5(g, content='', contentless_delete=1, tokenize='trigram');";
    probe_with(' ', "空格 U+0020", ddl);
    probe_with('\n', "换行 U+000A", ddl);
    probe_with('\u{1}', "控制符 U+0001", ddl);
}
