//! 全文索引同步：把实体写入 `search_fts`，供 `SearchService` 检索。
//!
//! 所有函数都接收调用方的 [`Transaction`]，因此索引更新与业务写入同生共死：
//! 调用方提交则一起生效，回滚则一起消失，不会出现"业务数据已改、索引还是旧的"的漂移。

use rusqlite::{Transaction, params};

use crate::domain::error::AppResult;

/// 可被检索的实体类型，取值与 `search_fts.entity_type` 一一对应。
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
}

impl EntityType {
    /// 写入 `search_fts.entity_type` 的字符串。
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
    pub body: &'a str,
}

/// 维护 `search_fts` 的静态入口。无状态，全部操作都发生在调用方的事务内。
pub struct SearchIndexer;

impl SearchIndexer {
    /// 插入或替换一个实体的索引行。
    pub fn upsert(tx: &Transaction<'_>, doc: SearchDoc<'_>) -> AppResult<()> {
        Self::delete(tx, doc.entity_type, doc.entity_id)?;
        tx.execute(
            "INSERT INTO search_fts (entity_type, entity_id, project_id, title, body)
             VALUES (?1, ?2, ?3, ?4, ?5)",
            params![
                doc.entity_type.as_str(),
                doc.entity_id,
                doc.project_id,
                doc.title,
                doc.body
            ],
        )?;
        Ok(())
    }

    /// 删除一个实体的索引行；实体本就不在索引中时什么都不做。
    pub fn delete(tx: &Transaction<'_>, entity_type: EntityType, entity_id: &str) -> AppResult<()> {
        tx.execute(
            "DELETE FROM search_fts WHERE entity_type = ?1 AND entity_id = ?2",
            params![entity_type.as_str(), entity_id],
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
            body,
        }
    }

    /// 对索引执行一次短语查询，返回命中的实体 id。
    fn hits(conn: &Connection, phrase: &str) -> Vec<String> {
        let mut stmt = conn
            .prepare(
                "SELECT entity_id FROM search_fts WHERE search_fts MATCH ?1 ORDER BY entity_id",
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
                "SELECT count(*) FROM search_fts WHERE entity_type = 'project' AND entity_id = 'p1'",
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
