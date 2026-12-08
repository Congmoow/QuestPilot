-- M6: SQLite FTS5 全文检索（trigram）与本地题目向量缓存表

CREATE VIRTUAL TABLE IF NOT EXISTS questions_fts USING fts5(
  stem_md,
  analysis_md,
  content='questions',
  content_rowid='id',
  tokenize='trigram'
);

-- 首次迁移时将已有题目回填进 FTS5 索引
INSERT INTO questions_fts(rowid, stem_md, analysis_md)
SELECT id, stem_md, COALESCE(analysis_md, '')
FROM questions;

CREATE TRIGGER IF NOT EXISTS questions_fts_ai AFTER INSERT ON questions BEGIN
  INSERT INTO questions_fts(rowid, stem_md, analysis_md)
  VALUES (new.id, new.stem_md, COALESCE(new.analysis_md, ''));
END;

CREATE TRIGGER IF NOT EXISTS questions_fts_ad AFTER DELETE ON questions BEGIN
  INSERT INTO questions_fts(questions_fts, rowid, stem_md, analysis_md)
  VALUES ('delete', old.id, old.stem_md, COALESCE(old.analysis_md, ''));
END;

CREATE TRIGGER IF NOT EXISTS questions_fts_au AFTER UPDATE ON questions BEGIN
  INSERT INTO questions_fts(questions_fts, rowid, stem_md, analysis_md)
  VALUES ('delete', old.id, old.stem_md, COALESCE(old.analysis_md, ''));
  INSERT INTO questions_fts(rowid, stem_md, analysis_md)
  VALUES (new.id, new.stem_md, COALESCE(new.analysis_md, ''));
END;

CREATE TABLE IF NOT EXISTS question_embeddings (
  question_id INTEGER PRIMARY KEY,
  model_id TEXT NOT NULL,
  dim INTEGER NOT NULL,
  vector BLOB NOT NULL,
  content_hash TEXT NOT NULL,
  updated_at TEXT NOT NULL DEFAULT (datetime('now')),
  FOREIGN KEY (question_id) REFERENCES questions(id) ON DELETE CASCADE
);

CREATE INDEX IF NOT EXISTS idx_question_embeddings_model
  ON question_embeddings(model_id);
