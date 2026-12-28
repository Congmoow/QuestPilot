use std::path::Path;

use qp_store::SqliteStore;
use sqlx::sqlite::SqliteConnectOptions;
use sqlx::{ConnectOptions, Connection, Executor, SqliteConnection};
use tempfile::tempdir;

const V1: &str = include_str!("../fixtures/v1_9_1.sql");
const RENAME_BANKS: &str = "ALTER TABLE question_banks RENAME TO _v1_question_banks;";
const RENAME_REST: &str = "
    ALTER TABLE questions RENAME TO _v1_questions;
    ALTER TABLE practice_records RENAME TO _v1_practice_records;
    ALTER TABLE wrong_book RENAME TO _v1_wrong_book;
    ALTER TABLE chat_history RENAME TO _v1_chat_history;
    DROP INDEX idx_questions_bank_id;
    DROP INDEX idx_questions_type;
    DROP INDEX idx_questions_content;
    DROP INDEX idx_wrong_book_bank_id;
    DROP INDEX idx_wrong_book_last_wrong_at;
    DROP INDEX idx_practice_bank_id;
    DROP INDEX idx_chat_history_updated;";

async fn connection(path: &Path) -> SqliteConnection {
    SqliteConnectOptions::new()
        .filename(path)
        .create_if_missing(true)
        .connect()
        .await
        .unwrap()
}

async fn interrupted(path: &Path, with_v2: bool) -> SqliteConnection {
    let mut conn = connection(path).await;
    conn.execute(V1).await.unwrap();
    conn.execute(RENAME_BANKS).await.unwrap();
    conn.execute(RENAME_REST).await.unwrap();
    if with_v2 {
        sqlx::migrate!("./migrations").run(&mut conn).await.unwrap();
    }
    conn
}

async fn assert_upgraded_once(path: &Path) {
    for first in [true, false] {
        let store = SqliteStore::open(path).await.unwrap();
        assert_eq!(store.health().migrated_from_v1, first);
        assert_eq!(store.health().backup_path.is_some(), first);
        let banks = store.ports().banks.list_all().await.unwrap();
        assert_eq!(banks.len(), 1);
        assert_eq!((banks[0].id, banks[0].question_count), (10, 1));
        let row: (i64, i64, i64, i64, i64, i64, i64) = sqlx::query_as(
            "SELECT (SELECT count(*) FROM practice_sessions WHERE id = 20),
                    (SELECT count(*) FROM review_states WHERE question_id = 101),
                    (SELECT count(*) FROM attempts WHERE question_id = 101),
                    (SELECT count(*) FROM chat_threads WHERE id = 30),
                    (SELECT count(*) FROM question_revisions WHERE question_id = 101),
                    (SELECT count(*) FROM operation_logs WHERE action = '数据库升级'),
                    (SELECT count(*) FROM sqlite_master WHERE name GLOB '_v1_*')",
        )
        .fetch_one(store.pool())
        .await
        .unwrap();
        assert_eq!(row, (1, 1, 1, 1, 1, 1, 0));
        store.close().await;
    }
}

#[tokio::test]
async fn late_failure_rolls_back_schema_and_rows_and_backup_remains_readable() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("upgrade.db");
    let mut conn = connection(&path).await;
    conn.execute(V1).await.unwrap();
    // 在数据复制、旧表清理之后故意让最后的日志写入失败。
    conn.execute(
        "CREATE TRIGGER inject_failure BEFORE INSERT ON operation_logs
                    WHEN NEW.action = '数据库升级'
                    BEGIN SELECT RAISE(ABORT, 'test-only write failure'); END;",
    )
    .await
    .unwrap();
    conn.close().await.unwrap();

    let err = SqliteStore::open(&path).await.err().unwrap();
    assert!(err.to_string().contains("test-only write failure"), "{err}");
    let mut conn = connection(&path).await;
    let tables: Vec<String> = sqlx::query_scalar(
        "SELECT name FROM sqlite_master WHERE type='table' AND
         (name IN ('question_banks','banks','_sqlx_migrations') OR name GLOB '_v1_*')",
    )
    .fetch_all(&mut conn)
    .await
    .unwrap();
    assert_eq!(tables, ["question_banks"]);
    let backup = std::fs::read_dir(dir.path().join("backups"))
        .unwrap()
        .next()
        .unwrap()
        .unwrap()
        .path();
    let mut original = connection(&backup).await;
    let name: String = sqlx::query_scalar("SELECT name FROM question_banks WHERE id = 10")
        .fetch_one(&mut original)
        .await
        .unwrap();
    assert_eq!(name, "升级验收题库");
    original.close().await.unwrap();
    conn.execute("DROP TRIGGER inject_failure").await.unwrap();
    conn.close().await.unwrap();
    assert_upgraded_once(&path).await;
    assert!(backup.is_file());
}

#[tokio::test]
async fn resumes_after_partial_rename_without_skipping_the_other_old_tables() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("partial.db");
    let mut conn = connection(&path).await;
    conn.execute(V1).await.unwrap();
    conn.execute(RENAME_BANKS).await.unwrap();
    conn.close().await.unwrap();
    assert_upgraded_once(&path).await;
}

#[tokio::test]
async fn resumes_after_rename_or_after_v2_schema_creation() {
    for with_v2 in [false, true] {
        let dir = tempdir().unwrap();
        let path = dir.path().join("interrupted.db");
        interrupted(&path, with_v2).await.close().await.unwrap();
        assert_upgraded_once(&path).await;
    }
}

#[tokio::test]
async fn two_startups_only_upgrade_once_and_the_backup_can_be_restored() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("first-run.db");
    let mut conn = connection(&path).await;
    conn.execute("PRAGMA journal_mode=WAL").await.unwrap();
    conn.execute(V1).await.unwrap();
    conn.close().await.unwrap();

    let (left, right) =
        tokio::try_join!(SqliteStore::open(&path), SqliteStore::open(&path)).unwrap();
    assert_ne!(
        left.health().migrated_from_v1,
        right.health().migrated_from_v1
    );
    let backup = left
        .health()
        .backup_path
        .as_ref()
        .or(right.health().backup_path.as_ref())
        .unwrap();
    for db in [&left, &right] {
        let banks = db.ports().banks.list_all().await.unwrap();
        assert_eq!((banks.len(), banks[0].question_count), (1, 1));
        db.close().await;
    }
    assert_eq!(
        std::fs::read_dir(dir.path().join("backups"))
            .unwrap()
            .count(),
        1
    );
    let restored = dir.path().join("restored.db");
    std::fs::copy(backup, &restored).unwrap();
    assert_upgraded_once(&restored).await;
}

#[tokio::test]
async fn unlinked_questions_and_practice_cannot_disappear_in_a_successful_upgrade() {
    for table in ["questions", "practice_records"] {
        let dir = tempdir().unwrap();
        let path = dir.path().join("missing-bank.db");
        let mut conn = connection(&path).await;
        conn.execute(V1).await.unwrap();
        let sql = format!("PRAGMA foreign_keys=OFF; UPDATE {table} SET bank_id=99;");
        conn.execute(sql.as_str()).await.unwrap();
        conn.close().await.unwrap();

        let error = SqliteStore::open(&path)
            .await
            .err()
            .expect("旧记录不能被静默丢弃");
        assert!(error.to_string().contains("FOREIGN KEY"), "{error}");
        let mut conn = connection(&path).await;
        let bank: i64 = sqlx::query_scalar(&format!("SELECT bank_id FROM {table}"))
            .fetch_one(&mut conn)
            .await
            .unwrap();
        assert_eq!(bank, 99);
        conn.close().await.unwrap();
    }
}

#[tokio::test]
async fn failed_foreign_key_check_does_not_commit_a_partial_upgrade() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("invalid.db");
    let mut conn = connection(&path).await;
    conn.execute(V1).await.unwrap();
    conn.execute(
        "PRAGMA foreign_keys=OFF;
        CREATE TABLE extra_records (id INTEGER REFERENCES settings(key));
        INSERT INTO extra_records VALUES (999);",
    )
    .await
    .unwrap();
    conn.close().await.unwrap();
    let error = SqliteStore::open(&path)
        .await
        .err()
        .expect("完整性检查失败应回滚");
    assert!(error.to_string().contains("外键"), "{error}");
    let mut conn = connection(&path).await;
    let count: i64 = sqlx::query_scalar("SELECT count(*) FROM question_banks")
        .fetch_one(&mut conn)
        .await
        .unwrap();
    assert_eq!(count, 1);
    conn.close().await.unwrap();
}

#[tokio::test]
async fn interrupted_target_cannot_be_overwritten_by_another_candidate() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("interrupted.db");
    let mut conn = interrupted(&path, false).await;
    conn.execute("DELETE FROM settings; DELETE FROM drafts;")
        .await
        .unwrap();
    conn.close().await.unwrap();
    let other = dir.path().join("unrelated.db");
    let mut conn = connection(&other).await;
    conn.execute(
        "CREATE TABLE settings(key TEXT PRIMARY KEY, value TEXT NOT NULL);
                  INSERT INTO settings VALUES('other', 'other');",
    )
    .await
    .unwrap();
    conn.close().await.unwrap();

    let store = SqliteStore::open_with_legacy_candidates(&path, &[other])
        .await
        .unwrap();
    let banks = store.ports().banks.list_all().await.unwrap();
    assert_eq!(banks.len(), 1);
    assert_eq!(banks[0].id, 10);
    store.close().await;
}

#[tokio::test]
async fn refuses_ambiguous_generations_without_changing_either() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("conflict.db");
    let mut conn = interrupted(&path, true).await;
    conn.execute("INSERT INTO banks(id,name) VALUES(10,'新题库')")
        .await
        .unwrap();
    conn.close().await.unwrap();

    let error = SqliteStore::open(&path)
        .await
        .err()
        .expect("不可静默忽略冲突");
    assert!(error.to_string().contains("备份"), "{error}");
    let mut conn = connection(&path).await;
    let row: (String,String) = sqlx::query_as(
        "SELECT (SELECT name FROM banks WHERE id=10), (SELECT name FROM _v1_question_banks WHERE id=10)"
    ).fetch_one(&mut conn).await.unwrap();
    assert_eq!(row, ("新题库".into(), "升级验收题库".into()));
    conn.close().await.unwrap();
}
