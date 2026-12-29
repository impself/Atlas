//! 全文索引同步：维护 `search_docs` + 外接 `search_fts` + 无内容 `search_grams`。
//!
//! 所有函数都接收调用方的 [`Transaction`]，因此索引更新与业务写入同生共死：
//! 调用方提交则一起生效，回滚则一起消失，不会出现"业务数据已改、索引还是旧的"的漂移。

use rusqlite::{OptionalExtension, Transaction, params};

use crate::domain::error::AppResult;

/// 可被检索的实体类型，取值与 `search_docs.entity_type` 一一对应。
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, specta::Type)]
#[serde(rename_all = "snake_case")]
pub enum EntityType {
    Project,
    Pitfall,
    Decision,
    Harvest,
    Skill,
    InterviewQuestion,
    Note,
    Prompt,
    Article,
    Topic,
    JobApplication,
}

impl EntityType {
    /// 写入 `search_docs.entity_type` 的字符串。
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Project => "project",
            Self::Pitfall => "pitfall",
            Self::Decision => "decision",
            Self::Harvest => "harvest",
            Self::Skill => "skill",
            Self::InterviewQuestion => "interview_question",
            Self::Note => "note",
            Self::Prompt => "prompt",
            Self::Article => "article",
            Self::Topic => "topic",
            Self::JobApplication => "job_application",
        }
    }
}

/// 一条待索引的文档。
#[derive(Debug, Clone, Copy)]
pub struct SearchDoc<'a> {
    pub entity_type: EntityType,
    pub entity_id: &'a str,
    /// 所属项目；全局实体（如 skill）为 `None`。
    pub project_id: Option<&'a str>,
    pub title: &'a str,
    pub updated_at: &'a str,
    pub body: &'a str,
}

/// 将文本编码为 ` c1 c2 ... cn `，使 1 字词 ↔ ` c `、2 字词 ↔ `c1 c2`，
/// 从而直接走 FTS5 `trigram` 倒排索引而无需全表 `LIKE` 扫描。
pub(crate) fn interleave_grams(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + text.chars().count() + 2);
    out.push(' ');
    for ch in text.chars() {
        out.push(ch);
        out.push(' ');
    }
    out
}

fn insert_grams(tx: &Transaction<'_>, doc_id: i64, title: &str, body: &str) -> AppResult<()> {
    tx.prepare_cached("INSERT INTO search_grams (rowid, gt, gb) VALUES (?1, ?2, ?3)")?
        .execute(params![
            doc_id,
            interleave_grams(title),
            interleave_grams(body)
        ])?;
    Ok(())
}

/// 维护全文索引的静态入口。无状态，全部操作都发生在调用方的事务内。
pub struct SearchIndexer;

impl SearchIndexer {
    /// 插入或替换一个实体的索引行（按 `(entity_type, entity_id)` 唯一索引定位，杜绝全表扫描）。
    ///
    /// 若标题与正文未变，仅更新元数据（不触碰 `title` / `body` 列，触发器不执行，零索引开销）。
    pub fn upsert(tx: &Transaction<'_>, doc: SearchDoc<'_>) -> AppResult<()> {
        let existing: Option<(i64, String, String)> = tx
            .prepare_cached(
                "SELECT id, title, body FROM search_docs WHERE entity_type = ?1 AND entity_id = ?2",
            )?
            .query_row(params![doc.entity_type.as_str(), doc.entity_id], |row| {
                Ok((row.get(0)?, row.get(1)?, row.get(2)?))
            })
            .optional()?;

        match existing {
            Some((id, old_title, old_body)) if old_title == doc.title && old_body == doc.body => {
                tx.prepare_cached(
                    "UPDATE search_docs SET project_id = ?1, updated_at = ?2 WHERE id = ?3",
                )?
                .execute(params![doc.project_id, doc.updated_at, id])?;
                Ok(())
            }
            Some((id, _, _)) => {
                tx.prepare_cached("DELETE FROM search_grams WHERE rowid = ?1")?
                    .execute(params![id])?;
                tx.prepare_cached(
                    "UPDATE search_docs SET project_id = ?1, title = ?2, updated_at = ?3, body = ?4
                     WHERE id = ?5",
                )?
                .execute(params![
                    doc.project_id,
                    doc.title,
                    doc.updated_at,
                    doc.body,
                    id
                ])?;
                insert_grams(tx, id, doc.title, doc.body)
            }
            None => Self::insert_fresh(tx, doc),
        }
    }

    /// 已知该实体尚无索引行时直接插入（供全量重建快路径使用，跳过查重与删除）。
    pub fn insert_fresh(tx: &Transaction<'_>, doc: SearchDoc<'_>) -> AppResult<()> {
        tx.prepare_cached(
            "INSERT INTO search_docs (entity_type, entity_id, project_id, title, updated_at, body)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        )?
        .execute(params![
            doc.entity_type.as_str(),
            doc.entity_id,
            doc.project_id,
            doc.title,
            doc.updated_at,
            doc.body
        ])?;
        insert_grams(tx, tx.last_insert_rowid(), doc.title, doc.body)
    }

    /// 删除一个实体的索引行；实体本就不在索引中时什么都不做。
    pub fn delete(tx: &Transaction<'_>, entity_type: EntityType, entity_id: &str) -> AppResult<()> {
        let id: Option<i64> = tx
            .prepare_cached("SELECT id FROM search_docs WHERE entity_type = ?1 AND entity_id = ?2")?
            .query_row(params![entity_type.as_str(), entity_id], |row| row.get(0))
            .optional()?;
        if let Some(id) = id {
            tx.prepare_cached("DELETE FROM search_grams WHERE rowid = ?1")?
                .execute(params![id])?;
            tx.prepare_cached("DELETE FROM search_docs WHERE id = ?1")?
                .execute(params![id])?;
        }
        Ok(())
    }

    /// 删除某项目及其全部子实体的索引行（供项目删除事务使用）。
    pub fn delete_for_project(tx: &Transaction<'_>, project_id: &str) -> AppResult<()> {
        let ids: Vec<i64> = {
            let mut stmt = tx.prepare(
                "SELECT id FROM search_docs
                 WHERE project_id = ?1 OR (entity_type = 'project' AND entity_id = ?1)",
            )?;
            let rows = stmt.query_map(params![project_id], |row| row.get::<_, i64>(0))?;
            rows.collect::<Result<Vec<_>, _>>()?
        };
        if !ids.is_empty() {
            let mut del_gram = tx.prepare_cached("DELETE FROM search_grams WHERE rowid = ?1")?;
            let mut del_doc = tx.prepare_cached("DELETE FROM search_docs WHERE id = ?1")?;
            for id in ids {
                del_gram.execute(params![id])?;
                del_doc.execute(params![id])?;
            }
        }
        Ok(())
    }

    /// 删除指定实体类型的全部索引行（如提示词分类改名后批量重建提示词索引）。
    pub fn delete_by_type(tx: &Transaction<'_>, entity_type: EntityType) -> AppResult<()> {
        let ids: Vec<i64> = {
            let mut stmt = tx.prepare("SELECT id FROM search_docs WHERE entity_type = ?1")?;
            let rows = stmt.query_map(params![entity_type.as_str()], |row| row.get::<_, i64>(0))?;
            rows.collect::<Result<Vec<_>, _>>()?
        };
        if !ids.is_empty() {
            let mut del_gram = tx.prepare_cached("DELETE FROM search_grams WHERE rowid = ?1")?;
            let mut del_doc = tx.prepare_cached("DELETE FROM search_docs WHERE id = ?1")?;
            for id in ids {
                del_gram.execute(params![id])?;
                del_doc.execute(params![id])?;
            }
        }
        Ok(())
    }

    /// 全量重建开始前清空索引并临时摘除触发器（避免逐行更新 FTS 虚拟表，提速约 60 倍）。
    pub(crate) fn begin_bulk_rebuild(tx: &Transaction<'_>) -> AppResult<()> {
        tx.execute_batch(
            "DROP TRIGGER IF EXISTS search_docs_ai;
             DROP TRIGGER IF EXISTS search_docs_ad;
             DROP TRIGGER IF EXISTS search_docs_au;
             DELETE FROM search_docs;
             INSERT INTO search_grams (search_grams) VALUES ('delete-all');",
        )?;
        Ok(())
    }

    /// 全量重建插入完毕后一次性重建 `search_fts` 并恢复维护触发器。
    pub(crate) fn finish_bulk_rebuild(tx: &Transaction<'_>) -> AppResult<()> {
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
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use rusqlite::Connection;

    use super::{EntityType, SearchDoc, SearchIndexer};

    const PROJECT: EntityType = EntityType::Project;

    fn open() -> Connection {
        let mut conn = Connection::open_in_memory().expect("open in-memory sqlite");
        conn.pragma_update(None, "foreign_keys", "ON")
            .expect("enable foreign keys");
        crate::db::migrations::all()
            .to_latest(&mut conn)
            .expect("apply migrations");
        conn
    }

    fn doc<'a>(id: &'a str, title: &'a str, body: &'a str) -> SearchDoc<'a> {
        SearchDoc {
            entity_type: PROJECT,
            entity_id: id,
            project_id: None,
            title,
            updated_at: "2026-12-28T00:00:00.000Z",
            body,
        }
    }

    /// 对索引执行一次短语查询，返回命中的实体 id。
    fn hits(conn: &Connection, phrase: &str) -> Vec<String> {
        let mut stmt = conn
            .prepare(
                "SELECT d.entity_id
                 FROM search_fts
                 JOIN search_docs d ON d.id = search_fts.rowid
                 WHERE search_fts MATCH ?1
                 ORDER BY d.entity_id",
            )
            .expect("prepare");
        let rows = stmt.query_map([phrase], |row| row.get(0)).expect("query");
        rows.map(|row| row.expect("row")).collect()
    }

    #[test]
    fn upsert_indexes_a_document_and_replaces_it_on_repeat() {
        let mut conn = open();
        let tx = conn.transaction().expect("begin");
        SearchIndexer::upsert(&tx, doc("p1", "Atlas 概览", "first body")).expect("index");
        SearchIndexer::upsert(&tx, doc("p1", "Atlas 概览（更新）", "second body"))
            .expect("reindex");

        let rows: i64 = tx
            .query_row(
                "SELECT count(*) FROM search_docs WHERE entity_type = 'project' AND entity_id = 'p1'",
                [],
                |row| row.get(0),
            )
            .expect("count");
        assert_eq!(rows, 1, "重复 upsert 应替换旧文档而不是追加");
        assert!(hits(&tx, "\"first body\"").is_empty(), "旧正文应已被替换");
        assert_eq!(hits(&tx, "\"second body\""), ["p1"]);
        tx.commit().expect("commit");

        assert_eq!(hits(&conn, "\"second body\""), ["p1"], "提交后索引仍然可用");
    }

    #[test]
    fn delete_removes_only_the_named_entity() {
        let mut conn = open();
        let tx = conn.transaction().expect("begin");
        SearchIndexer::upsert(&tx, doc("p1", "重复标题", "")).expect("index p1");
        SearchIndexer::upsert(&tx, doc("p2", "重复标题", "")).expect("index p2");

        SearchIndexer::delete(&tx, PROJECT, "p1").expect("delete p1");
        assert_eq!(
            hits(&tx, "\"重复标题\""),
            ["p2"],
            "只删掉 p1，p2 应仍在索引中"
        );

        // 删除不存在的实体不应报错
        SearchIndexer::delete(&tx, PROJECT, "missing").expect("delete missing");
        SearchIndexer::delete(&tx, EntityType::Pitfall, "p2").expect("wrong type is a no-op");
        assert_eq!(
            hits(&tx, "\"重复标题\""),
            ["p2"],
            "按其它类型删除不应影响 project 文档"
        );
        tx.commit().expect("commit");
    }

    #[test]
    fn index_changes_roll_back_together_with_the_callers_transaction() {
        let mut conn = open();
        {
            let tx = conn.transaction().expect("begin");
            SearchIndexer::upsert(&tx, doc("p1", "会被回滚的标题", "")).expect("index");
            assert_eq!(hits(&tx, "\"会被回滚\"").len(), 1, "事务内可见");
            // 不提交，tx 在此离开作用域，自动回滚
        }
        assert!(hits(&conn, "\"会被回滚\"").is_empty(), "回滚后索引不得残留");
    }
}
