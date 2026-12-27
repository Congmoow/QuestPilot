# QuestPilot 第三轮架构复核

本轮从 `refactor/architecture-overhaul` 的 `a90483c` 继续，逐项复查[第二轮评审](./2026-12-21-architecture-review-round2.md)中会影响数据一致性、服务生命周期和接口兼容的问题。当前模块划分以[架构基线](../architecture/target-architecture-v3.md)为准。

## 主要发现与处理

| 触发条件 | 原有影响 | 本轮处理和回归证据 |
|---|---|---|
| 桌面命令与后台任务同时修改 API 方案 | 每次创建的服务各有互斥锁，两个写入可能互相覆盖 | [宿主](../../apps/desktop/src-tauri/src/state.rs)按打开的数据库装配一次服务。并发测试从命令和后台提供者两路保存八套方案，换库测试核对旧提供者读取新库并收到刷新通知。 |
| 系统密钥库访问失败或 SQLite 提交失败 | 空槽与读取异常难以区分，主密钥和方案槽可能不同步 | [配置服务](../../crates/qp-app/src/services/api_profiles.rs)使用严格读取和补偿。[故障注入测试](../../crates/qp-app/tests/services_unit.rs)覆盖空库、损坏的配置、密钥回读失败、数据库失败和操作日志失败。 |
| 断线期间新增超过 500 条记录，或新库序号小于旧游标 | 补发只读一页，旧游标会挡住后续更新 | [变更流](../../apps/desktop/src-tauri/src/change_feed.rs)按水位分页。回归用例导入 507 道题，逐条比对序号。浏览器重连依据最后收到的事件 ID 续传，日志缺失时通知全量刷新。 |
| AI 生成速度超过浏览器消费速度 | 队列满时丢失分片或终止事件 | [开发桥](../../apps/desktop/src-tauri/src/dev_bridge.rs)等待有界队列的空位。容量为 1 的测试逐条核对 128 个分片和结束帧，[流式代理](../../apps/desktop/src-tauri/src/commands/ai_proxy.rs)另测下游停滞时的取消。 |
| 重新关联知识点并按历史作答重建掌握度 | FSRS 的 Hard 评分被记录成部分得分，重放与实时更新对同一次作答的判断不同 | [领域规则](../../crates/qp-domain/src/review.rs)识别有明确 FSRS 评分的记录。[SQLite 用例](../../crates/qp-store/tests/integration/review_bkt.rs)对比重新关联前后的掌握度和错题时间。 |
| 模型在检索中途切换，或批量编码返回短批次 | 同次查询可能使用两种维度，不完整结果可能进入缓存 | [语义仓储](../../crates/qp-store/src/repos/semantic.rs)固定每次查询的模型。[缓存同步](../../crates/qp-store/src/embeddings.rs)在写事务前检查返回数量、维度及有限值。 |
| 文件导入或 IPC 收到不完整的数据 | 不同格式的填空数判定不一致，前端可能直接使用校验失败的数据 | [导入层](../../crates/qp-ingest/src/lib.rs)复用领域填空判定。[前端校验](../../apps/desktop/src/api/schemas.ts)兼容历史可选字段并拒绝无效数据。直接导题与预览共用分块错误类型。 |
| AI 查重返回未发送的题号或拼接不同召回组 | 不在本次比对范围内的题目可能被预选为删除候选 | [查重流程](../../apps/desktop/src/features/question-preview/hooks/useDuplicateCheck.ts)只接受实际发送的正整数题号。两阶段结果还需来自同一召回组，最终删除仍由用户确认。 |

## 后续改动的检查入口

- 增加命令时同步编译 `dev-bridge`。注册表生成的枚举要求显式处理每个命令，包括走 SSE 或受桌面能力限制的命令。检查过程不再逐一执行全部命令。
- 改前端入口时运行 `pnpm run test:api-contract`。测试使用 TypeScript 符号解析来检查 API 门面的导出和生成命令调用。UI 的查重失败、脱敏和重试还有[浏览器回归用例](../../tests/e2e/m6-m8-intelligence.spec.ts)。
- 改模块边界时运行 `pnpm run arch:check`、`pnpm run arch:check:rust` 和 `pnpm run test:arch`。[检查样本](../../scripts/tests/architecture-gates.test.mjs)包含路径别名、动态导入环、重命名依赖和跨行访问存储端口。

## 适用范围与后续风险

- 系统密钥库与 SQLite 没有跨系统事务。补偿处理可观察到的失败，进程在两次写入之间异常退出仍需恢复机制。宿主单元测试使用内存密钥库，无法覆盖真实 Windows 凭据管理器的权限或系统故障。
- 删除方案时，旧命名槽在数据库提交后才清理。如果系统拒绝清理，凭据管理器中可能残留孤立条目。更新方案时，若写入与恢复都失败，应用会报告密钥库异常，需要核对相应方案。
- 换库后新请求和后台提供者取得新服务。持有旧服务的在途操作仍可能遇到连接池关闭，重试写入前应先确认上一次操作是否提交。
- 变更日志覆盖前端订阅的数据表。修改写路径时仍须检查提交后广播和回放的对应关系。本轮未引入数据库触发器或更改既有迁移。
- 浏览器端到端测试使用模拟的桌面接口。原生文件对话框、WebView2 窗口行为、真实模型下载和外部 AI 服务需要独立环境验证。
