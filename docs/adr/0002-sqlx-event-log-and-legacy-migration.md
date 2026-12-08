# ADR-0002: 采用 sqlx 异步连接池、事件日志数据模型与旧库自动备份迁移

- **状态**：已接受（2026-12-08）
- **背景**：v1.9.1 后端使用 `rusqlite` + `RefCell<Connection>`，每次 Tauri command 调用均重开连接并重复执行建表/迁移检查；大部分命令为同步 `pub fn` 阻塞主线程；`settings_repo.rs` 在写入 Windows 凭据管理器后仍明文写一份 `ai_api_key` 到 SQLite；错题本与练习统计分散维护计数器，无法支撑 FSRS 与知识点掌握度演化。

## 决策

1. **存储引擎**：迁至 `sqlx`（`SqlitePool` 注入 `tauri::State` 启动初始化一次），开启 WAL、`foreign_keys=ON`、`busy_timeout=5000`、`synchronous=NORMAL` 与启动期 `PRAGMA quick_check`。
2. **迁移体系**：用 `sqlx::migrate!` 嵌入式版本 SQL 取代代码拼接 `IF NOT EXISTS` + 手写版本表双轨制。
3. **事件日志模型**：以不可变 `attempts` 表作为作答唯一事实来源，错题本、`review_states`（FSRS）、统计看板与知识点 `mastery_states` 均由其推导；题目引入 `deleted_at` 回收站与 `question_revisions` 版本历史。
4. **旧库无损升级与密钥清洗**：检测到 v1.9.x 数据库时，先强制 `VACUUM INTO <appData>/backups/pre-v2-<ts>.db` 备份，再在单事务内搬迁并合成初始 `attempts`/`review_states`；确认 Windows 凭据管理器可回读后，清除 SQLite 中的明文 `ai_api_key`。

## 后果

- **正面**：彻底消除每请求建表/主线程阻塞/明文密钥隐患；为 M3 变更流、M6 FTS5/sqlite-vec/FSRS 提供单一稳固地基。
- **权衡**：旧版汇总计数无法还原到逐次作答时间点，通过确定性合成记录平滑承接历史统计与错题状态。
