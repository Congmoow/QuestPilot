use std::sync::Arc;

use qp_app::AppServices;
use qp_domain::{
    CreateQuestionBankInput, CreateQuestionInput, PracticeRecordInput, WrongBookPracticeResult,
};
use qp_store::{InMemorySecretStore, SqliteStore};

#[tokio::test]
async fn wrong_book_writes_immutable_attempts_and_respects_threshold() {
    let store = Arc::new(SqliteStore::open_in_memory().await.unwrap());
    let app = AppServices::from_ports(store.ports(), Arc::new(InMemorySecretStore::default()));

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
async fn practice_record_and_stats_roundtrip() {
    let store = Arc::new(SqliteStore::open_in_memory().await.unwrap());
    let app = AppServices::from_ports(store.ports(), Arc::new(InMemorySecretStore::default()));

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
async fn finish_practice_session_is_atomic_and_links_attempts_across_banks() {
    let store = Arc::new(SqliteStore::open_in_memory().await.unwrap());
    let app = AppServices::from_ports(store.ports(), Arc::new(InMemorySecretStore::default()));
    let b1 = app
        .create_bank(CreateQuestionBankInput {
            name: "B1".into(),
            description: None,
        })
        .await
        .unwrap();
    let b2 = app
        .create_bank(CreateQuestionBankInput {
            name: "B2".into(),
            description: None,
        })
        .await
        .unwrap();
    let q1 = app
        .create_question(
            b1.id,
            CreateQuestionInput {
                r#type: "boolean".into(),
                content: "Q1".into(),
                options: None,
                answer: "正确".into(),
                analysis: None,
            },
        )
        .await
        .unwrap();
    let q2 = app
        .create_question(
            b2.id,
            CreateQuestionInput {
                r#type: "boolean".into(),
                content: "Q2".into(),
                options: None,
                answer: "错误".into(),
                analysis: None,
            },
        )
        .await
        .unwrap();

    app.finish_practice_session(qp_domain::PracticeFinishInput {
        bank_id: None,
        mode: "wrong_book".into(),
        results: vec![
            WrongBookPracticeResult {
                question_id: q1.id,
                bank_id: b1.id,
                is_correct: true,
            },
            WrongBookPracticeResult {
                question_id: q2.id,
                bank_id: b2.id,
                is_correct: false,
            },
        ],
        threshold: Some(2),
    })
    .await
    .unwrap();

    let session_count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM practice_sessions")
        .fetch_one(store.pool())
        .await
        .unwrap();
    let linked_attempts: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM attempts WHERE session_id IS NOT NULL")
            .fetch_one(store.pool())
            .await
            .unwrap();
    assert_eq!(session_count, 2);
    assert_eq!(linked_attempts, 2);
}
