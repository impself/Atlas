//! 版本化 SQL 迁移的单一入口。
//!
//! 约定：表结构只能通过**新增**下一个版本号的脚本演进，已合入的脚本严禁回头修改。
//! 新脚本在 [`all`] 的列表末尾登记即可，列表顺序即版本号顺序。
//! `rusqlite_migration` 把当前版本记在 SQLite 的 `user_version` 里，并保证每个迁移在事务中执行。

use rusqlite_migration::{M, Migrations};

/// 当前最新迁移版本号，供 `Db::open` 与备份/归档校验共用单一真源。
pub const LATEST_VERSION: usize = 13;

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
    fn migration_list_is_well_formed() {
        all().validate().expect("migrations must be valid");
    }
}
