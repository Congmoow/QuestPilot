use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use qp_domain::{
    DbHealthStatus, DomainError, QuestionKind, compute_content_hash,
    synthesize_review_state_from_legacy,
};
use serde_json::{Value, json};
use sqlx::sqlite::{SqliteConnectOptions, SqliteJournalMode, SqlitePoolOptions, SqliteSynchronous};
use sqlx::{Executor, Row, SqliteConnection, SqlitePool};

static MIGRATOR: sqlx::migrate::Migrator = sqlx::migrate!("./migrations");

/// 初始化文件型 SQLite 连接池：执行 `PRAGMA quick_check`、自动备份升级 v1.9.x 旧库并运行嵌入迁移。
pub async fn open_and_initialize_pool(
    db_path: &Path,
) -> Result<(SqlitePool, DbHealthStatus), DomainError> {
    if let Some(parent) = db_path.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| DomainError::Config(format!("创建数据库目录失败: {e}")))?;
    }

    let options = SqliteConnectOptions::new()
        .filename(db_path)
        .create_if_missing(true)
        .journal_mode(SqliteJournalMode::Wal)
        .foreign_keys(true)
        .busy_timeout(Duration::from_secs(10))
        .synchronous(SqliteSynchronous::Normal);

    let pool = SqlitePoolOptions::new()
        .max_connections(8)
        .connect_with(options)
        .await
        .map_err(|e| DomainError::Database(format!("打开 SQLite 连接池失败: {e}")))?;

    let integrity_messages = run_quick_check(&pool).await?;
    let backup = match initialize_schema(&pool, db_path).await {
        Ok(backup) => backup,
        Err(error) => {
            pool.close().await;
            return Err(error);
        }
    };

    ensure_default_prompt(&pool).await?;
    if let Err(err) = prune_stale_history(&pool).await {
        tracing::warn!(error = %err, "启动清理历史日志/修订记录失败（不影响正常启动）");
    }

    Ok((
        pool,
        DbHealthStatus {
            ok: true,
            integrity_messages,
            migrated_from_v1: backup.is_some(),
            backup_path: backup.map(|path| path.to_string_lossy().into_owned()),
        },
    ))
}

/// 测试用内存 SQLite 连接池（开启外键与 v2 迁移）。
pub async fn open_in_memory_pool() -> Result<(SqlitePool, DbHealthStatus), DomainError> {
    let options = SqliteConnectOptions::new()
        .filename(":memory:")
        .foreign_keys(true);
    let pool = SqlitePoolOptions::new()
        .max_connections(1)
        .connect_with(options)
        .await
        .map_err(|e| DomainError::Database(format!("打开内存 SQLite 失败: {e}")))?;
    MIGRATOR
        .run(&pool)
        .await
        .map_err(|e| DomainError::Migration(format!("运行内存库迁移失败: {e}")))?;
    ensure_default_prompt(&pool).await?;
    Ok((
        pool,
        DbHealthStatus {
            ok: true,
            integrity_messages: vec!["ok".to_string()],
            migrated_from_v1: false,
            backup_path: None,
        },
    ))
}

pub async fn vacuum_snapshot(pool: &SqlitePool, target_path: &Path) -> Result<(), DomainError> {
    let snapshot = stage_vacuum_snapshot(pool, target_path).await?;
    fs::rename(&snapshot, target_path)
        .map_err(|err| DomainError::Config(format!("原子替换备份文件失败: {err}")))
}

/// 在目标目录生成独立快照。调用方负责最终重命名，失败或取消时自动清理临时文件。
pub(crate) async fn stage_vacuum_snapshot<'e>(
    source: impl Executor<'e, Database = sqlx::Sqlite>,
    target_path: &Path,
) -> Result<tempfile::TempPath, DomainError> {
    use std::sync::atomic::{AtomicU64, Ordering};
    static SNAPSHOT_SEQ: AtomicU64 = AtomicU64::new(1);

    let parent = target_path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    fs::create_dir_all(parent)
        .map_err(|e| DomainError::Config(format!("创建备份目录失败: {e}")))?;

    let file_name = target_path
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("snapshot.db");
    let ts = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let seq = SNAPSHOT_SEQ.fetch_add(1, Ordering::Relaxed);
    let temp_path = tempfile::TempPath::try_from_path(parent.join(format!(
        ".{file_name}.{}.{ts}.{seq}.tmp",
        std::process::id()
    )))
    .map_err(|err| DomainError::Config(format!("生成临时备份路径失败: {err}")))?;

    sqlx::query("VACUUM INTO ?1")
        .bind(temp_path.to_string_lossy().as_ref())
        .execute(source)
        .await
        .map_err(|err| DomainError::Database(format!("VACUUM INTO 备份失败: {err}")))?;

    if !temp_path.is_file() {
        return Err(DomainError::Database(
            "VACUUM INTO 未生成有效备份文件".to_string(),
        ));
    }
    Ok(temp_path)
}

async fn run_quick_check(pool: &SqlitePool) -> Result<Vec<String>, DomainError> {
    let rows = sqlx::query("PRAGMA quick_check")
        .fetch_all(pool)
        .await
        .map_err(|e| DomainError::Corrupted(format!("执行 PRAGMA quick_check 失败: {e}")))?;

    let messages: Vec<String> = rows
        .into_iter()
        .map(|row| row.get::<String, _>(0))
        .collect();

    if messages.len() != 1 || !messages[0].eq_ignore_ascii_case("ok") {
        return Err(DomainError::Corrupted(format!(
            "SQLite 完整性体检未通过: {}",
            messages.join("; ")
        )));
    }
    Ok(messages)
}

async fn table_exists(conn: &mut SqliteConnection, name: &str) -> Result<bool, DomainError> {
    let exists: i64 = sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = ?1)",
    )
    .bind(name)
    .fetch_one(conn)
    .await
    .map_err(|e| DomainError::Database(format!("查询表存在性失败: {e}")))?;
    Ok(exists == 1)
}

pub(crate) async fn has_staged_v1_tables(conn: &mut SqliteConnection) -> Result<bool, DomainError> {
    sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type = 'table' AND name IN
         ('_v1_question_banks', '_v1_questions', '_v1_practice_records', '_v1_wrong_book', '_v1_chat_history'))",
    )
    .fetch_one(conn)
    .await
    .map_err(|err| DomainError::Migration(format!("检查未完成的旧库升级失败: {err}")))
}

async fn initialize_schema(
    pool: &SqlitePool,
    db_path: &Path,
) -> Result<Option<PathBuf>, DomainError> {
    // 写锁覆盖判定、改表、SQLx 迁移记录、数据和校验。SQLx 在同一连接上使用嵌套保存点。
    let mut tx = pool
        .begin_with("BEGIN IMMEDIATE")
        .await
        .map_err(|err| DomainError::Migration(format!("开启数据库升级事务失败: {err}")))?;
    let pending =
        table_exists(&mut tx, "question_banks").await? || has_staged_v1_tables(&mut tx).await?;
    let backup = if pending {
        // WAL 模式下由另一个只读视图生成备份，确保回滚时快照仍独立可用。
        let path = create_pre_v2_backup(pool, db_path).await?;
        tracing::info!(backup_path = %path.display(), "旧库升级前备份完成");
        rename_v1_tables_for_upgrade(&mut tx).await?;
        Some(path)
    } else {
        None
    };

    MIGRATOR
        .run_direct(&mut *tx)
        .await
        .map_err(|err| DomainError::Migration(format!("执行数据库迁移失败: {err}")))?;
    if let Some(path) = &backup {
        let mixed: bool = sqlx::query_scalar(
            "SELECT EXISTS(SELECT 1 FROM banks) OR EXISTS(SELECT 1 FROM questions)
                 OR EXISTS(SELECT 1 FROM practice_sessions) OR EXISTS(SELECT 1 FROM chat_threads)
                 OR EXISTS(SELECT 1 FROM review_states) OR EXISTS(SELECT 1 FROM attempts)",
        )
        .fetch_one(&mut *tx)
        .await
        .map_err(|err| DomainError::Migration(format!("检查升级冲突失败: {err}")))?;
        if mixed {
            return Err(DomainError::Migration(format!(
                "检测到未完成的升级且新库已有数据，已停止自动合并并保留两套记录。备份：{}",
                path.display()
            )));
        }
        migrate_v1_data_into_v2(&mut tx).await?;
    }
    tx.commit()
        .await
        .map_err(|err| DomainError::Migration(format!("提交数据库升级事务失败: {err}")))?;
    Ok(backup)
}

async fn create_pre_v2_backup(pool: &SqlitePool, db_path: &Path) -> Result<PathBuf, DomainError> {
    let backup_dir = db_path
        .parent()
        .unwrap_or_else(|| Path::new("."))
        .join("backups");
    let ts = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|e| DomainError::Config(format!("生成备份时间戳失败: {e}")))?
        .as_nanos();
    let backup_path = backup_dir.join(format!("pre-v2-{ts}.db"));
    vacuum_snapshot(pool, &backup_path).await?;
    Ok(backup_path)
}

async fn rename_v1_tables_for_upgrade(conn: &mut SqliteConnection) -> Result<(), DomainError> {
    let rename_pairs = [
        ("question_banks", "_v1_question_banks"),
        ("questions", "_v1_questions"),
        ("practice_records", "_v1_practice_records"),
        ("wrong_book", "_v1_wrong_book"),
        ("chat_history", "_v1_chat_history"),
    ];

    for (old_name, new_name) in rename_pairs {
        if !table_exists(conn, old_name).await? {
            continue;
        }
        // 旧预览版中断时，v2 的空 questions 可能与已改名的旧表共存。
        if old_name == "questions" {
            let v2: bool = sqlx::query_scalar(
                "SELECT EXISTS(SELECT 1 FROM pragma_table_info('questions') WHERE name = 'stem_md')"
            )
            .fetch_one(&mut *conn)
            .await
            .map_err(|err| DomainError::Migration(format!("识别题目表版本失败: {err}")))?;
            if v2 {
                continue;
            }
        }
        if table_exists(conn, new_name).await? {
            return Err(DomainError::Migration(format!(
                "旧表 {old_name} 与 {new_name} 并存，已保留备份，停止自动合并"
            )));
        }
        let sql = format!("ALTER TABLE {old_name} RENAME TO {new_name}");
        conn.execute(sql.as_str())
            .await
            .map_err(|e| DomainError::Migration(format!("重命名旧表 {old_name} 失败: {e}")))?;
    }
    if !table_exists(conn, "_v1_question_banks").await? {
        return Err(DomainError::Migration(
            "旧库缺少题库表，已保留备份，停止自动升级".into(),
        ));
    }

    let old_indexes = [
        "idx_questions_bank_id",
        "idx_questions_type",
        "idx_questions_content",
        "idx_wrong_book_bank_id",
        "idx_wrong_book_last_wrong_at",
        "idx_practice_bank_id",
        "idx_chat_history_updated",
    ];
    for idx in old_indexes {
        let sql = format!("DROP INDEX IF EXISTS {idx}");
        conn.execute(sql.as_str())
            .await
            .map_err(|e| DomainError::Migration(format!("清理旧索引 {idx} 失败: {e}")))?;
    }

    Ok(())
}

async fn migrate_v1_data_into_v2(tx: &mut SqliteConnection) -> Result<(), DomainError> {
    // 1. 题库：保留原始 ID
    sqlx::query(
        "INSERT INTO banks (id, name, description, created_at, updated_at)
             SELECT id, name, description,
                    COALESCE(created_at, datetime('now')),
                    COALESCE(updated_at, datetime('now'))
             FROM _v1_question_banks",
    )
    .execute(&mut *tx)
    .await
    .map_err(|e| DomainError::Migration(format!("迁移题库表失败: {e}")))?;

    // 2. 题目：转换为强类型 JSONB 载荷 + 计算内容哈希 + 写入 v1 初始版本快照
    if table_exists(tx, "_v1_questions").await? {
        let rows = sqlx::query(
            "SELECT q.id, q.bank_id, q.type, q.content, q.options, q.answer, q.analysis,
                    COALESCE(q.created_at, datetime('now')) AS created_at,
                    COALESCE(q.updated_at, datetime('now')) AS updated_at
             FROM _v1_questions q",
        )
        .fetch_all(&mut *tx)
        .await
        .map_err(|e| DomainError::Migration(format!("读取旧题目失败: {e}")))?;

        for row in rows {
            let id: i64 = row.get("id");
            let bank_id: i64 = row.get("bank_id");
            let qtype: String = row.get("type");
            let content: String = row.get("content");
            let options_raw: Option<String> = row.get("options");
            let answer: String = row.get("answer");
            let analysis: Option<String> = row.get("analysis");
            let created_at: String = row.get("created_at");
            let updated_at: String = row.get("updated_at");

            let parsed_options: Option<Value> = options_raw
                .as_deref()
                .and_then(|s| serde_json::from_str::<Value>(s).ok());
            let kind = QuestionKind::from_legacy_lenient(&qtype, parsed_options.as_ref(), &answer);
            let payload_json = serde_json::to_string(&kind)
                .map_err(|e| DomainError::Migration(format!("序列化题目载荷失败: {e}")))?;
            let content_hash = compute_content_hash(&content, &kind);

            sqlx::query(
                "INSERT INTO questions
                   (id, bank_id, kind, stem_md, payload, analysis_md, content_hash, version, deleted_at, created_at, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, 1, NULL, ?8, ?9)",
            )
            .bind(id)
            .bind(bank_id)
            .bind(kind.kind_str())
            .bind(&content)
            .bind(&payload_json)
            .bind(&analysis)
            .bind(&content_hash)
            .bind(&created_at)
            .bind(&updated_at)
            .execute(&mut *tx)
            .await
            .map_err(|e| DomainError::Migration(format!("写入新题目 {id} 失败: {e}")))?;

            let snapshot = json!({
                "kind": kind,
                "stemMd": content,
                "analysisMd": analysis,
            })
            .to_string();
            sqlx::query(
                "INSERT INTO question_revisions (question_id, version, snapshot, created_at)
                 VALUES (?1, 1, ?2, ?3)",
            )
            .bind(id)
            .bind(&snapshot)
            .bind(&created_at)
            .execute(&mut *tx)
            .await
            .map_err(|e| DomainError::Migration(format!("写入题目初始版本快照失败: {e}")))?;
        }
    }

    // 3. 练习汇总记录 -> practice_sessions
    if table_exists(tx, "_v1_practice_records").await? {
        sqlx::query(
            "INSERT INTO practice_sessions (id, bank_id, mode, total, correct, wrong, accuracy, started_at, finished_at)
             SELECT pr.id, pr.bank_id, 'legacy_practice', pr.total, pr.correct, pr.wrong, pr.accuracy,
                    COALESCE(pr.created_at, datetime('now')),
                    COALESCE(pr.created_at, datetime('now'))
             FROM _v1_practice_records pr",
        )
        .execute(&mut *tx)
        .await
        .map_err(|e| DomainError::Migration(format!("迁移练习记录失败: {e}")))?;
    }

    // 4. 错题本 -> review_states（初始化 FSRS 状态）+ 合成 attempts 历史记录（自动过滤孤儿题目）
    if table_exists(tx, "_v1_wrong_book").await? {
        let rows = sqlx::query(
            "SELECT wb.question_id, q.bank_id, wb.wrong_count, wb.correct_count,
                    COALESCE(wb.added_at, datetime('now')) AS added_at,
                    COALESCE(wb.last_wrong_at, datetime('now')) AS last_wrong_at
             FROM _v1_wrong_book wb
             INNER JOIN questions q ON q.id = wb.question_id",
        )
        .fetch_all(&mut *tx)
        .await
        .map_err(|e| DomainError::Migration(format!("读取旧错题本失败: {e}")))?;

        for row in rows {
            let question_id: i64 = row.get("question_id");
            let bank_id: i64 = row.get("bank_id");
            let wrong_count: i64 = row.get("wrong_count");
            let correct_count: i64 = row.get("correct_count");
            let added_at: String = row.get("added_at");
            let last_wrong_at: String = row.get("last_wrong_at");

            let review = synthesize_review_state_from_legacy(
                question_id,
                wrong_count,
                correct_count,
                &last_wrong_at,
            );

            sqlx::query(
                "INSERT INTO review_states
                   (question_id, bank_id, stability, difficulty, lapses, reps, consecutive_correct,
                    state, in_wrong_book, added_to_wrong_book_at, last_wrong_at, due_at, last_review_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, 1, ?9, ?10, ?11, ?12)",
            )
            .bind(question_id)
            .bind(bank_id)
            .bind(review.stability)
            .bind(review.difficulty)
            .bind(review.lapses)
            .bind(review.reps)
            .bind(review.consecutive_correct)
            .bind(review.state.as_str())
            .bind(&added_at)
            .bind(&last_wrong_at)
            .bind(&review.due_at)
            .bind(&review.last_review_at)
            .execute(&mut *tx)
            .await
            .map_err(|e| DomainError::Migration(format!("写入复习状态失败: {e}")))?;

            let synth_answer = json!({ "syntheticFromV1WrongBook": true, "wrongCount": wrong_count, "correctCount": correct_count }).to_string();
            sqlx::query(
                "INSERT INTO attempts (session_id, question_id, bank_id, answer, grade, duration_ms, answered_at)
                 VALUES (NULL, ?1, ?2, ?3, 'incorrect', 0, ?4)",
            )
            .bind(question_id)
            .bind(bank_id)
            .bind(&synth_answer)
            .bind(&last_wrong_at)
            .execute(&mut *tx)
            .await
            .map_err(|e| DomainError::Migration(format!("写入合成作答事件失败: {e}")))?;
        }
    }

    // 5. 聊天记录 -> chat_threads
    if table_exists(tx, "_v1_chat_history").await? {
        sqlx::query(
            "INSERT INTO chat_threads (id, title, messages, prompt_id, created_at, updated_at)
             SELECT id, title, messages, prompt_id,
                    COALESCE(created_at, datetime('now')),
                    COALESCE(updated_at, datetime('now'))
             FROM _v1_chat_history",
        )
        .execute(&mut *tx)
        .await
        .map_err(|e| DomainError::Migration(format!("迁移聊天记录失败: {e}")))?;
    }

    // 6. 清理旧表与旧版迁移元数据表
    for drop_table in [
        "_v1_wrong_book",
        "_v1_practice_records",
        "_v1_questions",
        "_v1_question_banks",
        "_v1_chat_history",
        "schema_migrations",
    ] {
        let sql = format!("DROP TABLE IF EXISTS {drop_table}");
        sqlx::query(&sql)
            .execute(&mut *tx)
            .await
            .map_err(|e| DomainError::Migration(format!("清理旧表 {drop_table} 失败: {e}")))?;
    }

    sqlx::query(
        "INSERT INTO operation_logs (action, detail, created_at)
         VALUES ('数据库升级', '已从 v1.9.x 无损升级至 v2 事件日志模型', datetime('now'))",
    )
    .execute(&mut *tx)
    .await
    .map_err(|e| DomainError::Migration(format!("写入升级日志失败: {e}")))?;

    let fk_violations = sqlx::query("PRAGMA foreign_key_check")
        .fetch_all(&mut *tx)
        .await
        .map_err(|e| DomainError::Migration(format!("外键一致性校验失败: {e}")))?;
    if !fk_violations.is_empty() {
        return Err(DomainError::Migration(format!(
            "迁移后发现 {} 条外键冲突",
            fk_violations.len()
        )));
    }

    Ok(())
}

const MAX_OPERATION_LOGS: i64 = 5000;
const MAX_REVISIONS_PER_QUESTION: i64 = 20;
pub(crate) const MAX_CHANGE_LOG_ROWS: i64 = 5000;

/// 按保留行数上限裁剪 `change_log`，并在同一事务内推进 `change_log_meta.min_seq` 水位，
/// 让持有过期 `since_seq` 游标的订阅端能够触发全量刷新而非静默漏掉事件。
pub(crate) async fn prune_change_log_with_cap(
    pool: &SqlitePool,
    max_rows: i64,
) -> Result<i64, DomainError> {
    let safe_max = max_rows.max(1);
    let mut tx = pool
        .begin_with("BEGIN IMMEDIATE")
        .await
        .map_err(|e| DomainError::Database(format!("开启裁剪变更日志事务失败: {e}")))?;

    let cutoff_seq: Option<i64> = sqlx::query_scalar(
        "SELECT MIN(seq) FROM (
           SELECT seq FROM change_log ORDER BY seq DESC LIMIT ?1
         )",
    )
    .bind(safe_max)
    .fetch_one(&mut *tx)
    .await
    .map_err(|e| DomainError::Database(format!("计算变更日志保留边界失败: {e}")))?;

    if let Some(cutoff) = cutoff_seq {
        let pruned_max: i64 =
            sqlx::query_scalar("SELECT COALESCE(MAX(seq), 0) FROM change_log WHERE seq < ?1")
                .bind(cutoff)
                .fetch_one(&mut *tx)
                .await
                .map_err(|e| DomainError::Database(format!("计算变更日志裁剪水位失败: {e}")))?;

        if pruned_max > 0 {
            sqlx::query("DELETE FROM change_log WHERE seq <= ?1")
                .bind(pruned_max)
                .execute(&mut *tx)
                .await
                .map_err(|e| DomainError::Database(format!("裁剪过期变更日志失败: {e}")))?;

            sqlx::query(
                "INSERT INTO change_log_meta (id, min_seq) VALUES (1, ?1)
                 ON CONFLICT(id) DO UPDATE SET min_seq = MAX(min_seq, excluded.min_seq)",
            )
            .bind(pruned_max)
            .execute(&mut *tx)
            .await
            .map_err(|e| DomainError::Database(format!("更新变更日志水位失败: {e}")))?;
        }
    }

    let min_seq: i64 = sqlx::query_scalar(
        "SELECT COALESCE((SELECT min_seq FROM change_log_meta WHERE id = 1), 0)",
    )
    .fetch_one(&mut *tx)
    .await
    .map_err(|e| DomainError::Database(format!("读取变更日志水位失败: {e}")))?;

    tx.commit()
        .await
        .map_err(|e| DomainError::Database(format!("提交裁剪变更日志事务失败: {e}")))?;

    Ok(min_seq)
}

/// 限制 `operation_logs`、`question_revisions` 与 `change_log` 的无界增长；
/// `change_log` 裁剪会同步推进 `change_log_meta.min_seq` 水位供订阅端检测游标失效。
async fn prune_stale_history(pool: &SqlitePool) -> Result<(), DomainError> {
    sqlx::query(
        "DELETE FROM operation_logs
         WHERE id NOT IN (
           SELECT id FROM operation_logs ORDER BY id DESC LIMIT ?1
         )",
    )
    .bind(MAX_OPERATION_LOGS)
    .execute(pool)
    .await
    .map_err(|e| DomainError::Database(format!("清理历史操作日志失败: {e}")))?;

    sqlx::query(
        "DELETE FROM question_revisions
         WHERE id IN (
           SELECT id FROM (
             SELECT id, ROW_NUMBER() OVER (PARTITION BY question_id ORDER BY version DESC, id DESC) AS rn
             FROM question_revisions
           )
           WHERE rn > ?1
         )",
    )
    .bind(MAX_REVISIONS_PER_QUESTION)
    .execute(pool)
    .await
    .map_err(|e| DomainError::Database(format!("清理历史题目修订记录失败: {e}")))?;

    prune_change_log_with_cap(pool, MAX_CHANGE_LOG_ROWS).await?;

    Ok(())
}

async fn ensure_default_prompt(pool: &SqlitePool) -> Result<(), DomainError> {
    let count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM ai_prompts")
        .fetch_one(pool)
        .await
        .map_err(|e| DomainError::Database(format!("检查默认 Prompt 失败: {e}")))?;

    if count > 0 {
        return Ok(());
    }

    sqlx::query(
        "INSERT INTO ai_prompts (name, content, is_default, created_at, updated_at)
         VALUES (?1, ?2, 1, datetime('now'), datetime('now'))",
    )
    .bind("默认")
    .bind("你是一个智能学习助手，专门帮助用户解答学习相关的问题。请用简洁清晰的语言回答，必要时可以使用示例说明。")
    .execute(pool)
    .await
    .map_err(|e| DomainError::Database(format!("创建默认 Prompt 失败: {e}")))?;
    Ok(())
}
