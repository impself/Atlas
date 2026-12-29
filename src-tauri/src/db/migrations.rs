//! 版本化 SQL 迁移的单一入口。
//!
//! 约定：表结构只能通过**新增**下一个版本号的脚本演进，已合入的脚本严禁回头修改。
//! 新脚本在 [`all`] 的列表末尾登记即可，列表顺序即版本号顺序。
//! `rusqlite_migration` 把当前版本记在 SQLite 的 `user_version` 里，并保证每个迁移在事务中执行。

use rusqlite_migration::{M, Migrations};

/// 当前最新迁移版本号，供 `Db::open` 与备份/归档校验共用单一真源。
pub const LATEST_VERSION: usize = 20;

/// 全部迁移，按版本号升序排列。
pub fn all() -> Migrations<'static> {
    // include_str! 在编译期把 SQL 文件原样嵌入二进制：发布后不依赖磁盘上的脚本文件
    Migrations::new(vec![
        M::up(include_str!("migrations/001_core_tables.sql")),
        M::up(include_str!("migrations/002_assets_and_fts.sql")),
        M::up(include_str!("migrations/003_project_profile.sql")),
        M::up(include_str!("migrations/004_project_architecture.sql")),
        M::up(include_str!("migrations/005_pitfall_investigation.sql")),
        M::up(include_str!("migrations/006_harvest_evidence.sql")),
        M::up(include_str!("migrations/007_interview_questions.sql")),
        M::up(include_str!("migrations/008_kb_folders.sql")),
        M::up(include_str!("migrations/009_kb_notes.sql")),
        M::up(include_str!("migrations/010_kb_note_skills.sql")),
        M::up(include_str!("migrations/011_prompt_categories.sql")),
        M::up(include_str!("migrations/012_prompts.sql")),
        M::up(include_str!("migrations/013_search_index_v2.sql")),
        M::up(include_str!("migrations/014_reading_library.sql")),
        M::up(include_str!("migrations/015_reading_analysis_and_tags.sql")),
        M::up(include_str!(
            "migrations/016_reading_assistant_and_research.sql"
        )),
        M::up(include_str!(
            "migrations/017_reading_notes_topics_practice_profile.sql"
        )),
        M::up(include_str!(
            "migrations/018_reading_project_links_and_migration_map.sql"
        )),
        M::up(include_str!("migrations/019_project_resume_variants.sql")),
        M::up(include_str!("migrations/020_job_applications.sql")),
    ])
}

#[cfg(test)]
mod tests {
    use super::all;
    use rusqlite::{Connection, ErrorCode};
    use rusqlite_migration::SchemaVersion;

    /// 当前最新迁移的版本号，每新增一个迁移脚本就 +1。
    const LATEST: usize = super::LATEST_VERSION;

    /// 每个测试独享一个内存库。
    /// rusqlite 内置的 SQLite 在编译期已默认开启外键（`SQLITE_DEFAULT_FOREIGN_KEYS=1`），
    /// 这里仍像连接池的 `with_init` 一样显式打开：不依赖编译期默认，两处行为一致。
    fn migrated_db() -> Connection {
        let mut conn = Connection::open_in_memory().expect("open in-memory sqlite");
        conn.pragma_update(None, "foreign_keys", "ON")
            .expect("enable foreign keys");
        all().to_latest(&mut conn).expect("apply migrations");
        conn
    }

    /// 执行只返回单列文本的查询，收集为 Vec，便于与期望值整体比对。
    fn scalar_list(conn: &Connection, sql: &str) -> Vec<String> {
        let mut stmt = conn.prepare(sql).expect("prepare");
        let rows = stmt
            .query_map([], |row| row.get::<_, String>(0))
            .expect("query");
        rows.map(|row| row.expect("read row")).collect()
    }

    fn exec(conn: &Connection, sql: &str) -> rusqlite::Result<usize> {
        conn.execute(sql, [])
    }

    fn link_count(conn: &Connection) -> i64 {
        conn.query_row("SELECT count(*) FROM project_skills", [], |row| row.get(0))
            .expect("count links")
    }

    /// 唯一键、外键、CHECK、非空这类约束错误，在 rusqlite 里都表现为 `SqliteFailure` + `ConstraintViolation`。
    fn is_constraint_violation(err: &rusqlite::Error) -> bool {
        matches!(
            err,
            rusqlite::Error::SqliteFailure(e, _) if e.code == ErrorCode::ConstraintViolation
        )
    }

    #[test]
    fn fresh_database_reaches_the_latest_version_and_reapply_is_a_noop() {
        let mut conn = migrated_db();
        let latest = SchemaVersion::Inside(LATEST.try_into().expect("latest version is non-zero"));
        assert_eq!(all().current_version(&conn).expect("version"), latest);
        assert_eq!(all().pending_migrations(&conn).expect("pending"), 0);

        all().to_latest(&mut conn).expect("reapply");
        assert_eq!(all().current_version(&conn).expect("version"), latest);
    }

    #[test]
    fn migration_001_creates_the_four_core_tables_and_their_indexes() {
        // 只执行到版本 1，这样清单不受后续迁移影响
        let mut conn = Connection::open_in_memory().expect("open in-memory sqlite");
        all().to_version(&mut conn, 1).expect("apply migration 001");
        let objects = scalar_list(
            &conn,
            "SELECT name FROM sqlite_master
             WHERE type IN ('table', 'index') AND name NOT LIKE 'sqlite_%'
             ORDER BY name",
        );
        assert_eq!(
            objects,
            [
                "entity_links",
                "idx_entity_links_target",
                "idx_project_skills_skill",
                "idx_projects_kind_updated",
                "idx_projects_status_updated",
                "project_skills",
                "projects",
                "skills",
            ]
        );
    }

    #[test]
    fn projects_columns_match_the_contract() {
        let conn = migrated_db();
        assert_eq!(
            scalar_list(&conn, "SELECT name FROM pragma_table_info('projects')"),
            [
                "id",
                "name",
                "summary",
                "overview_md",
                "status",
                "kind",
                "pinned",
                "start_date",
                "end_date",
                "repo_url",
                "local_repo_path",
                "demo_url",
                "created_at",
                "updated_at",
                "responsibilities_md",
                "intro_short_md",
                "intro_long_md",
                "resume_md",
                "architecture_md",
            ]
        );
    }

    #[test]
    fn migrations_008_to_010_add_independent_kb_tables_with_constraints() {
        let mut conn = Connection::open_in_memory().expect("open");
        conn.pragma_update(None, "foreign_keys", "ON")
            .expect("foreign keys");
        all().to_version(&mut conn, 7).expect("apply v7");
        exec(
            &conn,
            "INSERT INTO projects (id, name) VALUES ('p1', 'Atlas')",
        )
        .expect("project");
        exec(&conn, "INSERT INTO skills (id, name) VALUES ('s1', 'Rust')").expect("skill");

        all().to_latest(&mut conn).expect("upgrade to v10");
        conn.execute_batch(
            "INSERT INTO kb_folders (id, name) VALUES ('d1', '后端');
             INSERT INTO kb_notes (id, folder_id, title) VALUES ('n1', 'd1', '事务');
             INSERT INTO kb_notes (id, folder_id, title) VALUES ('n2', NULL, '事务');
             INSERT INTO kb_note_skills (note_id, skill_id) VALUES ('n1', 's1');",
        )
        .expect("seed kb");

        let dup = exec(
            &conn,
            "INSERT INTO kb_note_skills (note_id, skill_id) VALUES ('n1', 's1')",
        )
        .expect_err("duplicate skill link must fail");
        assert!(is_constraint_violation(&dup));

        let non_empty = exec(&conn, "DELETE FROM kb_folders WHERE id = 'd1'")
            .expect_err("deleting non-empty folder must fail");
        assert!(is_constraint_violation(&non_empty));

        // 删除项目不得影响独立笔记
        exec(&conn, "DELETE FROM projects WHERE id = 'p1'").expect("delete project");
        assert_eq!(count(&conn, "kb_notes"), 2);
    }

    #[test]
    fn migrations_011_to_012_preserve_prompts_when_category_deleted() {
        let mut conn = Connection::open_in_memory().expect("open");
        conn.pragma_update(None, "foreign_keys", "ON")
            .expect("foreign keys");
        all().to_version(&mut conn, 10).expect("apply v10");
        all().to_latest(&mut conn).expect("upgrade to v12");

        conn.execute_batch(
            "INSERT INTO prompt_categories (id, name) VALUES ('c1', '编程');
             INSERT INTO prompts (id, category_id, title, content, tags_json)
             VALUES ('pr1', 'c1', '代码审查', '审查 {{代码}}', '[\"review\"]');",
        )
        .expect("seed prompt");

        let bad_json = exec(
            &conn,
            "INSERT INTO prompts (id, title, tags_json) VALUES ('pr2', '坏标签', 'not-json')",
        )
        .expect_err("invalid tags_json must fail");
        assert!(is_constraint_violation(&bad_json));

        // 删除分类时提示词必须保留并归入未分类（category_id IS NULL）
        exec(&conn, "DELETE FROM prompt_categories WHERE id = 'c1'").expect("delete cat");
        let cat: Option<String> = conn
            .query_row(
                "SELECT category_id FROM prompts WHERE id = 'pr1'",
                [],
                |r| r.get(0),
            )
            .expect("query prompt");
        assert_eq!(cat, None);
    }

    #[test]
    fn migrations_004_to_007_preserve_existing_data_and_cascade_questions() {
        let mut conn = Connection::open_in_memory().expect("open");
        conn.pragma_update(None, "foreign_keys", "ON")
            .expect("foreign keys");
        all().to_version(&mut conn, 3).expect("apply version 3");
        conn.execute_batch(
            "INSERT INTO projects (id, name, overview_md) VALUES ('p1', 'Atlas', '# 原概览');
             INSERT INTO pitfalls (id, project_id, title, symptom_md) VALUES ('f1', 'p1', '锁等待', 'timeout');
             INSERT INTO harvests (id, project_id, kind, title, content_md)
               VALUES ('h1', 'p1', 'milestone', '首个版本', '完成 MVP');",
        )
        .expect("seed v3 data");

        all().to_latest(&mut conn).expect("upgrade to v7");
        assert_eq!(
            scalar_list(
                &conn,
                "SELECT id FROM projects WHERE overview_md = '# 原概览' AND architecture_md = ''",
            ),
            ["p1"],
        );
        assert_eq!(
            scalar_list(
                &conn,
                "SELECT id FROM pitfalls WHERE symptom_md = 'timeout' AND investigation_md = ''
                 AND verification_md = '' AND is_interview_focus = 0",
            ),
            ["f1"],
        );
        assert_eq!(
            scalar_list(
                &conn,
                "SELECT id FROM harvests WHERE kind = 'milestone' AND content_md = '完成 MVP'
                 AND evidence_md = '' AND resume_line = '' AND is_interview_focus = 0",
            ),
            ["h1"],
        );

        exec(
            &conn,
            "INSERT INTO interview_questions (id, project_id, question) VALUES ('q1', 'p1', '为什么用 WAL？')",
        )
        .expect("insert question");
        assert_eq!(count(&conn, "interview_questions"), 1);

        exec(&conn, "DELETE FROM projects WHERE id = 'p1'").expect("delete project");
        assert_eq!(
            count(&conn, "interview_questions"),
            0,
            "项目删除应级联清理面试题"
        );
    }

    #[test]
    fn migration_003_preserves_project_profile_and_technology_links() {
        let mut conn = Connection::open_in_memory().expect("open");
        all().to_version(&mut conn, 2).expect("apply version 2");
        conn.execute_batch(
            "INSERT INTO projects (id, name, summary, overview_md)
               VALUES ('p1', 'Atlas', '项目简介', '# 架构概览');
             INSERT INTO skills (id, name) VALUES ('s1', 'Rust');
             INSERT INTO project_skills (project_id, skill_id, role_note)
               VALUES ('p1', 's1', '桌面后端');",
        )
        .expect("seed existing data");

        all().to_latest(&mut conn).expect("apply version 3");
        assert_eq!(
            scalar_list(
                &conn,
                "SELECT id FROM projects WHERE name = 'Atlas' AND summary = '项目简介'
                 AND overview_md = '# 架构概览' AND responsibilities_md = ''
                 AND intro_short_md = '' AND intro_long_md = '' AND resume_md = ''",
            ),
            ["p1"],
        );
        assert_eq!(
            scalar_list(
                &conn,
                "SELECT role_note FROM project_skills WHERE project_id = 'p1' AND skill_id = 's1'",
            ),
            ["桌面后端"],
        );
    }

    #[test]
    fn project_skills_rows_follow_their_parents_on_delete() {
        let conn = migrated_db();
        exec(
            &conn,
            "INSERT INTO projects (id, name) VALUES ('p1', 'Atlas')",
        )
        .expect("project");
        exec(
            &conn,
            "INSERT INTO skills (id, name) VALUES ('s1', 'Rust'), ('s2', 'Tauri')",
        )
        .expect("skills");
        exec(
            &conn,
            "INSERT INTO project_skills (project_id, skill_id) VALUES ('p1', 's1'), ('p1', 's2')",
        )
        .expect("links");
        assert_eq!(link_count(&conn), 2);

        exec(&conn, "DELETE FROM skills WHERE id = 's1'").expect("delete skill");
        assert_eq!(link_count(&conn), 1, "删除技能应级联删除其关联行");

        exec(&conn, "DELETE FROM projects WHERE id = 'p1'").expect("delete project");
        assert_eq!(link_count(&conn), 0, "删除项目应级联删除其全部关联行");
    }

    #[test]
    fn foreign_keys_are_a_per_connection_switch() {
        let conn = migrated_db();
        exec(
            &conn,
            "INSERT INTO projects (id, name) VALUES ('p1', 'Atlas')",
        )
        .expect("project");

        // 外键是按连接生效的开关：关掉后，指向不存在技能的脏数据会被静默写入
        conn.pragma_update(None, "foreign_keys", "OFF")
            .expect("disable foreign keys");
        exec(
            &conn,
            "INSERT INTO project_skills (project_id, skill_id) VALUES ('p1', 'missing')",
        )
        .expect("foreign keys off: dangling link is accepted");

        conn.pragma_update(None, "foreign_keys", "ON")
            .expect("enable foreign keys");
        let err = exec(
            &conn,
            "INSERT INTO project_skills (project_id, skill_id) VALUES ('p1', 's1')",
        )
        .expect_err("foreign keys on: dangling link must fail");
        assert!(
            matches!(&err, rusqlite::Error::SqliteFailure(_, Some(msg)) if msg.contains("FOREIGN KEY")),
            "expected a foreign key violation, got: {err:?}"
        );
    }

    #[test]
    fn skills_reject_case_insensitive_duplicates_and_invalid_alias_json() {
        let conn = migrated_db();
        exec(
            &conn,
            r#"INSERT INTO skills (id, name, aliases_json) VALUES ('s1', 'PostgreSQL', '["pg"]')"#,
        )
        .expect("skill");

        let dup = exec(
            &conn,
            "INSERT INTO skills (id, name) VALUES ('s2', 'postgresql')",
        )
        .expect_err("names are unique ignoring ASCII case");
        assert!(is_constraint_violation(&dup), "got: {dup:?}");

        let bad_json = exec(
            &conn,
            r#"INSERT INTO skills (id, name, aliases_json) VALUES ('s3', 'Go', 'not json')"#,
        )
        .expect_err("aliases_json must stay valid JSON");
        assert!(is_constraint_violation(&bad_json), "got: {bad_json:?}");
    }

    #[test]
    fn timestamps_default_to_utc_rfc3339() {
        let conn = migrated_db();
        exec(
            &conn,
            "INSERT INTO projects (id, name) VALUES ('p1', 'Atlas')",
        )
        .expect("project");
        let created: String = conn
            .query_row(
                "SELECT created_at FROM projects WHERE id = 'p1'",
                [],
                |row| row.get(0),
            )
            .expect("created_at");
        assert!(created.ends_with('Z'), "must be UTC, got {created}");
        chrono::DateTime::parse_from_rfc3339(&created).expect("created_at must be RFC3339");
    }

    fn count(conn: &Connection, table: &str) -> i64 {
        conn.query_row(&format!("SELECT count(*) FROM {table}"), [], |row| {
            row.get(0)
        })
        .expect("count rows")
    }

    /// 造一套彼此关联的资产：项目、技能、带技能关联的踩坑、一对「被替代 → 替代」的决策、一条收获。
    fn seed_assets(conn: &Connection) {
        exec(
            conn,
            "INSERT INTO projects (id, name) VALUES ('p1', 'Atlas')",
        )
        .expect("project");
        exec(conn, "INSERT INTO skills (id, name) VALUES ('s1', 'Rust')").expect("skill");
        exec(
            conn,
            "INSERT INTO pitfalls (id, project_id, title) VALUES ('f1', 'p1', '编译失败')",
        )
        .expect("pitfall");
        exec(
            conn,
            "INSERT INTO pitfall_skills (pitfall_id, skill_id) VALUES ('f1', 's1')",
        )
        .expect("pitfall skill");
        exec(
            conn,
            "INSERT INTO decisions (id, project_id, title, decided_on) VALUES
                ('d1', 'p1', '采用 SQLite', '2026-12-26'),
                ('d2', 'p1', '改用 SQLite + FTS5', '2026-12-27')",
        )
        .expect("decisions");
        exec(
            conn,
            "UPDATE decisions SET status = 'superseded', superseded_by_id = 'd2' WHERE id = 'd1'",
        )
        .expect("supersede d1");
        exec(
            conn,
            "INSERT INTO harvests (id, project_id, kind, title) VALUES ('h1', 'p1', 'star', '排查编译失败')",
        )
        .expect("harvest");
    }

    fn is_foreign_key_violation(err: &rusqlite::Error) -> bool {
        matches!(&err, rusqlite::Error::SqliteFailure(_, Some(msg)) if msg.contains("FOREIGN KEY"))
    }

    #[test]
    fn deleting_a_project_removes_all_of_its_assets() {
        let conn = migrated_db();
        seed_assets(&conn);
        exec(&conn, "DELETE FROM projects WHERE id = 'p1'").expect("delete project");
        for table in ["pitfalls", "pitfall_skills", "decisions", "harvests"] {
            assert_eq!(count(&conn, table), 0, "{table} 应随项目级联删除");
        }
        assert_eq!(count(&conn, "skills"), 1, "技能词典独立于项目，不应被删除");
    }

    #[test]
    fn pitfall_skill_links_follow_both_parents() {
        let conn = migrated_db();
        seed_assets(&conn);
        exec(&conn, "DELETE FROM skills WHERE id = 's1'").expect("delete skill");
        assert_eq!(
            count(&conn, "pitfall_skills"),
            0,
            "删除技能应级联删除踩坑关联"
        );

        exec(
            &conn,
            "INSERT INTO skills (id, name) VALUES ('s2', 'Tauri')",
        )
        .expect("skill");
        exec(
            &conn,
            "INSERT INTO pitfall_skills (pitfall_id, skill_id) VALUES ('f1', 's2')",
        )
        .expect("link");
        exec(&conn, "DELETE FROM pitfalls WHERE id = 'f1'").expect("delete pitfall");
        assert_eq!(
            count(&conn, "pitfall_skills"),
            0,
            "删除踩坑应级联删除其技能关联"
        );
    }

    #[test]
    fn deleting_the_superseding_decision_only_clears_the_link() {
        let conn = migrated_db();
        seed_assets(&conn);
        exec(&conn, "DELETE FROM decisions WHERE id = 'd2'").expect("delete superseding decision");
        let successor: Option<String> = conn
            .query_row(
                "SELECT superseded_by_id FROM decisions WHERE id = 'd1'",
                [],
                |row| row.get(0),
            )
            .expect("the superseded decision must survive");
        assert_eq!(successor, None, "旧决策保留，仅链接被置空");
    }

    #[test]
    fn only_pitfalls_may_exist_without_a_project() {
        let conn = migrated_db();
        exec(
            &conn,
            "INSERT INTO pitfalls (id, title) VALUES ('f0', '独立排错记录')",
        )
        .expect("a pitfall without a project is allowed");

        for sql in [
            "INSERT INTO pitfalls (id, project_id, title) VALUES ('f1', 'missing', 'x')",
            "INSERT INTO decisions (id, project_id, title, decided_on) VALUES ('d1', 'missing', 'x', '2026-12-26')",
            "INSERT INTO harvests (id, project_id, title) VALUES ('h1', 'missing', 'x')",
        ] {
            let err = exec(&conn, sql).expect_err("dangling project references must fail");
            assert!(is_foreign_key_violation(&err), "got: {err:?}");
        }
    }

    fn index_two_pitfall_docs(conn: &Connection) {
        exec(
            conn,
            "INSERT INTO search_docs (entity_type, entity_id, project_id, title, updated_at, body) VALUES
                ('pitfall', 'f1', 'p1', 'Go 内存泄漏排查', '2026-12-26T00:00:00.000Z', 'runtime error: invalid memory address'),
                ('pitfall', 'f2', NULL, 'Rust 死锁', '2026-12-26T00:00:00.000Z', 'mutex poisoned; 进度 100%')",
        )
        .expect("index docs");
    }

    #[test]
    fn trigram_match_finds_cjk_and_ascii_substrings_case_insensitively() {
        let conn = migrated_db();
        index_two_pitfall_docs(&conn);
        let hits = |sql: &str| scalar_list(&conn, sql);

        // ≥ 3 个字符的词走外接内容 search_fts 的 trigram MATCH
        assert_eq!(
            hits(
                r#"SELECT d.entity_id FROM search_fts JOIN search_docs d ON d.id = search_fts.rowid WHERE search_fts MATCH '"内存泄"'"#
            ),
            ["f1"]
        );
        assert_eq!(
            hits(
                r#"SELECT d.entity_id FROM search_fts JOIN search_docs d ON d.id = search_fts.rowid WHERE search_fts MATCH '"memory addr"'"#
            ),
            ["f1"]
        );
        assert_eq!(
            hits(
                r#"SELECT d.entity_id FROM search_fts JOIN search_docs d ON d.id = search_fts.rowid WHERE search_fts MATCH '"RUST"'"#
            ),
            ["f2"]
        );
        assert_eq!(
            hits(
                r#"SELECT d.entity_id FROM search_fts JOIN search_docs d ON d.id = search_fts.rowid WHERE search_fts MATCH '"100%"'"#
            ),
            ["f2"]
        );

        // 不足 3 个字符时 MATCH 查不到任何行：由 SearchService 改走 search_grams 交错三元组
        assert!(
            hits(
                r#"SELECT d.entity_id FROM search_fts JOIN search_docs d ON d.id = search_fts.rowid WHERE search_fts MATCH '"锁"'"#
            )
            .is_empty()
        );
    }

    #[test]
    fn short_tokens_are_found_via_like_with_escaping() {
        let conn = migrated_db();
        index_two_pitfall_docs(&conn);
        let hits = |sql: &str| scalar_list(&conn, sql);

        // search_docs 上的 LIKE 兜底仍然可用
        assert_eq!(
            hits(r"SELECT entity_id FROM search_docs WHERE title LIKE '%Go%' ESCAPE '\'"),
            ["f1"]
        );
        assert_eq!(
            hits(r"SELECT entity_id FROM search_docs WHERE title LIKE '%死锁%' ESCAPE '\'"),
            ["f2"]
        );
        assert_eq!(
            hits(r"SELECT entity_id FROM search_docs WHERE body LIKE '%100\%%' ESCAPE '\'"),
            ["f2"]
        );
        assert_eq!(
            hits(r"SELECT entity_id FROM search_docs WHERE body LIKE '%100%'"),
            ["f2"]
        );
    }

    #[test]
    fn migration_002_adds_the_asset_tables_and_the_fts_table() {
        let mut conn = Connection::open_in_memory().expect("open in-memory sqlite");
        all().to_version(&mut conn, 2).expect("apply migration 002");
        let objects = scalar_list(
            &conn,
            "SELECT name FROM sqlite_master
             WHERE type = 'table' AND name NOT LIKE 'sqlite_%' AND name NOT LIKE 'search_fts_%'
             ORDER BY name",
        );
        assert_eq!(
            objects,
            [
                "decisions",
                "entity_links",
                "harvests",
                "pitfall_skills",
                "pitfalls",
                "project_skills",
                "projects",
                "search_fts",
                "skills",
            ]
        );
    }

    #[test]
    fn migration_014_adds_reading_library_tables_and_constraints() {
        let mut conn = Connection::open_in_memory().expect("open");
        conn.pragma_update(None, "foreign_keys", "ON")
            .expect("foreign keys");
        all().to_version(&mut conn, 13).expect("apply v13");
        exec(
            &conn,
            "INSERT INTO projects (id, name) VALUES ('p1', 'Atlas')",
        )
        .expect("project");

        all().to_version(&mut conn, 14).expect("upgrade to v14");
        let project_count: i64 = conn
            .query_row("SELECT count(*) FROM projects", [], |r| r.get(0))
            .expect("count projects");
        assert_eq!(project_count, 1);

        exec(
            &conn,
            "INSERT INTO articles (id, title, source_url, content_hash, markdown)
             VALUES ('a1', '标题1', 'https://example.com/p', 'h1', '正文1')",
        )
        .expect("insert a1");
        let dup = exec(
            &conn,
            "INSERT INTO articles (id, title, source_url, content_hash, markdown)
             VALUES ('a2', '标题重复', 'https://example.com/p', 'h1', '正文重复')",
        );
        assert!(is_constraint_violation(&dup.unwrap_err()));

        // 同来源不同内容指纹可共存，且不同版本共用 block_0001
        exec(
            &conn,
            "INSERT INTO articles (id, title, source_url, content_hash, markdown)
             VALUES ('a2', '标题2', 'https://example.com/p', 'h2', '正文2')",
        )
        .expect("insert a2");
        exec(
            &conn,
            "INSERT INTO article_blocks (article_id, block_id, seq, kind, text)
             VALUES ('a1', 'block_0001', 1, 'paragraph', '片段1'),
                    ('a2', 'block_0001', 1, 'paragraph', '片段2')",
        )
        .expect("insert blocks");
        let bad_status = exec(
            &conn,
            "INSERT INTO article_reading_states (article_id, status) VALUES ('a1', 'invalid')",
        );
        assert!(is_constraint_violation(&bad_status.unwrap_err()));
        exec(
            &conn,
            "INSERT INTO article_reading_states (article_id) VALUES ('a1')",
        )
        .expect("insert default state");
        let status: String = conn
            .query_row(
                "SELECT status FROM article_reading_states WHERE article_id = 'a1'",
                [],
                |r| r.get(0),
            )
            .expect("read default status");
        assert_eq!(status, "unread");

        // 删除文章会级联删除 blocks 与 reading_states
        exec(&conn, "DELETE FROM articles WHERE id = 'a1'").expect("delete a1");
        let remaining_blocks: i64 = conn
            .query_row("SELECT count(*) FROM article_blocks", [], |r| r.get(0))
            .expect("count blocks");
        assert_eq!(remaining_blocks, 1);
    }

    #[test]
    fn migration_015_adds_analysis_feedback_and_tag_tables() {
        let mut conn = Connection::open_in_memory().expect("open");
        conn.pragma_update(None, "foreign_keys", "ON")
            .expect("foreign keys");
        all().to_version(&mut conn, 14).expect("apply v14");
        exec(
            &conn,
            "INSERT INTO articles (id, title, source_url, content_hash, markdown)
             VALUES ('a1', '文章', 'https://example.com/a', 'h1', '正文')",
        )
        .expect("insert article");
        all().to_version(&mut conn, 15).expect("upgrade to v15");

        exec(
            &conn,
            "INSERT INTO reading_feedback (article_id, rating, note) VALUES ('a1', 'useful', '赞')",
        )
        .expect("insert feedback");
        let bad_rating = exec(
            &conn,
            "INSERT INTO reading_feedback (article_id, rating) VALUES ('a1', 'bad')",
        );
        assert!(is_constraint_violation(&bad_rating.unwrap_err()));
        exec(
            &conn,
            "INSERT INTO article_classifications (article_id, category, tags_json, manual)
             VALUES ('a1', 'architecture', '[\"Rust\"]', 1)",
        )
        .expect("insert classification");
        exec(
            &conn,
            "INSERT INTO article_tags (article_id, tag) VALUES ('a1', 'Rust')",
        )
        .expect("insert tag");
        exec(
            &conn,
            "INSERT INTO reading_preferences (id, goal) VALUES (1, '学习架构')",
        )
        .expect("insert prefs");
        let dup_prefs = exec(&conn, "INSERT INTO reading_preferences (id) VALUES (2)");
        assert!(is_constraint_violation(&dup_prefs.unwrap_err()));

        exec(&conn, "DELETE FROM articles WHERE id = 'a1'").expect("delete article");
        let tags_left: i64 = conn
            .query_row("SELECT count(*) FROM article_tags", [], |r| r.get(0))
            .expect("count tags");
        assert_eq!(tags_left, 0);
    }

    #[test]
    fn migration_016_adds_chat_memory_and_research_tables() {
        let mut conn = Connection::open_in_memory().expect("open");
        conn.pragma_update(None, "foreign_keys", "ON")
            .expect("foreign keys");
        all().to_version(&mut conn, 15).expect("apply v15");
        exec(
            &conn,
            "INSERT INTO articles (id, title, source_url, content_hash, markdown)
             VALUES ('a1', '文章', 'https://example.com/a', 'h1', '正文')",
        )
        .expect("insert article");
        all().to_version(&mut conn, 16).expect("upgrade to v16");

        exec(
            &conn,
            "INSERT INTO article_chat_turns (id, article_id, content_hash, question, markdown)
             VALUES ('t1', 'a1', 'h1', '问', '答')",
        )
        .expect("insert turn");
        exec(
            &conn,
            "INSERT INTO article_chat_memories (id, article_id, content_hash, source_turn_id, kind, content)
             VALUES ('m1', 'a1', 'h1', 't1', 'correction', '纠正内容')",
        )
        .expect("insert memory");
        let dup_mem = exec(
            &conn,
            "INSERT INTO article_chat_memories (id, article_id, content_hash, source_turn_id, kind, content)
             VALUES ('m2', 'a1', 'h1', 't1', 'correction', '重复纠正')",
        );
        assert!(is_constraint_violation(&dup_mem.unwrap_err()));

        exec(&conn, "DELETE FROM article_chat_turns WHERE id = 't1'").expect("del turn");
        let mem_left: i64 = conn
            .query_row("SELECT count(*) FROM article_chat_memories", [], |r| {
                r.get(0)
            })
            .expect("count mem");
        assert_eq!(mem_left, 0);
    }

    #[test]
    fn migration_017_extends_kb_notes_and_adds_topics_practice_profile() {
        let mut conn = Connection::open_in_memory().expect("open");
        conn.pragma_update(None, "foreign_keys", "ON")
            .expect("foreign keys");
        all().to_version(&mut conn, 16).expect("apply v16");
        exec(
            &conn,
            "INSERT INTO kb_notes (id, title, content_md) VALUES ('n1', '旧笔记', '原有内容')",
        )
        .expect("old note");
        all().to_version(&mut conn, 17).expect("upgrade to v17");

        let (kind, rev): (String, i64) = conn
            .query_row(
                "SELECT note_kind, revision FROM kb_notes WHERE id = 'n1'",
                [],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .expect("old note migrated");
        assert_eq!(kind, "general");
        assert_eq!(rev, 1);

        exec(
            &conn,
            "INSERT INTO practice_runs (id, note_id, title, status) VALUES ('pr1', 'n1', '实验1', 'draft')",
        )
        .expect("practice run");
        exec(
            &conn,
            "INSERT INTO reading_topics (id, title, goal) VALUES ('tp1', 'SQLite 深入', '掌握 WAL')",
        )
        .expect("topic");
        exec(
            &conn,
            "INSERT INTO topic_notes (topic_id, note_id) VALUES ('tp1', 'n1')",
        )
        .expect("topic note");
        exec(&conn, "DELETE FROM reading_topics WHERE id = 'tp1'").expect("delete topic");
        let note_still_there: i64 = conn
            .query_row("SELECT count(*) FROM kb_notes WHERE id = 'n1'", [], |r| {
                r.get(0)
            })
            .expect("note kept");
        assert_eq!(note_still_there, 1);
    }

    #[test]
    fn migration_018_adds_insightlens_id_map() {
        let mut conn = Connection::open_in_memory().expect("open");
        all().to_version(&mut conn, 18).expect("apply v18");
        exec(
            &conn,
            "INSERT INTO insightlens_id_map (entity_kind, source_id, target_id, source_hash)
             VALUES ('article', 'il-1', 'at-1', 'h1')",
        )
        .expect("insert map");
        let mapped: String = conn
            .query_row(
                "SELECT target_id FROM insightlens_id_map WHERE entity_kind = 'article' AND source_id = 'il-1'",
                [],
                |r| r.get(0),
            )
            .expect("read map");
        assert_eq!(mapped, "at-1");
    }

    #[test]
    fn migration_019_adds_project_resume_variants_with_active_uniqueness_and_cascade() {
        let mut conn = Connection::open_in_memory().expect("open");
        conn.pragma_update(None, "foreign_keys", "ON")
            .expect("enable foreign keys");
        all().to_version(&mut conn, 19).expect("apply v19");
        exec(
            &conn,
            "INSERT INTO projects (id, name) VALUES ('p1', '测试项目')",
        )
        .expect("project");
        exec(
            &conn,
            "INSERT INTO project_resume_variants (id, project_id, label, target_role, content_md, is_active)
             VALUES ('v1', 'p1', 'Agent Infra', 'Agent 基础设施', '内容1', 1)",
        )
        .expect("insert v1");
        exec(
            &conn,
            "INSERT INTO project_resume_variants (id, project_id, label, target_role, content_md, is_active)
             VALUES ('v2', 'p1', '后端通用', '后端工程师', '内容2', 0)",
        )
        .expect("insert v2 non-active");

        // 同一项目不允许第二条主版本
        let dup_active = exec(
            &conn,
            "INSERT INTO project_resume_variants (id, project_id, label, is_active)
             VALUES ('v3', 'p1', '冲突版本', 1)",
        );
        assert!(is_constraint_violation(&dup_active.unwrap_err()));

        // match_summary_json 必须是合法 JSON
        let bad_json = exec(
            &conn,
            "INSERT INTO project_resume_variants (id, project_id, label, match_summary_json)
             VALUES ('v4', 'p1', '坏JSON', 'not-json')",
        );
        assert!(is_constraint_violation(&bad_json.unwrap_err()));

        // 删除项目级联清除全部简历版本
        exec(&conn, "DELETE FROM projects WHERE id = 'p1'").expect("delete project");
        let left: i64 = conn
            .query_row("SELECT count(*) FROM project_resume_variants", [], |r| {
                r.get(0)
            })
            .expect("count variants");
        assert_eq!(left, 0);
    }

    #[test]
    fn migration_020_adds_career_tables_and_preserves_kb_notes() {
        let mut conn = Connection::open_in_memory().expect("open");
        conn.pragma_update(None, "foreign_keys", "ON")
            .expect("enable foreign keys");
        all().to_version(&mut conn, 19).expect("apply v19");
        conn.execute_batch(
            "INSERT INTO projects (id, name) VALUES ('p1', 'Atlas');
             INSERT INTO project_resume_variants (id, project_id, label, content_md, is_active)
               VALUES ('v1', 'p1', 'Agent 版', '内容', 1);
             INSERT INTO kb_notes (id, title, content_md) VALUES ('n1', '一面面经', '复盘');",
        )
        .expect("seed v19");

        all().to_latest(&mut conn).expect("upgrade to v20");
        assert_eq!(count(&conn, "projects"), 1);
        assert_eq!(count(&conn, "kb_notes"), 1);

        conn.execute_batch(
            "INSERT INTO job_applications (id, company, role_title, status)
               VALUES ('a1', '字节', '后端研发', 'interview');
             INSERT INTO job_application_projects (application_id, project_id, variant_id)
               VALUES ('a1', 'p1', 'v1');
             INSERT INTO job_interview_rounds (id, application_id, round_name, note_id)
               VALUES ('r1', 'a1', '一面', 'n1');",
        )
        .expect("seed career");

        // 删除简历版本仅把 variant_id 置 NULL，不删投递项目关联
        exec(&conn, "DELETE FROM project_resume_variants WHERE id = 'v1'").expect("delete variant");
        let variant_id: Option<String> = conn
            .query_row(
                "SELECT variant_id FROM job_application_projects WHERE application_id = 'a1' AND project_id = 'p1'",
                [],
                |r| r.get(0),
            )
            .expect("binding survives");
        assert_eq!(variant_id, None);

        // 删除项目级联清理 job_application_projects
        exec(&conn, "DELETE FROM projects WHERE id = 'p1'").expect("delete project");
        assert_eq!(count(&conn, "job_application_projects"), 0);

        // 删除知识库笔记仅把 job_interview_rounds.note_id 置 NULL，保留面试轮次
        exec(&conn, "DELETE FROM kb_notes WHERE id = 'n1'").expect("delete note");
        let round_note_id: Option<String> = conn
            .query_row(
                "SELECT note_id FROM job_interview_rounds WHERE id = 'r1'",
                [],
                |r| r.get(0),
            )
            .expect("round survives");
        assert_eq!(round_note_id, None);

        // 重新绑定新笔记后删除投递：级联清理子表，但 kb_notes 里的面经完整保留
        conn.execute_batch(
            "INSERT INTO kb_notes (id, title, content_md) VALUES ('n2', '二面面经', '保留我');
             UPDATE job_interview_rounds SET note_id = 'n2' WHERE id = 'r1';",
        )
        .expect("rebind n2");
        exec(&conn, "DELETE FROM job_applications WHERE id = 'a1'").expect("delete app");
        assert_eq!(count(&conn, "job_interview_rounds"), 0);
        assert_eq!(count(&conn, "kb_notes"), 1);
    }

    #[test]
    fn migration_list_is_well_formed() {
        all().validate().expect("migrations must be valid");
    }
}
