-- 优化看板学习活动热力图查询（WHERE answered_at >= ... GROUP BY day）
CREATE INDEX IF NOT EXISTS idx_v2_attempts_answered_at ON attempts(answered_at);
