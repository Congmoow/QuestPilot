# Step 2 实测评测报告：`qp-embed` 本地语义向量检索与查重评估

> 评测日期：2026-12-13 · 测试平台：Windows x86_64（MSVC `rustc 1.100.1`）  
> 评测基准代码：[crates/qp-embed/src/eval.rs](../../crates/qp-embed/src/eval.rs) · 评测运行器：[crates/qp-embed/examples/eval_benchmark.rs](../../crates/qp-embed/examples/eval_benchmark.rs)  
> 索引迁移测试：[crates/qp-store/tests/integration.rs](../../crates/qp-store/tests/integration.rs)（`step2_semantic_embeddings_migrate_cleanly_when_provider_changes`）

---

## 1. 评测目标与方法

本轮验证围绕《v3 架构基线》Step 2 提出的四个关键问题展开，所有结论均基于真实题库样例与本机实测数据：

1. **查重与检索召回质量**：构造 **48 对（96 题）** 覆盖高校计算机/数学/综合课程的评测集，分为 4 个均衡子集（每类 12 对）：
   - **中文同义改写（正样本）**：同一考点、低字面重合（如「死锁四条件」vs「多进程竞争资源陷入僵局的四大前提」）；
   - **公式与数学等价（正样本）**：LaTeX 符号表达与中文口述等价、变量更名（如 `$\int_0^1 x^2 \, dx$` vs `函数 $f(t)=t^2$ 在 $[0,1]$ 上的黎曼积分`）；
   - **中英混合与缩写（正样本）**：英文术语/缩写与中文全称互换（如 `RESTful GET/POST/PUT/DELETE` vs `查询/新建/全量覆盖/删除`、`Attention` 缩放因子、`SQL Injection / PreparedStatement`）；
   - **高字面混淆负样本（难负样本）**：字面高度重合但考点/答案相反或不同（如「过拟合高方差 vs 欠拟合高偏差」、「TCP 三次握手 vs 四次挥手」、「定积分 vs 不定积分」、「快排平均 vs 归并最坏」）。
2. **全库检索 vs 难负对抗双视角**：同时评测（a）以全部 96 题为底库的互检排序指标（`Recall@1` / `Recall@5` / `MRR` / 普通无关负样本 `ROC-AUC`）以及（b）高字面混淆难负样本分离度（正样本均分 vs 难负样本均分）。
3. **工程与资源代价**：实测模型磁盘体积、首次下载与热加载时间（`mmap`）、Windows 进程常驻内存（RSS `WorkingSetSize` 增量）、CPU 吞吐、800 题库迁移耗时，以及构建链接兼容性。
4. **索引迁移验证**：在 `qp-store` 中把 `SqliteStore` 升级为可注入 `Arc<dyn EmbeddingProvider>`，并实测从 256 维切换到 384/512 维模型时的零损坏事务迁移。

---

## 2. 关键构建发现：Windows 下 `ort-sys` 静态链接陷阱 vs 纯 Rust `candle`

在实测接入 `fastembed 7.8.2` 过程中，发现一个决定打包路线的关键事实：

- **`fastembed` 默认 ONNX 静态链接（`ort-download-binaries`）在 Windows MSVC 下存在 STL ABI 脆弱性**：
  `ort-sys v2.0.0-rc.15` 预编译静态 `.lib` 依赖较新版本 MSVC STL 内部符号（`__std_mismatch_1`、`__std_mismatch_8`、`__std_remove_1`、`__std_remove_8`、`__std_find_first_of_trivial_pos_1` 等），在本机 Visual Studio 2022 Professional 环境下触发 12 个 `LNK2019` 链接错误；即便通过动态加载 `onnxruntime.dll` 规避，也会额外引入 C++ 运行时分发与 DLL 寻址复杂度。
- **`fastembed 7.8.2` 的 `bert-text` 纯 Rust（`candle-core` + `candle-nn`）后端一次通过**：
  开启 `default-features = false, features = ["bert-text", "hf-hub-rustls-tls", "fancy-regex"]` 后，零 C++ 静态库、零外部 DLL、零 OpenSSL 依赖，通过 `mmap` 直接读取标准 HuggingFace `model.safetensors`，在 Windows MSVC 上顺利编译通过（Release 编译 `1m 27s`）且 `embed(&self, ...)` 天然无锁并发安全。
- **国内镜像下载陷阱（`hf-mirror.com`）**：
  实测当环境变量 `HF_ENDPOINT=https://hf-mirror.com` 时，其 302 跳转响应首跳不携带 `ETag` / `X-Linked-ETag`，会导致 `hf-hub 0.5` 直接报 `Header etag is missing`；直连 `https://huggingface.co` 可正常返回 `X-Linked-ETag` 完成下载。若未来产品化内置按需下载，**不可直接依赖 `hf-hub` 默认 ETag 强校验走镜像，需自建带断点续传与 SHA-256 校验的 Rust 下载器**。

---

## 3. 实测对比数据

| 指标 | `LocalNgramEmbedder`（当前基线） | `BAAI/bge-small-zh-v1.5`（纯 Rust `candle`） | `BAAI/bge-small-en-v1.5`（英文对照组） |
| :--- | :---: | :---: | :---: |
| **向量维度 / 1000 题 SQLite BLOB** | `256d` / `0.98 MB` | `512d` / `1.95 MB` | `384d` / `1.46 MB` |
| **模型磁盘体积** | `0 MB` | **`91.81 MB`** | `127.96 MB` |
| **首次下载耗时（含初始化）** | `0 ms` | `57.5 s`（经代理直连 HF） | `80.8 s` |
| **本地热加载耗时（`mmap`）** | `0.0 ms` | **`196.0 ms`** | `262.5 ms` |
| **进程 RSS 内存增量** | `+0.3 MB` | **`+105.6 MB`**（6.9 → 112.5 MB） | `+133.8 MB` |
| **CPU 推理吞吐（96 题批处理）** | `27,677 ~ 92,575 题/s` | `23.4 ~ 145.0 题/s`* | `8.4 ~ 63.6 题/s`* |
| **估算 800 题全库重索引耗时** | `< 30 ms` | **`5.5 ~ 34.2 s`**（后台分批可接受） | `12.6 ~ 95.2 s` |
| **全库检索 Recall@1（96 题底库）** | `12.5%` | **`37.5%`（3.0×）** | `11.1%` |
| **全库检索 Recall@5（96 题底库）** | `38.9%` | **`75.0%`（1.93×）** | `26.4%` |
| **全库检索 MRR** | `0.2466` | **`0.5167`（2.10×）** | `0.2176` |
| **普通无关负样本 ROC-AUC** | `0.7930` | **`0.9111`（+0.118）** | `0.8101` |
| **正样本均分（中文 / 公式 / 中英混合）** | `0.100 / 0.154 / 0.096` | **`0.583 / 0.655 / 0.550`** | `0.785 / 0.743 / 0.693` |
| **高混淆难负样本均分（越低越好）** | `0.5167`（最高 `0.9025`） | `0.7748`（最高 `0.9581`） | `0.8871`（最高 `0.9942`） |
| **当前 UI 默认阈值 `0.72` 表现** | TP=0, FP=2, F1=`0.00` | TP=4, FP=8, F1=`0.17` | TP=21, FP=11, F1=`0.62` |

> *注：CPU 吞吐区间下限为后台并发编译负载下的测值（`task-3791`），上限为空闲 CPU 下的测值（`task-3759`）。*

---

## 4. 核心结论与产品决策建议

### 结论 A：为什么必须引入语义向量（用于「候选召回」与「相似题搜索」）
- 在低字面重合的同义改写题、公式等价题与中英混合题上，`LocalNgramEmbedder` 正样本平均相似度仅 **`0.1168`**（几乎等同于无关题），`Recall@1` 仅 `12.5%`、`Recall@5` 仅 `38.9%`，根本无法支撑真正的语义搜题与变式题联想。
- 仅 **91.81 MB** 的中文专精模型 `BAAI/bge-small-zh-v1.5` 即可将 `Recall@1` 提升 **3.0 倍（37.5%）**、`Recall@5` 提升近 **2 倍（75.0%）**、`MRR` 提升 **2.1 倍（0.5167）**，普通负样本 `ROC-AUC` 达到 **`0.9111`**，且热加载仅 **`196 ms`**、内存增量 **`+105.6 MB`**，完全在桌面应用可承受范围内。

### 结论 B：为什么「纯双塔 Embedding 阈值」绝不能替代查重终判
- 即使是 `BAAI/bge-small-zh-v1.5`，对**同主题反义/对照考题**依然会打出极高余弦相似度：
  - 「过拟合（高方差）vs 欠拟合（高偏差）」：`sim = 0.9581`
  - 「TCP 三次握手 vs 四次挥手」：`sim = 0.8780`
  - 「定积分 vs 不定积分」：`sim = 0.8443`
  - 「快排平均复杂度 vs 归并最坏复杂度」：`sim = 0.8170`
- 这是双塔（Bi-Encoder）表征的固有特性：**它衡量的是“主题语义邻近度”，而非“题干等价性”**。因此，无论是 n-gram 还是本地 BERT，都不应做无确认的自动删重，也不适合用单一写死阈值 `0.72` 一刀切。

### 结论 C：已落地的最终产品化架构（按需下载 + 零包体膨胀 + 两阶段混合查重）
1. **保持安装包零膨胀 & 精简纯 Rust 实现**：默认出厂使用 `LocalNgramEmbedder`（零体积、`< 30 ms` 响应），**不打包 92 MB 权重进 NSIS 安装包**。正式实现进一步剥离了 `fastembed` / `hf-hub` / `ort-sys` / `ureq` 冗余依赖，在 [local_bert.rs](../../crates/qp-embed/src/local_bert.rs) 中仅基于 `candle-core` + `candle-nn` + `tokenizers` 实现纯 Rust 离线 BERT（CLS 池化 + L2 归一化，本地 `mmap` 加载仅 **`61.6 ms`**，CPU 吞吐 **`162.5 题/s`**，复现完全一致的 `Recall@1 = 37.5%` / `Recall@5 = 75.0%` / `MRR = 0.5167` / `ROC-AUC = 0.9111`）。
2. **按需下载、SHA-256 校验与热切换闭环**：
   - 后端 [semantic_model.rs](../../apps/desktop/src-tauri/src/commands/semantic_model.rs) 提供 5 条强类型命令（状态查询、流式下载、中止取消、热切换、卸载删除），基于 `reqwest` 自动跟随 302 跳转（同时兼容 `hf-mirror.com` 国内镜像与 `huggingface.co` 官方源），逐文件 `.part` 落盘与严格 **SHA-256** 校验，通过 Tauri `Channel` 实时推送进度；删除模型时先卸载内存 `mmap` 句柄再清理磁盘。
   - [store.rs](../../crates/qp-store/src/store.rs) 升级为 `RwLock<Arc<dyn EmbeddingProvider>>` 支持运行时无重启热切换与 `(model_id, dim, blob_len)` 跨维度自动索引迁移（已通过集成测试验证）。
   - 前端「设置 → AI API」内置 [LocalSemanticModelCard.tsx](../../apps/desktop/src/features/settings/components/LocalSemanticModelCard.tsx) 提供镜像选择、进度条/取消、引擎切换与一键删除。
3. **两阶段混合查重上线**：[DuplicateCheckDialog.tsx](../../apps/desktop/src/features/question-preview/components/DuplicateCheckDialog.tsx) 明确标注当前语义引擎（`BGE 512d` / `n-gram 256d`）并支持展开原题并排对比；「AI 智能查重」已升级为**本地向量候选召回 → LLM 终判过滤难负样本**的两阶段工作流，显式拒判「过拟合 vs 欠拟合」「三次握手 vs 四次挥手」等高字面混淆对照题。
