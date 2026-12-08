use std::fs;
use std::sync::Arc;

use qp_app::{AppServices, SecretStore, SettingsPort};
use qp_domain::{
    ApiConfig, CreateQuestionBankInput, CreateQuestionInput, PracticeRecordInput,
    WrongBookPracticeResult,
};
use qp_store::{InMemorySecretStore, SqliteStore};
use serde_json::json;
use sqlx::sqlite::SqliteConnectOptions;
use sqlx::{ConnectOptions, Executor};
use tempfile::TempDir;

#[tokio::test]
async fn full_crud_revisions_trash_dedup_and_change_log() {
    let store = Arc::new(SqliteStore::open_in_memory().await.unwrap());
    let secrets = Arc::new(InMemorySecretStore::default());
    let app = AppServices::new(store.clone(), secrets);

    let bank = app
        .create_bank(CreateQuestionBankInput {
            name: "数据结构".into(),
            description: Some("核心考点".into()),
        })
        .await
        .unwrap();
    assert_eq!(bank.question_count, 0);

    let q1 = app
        .create_question(
            bank.id,
            CreateQuestionInput {
                r#type: "single".into(),
                content: "栈遵循什么原则？".into(),
                options: Some(json!([
                    { "id": "A", "text": "FIFO" },
                    { "id": "B", "text": "LIFO" }
                ])),
                answer: "B".into(),
                analysis: Some("后进先出".into()),
            },
        )
        .await
        .unwrap();

    // 插入一条内容等价（仅多空格）的重复题
    let q2 = app
        .create_question(
            bank.id,
            CreateQuestionInput {
                r#type: "single".into(),
                content: "  栈遵循什么原则？  ".into(),
                options: Some(json!([
                    { "id": "A", "text": "FIFO" },
                    { "id": "B", "text": "LIFO" }
                ])),
                answer: "B".into(),
                analysis: None,
            },
        )
        .await
        .unwrap();

    let dedup = app.find_duplicates(bank.id).await.unwrap();
    assert_eq!(dedup.groups.len(), 1);
    assert_eq!(dedup.groups[0].keep_id, q1.id);
    assert_eq!(dedup.groups[0].duplicate_ids, vec![q2.id]);

    // 编辑 q1 -> 版本号递增并产生第 2 条 revision
    let updated = app
        .update_question(
            q1.id,
            CreateQuestionInput {
                r#type: "single".into(),
                content: "栈（Stack）遵循什么原则？".into(),
                options: Some(json!([
                    { "id": "A", "text": "FIFO" },
                    { "id": "B", "text": "LIFO" }
                ])),
                answer: "B".into(),
                analysis: Some("后进先出原则".into()),
            },
        )
        .await
        .unwrap()
        .unwrap();
    assert_eq!(updated.content, "栈（Stack）遵循什么原则？");

    let revisions = app.list_question_revisions(q1.id).await.unwrap();
    assert_eq!(revisions.len(), 2);
    assert_eq!(revisions[0].version, 2);
    assert_eq!(revisions[1].version, 1);

    // 软删除进入回收站，正常查询不可见，回收站可见，可无损恢复
    app.delete_questions(&[q2.id]).await.unwrap();
    let (active_list, active_total) = app
        .get_questions_paginated(bank.id, 0, 20, None)
        .await
        .unwrap();
    assert_eq!(active_total, 1);
    assert_eq!(active_list[0].id, q1.id);

    let trash = app.list_trash_questions(Some(bank.id)).await.unwrap();
    assert_eq!(trash.len(), 1);
    assert_eq!(trash[0].id, q2.id);

    let restored = app.restore_questions(&[q2.id]).await.unwrap();
    assert_eq!(restored, 1);
    let (_, after_restore_total) = app
        .get_questions_paginated(bank.id, 0, 20, None)
        .await
        .unwrap();
    assert_eq!(after_restore_total, 2);

    // 变更流记录应单调递增
    let changes = app.list_changes_since(0, 100).await.unwrap();
    assert!(changes.len() >= 5);
    assert!(changes.windows(2).all(|w| w[0].seq < w[1].seq));
}

#[tokio::test]
async fn wrong_book_writes_immutable_attempts_and_respects_threshold() {
    let store = Arc::new(SqliteStore::open_in_memory().await.unwrap());
    let app = AppServices::new(store.clone(), Arc::new(InMemorySecretStore::default()));

    let bank = app
        .create_bank(CreateQuestionBankInput {
            name: "操作系统".into(),
            description: None,
        })
        .await
        .unwrap();
    let q = app
        .create_question(
            bank.id,
            CreateQuestionInput {
                r#type: "boolean".into(),
                content: "进程是资源分配的基本单位".into(),
                options: None,
                answer: "正确".into(),
                analysis: None,
            },
        )
        .await
        .unwrap();

    // 答错 1 次 -> 进入错题本
    app.update_wrong_book_from_practice(
        &[WrongBookPracticeResult {
            question_id: q.id,
            bank_id: bank.id,
            is_correct: false,
        }],
        Some(2),
    )
    .await
    .unwrap();

    let (items, total) = app
        .get_wrong_book_items(Some(bank.id), 0, 20)
        .await
        .unwrap();
    assert_eq!(total, 1);
    assert_eq!(items[0].wrong_count, 1);
    assert_eq!(items[0].correct_count, 0);

    // 连续答对 2 次（达阈值 2）-> 移出错题本，但 attempts 与 review_states 历史保留
    for _ in 0..2 {
        app.update_wrong_book_from_practice(
            &[WrongBookPracticeResult {
                question_id: q.id,
                bank_id: bank.id,
                is_correct: true,
            }],
            Some(2),
        )
        .await
        .unwrap();
    }

    let (_, after_total) = app
        .get_wrong_book_items(Some(bank.id), 0, 20)
        .await
        .unwrap();
    assert_eq!(after_total, 0);

    let attempt_count: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM attempts WHERE question_id = ?1")
            .bind(q.id)
            .fetch_one(store.pool())
            .await
            .unwrap();
    assert_eq!(attempt_count, 3);
}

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
    }

    // 2. 用新版 SqliteStore 打开 -> 自动备份并无损升级
    let store = Arc::new(SqliteStore::open(&db_path).await.unwrap());
    let health = store.health();
    assert!(health.ok);
    assert!(health.migrated_from_v1);
    let backup = health.backup_path.as_ref().expect("必须生成迁移前备份");
    assert!(std::path::Path::new(backup).exists());

    let secrets = Arc::new(InMemorySecretStore::default());
    let app = AppServices::new(store.clone(), secrets.clone());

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

    // 3. 读取 API 配置应将历史明文密钥迁入 SecretStore 并清除 SQLite 明文
    let public_cfg = app.get_public_api_config().await.unwrap();
    assert!(public_cfg.has_api_key);
    assert_eq!(public_cfg.api_key, "");
    assert_eq!(
        secrets.read_api_key().as_deref(),
        Some("sk-legacy-plaintext-1234567890")
    );
    assert_eq!(store.get_setting("ai_api_key").await.unwrap(), None);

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
    assert_eq!(store.get_setting("ai_api_key").await.unwrap(), None);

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
async fn practice_record_and_stats_roundtrip() {
    let store = Arc::new(SqliteStore::open_in_memory().await.unwrap());
    let app = AppServices::new(store.clone(), Arc::new(InMemorySecretStore::default()));

    let bank = app
        .create_bank(CreateQuestionBankInput {
            name: "高数".into(),
            description: None,
        })
        .await
        .unwrap();

    app.save_practice_record(PracticeRecordInput {
        bank_id: bank.id,
        total: 10,
        correct: 9,
        wrong: 1,
        accuracy: 90,
    })
    .await
    .unwrap();

    let stats = app.get_all_practice_stats().await.unwrap();
    assert_eq!(stats.len(), 1);
    assert_eq!(stats[0].avg_accuracy, 90);
    assert_eq!(stats[0].bank_name, "高数");
}

#[tokio::test]
async fn batch_import_draft_prompts_and_dashboard_stats() {
    let store = Arc::new(SqliteStore::open_in_memory().await.unwrap());
    let app = AppServices::new(store.clone(), Arc::new(InMemorySecretStore::default()));

    let bank = app
        .create_bank(CreateQuestionBankInput {
            name: "组成原理".into(),
            description: None,
        })
        .await
        .unwrap();

    // 批量导入：1 条合法 + 1 条非法（选项不足）
    let import = app
        .import_questions(
            bank.id,
            vec![
                CreateQuestionInput {
                    r#type: "boolean".into(),
                    content: "Cache 位于 CPU 与主存之间".into(),
                    options: None,
                    answer: "正确".into(),
                    analysis: None,
                },
                CreateQuestionInput {
                    r#type: "single".into(),
                    content: "缺少选项".into(),
                    options: Some(json!([{ "id": "A", "text": "唯一项" }])),
                    answer: "A".into(),
                    analysis: None,
                },
            ],
        )
        .await
        .unwrap();
    assert_eq!(import.success, 1);
    assert_eq!(import.failed, 1);

    // 仪表盘与题型分布
    let dash = app.get_dashboard().await.unwrap();
    assert_eq!(dash.total_questions, 1);
    assert_eq!(dash.type_distribution.len(), 1);
    assert_eq!(dash.type_distribution[0].r#type, "boolean");

    // 草稿保存 / 读取 / 清除
    app.save_draft(json!({ "type": "boolean", "content": "草稿" }))
        .await
        .unwrap();
    let loaded = app.load_draft().await.unwrap().unwrap();
    assert_eq!(loaded["content"], "草稿");
    assert!(loaded.get("savedAt").is_some());
    app.clear_draft().await.unwrap();
    assert!(app.load_draft().await.unwrap().is_none());

    // 默认 Prompt 保护 + 自定义 Prompt CRUD
    let prompts = app.list_prompts().await.unwrap();
    assert_eq!(prompts.len(), 1);
    assert!(prompts[0].is_default);
    assert!(app.delete_prompt(prompts[0].id).await.is_err());

    let custom = app
        .create_prompt(qp_domain::CreatePromptInput {
            name: "严厉导师".into(),
            content: "只给提示不直接给答案".into(),
        })
        .await
        .unwrap();
    assert!(!custom.is_default);
    app.delete_prompt(custom.id).await.unwrap();
    assert_eq!(app.list_prompts().await.unwrap().len(), 1);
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
    let legacy_app = AppServices::new(
        legacy_store.clone(),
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
    let target_app = AppServices::new(
        target_store.clone(),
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
    let after_app = AppServices::new(after_store, Arc::new(InMemorySecretStore::default()));
    let banks = after_app.list_banks().await.unwrap();
    assert_eq!(banks.len(), 1);
    assert_eq!(banks[0].name, "旧版题库");
}

#[tokio::test]
async fn broadcast_change_feed_delivers_committed_batches_in_order() {
    let store = Arc::new(SqliteStore::open_in_memory().await.unwrap());
    let mut rx = store.subscribe_changes();
    let app = AppServices::new(store.clone(), Arc::new(InMemorySecretStore::default()));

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
