use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::{Arc, RwLock as StdRwLock};

use async_trait::async_trait;
use qp_app::KnowledgePort;
use qp_domain::knowledge::{
    MAX_AUTO_CLUSTERS, MIN_AUTO_CLUSTERS, add_scaled, cluster_embeddings_deterministic,
    cosine_similarity, label_clusters_tfidf, normalize_l2,
};
use qp_domain::{
    AutoKnowledgeAssignment, AutoKnowledgeResult, BKT_INITIAL_MASTERY, BankKnowledgeOverview,
    DbChangedBatch, DomainError, ErrorCode, KnowledgeMastery, KnowledgePoint,
    QuestionKnowledgeLink,
};
use qp_embed::EmbeddingProvider;
use sqlx::{Row, SqlitePool};
use tokio::sync::broadcast;

use crate::change_log::{publish_changes, record_change_tx};
use crate::embeddings::{current_embedder_from, ensure_embeddings_with_pool};
use crate::practice_tx::replay_bank_bkt_mastery_tx;

pub struct KnowledgeRepo {
    pool: SqlitePool,
    change_tx: broadcast::Sender<DbChangedBatch>,
    embedder: Arc<StdRwLock<Arc<dyn EmbeddingProvider>>>,
}

impl KnowledgeRepo {
    pub(crate) fn new(
        pool: SqlitePool,
        change_tx: broadcast::Sender<DbChangedBatch>,
        embedder: Arc<StdRwLock<Arc<dyn EmbeddingProvider>>>,
    ) -> Self {
        Self {
            pool,
            change_tx,
            embedder,
        }
    }

    async fn apply_taxonomy_with_source(
        &self,
        bank_id: i64,
        assignments: &[AutoKnowledgeAssignment],
        replace_auto: bool,
        auto_source: &str,
    ) -> Result<AutoKnowledgeResult, DomainError> {
        let mut tx = self
            .pool
            .begin_with("BEGIN IMMEDIATE")
            .await
            .map_err(|e| DomainError::Database(format!("开启应用知识点归类事务失败: {e}")))?;

        let bank_ok: i64 = sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM banks WHERE id = ?1)")
            .bind(bank_id)
            .fetch_one(&mut *tx)
            .await
            .map_err(|e| DomainError::Database(e.to_string()))?;
        if bank_ok == 0 {
            return Err(DomainError::not_found(
                ErrorCode::BankNotFound,
                "题库不存在",
            ));
        }

        let valid_qids: HashSet<i64> = sqlx::query_scalar(
            "SELECT id FROM questions WHERE bank_id = ?1 AND deleted_at IS NULL",
        )
        .bind(bank_id)
        .fetch_all(&mut *tx)
        .await
        .map_err(|e| DomainError::Database(e.to_string()))?
        .into_iter()
        .collect();

        let manual_qids: HashSet<i64> = sqlx::query_scalar(
            "SELECT DISTINCT qkp.question_id
             FROM question_knowledge_points qkp
             INNER JOIN knowledge_points kp ON kp.id = qkp.kp_id
             WHERE kp.bank_id = ?1 AND qkp.source = 'manual'",
        )
        .bind(bank_id)
        .fetch_all(&mut *tx)
        .await
        .map_err(|e| DomainError::Database(e.to_string()))?
        .into_iter()
        .collect();

        if replace_auto {
            sqlx::query(
                "DELETE FROM question_knowledge_points
                 WHERE kp_id IN (SELECT id FROM knowledge_points WHERE bank_id = ?1)
                   AND source != 'manual'
                   AND question_id NOT IN (
                     SELECT qkp2.question_id
                     FROM question_knowledge_points qkp2
                     INNER JOIN knowledge_points kp2 ON kp2.id = qkp2.kp_id
                     WHERE kp2.bank_id = ?1 AND qkp2.source = 'manual'
                   )",
            )
            .bind(bank_id)
            .execute(&mut *tx)
            .await
            .map_err(|e| DomainError::Database(format!("清理旧自动知识点关联失败: {e}")))?;

            sqlx::query(
                "DELETE FROM knowledge_points
                 WHERE bank_id = ?1
                   AND source != 'manual'
                   AND id NOT IN (SELECT DISTINCT kp_id FROM question_knowledge_points)",
            )
            .bind(bank_id)
            .execute(&mut *tx)
            .await
            .map_err(|e| DomainError::Database(format!("清理孤立自动知识点失败: {e}")))?;
        }

        let mut kp_id_by_lower: HashMap<String, i64> = HashMap::new();
        let existing_rows = sqlx::query("SELECT id, name FROM knowledge_points WHERE bank_id = ?1")
            .bind(bank_id)
            .fetch_all(&mut *tx)
            .await
            .map_err(|e| DomainError::Database(e.to_string()))?;
        for row in existing_rows {
            let id: i64 = row.get("id");
            let name: String = row.get("name");
            kp_id_by_lower.insert(name.trim().to_ascii_lowercase(), id);
        }

        let mut created_points = 0i64;
        let mut linked_qids: HashSet<i64> = HashSet::new();
        let mut skipped_manual: HashSet<i64> = HashSet::new();

        for group in assignments {
            let kp_name = group.kp_name.trim();
            if kp_name.is_empty() {
                continue;
            }
            let valid_targets: Vec<i64> = group
                .question_ids
                .iter()
                .copied()
                .filter(|qid| {
                    if !valid_qids.contains(qid) {
                        return false;
                    }
                    if manual_qids.contains(qid) {
                        skipped_manual.insert(*qid);
                        return false;
                    }
                    true
                })
                .collect();
            if valid_targets.is_empty() {
                continue;
            }

            let lower_key = kp_name.to_ascii_lowercase();
            let kp_id = if let Some(&existing_id) = kp_id_by_lower.get(&lower_key) {
                existing_id
            } else {
                let res = sqlx::query(
                    "INSERT INTO knowledge_points (bank_id, parent_id, name, source, created_at)
                     VALUES (?1, NULL, ?2, ?3, datetime('now'))",
                )
                .bind(bank_id)
                .bind(kp_name)
                .bind(auto_source)
                .execute(&mut *tx)
                .await
                .map_err(|e| DomainError::Database(format!("写入自动知识点失败: {e}")))?;
                let new_id = res.last_insert_rowid();
                sqlx::query(
                    "INSERT OR IGNORE INTO mastery_states (kp_id, p_mastered, evidence_count, updated_at)
                     VALUES (?1, ?2, 0, datetime('now'))",
                )
                .bind(new_id)
                .bind(BKT_INITIAL_MASTERY)
                .execute(&mut *tx)
                .await
                .map_err(|e| DomainError::Database(e.to_string()))?;
                kp_id_by_lower.insert(lower_key, new_id);
                created_points += 1;
                new_id
            };

            for qid in valid_targets {
                sqlx::query(
                    "INSERT OR IGNORE INTO question_knowledge_points (question_id, kp_id, source)
                     VALUES (?1, ?2, ?3)",
                )
                .bind(qid)
                .bind(kp_id)
                .bind(auto_source)
                .execute(&mut *tx)
                .await
                .map_err(|e| DomainError::Database(format!("写入题目自动归类失败: {e}")))?;
                linked_qids.insert(qid);
            }
        }

        let replayed_points = replay_bank_bkt_mastery_tx(&mut tx, bank_id).await?;
        let change = record_change_tx(&mut tx, "knowledge_points", bank_id, "update").await?;
        tx.commit()
            .await
            .map_err(|e| DomainError::Database(format!("提交自动知识点归纳事务失败: {e}")))?;
        publish_changes(&self.change_tx, vec![change]);

        Ok(AutoKnowledgeResult {
            bank_id,
            mode: auto_source.to_string(),
            created_points,
            linked_questions: linked_qids.len() as i64,
            skipped_manual_questions: skipped_manual.len() as i64,
            replayed_points,
        })
    }
}

#[async_trait]
impl KnowledgePort for KnowledgeRepo {
    async fn list_knowledge_points(
        &self,
        bank_id: i64,
    ) -> Result<Vec<KnowledgePoint>, DomainError> {
        let rows = sqlx::query(
            "SELECT id, bank_id, parent_id, name, source, created_at
             FROM knowledge_points
             WHERE bank_id = ?1
             ORDER BY COALESCE(parent_id, 0) ASC, id ASC",
        )
        .bind(bank_id)
        .fetch_all(&self.pool)
        .await
        .map_err(|e| DomainError::Database(format!("查询知识点列表失败: {e}")))?;

        Ok(rows
            .into_iter()
            .map(|r| KnowledgePoint {
                id: r.get("id"),
                bank_id: r.get("bank_id"),
                parent_id: r.get("parent_id"),
                name: r.get("name"),
                source: r.get("source"),
                created_at: r.get("created_at"),
            })
            .collect())
    }

    async fn create_knowledge_point(
        &self,
        bank_id: i64,
        name: &str,
        parent_id: Option<i64>,
    ) -> Result<KnowledgePoint, DomainError> {
        let trimmed = name.trim();
        if trimmed.is_empty() {
            return Err(DomainError::validation(
                ErrorCode::ValidationFailed,
                "知识点名称不能为空",
            ));
        }
        let normalized_parent_id = parent_id.filter(|v| *v > 0);
        let mut tx = self
            .pool
            .begin_with("BEGIN IMMEDIATE")
            .await
            .map_err(|e| DomainError::Database(format!("开启创建知识点事务失败: {e}")))?;

        let bank_ok: i64 = sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM banks WHERE id = ?1)")
            .bind(bank_id)
            .fetch_one(&mut *tx)
            .await
            .map_err(|e| DomainError::Database(format!("校验题库存在性失败: {e}")))?;
        if bank_ok == 0 {
            return Err(DomainError::not_found(
                ErrorCode::BankNotFound,
                "题库不存在",
            ));
        }

        if let Some(pid) = normalized_parent_id {
            let parent_bank_id: Option<i64> =
                sqlx::query_scalar("SELECT bank_id FROM knowledge_points WHERE id = ?1")
                    .bind(pid)
                    .fetch_optional(&mut *tx)
                    .await
                    .map_err(|e| DomainError::Database(format!("校验父知识点失败: {e}")))?;
            match parent_bank_id {
                None => {
                    return Err(DomainError::validation(
                        ErrorCode::ValidationFailed,
                        "指定的父知识点不存在",
                    ));
                }
                Some(pb) if pb != bank_id => {
                    return Err(DomainError::validation(
                        ErrorCode::ValidationFailed,
                        "父知识点必须属于同一题库",
                    ));
                }
                Some(_) => {}
            }
        }

        let res = sqlx::query(
            "INSERT INTO knowledge_points (bank_id, parent_id, name, source, created_at)
             VALUES (?1, ?2, ?3, 'manual', datetime('now'))",
        )
        .bind(bank_id)
        .bind(normalized_parent_id)
        .bind(trimmed)
        .execute(&mut *tx)
        .await
        .map_err(|e| DomainError::Database(format!("创建知识点失败: {e}")))?;

        let id = res.last_insert_rowid();
        sqlx::query(
            "INSERT OR IGNORE INTO mastery_states (kp_id, p_mastered, evidence_count, updated_at)
             VALUES (?1, ?2, 0, datetime('now'))",
        )
        .bind(id)
        .bind(BKT_INITIAL_MASTERY)
        .execute(&mut *tx)
        .await
        .map_err(|e| DomainError::Database(format!("初始化知识点掌握度失败: {e}")))?;

        let change = record_change_tx(&mut tx, "knowledge_points", id, "insert").await?;
        let created_at: String =
            sqlx::query_scalar("SELECT created_at FROM knowledge_points WHERE id = ?1")
                .bind(id)
                .fetch_one(&mut *tx)
                .await
                .map_err(|e| DomainError::Database(e.to_string()))?;

        tx.commit()
            .await
            .map_err(|e| DomainError::Database(format!("提交创建知识点事务失败: {e}")))?;
        publish_changes(&self.change_tx, vec![change]);

        Ok(KnowledgePoint {
            id,
            bank_id,
            parent_id: normalized_parent_id,
            name: trimmed.to_string(),
            source: "manual".to_string(),
            created_at,
        })
    }

    async fn delete_knowledge_point(&self, id: i64) -> Result<(), DomainError> {
        let mut tx = self
            .pool
            .begin_with("BEGIN IMMEDIATE")
            .await
            .map_err(|e| DomainError::Database(e.to_string()))?;
        sqlx::query("DELETE FROM knowledge_points WHERE id = ?1")
            .bind(id)
            .execute(&mut *tx)
            .await
            .map_err(|e| DomainError::Database(format!("删除知识点失败: {e}")))?;
        let change = record_change_tx(&mut tx, "knowledge_points", id, "delete").await?;
        tx.commit()
            .await
            .map_err(|e| DomainError::Database(e.to_string()))?;
        publish_changes(&self.change_tx, vec![change]);
        Ok(())
    }

    async fn link_question_knowledge_points(
        &self,
        question_id: i64,
        kp_ids: &[i64],
    ) -> Result<(), DomainError> {
        let mut tx = self
            .pool
            .begin_with("BEGIN IMMEDIATE")
            .await
            .map_err(|e| DomainError::Database(format!("开启知识点关联事务失败: {e}")))?;

        let question_bank_id: Option<i64> = sqlx::query_scalar(
            "SELECT bank_id FROM questions WHERE id = ?1 AND deleted_at IS NULL",
        )
        .bind(question_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(|e| DomainError::Database(e.to_string()))?;
        let Some(question_bank_id) = question_bank_id else {
            return Err(DomainError::not_found(
                ErrorCode::QuestionNotFound,
                "题目不存在",
            ));
        };

        let unique_ids: HashSet<i64> = kp_ids.iter().copied().filter(|id| *id > 0).collect();
        for &kp_id in &unique_ids {
            let kp_bank_id: Option<i64> =
                sqlx::query_scalar("SELECT bank_id FROM knowledge_points WHERE id = ?1")
                    .bind(kp_id)
                    .fetch_optional(&mut *tx)
                    .await
                    .map_err(|e| DomainError::Database(format!("校验知识点归属失败: {e}")))?;
            match kp_bank_id {
                None => {
                    return Err(DomainError::validation(
                        ErrorCode::ValidationFailed,
                        format!("知识点 ID {kp_id} 不存在"),
                    ));
                }
                Some(kb) if kb != question_bank_id => {
                    return Err(DomainError::validation(
                        ErrorCode::ValidationFailed,
                        "禁止将题目关联到其他题库的知识点",
                    ));
                }
                Some(_) => {}
            }
        }

        sqlx::query("DELETE FROM question_knowledge_points WHERE question_id = ?1")
            .bind(question_id)
            .execute(&mut *tx)
            .await
            .map_err(|e| DomainError::Database(format!("清理旧知识点关联失败: {e}")))?;

        for kp_id in unique_ids {
            sqlx::query(
                "INSERT INTO question_knowledge_points (question_id, kp_id, source)
                 VALUES (?1, ?2, 'manual')",
            )
            .bind(question_id)
            .bind(kp_id)
            .execute(&mut *tx)
            .await
            .map_err(|e| DomainError::Database(format!("绑定知识点关联失败: {e}")))?;
        }

        replay_bank_bkt_mastery_tx(&mut tx, question_bank_id).await?;

        let change = record_change_tx(&mut tx, "knowledge_points", question_id, "update").await?;
        tx.commit()
            .await
            .map_err(|e| DomainError::Database(format!("提交知识点关联事务失败: {e}")))?;
        publish_changes(&self.change_tx, vec![change]);
        Ok(())
    }

    async fn get_knowledge_mastery(
        &self,
        bank_id: Option<i64>,
    ) -> Result<Vec<KnowledgeMastery>, DomainError> {
        let rows = if let Some(bid) = bank_id.filter(|v| *v > 0) {
            sqlx::query(
                "SELECT kp.id AS kp_id, kp.bank_id, kp.name, kp.source,
                        COALESCE(ms.p_mastered, ?2) AS p_mastered,
                        COALESCE(ms.evidence_count, 0) AS evidence_count,
                        COALESCE(ms.updated_at, kp.created_at) AS updated_at,
                        COUNT(q.id) AS question_count
                 FROM knowledge_points kp
                 LEFT JOIN mastery_states ms ON ms.kp_id = kp.id
                 LEFT JOIN question_knowledge_points qkp ON qkp.kp_id = kp.id
                 LEFT JOIN questions q ON q.id = qkp.question_id AND q.deleted_at IS NULL
                 WHERE kp.bank_id = ?1
                 GROUP BY kp.id
                 ORDER BY
                   CASE WHEN COALESCE(ms.evidence_count, 0) > 0 THEN 0 ELSE 1 END ASC,
                   COALESCE(ms.p_mastered, ?2) ASC,
                   COALESCE(ms.evidence_count, 0) DESC,
                   kp.id ASC",
            )
            .bind(bid)
            .bind(BKT_INITIAL_MASTERY)
            .fetch_all(&self.pool)
            .await
        } else {
            sqlx::query(
                "SELECT kp.id AS kp_id, kp.bank_id, kp.name, kp.source,
                        COALESCE(ms.p_mastered, ?1) AS p_mastered,
                        COALESCE(ms.evidence_count, 0) AS evidence_count,
                        COALESCE(ms.updated_at, kp.created_at) AS updated_at,
                        COUNT(q.id) AS question_count
                 FROM knowledge_points kp
                 LEFT JOIN mastery_states ms ON ms.kp_id = kp.id
                 LEFT JOIN question_knowledge_points qkp ON qkp.kp_id = kp.id
                 LEFT JOIN questions q ON q.id = qkp.question_id AND q.deleted_at IS NULL
                 GROUP BY kp.id
                 ORDER BY
                   CASE WHEN COALESCE(ms.evidence_count, 0) > 0 THEN 0 ELSE 1 END ASC,
                   COALESCE(ms.p_mastered, ?1) ASC,
                   COALESCE(ms.evidence_count, 0) DESC,
                   kp.id ASC",
            )
            .bind(BKT_INITIAL_MASTERY)
            .fetch_all(&self.pool)
            .await
        }
        .map_err(|e| DomainError::Database(format!("查询知识点掌握度失败: {e}")))?;

        Ok(rows
            .into_iter()
            .map(|r| KnowledgeMastery {
                kp_id: r.get("kp_id"),
                bank_id: r.get("bank_id"),
                name: r.get("name"),
                source: r.get("source"),
                p_mastered: r.get("p_mastered"),
                evidence_count: r.get("evidence_count"),
                question_count: r.get("question_count"),
                updated_at: r.get("updated_at"),
            })
            .collect())
    }

    async fn rename_knowledge_point(
        &self,
        id: i64,
        name: &str,
    ) -> Result<KnowledgePoint, DomainError> {
        let trimmed = name.trim();
        if trimmed.is_empty() {
            return Err(DomainError::validation(
                ErrorCode::ValidationFailed,
                "知识点名称不能为空",
            ));
        }

        let mut tx = self
            .pool
            .begin_with("BEGIN IMMEDIATE")
            .await
            .map_err(|e| DomainError::Database(format!("开启重命名知识点事务失败: {e}")))?;

        let existing = sqlx::query(
            "SELECT id, bank_id, parent_id, created_at FROM knowledge_points WHERE id = ?1",
        )
        .bind(id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(|e| DomainError::Database(format!("查询知识点失败: {e}")))?;
        let Some(row) = existing else {
            return Err(DomainError::not_found(
                ErrorCode::ValidationFailed,
                "知识点不存在",
            ));
        };
        let bank_id: i64 = row.get("bank_id");
        let parent_id: Option<i64> = row.get("parent_id");
        let created_at: String = row.get("created_at");

        let dup_exists: i64 = sqlx::query_scalar(
            "SELECT EXISTS(SELECT 1 FROM knowledge_points WHERE bank_id = ?1 AND lower(name) = lower(?2) AND id != ?3)",
        )
        .bind(bank_id)
        .bind(trimmed)
        .bind(id)
        .fetch_one(&mut *tx)
        .await
        .map_err(|e| DomainError::Database(format!("校验重名知识点失败: {e}")))?;
        if dup_exists == 1 {
            return Err(DomainError::validation(
                ErrorCode::ValidationFailed,
                "同题库下已存在同名知识点，请直接使用合并功能或更换名称",
            ));
        }

        sqlx::query("UPDATE knowledge_points SET name = ?1, source = 'manual' WHERE id = ?2")
            .bind(trimmed)
            .bind(id)
            .execute(&mut *tx)
            .await
            .map_err(|e| DomainError::Database(format!("更新知识点名称失败: {e}")))?;

        let change = record_change_tx(&mut tx, "knowledge_points", id, "update").await?;
        tx.commit()
            .await
            .map_err(|e| DomainError::Database(format!("提交重命名知识点事务失败: {e}")))?;
        publish_changes(&self.change_tx, vec![change]);

        Ok(KnowledgePoint {
            id,
            bank_id,
            parent_id,
            name: trimmed.to_string(),
            source: "manual".to_string(),
            created_at,
        })
    }

    async fn merge_knowledge_points(
        &self,
        source_id: i64,
        target_id: i64,
    ) -> Result<KnowledgePoint, DomainError> {
        if source_id == target_id {
            return Err(DomainError::validation(
                ErrorCode::ValidationFailed,
                "源知识点与目标知识点不能相同",
            ));
        }

        let mut tx = self
            .pool
            .begin_with("BEGIN IMMEDIATE")
            .await
            .map_err(|e| DomainError::Database(format!("开启合并知识点事务失败: {e}")))?;

        let src_bank: Option<i64> =
            sqlx::query_scalar("SELECT bank_id FROM knowledge_points WHERE id = ?1")
                .bind(source_id)
                .fetch_optional(&mut *tx)
                .await
                .map_err(|e| DomainError::Database(e.to_string()))?;
        let dst_row = sqlx::query(
            "SELECT id, bank_id, parent_id, name, created_at FROM knowledge_points WHERE id = ?1",
        )
        .bind(target_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(|e| DomainError::Database(e.to_string()))?;

        let (Some(src_bank_id), Some(dst)) = (src_bank, dst_row) else {
            return Err(DomainError::validation(
                ErrorCode::ValidationFailed,
                "指定的知识点不存在",
            ));
        };
        let dst_bank_id: i64 = dst.get("bank_id");
        if src_bank_id != dst_bank_id {
            return Err(DomainError::validation(
                ErrorCode::ValidationFailed,
                "仅支持合并同一题库下的知识点",
            ));
        }

        sqlx::query(
            "INSERT INTO question_knowledge_points (question_id, kp_id, source)
             SELECT question_id, ?1, 'manual'
             FROM question_knowledge_points
             WHERE kp_id = ?2
             ON CONFLICT(question_id, kp_id) DO UPDATE SET source = 'manual'",
        )
        .bind(target_id)
        .bind(source_id)
        .execute(&mut *tx)
        .await
        .map_err(|e| DomainError::Database(format!("迁移知识点题目关联失败: {e}")))?;

        sqlx::query("UPDATE knowledge_points SET source = 'manual' WHERE id = ?1")
            .bind(target_id)
            .execute(&mut *tx)
            .await
            .map_err(|e| DomainError::Database(format!("更新目标知识点来源失败: {e}")))?;

        sqlx::query("DELETE FROM knowledge_points WHERE id = ?1")
            .bind(source_id)
            .execute(&mut *tx)
            .await
            .map_err(|e| DomainError::Database(format!("删除已合并的源知识点失败: {e}")))?;

        replay_bank_bkt_mastery_tx(&mut tx, dst_bank_id).await?;

        let c1 = record_change_tx(&mut tx, "knowledge_points", source_id, "delete").await?;
        let c2 = record_change_tx(&mut tx, "knowledge_points", target_id, "update").await?;
        tx.commit()
            .await
            .map_err(|e| DomainError::Database(format!("提交合并知识点事务失败: {e}")))?;
        publish_changes(&self.change_tx, vec![c1, c2]);

        Ok(KnowledgePoint {
            id: target_id,
            bank_id: dst_bank_id,
            parent_id: dst.get("parent_id"),
            name: dst.get("name"),
            source: "manual".to_string(),
            created_at: dst.get("created_at"),
        })
    }

    async fn list_bank_question_knowledge_links(
        &self,
        bank_id: i64,
    ) -> Result<Vec<QuestionKnowledgeLink>, DomainError> {
        let rows = sqlx::query(
            "SELECT qkp.question_id, qkp.kp_id, kp.name AS kp_name, qkp.source
             FROM question_knowledge_points qkp
             INNER JOIN knowledge_points kp ON kp.id = qkp.kp_id
             INNER JOIN questions q ON q.id = qkp.question_id AND q.deleted_at IS NULL
             WHERE kp.bank_id = ?1
             ORDER BY qkp.question_id ASC, kp.id ASC",
        )
        .bind(bank_id)
        .fetch_all(&self.pool)
        .await
        .map_err(|e| DomainError::Database(format!("查询题库题目知识点关联失败: {e}")))?;

        Ok(rows
            .into_iter()
            .map(|r| QuestionKnowledgeLink {
                question_id: r.get("question_id"),
                kp_id: r.get("kp_id"),
                kp_name: r.get("kp_name"),
                source: r.get("source"),
            })
            .collect())
    }

    async fn get_bank_knowledge_overview(
        &self,
        bank_id: i64,
    ) -> Result<BankKnowledgeOverview, DomainError> {
        let total_questions: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM questions WHERE bank_id = ?1 AND deleted_at IS NULL",
        )
        .bind(bank_id)
        .fetch_one(&self.pool)
        .await
        .map_err(|e| DomainError::Database(format!("统计题库题目数失败: {e}")))?;

        let linked_questions: i64 = sqlx::query_scalar(
            "SELECT COUNT(DISTINCT q.id)
             FROM questions q
             INNER JOIN question_knowledge_points qkp ON qkp.question_id = q.id
             INNER JOIN knowledge_points kp ON kp.id = qkp.kp_id AND kp.bank_id = q.bank_id
             WHERE q.bank_id = ?1 AND q.deleted_at IS NULL",
        )
        .bind(bank_id)
        .fetch_one(&self.pool)
        .await
        .map_err(|e| DomainError::Database(format!("统计已归类题目数失败: {e}")))?;

        let kp_counts = sqlx::query(
            "SELECT source, COUNT(*) AS cnt
             FROM knowledge_points
             WHERE bank_id = ?1
             GROUP BY source",
        )
        .bind(bank_id)
        .fetch_all(&self.pool)
        .await
        .map_err(|e| DomainError::Database(format!("统计知识点来源分布失败: {e}")))?;

        let mut manual_point_count = 0i64;
        let mut auto_ai_point_count = 0i64;
        let mut auto_local_point_count = 0i64;
        for row in kp_counts {
            let source: String = row.get("source");
            let cnt: i64 = row.get("cnt");
            match source.as_str() {
                "auto_ai" => auto_ai_point_count += cnt,
                "auto_local" => auto_local_point_count += cnt,
                _ => manual_point_count += cnt,
            }
        }

        Ok(BankKnowledgeOverview {
            bank_id,
            total_questions,
            linked_questions,
            unlinked_questions: (total_questions - linked_questions).max(0),
            manual_point_count,
            auto_ai_point_count,
            auto_local_point_count,
        })
    }

    async fn auto_classify_bank_local(
        &self,
        bank_id: i64,
        force_rebuild: bool,
    ) -> Result<AutoKnowledgeResult, DomainError> {
        let bank_name: Option<String> = sqlx::query_scalar("SELECT name FROM banks WHERE id = ?1")
            .bind(bank_id)
            .fetch_optional(&self.pool)
            .await
            .map_err(|e| DomainError::Database(format!("查询题库失败: {e}")))?;
        let Some(bank_name) = bank_name else {
            return Err(DomainError::not_found(
                ErrorCode::BankNotFound,
                "题库不存在",
            ));
        };

        let embedded =
            ensure_embeddings_with_pool(&self.pool, &self.embedder, Some(bank_id), true).await?;
        if embedded.is_empty() {
            return Ok(AutoKnowledgeResult {
                bank_id,
                mode: "auto_local".to_string(),
                created_points: 0,
                linked_questions: 0,
                skipped_manual_questions: 0,
                replayed_points: 0,
            });
        }

        let existing_kps = sqlx::query(
            "SELECT id, name, source FROM knowledge_points WHERE bank_id = ?1 ORDER BY id ASC",
        )
        .bind(bank_id)
        .fetch_all(&self.pool)
        .await
        .map_err(|e| DomainError::Database(e.to_string()))?;

        let existing_links = sqlx::query(
            "SELECT qkp.question_id, qkp.kp_id, qkp.source
             FROM question_knowledge_points qkp
             INNER JOIN knowledge_points kp ON kp.id = qkp.kp_id
             WHERE kp.bank_id = ?1",
        )
        .bind(bank_id)
        .fetch_all(&self.pool)
        .await
        .map_err(|e| DomainError::Database(e.to_string()))?;

        let mut manual_qids: HashSet<i64> = HashSet::new();
        let mut any_linked_qids: HashSet<i64> = HashSet::new();
        let mut qids_by_kp: HashMap<i64, Vec<i64>> = HashMap::new();
        for row in &existing_links {
            let qid: i64 = row.get("question_id");
            let kp_id: i64 = row.get("kp_id");
            let source: String = row.get("source");
            any_linked_qids.insert(qid);
            if source == "manual" {
                manual_qids.insert(qid);
            }
            qids_by_kp.entry(kp_id).or_default().push(qid);
        }

        let emb_by_qid: HashMap<i64, (&str, &Vec<f32>)> = embedded
            .iter()
            .map(|(qid, _stem, searchable, vec)| (*qid, (searchable.as_str(), vec)))
            .collect();

        if !existing_kps.is_empty() && !force_rebuild {
            let unlinked_qids: Vec<i64> = embedded
                .iter()
                .map(|(qid, _, _, _)| *qid)
                .filter(|qid| !any_linked_qids.contains(qid))
                .collect();

            if unlinked_qids.is_empty() {
                let mut tx = self
                    .pool
                    .begin_with("BEGIN IMMEDIATE")
                    .await
                    .map_err(|e| DomainError::Database(e.to_string()))?;
                let replayed = replay_bank_bkt_mastery_tx(&mut tx, bank_id).await?;
                let change =
                    record_change_tx(&mut tx, "knowledge_points", bank_id, "update").await?;
                tx.commit()
                    .await
                    .map_err(|e| DomainError::Database(e.to_string()))?;
                publish_changes(&self.change_tx, vec![change]);
                return Ok(AutoKnowledgeResult {
                    bank_id,
                    mode: "auto_local_incremental".to_string(),
                    created_points: 0,
                    linked_questions: 0,
                    skipped_manual_questions: manual_qids.len() as i64,
                    replayed_points: replayed,
                });
            }

            let active_embedder = current_embedder_from(&self.embedder);
            let dim = active_embedder.dimension();
            let mut centroids: Vec<(i64, Vec<f32>)> = Vec::with_capacity(existing_kps.len());
            for row in &existing_kps {
                let kp_id: i64 = row.get("id");
                let kp_name: String = row.get("name");
                let mut acc = vec![0.0f32; dim];
                let name_vec = active_embedder.embed(&kp_name);
                if !name_vec.is_empty() {
                    let nvec = normalize_l2(&name_vec);
                    add_scaled(&mut acc, &nvec, 0.5);
                }
                if let Some(qids) = qids_by_kp.get(&kp_id) {
                    for qid in qids {
                        if let Some((_, vec)) = emb_by_qid.get(qid) {
                            add_scaled(&mut acc, &normalize_l2(vec), 1.0);
                        }
                    }
                }
                centroids.push((kp_id, normalize_l2(&acc)));
            }

            let mut tx = self
                .pool
                .begin_with("BEGIN IMMEDIATE")
                .await
                .map_err(|e| DomainError::Database(e.to_string()))?;

            let mut linked_count = 0i64;
            for qid in unlinked_qids {
                if manual_qids.contains(&qid) {
                    continue;
                }
                let Some((_, qvec)) = emb_by_qid.get(&qid) else {
                    continue;
                };
                let norm_q = normalize_l2(qvec);
                let best_kp = centroids
                    .iter()
                    .max_by(|a, b| {
                        cosine_similarity(&norm_q, &a.1)
                            .partial_cmp(&cosine_similarity(&norm_q, &b.1))
                            .unwrap_or(std::cmp::Ordering::Equal)
                    })
                    .map(|(id, _)| *id);
                if let Some(kp_id) = best_kp {
                    sqlx::query(
                        "INSERT OR IGNORE INTO question_knowledge_points (question_id, kp_id, source)
                         VALUES (?1, ?2, 'auto_local')",
                    )
                    .bind(qid)
                    .bind(kp_id)
                    .execute(&mut *tx)
                    .await
                    .map_err(|e| DomainError::Database(format!("增量归类题目失败: {e}")))?;
                    linked_count += 1;
                }
            }

            let replayed = replay_bank_bkt_mastery_tx(&mut tx, bank_id).await?;
            let change = record_change_tx(&mut tx, "knowledge_points", bank_id, "update").await?;
            tx.commit()
                .await
                .map_err(|e| DomainError::Database(e.to_string()))?;
            publish_changes(&self.change_tx, vec![change]);

            return Ok(AutoKnowledgeResult {
                bank_id,
                mode: "auto_local_incremental".to_string(),
                created_points: 0,
                linked_questions: linked_count,
                skipped_manual_questions: manual_qids.len() as i64,
                replayed_points: replayed,
            });
        }

        let target_items: Vec<(i64, String, Vec<f32>)> = embedded
            .into_iter()
            .filter(|(qid, _, _, _)| !manual_qids.contains(qid))
            .map(|(qid, _stem, searchable, vec)| (qid, searchable, vec))
            .collect();

        if target_items.is_empty() {
            let mut tx = self
                .pool
                .begin_with("BEGIN IMMEDIATE")
                .await
                .map_err(|e| DomainError::Database(e.to_string()))?;
            let replayed = replay_bank_bkt_mastery_tx(&mut tx, bank_id).await?;
            let change = record_change_tx(&mut tx, "knowledge_points", bank_id, "update").await?;
            tx.commit()
                .await
                .map_err(|e| DomainError::Database(e.to_string()))?;
            publish_changes(&self.change_tx, vec![change]);
            return Ok(AutoKnowledgeResult {
                bank_id,
                mode: "auto_local".to_string(),
                created_points: 0,
                linked_questions: 0,
                skipped_manual_questions: manual_qids.len() as i64,
                replayed_points: replayed,
            });
        }

        let n = target_items.len();
        let k = if n <= 2 {
            1
        } else {
            (((n as f64) / 2.5).sqrt().round() as usize)
                .clamp(MIN_AUTO_CLUSTERS, MAX_AUTO_CLUSTERS)
                .min(n)
        };
        let vectors: Vec<Vec<f32>> = target_items.iter().map(|(_, _, v)| v.clone()).collect();
        let cluster_ids = cluster_embeddings_deterministic(&vectors, k);

        let mut grouped: BTreeMap<usize, Vec<(i64, String)>> = BTreeMap::new();
        for ((qid, text, _), cid) in target_items.into_iter().zip(cluster_ids) {
            grouped.entry(cid).or_default().push((qid, text));
        }

        let cluster_entries: Vec<Vec<(i64, String)>> = grouped.into_values().collect();
        let cluster_texts: Vec<Vec<String>> = cluster_entries
            .iter()
            .map(|items| items.iter().map(|(_, t)| t.clone()).collect())
            .collect();
        let labels = label_clusters_tfidf(&cluster_texts, &bank_name);

        let assignments: Vec<AutoKnowledgeAssignment> = labels
            .into_iter()
            .zip(cluster_entries)
            .map(|(kp_name, items)| AutoKnowledgeAssignment {
                kp_name,
                question_ids: items.into_iter().map(|(qid, _)| qid).collect(),
            })
            .collect();

        self.apply_taxonomy_with_source(bank_id, &assignments, true, "auto_local")
            .await
    }

    async fn apply_ai_knowledge_taxonomy(
        &self,
        bank_id: i64,
        assignments: &[AutoKnowledgeAssignment],
        replace_auto: bool,
    ) -> Result<AutoKnowledgeResult, DomainError> {
        self.apply_taxonomy_with_source(bank_id, assignments, replace_auto, "auto_ai")
            .await
    }
}
