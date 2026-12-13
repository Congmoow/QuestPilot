//! Step 2 实测评测工具：在 48 对中文 / 公式 / 中英混合 / 高混淆负样本上对比
//! `LocalNgramEmbedder` 与可选 `fastembed-rs` 本地 ONNX 语义模型，并测量磁盘体积、
//! 冷加载耗时、进程内存增量与批量推理吞吐。
//!
//! 运行方式：
//! - 仅基线：`cargo run -p qp-embed --example eval_benchmark --release`
//! - 含本地 ONNX：`cargo run -p qp-embed --features local-onnx --example eval_benchmark --release -- --models bge-small-zh,paraphrase-ml-q,multilingual-e5-small`

use std::path::PathBuf;

use qp_embed::LocalNgramEmbedder;
use qp_embed::eval::{
    EvalCategory, EvalReport, UI_DEFAULT_SEMANTIC_THRESHOLD, default_eval_corpus, evaluate_provider,
};
use serde::Serialize;

#[derive(Debug, Serialize)]
struct BenchmarkEntry {
    label: String,
    cold_load_ms: f64,
    cache_mb: f64,
    rss_before_mb: f64,
    rss_after_mb: f64,
    rss_delta_mb: f64,
    est_800q_migration_ms: f64,
    report: EvalReport,
}

#[cfg(windows)]
fn current_rss_mb() -> f64 {
    use std::mem::size_of;
    use windows::Win32::System::ProcessStatus::{GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS};
    use windows::Win32::System::Threading::GetCurrentProcess;

    let mut counters = PROCESS_MEMORY_COUNTERS::default();
    let ok = unsafe {
        GetProcessMemoryInfo(
            GetCurrentProcess(),
            &mut counters,
            size_of::<PROCESS_MEMORY_COUNTERS>() as u32,
        )
    };
    if ok.is_ok() {
        (counters.WorkingSetSize as f64 / (1024.0 * 1024.0) * 100.0).round() / 100.0
    } else {
        0.0
    }
}

#[cfg(not(windows))]
fn current_rss_mb() -> f64 {
    0.0
}

fn print_entry(entry: &BenchmarkEntry) {
    let r = &entry.report;
    println!("==================================================================");
    println!("模型: {} ({})", entry.label, r.model_id);
    println!(
        "维度: {}d | 1000题BLOB: {:.2} MB | 模型磁盘体积: {:.2} MB | 冷加载: {:.1} ms",
        r.dimension,
        r.blob_bytes_per_1000 as f64 / (1024.0 * 1024.0),
        entry.cache_mb,
        entry.cold_load_ms,
    );
    println!(
        "进程常驻内存(RSS): {:.1} MB -> {:.1} MB (增量 {:+.1} MB) | 吞吐: {:.1} 题/s | 估算800题迁移: {:.1} ms",
        entry.rss_before_mb,
        entry.rss_after_mb,
        entry.rss_delta_mb,
        r.throughput_qps,
        entry.est_800q_migration_ms,
    );
    println!(
        "全库检索(96题底库): Recall@1 = {:.1}% | Recall@5 = {:.1}% | MRR = {:.4} | 普通负均 = {:.4} | 普通负ROC-AUC = {:.4}",
        r.retrieval_recall_at_1 * 100.0,
        r.retrieval_recall_at_5 * 100.0,
        r.retrieval_mrr,
        r.normal_neg_mean,
        r.normal_neg_roc_auc,
    );
    println!(
        "难负对抗(12对混淆): ROC-AUC = {:.4} | PR-AUC = {:.4} | 正-难负间隔 = {:+.4} (正均 {:.4}, 难负均 {:.4})",
        r.roc_auc, r.pr_auc, r.separation_gap, r.pos_mean, r.hard_neg_mean
    );
    println!(
        "UI默认阈值({:.2}): F1={:.4} (P={:.4}, R={:.4}, TP={}, FP={}, FN={})",
        UI_DEFAULT_SEMANTIC_THRESHOLD,
        r.ui_default_metrics.f1,
        r.ui_default_metrics.precision,
        r.ui_default_metrics.recall,
        r.ui_default_metrics.tp,
        r.ui_default_metrics.fp,
        r.ui_default_metrics.fn_count
    );
    println!(
        "最优阈值({:.2}):   F1={:.4} (P={:.4}, R={:.4}, TP={}, FP={}, FN={}) | 端到端聚类F1={:.4}",
        r.best_threshold_metrics.threshold,
        r.best_threshold_metrics.f1,
        r.best_threshold_metrics.precision,
        r.best_threshold_metrics.recall,
        r.best_threshold_metrics.tp,
        r.best_threshold_metrics.fp,
        r.best_threshold_metrics.fn_count,
        r.cluster_f1_at_best
    );
    println!("分类别明细:");
    for c in &r.category_metrics {
        let metric_name = if c.is_duplicate_group {
            "召回率"
        } else {
            "拒真率"
        };
        println!(
            "  - {:<14} | 均分 {:.4} [{:.4}, {:.4}] | @0.72 {} {:.1}% | @最优 {} {:.1}%",
            c.category.label(),
            c.mean_sim,
            c.min_sim,
            c.max_sim,
            metric_name,
            c.pass_rate_at_ui_default * 100.0,
            metric_name,
            c.pass_rate_at_best * 100.0,
        );
    }
    if !r.worst_false_negatives.is_empty() {
        println!("最低分正样本(Top 3 漏召风险):");
        for item in r.worst_false_negatives.iter().take(3) {
            println!(
                "  * [{}] sim={:.4} ({})",
                item.id, item.similarity, item.note
            );
        }
    }
    if !r.worst_false_positives.is_empty() {
        println!("最高分难负样本(Top 3 误判风险):");
        for item in r.worst_false_positives.iter().take(3) {
            println!(
                "  * [{}] sim={:.4} ({})",
                item.id, item.similarity, item.note
            );
        }
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let mut json_out: Option<PathBuf> = None;
    let mut cache_root: Option<PathBuf> = None;
    let mut requested_models: Vec<String> = Vec::new();

    let mut idx = 1;
    while idx < args.len() {
        match args[idx].as_str() {
            "--json" if idx + 1 < args.len() => {
                json_out = Some(PathBuf::from(&args[idx + 1]));
                idx += 2;
            }
            "--cache-dir" if idx + 1 < args.len() => {
                cache_root = Some(PathBuf::from(&args[idx + 1]));
                idx += 2;
            }
            "--models" if idx + 1 < args.len() => {
                requested_models = args[idx + 1]
                    .split(',')
                    .map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty())
                    .collect();
                idx += 2;
            }
            _ => idx += 1,
        }
    }

    let corpus = default_eval_corpus();
    println!(
        "QuestPilot Step 2 语义查重评测基准（{} 对样本：{} 类 × 12 对）",
        corpus.len(),
        EvalCategory::all().len()
    );

    let mut entries: Vec<BenchmarkEntry> = Vec::new();

    // 1. 始终运行 LocalNgramEmbedder 基线
    {
        let rss_before = current_rss_mb();
        let embedder = LocalNgramEmbedder::default();
        let report = evaluate_provider(&embedder, &corpus);
        let rss_after = current_rss_mb();
        let est_800 = if report.throughput_qps > 0.0 {
            (800.0 / report.throughput_qps * 1000.0 * 10.0).round() / 10.0
        } else {
            0.0
        };
        let entry = BenchmarkEntry {
            label: "LocalNgramEmbedder (Baseline)".into(),
            cold_load_ms: 0.0,
            cache_mb: 0.0,
            rss_before_mb: rss_before,
            rss_after_mb: rss_after,
            rss_delta_mb: ((rss_after - rss_before) * 100.0).round() / 100.0,
            est_800q_migration_ms: est_800,
            report,
        };
        print_entry(&entry);
        entries.push(entry);
    }

    // 2. 可选运行纯 Rust LocalBertEmbedder（从 --model-dir 或本地 HF_HOME 缓存目录加载）
    #[cfg(feature = "local-bert")]
    {
        use std::time::Instant;

        use qp_embed::local_bert::LocalBertEmbedder;

        let mut candidate_dirs: Vec<(String, String, PathBuf)> = Vec::new();
        if let Some(explicit) = cache_root
            .as_ref()
            .filter(|p| p.join("config.json").is_file())
        {
            candidate_dirs.push((
                "local-bert (custom)".into(),
                qp_embed::BGE_SMALL_ZH_MODEL_ID.into(),
                explicit.clone(),
            ));
        } else if let Ok(hf_home) = std::env::var("HF_HOME") {
            let specs = [
                (
                    "bge-small-zh",
                    qp_embed::BGE_SMALL_ZH_MODEL_ID,
                    "models--BAAI--bge-small-zh-v1.5",
                ),
                (
                    "bge-small-en",
                    "local-bert:BAAI/bge-small-en-v1.5",
                    "models--BAAI--bge-small-en-v1.5",
                ),
            ];
            for (slug, model_id, folder) in specs {
                if !requested_models.is_empty() && !requested_models.iter().any(|r| r == slug) {
                    continue;
                }
                let snap_root = PathBuf::from(&hf_home).join(folder).join("snapshots");
                if let Ok(entries) = std::fs::read_dir(&snap_root)
                    && let Some(dir) = entries
                        .flatten()
                        .map(|e| e.path())
                        .find(|p| p.join("model.safetensors").is_file())
                {
                    candidate_dirs.push((
                        format!("local-bert ({slug})"),
                        model_id.to_string(),
                        dir,
                    ));
                }
            }
        }

        for (label, model_id, dir) in candidate_dirs {
            let rss_before = current_rss_mb();
            eprintln!(
                "\n[local-bert] 正在从 {} 加载 {} ...",
                dir.display(),
                model_id
            );
            let t0 = Instant::now();
            match LocalBertEmbedder::from_dir(&dir, &model_id) {
                Ok(provider) => {
                    let load_ms = (t0.elapsed().as_secs_f64() * 1000.0 * 100.0).round() / 100.0;
                    let cache_bytes: u64 = std::fs::read_dir(&dir)
                        .into_iter()
                        .flatten()
                        .flatten()
                        .filter_map(|e| e.metadata().ok().map(|m| m.len()))
                        .sum();
                    let report = evaluate_provider(&provider, &corpus);
                    let rss_after = current_rss_mb();
                    let est_800 = if report.throughput_qps > 0.0 {
                        (800.0 / report.throughput_qps * 1000.0 * 10.0).round() / 10.0
                    } else {
                        0.0
                    };
                    let entry = BenchmarkEntry {
                        label,
                        cold_load_ms: load_ms,
                        cache_mb: (cache_bytes as f64 / (1024.0 * 1024.0) * 100.0).round() / 100.0,
                        rss_before_mb: rss_before,
                        rss_after_mb: rss_after,
                        rss_delta_mb: ((rss_after - rss_before) * 100.0).round() / 100.0,
                        est_800q_migration_ms: est_800,
                        report,
                    };
                    print_entry(&entry);
                    entries.push(entry);
                    drop(provider);
                }
                Err(err) => {
                    eprintln!("[local-bert] 加载 {} 失败: {err}", model_id);
                }
            }
        }
    }

    #[cfg(not(feature = "local-bert"))]
    let _ = (&cache_root, &requested_models);

    if let Some(out_path) = json_out {
        if let Some(parent) = out_path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let payload = serde_json::to_string_pretty(&entries).expect("serialize benchmark json");
        std::fs::write(&out_path, payload).expect("write benchmark json");
        println!("\n已保存评测 JSON 报告至: {}", out_path.display());
    }
}
