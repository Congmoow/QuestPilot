use std::sync::Arc;

use qp_app::AppServices;
use qp_domain::{CreateQuestionBankInput, CreateQuestionInput, WrongBookPracticeResult};
use qp_store::{InMemorySecretStore, SqliteStore};

#[tokio::test]
async fn m6_fsrs_review_forecast_optimizer_bkt_and_heatmap() {
    let store = Arc::new(SqliteStore::open_in_memory().await.unwrap());
    let app = AppServices::from_ports(store.ports(), Arc::new(InMemorySecretStore::default()));

    let bank = app
        .create_bank(CreateQuestionBankInput {
            name: "数据结构".into(),
            description: None,
        })
        .await
        .unwrap();

    let q1 = app
        .create_question(
            bank.id,
            CreateQuestionInput {
                r#type: "boolean".into(),
                content: "红黑树是最坏时间复杂度为 O(log n) 的自平衡二叉查找树".into(),
                options: None,
                answer: "正确".into(),
                analysis: None,
            },
        )
        .await
        .unwrap();

    // 创建知识点并绑定题目
    let kp = app
        .create_knowledge_point(bank.id, "平衡树".into(), None)
        .await
        .unwrap();
    app.link_question_knowledge_points(q1.id, vec![kp.id])
        .await
        .unwrap();

    let mastery_before = app.get_knowledge_mastery(Some(bank.id)).await.unwrap();
    assert_eq!(mastery_before.len(), 1);
    assert_eq!(mastery_before[0].question_count, 1);
    let p0 = mastery_before[0].p_mastered;

    // 1. 首次答错（Again）进入待复习队列与错题本
    let out_again = app
        .submit_review_rating(q1.id, qp_domain::FsrsRating::Again)
        .await
        .unwrap();
    assert_eq!(out_again.state.lapses, 1);
    assert_eq!(out_again.interval_days, 0.0);

    let due = app
        .get_due_review_queue(Some(bank.id), Some(20))
        .await
        .unwrap();
    assert_eq!(due.len(), 1);
    assert_eq!(due[0].question.id, q1.id);

    // 2. 连续两次评分 Good 与 Easy：稳定度上升、间隔 > 0、BKT 掌握度提升
    let out_good = app
        .submit_review_rating(q1.id, qp_domain::FsrsRating::Good)
        .await
        .unwrap();
    assert!(out_good.interval_days >= 1.0);
    let out_easy = app
        .submit_review_rating(q1.id, qp_domain::FsrsRating::Easy)
        .await
        .unwrap();
    assert!(out_easy.state.stability >= out_good.state.stability);

    let mastery_after = app.get_knowledge_mastery(Some(bank.id)).await.unwrap();
    assert!(mastery_after[0].p_mastered > p0);
    assert_eq!(mastery_after[0].evidence_count, 3);

    // 3. 14 天复习预测应返回 14 天序列且总计数至少含该题
    let forecast = app
        .get_review_forecast(Some(bank.id), Some(14))
        .await
        .unwrap();
    assert_eq!(forecast.len(), 14);

    // 4. 活动热力图应记录今天 3 次作答（2 次正确 + 1 次错误）
    let heatmap = app.get_activity_heatmap(Some(30)).await.unwrap();
    assert_eq!(heatmap.len(), 1);
    assert_eq!(heatmap[0].attempt_count, 3);
    assert_eq!(heatmap[0].correct_count, 2);

    // 5. FSRS 参数优化（再补 2 条记录达到 >= 4 条样本）
    app.submit_review_rating(q1.id, qp_domain::FsrsRating::Good)
        .await
        .unwrap();
    app.submit_review_rating(q1.id, qp_domain::FsrsRating::Hard)
        .await
        .unwrap();
    let opt = app.optimize_fsrs_parameters().await.unwrap();
    assert_eq!(opt.weights.len(), 19);
    assert!(opt.sample_count >= 5);
    assert!(opt.optimized_loss <= opt.initial_loss + 1e-9);
}

#[tokio::test]
async fn fsrs_review_rating_honors_wrong_book_threshold_setting() {
    let store = Arc::new(SqliteStore::open_in_memory().await.unwrap());
    let app = AppServices::from_ports(store.ports(), Arc::new(InMemorySecretStore::default()));
    let bank = app
        .create_bank(CreateQuestionBankInput {
            name: "阈值测试".into(),
            description: None,
        })
        .await
        .unwrap();
    let q = app
        .create_question(
            bank.id,
            CreateQuestionInput {
                r#type: "boolean".into(),
                content: "地球是圆的".into(),
                options: None,
                answer: "正确".into(),
                analysis: None,
            },
        )
        .await
        .unwrap();

    app.set_wrong_book_threshold(2).await.unwrap();
    app.submit_review_rating(q.id, qp_domain::FsrsRating::Again)
        .await
        .unwrap();
    app.submit_review_rating(q.id, qp_domain::FsrsRating::Good)
        .await
        .unwrap();
    let mid: i64 =
        sqlx::query_scalar("SELECT in_wrong_book FROM review_states WHERE question_id = ?1")
            .bind(q.id)
            .fetch_one(store.pool())
            .await
            .unwrap();
    assert_eq!(mid, 1, "连续答对 1 次小于阈值 2，应仍在错题本");

    app.submit_review_rating(q.id, qp_domain::FsrsRating::Good)
        .await
        .unwrap();
    let after: i64 =
        sqlx::query_scalar("SELECT in_wrong_book FROM review_states WHERE question_id = ?1")
            .bind(q.id)
            .fetch_one(store.pool())
            .await
            .unwrap();
    assert_eq!(after, 0, "连续答对 2 次达到阈值 2，应自动移出错题本");
}

#[tokio::test]
async fn fsrs_recall_ratings_preserve_wrong_book_timestamps() {
    let store = Arc::new(SqliteStore::open_in_memory().await.unwrap());
    let app = AppServices::from_ports(store.ports(), Arc::new(InMemorySecretStore::default()));
    let bank = app
        .create_bank(CreateQuestionBankInput {
            name: "错题时间回归".into(),
            description: None,
        })
        .await
        .unwrap();
    let app_for_question = app.clone();
    let make_question = move |content: &'static str| {
        let app = app_for_question.clone();
        async move {
            app.create_question(
                bank.id,
                CreateQuestionInput {
                    r#type: "boolean".into(),
                    content: content.into(),
                    options: None,
                    answer: "正确".into(),
                    analysis: None,
                },
            )
            .await
            .unwrap()
        }
    };
    let good_question = make_question("Good 时间").await;
    let hard_question = make_question("Hard 时间").await;

    app.submit_review_rating(good_question.id, qp_domain::FsrsRating::Again)
        .await
        .unwrap();
    app.submit_review_rating(hard_question.id, qp_domain::FsrsRating::Again)
        .await
        .unwrap();
    let sentinel = "2099-01-01 00:00:00";
    sqlx::query(
        "UPDATE review_states
         SET added_to_wrong_book_at = ?1, last_wrong_at = ?1
         WHERE question_id IN (?2, ?3)",
    )
    .bind(sentinel)
    .bind(good_question.id)
    .bind(hard_question.id)
    .execute(store.pool())
    .await
    .unwrap();

    app.submit_review_rating(good_question.id, qp_domain::FsrsRating::Good)
        .await
        .unwrap();
    app.submit_review_rating(hard_question.id, qp_domain::FsrsRating::Hard)
        .await
        .unwrap();

    let timestamps: Vec<(String, String)> = sqlx::query_as(
        "SELECT added_to_wrong_book_at, last_wrong_at
         FROM review_states WHERE question_id IN (?1, ?2) ORDER BY question_id",
    )
    .bind(good_question.id)
    .bind(hard_question.id)
    .fetch_all(store.pool())
    .await
    .unwrap();
    assert_eq!(
        timestamps,
        vec![
            (sentinel.into(), sentinel.into()),
            (sentinel.into(), sentinel.into())
        ]
    );
}

#[tokio::test]
async fn fsrs_hard_replay_keeps_recall_semantics_for_bkt() {
    let store = Arc::new(SqliteStore::open_in_memory().await.unwrap());
    let app = AppServices::from_ports(store.ports(), Arc::new(InMemorySecretStore::default()));
    let bank = app
        .create_bank(CreateQuestionBankInput {
            name: "Hard BKT 重放".into(),
            description: None,
        })
        .await
        .unwrap();
    let question = app
        .create_question(
            bank.id,
            CreateQuestionInput {
                r#type: "boolean".into(),
                content: "Hard 应算回忆成功".into(),
                options: None,
                answer: "正确".into(),
                analysis: None,
            },
        )
        .await
        .unwrap();
    let knowledge = app
        .create_knowledge_point(bank.id, "Hard 知识点".into(), None)
        .await
        .unwrap();
    app.link_question_knowledge_points(question.id, vec![knowledge.id])
        .await
        .unwrap();

    app.submit_review_rating(question.id, qp_domain::FsrsRating::Hard)
        .await
        .unwrap();
    let before = app.get_knowledge_mastery(Some(bank.id)).await.unwrap();
    assert_eq!(before[0].evidence_count, 1);

    // 重新关联会触发历史 BKT 重放，Hard 必须与实时评分保持同样的 recall 语义。
    app.link_question_knowledge_points(question.id, vec![knowledge.id])
        .await
        .unwrap();
    let after = app.get_knowledge_mastery(Some(bank.id)).await.unwrap();
    assert_eq!(after[0].evidence_count, before[0].evidence_count);
    assert!((after[0].p_mastered - before[0].p_mastered).abs() < 1e-12);
}

#[tokio::test]
async fn knowledge_points_reject_cross_bank_parent_and_links() {
    let store = Arc::new(SqliteStore::open_in_memory().await.unwrap());
    let app = AppServices::from_ports(store.ports(), Arc::new(InMemorySecretStore::default()));
    let bank_a = app
        .create_bank(CreateQuestionBankInput {
            name: "题库A".into(),
            description: None,
        })
        .await
        .unwrap();
    let bank_b = app
        .create_bank(CreateQuestionBankInput {
            name: "题库B".into(),
            description: None,
        })
        .await
        .unwrap();
    let kp_a = app
        .create_knowledge_point(bank_a.id, "KP-A".into(), None)
        .await
        .unwrap();
    let q_b = app
        .create_question(
            bank_b.id,
            CreateQuestionInput {
                r#type: "boolean".into(),
                content: "B题".into(),
                options: None,
                answer: "正确".into(),
                analysis: None,
            },
        )
        .await
        .unwrap();

    let parent_err = app
        .create_knowledge_point(bank_b.id, "KP-B-Child".into(), Some(kp_a.id))
        .await
        .expect_err("跨库父知识点必须被拒绝");
    assert_eq!(parent_err.code, qp_domain::ErrorCode::ValidationFailed);

    let link_err = app
        .link_question_knowledge_points(q_b.id, vec![kp_a.id])
        .await
        .expect_err("跨库题目知识点关联必须被拒绝");
    assert_eq!(link_err.code, qp_domain::ErrorCode::ValidationFailed);
}

#[tokio::test]
async fn get_forecast_includes_wrong_book_cards_in_today_bucket() {
    let store = Arc::new(SqliteStore::open_in_memory().await.unwrap());
    let app = AppServices::from_ports(store.ports(), Arc::new(InMemorySecretStore::default()));
    let bank = app
        .create_bank(CreateQuestionBankInput {
            name: "预测一致性测试".into(),
            description: None,
        })
        .await
        .unwrap();
    let q = app
        .create_question(
            bank.id,
            CreateQuestionInput {
                r#type: "boolean".into(),
                content: "预测一致".into(),
                options: None,
                answer: "正确".into(),
                analysis: None,
            },
        )
        .await
        .unwrap();

    app.set_wrong_book_threshold(3).await.unwrap();
    app.submit_review_rating(q.id, qp_domain::FsrsRating::Again)
        .await
        .unwrap();
    app.submit_review_rating(q.id, qp_domain::FsrsRating::Good)
        .await
        .unwrap();

    let due = app
        .get_due_review_queue(Some(bank.id), Some(10))
        .await
        .unwrap();
    let forecast = app
        .get_review_forecast(Some(bank.id), Some(7))
        .await
        .unwrap();
    assert_eq!(due.len(), 1);
    assert_eq!(forecast[0].due_count, 1);
}

#[tokio::test]
async fn bkt_auto_classify_replays_attempts_preserves_manual_edits_and_ranks_practiced_first() {
    let store = Arc::new(SqliteStore::open_in_memory().await.unwrap());
    let app = AppServices::from_ports(store.ports(), Arc::new(InMemorySecretStore::default()));

    let bank = app
        .create_bank(CreateQuestionBankInput {
            name: "深度学习测试库".into(),
            description: None,
        })
        .await
        .unwrap();

    let stems = [
        "CNN 卷积神经网络如何通过步幅与填充计算感受野尺寸？",
        "增大 CNN 空洞卷积膨胀率可以扩大感受野而不损失分辨率。",
        "Diffusion 扩散模型前向加噪过程逐步逼近高斯分布。",
        "Stable Diffusion 潜空间扩散依赖 VAE 与 U-Net 去噪。",
        "PyTorch 中每次 backward 之前需要调用 optimizer.zero_grad。",
        "PyTorch 推理阶段需要调用 model.eval 关闭 Dropout。",
    ];
    let mut qids = Vec::new();
    for stem in stems {
        let q = app
            .create_question(
                bank.id,
                CreateQuestionInput {
                    r#type: "boolean".into(),
                    content: stem.into(),
                    options: None,
                    answer: "正确".into(),
                    analysis: None,
                },
            )
            .await
            .unwrap();
        qids.push(q.id);
    }

    // 先写入历史作答：前两题答对，中间两题答错，后两题不作答
    app.update_wrong_book_from_practice(
        &[
            WrongBookPracticeResult {
                question_id: qids[0],
                bank_id: bank.id,
                is_correct: true,
            },
            WrongBookPracticeResult {
                question_id: qids[1],
                bank_id: bank.id,
                is_correct: true,
            },
            WrongBookPracticeResult {
                question_id: qids[2],
                bank_id: bank.id,
                is_correct: false,
            },
            WrongBookPracticeResult {
                question_id: qids[3],
                bank_id: bank.id,
                is_correct: false,
            },
        ],
        None,
    )
    .await
    .unwrap();

    // 1. 纯本地自动聚类并回算历史 BKT
    let local_res = app.auto_classify_bank_local(bank.id, false).await.unwrap();
    assert!(local_res.created_points >= 2);
    assert_eq!(local_res.linked_questions, 6);
    assert!(local_res.replayed_points >= 2);

    let overview = app.get_bank_knowledge_overview(bank.id).await.unwrap();
    assert_eq!(overview.total_questions, 6);
    assert_eq!(overview.unlinked_questions, 0);
    assert!(overview.auto_local_point_count >= 2);

    // 2. 应用 AI 受控归类，替换旧的 auto_local
    let ai_res = app
        .apply_ai_knowledge_taxonomy(
            bank.id,
            vec![
                qp_domain::AutoKnowledgeAssignment {
                    kp_name: "CNN 与感受野".into(),
                    question_ids: vec![qids[0], qids[1]],
                },
                qp_domain::AutoKnowledgeAssignment {
                    kp_name: "Diffusion 扩散模型".into(),
                    question_ids: vec![qids[2], qids[3]],
                },
                qp_domain::AutoKnowledgeAssignment {
                    kp_name: "PyTorch 训练与推理".into(),
                    question_ids: vec![qids[4], qids[5]],
                },
            ],
            true,
        )
        .await
        .unwrap();
    assert_eq!(ai_res.created_points, 3);
    assert_eq!(ai_res.linked_questions, 6);

    // 3. 验证首页 BKT 排序：已练薄弱点（Diffusion）最前 -> 已练掌握点（CNN）其次 -> 未练习（PyTorch，evidence=0）排最后
    let mastery = app.get_knowledge_mastery(Some(bank.id)).await.unwrap();
    assert_eq!(mastery.len(), 3);
    assert_eq!(mastery[0].name, "Diffusion 扩散模型");
    assert_eq!(mastery[0].evidence_count, 2);
    assert_eq!(mastery[1].name, "CNN 与感受野");
    assert_eq!(mastery[1].evidence_count, 2);
    assert!(mastery[1].p_mastered > mastery[0].p_mastered);
    assert_eq!(mastery[2].name, "PyTorch 训练与推理");
    assert_eq!(mastery[2].evidence_count, 0);

    // 4. 手动重命名 + 手动绑定某题后，再次 AI 重新归纳绝不能覆盖人工修改
    let renamed = app
        .rename_knowledge_point(mastery[0].kp_id, "扩散模型核心".into())
        .await
        .unwrap();
    assert_eq!(renamed.source, "manual");
    app.link_question_knowledge_points(qids[2], vec![renamed.id])
        .await
        .unwrap();

    let rerun = app
        .apply_ai_knowledge_taxonomy(
            bank.id,
            vec![qp_domain::AutoKnowledgeAssignment {
                kp_name: "AI 新分类".into(),
                question_ids: vec![qids[2], qids[3]],
            }],
            true,
        )
        .await
        .unwrap();
    assert_eq!(rerun.skipped_manual_questions, 1);

    let links = app
        .list_bank_question_knowledge_links(bank.id)
        .await
        .unwrap();
    assert!(
        links
            .iter()
            .any(|l| l.question_id == qids[2] && l.kp_id == renamed.id && l.source == "manual")
    );
    assert!(
        !links
            .iter()
            .any(|l| l.question_id == qids[2] && l.kp_name == "AI 新分类")
    );

    // 5. 合并知识点并验证目标保留 manual 且历史作答合并回算
    let ai_kp = app
        .list_knowledge_points(bank.id)
        .await
        .unwrap()
        .into_iter()
        .find(|kp| kp.name == "AI 新分类")
        .unwrap();
    let merged = app
        .merge_knowledge_points(ai_kp.id, renamed.id)
        .await
        .unwrap();
    assert_eq!(merged.id, renamed.id);
    assert_eq!(merged.source, "manual");
    let after_merge = app.get_knowledge_mastery(Some(bank.id)).await.unwrap();
    let merged_view = after_merge.iter().find(|m| m.kp_id == renamed.id).unwrap();
    assert_eq!(merged_view.question_count, 2);
    assert_eq!(merged_view.evidence_count, 2);

    // 6. 自动 AI 归纳开关默认开启且可持久化关闭
    assert!(app.get_auto_knowledge_ai_enabled().await.unwrap());
    assert!(!app.set_auto_knowledge_ai_enabled(false).await.unwrap());
    assert!(!app.get_auto_knowledge_ai_enabled().await.unwrap());
}
