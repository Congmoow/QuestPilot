//! 真实题库语义查重评测套件（Step 2）。
//!
//! 覆盖 4 类典型考题语义场景：
//! 1. `ChineseParaphrase`：纯中文概念同义改写（低字面重叠、同考点）；
//! 2. `FormulaMath`：数学公式/LaTeX 与中文文字表述等价改写、变量更名；
//! 3. `MixedCnEn`：中英混合术语、英文缩写与中文全称互换；
//! 4. `HardNegative`：高字面重叠但考点/答案截然不同的易混淆负样本。

use std::collections::HashSet;
use std::time::Instant;

use serde::{Deserialize, Serialize};

use crate::{EmbeddingItem, EmbeddingProvider, cosine_similarity, find_semantic_duplicates};

/// 当前桌面端 UI（`DuplicateCheckDialog.tsx`）默认使用的本地语义查重阈值。
pub const UI_DEFAULT_SEMANTIC_THRESHOLD: f64 = 0.72;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EvalCategory {
    ChineseParaphrase,
    FormulaMath,
    MixedCnEn,
    HardNegative,
}

impl EvalCategory {
    pub fn label(self) -> &'static str {
        match self {
            Self::ChineseParaphrase => "中文同义改写",
            Self::FormulaMath => "公式与数学等价",
            Self::MixedCnEn => "中英混合与缩写",
            Self::HardNegative => "高字面混淆负样本",
        }
    }

    pub fn all() -> [Self; 4] {
        [
            Self::ChineseParaphrase,
            Self::FormulaMath,
            Self::MixedCnEn,
            Self::HardNegative,
        ]
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EvalPair {
    pub id: String,
    pub category: EvalCategory,
    pub text_a: String,
    pub text_b: String,
    pub is_duplicate: bool,
    pub note: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PairScore {
    pub id: String,
    pub category: EvalCategory,
    pub is_duplicate: bool,
    pub similarity: f64,
    pub note: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ThresholdMetrics {
    pub threshold: f64,
    pub tp: usize,
    pub fp: usize,
    pub tn: usize,
    pub fn_count: usize,
    pub precision: f64,
    pub recall: f64,
    pub f1: f64,
    pub accuracy: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CategoryMetrics {
    pub category: EvalCategory,
    pub count: usize,
    pub is_duplicate_group: bool,
    pub mean_sim: f64,
    pub min_sim: f64,
    pub max_sim: f64,
    pub pass_rate_at_ui_default: f64,
    pub pass_rate_at_best: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EvalReport {
    pub model_id: String,
    pub dimension: usize,
    pub pair_count: usize,
    pub positive_count: usize,
    pub negative_count: usize,
    /// 全库跨题检索指标（以全部 96 题为底库，检验 36 组同义正样本互检排序质量）
    pub retrieval_recall_at_1: f64,
    pub retrieval_recall_at_5: f64,
    pub retrieval_mrr: f64,
    pub normal_neg_mean: f64,
    pub normal_neg_roc_auc: f64,
    /// 高字面混淆难负样本对抗指标（如三次握手 vs 四次挥手、过拟合 vs 欠拟合）
    pub roc_auc: f64,
    pub pr_auc: f64,
    pub pos_mean: f64,
    pub pos_p10: f64,
    pub pos_min: f64,
    pub hard_neg_mean: f64,
    pub hard_neg_p90: f64,
    pub hard_neg_max: f64,
    pub separation_gap: f64,
    pub ui_default_metrics: ThresholdMetrics,
    pub best_threshold_metrics: ThresholdMetrics,
    pub cluster_f1_at_best: f64,
    pub category_metrics: Vec<CategoryMetrics>,
    pub embed_corpus_ms: f64,
    pub throughput_qps: f64,
    pub blob_bytes_per_1000: usize,
    pub worst_false_negatives: Vec<PairScore>,
    pub worst_false_positives: Vec<PairScore>,
}

fn pair(
    id: &str,
    category: EvalCategory,
    text_a: &str,
    text_b: &str,
    is_duplicate: bool,
    note: &str,
) -> EvalPair {
    EvalPair {
        id: id.to_string(),
        category,
        text_a: text_a.to_string(),
        text_b: text_b.to_string(),
        is_duplicate,
        note: note.to_string(),
    }
}

/// 内置 48 对覆盖中文、公式、中英混合与高字面混淆负样本的标准题库查重评测集。
pub fn default_eval_corpus() -> Vec<EvalPair> {
    vec![
        // ── 1. 中文同义改写（12 对正样本） ─────────────────────────────────────
        pair(
            "zh-01",
            EvalCategory::ChineseParaphrase,
            "操作系统中产生死锁必须同时满足哪四个必要条件？",
            "多进程并发竞争资源时陷入僵局无法继续推进的四大前提分别是什么？",
            true,
            "死锁四条件同义表达",
        ),
        pair(
            "zh-02",
            EvalCategory::ChineseParaphrase,
            "为什么建立可靠连接需要三次握手而不是两次握手？",
            "面向连接的传输层协议在初始化会话时采用三步确认而非两步的根本原因是什么？",
            true,
            "三次握手原因改写",
        ),
        pair(
            "zh-03",
            EvalCategory::ChineseParaphrase,
            "深层神经网络训练中出现梯度消失现象的原因及常见缓解手段有哪些？",
            "反向传播过程中浅层参数更新停滞不前是如何造成的，工程上通常怎样克服？",
            true,
            "梯度消失同义描述",
        ),
        pair(
            "zh-04",
            EvalCategory::ChineseParaphrase,
            "关系型数据库事务的原子性、一致性、隔离性和持久性分别代表什么含义？",
            "请解释数据库管理系统保障并发读写可靠性的四大基础属性。",
            true,
            "数据库事务四大属性",
        ),
        pair(
            "zh-05",
            EvalCategory::ChineseParaphrase,
            "机器学习模型在训练集上误差极低但在测试集表现很差是什么现象，如何防止？",
            "当模型过度记忆训练样本噪声导致泛化能力下降时，可以采取哪些正则化策略？",
            true,
            "过拟合定义与防治",
        ),
        pair(
            "zh-06",
            EvalCategory::ChineseParaphrase,
            "简述卷积神经网络中池化层的主要功能与意义。",
            "图像特征提取网络里引入空间下采样操作主要起到哪些效果？",
            true,
            "池化层与空间下采样",
        ),
        pair(
            "zh-07",
            EvalCategory::ChineseParaphrase,
            "虚拟内存管理中，程序访问尚未调入物理主存的页面时会触发什么机制？",
            "简述分页存储体系下逻辑地址对应页表项无效时引发缺页异常的处理流程。",
            true,
            "缺页中断机制",
        ),
        pair(
            "zh-08",
            EvalCategory::ChineseParaphrase,
            "为什么数据库索引通常优先采用 B+ 树而不是普通 B 树？",
            "说明所有真实记录指针都集中在叶子节点且横向串联的平衡多路查找树在磁盘范围查询中的优势。",
            true,
            "B+ 树索引优势",
        ),
        pair(
            "zh-09",
            EvalCategory::ChineseParaphrase,
            "简述计算机组成原理中高速缓存命中率与局部性原理的关系。",
            "为什么 CPU 访存表现出时间和空间聚集特征时，多级缓存架构的加速效果最显著？",
            true,
            "缓存局部性原理",
        ),
        pair(
            "zh-10",
            EvalCategory::ChineseParaphrase,
            "什么是哈希冲突，常用的解决散列表地址碰撞的方法有哪些？",
            "当两个不同关键字映射到散列数组同一槽位时，开放定址与链地址法如何化解？",
            true,
            "哈希冲突解决方法",
        ),
        pair(
            "zh-11",
            EvalCategory::ChineseParaphrase,
            "计算机视觉中边缘检测算子如何利用图像灰度梯度定位物体轮廓？",
            "说明基于像素亮度一阶导数突变来提取二维图像边界线条的基本思想。",
            true,
            "图像边缘检测梯度思想",
        ),
        pair(
            "zh-12",
            EvalCategory::ChineseParaphrase,
            "简述面向对象编程中多态的实现原理与运行时动态绑定机制。",
            "父类引用指向子类实例时，程序如何在执行期决定调用哪个覆写版本的方法？",
            true,
            "多态与动态绑定",
        ),
        // ── 2. 数学公式与等价改写（12 对正样本） ───────────────────────────────
        pair(
            "math-01",
            EvalCategory::FormulaMath,
            "求定积分 $\\int_0^1 x^2 \\, dx$ 的值。",
            "计算函数 $f(t)=t^2$ 在闭区间 $[0, 1]$ 上的黎曼积分结果。",
            true,
            "定积分变量替换与中文表述",
        ),
        pair(
            "math-02",
            EvalCategory::FormulaMath,
            "已知同阶方阵 $A, B$ 均可逆，则乘积的逆矩阵 $(AB)^{-1}$ 等于什么？",
            "若两个 $n$ 阶非奇异矩阵 $P$ 和 $Q$ 存在逆矩阵，求 $(PQ)^{-1}$ 的展开式。",
            true,
            "可逆矩阵乘积求逆变量更名",
        ),
        pair(
            "math-03",
            EvalCategory::FormulaMath,
            "写出贝叶斯定理的条件概率公式 $P(A|B)=\\frac{P(B|A)P(A)}{P(B)}$ 并说明各项含义。",
            "已知先验概率与观测似然度，如何依据贝叶斯公式计算事件发生后的后验概率？",
            true,
            "贝叶斯定理公式与文字等价",
        ),
        pair(
            "math-04",
            EvalCategory::FormulaMath,
            "求重要极限 $\\lim_{x \\to 0} \\frac{\\sin x}{x}$ 的值。",
            "当自变量无限趋近于零时，正弦函数与其自变量之比的极限是多少？",
            true,
            "重要极限公式与口述等价",
        ),
        pair(
            "math-05",
            EvalCategory::FormulaMath,
            "一元二次方程 $ax^2 + bx + c = 0$ ($a \\ne 0$) 有两个不相等实根的判别条件是什么？",
            "二次多项式存在两个互异实数解时，判别式 $\\Delta = b^2 - 4ac$ 必须满足什么不等式？",
            true,
            "二次方程实根判别式",
        ),
        pair(
            "math-06",
            EvalCategory::FormulaMath,
            "多分类交叉熵损失函数 $L = -\\sum_{i=1}^C y_i \\log \\hat{y}_i$ 的数学意义是什么？",
            "为什么神经网络分类任务常用真实标签与预测概率分布的负对数似然作为优化目标？",
            true,
            "交叉熵公式与负对数似然等价",
        ),
        pair(
            "math-07",
            EvalCategory::FormulaMath,
            "证明方阵 $A$ 的特征值满足 $\\det(A - \\lambda I) = 0$。",
            "如何通过求解特征多项式行列式为零来确定线性变换的特征值 $\\lambda$？",
            true,
            "特征值与特征多项式",
        ),
        pair(
            "math-08",
            EvalCategory::FormulaMath,
            "写出函数 $e^x$ 在 $x=0$ 处的麦克劳林展开式 $\\sum_{n=0}^{\\infty} \\frac{x^n}{n!}$。",
            "求自然指数函数在原点附近的泰勒幂级数展开通项。",
            true,
            "指数函数麦克劳林/泰勒展开",
        ),
        pair(
            "math-09",
            EvalCategory::FormulaMath,
            "若随机变量 $X \\sim N(\\mu, \\sigma^2)$，写出其标准化变换 $Z = \\frac{X - \\mu}{\\sigma}$ 后的分布。",
            "将服从一般正态分布的随机变量减去均值再除以标准差，会转化为哪种标准概率分布？",
            true,
            "正态分布标准化",
        ),
        pair(
            "math-10",
            EvalCategory::FormulaMath,
            "求复合函数 $y = \\ln(1 + x^2)$ 的一阶导数 $\\frac{dy}{dx}$。",
            "根据链式求导法则计算自然对数函数 $\\ln(1 + u^2)$ 对自变量 $u$ 的导函数。",
            true,
            "复合函数求导变量替换",
        ),
        pair(
            "math-11",
            EvalCategory::FormulaMath,
            "在图论中，含 $n$ 个顶点的无向连通树一定有多少条边？",
            "证明具有 $|V|$ 个节点的无环连通图满足边数 $|E| = |V| - 1$。",
            true,
            "树的边数与顶点数关系",
        ),
        pair(
            "math-12",
            EvalCategory::FormulaMath,
            "利用柯西-施瓦茨不等式 $|\\langle u, v \\rangle| \\le \\|u\\| \\|v\\|$ 说明余弦相似度的取值范围。",
            "为什么两个非零向量的内积除以其欧几里得范数乘积恒落在 $[-1, 1]$ 区间内？",
            true,
            "余弦相似度与柯西不等式",
        ),
        // ── 3. 中英混合与术语缩写改写（12 对正样本） ───────────────────────────
        pair(
            "mix-01",
            EvalCategory::MixedCnEn,
            "HTTP 与 HTTPS 的核心区别在于引入了哪一层 TLS/SSL 加密协议？",
            "安全超文本传输协议相比明文网页传输协议增加了怎样的传输层安全握手与证书校验机制？",
            true,
            "HTTP/HTTPS 与中文全称互换",
        ),
        pair(
            "mix-02",
            EvalCategory::MixedCnEn,
            "解释 RESTful API 中 GET、POST、PUT、DELETE 四种方法的幂等性差异。",
            "面向资源的 Web 接口设计里，查询、新建、全量覆盖和删除请求哪些支持重复执行且结果保持一致？",
            true,
            "RESTful 方法名与中文动作映射",
        ),
        pair(
            "mix-03",
            EvalCategory::MixedCnEn,
            "快速排序在平均情况与最坏情况下的时间复杂度分别是多少？",
            "QuickSort 的期望时间复杂度以及退化为 $O(n^2)$ 的最差输入分布是什么？",
            true,
            "快速排序与 QuickSort 互换",
        ),
        pair(
            "mix-04",
            EvalCategory::MixedCnEn,
            "JVM 垃圾回收器中年轻代为什么划分为 Eden 区与两个 Survivor 区？",
            "Java 虚拟机堆内存新生代采用复制清理算法时，伊甸园和两块幸存者区域如何协同工作？",
            true,
            "JVM Eden/Survivor 中英互换",
        ),
        pair(
            "mix-05",
            EvalCategory::MixedCnEn,
            "Transformer 中 Scaled Dot-Product Attention $\\text{Softmax}(\\frac{QK^T}{\\sqrt{d_k}})V$ 为什么要除以 $\\sqrt{d_k}$？",
            "缩放点积注意力机制对查询与键向量内积按特征维度开方进行缩放的目的是什么？",
            true,
            "Attention 缩放因子中英+公式",
        ),
        pair(
            "mix-06",
            EvalCategory::MixedCnEn,
            "什么是 SQL Injection 攻击，JDBC 的 PreparedStatement 如何防御？",
            "如何通过参数化预编译语句阻断恶意拼接数据库查询指令的安全注入漏洞？",
            true,
            "SQL 注入与 PreparedStatement",
        ),
        pair(
            "mix-07",
            EvalCategory::MixedCnEn,
            "简述 Docker 容器相比传统虚拟机（VM）在内核共享与启动开销上的区别。",
            "基于 Linux Namespace 和 Cgroups 的轻量级容器化技术为何比 Hypervisor 虚拟化更省资源？",
            true,
            "Docker/VM 与底层机制等价",
        ),
        pair(
            "mix-08",
            EvalCategory::MixedCnEn,
            "MySQL InnoDB 引擎中 MVCC（多版本并发控制）如何实现非阻塞一致性读？",
            "数据库借助隐藏事务版本号、Undo Log 版本链与 ReadView 怎样做到读写互不加锁？",
            true,
            "MVCC 缩写与实现原理等价",
        ),
        pair(
            "mix-09",
            EvalCategory::MixedCnEn,
            "DNS 域名解析默认使用 UDP 53 端口，在什么场景下会切换为 TCP？",
            "域名系统查询通常走无连接数据包协议，为何区域传输或超长报文响应时改用可靠字节流协议？",
            true,
            "DNS UDP/TCP 切换场景",
        ),
        pair(
            "mix-10",
            EvalCategory::MixedCnEn,
            "简述 Git 中 merge 与 rebase 两种合并分支方式在提交历史拓扑上的差异。",
            "版本控制工具里直接三方合并分支和变基重放提交分别会形成怎样的提交图谱？",
            true,
            "Git merge/rebase 中英对照",
        ),
        pair(
            "mix-11",
            EvalCategory::MixedCnEn,
            "计算机网络中 ARP 协议如何根据已知 IP 地址查询局域网内的 MAC 地址？",
            "地址解析协议在同一以太网广播域内怎样完成三层网际地址到二层硬件物理地址的映射？",
            true,
            "ARP/IP/MAC 与分层中文名称",
        ),
        pair(
            "mix-12",
            EvalCategory::MixedCnEn,
            "解释 Batch Normalization（BN）在深度网络训练中的作用及其在推理阶段的处理方式。",
            "批归一化层为何能加速神经网络收敛并允许更大学习率，测试预测时均值和方差如何取值？",
            true,
            "BatchNorm 与批归一化互换",
        ),
        // ── 4. 高字面混淆负样本（12 对负样本：高词面重合、不同考点/答案） ───────
        pair(
            "neg-01",
            EvalCategory::HardNegative,
            "TCP 协议三次握手建立连接的具体报文交互过程是什么？",
            "TCP 协议四次挥手断开连接的具体报文交互过程是什么？",
            false,
            "三次握手 vs 四次挥手",
        ),
        pair(
            "neg-02",
            EvalCategory::HardNegative,
            "快速排序在平均情况下的时间复杂度和空间复杂度是多少？",
            "归并排序在最坏情况下的时间复杂度和空间复杂度是多少？",
            false,
            "快排平均 vs 归并最坏",
        ),
        pair(
            "neg-03",
            EvalCategory::HardNegative,
            "栈遵循后进先出（LIFO）原则，常用于函数递归调用与表达式求值。",
            "队列遵循先进先出（FIFO）原则，常用于广度优先搜索与任务缓冲。",
            false,
            "栈 LIFO vs 队列 FIFO",
        ),
        pair(
            "neg-04",
            EvalCategory::HardNegative,
            "操作系统中进程与线程在资源分配和地址空间隔离上有什么区别？",
            "并发编程中协程与线程在用户态切换和内核调度开销上有什么区别？",
            false,
            "进程/线程 vs 协程/线程",
        ),
        pair(
            "neg-05",
            EvalCategory::HardNegative,
            "求定积分 $\\int_0^1 x^2 \\, dx$ 的数值结果。",
            "求不定积分 $\\int x^2 \\, dx$ 的全体原函数表达式。",
            false,
            "定积分 vs 不定积分",
        ),
        pair(
            "neg-06",
            EvalCategory::HardNegative,
            "解释深度学习中的 L1 正则化为何容易产生稀疏权重矩阵。",
            "解释深度学习中的 L2 正则化（权重衰减）为何能平滑抑制过大权重。",
            false,
            "L1 稀疏 vs L2 权重衰减",
        ),
        pair(
            "neg-07",
            EvalCategory::HardNegative,
            "HTTP 状态码 401 Unauthorized 与 403 Forbidden 的语义区别是什么？",
            "HTTP 状态码 502 Bad Gateway 与 504 Gateway Timeout 的语义区别是什么？",
            false,
            "HTTP 4xx 认证鉴权 vs 5xx 网关故障",
        ),
        pair(
            "neg-08",
            EvalCategory::HardNegative,
            "二叉搜索树（BST）进行中序遍历得到的节点序列有什么单调性质？",
            "完全二叉树使用一维数组顺序存储时，父节点与左右子节点下标有什么关系？",
            false,
            "BST 中序遍历 vs 完全二叉树数组存储",
        ),
        pair(
            "neg-09",
            EvalCategory::HardNegative,
            "MySQL InnoDB 的可重复读（Repeatable Read）隔离级别如何通过间隙锁防止幻读？",
            "MySQL InnoDB 的读已提交（Read Committed）隔离级别下每次查询为何都会重建 ReadView？",
            false,
            "RR 隔离级别 vs RC 隔离级别",
        ),
        pair(
            "neg-10",
            EvalCategory::HardNegative,
            "Transformer 编码器中的多头自注意力（Multi-Head Self-Attention）如何并行计算？",
            "Transformer 解码器中的掩码自注意力（Masked Self-Attention）为什么要施加下三角因果掩码？",
            false,
            "编码器自注意力 vs 解码器因果掩码",
        ),
        pair(
            "neg-11",
            EvalCategory::HardNegative,
            "机器学习中出现过拟合（高方差）时，模型在训练集和验证集上的误差呈现什么特征？",
            "机器学习中出现欠拟合（高偏差）时，模型在训练集和验证集上的误差呈现什么特征？",
            false,
            "过拟合高方差 vs 欠拟合高偏差",
        ),
        pair(
            "neg-12",
            EvalCategory::HardNegative,
            "关系型数据库中主键（Primary Key）的非空与唯一性约束起什么作用？",
            "关系型数据库中外键（Foreign Key）的参照完整性约束与级联删除起什么作用？",
            false,
            "主键约束 vs 外键参照完整性",
        ),
    ]
}

fn round4(v: f64) -> f64 {
    (v * 10000.0).round() / 10000.0
}

fn percentile_sorted(sorted: &[f64], p: f64) -> f64 {
    if sorted.is_empty() {
        return 0.0;
    }
    let idx = ((sorted.len() - 1) as f64 * p.clamp(0.0, 1.0)).round() as usize;
    sorted[idx.min(sorted.len() - 1)]
}

fn eval_threshold(scores: &[PairScore], threshold: f64) -> ThresholdMetrics {
    let mut tp = 0usize;
    let mut fp = 0usize;
    let mut tn = 0usize;
    let mut fn_count = 0usize;

    for s in scores {
        let predicted = s.similarity >= threshold;
        match (s.is_duplicate, predicted) {
            (true, true) => tp += 1,
            (false, true) => fp += 1,
            (false, false) => tn += 1,
            (true, false) => fn_count += 1,
        }
    }

    let precision = if tp + fp == 0 {
        0.0
    } else {
        tp as f64 / (tp + fp) as f64
    };
    let recall = if tp + fn_count == 0 {
        0.0
    } else {
        tp as f64 / (tp + fn_count) as f64
    };
    let f1 = if precision + recall <= 1e-12 {
        0.0
    } else {
        2.0 * precision * recall / (precision + recall)
    };
    let total = scores.len().max(1);
    let accuracy = (tp + tn) as f64 / total as f64;

    ThresholdMetrics {
        threshold: round4(threshold),
        tp,
        fp,
        tn,
        fn_count,
        precision: round4(precision),
        recall: round4(recall),
        f1: round4(f1),
        accuracy: round4(accuracy),
    }
}

/// Mann-Whitney U 精确 ROC-AUC（含平局半计）。
fn compute_roc_auc(scores: &[PairScore]) -> f64 {
    let pos: Vec<f64> = scores
        .iter()
        .filter(|s| s.is_duplicate)
        .map(|s| s.similarity)
        .collect();
    let neg: Vec<f64> = scores
        .iter()
        .filter(|s| !s.is_duplicate)
        .map(|s| s.similarity)
        .collect();
    if pos.is_empty() || neg.is_empty() {
        return 0.0;
    }

    let mut wins = 0.0_f64;
    for &p in &pos {
        for &n in &neg {
            if p > n + 1e-12 {
                wins += 1.0;
            } else if (p - n).abs() <= 1e-12 {
                wins += 0.5;
            }
        }
    }
    round4(wins / (pos.len() * neg.len()) as f64)
}

/// Precision-Recall 曲线平均精度（AP）。
fn compute_pr_auc(scores: &[PairScore]) -> f64 {
    let total_pos = scores.iter().filter(|s| s.is_duplicate).count();
    if total_pos == 0 {
        return 0.0;
    }
    let mut ranked: Vec<&PairScore> = scores.iter().collect();
    ranked.sort_by(|a, b| b.similarity.total_cmp(&a.similarity));

    let mut tp = 0usize;
    let mut ap_sum = 0.0_f64;
    for (idx, item) in ranked.iter().enumerate() {
        if item.is_duplicate {
            tp += 1;
            ap_sum += tp as f64 / (idx + 1) as f64;
        }
    }
    round4(ap_sum / total_pos as f64)
}

/// 在给定评测集上全面评测一个 [`EmbeddingProvider`]。
pub fn evaluate_provider(provider: &dyn EmbeddingProvider, pairs: &[EvalPair]) -> EvalReport {
    let mut all_texts: Vec<&str> = Vec::with_capacity(pairs.len() * 2);
    for p in pairs {
        all_texts.push(&p.text_a);
        all_texts.push(&p.text_b);
    }

    let started = Instant::now();
    let vectors = provider.embed_batch(&all_texts);
    let elapsed_ms = started.elapsed().as_secs_f64() * 1000.0;

    let mut scores = Vec::with_capacity(pairs.len());
    let mut cluster_items = Vec::with_capacity(pairs.len() * 2);
    let mut expected_positive_edges: HashSet<(i64, i64)> = HashSet::new();

    for (idx, p) in pairs.iter().enumerate() {
        let va = &vectors[idx * 2];
        let vb = &vectors[idx * 2 + 1];
        let sim = cosine_similarity(va, vb);
        scores.push(PairScore {
            id: p.id.clone(),
            category: p.category,
            is_duplicate: p.is_duplicate,
            similarity: round4(sim),
            note: p.note.clone(),
        });

        let id_a = (idx * 2 + 1) as i64;
        let id_b = (idx * 2 + 2) as i64;
        cluster_items.push(EmbeddingItem {
            id: id_a,
            content: p.text_a.clone(),
            vector: va.clone(),
        });
        cluster_items.push(EmbeddingItem {
            id: id_b,
            content: p.text_b.clone(),
            vector: vb.clone(),
        });
        if p.is_duplicate {
            expected_positive_edges.insert((id_a, id_b));
        }
    }

    let mut pos_sims: Vec<f64> = scores
        .iter()
        .filter(|s| s.is_duplicate)
        .map(|s| s.similarity)
        .collect();
    pos_sims.sort_by(f64::total_cmp);

    let mut neg_sims: Vec<f64> = scores
        .iter()
        .filter(|s| !s.is_duplicate)
        .map(|s| s.similarity)
        .collect();
    neg_sims.sort_by(f64::total_cmp);

    let pos_mean = if pos_sims.is_empty() {
        0.0
    } else {
        pos_sims.iter().sum::<f64>() / pos_sims.len() as f64
    };
    let hard_neg_mean = if neg_sims.is_empty() {
        0.0
    } else {
        neg_sims.iter().sum::<f64>() / neg_sims.len() as f64
    };

    let ui_default_metrics = eval_threshold(&scores, UI_DEFAULT_SEMANTIC_THRESHOLD);

    // 扫描 0.30..=0.95 找最优 F1 阈值（同分优先高精度）
    let mut best_metrics = eval_threshold(&scores, 0.50);
    for step in 30..=95 {
        let th = step as f64 / 100.0;
        let cand = eval_threshold(&scores, th);
        let is_better = cand.f1 > best_metrics.f1 + 1e-9
            || ((cand.f1 - best_metrics.f1).abs() <= 1e-9
                && cand.precision > best_metrics.precision + 1e-9);
        if is_better {
            best_metrics = cand;
        }
    }

    // 端到端贪心聚类 F1（以全量 96 题为池子测试 find_semantic_duplicates 跨题干扰）
    let cluster_res = find_semantic_duplicates(&cluster_items, best_metrics.threshold);
    let mut predicted_edges: HashSet<(i64, i64)> = HashSet::new();
    for g in &cluster_res.groups {
        let mut members = Vec::with_capacity(1 + g.duplicate_ids.len());
        members.push(g.keep_id);
        members.extend_from_slice(&g.duplicate_ids);
        members.sort_unstable();
        for i in 0..members.len() {
            for j in (i + 1)..members.len() {
                predicted_edges.insert((members[i], members[j]));
            }
        }
    }
    let cluster_tp = predicted_edges
        .intersection(&expected_positive_edges)
        .count();
    let cluster_precision = if predicted_edges.is_empty() {
        0.0
    } else {
        cluster_tp as f64 / predicted_edges.len() as f64
    };
    let cluster_recall = if expected_positive_edges.is_empty() {
        0.0
    } else {
        cluster_tp as f64 / expected_positive_edges.len() as f64
    };
    let cluster_f1_at_best = if cluster_precision + cluster_recall <= 1e-12 {
        0.0
    } else {
        round4(2.0 * cluster_precision * cluster_recall / (cluster_precision + cluster_recall))
    };

    // 分类别明细
    let mut category_metrics = Vec::new();
    for cat in EvalCategory::all() {
        let items: Vec<&PairScore> = scores.iter().filter(|s| s.category == cat).collect();
        if items.is_empty() {
            continue;
        }
        let is_dup_group = items[0].is_duplicate;
        let mean = items.iter().map(|s| s.similarity).sum::<f64>() / items.len() as f64;
        let min_s = items
            .iter()
            .map(|s| s.similarity)
            .fold(f64::INFINITY, f64::min);
        let max_s = items
            .iter()
            .map(|s| s.similarity)
            .fold(f64::NEG_INFINITY, f64::max);
        let pass_ui = items
            .iter()
            .filter(|s| {
                if is_dup_group {
                    s.similarity >= UI_DEFAULT_SEMANTIC_THRESHOLD
                } else {
                    s.similarity < UI_DEFAULT_SEMANTIC_THRESHOLD
                }
            })
            .count() as f64
            / items.len() as f64;
        let pass_best = items
            .iter()
            .filter(|s| {
                if is_dup_group {
                    s.similarity >= best_metrics.threshold
                } else {
                    s.similarity < best_metrics.threshold
                }
            })
            .count() as f64
            / items.len() as f64;

        category_metrics.push(CategoryMetrics {
            category: cat,
            count: items.len(),
            is_duplicate_group: is_dup_group,
            mean_sim: round4(mean),
            min_sim: round4(min_s),
            max_sim: round4(max_s),
            pass_rate_at_ui_default: round4(pass_ui),
            pass_rate_at_best: round4(pass_best),
        });
    }

    let mut worst_fn: Vec<PairScore> = scores.iter().filter(|s| s.is_duplicate).cloned().collect();
    worst_fn.sort_by(|a, b| a.similarity.total_cmp(&b.similarity));
    worst_fn.truncate(5);

    let mut worst_fp: Vec<PairScore> = scores.iter().filter(|s| !s.is_duplicate).cloned().collect();
    worst_fp.sort_by(|a, b| b.similarity.total_cmp(&a.similarity));
    worst_fp.truncate(5);

    let total_texts = all_texts.len().max(1) as f64;
    let throughput_qps = if elapsed_ms <= 1e-6 {
        0.0
    } else {
        (total_texts / (elapsed_ms / 1000.0) * 10.0).round() / 10.0
    };

    // 全库 96 题语义检索评估：对每个正样本对 (A, B) 互作查询，检验 B 在其余 95 题中的排名（Recall@1 / Recall@5 / MRR）
    let mut hit_at_1 = 0usize;
    let mut hit_at_5 = 0usize;
    let mut rr_sum = 0.0_f64;
    let mut retrieval_queries = 0usize;
    let mut normal_neg_sims: Vec<f64> = Vec::new();

    for (idx, p) in pairs.iter().enumerate() {
        let ia = idx * 2;
        let ib = idx * 2 + 1;
        // 收集 A 与非同对题目的普通负样本相似度
        for (other_idx, other_vec) in vectors.iter().enumerate() {
            if other_idx == ia || other_idx == ib {
                continue;
            }
            if other_idx % 2 == 0 {
                normal_neg_sims.push(cosine_similarity(&vectors[ia], other_vec));
            }
        }
        if !p.is_duplicate {
            continue;
        }
        for (query_idx, target_idx) in [(ia, ib), (ib, ia)] {
            retrieval_queries += 1;
            let target_sim = cosine_similarity(&vectors[query_idx], &vectors[target_idx]);
            let mut rank = 1usize;
            for (cand_idx, cand_vec) in vectors.iter().enumerate() {
                if cand_idx == query_idx || cand_idx == target_idx {
                    continue;
                }
                if cosine_similarity(&vectors[query_idx], cand_vec) > target_sim + 1e-12 {
                    rank += 1;
                }
            }
            if rank == 1 {
                hit_at_1 += 1;
            }
            if rank <= 5 {
                hit_at_5 += 1;
            }
            rr_sum += 1.0 / rank as f64;
        }
    }
    let retrieval_recall_at_1 = if retrieval_queries == 0 {
        0.0
    } else {
        round4(hit_at_1 as f64 / retrieval_queries as f64)
    };
    let retrieval_recall_at_5 = if retrieval_queries == 0 {
        0.0
    } else {
        round4(hit_at_5 as f64 / retrieval_queries as f64)
    };
    let retrieval_mrr = if retrieval_queries == 0 {
        0.0
    } else {
        round4(rr_sum / retrieval_queries as f64)
    };
    let normal_neg_mean = if normal_neg_sims.is_empty() {
        0.0
    } else {
        normal_neg_sims.iter().sum::<f64>() / normal_neg_sims.len() as f64
    };
    let normal_neg_roc_auc = if pos_sims.is_empty() || normal_neg_sims.is_empty() {
        0.0
    } else {
        let mut wins = 0.0_f64;
        for &ps in &pos_sims {
            for &ns in &normal_neg_sims {
                if ps > ns + 1e-12 {
                    wins += 1.0;
                } else if (ps - ns).abs() <= 1e-12 {
                    wins += 0.5;
                }
            }
        }
        round4(wins / (pos_sims.len() * normal_neg_sims.len()) as f64)
    };

    EvalReport {
        model_id: provider.model_id().to_string(),
        dimension: provider.dimension(),
        pair_count: pairs.len(),
        positive_count: pos_sims.len(),
        negative_count: neg_sims.len(),
        retrieval_recall_at_1,
        retrieval_recall_at_5,
        retrieval_mrr,
        normal_neg_mean: round4(normal_neg_mean),
        normal_neg_roc_auc,
        roc_auc: compute_roc_auc(&scores),
        pr_auc: compute_pr_auc(&scores),
        pos_mean: round4(pos_mean),
        pos_p10: round4(percentile_sorted(&pos_sims, 0.10)),
        pos_min: round4(pos_sims.first().copied().unwrap_or(0.0)),
        hard_neg_mean: round4(hard_neg_mean),
        hard_neg_p90: round4(percentile_sorted(&neg_sims, 0.90)),
        hard_neg_max: round4(neg_sims.last().copied().unwrap_or(0.0)),
        separation_gap: round4(pos_mean - hard_neg_mean),
        ui_default_metrics,
        best_threshold_metrics: best_metrics,
        cluster_f1_at_best,
        category_metrics,
        embed_corpus_ms: (elapsed_ms * 100.0).round() / 100.0,
        throughput_qps,
        blob_bytes_per_1000: provider.dimension() * 4 * 1000,
        worst_false_negatives: worst_fn,
        worst_false_positives: worst_fp,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::LocalNgramEmbedder;

    #[test]
    fn default_corpus_is_balanced_across_all_four_categories() {
        let corpus = default_eval_corpus();
        assert_eq!(corpus.len(), 48);
        for cat in EvalCategory::all() {
            let count = corpus.iter().filter(|p| p.category == cat).count();
            assert_eq!(count, 12, "category {cat:?} should have 12 pairs");
        }
    }

    #[test]
    fn baseline_ngram_eval_produces_valid_bounded_report() {
        let embedder = LocalNgramEmbedder::default();
        let report = evaluate_provider(&embedder, &default_eval_corpus());
        assert_eq!(report.model_id, crate::LOCAL_MODEL_ID);
        assert_eq!(report.dimension, crate::DEFAULT_EMBEDDING_DIM);
        assert_eq!(report.positive_count, 36);
        assert_eq!(report.negative_count, 12);
        assert!((0.0..=1.0).contains(&report.roc_auc));
        assert!((0.0..=1.0).contains(&report.pr_auc));
        assert_eq!(report.category_metrics.len(), 4);
    }
}
