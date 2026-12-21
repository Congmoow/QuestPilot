-- 聊天消息附件外置存储（避免 Base64 图片持续膨胀 chat_threads.messages JSON）
CREATE TABLE IF NOT EXISTS chat_attachments (
  hash TEXT PRIMARY KEY,
  mime_type TEXT NOT NULL,
  data BLOB NOT NULL,
  byte_size INTEGER NOT NULL,
  created_at TEXT NOT NULL DEFAULT (datetime('now'))
);

CREATE TABLE IF NOT EXISTS chat_thread_attachments (
  thread_id INTEGER NOT NULL,
  attachment_hash TEXT NOT NULL,
  PRIMARY KEY (thread_id, attachment_hash),
  FOREIGN KEY (thread_id) REFERENCES chat_threads(id) ON DELETE CASCADE,
  FOREIGN KEY (attachment_hash) REFERENCES chat_attachments(hash) ON DELETE CASCADE
);

CREATE INDEX IF NOT EXISTS idx_v2_chat_thread_attachments_hash
  ON chat_thread_attachments(attachment_hash);

-- change_log 裁剪水位元数据：min_seq 及之前的记录已被归档/清理
CREATE TABLE IF NOT EXISTS change_log_meta (
  id INTEGER PRIMARY KEY CHECK (id = 1),
  min_seq INTEGER NOT NULL DEFAULT 0
);
INSERT OR IGNORE INTO change_log_meta (id, min_seq) VALUES (1, 0);
