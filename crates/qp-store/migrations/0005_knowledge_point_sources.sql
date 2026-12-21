-- 0005: 知识点与题-点映射来源追踪（auto_local / auto_ai / manual），保障人工调整永不被后台自动归纳覆盖

ALTER TABLE knowledge_points ADD COLUMN source TEXT NOT NULL DEFAULT 'manual';
ALTER TABLE question_knowledge_points ADD COLUMN source TEXT NOT NULL DEFAULT 'manual';

CREATE INDEX IF NOT EXISTS idx_v2_kp_bank_source ON knowledge_points(bank_id, source);
