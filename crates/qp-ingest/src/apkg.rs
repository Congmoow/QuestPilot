//! Anki `.apkg` 导出器：构建真实 Anki 2.1 SQLite `collection.anki2` 并打包为 `.apkg` ZIP。

use std::fmt::Write as _;

use qp_domain::{DomainError, ErrorCode, Question};
use serde_json::json;
use sqlx::sqlite::{SqliteConnectOptions, SqlitePoolOptions};

use crate::zip_io::write_zip_bytes;

#[derive(serde::Deserialize)]
struct OptionRow {
    id: String,
    text: String,
}

fn escape_anki_html(input: &str) -> String {
    input
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('\n', "<br>")
}

fn format_front_html(question: &Question) -> String {
    let mut html = escape_anki_html(&question.content);
    if let Some(opts_val) = &question.options
        && let Ok(opts) = serde_json::from_value::<Vec<OptionRow>>(opts_val.clone())
        && !opts.is_empty()
    {
        html.push_str("<br><br>");
        for opt in opts {
            let _ = write!(
                html,
                "<div><b>{}.</b> {}</div>",
                escape_anki_html(&opt.id),
                escape_anki_html(&opt.text)
            );
        }
    }
    html
}

fn format_back_html(question: &Question) -> String {
    let mut html = format!("<b>答案：</b>{}", escape_anki_html(&question.answer));
    if let Some(analysis) = question
        .analysis
        .as_deref()
        .filter(|s| !s.trim().is_empty())
    {
        let _ = write!(html, "<hr><div>{}</div>", escape_anki_html(analysis.trim()));
    }
    html
}

fn field_checksum(front_plain: &str) -> i64 {
    let digest = blake3::hash(front_plain.as_bytes());
    let b = digest.as_bytes();
    i64::from(u32::from_be_bytes([b[0], b[1], b[2], b[3]]))
}

/// 将指定题库题目导出为标准 Anki `.apkg` 字节流（可直接双击或导入 Anki Desktop / AnkiDroid）。
pub async fn export_anki_apkg(
    deck_name: &str,
    questions: &[Question],
) -> Result<Vec<u8>, DomainError> {
    if questions.is_empty() {
        return Err(DomainError::validation(
            ErrorCode::EmptyExport,
            "没有可导出的题目",
        ));
    }

    let tmp_dir = tempfile::tempdir()
        .map_err(|e| DomainError::Config(format!("创建 Anki 临时目录失败: {e}")))?;
    let db_path = tmp_dir.path().join("collection.anki2");

    let opts = SqliteConnectOptions::new()
        .filename(&db_path)
        .create_if_missing(true);
    let pool = SqlitePoolOptions::new()
        .max_connections(1)
        .connect_with(opts)
        .await
        .map_err(|e| DomainError::Database(format!("创建 collection.anki2 失败: {e}")))?;

    let schema_sql = r#"
        CREATE TABLE col (
            id integer primary key,
            crt integer not null,
            mod integer not null,
            scm integer not null,
            ver integer not null,
            dty integer not null,
            usn integer not null,
            ls integer not null,
            conf text not null,
            models text not null,
            decks text not null,
            dconf text not null,
            tags text not null
        );
        CREATE TABLE notes (
            id integer primary key,
            guid text not null,
            mid integer not null,
            mod integer not null,
            usn integer not null,
            tags text not null,
            flds text not null,
            sfld integer not null,
            csum integer not null,
            flags integer not null,
            data text not null
        );
        CREATE TABLE cards (
            id integer primary key,
            nid integer not null,
            did integer not null,
            ord integer not null,
            mod integer not null,
            usn integer not null,
            type integer not null,
            queue integer not null,
            due integer not null,
            ivl integer not null,
            factor integer not null,
            reps integer not null,
            lapses integer not null,
            left integer not null,
            odue integer not null,
            odid integer not null,
            flags integer not null,
            data text not null
        );
        CREATE TABLE revlog (
            id integer primary key,
            cid integer not null,
            usn integer not null,
            ease integer not null,
            ivl integer not null,
            lastIvl integer not null,
            factor integer not null,
            time integer not null,
            type integer not null
        );
        CREATE TABLE graves (
            usn integer not null,
            oid integer not null,
            type integer not null
        );
    "#;

    sqlx::raw_sql(schema_sql)
        .execute(&pool)
        .await
        .map_err(|e| DomainError::Database(format!("初始化 Anki 表结构失败: {e}")))?;

    let now_sec: i64 = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(1_700_000_000, |d| d.as_secs() as i64);
    let now_ms = now_sec * 1000;
    let model_id: i64 = 1_607_392_319;
    let deck_id: i64 = 1_607_392_320;
    let clean_deck = if deck_name.trim().is_empty() {
        "QuestPilot 导出牌组"
    } else {
        deck_name.trim()
    };

    let models = json!({
        model_id.to_string(): {
            "id": model_id,
            "name": "QuestPilot Basic",
            "type": 0,
            "mod": now_sec,
            "usn": -1,
            "sortf": 0,
            "did": deck_id,
            "tmpls": [{
                "name": "Card 1",
                "ord": 0,
                "qfmt": "{{Front}}",
                "afmt": "{{FrontSide}}<hr id=answer>{{Back}}",
                "bqfmt": "",
                "bafmt": "",
                "did": null
            }],
            "flds": [
                { "name": "Front", "ord": 0, "sticky": false, "rtl": false, "font": "Arial", "size": 18, "media": [] },
                { "name": "Back", "ord": 1, "sticky": false, "rtl": false, "font": "Arial", "size": 18, "media": [] }
            ],
            "css": ".card { font-family: 'Segoe UI', 'Noto Sans SC', sans-serif; font-size: 16px; line-height: 1.6; color: #1e293b; background: #ffffff; }"
        }
    });

    let decks = json!({
        "1": { "id": 1, "name": "Default", "mod": now_sec, "usn": 0, "lrnToday": [0, 0], "revToday": [0, 0], "newToday": [0, 0], "timeToday": [0, 0], "collapsed": false, "browserCollapsed": false, "desc": "", "dyn": 0, "conf": 1 },
        deck_id.to_string(): { "id": deck_id, "name": clean_deck, "mod": now_sec, "usn": -1, "lrnToday": [0, 0], "revToday": [0, 0], "newToday": [0, 0], "timeToday": [0, 0], "collapsed": false, "browserCollapsed": false, "desc": "Exported by QuestPilot v3", "dyn": 0, "conf": 1 }
    });

    let dconf = json!({
        "1": { "id": 1, "name": "Default", "replayq": true, "lapse": { "delays": [10], "mult": 0, "minInt": 1, "leechFails": 8, "leechAction": 0 }, "rev": { "perDay": 200, "ease4": 1.3, "fuzz": 0.05, "minSpace": 1, "ivlFct": 1, "maxIvl": 36500, "bury": false }, "timer": 0, "maxTaken": 60, "usn": 0, "new": { "delays": [1, 10], "ints": [1, 4, 7], "initialFactor": 2500, "separate": true, "order": 1, "perDay": 20, "bury": false }, "mod": 0, "autoplay": true }
    });

    let conf = json!({
        "activeDecks": [deck_id],
        "curDeck": deck_id,
        "newSpread": 0,
        "collapseTime": 1200,
        "timeLim": 0,
        "estTimes": true,
        "dueCounts": true,
        "curModel": model_id,
        "nextPos": questions.len() + 1,
        "sortType": "noteFld",
        "sortBackwards": false,
        "addToCur": true
    });

    sqlx::query(
        "INSERT INTO col (id, crt, mod, scm, ver, dty, usn, ls, conf, models, decks, dconf, tags)
         VALUES (1, ?1, ?2, ?3, 11, 0, 0, 0, ?4, ?5, ?6, ?7, '{}')",
    )
    .bind(now_sec)
    .bind(now_ms)
    .bind(now_ms)
    .bind(conf.to_string())
    .bind(models.to_string())
    .bind(decks.to_string())
    .bind(dconf.to_string())
    .execute(&pool)
    .await
    .map_err(|e| DomainError::Database(format!("写入 Anki 牌组元数据失败: {e}")))?;

    for (idx, q) in questions.iter().enumerate() {
        let note_id = now_ms + (idx as i64) + 1;
        let card_id = note_id + 100_000;
        let guid = format!("qp-{}-{idx}", q.id);
        let front = format_front_html(q);
        let back = format_back_html(q);
        let flds = format!("{front}\x1f{back}");
        let csum = field_checksum(&q.content);
        let tags = format!(" questpilot {} ", q.r#type);

        sqlx::query(
            "INSERT INTO notes (id, guid, mid, mod, usn, tags, flds, sfld, csum, flags, data)
             VALUES (?1, ?2, ?3, ?4, -1, ?5, ?6, ?7, ?8, 0, '')",
        )
        .bind(note_id)
        .bind(&guid)
        .bind(model_id)
        .bind(now_sec)
        .bind(&tags)
        .bind(&flds)
        .bind(&q.content)
        .bind(csum)
        .execute(&pool)
        .await
        .map_err(|e| DomainError::Database(format!("写入 Anki 笔记失败: {e}")))?;

        sqlx::query(
            "INSERT INTO cards (id, nid, did, ord, mod, usn, type, queue, due, ivl, factor, reps, lapses, left, odue, odid, flags, data)
             VALUES (?1, ?2, ?3, 0, ?4, -1, 0, 0, ?5, 0, 0, 0, 0, 0, 0, 0, 0, '')",
        )
        .bind(card_id)
        .bind(note_id)
        .bind(deck_id)
        .bind(now_sec)
        .bind((idx + 1) as i64)
        .execute(&pool)
        .await
        .map_err(|e| DomainError::Database(format!("写入 Anki 卡片失败: {e}")))?;
    }

    // 显式关闭连接池，确保 Windows 上文件句柄立即释放
    pool.close().await;

    let sqlite_bytes = std::fs::read(&db_path)
        .map_err(|e| DomainError::Config(format!("读取临时 collection.anki2 失败: {e}")))?;

    write_zip_bytes(&[("collection.anki2", &sqlite_bytes), ("media", b"{}")])
        .map_err(|e| DomainError::Config(format!("打包 Anki .apkg 失败: {e}")))
}
