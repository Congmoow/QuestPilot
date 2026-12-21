//! Step 3 嵌入式 Typst 纵向验证与 PDF 样张对比工具。
//!
//! 对比内容：
//! 1. 同一份 12 题真实含中文、行内/块级 LaTeX 公式、矩阵、分段函数、Markdown 表格的综合试卷；
//! 2. 分别导出 A4 标准卷（卷尾答案）、B4 横向双栏卷（带密封线）、A4 错题复盘纸（题下红字解析），
//!    以及 100 题压力测试卷；
//! 3. 对比自建纯 Rust `%PDF-1.4` 渲染器 vs 嵌入式 `typst 0.15 + typst-pdf 0.15` 在耗时、页数、
//!    PDF 体积、字体嵌入、文本可提取性与视觉质量上的真实表现。

use std::path::PathBuf;
use std::time::Instant;

use qp_domain::Question;
use qp_typeset::{
    TypesetAnswerMode, TypesetRequest, TypesetTemplate, render_pdf_bytes, render_typst_source,
};
use serde_json::json;

fn realistic_stem_questions() -> Vec<Question> {
    let base = vec![
        (
            "single",
            "求定积分 $\\int_0^1 x^2 \\, dx$ 的值：",
            Some(json!([
                { "id": "A", "text": "$\\frac{1}{3}$" },
                { "id": "B", "text": "$\\frac{1}{2}$" },
                { "id": "C", "text": "$\\frac{2}{3}$" },
                { "id": "D", "text": "$1$" }
            ])),
            "A",
            "由牛顿-莱布尼茨公式，原函数 $F(x) = \\frac{1}{3}x^3$，故 $\\int_0^1 x^2 \\, dx = F(1) - F(0) = \\frac{1}{3}$。",
        ),
        (
            "single",
            "Transformer 中缩放点积注意力公式为：\n$$\\text{Attention}(Q, K, V) = \\text{Softmax}\\left(\\frac{QK^T}{\\sqrt{d_k}}\\right)V$$\n除以 $\\sqrt{d_k}$ 的核心目的是什么？",
            Some(json!([
                { "id": "A", "text": "防止高维点积方差过大导致 Softmax 进入梯度饱和区" },
                { "id": "B", "text": "减少矩阵乘法浮点运算量" },
                { "id": "C", "text": "消除位置编码的周期性" },
                { "id": "D", "text": "确保注意力权重矩阵对称" }
            ])),
            "A",
            "若 $q_i, k_i$ 独立同分布且均值为 $0$、方差为 $1$，则 $q \\cdot k$ 的方差为 $d_k$，除以 $\\sqrt{d_k}$ 可将方差拉回 $1$。",
        ),
        (
            "fill",
            "一元二次方程 $ax^2 + bx + c = 0$ ($a \\ne 0$) 的求根公式为 $x = \\frac{-b \\pm \\sqrt{b^2 - 4ac}}{2a}$，当判别式 $\\Delta > 0$ 时有 ___ 个不相等实根。",
            None,
            "2（两个）",
            "判别式 $\\Delta = b^2 - 4ac > 0$ 时平方根为正实数，对应两个互异实根。",
        ),
        (
            "short",
            "求重要极限 $\\lim_{x \\to 0} \\frac{\\sin x}{x}$ 的值，并计算矩阵 $A = \\begin{pmatrix} 1 & 2 \\\\ 3 & 4 \\end{pmatrix}$ 的行列式 $\\det(A)$。",
            None,
            "$\\lim_{x \\to 0} \\frac{\\sin x}{x} = 1$，$\\det(A) = 1 \\times 4 - 2 \\times 3 = -2$。",
            "第一问可用夹逼准则或洛必达法则；二阶行列式按主副对角线乘积之差展开。",
        ),
        (
            "short",
            "根据下表对比常见排序算法的复杂度与稳定性，并利用主定理推导归并排序递推式 $T(n) = 2T(n/2) + O(n)$ 的解：\n| 算法 | 平均复杂度 | 最坏复杂度 | 额外空间 | 稳定性 |\n| --- | --- | --- | --- | --- |\n| **快速排序** | $O(n \\log n)$ | $O(n^2)$ | $O(\\log n)$ | 不稳定 |\n| **归并排序** | $O(n \\log n)$ | $O(n \\log n)$ | $O(n)$ | 稳定 |\n| **堆排序** | $O(n \\log n)$ | $O(n \\log n)$ | $O(1)$ | 不稳定 |",
            None,
            "主定理参数 $a=2, b=2, f(n)=O(n)$，临界幂次 $n^{\\log_2 2} = n$，满足情形 2，因此 $T(n) = \\Theta(n \\log n)$。",
            "合并阶段相等元素优先取左半段即可保持稳定，适合需要稳定排序的外排与链表排序。",
        ),
        (
            "single",
            "已知多分类交叉熵损失函数 $L = -\\sum_{i=1}^{C} y_i \\log \\hat{y}_i$，当预测分布与真实 one-hot 标签完全一致时，$L$ 等于？",
            Some(json!([
                { "id": "A", "text": "$0$" },
                { "id": "B", "text": "$1$" },
                { "id": "C", "text": "$\\ln C$" },
                { "id": "D", "text": "$+\\infty$" }
            ])),
            "A",
            "正确类别 $\\hat{y}_k = 1$ 时 $-\\log 1 = 0$，其余类别 $y_i = 0$。",
        ),
        (
            "multiple",
            "关于操作系统死锁与虚拟内存，以下表述正确的有：",
            Some(json!([
                { "id": "A", "text": "死锁四个必要条件为互斥、占有并等待、不可剥夺、循环等待" },
                { "id": "B", "text": "银行家算法用于死锁避免（安全序列检测）" },
                { "id": "C", "text": "访问页表中有效位为 `0` 的页面会触发缺页中断" },
                { "id": "D", "text": "增大物理帧数量在 FIFO 置换策略下绝不会导致缺页率上升" }
            ])),
            "ABC",
            "FIFO 存在 Belady 异常，增加帧数反而可能使缺页次数上升，故 D 错误。",
        ),
        (
            "boolean",
            "若随机变量 $X \\sim N(\\mu, \\sigma^2)$，则标准化变量 $Z = \\frac{X - \\mu}{\\sigma}$ 服从标准正态分布 $N(0, 1)$。",
            None,
            "正确",
            "线性变换保持正态分布族，且 $E[Z]=0, \\text{Var}(Z)=1$。",
        ),
        (
            "short",
            "写出分段函数 $f(x) = \\begin{cases} x^2 & x \\ge 0 \\\\ -x & x < 0 \\end{cases}$ 在 $x=0$ 处的左导数与右导数，并判断是否可导。",
            None,
            "左导数 $f'_-(0) = -1$，右导数 $f'_+(0) = 0$，因左右导数不等故在 $x=0$ 处不可导。",
            "连续不一定可导，需分别考察 $h \\to 0^-$ 与 $h \\to 0^+$ 的差商极限。",
        ),
        (
            "single",
            "利用柯西-施瓦茨不等式 $|\\langle u, v \\rangle| \\le \\|u\\| \\|v\\|$，两个非零向量的余弦相似度取值范围必为：",
            Some(json!([
                { "id": "A", "text": "$[-1, 1]$" },
                { "id": "B", "text": "$[0, 1]$" },
                { "id": "C", "text": "$(-\\infty, +\\infty)$" },
                { "id": "D", "text": "$[0, +\\infty)$" }
            ])),
            "A",
            "将不等式两边同除 $\\|u\\| \\|v\\| > 0$ 即得 $-1 \\le \\frac{\\langle u, v \\rangle}{\\|u\\| \\|v\\|} \\le 1$。",
        ),
        (
            "fill",
            "在计算机网络中，TCP 建立连接采用 ___ 次握手，断开连接采用 ___ 次挥手；单价 $100 元的教材不涉及公式误解析。",
            None,
            "三；四",
            "同步检验货币符号 `$100` 不被误识别为行内 LaTeX 公式。",
        ),
        (
            "short",
            "写出自然指数函数 $e^x$ 在 $x=0$ 处的麦克劳林展开式 $\\sum_{n=0}^{\\infty} \\frac{x^n}{n!}$，并说明其在所有 $x \\in \\mathbb{R}$ 上收敛的理由。",
            None,
            "$e^x = 1 + x + \\frac{x^2}{2!} + \\frac{x^3}{3!} + \\cdots = \\sum_{n=0}^{\\infty} \\frac{x^n}{n!}$，由比值判别法收敛半径 $R = +\\infty$。",
            "对任意固定 $x$，相邻项比值 $\\lim_{n \\to \\infty} \\left|\\frac{x}{n+1}\\right| = 0 < 1$。",
        ),
    ];

    base.into_iter()
        .enumerate()
        .map(
            |(idx, (kind, content, options, answer, analysis))| Question {
                id: (idx + 1) as i64,
                bank_id: 1,
                r#type: kind.into(),
                content: content.into(),
                options,
                answer: answer.into(),
                analysis: Some(analysis.into()),
                created_at: "2026-12-13 00:00:00".into(),
                updated_at: "2026-12-13 00:00:00".into(),
            },
        )
        .collect()
}

fn inspect_pdf_with_oxide(path: &std::path::Path) -> (usize, usize, String) {
    match pdf_oxide::PdfDocument::open(path) {
        Ok(doc) => {
            let pages = doc.page_count().unwrap_or(0);
            let mut total_chars = 0usize;
            let mut sample = String::new();
            for p in 0..pages {
                if let Ok(t) = doc.extract_text(p) {
                    total_chars += t.chars().count();
                    if sample.is_empty() {
                        sample = t.chars().take(120).collect::<String>().replace('\n', " ");
                    }
                }
            }
            (pages, total_chars, sample)
        }
        Err(e) => (0, 0, format!("pdf_oxide err: {e}")),
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let out_dir = args
        .windows(2)
        .find(|w| w[0] == "--out-dir")
        .map(|w| PathBuf::from(&w[1]))
        .unwrap_or_else(|| std::env::temp_dir().join("questpilot-step3-samples"));
    std::fs::create_dir_all(&out_dir).expect("create out dir");

    let questions_12 = realistic_stem_questions();
    let mut questions_100 = Vec::with_capacity(100);
    for i in 0..100 {
        let mut q = questions_12[i % questions_12.len()].clone();
        q.id = (i + 1) as i64;
        questions_100.push(q);
    }

    let cases = vec![
        (
            "a4_standard_12q",
            TypesetRequest {
                title: "2026 高等数学与计算机科学综合模拟卷（A4）".into(),
                subtitle: Some("闭卷 120 分钟 · 满分 100 分 · 含公式、矩阵与表格".into()),
                template: TypesetTemplate::A4Standard,
                answer_mode: TypesetAnswerMode::WithAnswers,
                show_sealing_line: true,
                questions: questions_12.clone(),
                media_dir: None,
            },
        ),
        (
            "b4_twocol_12q",
            TypesetRequest {
                title: "2026 期末正式考试卷（B4 横向双栏）".into(),
                subtitle: Some("请将答案填写在答题卡对应区域".into()),
                template: TypesetTemplate::B4TwoColumn,
                answer_mode: TypesetAnswerMode::QuestionsOnly,
                show_sealing_line: true,
                questions: questions_12.clone(),
                media_dir: None,
            },
        ),
        (
            "wrongbook_12q",
            TypesetRequest {
                title: "高频错题巩固复盘专练（红字解析版）".into(),
                subtitle: Some("FSRS 待复习薄弱知识点专项".into()),
                template: TypesetTemplate::WrongBookSheet,
                answer_mode: TypesetAnswerMode::InlineRedAnalysis,
                show_sealing_line: false,
                questions: questions_12,
                media_dir: None,
            },
        ),
        (
            "stress_100q_a4",
            TypesetRequest {
                title: "百题全真模拟压力测试卷（100 题）".into(),
                subtitle: Some("性能与分页基准".into()),
                template: TypesetTemplate::A4Standard,
                answer_mode: TypesetAnswerMode::WithAnswers,
                show_sealing_line: true,
                questions: questions_100,
                media_dir: None,
            },
        ),
    ];

    println!("输出目录: {}", out_dir.display());
    println!("=========================================================================");

    for (slug, req) in &cases {
        // 1. Typst 源码保存
        let typ_src = render_typst_source(req);
        let typ_path = out_dir.join(format!("{slug}.typ"));
        std::fs::write(&typ_path, &typ_src).expect("write typ");

        // 2. Legacy 纯 Rust %PDF-1.4
        let t0 = Instant::now();
        let legacy_bytes = render_pdf_bytes(req);
        let legacy_ms = (t0.elapsed().as_secs_f64() * 1000.0 * 100.0).round() / 100.0;
        let legacy_path = out_dir.join(format!("{slug}_legacy.pdf"));
        std::fs::write(&legacy_path, &legacy_bytes).expect("write legacy pdf");
        let (legacy_pages, legacy_chars, _) = inspect_pdf_with_oxide(&legacy_path);

        println!(
            "[{slug}] Legacy %PDF-1.4: {:.1} KB | {} 页 | 耗时 {:.2} ms | pdf_oxide 提取字符 {}",
            legacy_bytes.len() as f64 / 1024.0,
            legacy_pages,
            legacy_ms,
            legacy_chars
        );

        // 3. Embedded Typst 0.15
        #[cfg(feature = "embedded-typst")]
        {
            match qp_typeset::typst_engine::render_typst_pdf(req) {
                Ok(rep) => {
                    let typst_path = out_dir.join(format!("{slug}_typst.pdf"));
                    std::fs::write(&typst_path, &rep.pdf_bytes).expect("write typst pdf");
                    let (t_pages, t_chars, t_sample) = inspect_pdf_with_oxide(&typst_path);
                    println!(
                        "[{slug}] Embedded Typst : {:.1} KB | {} 页 (oxide={}) | 字体扫描 {:.1} ms ({} faces) | 编译 {:.1} ms + 导出 {:.1} ms | 警告 {} | 提取字符 {}",
                        rep.pdf_bytes.len() as f64 / 1024.0,
                        rep.page_count,
                        t_pages,
                        rep.font_init_ms,
                        rep.loaded_font_faces,
                        rep.compile_ms,
                        rep.pdf_export_ms,
                        rep.warnings.len(),
                        t_chars,
                    );
                    if !rep.warnings.is_empty() {
                        println!("    警告: {:?}", rep.warnings);
                    }
                    println!("    首段文本预览: {t_sample}");
                }
                Err(err) => {
                    eprintln!("[{slug}] Embedded Typst 编译失败: {err}");
                    std::process::exit(1);
                }
            }
        }
    }
}
