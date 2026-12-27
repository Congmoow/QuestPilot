//! SQLite 行映射与题目查询。

use std::collections::{HashMap, HashSet};

use qp_domain::{
    ChatHistory, DomainError, Prompt, Question, QuestionBank, QuestionKind, ReviewCardState,
};
use serde_json::Value;
use sqlx::{Row, SqlitePool};

pub(crate) async fn bank_exists(pool: &SqlitePool, bank_id: i64) -> Result<bool, DomainError> {
    let exists: i64 = sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM banks WHERE id = ?1)")
        .bind(bank_id)
        .fetch_one(pool)
        .await
        .map_err(|e| DomainError::Database(format!("检查题库存在性失败: {e}")))?;
    Ok(exists == 1)
}

pub(crate) async fn touch_bank_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Sqlite>,
    bank_id: i64,
) -> Result<(), DomainError> {
    sqlx::query("UPDATE banks SET updated_at = datetime('now') WHERE id = ?1")
        .bind(bank_id)
        .execute(&mut **tx)
        .await
        .map_err(|e| DomainError::Database(format!("更新题库时间失败: {e}")))?;
    Ok(())
}

pub(crate) fn map_question_row(row: &sqlx::sqlite::SqliteRow) -> Result<Question, DomainError> {
    let payload_str: String = row.get("payload");
    let kind: QuestionKind = serde_json::from_str(&payload_str)
        .map_err(|e| DomainError::Database(format!("反序列化题目载荷失败: {e}")))?;
    let (qtype, options, answer) = kind.to_legacy_fields();
    Ok(Question {
        id: row.get("id"),
        bank_id: row.get("bank_id"),
        r#type: qtype,
        content: row.get("stem_md"),
        options,
        answer,
        analysis: row.get("analysis_md"),
        created_at: row.get("created_at"),
        updated_at: row.get("updated_at"),
    })
}

pub(crate) fn map_bank_row(row: &sqlx::sqlite::SqliteRow) -> QuestionBank {
    QuestionBank {
        id: row.get("id"),
        name: row.get("name"),
        description: row.get("description"),
        created_at: row.get("created_at"),
        updated_at: row.get("updated_at"),
        question_count: row.get("question_count"),
    }
}

pub(crate) fn map_prompt_row(row: &sqlx::sqlite::SqliteRow) -> Prompt {
    Prompt {
        id: row.get("id"),
        name: row.get("name"),
        content: row.get("content"),
        is_default: row.get::<i64, _>("is_default") == 1,
        created_at: row.get("created_at"),
        updated_at: row.get("updated_at"),
    }
}

pub(crate) fn map_chat_row(row: &sqlx::sqlite::SqliteRow, include_messages: bool) -> ChatHistory {
    let messages = if include_messages {
        let raw: Option<String> = row.get("messages");
        raw.as_deref()
            .and_then(|s| serde_json::from_str::<Value>(s).ok())
    } else {
        None
    };
    ChatHistory {
        id: row.get("id"),
        title: row.get("title"),
        messages,
        prompt_id: row.get("prompt_id"),
        created_at: row.get("created_at"),
        updated_at: row.get("updated_at"),
    }
}

pub(crate) fn parse_card_state(raw: &str) -> ReviewCardState {
    match raw {
        "learning" => ReviewCardState::Learning,
        "review" => ReviewCardState::Review,
        "relearning" => ReviewCardState::Relearning,
        _ => ReviewCardState::New,
    }
}

pub(crate) async fn find_question_by_id(
    pool: &SqlitePool,
    id: i64,
) -> Result<Option<Question>, DomainError> {
    let row = sqlx::query(
        "SELECT id, bank_id, kind, stem_md, payload, analysis_md, created_at, updated_at
         FROM questions
         WHERE id = ?1 AND deleted_at IS NULL",
    )
    .bind(id)
    .fetch_optional(pool)
    .await
    .map_err(|e| DomainError::Database(format!("读取题目失败: {e}")))?;
    row.as_ref().map(map_question_row).transpose()
}

pub(crate) async fn find_questions_by_ids(
    pool: &SqlitePool,
    ids: &[i64],
) -> Result<Vec<Question>, DomainError> {
    let mut unique_ids = Vec::new();
    let mut seen = HashSet::new();
    for &id in ids {
        if id > 0 && seen.insert(id) {
            unique_ids.push(id);
        }
    }
    if unique_ids.is_empty() {
        return Ok(Vec::new());
    }

    let placeholders = vec!["?"; unique_ids.len()].join(", ");
    let sql = format!(
        "SELECT id, bank_id, kind, stem_md, payload, analysis_md, created_at, updated_at
         FROM questions
         WHERE id IN ({placeholders}) AND deleted_at IS NULL"
    );
    let mut q = sqlx::query(&sql);
    for id in &unique_ids {
        q = q.bind(*id);
    }
    let rows = q
        .fetch_all(pool)
        .await
        .map_err(|e| DomainError::Database(format!("批量读取题目失败: {e}")))?;

    let mut by_id = HashMap::with_capacity(rows.len());
    for row in &rows {
        let question = map_question_row(row)?;
        by_id.insert(question.id, question);
    }

    let mut ordered = Vec::with_capacity(by_id.len());
    for id in unique_ids {
        if let Some(question) = by_id.remove(&id) {
            ordered.push(question);
        }
    }
    Ok(ordered)
}
