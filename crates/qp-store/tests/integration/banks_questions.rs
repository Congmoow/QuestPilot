use std::sync::Arc;

use qp_app::AppServices;
use qp_domain::{CreateQuestionBankInput, CreateQuestionInput};
use qp_store::{InMemorySecretStore, SqliteStore};
use serde_json::json;

#[tokio::test]
async fn full_crud_revisions_trash_dedup_and_change_log() {
    let store = Arc::new(SqliteStore::open_in_memory().await.unwrap());
    let secrets = Arc::new(InMemorySecretStore::default());
    let app = AppServices::from_ports(store.ports(), secrets);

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
async fn batch_import_draft_prompts_and_dashboard_stats() {
    let store = Arc::new(SqliteStore::open_in_memory().await.unwrap());
    let app = AppServices::from_ports(store.ports(), Arc::new(InMemorySecretStore::default()));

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
async fn trash_restore_updates_bank_counts_revisions_and_emits_change_log() {
    let store = Arc::new(SqliteStore::open_in_memory().await.unwrap());
    let app = AppServices::from_ports(store.ports(), Arc::new(InMemorySecretStore::default()));

    let bank = app
        .create_bank(CreateQuestionBankInput {
            name: "回收站一致性题库".into(),
            description: None,
        })
        .await
        .unwrap();

    let q1 = app
        .create_question(
            bank.id,
            CreateQuestionInput {
                r#type: "boolean".into(),
                content: "待删除题目 1".into(),
                options: None,
                answer: "正确".into(),
                analysis: None,
            },
        )
        .await
        .unwrap();
    let q2 = app
        .create_question(
            bank.id,
            CreateQuestionInput {
                r#type: "boolean".into(),
                content: "保留题目 2".into(),
                options: None,
                answer: "错误".into(),
                analysis: None,
            },
        )
        .await
        .unwrap();

    app.update_question(
        q1.id,
        CreateQuestionInput {
            r#type: "boolean".into(),
            content: "待删除题目 1（已修订）".into(),
            options: None,
            answer: "正确".into(),
            analysis: Some("保留修订记录".into()),
        },
    )
    .await
    .unwrap();

    let seq_before_delete = app
        .list_changes_since(0, 100)
        .await
        .unwrap()
        .last()
        .unwrap()
        .seq;

    app.delete_questions(&[q1.id]).await.unwrap();
    assert_eq!(app.list_banks().await.unwrap()[0].question_count, 1);
    assert_eq!(
        app.list_trash_questions(Some(bank.id)).await.unwrap().len(),
        1
    );

    let restored_count = app.restore_questions(&[q1.id]).await.unwrap();
    assert_eq!(restored_count, 1);
    assert_eq!(app.list_banks().await.unwrap()[0].question_count, 2);
    assert!(
        app.list_trash_questions(Some(bank.id))
            .await
            .unwrap()
            .is_empty()
    );

    // 恢复后修订历史应完整保留，且非删除题不受影响
    assert_eq!(app.list_question_revisions(q1.id).await.unwrap().len(), 2);
    assert!(app.get_question_by_id(q2.id).await.unwrap().is_some());

    let changes_after = app.list_changes_since(seq_before_delete, 50).await.unwrap();
    assert!(
        changes_after
            .iter()
            .any(|c| c.op == "delete" && c.table_name == "questions" && c.pk == q1.id)
    );
    assert!(
        changes_after
            .iter()
            .any(|c| c.op == "update" && c.table_name == "questions" && c.pk == q1.id)
    );
}

#[tokio::test]
async fn m6_fts5_trigram_search_syncs_with_updates_and_soft_delete() {
    let store = Arc::new(SqliteStore::open_in_memory().await.unwrap());
    let app = AppServices::from_ports(store.ports(), Arc::new(InMemorySecretStore::default()));

    let bank = app
        .create_bank(CreateQuestionBankInput {
            name: "计算机网络".into(),
            description: None,
        })
        .await
        .unwrap();

    let q1 = app
        .create_question(
            bank.id,
            CreateQuestionInput {
                r#type: "short".into(),
                content: "请简述 TCP 三次握手建立连接的过程与目的".into(),
                options: None,
                answer: "SYN -> SYN-ACK -> ACK".into(),
                analysis: Some("防止已失效的连接请求报文段突然传到服务端".into()),
            },
        )
        .await
        .unwrap();

    let _q2 = app
        .create_question(
            bank.id,
            CreateQuestionInput {
                r#type: "boolean".into(),
                content: "HTTP/3 基于 QUIC 与 UDP 传输".into(),
                options: None,
                answer: "正确".into(),
                analysis: None,
            },
        )
        .await
        .unwrap();

    // 1. >= 3 字符中文 FTS5 trigram 命中题干与解析
    let (hits, total) = app
        .search_questions_paginated(bank.id, "三次握手".into(), 0, 20, None)
        .await
        .unwrap();
    assert_eq!(total, 1);
    assert_eq!(hits[0].id, q1.id);

    let (analysis_hits, analysis_total) = app
        .search_questions_paginated(bank.id, "已失效的连接".into(), 0, 20, None)
        .await
        .unwrap();
    assert_eq!(analysis_total, 1);
    assert_eq!(analysis_hits[0].id, q1.id);

    // 2. 1-2 字符短关键词走 LIKE 兜底，不返回空
    let (short_hits, short_total) = app
        .search_questions_paginated(bank.id, "握手".into(), 0, 20, None)
        .await
        .unwrap();
    assert_eq!(short_total, 1);
    assert_eq!(short_hits[0].id, q1.id);

    // 3. 含 FTS5 特殊符号的查询不报错
    let (special_hits, _) = app
        .search_questions_paginated(bank.id, "HTTP/3".into(), 0, 20, None)
        .await
        .unwrap();
    assert_eq!(special_hits.len(), 1);

    // 4. 更新题干后 FTS5 触发器实时同步：旧词消失、新词命中
    app.update_question(
        q1.id,
        CreateQuestionInput {
            r#type: "short".into(),
            content: "请简述 TCP 四次挥手释放连接的过程".into(),
            options: None,
            answer: "FIN -> ACK -> FIN -> ACK".into(),
            analysis: Some("TIME_WAIT 持续 2MSL".into()),
        },
    )
    .await
    .unwrap();
    let (_, old_total) = app
        .search_questions_paginated(bank.id, "三次握手".into(), 0, 20, None)
        .await
        .unwrap();
    assert_eq!(old_total, 0);
    let (new_hits, new_total) = app
        .search_questions_paginated(bank.id, "四次挥手".into(), 0, 20, None)
        .await
        .unwrap();
    assert_eq!(new_total, 1);
    assert_eq!(new_hits[0].id, q1.id);

    // 5. 软删除后搜索不再返回该题
    app.delete_questions(&[q1.id]).await.unwrap();
    let (_, deleted_total) = app
        .search_questions_paginated(bank.id, "四次挥手".into(), 0, 20, None)
        .await
        .unwrap();
    assert_eq!(deleted_total, 0);
}

#[tokio::test]
async fn question_update_preserves_short_rubric_and_extra_fill_answers() {
    let store = Arc::new(SqliteStore::open_in_memory().await.unwrap());
    let app = AppServices::from_ports(store.ports(), Arc::new(InMemorySecretStore::default()));
    let bank = app
        .create_bank(CreateQuestionBankInput {
            name: "载荷保留测试".into(),
            description: None,
        })
        .await
        .unwrap();

    let q_short = app
        .create_question(
            bank.id,
            CreateQuestionInput {
                r#type: "short".into(),
                content: "简述 ACID。".into(),
                options: None,
                answer: "原子性、一致性、隔离性、持久性".into(),
                analysis: None,
            },
        )
        .await
        .unwrap();
    let rich_short = serde_json::to_string(&qp_domain::QuestionKind::Short {
        reference_answer: "原子性、一致性、隔离性、持久性".into(),
        rubric: Some("答出四要素各得 2.5 分".into()),
    })
    .unwrap();
    sqlx::query("UPDATE questions SET payload = ?1 WHERE id = ?2")
        .bind(&rich_short)
        .bind(q_short.id)
        .execute(store.pool())
        .await
        .unwrap();

    let _ = app
        .update_question(
            q_short.id,
            CreateQuestionInput {
                r#type: "short".into(),
                content: "简述数据库事务 ACID。".into(),
                options: None,
                answer: "原子性、一致性、隔离性、持久性".into(),
                analysis: Some("新增解析".into()),
            },
        )
        .await
        .unwrap();
    let after_short: String = sqlx::query_scalar("SELECT payload FROM questions WHERE id = ?1")
        .bind(q_short.id)
        .fetch_one(store.pool())
        .await
        .unwrap();
    assert!(after_short.contains("答出四要素各得 2.5 分"));

    let q_fill = app
        .create_question(
            bank.id,
            CreateQuestionInput {
                r#type: "fill".into(),
                content: "HTTP 默认端口是 ___。".into(),
                options: None,
                answer: "80".into(),
                analysis: None,
            },
        )
        .await
        .unwrap();
    let rich_fill = serde_json::to_string(&qp_domain::QuestionKind::Fill {
        blanks: vec![qp_domain::FillBlankSpec {
            acceptable_answers: vec!["80".into(), "八十".into()],
        }],
    })
    .unwrap();
    sqlx::query("UPDATE questions SET payload = ?1 WHERE id = ?2")
        .bind(&rich_fill)
        .bind(q_fill.id)
        .execute(store.pool())
        .await
        .unwrap();

    let _ = app
        .update_question(
            q_fill.id,
            CreateQuestionInput {
                r#type: "fill".into(),
                content: "HTTP 协议默认端口是 ___。".into(),
                options: None,
                answer: "80".into(),
                analysis: Some("更新题干".into()),
            },
        )
        .await
        .unwrap();
    let after_fill: String = sqlx::query_scalar("SELECT payload FROM questions WHERE id = ?1")
        .bind(q_fill.id)
        .fetch_one(store.pool())
        .await
        .unwrap();
    assert!(after_fill.contains("八十"));
}
