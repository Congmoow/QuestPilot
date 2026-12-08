# ADR-0003: 端到端类型化 IPC（tauri-specta）与实时数据层退路策略

- **状态**：已接受（2026-12-08）
- **背景**：v1.9.1 前后端类型手抄维护，已出现 `questionCount` 与 `question_count` 字段漂移；前端多页面依赖分散的 `invalidateQueries` 列表维持缓存一致，容易漏刷。

## 决策

1. **唯一契约源**：后端 `qp-tauri` 使用 `tauri-specta`（精确 `=` 锁版本）导出 `packages/bindings`，CI 校验证明生成物无 diff；后端统一返回结构化错误码 `AppError { code, details }`，由前端 Paraglide 映射为中英双语提示。
2. **实时数据层**：通过 SQLite `change_log` 推送增量变更流给前端 **TanStack DB**，实现本地亚毫秒查询与乐观写入。
3. **RC 依赖退路**：若 `tauri-specta` v2 RC 或 `@tanstack/db` 1.0 RC 在升级期出现阻塞性缺陷，分别平滑回退至 `taurpc` 与 `@tanstack/react-query` v5 + 后端领域事件自动失效，不改变领域与仓储设计。
