//! Anki `.apkg` 导出器：构建真实 Anki 2.1 SQLite `collection.anki2` 并打包为 `.apkg` ZIP。

use std::fmt::Write as _;
use std::io::Write;

use flate2::Compression;
use flate2::write::DeflateEncoder;
use qp_domain::{DomainError, ErrorCode, Question};
use serde_json::json;
use sqlx::sqlite::{SqliteConnectOptions, SqlitePoolOptions};

const EOCD_SIG: [u8; 4] = [0x50, 0x4b, 0x05, 0x06];
const CENTRAL_DIR_SIG: u32 = 0x0201_4b50;
const LOCAL_HEADER_SIG: u32 = 0x0403_4b50;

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

/// 将内存文件集合打包为标准 Deflate ZIP 字节流（纯 Rust，仅依赖 `flate2` 与 `crc32fast`）。
fn write_zip_bytes(entries: &[(&str, &[u8])]) -> Result<Vec<u8>, String> {
    let mut out = Vec::<u8>::with_capacity(4096);
    let mut central_dir = Vec::<u8>::with_capacity(512);

    for &(name, raw) in entries {
        let local_offset = out.len() as u32;
        let crc = crc32fast::hash(raw);
        let mut encoder = DeflateEncoder::new(Vec::new(), Compression::default());
        encoder
            .write_all(raw)
            .map_err(|e| format!("压缩 {name} 失败: {e}"))?;
        let compressed = encoder
            .finish()
            .map_err(|e| format!("完成压缩 {name} 失败: {e}"))?;

        let name_bytes = name.as_bytes();
        let name_len = name_bytes.len() as u16;
        let comp_len = compressed.len() as u32;
        let uncomp_len = raw.len() as u32;

        // Local File Header
        out.extend_from_slice(&LOCAL_HEADER_SIG.to_le_bytes());
        out.extend_from_slice(&20_u16.to_le_bytes());
        out.extend_from_slice(&0x0800_u16.to_le_bytes());
        out.extend_from_slice(&8_u16.to_le_bytes());
        out.extend_from_slice(&0_u16.to_le_bytes());
        out.extend_from_slice(&0_u16.to_le_bytes());
        out.extend_from_slice(&crc.to_le_bytes());
        out.extend_from_slice(&comp_len.to_le_bytes());
        out.extend_from_slice(&uncomp_len.to_le_bytes());
        out.extend_from_slice(&name_len.to_le_bytes());
        out.extend_from_slice(&0_u16.to_le_bytes());
        out.extend_from_slice(name_bytes);
        out.extend_from_slice(&compressed);

        // Central Directory File Header
        central_dir.extend_from_slice(&CENTRAL_DIR_SIG.to_le_bytes());
        central_dir.extend_from_slice(&20_u16.to_le_bytes());
        central_dir.extend_from_slice(&20_u16.to_le_bytes());
        central_dir.extend_from_slice(&0x0800_u16.to_le_bytes());
        central_dir.extend_from_slice(&8_u16.to_le_bytes());
        central_dir.extend_from_slice(&0_u16.to_le_bytes());
        central_dir.extend_from_slice(&0_u16.to_le_bytes());
        central_dir.extend_from_slice(&crc.to_le_bytes());
        central_dir.extend_from_slice(&comp_len.to_le_bytes());
        central_dir.extend_from_slice(&uncomp_len.to_le_bytes());
        central_dir.extend_from_slice(&name_len.to_le_bytes());
        central_dir.extend_from_slice(&0_u16.to_le_bytes());
        central_dir.extend_from_slice(&0_u16.to_le_bytes());
        central_dir.extend_from_slice(&0_u16.to_le_bytes());
        central_dir.extend_from_slice(&0_u16.to_le_bytes());
        central_dir.extend_from_slice(&0_u32.to_le_bytes());
        central_dir.extend_from_slice(&local_offset.to_le_bytes());
        central_dir.extend_from_slice(name_bytes);
    }

    let cd_offset = out.len() as u32;
    let cd_size = central_dir.len() as u32;
    out.extend_from_slice(&central_dir);

    let count = entries.len() as u16;
    out.extend_from_slice(&EOCD_SIG);
    out.extend_from_slice(&0_u16.to_le_bytes());
    out.extend_from_slice(&0_u16.to_le_bytes());
    out.extend_from_slice(&count.to_le_bytes());
    out.extend_from_slice(&count.to_le_bytes());
    out.extend_from_slice(&cd_size.to_le_bytes());
    out.extend_from_slice(&cd_offset.to_le_bytes());
    out.extend_from_slice(&0_u16.to_le_bytes());

    Ok(out)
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

#[cfg(test)]
mod tests {
    use std::io::Read;

    use flate2::read::DeflateDecoder;

    use super::*;

    fn read_zip_entry(zip: &[u8], target: &str) -> Option<Vec<u8>> {
        let mut pos = 0usize;
        while pos + 30 <= zip.len() {
            if u32::from_le_bytes([zip[pos], zip[pos + 1], zip[pos + 2], zip[pos + 3]])
                != LOCAL_HEADER_SIG
            {
                break;
            }
            let comp_method = u16::from_le_bytes([zip[pos + 8], zip[pos + 9]]);
            let comp_size =
                u32::from_le_bytes([zip[pos + 18], zip[pos + 19], zip[pos + 20], zip[pos + 21]])
                    as usize;
            let name_len = u16::from_le_bytes([zip[pos + 26], zip[pos + 27]]) as usize;
            let extra_len = u16::from_le_bytes([zip[pos + 28], zip[pos + 29]]) as usize;
            let name_start = pos + 30;
            let data_start = name_start + name_len + extra_len;
            let data_end = data_start + comp_size;
            let name = std::str::from_utf8(&zip[name_start..name_start + name_len]).ok()?;
            let slice = &zip[data_start..data_end];
            if name == target {
                if comp_method == 8 {
                    let mut out = Vec::new();
                    DeflateDecoder::new(slice).read_to_end(&mut out).ok()?;
                    return Some(out);
                }
                return Some(slice.to_vec());
            }
            pos = data_end;
        }
        None
    }

    #[tokio::test]
    async fn exports_valid_anki_apkg_with_readable_sqlite_collection() {
        let questions = vec![
            Question {
                id: 1,
                bank_id: 1,
                r#type: "single".into(),
                content: "HTTP 默认端口是多少？".into(),
                options: Some(json!([
                    { "id": "A", "text": "80" },
                    { "id": "B", "text": "443" }
                ])),
                answer: "A".into(),
                analysis: Some("HTTPS 默认 443，HTTP 默认 80".into()),
                created_at: "2026-01-01 00:00:00".into(),
                updated_at: "2026-01-01 00:00:00".into(),
            },
            Question {
                id: 2,
                bank_id: 1,
                r#type: "boolean".into(),
                content: "TCP 是面向连接的可靠传输协议".into(),
                options: None,
                answer: "正确".into(),
                analysis: None,
                created_at: "2026-01-01 00:00:00".into(),
                updated_at: "2026-01-01 00:00:00".into(),
            },
        ];

        let apkg = export_anki_apkg("网络基础牌组", &questions).await.unwrap();
        let media = read_zip_entry(&apkg, "media").expect("missing media entry");
        assert_eq!(String::from_utf8(media).unwrap(), "{}");

        let sqlite_bytes =
            read_zip_entry(&apkg, "collection.anki2").expect("missing collection.anki2 entry");
        let tmp = tempfile::tempdir().unwrap();
        let extracted = tmp.path().join("collection.anki2");
        std::fs::write(&extracted, &sqlite_bytes).unwrap();

        let pool = SqlitePoolOptions::new()
            .max_connections(1)
            .connect_with(SqliteConnectOptions::new().filename(&extracted))
            .await
            .unwrap();
        let note_count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM notes")
            .fetch_one(&pool)
            .await
            .unwrap();
        let card_count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM cards")
            .fetch_one(&pool)
            .await
            .unwrap();
        pool.close().await;

        assert_eq!(note_count, 2);
        assert_eq!(card_count, 2);
    }
}
