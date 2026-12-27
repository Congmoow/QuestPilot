use std::fs;
use std::sync::Arc;

use qp_app::{AppServices, SecretStore};
use qp_domain::{
    ApiConfig, CreateQuestionBankInput, CreateQuestionInput, PracticeRecordInput,
    WrongBookPracticeResult,
};
use qp_store::{InMemorySecretStore, SqliteStore};
use serde_json::json;
use sqlx::sqlite::SqliteConnectOptions;
use sqlx::{ConnectOptions, Connection, Executor};
use tempfile::TempDir;

#[tokio::test]
async fn upgrades_v1_9_database_with_automatic_backup_and_scrubs_plaintext_key() {
    let dir = TempDir::new().unwrap();
    let db_path = dir.path().join("questpilot.db");

    // 1. 构造真实的 v1.9.1 旧表结构与测试数据（含孤儿错题和明文 API Key）
    {
        let opts = SqliteConnectOptions::new()
            .filename(&db_path)
            .create_if_missing(true);
        let mut conn = opts.connect().await.unwrap();
        conn.execute(
            "
            CREATE TABLE schema_migrations (version INTEGER PRIMARY KEY, name TEXT NOT NULL, applied_at DATETIME DEFAULT CURRENT_TIMESTAMP);
            CREATE TABLE question_banks (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL, description TEXT, created_at DATETIME DEFAULT CURRENT_TIMESTAMP, updated_at DATETIME DEFAULT CURRENT_TIMESTAMP);
            CREATE TABLE questions (id INTEGER PRIMARY KEY AUTOINCREMENT, bank_id INTEGER NOT NULL, type TEXT NOT NULL, content TEXT NOT NULL, options TEXT, answer TEXT NOT NULL, analysis TEXT, created_at DATETIME DEFAULT CURRENT_TIMESTAMP, updated_at DATETIME DEFAULT CURRENT_TIMESTAMP);
            CREATE TABLE practice_records (id INTEGER PRIMARY KEY AUTOINCREMENT, bank_id INTEGER NOT NULL, total INTEGER NOT NULL, correct INTEGER NOT NULL, wrong INTEGER NOT NULL, accuracy INTEGER NOT NULL, created_at DATETIME DEFAULT CURRENT_TIMESTAMP);
            CREATE TABLE wrong_book (question_id INTEGER PRIMARY KEY, bank_id INTEGER NOT NULL, wrong_count INTEGER NOT NULL DEFAULT 0, correct_count INTEGER NOT NULL DEFAULT 0, added_at DATETIME DEFAULT CURRENT_TIMESTAMP, last_wrong_at DATETIME DEFAULT CURRENT_TIMESTAMP);
            CREATE TABLE settings (key TEXT PRIMARY KEY, value TEXT NOT NULL);
            CREATE TABLE drafts (id INTEGER PRIMARY KEY CHECK (id = 1), data TEXT NOT NULL, saved_at DATETIME DEFAULT CURRENT_TIMESTAMP);
            CREATE TABLE operation_logs (id INTEGER PRIMARY KEY AUTOINCREMENT, action TEXT NOT NULL, detail TEXT, created_at DATETIME DEFAULT CURRENT_TIMESTAMP);
            CREATE TABLE ai_prompts (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL, content TEXT NOT NULL, is_default INTEGER NOT NULL DEFAULT 0, created_at DATETIME DEFAULT CURRENT_TIMESTAMP, updated_at DATETIME DEFAULT CURRENT_TIMESTAMP);
            CREATE TABLE chat_history (id INTEGER PRIMARY KEY AUTOINCREMENT, title TEXT NOT NULL, messages TEXT NOT NULL, prompt_id INTEGER, created_at DATETIME DEFAULT CURRENT_TIMESTAMP, updated_at DATETIME DEFAULT CURRENT_TIMESTAMP);

            CREATE INDEX idx_questions_bank_id ON questions(bank_id);
            CREATE INDEX idx_wrong_book_bank_id ON wrong_book(bank_id);

            INSERT INTO question_banks (id, name, description) VALUES (10, '计算机网络', '考研408');
            INSERT INTO questions (id, bank_id, type, content, options, answer, analysis)
              VALUES (101, 10, 'single', 'TCP 是哪一层协议？', '[{\"id\":\"A\",\"text\":\"传输层\"},{\"id\":\"B\",\"text\":\"网络层\"}]', 'A', '传输层');
            INSERT INTO questions (id, bank_id, type, content, options, answer, analysis)
              VALUES (102, 10, 'fill', 'HTTP 默认端口是 ___', NULL, '80', NULL);
            INSERT INTO practice_records (id, bank_id, total, correct, wrong, accuracy) VALUES (1, 10, 10, 8, 2, 80);
            INSERT INTO wrong_book (question_id, bank_id, wrong_count, correct_count) VALUES (101, 10, 3, 1);
            INSERT INTO wrong_book (question_id, bank_id, wrong_count, correct_count) VALUES (999, 10, 2, 0);
            INSERT INTO settings (key, value) VALUES ('ai_api_key', 'sk-legacy-plaintext-1234567890');
            INSERT INTO settings (key, value) VALUES ('theme', 'dark');
            INSERT INTO chat_history (id, title, messages) VALUES (5, '网络问答', '[{\"role\":\"user\",\"content\":\"hi\"}]');
            ",
        )
        .await
        .unwrap();
        conn.close().await.unwrap();
    }

    // 2. 用新版 SqliteStore 打开 -> 自动备份并无损升级
    let store = Arc::new(SqliteStore::open(&db_path).await.unwrap());
    let health = store.health();
    assert!(health.ok);
    assert!(health.migrated_from_v1);
    let backup = health.backup_path.as_ref().expect("必须生成迁移前备份");
    assert!(std::path::Path::new(backup).exists());

    let secrets = Arc::new(InMemorySecretStore::default());
    let app = AppServices::from_ports(store.ports(), secrets.clone());

    // 验证数据完整保留且孤儿错题被清理
    let banks = app.list_banks().await.unwrap();
    assert_eq!(banks.len(), 1);
    assert_eq!(banks[0].id, 10);
    assert_eq!(banks[0].question_count, 2);

    let q101 = app.get_question_by_id(101).await.unwrap().unwrap();
    assert_eq!(q101.answer, "A");
    assert_eq!(app.list_question_revisions(101).await.unwrap().len(), 1);

    let (wb_items, wb_total) = app.get_wrong_book_items(Some(10), 0, 20).await.unwrap();
    assert_eq!(wb_total, 1);
    assert_eq!(wb_items[0].question_id, 101);
    assert_eq!(wb_items[0].wrong_count, 3);

    let records = app.get_practice_records(10, Some(10)).await.unwrap();
    assert_eq!(records.len(), 1);
    assert_eq!(records[0].accuracy, 80);

    let chats = app.list_chat_history(Some(10)).await.unwrap();
    assert_eq!(chats.len(), 1);
    assert_eq!(chats[0].id, 5);

    // 3. 纯读 API 配置不产生副作用；显式迁移后才将历史明文密钥迁入 SecretStore 并清除 SQLite 明文
    let public_cfg = app.get_public_api_config().await.unwrap();
    assert!(public_cfg.has_api_key);
    assert_eq!(public_cfg.api_key, "");
    assert_eq!(secrets.read_api_key(), None);
    app.migrate_legacy_api_config_if_needed().await.unwrap();
    assert_eq!(
        secrets.read_api_key().as_deref(),
        Some("sk-legacy-plaintext-1234567890")
    );
    assert_eq!(
        store
            .ports()
            .settings
            .get_setting("ai_api_key")
            .await
            .unwrap(),
        None
    );

    // 4. 写入新密钥也不得在 SQLite 留明文
    app.set_api_config(ApiConfig {
        api_key: "sk-new-secret-9876543210".into(),
        api_url: "https://api.deepseek.com".into(),
        model_id: "deepseek-chat".into(),
        provider: "deepseek".into(),
    })
    .await
    .unwrap();
    assert_eq!(
        secrets.read_api_key().as_deref(),
        Some("sk-new-secret-9876543210")
    );
    assert_eq!(
        store
            .ports()
            .settings
            .get_setting("ai_api_key")
            .await
            .unwrap(),
        None
    );

    // 5. 二次打开幂等（不再触发迁移）
    drop(app);
    drop(store);
    let reopened = SqliteStore::open(&db_path).await.unwrap();
    assert!(!reopened.health().migrated_from_v1);
}

#[tokio::test]
async fn detects_corrupted_sqlite_file_on_open() {
    let dir = TempDir::new().unwrap();
    let db_path = dir.path().join("broken.db");
    fs::write(
        &db_path,
        b"this is definitely not a valid sqlite database file",
    )
    .unwrap();

    let err = SqliteStore::open(&db_path)
        .await
        .err()
        .expect("损坏数据库必须报错");
    let msg = err.to_string();
    assert!(
        msg.contains("体检") || msg.contains("SQLite") || msg.contains("损坏"),
        "unexpected error: {msg}"
    );
}

#[tokio::test]
async fn legacy_electron_candidate_discovery_and_backup_replace() {
    let dir = TempDir::new().unwrap();
    let app_data = dir.path();
    let target_path = app_data
        .join("com.questpilot.desktop")
        .join("questpilot.db");
    let legacy_path = app_data.join("QuestPilot").join("question-bank.db");

    // 准备一个有数据的 Electron 旧库和一个有数据的目标库
    let legacy_store = Arc::new(SqliteStore::open(&legacy_path).await.unwrap());
    let legacy_app = AppServices::from_ports(
        legacy_store.ports(),
        Arc::new(InMemorySecretStore::default()),
    );
    legacy_app
        .create_bank(CreateQuestionBankInput {
            name: "旧版题库".into(),
            description: None,
        })
        .await
        .unwrap();
    legacy_store.close().await;
    drop(legacy_app);
    drop(legacy_store);

    let target_store = Arc::new(SqliteStore::open(&target_path).await.unwrap());
    let target_app = AppServices::from_ports(
        target_store.ports(),
        Arc::new(InMemorySecretStore::default()),
    );
    target_app
        .create_bank(CreateQuestionBankInput {
            name: "当前题库".into(),
            description: None,
        })
        .await
        .unwrap();
    target_store.close().await;
    drop(target_app);
    drop(target_store);

    let candidates = qp_store::legacy_database_candidates(&target_path);
    let status = qp_store::legacy_database_status(&target_path, &candidates)
        .await
        .unwrap();
    assert_eq!(status.recommended_action, "requires_explicit_reset");

    let replaced = qp_store::replace_target_with_legacy_candidate(
        &target_path,
        &legacy_path,
        &candidates,
        "BACKUP_AND_REPLACE",
    )
    .await
    .unwrap();
    assert!(replaced.success);
    assert!(replaced.backup_path.as_ref().unwrap().exists());

    let after_store = Arc::new(SqliteStore::open(&target_path).await.unwrap());
    let after_app = AppServices::from_ports(
        after_store.ports(),
        Arc::new(InMemorySecretStore::default()),
    );
    let banks = after_app.list_banks().await.unwrap();
    assert_eq!(banks.len(), 1);
    assert_eq!(banks[0].name, "旧版题库");
}

#[tokio::test]
async fn legacy_auto_migration_includes_committed_wal_changes() {
    let dir = TempDir::new().unwrap();
    let legacy = dir.path().join("legacy.db");
    let target = dir.path().join("migrated.db");
    let writer = legacy_with_live_wal(&legacy).await;

    qp_store::migrate_legacy_database(&target, std::slice::from_ref(&legacy))
        .await
        .unwrap();

    assert_committed_legacy_setting(&target).await;
    writer.close().await.unwrap();
}

#[tokio::test]
async fn legacy_replacement_rejects_busy_target_without_removing_its_wal() {
    let dir = TempDir::new().unwrap();
    let legacy = dir.path().join("legacy.db");
    let target = dir.path().join("target.db");
    let source = legacy_with_live_wal(&legacy).await;
    let writer = legacy_with_live_wal(&target).await;

    let error = qp_store::replace_target_with_legacy_candidate(
        &target,
        &legacy,
        std::slice::from_ref(&legacy),
        "BACKUP_AND_REPLACE",
    )
    .await
    .unwrap_err();

    assert!(error.to_string().contains("正在使用"), "{error}");
    assert_committed_legacy_setting(&target).await;
    assert!(!fs::read_dir(dir.path()).unwrap().any(|entry| {
        entry
            .unwrap()
            .file_name()
            .to_string_lossy()
            .ends_with(".tmp")
    }));
    writer.close().await.unwrap();
    source.close().await.unwrap();
}

#[tokio::test]
async fn legacy_replacement_preserves_uncheckpointed_target_in_backup() {
    let dir = TempDir::new().unwrap();
    let legacy = dir.path().join("legacy.db");
    let original = dir.path().join("original.db");
    let target = dir.path().join("target.db");
    let writer = legacy_with_live_wal(&original).await;
    // 模拟异常退出后，目标库已没有连接，但最后一次提交仍在 WAL 中。
    fs::copy(&original, &target).unwrap();
    fs::copy(
        original.with_extension("db-wal"),
        target.with_extension("db-wal"),
    )
    .unwrap();
    writer.close().await.unwrap();
    let mut source = legacy_with_live_wal(&legacy).await;
    source
        .execute("ROLLBACK; UPDATE settings SET value = 'replacement'")
        .await
        .unwrap();
    source.close().await.unwrap();

    let result = qp_store::replace_target_with_legacy_candidate(
        &target,
        &legacy,
        std::slice::from_ref(&legacy),
        "BACKUP_AND_REPLACE",
    )
    .await
    .unwrap();

    assert_committed_legacy_setting(&result.backup_path.unwrap()).await;
}

#[tokio::test]
async fn legacy_replacement_includes_committed_wal_changes() {
    let dir = TempDir::new().unwrap();
    let legacy = dir.path().join("legacy.db");
    let target = dir.path().join("target.db");
    let writer = legacy_with_live_wal(&legacy).await;
    let existing = SqliteStore::open(&target).await.unwrap();
    existing.close().await;

    let result = qp_store::replace_target_with_legacy_candidate(
        &target,
        &legacy,
        std::slice::from_ref(&legacy),
        "BACKUP_AND_REPLACE",
    )
    .await
    .unwrap();

    assert!(result.backup_path.unwrap().is_file());
    assert_committed_legacy_setting(&target).await;
    writer.close().await.unwrap();
}

async fn legacy_with_live_wal(path: &std::path::Path) -> sqlx::SqliteConnection {
    let mut writer = SqliteConnectOptions::new()
        .filename(path)
        .create_if_missing(true)
        .journal_mode(sqlx::sqlite::SqliteJournalMode::Wal)
        .connect()
        .await
        .unwrap();
    // 主文件中只有表结构，已提交的设置仍在 WAL，后续更改尚未提交。
    writer
        .execute(
            "PRAGMA wal_autocheckpoint = 0;
             CREATE TABLE settings (key TEXT PRIMARY KEY, value TEXT NOT NULL);
             PRAGMA wal_checkpoint(TRUNCATE);
             INSERT INTO settings VALUES ('marker', 'committed');
             BEGIN;
             UPDATE settings SET value = 'pending' WHERE key = 'marker';",
        )
        .await
        .unwrap();
    writer
}

async fn assert_committed_legacy_setting(path: &std::path::Path) {
    let mut reader = SqliteConnectOptions::new()
        .filename(path)
        .read_only(true)
        .connect()
        .await
        .unwrap();
    let marker: Option<String> =
        sqlx::query_scalar("SELECT value FROM settings WHERE key = 'marker'")
            .fetch_optional(&mut reader)
            .await
            .unwrap();
    reader.close().await.unwrap();
    assert_eq!(marker.as_deref(), Some("committed"));
}

#[tokio::test]
async fn broadcast_change_feed_delivers_committed_batches_in_order() {
    let store = Arc::new(SqliteStore::open_in_memory().await.unwrap());
    let mut rx = store.subscribe_changes();
    let app = AppServices::from_ports(store.ports(), Arc::new(InMemorySecretStore::default()));

    let bank = app
        .create_bank(CreateQuestionBankInput {
            name: "线性代数".into(),
            description: None,
        })
        .await
        .unwrap();

    let batch1 = tokio::time::timeout(std::time::Duration::from_secs(2), rx.recv())
        .await
        .expect("应在超时前收到题库变更批次")
        .unwrap();
    assert_eq!(batch1.events.len(), 1);
    assert_eq!(batch1.events[0].table_name, "banks");
    assert_eq!(batch1.events[0].pk, bank.id);
    assert_eq!(batch1.events[0].op, "insert");
    assert_eq!(batch1.latest_seq, batch1.events[0].seq);

    app.import_questions(
        bank.id,
        vec![
            CreateQuestionInput {
                r#type: "boolean".into(),
                content: "可逆矩阵行列式非零".into(),
                options: None,
                answer: "正确".into(),
                analysis: None,
            },
            CreateQuestionInput {
                r#type: "boolean".into(),
                content: "正交矩阵的转置等于逆矩阵".into(),
                options: None,
                answer: "正确".into(),
                analysis: None,
            },
        ],
    )
    .await
    .unwrap();

    let batch2 = tokio::time::timeout(std::time::Duration::from_secs(2), rx.recv())
        .await
        .expect("应在超时前收到批量导入变更批次")
        .unwrap();
    assert_eq!(batch2.events.len(), 2);
    assert!(batch2.events.iter().all(|e| e.table_name == "questions"));
    assert!(batch2.latest_seq > batch1.latest_seq);

    // 断线回放 list_changes_since 应与广播流序列号严格一致
    let replayed = app.list_changes_since(batch1.latest_seq, 50).await.unwrap();
    assert_eq!(replayed.len(), 2);
    assert_eq!(replayed.last().unwrap().seq, batch2.latest_seq);
}

struct FailingSecretStore;

impl SecretStore for FailingSecretStore {
    fn read_api_key(&self) -> Option<String> {
        None
    }

    fn write_api_key(&self, _key: &str) -> Result<(), qp_domain::DomainError> {
        Err(qp_domain::DomainError::SecretStore(
            "模拟系统凭据库不可用".into(),
        ))
    }

    fn delete_api_key(&self) -> Result<(), qp_domain::DomainError> {
        Ok(())
    }
}

#[tokio::test]
async fn secret_store_write_failure_never_persists_plaintext_api_key() {
    let store = Arc::new(SqliteStore::open_in_memory().await.unwrap());
    let app = AppServices::from_ports(store.ports(), Arc::new(FailingSecretStore));

    let err = app
        .set_api_config(ApiConfig {
            provider: "openai".into(),
            api_key: "sk-secret-must-not-hit-sqlite".into(),
            api_url: "https://api.openai.com/v1".into(),
            model_id: "gpt-4o".into(),
        })
        .await
        .unwrap_err();
    assert_eq!(err.code, qp_domain::ErrorCode::SecretStoreUnavailable);

    // 直接查询 SQLite settings 表，确认绝无明文 API Key 或半成品配置落盘
    let row: Option<(String,)> =
        sqlx::query_as("SELECT value FROM settings WHERE key = 'ai_api_key'")
            .fetch_optional(store.pool())
            .await
            .unwrap();
    assert!(row.is_none());
    let url_row: Option<(String,)> =
        sqlx::query_as("SELECT value FROM settings WHERE key = 'ai_api_url'")
            .fetch_optional(store.pool())
            .await
            .unwrap();
    assert!(url_row.is_none());
}

#[tokio::test]
async fn vacuum_snapshot_captures_live_wal_writes_and_passes_quick_check() {
    let dir = TempDir::new().unwrap();
    let db_path = dir.path().join("live.db");
    let snapshot_path = dir.path().join("backups").join("manual-snapshot.db");

    let store = Arc::new(SqliteStore::open(&db_path).await.unwrap());
    let app = AppServices::from_ports(store.ports(), Arc::new(InMemorySecretStore::default()));

    let bank = app
        .create_bank(CreateQuestionBankInput {
            name: "快照压测题库".into(),
            description: Some("验证 WAL 实时快照完整性".into()),
        })
        .await
        .unwrap();
    let q = app
        .create_question(
            bank.id,
            CreateQuestionInput {
                r#type: "boolean".into(),
                content: "VACUUM INTO 会在单一事务视图内生成自包含快照".into(),
                options: None,
                answer: "正确".into(),
                analysis: Some("不会遗漏未 checkpoint 的 WAL 页".into()),
            },
        )
        .await
        .unwrap();
    app.update_question(
        q.id,
        CreateQuestionInput {
            r#type: "boolean".into(),
            content: "VACUUM INTO 可在 WAL 模式下安全生成一致快照".into(),
            options: None,
            answer: "正确".into(),
            analysis: Some("已编辑产生第 2 条 revision".into()),
        },
    )
    .await
    .unwrap();
    app.set_locale("en".to_string()).await.unwrap();

    // 在线不关闭连接的情况下创建快照
    app.create_snapshot(snapshot_path.to_str().unwrap())
        .await
        .unwrap();
    assert!(snapshot_path.exists());

    // 独立打开快照文件并校验完整性与全部数据
    let snap_store = Arc::new(SqliteStore::open(&snapshot_path).await.unwrap());
    assert!(snap_store.health().ok);
    let snap_app =
        AppServices::from_ports(snap_store.ports(), Arc::new(InMemorySecretStore::default()));

    let banks = snap_app.list_banks().await.unwrap();
    assert_eq!(banks.len(), 1);
    assert_eq!(banks[0].question_count, 1);

    let revisions = snap_app.list_question_revisions(q.id).await.unwrap();
    assert_eq!(revisions.len(), 2);
    assert_eq!(snap_app.get_locale().await.unwrap(), "en");
}

#[tokio::test]
async fn concurrent_wal_reads_and_writes_never_hit_sqlite_busy() {
    let dir = TempDir::new().unwrap();
    let db_path = dir.path().join("concurrent.db");
    let store = Arc::new(SqliteStore::open(&db_path).await.unwrap());
    let app = Arc::new(AppServices::from_ports(
        store.ports(),
        Arc::new(InMemorySecretStore::default()),
    ));

    let bank = app
        .create_bank(CreateQuestionBankInput {
            name: "并发题库".into(),
            description: None,
        })
        .await
        .unwrap();

    let mut handles = Vec::new();
    for i in 0..12 {
        let app_w = app.clone();
        let bank_id = bank.id;
        handles.push(tokio::spawn(async move {
            app_w
                .create_question(
                    bank_id,
                    CreateQuestionInput {
                        r#type: "boolean".into(),
                        content: format!("并发写入题目 #{i}"),
                        options: None,
                        answer: "正确".into(),
                        analysis: None,
                    },
                )
                .await
                .unwrap();
        }));

        let app_r = app.clone();
        handles.push(tokio::spawn(async move {
            let _ = app_r.get_dashboard().await.unwrap();
            let _ = app_r
                .get_questions_paginated(bank_id, 0, 10, None)
                .await
                .unwrap();
        }));
    }

    for handle in handles {
        handle.await.unwrap();
    }

    let (_, total) = app
        .get_questions_paginated(bank.id, 0, 50, None)
        .await
        .unwrap();
    assert_eq!(total, 12);
    let banks = app.list_banks().await.unwrap();
    assert_eq!(banks[0].question_count, 12);
}

#[tokio::test]
async fn m6_local_semantic_dedup_and_similar_question_search() {
    let store = Arc::new(SqliteStore::open_in_memory().await.unwrap());
    let app = AppServices::from_ports(store.ports(), Arc::new(InMemorySecretStore::default()));

    let bank = app
        .create_bank(CreateQuestionBankInput {
            name: "操作系统".into(),
            description: None,
        })
        .await
        .unwrap();

    let q1 = app
        .create_question(
            bank.id,
            CreateQuestionInput {
                r#type: "short".into(),
                content: "请简述操作系统中进程与线程的核心区别和调度开销差异".into(),
                options: None,
                answer: "进程是资源分配的基本单位，线程是CPU调度的基本单位".into(),
                analysis: None,
            },
        )
        .await
        .unwrap();

    let q2 = app
        .create_question(
            bank.id,
            CreateQuestionInput {
                r#type: "short".into(),
                content: "简述操作系统里进程与线程的核心区别以及调度开销差异".into(),
                options: None,
                answer: "进程负责资源分配，线程负责CPU调度".into(),
                analysis: None,
            },
        )
        .await
        .unwrap();

    let q3 = app
        .create_question(
            bank.id,
            CreateQuestionInput {
                r#type: "boolean".into(),
                content: "光合作用在植物叶绿体中进行并释放氧气".into(),
                options: None,
                answer: "正确".into(),
                analysis: None,
            },
        )
        .await
        .unwrap();

    // 精确查重发现 0 组（措辞不同），但语义查重应精准检出 q1 与 q2
    let exact = app.find_duplicates(bank.id).await.unwrap();
    assert_eq!(exact.total_duplicate_count, 0);

    let semantic = app
        .find_semantic_duplicates(bank.id, Some(0.65))
        .await
        .unwrap();
    assert_eq!(semantic.groups.len(), 1);
    assert_eq!(semantic.groups[0].keep_id, q1.id);
    assert_eq!(semantic.groups[0].duplicate_ids, vec![q2.id]);

    // 相似题检索应把 q2 排在 q3 之前
    let similar = app.find_similar_questions(q1.id, Some(5)).await.unwrap();
    assert!(!similar.is_empty());
    assert_eq!(similar[0].question.id, q2.id);
    assert!(similar.iter().all(|s| s.question.id != q1.id));

    // 自然语言语义检索应命中生物题 q3
    let query_hits = app
        .search_questions_semantic(Some(bank.id), "叶绿体光合作用释放氧气".into(), Some(3))
        .await
        .unwrap();
    assert!(!query_hits.is_empty());
    assert_eq!(query_hits[0].question.id, q3.id);

    // 向量缓存表应已持久化 3 条记录
    let cached_count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM question_embeddings")
        .fetch_one(store.pool())
        .await
        .unwrap();
    assert_eq!(cached_count, 3);
}

#[tokio::test]
async fn ai_study_context_aggregates_banks_practice_wrong_book_and_rag_matches() {
    let store = Arc::new(SqliteStore::open_in_memory().await.unwrap());
    let app = AppServices::from_ports(store.ports(), Arc::new(InMemorySecretStore::default()));

    let net_bank = app
        .create_bank(CreateQuestionBankInput {
            name: "计算机网络精选题库".into(),
            description: Some("涵盖传输层与路由算法".into()),
        })
        .await
        .unwrap();
    let os_bank = app
        .create_bank(CreateQuestionBankInput {
            name: "操作系统核心题库".into(),
            description: None,
        })
        .await
        .unwrap();

    let q_tcp = app
        .create_question(
            net_bank.id,
            CreateQuestionInput {
                r#type: "single".into(),
                content: "TCP 三次握手建立连接时，客户端首次发送的报文标志位是什么？".into(),
                options: Some(serde_json::json!([
                    { "id": "A", "text": "SYN" },
                    { "id": "B", "text": "FIN" }
                ])),
                answer: "A".into(),
                analysis: Some("主动打开连接的一方先发送 SYN 同步报文段。".into()),
            },
        )
        .await
        .unwrap();
    let _q_os = app
        .create_question(
            os_bank.id,
            CreateQuestionInput {
                r#type: "short".into(),
                content: "简述操作系统死锁产生的四个必要条件。".into(),
                options: None,
                answer: "互斥、占有并等待、不可剥夺、循环等待".into(),
                analysis: None,
            },
        )
        .await
        .unwrap();

    // 写入练习记录、错题记录与知识点掌握度
    app.save_practice_record(PracticeRecordInput {
        bank_id: net_bank.id,
        total: 10,
        correct: 6,
        wrong: 4,
        accuracy: 60,
    })
    .await
    .unwrap();
    app.update_wrong_book_from_practice(
        &[WrongBookPracticeResult {
            question_id: q_tcp.id,
            bank_id: net_bank.id,
            is_correct: false,
        }],
        Some(3),
    )
    .await
    .unwrap();
    let kp = app
        .create_knowledge_point(net_bank.id, "传输层 TCP 握手".into(), None)
        .await
        .unwrap();
    app.link_question_knowledge_points(q_tcp.id, vec![kp.id])
        .await
        .unwrap();

    // 1. 全库上下文 + 语义查询应包含两个题库、练习正确率、错题样本与命中的 TCP 原题
    let full = app
        .build_ai_study_context(
            Some("帮我讲一下 TCP 三次握手相关的错题和做题情况"),
            &qp_app::AiChatContextOptions::default(),
        )
        .await
        .unwrap();
    assert!(full.summary.enabled);
    assert_eq!(full.summary.bank_count, 2);
    assert_eq!(full.summary.total_questions, 2);
    assert_eq!(full.summary.wrong_count, 1);
    assert!(full.summary.matched_question_count >= 1);
    assert!(full.summary.focused_bank_name.is_none());
    assert!(full.prompt_block.contains("计算机网络精选题库"));
    assert!(full.prompt_block.contains("操作系统核心题库"));
    assert!(full.prompt_block.contains("60%"));
    assert!(full.prompt_block.contains("传输层 TCP 握手"));
    assert!(full.prompt_block.contains(&format!("[题目#{}", q_tcp.id)));

    // 2. 聚焦单个题库时只统计该题库范围
    let scoped = app
        .build_ai_study_context(
            Some("总结本库核心考点"),
            &qp_app::AiChatContextOptions {
                enabled: true,
                bank_id: Some(os_bank.id),
                include_matched_questions: true,
                tools_enabled: None,
            },
        )
        .await
        .unwrap();
    assert_eq!(scoped.summary.bank_count, 1);
    assert_eq!(scoped.summary.total_questions, 1);
    assert_eq!(scoped.summary.wrong_count, 0);
    assert_eq!(
        scoped.summary.focused_bank_name.as_deref(),
        Some("操作系统核心题库")
    );
    assert!(scoped.prompt_block.contains("死锁产生的四个必要条件"));

    // 3. 自然语言简称提及单一题库时自动识别聚焦；同时提及多个题库时保留全库对比视角
    let auto_focused = app
        .build_ai_study_context(
            Some("帮我总结计算机网络有哪些错题"),
            &qp_app::AiChatContextOptions::default(),
        )
        .await
        .unwrap();
    assert_eq!(
        auto_focused.summary.focused_bank_name.as_deref(),
        Some("计算机网络精选题库")
    );
    assert_eq!(auto_focused.summary.bank_count, 1);

    let multi_bank_compare = app
        .build_ai_study_context(
            Some("计算机网络和操作系统哪个更薄弱？"),
            &qp_app::AiChatContextOptions::default(),
        )
        .await
        .unwrap();
    assert!(multi_bank_compare.summary.focused_bank_name.is_none());
    assert_eq!(multi_bank_compare.summary.bank_count, 2);

    // 4. 关闭上下文开关时返回空块
    let disabled = app
        .build_ai_study_context(
            Some("随便聊聊"),
            &qp_app::AiChatContextOptions {
                enabled: false,
                bank_id: None,
                include_matched_questions: false,
                tools_enabled: None,
            },
        )
        .await
        .unwrap();
    assert!(!disabled.summary.enabled);
    assert!(disabled.prompt_block.is_empty());
}

#[tokio::test]
async fn ai_hybrid_retrieval_fixes_id_lookup_option_indexing_generic_bank_hijack_and_tool_mode() {
    let store = Arc::new(SqliteStore::open_in_memory().await.unwrap());
    let app = AppServices::from_ports(store.ports(), Arc::new(InMemorySecretStore::default()));

    let test_bank = app
        .create_bank(CreateQuestionBankInput {
            name: "测试题库".into(),
            description: None,
        })
        .await
        .unwrap();
    let cv_bank = app
        .create_bank(CreateQuestionBankInput {
            name: "计算机视觉".into(),
            description: None,
        })
        .await
        .unwrap();
    let dl_bank = app
        .create_bank(CreateQuestionBankInput {
            name: "神经网络与深度学习_高华期末题".into(),
            description: None,
        })
        .await
        .unwrap();

    app.create_question(
        test_bank.id,
        CreateQuestionInput {
            r#type: "single".into(),
            content: "qq".into(),
            options: Some(serde_json::json!([
                { "id": "A", "text": "a" },
                { "id": "B", "text": "b" }
            ])),
            answer: "A".into(),
            analysis: None,
        },
    )
    .await
    .unwrap();

    // 选项含「双边滤波」、题干未出现且无解析
    let q_bilateral = app
        .create_question(
            cv_bank.id,
            CreateQuestionInput {
                r#type: "single".into(),
                content: "下列哪种滤波器在去噪的同时能较好地保持边缘信息？".into(),
                options: Some(serde_json::json!([
                    { "id": "A", "text": "均值滤波" },
                    { "id": "B", "text": "高斯滤波" },
                    { "id": "C", "text": "双边滤波" },
                    { "id": "D", "text": "方框滤波" }
                ])),
                answer: "C".into(),
                analysis: None,
            },
        )
        .await
        .unwrap();

    let q_overfit = app
        .create_question(
            dl_bank.id,
            CreateQuestionInput {
                r#type: "single".into(),
                content: "一个多层感知机在训练集准确率达到99%，但在测试集只有70%，这属于过拟合，哪种方法可防止过拟合？".into(),
                options: Some(serde_json::json!([
                    { "id": "A", "text": "使用 Dropout 或 L2 正则化" },
                    { "id": "B", "text": "继续增加网络层数" }
                ])),
                answer: "A".into(),
                analysis: Some("正则化和 Dropout 可限制模型复杂度，缓解过拟合。".into()),
            },
        )
        .await
        .unwrap();

    // 1. 「测试集」绝不可被「测试题库」劫持锁定范围，应准确召回过拟合原题
    let overfit_ctx = app
        .build_ai_study_context(
            Some("怎么防止模型在训练集表现很好但测试集很差"),
            &qp_app::AiChatContextOptions::default(),
        )
        .await
        .unwrap();
    assert!(
        overfit_ctx.summary.focused_bank_name.is_none(),
        "测试集不应触发测试题库误锁定: {:?}",
        overfit_ctx.summary.focused_bank_name
    );
    assert!(
        overfit_ctx
            .prompt_block
            .contains(&format!("[题目#{}", q_overfit.id))
    );

    // 2. 复合题库名中的 4 字以上非泛化子段「高华期末题」应可正确聚焦
    let segment_ctx = app
        .build_ai_study_context(
            Some("帮我梳理高华期末题的核心考点"),
            &qp_app::AiChatContextOptions::default(),
        )
        .await
        .unwrap();
    assert_eq!(
        segment_ctx.summary.focused_bank_name.as_deref(),
        Some("神经网络与深度学习_高华期末题")
    );

    // 3. 显式题号直查必须返回对应精确题目（相关度 1.0）
    let id_hits = app
        .search_questions_hybrid(
            None,
            format!("请详细讲解题目 #{} 和第{}题", q_bilateral.id, q_overfit.id),
            Some(5),
        )
        .await
        .unwrap();
    assert!(id_hits.len() >= 2);
    assert_eq!(id_hits[0].question.id, q_bilateral.id);
    assert!((id_hits[0].similarity - 1.0).abs() < 1e-6);
    assert_eq!(id_hits[1].question.id, q_overfit.id);

    // 4. 选项文本纳入向量与词法索引后，搜「双边滤波」必须命中 #q_bilateral
    let opt_hits = app
        .search_questions_hybrid(None, "题库里有没有关于双边滤波的题？".into(), Some(5))
        .await
        .unwrap();
    assert!(!opt_hits.is_empty(), "应命中选项中的双边滤波题");
    assert_eq!(opt_hits[0].question.id, q_bilateral.id);

    // 5. 纯问候/元追问不得返回低相关噪声题
    let noise_hits = app
        .search_questions_hybrid(None, "你好，你能为我做什么".into(), Some(6))
        .await
        .unwrap();
    assert!(
        noise_hits.is_empty(),
        "问候语不应召回无关题: {noise_hits:?}"
    );

    // 6. 无解析筛选与解析覆盖率统计准确
    let (missing_items, missing_total) = app
        .list_questions_filtered(Some(cv_bank.id), true, None, 0, 20)
        .await
        .unwrap();
    assert_eq!(missing_total, 1);
    assert_eq!(missing_items[0].id, q_bilateral.id);

    // 7. 工具模式：保留全部题库概况、解析覆盖率、QuestPilot 能力边界与工具指引，不预塞随机原题
    let tool_ctx = app
        .build_ai_study_context(
            Some("你无法完整获取到题库的信息吗"),
            &qp_app::AiChatContextOptions {
                enabled: true,
                bank_id: None,
                include_matched_questions: false,
                tools_enabled: Some(true),
            },
        )
        .await
        .unwrap();
    assert_eq!(tool_ctx.summary.bank_count, 3);
    assert_eq!(tool_ctx.summary.matched_question_count, 0);
    assert!(tool_ctx.prompt_block.contains("有解析 1 / 无解析 2"));
    assert!(tool_ctx.prompt_block.contains("get_question_by_id"));
    assert!(tool_ctx.prompt_block.contains("get_bank_outline"));
    assert!(tool_ctx.prompt_block.contains("QuestPilot 桌面端能力边界"));
    assert!(
        !tool_ctx
            .prompt_block
            .contains("### 6. 与当前提问相关的系统题库原题")
    );
}

#[tokio::test]
async fn api_profiles_support_create_switch_copy_key_and_delete_without_plaintext_leak() {
    let dir = TempDir::new().unwrap();
    let store = Arc::new(
        SqliteStore::open(dir.path().join("profiles.db"))
            .await
            .unwrap(),
    );
    let secrets = Arc::new(InMemorySecretStore::default());
    let app = AppServices::from_ports(store.ports(), secrets.clone());

    // 1. 预置历史单配置，首次列表自动纳管为首个已保存方案
    app.set_api_config(ApiConfig {
        api_key: "sk-deepseek-original-1111".into(),
        api_url: "https://api.deepseek.com".into(),
        model_id: "deepseek-chat".into(),
        provider: "deepseek".into(),
    })
    .await
    .unwrap();

    let initial = app.list_api_profiles().await.unwrap();
    assert_eq!(initial.len(), 1);
    assert!(initial[0].is_active);
    assert!(initial[0].has_api_key);
    assert_eq!(initial[0].provider, "deepseek");
    assert_eq!(initial[0].model_id, "deepseek-chat");
    let ds_id = initial[0].id.clone();

    // 2. 新建第二套独立方案（OpenAI GPT-4o）并自动激活
    let openai = app
        .save_api_profile(qp_app::SaveApiProfileInput {
            id: None,
            name: "GPT-4o 识图".into(),
            provider: "openai".into(),
            api_url: "https://api.openai.com".into(),
            model_id: "gpt-4o".into(),
            api_key: "sk-openai-vision-2222".into(),
            copy_key_from_profile_id: None,
            activate: Some(true),
        })
        .await
        .unwrap();
    assert!(openai.is_active);
    assert!(openai.has_api_key);
    assert_eq!(
        app.get_api_config_internal().await.unwrap().api_key,
        "sk-openai-vision-2222"
    );
    assert_eq!(
        app.get_api_config_internal().await.unwrap().model_id,
        "gpt-4o"
    );

    // 3. 另存为新方案时允许从既有方案安全复制 Key（前端不接触明文）
    let ds_reasoner = app
        .save_api_profile(qp_app::SaveApiProfileInput {
            id: None,
            name: "DeepSeek 思考".into(),
            provider: "deepseek".into(),
            api_url: "https://api.deepseek.com".into(),
            model_id: "deepseek-reasoner".into(),
            api_key: String::new(),
            copy_key_from_profile_id: Some(ds_id.clone()),
            activate: Some(false),
        })
        .await
        .unwrap();
    assert!(ds_reasoner.has_api_key);
    assert!(!ds_reasoner.is_active);
    assert_eq!(
        app.get_profile_api_key_internal(&ds_reasoner.id).as_deref(),
        Some("sk-deepseek-original-1111")
    );

    // 4. 一键切换回第一套方案，内部生效密钥与模型同步切换
    let switched = app.activate_api_profile(&ds_id).await.unwrap();
    assert_eq!(switched.provider, "deepseek");
    assert_eq!(switched.model_id, "deepseek-chat");
    assert_eq!(
        app.get_api_config_internal().await.unwrap().api_key,
        "sk-deepseek-original-1111"
    );

    // 5. 校验 SQLite 存储中不含任何明文 API Key
    let raw_profiles = store
        .ports()
        .settings
        .get_setting("ai_api_profiles")
        .await
        .unwrap()
        .unwrap_or_default();
    assert!(!raw_profiles.contains("sk-deepseek-original-1111"));
    assert!(!raw_profiles.contains("sk-openai-vision-2222"));
    assert_eq!(
        store
            .ports()
            .settings
            .get_setting("ai_api_key")
            .await
            .unwrap(),
        None
    );

    // 6. 删除当前激活方案后自动回退激活剩余第一套方案，并清理被删密钥槽位
    let remaining = app.delete_api_profile(&ds_id).await.unwrap();
    assert_eq!(remaining.len(), 2);
    assert!(remaining.iter().any(|p| p.id == openai.id && p.is_active));
    assert_eq!(app.get_profile_api_key_internal(&ds_id), None);
    assert_eq!(
        app.get_api_config_internal().await.unwrap().api_key,
        "sk-openai-vision-2222"
    );
}

struct MockSemantic384Provider;

impl qp_embed::EmbeddingProvider for MockSemantic384Provider {
    fn model_id(&self) -> &str {
        "mock-semantic-384d-v1"
    }

    fn dimension(&self) -> usize {
        384
    }

    fn embed(&self, text: &str) -> Vec<f32> {
        let mut vec = vec![0.0_f32; 384];
        if text.contains("死锁") || text.contains("僵局") {
            vec[0] = 1.0;
        } else {
            vec[1] = 1.0;
        }
        vec
    }
}

struct InvalidBatchProvider {
    short_batch: bool,
}

impl qp_embed::EmbeddingProvider for InvalidBatchProvider {
    fn model_id(&self) -> &str {
        if self.short_batch {
            "invalid-short-batch"
        } else {
            "invalid-vector-dimension"
        }
    }

    fn dimension(&self) -> usize {
        4
    }

    fn embed(&self, _text: &str) -> Vec<f32> {
        vec![1.0; 4]
    }

    fn embed_batch(&self, texts: &[&str]) -> Vec<Vec<f32>> {
        if self.short_batch {
            texts
                .iter()
                .take(texts.len().saturating_sub(1))
                .map(|_| vec![1.0; 4])
                .collect()
        } else {
            texts.iter().map(|_| vec![1.0; 3]).collect()
        }
    }
}

async fn assert_invalid_embedding_batch_does_not_write_cache(short_batch: bool) {
    let base_store = SqliteStore::open_in_memory().await.unwrap();
    let base_app =
        AppServices::from_ports(base_store.ports(), Arc::new(InMemorySecretStore::default()));
    let bank = base_app
        .create_bank(CreateQuestionBankInput {
            name: "异常向量测试".into(),
            description: None,
        })
        .await
        .unwrap();
    base_app
        .create_question(
            bank.id,
            CreateQuestionInput {
                r#type: "short".into(),
                content: "测试题目".into(),
                options: None,
                answer: "答案".into(),
                analysis: None,
            },
        )
        .await
        .unwrap();

    let store = base_store.with_embedder(Arc::new(InvalidBatchProvider { short_batch }));
    let app = AppServices::from_ports(store.ports(), Arc::new(InMemorySecretStore::default()));
    let error = app
        .find_semantic_duplicates(bank.id, Some(0.8))
        .await
        .expect_err("异常 embedding 批次必须失败");
    assert!(error.to_string().contains("向量"));
    let cached: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM question_embeddings")
        .fetch_one(store.pool())
        .await
        .unwrap();
    assert_eq!(cached, 0, "失败的 embedding 批次不得部分写入缓存");
}

#[tokio::test]
async fn semantic_embedding_short_batch_does_not_write_partial_cache() {
    assert_invalid_embedding_batch_does_not_write_cache(true).await;
}

#[tokio::test]
async fn semantic_embedding_wrong_dimension_does_not_write_partial_cache() {
    assert_invalid_embedding_batch_does_not_write_cache(false).await;
}

#[tokio::test]
async fn step2_semantic_embeddings_migrate_cleanly_when_provider_changes() {
    use sqlx::Row;

    let base_store = SqliteStore::open_in_memory().await.unwrap();
    let app_v1 =
        AppServices::from_ports(base_store.ports(), Arc::new(InMemorySecretStore::default()));

    let bank = app_v1
        .create_bank(CreateQuestionBankInput {
            name: "操作系统".into(),
            description: None,
        })
        .await
        .unwrap();

    let q1 = app_v1
        .create_question(
            bank.id,
            CreateQuestionInput {
                r#type: "short".into(),
                content: "操作系统产生死锁的四个必要条件是什么？".into(),
                options: None,
                answer: "互斥、占有并等待、不可剥夺、循环等待".into(),
                analysis: None,
            },
        )
        .await
        .unwrap();
    let q2 = app_v1
        .create_question(
            bank.id,
            CreateQuestionInput {
                r#type: "short".into(),
                content: "多进程竞争资源陷入僵局的四大前提分别是什么？".into(),
                options: None,
                answer: "互斥、占有并等待、不可剥夺、循环等待".into(),
                analysis: None,
            },
        )
        .await
        .unwrap();
    let _q3 = app_v1
        .create_question(
            bank.id,
            CreateQuestionInput {
                r#type: "short".into(),
                content: "TCP 三次握手建立连接的具体流程是什么？".into(),
                options: None,
                answer: "SYN -> SYN-ACK -> ACK".into(),
                analysis: None,
            },
        )
        .await
        .unwrap();

    // 1. 先用默认 256 维 LocalNgramEmbedder 建缓存
    let _ = app_v1
        .find_semantic_duplicates(bank.id, Some(0.72))
        .await
        .unwrap();
    let row_before =
        sqlx::query("SELECT model_id, dim, length(vector) AS blen FROM question_embeddings WHERE question_id = ?1")
            .bind(q1.id)
            .fetch_one(base_store.pool())
            .await
            .unwrap();
    assert_eq!(
        row_before.get::<String, _>("model_id"),
        qp_embed::LOCAL_MODEL_ID
    );
    assert_eq!(row_before.get::<i64, _>("dim"), 256);
    assert_eq!(row_before.get::<i64, _>("blen"), 256 * 4);

    // 2. 切换至 384 维语义模型，应自动批量迁移 question_embeddings 缓存并召回低字面重合的同义题
    let migrated_store = base_store
        .clone()
        .with_embedder(Arc::new(MockSemantic384Provider));
    let app_v2 = AppServices::from_ports(
        migrated_store.ports(),
        Arc::new(InMemorySecretStore::default()),
    );

    let dedup = app_v2
        .find_semantic_duplicates(bank.id, Some(0.85))
        .await
        .unwrap();
    assert_eq!(dedup.groups.len(), 1);
    assert_eq!(dedup.groups[0].keep_id, q1.id);
    assert_eq!(dedup.groups[0].duplicate_ids, vec![q2.id]);

    let row_after =
        sqlx::query("SELECT model_id, dim, length(vector) AS blen FROM question_embeddings WHERE question_id = ?1")
            .bind(q1.id)
            .fetch_one(migrated_store.pool())
            .await
            .unwrap();
    assert_eq!(
        row_after.get::<String, _>("model_id"),
        "mock-semantic-384d-v1"
    );
    assert_eq!(row_after.get::<i64, _>("dim"), 384);
    assert_eq!(row_after.get::<i64, _>("blen"), 384 * 4);
}

struct FailingNamedSecretStore {
    master: std::sync::Mutex<Option<String>>,
}

impl SecretStore for FailingNamedSecretStore {
    fn read_api_key(&self) -> Option<String> {
        self.master.lock().unwrap().clone()
    }

    fn write_api_key(&self, key: &str) -> Result<(), qp_domain::DomainError> {
        *self.master.lock().unwrap() = Some(key.to_string());
        Ok(())
    }

    fn delete_api_key(&self) -> Result<(), qp_domain::DomainError> {
        *self.master.lock().unwrap() = None;
        Ok(())
    }

    fn write_named_secret(&self, _account: &str, _key: &str) -> Result<(), qp_domain::DomainError> {
        Err(qp_domain::DomainError::SecretStore(
            "模拟 Profile 密钥槽位写入失败".into(),
        ))
    }
}

#[tokio::test]
async fn set_api_config_and_profile_migration_propagate_named_secret_errors() {
    let store = Arc::new(SqliteStore::open_in_memory().await.unwrap());
    let secrets = Arc::new(FailingNamedSecretStore {
        master: std::sync::Mutex::new(Some("legacy-master-key".into())),
    });
    let app = AppServices::from_ports(store.ports(), secrets.clone());

    sqlx::query(
        "INSERT INTO settings (key, value) VALUES ('ai_api_url', 'https://api.openai.com')",
    )
    .execute(store.pool())
    .await
    .unwrap();

    // 纯读 list_api_profiles 不触发写入；显式迁移时若命名槽位写入失败，必须报错且不得写入半成品 profile-default
    let preview_profiles = app.list_api_profiles().await.unwrap();
    assert_eq!(preview_profiles.len(), 1);
    let err = app.migrate_legacy_api_config_if_needed().await.unwrap_err();
    assert_eq!(err.code, qp_domain::ErrorCode::SecretStoreUnavailable);
    assert_eq!(secrets.read_api_key().as_deref(), Some("legacy-master-key"));
    let profile_row: Option<(String,)> =
        sqlx::query_as("SELECT value FROM settings WHERE key = 'ai_api_profiles'")
            .fetch_optional(store.pool())
            .await
            .unwrap();
    assert!(profile_row.is_none());

    // 若已存在激活方案，set_api_config 写入方案密钥失败时也必须报错且不得覆盖主密钥
    sqlx::query(
        "INSERT INTO settings (key, value) VALUES ('ai_active_profile_id', 'p1'), ('ai_api_profiles', '[{\"id\":\"p1\",\"name\":\"P1\",\"provider\":\"openai\",\"apiUrl\":\"https://api.openai.com\",\"modelId\":\"gpt-4o\",\"updatedAt\":\"0\"}]')",
    )
    .execute(store.pool())
    .await
    .unwrap();
    let err2 = app
        .set_api_config(ApiConfig {
            provider: "openai".into(),
            api_key: "new-key".into(),
            api_url: "https://api.openai.com".into(),
            model_id: "gpt-4o".into(),
        })
        .await
        .unwrap_err();
    assert_eq!(err2.code, qp_domain::ErrorCode::SecretStoreUnavailable);
    assert_eq!(secrets.read_api_key().as_deref(), Some("legacy-master-key"));
}

#[tokio::test]
async fn editing_analysis_md_invalidates_embedding_cache_and_recalls_new_term() {
    let store = Arc::new(SqliteStore::open_in_memory().await.unwrap());
    let app = AppServices::from_ports(store.ports(), Arc::new(InMemorySecretStore::default()));
    let bank = app
        .create_bank(CreateQuestionBankInput {
            name: "向量失效测试".into(),
            description: None,
        })
        .await
        .unwrap();
    let q = app
        .create_question(
            bank.id,
            CreateQuestionInput {
                r#type: "short".into(),
                content: "简述操作系统调度算法。".into(),
                options: None,
                answer: "先来先服务与时间片轮转".into(),
                analysis: Some("基础概念".into()),
            },
        )
        .await
        .unwrap();

    let hits = app
        .search_questions_semantic(Some(bank.id), "操作系统调度".into(), Some(5))
        .await
        .unwrap();
    let _ = hits;
    let hash_before: String =
        sqlx::query_scalar("SELECT content_hash FROM question_embeddings WHERE question_id = ?1")
            .bind(q.id)
            .fetch_one(store.pool())
            .await
            .unwrap();

    // 即使绕过 QuestionPort::update 直接修改 analysis_md，哈希对比也必须检测到变更并刷新向量
    sqlx::query("UPDATE questions SET analysis_md = '补充双边滤波与高斯核特性分析' WHERE id = ?1")
        .bind(q.id)
        .execute(store.pool())
        .await
        .unwrap();

    let hits = app
        .search_questions_semantic(Some(bank.id), "双边滤波与高斯核".into(), Some(5))
        .await
        .unwrap();
    let hash_after: String =
        sqlx::query_scalar("SELECT content_hash FROM question_embeddings WHERE question_id = ?1")
            .bind(q.id)
            .fetch_one(store.pool())
            .await
            .unwrap();
    assert_ne!(hash_before, hash_after);
    assert!(hits.iter().any(|h| h.question.id == q.id));
}

#[tokio::test]
async fn vacuum_snapshot_preserves_existing_backup_on_failure() {
    let dir = TempDir::new().unwrap();
    let db_path = dir.path().join("src.db");
    let backup_path = dir.path().join("backups").join("existing.db");
    std::fs::create_dir_all(backup_path.parent().unwrap()).unwrap();
    std::fs::write(&backup_path, b"OLD_VALID_BACKUP").unwrap();

    let store = SqliteStore::open(&db_path).await.unwrap();
    store.close().await;

    let err = qp_store::upgrade::vacuum_snapshot(store.pool(), &backup_path)
        .await
        .expect_err("关闭连接池后执行 VACUUM INTO 应失败");
    let _ = err;
    assert_eq!(std::fs::read(&backup_path).unwrap(), b"OLD_VALID_BACKUP");
}

#[tokio::test]
async fn chat_images_are_externalized_deduplicated_hydrated_and_garbage_collected() {
    let store = Arc::new(SqliteStore::open_in_memory().await.unwrap());
    let app = AppServices::from_ports(store.ports(), Arc::new(InMemorySecretStore::default()));

    let data_url = "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNk+A8AAQUBAScY42YAAAAASUVORK5CYII=";
    let messages = serde_json::json!([
        {
            "role": "user",
            "content": "看看这张图",
            "images": [
                {
                    "mimeType": "image/png",
                    "data": data_url,
                    "name": "dot.png"
                }
            ]
        }
    ]);

    let chat1 = app
        .save_chat_history(qp_domain::ChatHistoryInput {
            title: Some("图1".into()),
            messages: messages.clone(),
            prompt_id: None,
        })
        .await
        .unwrap();
    let chat2 = app
        .save_chat_history(qp_domain::ChatHistoryInput {
            title: Some("图2".into()),
            messages: messages.clone(),
            prompt_id: None,
        })
        .await
        .unwrap();

    // 1. 主表 messages JSON 不再包含原始 Base64 载荷
    let raw_json: String = sqlx::query_scalar("SELECT messages FROM chat_threads WHERE id = ?1")
        .bind(chat1.id)
        .fetch_one(store.pool())
        .await
        .unwrap();
    assert!(!raw_json.contains("iVBORw0KGgo"));
    assert!(raw_json.contains("attachmentHash"));

    // 2. 相同图片在 chat_attachments 中自动去重为 1 条 BLOB 记录
    let attachment_count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM chat_attachments")
        .fetch_one(store.pool())
        .await
        .unwrap();
    assert_eq!(attachment_count, 1);

    // 3. 读取时完整回填原始 data URL，不破坏前端契约
    let loaded1 = app.get_chat_history(chat1.id).await.unwrap().unwrap();
    assert_eq!(loaded1.messages.unwrap()[0]["images"][0]["data"], data_url);

    // 4. 删除其中一个引用会话后仍保留共享附件；移除最后引用后自动回收孤儿 BLOB
    app.delete_chat_history(chat1.id).await.unwrap();
    let after_first_delete: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM chat_attachments")
        .fetch_one(store.pool())
        .await
        .unwrap();
    assert_eq!(after_first_delete, 1);

    app.update_chat_history(
        chat2.id,
        serde_json::json!([{ "role": "user", "content": "已移除图片" }]),
    )
    .await
    .unwrap();
    let after_last_unlink: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM chat_attachments")
        .fetch_one(store.pool())
        .await
        .unwrap();
    assert_eq!(after_last_unlink, 0);
}

#[tokio::test]
async fn change_log_pruning_advances_min_seq_watermark_without_losing_recent_rows() {
    let store = Arc::new(SqliteStore::open_in_memory().await.unwrap());
    let app = AppServices::from_ports(store.ports(), Arc::new(InMemorySecretStore::default()));

    let bank = app
        .create_bank(CreateQuestionBankInput {
            name: "水位测试".into(),
            description: None,
        })
        .await
        .unwrap();
    for i in 0..5 {
        app.create_question(
            bank.id,
            CreateQuestionInput {
                r#type: "boolean".into(),
                content: format!("题目 {i}"),
                options: None,
                answer: "正确".into(),
                analysis: None,
            },
        )
        .await
        .unwrap();
    }

    let before_count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM change_log")
        .fetch_one(store.pool())
        .await
        .unwrap();
    assert!(before_count >= 6);

    let min_seq = store.prune_change_log(3).await.unwrap();
    assert!(min_seq > 0);

    let (wm_min, wm_latest) = app.change_log_watermark().await.unwrap();
    assert_eq!(wm_min, min_seq);
    assert!(wm_latest > wm_min);

    let kept = app.list_changes_since(wm_min, 50).await.unwrap();
    assert_eq!(kept.len(), 3);
    assert!(kept.iter().all(|event| event.seq > wm_min));
    assert_eq!(kept.last().map(|event| event.seq), Some(wm_latest));
}

#[tokio::test]
async fn change_log_covers_all_ui_subscribed_tables_including_delete_setting() {
    use std::collections::HashSet;

    let store = Arc::new(SqliteStore::open_in_memory().await.unwrap());
    let app = AppServices::from_ports(store.ports(), Arc::new(InMemorySecretStore::default()));

    // 1. banks
    let bank = app
        .create_bank(CreateQuestionBankInput {
            name: "变更日志覆盖库".into(),
            description: None,
        })
        .await
        .unwrap();

    // 2. questions
    let question = app
        .create_question(
            bank.id,
            CreateQuestionInput {
                r#type: "boolean".into(),
                content: "所有变更都应写入 change_log".into(),
                options: None,
                answer: "正确".into(),
                analysis: None,
            },
        )
        .await
        .unwrap();

    // 3. knowledge_points
    let kp = app
        .create_knowledge_point(bank.id, "可观测性".into(), None)
        .await
        .unwrap();
    app.link_question_knowledge_points(question.id, vec![kp.id])
        .await
        .unwrap();

    // 4. practice_sessions + review_states + mastery_states
    app.finish_practice_session(qp_domain::PracticeFinishInput {
        bank_id: Some(bank.id),
        mode: "practice".into(),
        results: vec![WrongBookPracticeResult {
            question_id: question.id,
            bank_id: bank.id,
            is_correct: false,
        }],
        threshold: Some(3),
    })
    .await
    .unwrap();

    // 5. ai_prompts
    let _prompt = app
        .create_prompt(qp_domain::CreatePromptInput {
            name: "测试模板".into(),
            content: "提示内容".into(),
        })
        .await
        .unwrap();

    // 6. chat_threads
    let _chat = app
        .save_chat_history(qp_domain::ChatHistoryInput {
            title: Some("测试会话".into()),
            messages: json!([{ "role": "user", "content": "hi" }]),
            prompt_id: None,
        })
        .await
        .unwrap();

    // 7. settings（含 delete_setting 必须同样产出 change_log）
    store
        .ports()
        .settings
        .set_setting("change_log_probe", "v1")
        .await
        .unwrap();
    let seq_before_delete = app.change_log_watermark().await.unwrap().1;
    store
        .ports()
        .settings
        .delete_setting("change_log_probe")
        .await
        .unwrap();
    let after_delete = app.list_changes_since(seq_before_delete, 20).await.unwrap();
    assert!(
        after_delete
            .iter()
            .any(|evt| evt.table_name == "settings" && evt.op == "update"),
        "delete_setting must emit a settings change_log entry, got: {after_delete:?}"
    );

    let all_events = app.list_changes_since(0, 500).await.unwrap();
    let observed_tables: HashSet<&str> = all_events.iter().map(|e| e.table_name.as_str()).collect();
    for expected in [
        "banks",
        "questions",
        "practice_sessions",
        "review_states",
        "knowledge_points",
        "mastery_states",
        "ai_prompts",
        "chat_threads",
        "settings",
    ] {
        assert!(
            observed_tables.contains(expected),
            "missing change_log entry for table `{expected}`; observed={observed_tables:?}"
        );
    }
}
