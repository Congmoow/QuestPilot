use async_trait::async_trait;
use qp_app::QuestionPort;
use qp_domain::{
    CreateQuestionInput, DbChangedBatch, DedupResult, DomainError, ErrorCode, ImportError,
    ImportResult, Question, QuestionKind, QuestionRevision, compute_content_hash, group_duplicates,
};
use serde_json::{Value, json};
use sqlx::{Row, SqlitePool};
use tokio::sync::broadcast;

use crate::change_log::{add_operation_log_tx, publish_changes, record_change_tx};
use crate::rows::{
    bank_exists, find_question_by_id, find_questions_by_ids, map_question_row, touch_bank_tx,
};

pub struct QuestionRepo {
    pool: SqlitePool,
    change_tx: broadcast::Sender<DbChangedBatch>,
}

impl QuestionRepo {
    pub(crate) fn new(pool: SqlitePool, change_tx: broadcast::Sender<DbChangedBatch>) -> Self {
        Self { pool, change_tx }
    }
}

#[async_trait]
impl QuestionPort for QuestionRepo {
    async fn create(
        &self,
        bank_id: i64,
        data: CreateQuestionInput,
    ) -> Result<Question, DomainError> {
        if !bank_exists(&self.pool, bank_id).await? {
            return Err(DomainError::not_found(
                ErrorCode::BankNotFound,
                "题库不存在",
            ));
        }

        let kind = QuestionKind::from_legacy(
            &data.r#type,
            &data.content,
            data.options.as_ref(),
            &data.answer,
        )?;
        let stem_md = data.content.trim().to_string();
        let analysis_md = data.analysis.and_then(|s| {
            let t = s.trim();
            if t.is_empty() {
                None
            } else {
                Some(t.to_string())
            }
        });
        let payload_json = serde_json::to_string(&kind)
            .map_err(|e| DomainError::Database(format!("序列化题目载荷失败: {e}")))?;
        let content_hash = compute_content_hash(&stem_md, &kind);

        let mut tx = self
            .pool
            .begin_with("BEGIN IMMEDIATE")
            .await
            .map_err(|e| DomainError::Database(format!("开启创建题目事务失败: {e}")))?;

        let res = sqlx::query(
            "INSERT INTO questions
               (bank_id, kind, stem_md, payload, analysis_md, content_hash, version, deleted_at, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, 1, NULL, datetime('now'), datetime('now'))",
        )
        .bind(bank_id)
        .bind(kind.kind_str())
        .bind(&stem_md)
        .bind(&payload_json)
        .bind(&analysis_md)
        .bind(&content_hash)
        .execute(&mut *tx)
        .await
        .map_err(|e| DomainError::Database(format!("创建题目失败: {e}")))?;

        let id = res.last_insert_rowid();
        let snapshot = json!({
            "kind": kind,
            "stemMd": stem_md,
            "analysisMd": analysis_md,
        })
        .to_string();

        sqlx::query(
            "INSERT INTO question_revisions (question_id, version, snapshot, created_at)
             VALUES (?1, 1, ?2, datetime('now'))",
        )
        .bind(id)
        .bind(&snapshot)
        .execute(&mut *tx)
        .await
        .map_err(|e| DomainError::Database(format!("写入题目版本快照失败: {e}")))?;

        touch_bank_tx(&mut tx, bank_id).await?;
        add_operation_log_tx(&mut tx, "添加题目", &format!("题库 ID {bank_id} 新增题目")).await?;
        let change = record_change_tx(&mut tx, "questions", id, "insert").await?;
        tx.commit()
            .await
            .map_err(|e| DomainError::Database(format!("提交创建题目事务失败: {e}")))?;
        publish_changes(&self.change_tx, vec![change]);

        find_question_by_id(&self.pool, id)
            .await?
            .ok_or_else(|| DomainError::Database("创建题目后读取失败".to_string()))
    }

    async fn create_batch(
        &self,
        bank_id: i64,
        questions: Vec<CreateQuestionInput>,
    ) -> Result<ImportResult, DomainError> {
        if bank_id <= 0 || !bank_exists(&self.pool, bank_id).await? {
            return Err(DomainError::not_found(
                ErrorCode::BankNotFound,
                "题库不存在",
            ));
        }
        if questions.is_empty() {
            return Err(DomainError::validation(
                ErrorCode::ValidationFailed,
                "题目列表不能为空",
            ));
        }

        let mut valid_rows = Vec::new();
        let mut errors = Vec::new();

        for (index, item) in questions.into_iter().enumerate() {
            match QuestionKind::from_legacy(
                &item.r#type,
                &item.content,
                item.options.as_ref(),
                &item.answer,
            ) {
                Ok(kind) => {
                    let stem_md = item.content.trim().to_string();
                    let analysis_md = item.analysis.and_then(|s| {
                        let t = s.trim();
                        if t.is_empty() {
                            None
                        } else {
                            Some(t.to_string())
                        }
                    });
                    let content_hash = compute_content_hash(&stem_md, &kind);
                    valid_rows.push((kind, stem_md, analysis_md, content_hash));
                }
                Err(err) => {
                    errors.push(ImportError {
                        index,
                        message: err.to_string(),
                    });
                }
            }
        }

        let success = valid_rows.len();
        let failed = errors.len();

        if success > 0 {
            let mut tx = self
                .pool
                .begin_with("BEGIN IMMEDIATE")
                .await
                .map_err(|e| DomainError::Database(format!("开启批量导入事务失败: {e}")))?;
            let mut changes = Vec::with_capacity(valid_rows.len());

            for (kind, stem_md, analysis_md, content_hash) in valid_rows {
                let payload_json = serde_json::to_string(&kind)
                    .map_err(|e| DomainError::Database(format!("序列化题目载荷失败: {e}")))?;
                let res = sqlx::query(
                    "INSERT INTO questions
                       (bank_id, kind, stem_md, payload, analysis_md, content_hash, version, deleted_at, created_at, updated_at)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, 1, NULL, datetime('now'), datetime('now'))",
                )
                .bind(bank_id)
                .bind(kind.kind_str())
                .bind(&stem_md)
                .bind(&payload_json)
                .bind(&analysis_md)
                .bind(&content_hash)
                .execute(&mut *tx)
                .await
                .map_err(|e| DomainError::Database(format!("批量写入题目失败: {e}")))?;

                let qid = res.last_insert_rowid();
                let snapshot = json!({
                    "kind": kind,
                    "stemMd": stem_md,
                    "analysisMd": analysis_md,
                })
                .to_string();
                sqlx::query(
                    "INSERT INTO question_revisions (question_id, version, snapshot, created_at)
                     VALUES (?1, 1, ?2, datetime('now'))",
                )
                .bind(qid)
                .bind(&snapshot)
                .execute(&mut *tx)
                .await
                .map_err(|e| DomainError::Database(format!("批量写入版本快照失败: {e}")))?;

                changes.push(record_change_tx(&mut tx, "questions", qid, "insert").await?);
            }

            touch_bank_tx(&mut tx, bank_id).await?;
            add_operation_log_tx(
                &mut tx,
                "批量导入",
                &format!("导入 {success} 道题目（失败 {failed} 道）"),
            )
            .await?;
            tx.commit()
                .await
                .map_err(|e| DomainError::Database(format!("提交批量导入事务失败: {e}")))?;
            publish_changes(&self.change_tx, changes);
        }

        Ok(ImportResult {
            success,
            failed,
            errors,
        })
    }

    async fn get_by_bank_paginated(
        &self,
        bank_id: i64,
        offset: u32,
        limit: u32,
        question_type: Option<&str>,
    ) -> Result<(Vec<Question>, i64), DomainError> {
        self.search_paginated(bank_id, "", offset, limit, question_type)
            .await
    }

    async fn search_paginated(
        &self,
        bank_id: i64,
        keyword: &str,
        offset: u32,
        limit: u32,
        question_type: Option<&str>,
    ) -> Result<(Vec<Question>, i64), DomainError> {
        let safe_limit = i64::from(limit.clamp(1, 1000));
        let safe_offset = i64::from(offset);
        let kw = keyword.trim();
        let qt = question_type.map(str::trim).filter(|s| !s.is_empty());

        let (rows, total) = match (kw.is_empty(), qt) {
            (true, None) => {
                let rows = sqlx::query(
                    "SELECT id, bank_id, kind, stem_md, payload, analysis_md, created_at, updated_at
                     FROM questions
                     WHERE bank_id = ?1 AND deleted_at IS NULL
                     ORDER BY created_at DESC, id DESC
                     LIMIT ?2 OFFSET ?3",
                )
                .bind(bank_id)
                .bind(safe_limit)
                .bind(safe_offset)
                .fetch_all(&self.pool)
                .await
                .map_err(|e| DomainError::Database(format!("查询题目列表失败: {e}")))?;

                let total: i64 = sqlx::query_scalar(
                    "SELECT COUNT(*) FROM questions WHERE bank_id = ?1 AND deleted_at IS NULL",
                )
                .bind(bank_id)
                .fetch_one(&self.pool)
                .await
                .map_err(|e| DomainError::Database(format!("统计题目总数失败: {e}")))?;
                (rows, total)
            }
            (true, Some(kind)) => {
                let rows = sqlx::query(
                    "SELECT id, bank_id, kind, stem_md, payload, analysis_md, created_at, updated_at
                     FROM questions
                     WHERE bank_id = ?1 AND deleted_at IS NULL AND kind = ?2
                     ORDER BY created_at DESC, id DESC
                     LIMIT ?3 OFFSET ?4",
                )
                .bind(bank_id)
                .bind(kind)
                .bind(safe_limit)
                .bind(safe_offset)
                .fetch_all(&self.pool)
                .await
                .map_err(|e| DomainError::Database(format!("按题型查询题目失败: {e}")))?;

                let total: i64 = sqlx::query_scalar(
                    "SELECT COUNT(*) FROM questions WHERE bank_id = ?1 AND deleted_at IS NULL AND kind = ?2",
                )
                .bind(bank_id)
                .bind(kind)
                .fetch_one(&self.pool)
                .await
                .map_err(|e| DomainError::Database(format!("按题型统计题目失败: {e}")))?;
                (rows, total)
            }
            (false, None) => {
                if kw.chars().count() >= 3 {
                    let fts_query = format!("\"{}\"", kw.replace('"', "\"\""));
                    let rows = sqlx::query(
                        "SELECT q.id, q.bank_id, q.kind, q.stem_md, q.payload, q.analysis_md, q.created_at, q.updated_at
                         FROM questions q
                         INNER JOIN questions_fts f ON q.id = f.rowid
                         WHERE q.bank_id = ?1 AND q.deleted_at IS NULL AND questions_fts MATCH ?2
                         ORDER BY bm25(questions_fts), q.created_at DESC, q.id DESC
                         LIMIT ?3 OFFSET ?4",
                    )
                    .bind(bank_id)
                    .bind(&fts_query)
                    .bind(safe_limit)
                    .bind(safe_offset)
                    .fetch_all(&self.pool)
                    .await
                    .map_err(|e| DomainError::Database(format!("FTS5 搜索题目失败: {e}")))?;

                    let total: i64 = sqlx::query_scalar(
                        "SELECT COUNT(*)
                         FROM questions q
                         INNER JOIN questions_fts f ON q.id = f.rowid
                         WHERE q.bank_id = ?1 AND q.deleted_at IS NULL AND questions_fts MATCH ?2",
                    )
                    .bind(bank_id)
                    .bind(&fts_query)
                    .fetch_one(&self.pool)
                    .await
                    .map_err(|e| DomainError::Database(format!("统计 FTS5 搜索结果失败: {e}")))?;
                    (rows, total)
                } else {
                    let like_kw = format!("%{kw}%");
                    let rows = sqlx::query(
                        "SELECT id, bank_id, kind, stem_md, payload, analysis_md, created_at, updated_at
                         FROM questions
                         WHERE bank_id = ?1 AND deleted_at IS NULL
                           AND (stem_md LIKE ?2 OR COALESCE(analysis_md, '') LIKE ?2)
                         ORDER BY created_at DESC, id DESC
                         LIMIT ?3 OFFSET ?4",
                    )
                    .bind(bank_id)
                    .bind(&like_kw)
                    .bind(safe_limit)
                    .bind(safe_offset)
                    .fetch_all(&self.pool)
                    .await
                    .map_err(|e| DomainError::Database(format!("搜索题目失败: {e}")))?;

                    let total: i64 = sqlx::query_scalar(
                        "SELECT COUNT(*) FROM questions
                         WHERE bank_id = ?1 AND deleted_at IS NULL
                           AND (stem_md LIKE ?2 OR COALESCE(analysis_md, '') LIKE ?2)",
                    )
                    .bind(bank_id)
                    .bind(&like_kw)
                    .fetch_one(&self.pool)
                    .await
                    .map_err(|e| DomainError::Database(format!("统计搜索结果失败: {e}")))?;
                    (rows, total)
                }
            }
            (false, Some(kind)) => {
                if kw.chars().count() >= 3 {
                    let fts_query = format!("\"{}\"", kw.replace('"', "\"\""));
                    let rows = sqlx::query(
                        "SELECT q.id, q.bank_id, q.kind, q.stem_md, q.payload, q.analysis_md, q.created_at, q.updated_at
                         FROM questions q
                         INNER JOIN questions_fts f ON q.id = f.rowid
                         WHERE q.bank_id = ?1 AND q.deleted_at IS NULL AND q.kind = ?2 AND questions_fts MATCH ?3
                         ORDER BY bm25(questions_fts), q.created_at DESC, q.id DESC
                         LIMIT ?4 OFFSET ?5",
                    )
                    .bind(bank_id)
                    .bind(kind)
                    .bind(&fts_query)
                    .bind(safe_limit)
                    .bind(safe_offset)
                    .fetch_all(&self.pool)
                    .await
                    .map_err(|e| DomainError::Database(format!("按题型 FTS5 搜索题目失败: {e}")))?;

                    let total: i64 = sqlx::query_scalar(
                        "SELECT COUNT(*)
                         FROM questions q
                         INNER JOIN questions_fts f ON q.id = f.rowid
                         WHERE q.bank_id = ?1 AND q.deleted_at IS NULL AND q.kind = ?2 AND questions_fts MATCH ?3",
                    )
                    .bind(bank_id)
                    .bind(kind)
                    .bind(&fts_query)
                    .fetch_one(&self.pool)
                    .await
                    .map_err(|e| DomainError::Database(format!("统计 FTS5 搜索结果失败: {e}")))?;
                    (rows, total)
                } else {
                    let like_kw = format!("%{kw}%");
                    let rows = sqlx::query(
                        "SELECT id, bank_id, kind, stem_md, payload, analysis_md, created_at, updated_at
                         FROM questions
                         WHERE bank_id = ?1 AND deleted_at IS NULL
                           AND (stem_md LIKE ?2 OR COALESCE(analysis_md, '') LIKE ?2) AND kind = ?3
                         ORDER BY created_at DESC, id DESC
                         LIMIT ?4 OFFSET ?5",
                    )
                    .bind(bank_id)
                    .bind(&like_kw)
                    .bind(kind)
                    .bind(safe_limit)
                    .bind(safe_offset)
                    .fetch_all(&self.pool)
                    .await
                    .map_err(|e| DomainError::Database(format!("按题型搜索题目失败: {e}")))?;

                    let total: i64 = sqlx::query_scalar(
                        "SELECT COUNT(*) FROM questions
                         WHERE bank_id = ?1 AND deleted_at IS NULL
                           AND (stem_md LIKE ?2 OR COALESCE(analysis_md, '') LIKE ?2) AND kind = ?3",
                    )
                    .bind(bank_id)
                    .bind(&like_kw)
                    .bind(kind)
                    .fetch_one(&self.pool)
                    .await
                    .map_err(|e| DomainError::Database(format!("统计搜索结果失败: {e}")))?;
                    (rows, total)
                }
            }
        };

        let mut questions = Vec::with_capacity(rows.len());
        for row in &rows {
            questions.push(map_question_row(row)?);
        }
        Ok((questions, total))
    }

    async fn get_random(
        &self,
        bank_id: i64,
        limit: Option<u32>,
        question_type: Option<&str>,
    ) -> Result<Vec<Question>, DomainError> {
        let safe_limit = i64::from(limit.unwrap_or(20).clamp(1, 1000));
        let qt = question_type.map(str::trim).filter(|s| !s.is_empty());

        let rows = if let Some(kind) = qt {
            sqlx::query(
                "SELECT id, bank_id, kind, stem_md, payload, analysis_md, created_at, updated_at
                 FROM questions
                 WHERE bank_id = ?1 AND deleted_at IS NULL AND kind = ?2
                 ORDER BY RANDOM()
                 LIMIT ?3",
            )
            .bind(bank_id)
            .bind(kind)
            .bind(safe_limit)
            .fetch_all(&self.pool)
            .await
        } else {
            sqlx::query(
                "SELECT id, bank_id, kind, stem_md, payload, analysis_md, created_at, updated_at
                 FROM questions
                 WHERE bank_id = ?1 AND deleted_at IS NULL
                 ORDER BY RANDOM()
                 LIMIT ?2",
            )
            .bind(bank_id)
            .bind(safe_limit)
            .fetch_all(&self.pool)
            .await
        }
        .map_err(|e| DomainError::Database(format!("随机抽题失败: {e}")))?;

        let mut questions = Vec::with_capacity(rows.len());
        for row in &rows {
            questions.push(map_question_row(row)?);
        }
        Ok(questions)
    }

    async fn find_by_id(&self, id: i64) -> Result<Option<Question>, DomainError> {
        find_question_by_id(&self.pool, id).await
    }

    async fn find_by_ids(&self, ids: &[i64]) -> Result<Vec<Question>, DomainError> {
        find_questions_by_ids(&self.pool, ids).await
    }

    async fn list_filtered_paginated(
        &self,
        bank_id: Option<i64>,
        only_without_analysis: bool,
        question_type: Option<&str>,
        offset: u32,
        limit: u32,
    ) -> Result<(Vec<Question>, i64), DomainError> {
        let safe_limit = i64::from(limit.clamp(1, 50));
        let safe_offset = i64::from(offset);
        let clean_bank_id = bank_id.filter(|v| *v > 0);
        let clean_type = question_type
            .map(str::trim)
            .filter(|s| !s.is_empty() && *s != "all");

        let mut conditions = vec!["deleted_at IS NULL".to_string()];
        if clean_bank_id.is_some() {
            conditions.push("bank_id = ?".to_string());
        }
        if only_without_analysis {
            conditions.push("(analysis_md IS NULL OR TRIM(analysis_md) = '')".to_string());
        }
        if clean_type.is_some() {
            conditions.push("kind = ?".to_string());
        }
        let where_clause = conditions.join(" AND ");

        let count_sql = format!("SELECT COUNT(*) FROM questions WHERE {where_clause}");
        let mut count_q = sqlx::query_scalar::<_, i64>(&count_sql);
        if let Some(bid) = clean_bank_id {
            count_q = count_q.bind(bid);
        }
        if let Some(kind) = clean_type {
            count_q = count_q.bind(kind);
        }
        let total = count_q
            .fetch_one(&self.pool)
            .await
            .map_err(|e| DomainError::Database(format!("统计筛选题目数量失败: {e}")))?;

        let list_sql = format!(
            "SELECT id, bank_id, kind, stem_md, payload, analysis_md, created_at, updated_at
             FROM questions
             WHERE {where_clause}
             ORDER BY id ASC
             LIMIT ? OFFSET ?"
        );
        let mut list_q = sqlx::query(&list_sql);
        if let Some(bid) = clean_bank_id {
            list_q = list_q.bind(bid);
        }
        if let Some(kind) = clean_type {
            list_q = list_q.bind(kind);
        }
        let rows = list_q
            .bind(safe_limit)
            .bind(safe_offset)
            .fetch_all(&self.pool)
            .await
            .map_err(|e| DomainError::Database(format!("筛选题目列表失败: {e}")))?;

        let mut questions = Vec::with_capacity(rows.len());
        for row in &rows {
            questions.push(map_question_row(row)?);
        }
        Ok((questions, total))
    }

    async fn get_analysis_counts_by_bank(&self) -> Result<Vec<(i64, i64)>, DomainError> {
        let rows = sqlx::query(
            "SELECT bank_id, COUNT(*) AS cnt
             FROM questions
             WHERE deleted_at IS NULL
               AND analysis_md IS NOT NULL
               AND TRIM(analysis_md) <> ''
             GROUP BY bank_id",
        )
        .fetch_all(&self.pool)
        .await
        .map_err(|e| DomainError::Database(format!("统计各题库解析覆盖率失败: {e}")))?;

        Ok(rows
            .into_iter()
            .map(|r| (r.get("bank_id"), r.get("cnt")))
            .collect())
    }

    async fn update(
        &self,
        id: i64,
        data: CreateQuestionInput,
    ) -> Result<Option<Question>, DomainError> {
        let parsed_kind = QuestionKind::from_legacy(
            &data.r#type,
            &data.content,
            data.options.as_ref(),
            &data.answer,
        )?;
        let stem_md = data.content.trim().to_string();
        let analysis_md = data.analysis.and_then(|s| {
            let t = s.trim();
            if t.is_empty() {
                None
            } else {
                Some(t.to_string())
            }
        });

        let mut tx = self
            .pool
            .begin_with("BEGIN IMMEDIATE")
            .await
            .map_err(|e| DomainError::Database(format!("开启更新题目事务失败: {e}")))?;

        let existing = sqlx::query(
            "SELECT bank_id, version, payload FROM questions WHERE id = ?1 AND deleted_at IS NULL",
        )
        .bind(id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(|e| DomainError::Database(format!("读取待更新题目失败: {e}")))?;

        let Some(existing_row) = existing else {
            return Ok(None);
        };
        let bank_id: i64 = existing_row.get("bank_id");
        let next_version: i64 = existing_row.get::<i64, _>("version") + 1;
        let existing_payload: String = existing_row.get("payload");
        let existing_kind = serde_json::from_str::<QuestionKind>(&existing_payload).ok();

        let kind = match (parsed_kind, existing_kind) {
            (
                QuestionKind::Short {
                    reference_answer,
                    rubric: None,
                },
                Some(QuestionKind::Short {
                    rubric: Some(prev_rubric),
                    ..
                }),
            ) => QuestionKind::Short {
                reference_answer,
                rubric: Some(prev_rubric),
            },
            (
                QuestionKind::Fill { mut blanks },
                Some(QuestionKind::Fill {
                    blanks: prev_blanks,
                }),
            ) if blanks.len() == prev_blanks.len() => {
                for (new_blank, old_blank) in blanks.iter_mut().zip(prev_blanks) {
                    if let (Some(new_primary), Some(old_primary)) = (
                        new_blank.acceptable_answers.first(),
                        old_blank.acceptable_answers.first(),
                    ) && new_primary.trim().eq_ignore_ascii_case(old_primary.trim())
                        && old_blank.acceptable_answers.len() > 1
                    {
                        for extra in old_blank.acceptable_answers.into_iter().skip(1) {
                            if !new_blank
                                .acceptable_answers
                                .iter()
                                .any(|a| a.eq_ignore_ascii_case(&extra))
                            {
                                new_blank.acceptable_answers.push(extra);
                            }
                        }
                    }
                }
                QuestionKind::Fill { blanks }
            }
            (incoming, _) => incoming,
        };

        let payload_json = serde_json::to_string(&kind)
            .map_err(|e| DomainError::Database(format!("序列化题目载荷失败: {e}")))?;
        let content_hash = compute_content_hash(&stem_md, &kind);

        sqlx::query(
            "UPDATE questions
             SET kind = ?1, stem_md = ?2, payload = ?3, analysis_md = ?4,
                 content_hash = ?5, version = ?6, updated_at = datetime('now')
             WHERE id = ?7",
        )
        .bind(kind.kind_str())
        .bind(&stem_md)
        .bind(&payload_json)
        .bind(&analysis_md)
        .bind(&content_hash)
        .bind(next_version)
        .bind(id)
        .execute(&mut *tx)
        .await
        .map_err(|e| DomainError::Database(format!("更新题目失败: {e}")))?;

        sqlx::query("DELETE FROM question_embeddings WHERE question_id = ?1")
            .bind(id)
            .execute(&mut *tx)
            .await
            .map_err(|e| DomainError::Database(format!("清理过期题目向量缓存失败: {e}")))?;

        let snapshot = json!({
            "kind": kind,
            "stemMd": stem_md,
            "analysisMd": analysis_md,
        })
        .to_string();
        sqlx::query(
            "INSERT INTO question_revisions (question_id, version, snapshot, created_at)
             VALUES (?1, ?2, ?3, datetime('now'))",
        )
        .bind(id)
        .bind(next_version)
        .bind(&snapshot)
        .execute(&mut *tx)
        .await
        .map_err(|e| DomainError::Database(format!("写入题目版本快照失败: {e}")))?;

        touch_bank_tx(&mut tx, bank_id).await?;
        add_operation_log_tx(
            &mut tx,
            "更新题目",
            &format!("更新题目 ID: {id} (v{next_version})"),
        )
        .await?;
        let change = record_change_tx(&mut tx, "questions", id, "update").await?;
        tx.commit()
            .await
            .map_err(|e| DomainError::Database(format!("提交更新题目事务失败: {e}")))?;
        publish_changes(&self.change_tx, vec![change]);

        find_question_by_id(&self.pool, id).await
    }

    async fn soft_delete(&self, ids: &[i64]) -> Result<(), DomainError> {
        if ids.is_empty() {
            return Ok(());
        }
        let mut tx = self
            .pool
            .begin_with("BEGIN IMMEDIATE")
            .await
            .map_err(|e| DomainError::Database(format!("开启软删除事务失败: {e}")))?;

        let mut touched_banks = Vec::new();
        let mut changes = Vec::new();
        for &id in ids {
            if let Some(bank_id) = sqlx::query_scalar::<_, i64>(
                "SELECT bank_id FROM questions WHERE id = ?1 AND deleted_at IS NULL",
            )
            .bind(id)
            .fetch_optional(&mut *tx)
            .await
            .map_err(|e| DomainError::Database(e.to_string()))?
            {
                if !touched_banks.contains(&bank_id) {
                    touched_banks.push(bank_id);
                }
                sqlx::query(
                    "UPDATE questions SET deleted_at = datetime('now'), updated_at = datetime('now') WHERE id = ?1",
                )
                .bind(id)
                .execute(&mut *tx)
                .await
                .map_err(|e| DomainError::Database(format!("软删除题目失败: {e}")))?;
                changes.push(record_change_tx(&mut tx, "questions", id, "delete").await?);
            }
        }

        for bank_id in touched_banks {
            touch_bank_tx(&mut tx, bank_id).await?;
        }
        add_operation_log_tx(
            &mut tx,
            "移入回收站",
            &format!("移入回收站 {} 道题目", ids.len()),
        )
        .await?;
        tx.commit()
            .await
            .map_err(|e| DomainError::Database(format!("提交软删除事务失败: {e}")))?;
        publish_changes(&self.change_tx, changes);
        Ok(())
    }

    async fn restore(&self, ids: &[i64]) -> Result<u64, DomainError> {
        if ids.is_empty() {
            return Ok(0);
        }
        let mut tx = self
            .pool
            .begin_with("BEGIN IMMEDIATE")
            .await
            .map_err(|e| DomainError::Database(format!("开启恢复题目事务失败: {e}")))?;

        let mut restored = 0u64;
        let mut changes = Vec::new();
        for &id in ids {
            let res = sqlx::query(
                "UPDATE questions SET deleted_at = NULL, updated_at = datetime('now')
                 WHERE id = ?1 AND deleted_at IS NOT NULL",
            )
            .bind(id)
            .execute(&mut *tx)
            .await
            .map_err(|e| DomainError::Database(format!("恢复题目失败: {e}")))?;
            if res.rows_affected() > 0 {
                restored += res.rows_affected();
                changes.push(record_change_tx(&mut tx, "questions", id, "update").await?);
            }
        }
        if restored > 0 {
            add_operation_log_tx(
                &mut tx,
                "恢复题目",
                &format!("从回收站恢复 {restored} 道题目"),
            )
            .await?;
        }
        tx.commit()
            .await
            .map_err(|e| DomainError::Database(format!("提交恢复题目事务失败: {e}")))?;
        publish_changes(&self.change_tx, changes);
        Ok(restored)
    }

    async fn list_trash(&self, bank_id: Option<i64>) -> Result<Vec<Question>, DomainError> {
        let rows = if let Some(bid) = bank_id.filter(|v| *v > 0) {
            sqlx::query(
                "SELECT id, bank_id, kind, stem_md, payload, analysis_md, created_at, updated_at
                 FROM questions
                 WHERE bank_id = ?1 AND deleted_at IS NOT NULL
                 ORDER BY deleted_at DESC, id DESC",
            )
            .bind(bid)
            .fetch_all(&self.pool)
            .await
        } else {
            sqlx::query(
                "SELECT id, bank_id, kind, stem_md, payload, analysis_md, created_at, updated_at
                 FROM questions
                 WHERE deleted_at IS NOT NULL
                 ORDER BY deleted_at DESC, id DESC",
            )
            .fetch_all(&self.pool)
            .await
        }
        .map_err(|e| DomainError::Database(format!("查询回收站失败: {e}")))?;

        let mut out = Vec::with_capacity(rows.len());
        for row in &rows {
            out.push(map_question_row(row)?);
        }
        Ok(out)
    }

    async fn list_revisions(&self, question_id: i64) -> Result<Vec<QuestionRevision>, DomainError> {
        let rows = sqlx::query(
            "SELECT id, question_id, version, snapshot, created_at
             FROM question_revisions
             WHERE question_id = ?1
             ORDER BY version DESC, id DESC",
        )
        .bind(question_id)
        .fetch_all(&self.pool)
        .await
        .map_err(|e| DomainError::Database(format!("读取题目历史版本失败: {e}")))?;

        let mut revisions = Vec::with_capacity(rows.len());
        for row in rows {
            let raw: String = row.get("snapshot");
            let snapshot = serde_json::from_str::<Value>(&raw).unwrap_or(Value::Null);
            revisions.push(QuestionRevision {
                id: row.get("id"),
                question_id: row.get("question_id"),
                version: row.get("version"),
                snapshot,
                created_at: row.get("created_at"),
            });
        }
        Ok(revisions)
    }

    async fn find_duplicates(&self, bank_id: i64) -> Result<DedupResult, DomainError> {
        let rows = sqlx::query(
            "SELECT id, content_hash, stem_md
             FROM questions
             WHERE bank_id = ?1 AND deleted_at IS NULL
             ORDER BY created_at ASC, id ASC",
        )
        .bind(bank_id)
        .fetch_all(&self.pool)
        .await
        .map_err(|e| DomainError::Database(format!("精确查重查询失败: {e}")))?;

        let items: Vec<(i64, String, String)> = rows
            .into_iter()
            .map(|r| (r.get("id"), r.get("content_hash"), r.get("stem_md")))
            .collect();
        Ok(group_duplicates(items))
    }

    async fn prepare_export(&self, bank_id: i64) -> Result<(String, Vec<Question>), DomainError> {
        let bank_name: Option<String> = sqlx::query_scalar("SELECT name FROM banks WHERE id = ?1")
            .bind(bank_id)
            .fetch_optional(&self.pool)
            .await
            .map_err(|e| DomainError::Database(format!("读取题库失败: {e}")))?;

        let bank_name = bank_name
            .ok_or_else(|| DomainError::not_found(ErrorCode::BankNotFound, "题库不存在"))?;

        let rows = sqlx::query(
            "SELECT id, bank_id, kind, stem_md, payload, analysis_md, created_at, updated_at
             FROM questions
             WHERE bank_id = ?1 AND deleted_at IS NULL
             ORDER BY created_at DESC, id DESC
             LIMIT 100000",
        )
        .bind(bank_id)
        .fetch_all(&self.pool)
        .await
        .map_err(|e| DomainError::Database(format!("读取导出题目失败: {e}")))?;

        if rows.is_empty() {
            return Err(DomainError::validation(
                ErrorCode::EmptyExport,
                "题库中没有题目可导出",
            ));
        }

        let mut questions = Vec::with_capacity(rows.len());
        for row in &rows {
            questions.push(map_question_row(row)?);
        }
        Ok((bank_name, questions))
    }
}
