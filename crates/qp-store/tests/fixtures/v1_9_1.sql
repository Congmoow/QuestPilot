-- 保留 1.9.1 桌面库的表名、外键和索引，所有记录为合成数据。
PRAGMA foreign_keys = ON;
CREATE TABLE schema_migrations (version INTEGER PRIMARY KEY, name TEXT NOT NULL, applied_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP);
CREATE TABLE question_banks (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL, description TEXT, created_at DATETIME DEFAULT CURRENT_TIMESTAMP, updated_at DATETIME DEFAULT CURRENT_TIMESTAMP);
CREATE TABLE questions (
    id INTEGER PRIMARY KEY AUTOINCREMENT, bank_id INTEGER NOT NULL,
    type TEXT NOT NULL CHECK(type IN ('single', 'multiple', 'boolean', 'fill', 'short')),
    content TEXT NOT NULL, options TEXT, answer TEXT NOT NULL, analysis TEXT,
    created_at DATETIME DEFAULT CURRENT_TIMESTAMP, updated_at DATETIME DEFAULT CURRENT_TIMESTAMP,
    FOREIGN KEY (bank_id) REFERENCES question_banks(id) ON DELETE CASCADE
);
CREATE TABLE practice_records (
    id INTEGER PRIMARY KEY AUTOINCREMENT, bank_id INTEGER NOT NULL, total INTEGER NOT NULL,
    correct INTEGER NOT NULL, wrong INTEGER NOT NULL, accuracy INTEGER NOT NULL,
    created_at DATETIME DEFAULT CURRENT_TIMESTAMP,
    FOREIGN KEY (bank_id) REFERENCES question_banks(id) ON DELETE CASCADE
);
CREATE TABLE wrong_book (
    question_id INTEGER PRIMARY KEY, bank_id INTEGER NOT NULL,
    wrong_count INTEGER NOT NULL DEFAULT 0, correct_count INTEGER NOT NULL DEFAULT 0,
    added_at DATETIME DEFAULT CURRENT_TIMESTAMP, last_wrong_at DATETIME DEFAULT CURRENT_TIMESTAMP
);
CREATE TABLE chat_history (id INTEGER PRIMARY KEY AUTOINCREMENT, title TEXT NOT NULL, messages TEXT NOT NULL, prompt_id INTEGER, created_at DATETIME DEFAULT CURRENT_TIMESTAMP, updated_at DATETIME DEFAULT CURRENT_TIMESTAMP);
CREATE TABLE settings (key TEXT PRIMARY KEY, value TEXT NOT NULL);
CREATE TABLE drafts (id INTEGER PRIMARY KEY CHECK (id = 1), data TEXT NOT NULL, saved_at DATETIME DEFAULT CURRENT_TIMESTAMP);
CREATE TABLE ai_prompts (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL, content TEXT NOT NULL, is_default INTEGER NOT NULL DEFAULT 0, created_at DATETIME DEFAULT CURRENT_TIMESTAMP, updated_at DATETIME DEFAULT CURRENT_TIMESTAMP);
CREATE TABLE operation_logs (id INTEGER PRIMARY KEY AUTOINCREMENT, action TEXT NOT NULL, detail TEXT, created_at DATETIME DEFAULT CURRENT_TIMESTAMP);

CREATE INDEX idx_questions_bank_id ON questions(bank_id);
CREATE INDEX idx_questions_type ON questions(type);
CREATE INDEX idx_questions_content ON questions(content);
CREATE INDEX idx_wrong_book_bank_id ON wrong_book(bank_id);
CREATE INDEX idx_wrong_book_last_wrong_at ON wrong_book(last_wrong_at);
CREATE INDEX idx_practice_bank_id ON practice_records(bank_id);
CREATE INDEX idx_chat_history_updated ON chat_history(updated_at);

INSERT INTO schema_migrations (version, name) VALUES (1, '001_initial_schema');
INSERT INTO question_banks (id, name) VALUES (10, '升级验收题库');
INSERT INTO questions (id, bank_id, type, content, answer) VALUES (101, 10, 'fill', '六乘七等于多少？', '42');
INSERT INTO practice_records (id, bank_id, total, correct, wrong, accuracy) VALUES (20, 10, 1, 0, 1, 0);
INSERT INTO wrong_book (question_id, bank_id, wrong_count) VALUES (101, 10, 1);
INSERT INTO ai_prompts (id, name, content, is_default) VALUES (3, '默认', '验收用提示', 1);
INSERT INTO chat_history (id, title, messages, prompt_id) VALUES (30, '升级验收对话', '[]', 3);
INSERT INTO settings (key, value) VALUES ('theme', 'light');
INSERT INTO drafts (id, data) VALUES (1, '{}');
