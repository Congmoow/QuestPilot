use std::collections::{HashMap, HashSet};

use qp_domain::{AppError, Question};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::services::AppServices;

const MAX_BANKS_IN_CONTEXT: usize = 30;
const MAX_RECENT_PRACTICE_SESSIONS: usize = 12;
const MAX_KNOWLEDGE_MASTERY_ITEMS: usize = 25;
const MAX_DUE_REVIEW_ITEMS: usize = 15;
const MAX_WRONG_BOOK_SAMPLES: usize = 15;
const MAX_MATCHED_QUESTIONS: usize = 15;
const MAX_STEM_CHARS: usize = 400;
const MAX_ANALYSIS_CHARS: usize = 320;
const MAX_OPTION_CHARS: usize = 120;

fn default_true() -> bool {
    true
}

/// AI 问答的本地学习上下文注入选项。
#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct AiChatContextOptions {
    /// 是否自动注入题库概况、做题情况与错题信息（默认开启）。
    #[serde(default = "default_true")]
    pub enabled: bool,
    /// 可选：仅聚焦指定题库 ID（None 表示全系统范围）。
    #[serde(default)]
    #[specta(optional)]
    pub bank_id: Option<i64>,
    /// 是否根据最新提问执行本地语义/全文检索，注入最相关的系统原题（默认开启）。
    #[serde(default = "default_true")]
    pub include_matched_questions: bool,
    /// 是否已向模型启用只读本地题库 Tool Calling（启用时系统提示词保持跨轮稳定，由模型按需调工具查题）。
    #[serde(default)]
    #[specta(optional)]
    pub tools_enabled: Option<bool>,
}

impl Default for AiChatContextOptions {
    fn default() -> Self {
        Self {
            enabled: true,
            bank_id: None,
            include_matched_questions: true,
            tools_enabled: None,
        }
    }
}

/// 返回给前端展示的轻量上下文摘要，便于用户直观知晓 AI 本次参考了哪些本地数据。
#[derive(Debug, Clone, Default, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct AiStudyContextSummary {
    pub enabled: bool,
    pub bank_count: u32,
    pub total_questions: u32,
    pub wrong_count: u32,
    pub due_review_count: u32,
    pub matched_question_count: u32,
    pub focused_bank_name: Option<String>,
}

/// 组装完成的 AI 系统提示词注入片段与元数据摘要。
#[derive(Debug, Clone, Default)]
pub struct BuiltAiStudyContext {
    pub prompt_block: String,
    pub summary: AiStudyContextSummary,
}

impl AppServices {
    /// 读取本机题库、做题记录、错题本、FSRS 复习队列、BKT 掌握度与语义检索原题，
    /// 组装供 AI 问答系统提示词使用的紧凑学习档案。
    pub async fn build_ai_study_context(
        &self,
        latest_user_query: Option<&str>,
        options: &AiChatContextOptions,
    ) -> Result<BuiltAiStudyContext, AppError> {
        if !options.enabled {
            return Ok(BuiltAiStudyContext::default());
        }

        let tools_active = options.tools_enabled.unwrap_or(false);
        let banks = self.list_banks().await?;
        let bank_name_map: HashMap<i64, String> =
            banks.iter().map(|b| (b.id, b.name.clone())).collect();

        // 若调用方显式传入 bank_id 则优先聚焦；
        // 工具模式下保持全部题库 ID 与概况跨轮稳定，由模型按需传入 bankId 调工具检索；
        // 非工具模式下仅在自然语言提问中唯一提及某个非泛化题库名时自动识别聚焦。
        let explicit_bank = options
            .bank_id
            .and_then(|id| banks.iter().find(|b| b.id == id));
        let inferred_bank = if explicit_bank.is_none() && !tools_active {
            latest_user_query
                .map(str::trim)
                .filter(|q| !q.is_empty())
                .and_then(|q| {
                    let q_lower = q.to_lowercase();
                    let matches: Vec<_> = banks
                        .iter()
                        .filter(|b| matches_bank_in_query(&q_lower, &b.name))
                        .collect();
                    // 仅在唯一命中一个题库时自动聚焦；若用户同时提到多个题库做对比则保留全局视角
                    if matches.len() == 1 {
                        Some(matches[0])
                    } else {
                        None
                    }
                })
        } else {
            None
        };
        let focused_bank = explicit_bank.or(inferred_bank);
        let effective_bank_id = focused_bank.map(|b| b.id);
        let focused_bank_name = focused_bank.map(|b| b.name.clone());

        let practice_stats = self.get_all_practice_stats().await.unwrap_or_default();
        let wrong_counts = self.get_wrong_book_counts().await.unwrap_or_default();
        let analysis_counts = self.get_bank_analysis_counts().await.unwrap_or_default();
        let heatmap_30d = self
            .get_activity_heatmap(Some(30))
            .await
            .unwrap_or_default();
        let forecast_14d = self
            .get_review_forecast(effective_bank_id, Some(14))
            .await
            .unwrap_or_default();
        let due_reviews = self
            .get_due_review_queue(effective_bank_id, Some(MAX_DUE_REVIEW_ITEMS as u32))
            .await
            .unwrap_or_default();
        let (wrong_items, total_wrong_scoped) = self
            .get_wrong_book_items(effective_bank_id, 0, MAX_WRONG_BOOK_SAMPLES as u32)
            .await
            .unwrap_or_default();
        let mut mastery_items = self
            .get_knowledge_mastery(effective_bank_id)
            .await
            .unwrap_or_default();
        mastery_items.sort_by(|a, b| a.p_mastered.total_cmp(&b.p_mastered));

        let stats_by_bank: HashMap<i64, _> =
            practice_stats.iter().map(|s| (s.bank_id, s)).collect();
        let wrong_by_bank: HashMap<i64, i64> =
            wrong_counts.iter().map(|w| (w.bank_id, w.count)).collect();
        let analysis_by_bank: HashMap<i64, i64> = analysis_counts.into_iter().collect();

        // 统计范围聚合指标
        let scoped_banks: Vec<_> = match effective_bank_id {
            Some(bid) => banks.iter().filter(|b| b.id == bid).collect(),
            None => banks.iter().collect(),
        };
        let total_questions: i64 = scoped_banks.iter().map(|b| b.question_count).sum();
        let total_with_analysis: i64 = scoped_banks
            .iter()
            .map(|b| {
                analysis_by_bank
                    .get(&b.id)
                    .copied()
                    .unwrap_or(0)
                    .min(b.question_count)
            })
            .sum();
        let total_without_analysis = (total_questions - total_with_analysis).max(0);
        let scoped_practice_stats: Vec<_> = practice_stats
            .iter()
            .filter(|s| effective_bank_id.is_none_or(|bid| s.bank_id == bid))
            .collect();
        let total_practice_sessions: i64 =
            scoped_practice_stats.iter().map(|s| s.practice_count).sum();
        let weighted_acc_sum: i64 = scoped_practice_stats
            .iter()
            .map(|s| s.avg_accuracy * s.practice_count)
            .sum();
        let overall_avg_accuracy = if total_practice_sessions > 0 {
            Some((weighted_acc_sum as f64 / total_practice_sessions as f64).round() as i64)
        } else {
            None
        };
        let forecast_14d_due: i64 = forecast_14d.iter().map(|d| d.due_count).sum();

        // 近期 30 天热力图做题表现
        let active_days_30d = heatmap_30d.iter().filter(|d| d.attempt_count > 0).count();
        let attempts_30d: i64 = heatmap_30d.iter().map(|d| d.attempt_count).sum();
        let correct_30d: i64 = heatmap_30d.iter().map(|d| d.correct_count).sum();

        // 近期练习记录：聚焦单库查该库，全库则取最近有练习的前 3 个题库并按时间倒序汇总
        let mut recent_records = Vec::new();
        if let Some(bid) = effective_bank_id {
            if let Ok(records) = self
                .get_practice_records(bid, Some(MAX_RECENT_PRACTICE_SESSIONS as u32))
                .await
            {
                recent_records.extend(records);
            }
        } else {
            let mut practiced_sorted: Vec<_> = practice_stats
                .iter()
                .filter(|s| s.practice_count > 0)
                .collect();
            practiced_sorted.sort_by(|a, b| b.last_practice.cmp(&a.last_practice));
            for stat in practiced_sorted.into_iter().take(4) {
                if let Ok(records) = self.get_practice_records(stat.bank_id, Some(3)).await {
                    recent_records.extend(records);
                }
            }
        }
        recent_records.sort_by(|a, b| b.created_at.cmp(&a.created_at));
        recent_records.truncate(MAX_RECENT_PRACTICE_SESSIONS);

        // 仅在非工具模式且开启预检索时执行混合检索；工具模式下由模型按需调工具，避免跨轮覆盖失忆与低相关噪声
        let mut matched_questions: Vec<(Question, Option<f64>)> = Vec::new();
        let mut seen_question_ids: HashSet<i64> = HashSet::new();
        if !tools_active && options.include_matched_questions {
            if let Some(query) = latest_user_query.map(str::trim).filter(|q| !q.is_empty())
                && let Ok(hits) = self
                    .search_questions_hybrid(
                        effective_bank_id,
                        query.to_string(),
                        Some(MAX_MATCHED_QUESTIONS as u32),
                    )
                    .await
            {
                for hit in hits {
                    if seen_question_ids.insert(hit.question.id) {
                        matched_questions.push((hit.question, Some(hit.similarity)));
                    }
                }
            }

            // 仅当用户显式或唯一聚焦某个具体题库且命中偏少时补充少量代表题，全库闲聊不再强塞无关样本
            if let Some(bid) = effective_bank_id
                && matched_questions.len() < 3
                && let Ok((samples, _)) = self
                    .get_questions_paginated(bid, 0, MAX_MATCHED_QUESTIONS as u32, None)
                    .await
            {
                for q in samples {
                    if matched_questions.len() >= MAX_MATCHED_QUESTIONS {
                        break;
                    }
                    if seen_question_ids.insert(q.id) {
                        matched_questions.push((q, None));
                    }
                }
            }
        }

        // 组装紧凑结构化 Markdown 上下文块
        let mut lines: Vec<String> = Vec::new();
        lines.push("【QuestPilot 本地题库与学情上下文（系统自动注入，只读参考）】".to_string());
        if let Some(ref bank_name) = focused_bank_name {
            lines.push(format!("当前对话聚焦范围：题库「{bank_name}」"));
        } else {
            lines.push("当前对话聚焦范围：全部题库".to_string());
        }

        // 1. 整体做题与题库概况
        lines.push(String::new());
        lines.push("### 1. 题库与整体做题情况".to_string());
        let acc_display = overall_avg_accuracy
            .map(|v| format!("{v}%"))
            .unwrap_or_else(|| "暂无练习".to_string());
        let recent_30d_text = if attempts_30d > 0 {
            let acc_30d = ((correct_30d as f64 / attempts_30d as f64) * 100.0).round() as i64;
            format!(
                "近30天活跃 {active_days_30d} 天，累计作答 {attempts_30d} 题（正确率 {acc_30d}%）"
            )
        } else {
            "近30天暂无刷题记录".to_string()
        };
        lines.push(format!(
            "- 总览：共 {} 个题库、{} 道题（有解析 {} / 无解析 {}）｜累计练习 {} 次｜加权平均正确率 {}｜待复错题 {} 道｜当前到期 FSRS 复习 {} 道（未来14天预计 {} 道）｜{}",
            scoped_banks.len(),
            total_questions,
            total_with_analysis,
            total_without_analysis,
            total_practice_sessions,
            acc_display,
            total_wrong_scoped,
            due_reviews.len(),
            forecast_14d_due,
            recent_30d_text
        ));

        if scoped_banks.is_empty() {
            lines.push("- 系统当前尚未创建题库。".to_string());
        } else {
            for bank in scoped_banks.iter().take(MAX_BANKS_IN_CONTEXT) {
                let wrong = wrong_by_bank.get(&bank.id).copied().unwrap_or(0);
                let with_ana = analysis_by_bank
                    .get(&bank.id)
                    .copied()
                    .unwrap_or(0)
                    .min(bank.question_count);
                let without_ana = (bank.question_count - with_ana).max(0);
                let stat = stats_by_bank.get(&bank.id).copied();
                let practice_part = match stat {
                    Some(s) if s.practice_count > 0 => format!(
                        "练习 {} 次｜均分 {}%｜最近 {}",
                        s.practice_count,
                        s.avg_accuracy,
                        s.last_practice.as_deref().unwrap_or("未知")
                    ),
                    _ => "暂未练习".to_string(),
                };
                let desc_part = bank
                    .description
                    .as_deref()
                    .map(str::trim)
                    .filter(|d| !d.is_empty())
                    .map(|d| format!("（{}）", truncate_chars(d, 40)))
                    .unwrap_or_default();
                lines.push(format!(
                    "- [题库#{}] {}{}：{} 题（有解析 {} / 无解析 {}）｜待复错题 {}｜{}",
                    bank.id,
                    bank.name,
                    desc_part,
                    bank.question_count,
                    with_ana,
                    without_ana,
                    wrong,
                    practice_part
                ));
            }
            if scoped_banks.len() > MAX_BANKS_IN_CONTEXT {
                lines.push(format!(
                    "- …其余 {} 个题库已省略",
                    scoped_banks.len() - MAX_BANKS_IN_CONTEXT
                ));
            }
        }

        // 2. 近期练习记录
        if !recent_records.is_empty() {
            lines.push(String::new());
            lines.push("### 2. 近期练习记录（最新优先）".to_string());
            for rec in &recent_records {
                let bname = bank_name_map
                    .get(&rec.bank_id)
                    .map(String::as_str)
                    .unwrap_or("未知题库");
                lines.push(format!(
                    "- {}｜「{}」：答对 {}/{} 题，正确率 {}%（错 {} 题）",
                    rec.created_at, bname, rec.correct, rec.total, rec.accuracy, rec.wrong
                ));
            }
        }

        // 3. BKT 知识点掌握度
        if !mastery_items.is_empty() {
            lines.push(String::new());
            lines.push("### 3. 知识点掌握度（BKT 模型，按薄弱程度升序）".to_string());
            for kp in mastery_items.iter().take(MAX_KNOWLEDGE_MASTERY_ITEMS) {
                let pct = (kp.p_mastered * 100.0).round() as i64;
                let bname = bank_name_map
                    .get(&kp.bank_id)
                    .map(String::as_str)
                    .unwrap_or("未知题库");
                lines.push(format!(
                    "- 「{}」{}：掌握度 {}%（证据 {} 次，关联 {} 题）",
                    bname, kp.name, pct, kp.evidence_count, kp.question_count
                ));
            }
        }

        // 4. FSRS-5 到期待复习题目
        if !due_reviews.is_empty() {
            lines.push(String::new());
            lines.push("### 4. FSRS-5 当前到期待复习题目".to_string());
            for item in &due_reviews {
                let bname = bank_name_map
                    .get(&item.question.bank_id)
                    .map(String::as_str)
                    .unwrap_or("未知题库");
                let r_pct = (item.retrievability * 100.0).round() as i64;
                lines.push(format!(
                    "- [题目#{} · {} · {}] 记忆保持率约 {}%｜遗忘 {} 次｜题干：{}｜答案：{}",
                    item.question.id,
                    bname,
                    question_type_label(&item.question.r#type),
                    r_pct,
                    item.review_state.lapses,
                    compact_text(&item.question.content, MAX_STEM_CHARS),
                    compact_text(&item.question.answer, 80)
                ));
            }
        }

        // 5. 高频错题样本
        if !wrong_items.is_empty() {
            lines.push(String::new());
            lines.push("### 5. 错题本重点错题样本".to_string());
            for item in &wrong_items {
                let bname = bank_name_map
                    .get(&item.bank_id)
                    .map(String::as_str)
                    .unwrap_or("未知题库");
                let extra = format!(
                    "累计错 {} 次，连对 {} 次",
                    item.wrong_count, item.correct_count
                );
                lines.push(format_question_line(&item.question, bname, Some(&extra)));
            }
        }

        // 6. 与当前提问相关的题库原题（本地 RAG）
        if !matched_questions.is_empty() {
            lines.push(String::new());
            lines.push("### 6. 与当前提问相关的系统题库原题".to_string());
            let wrong_id_set: HashSet<i64> = wrong_items.iter().map(|w| w.question_id).collect();
            for (question, score) in &matched_questions {
                let bname = bank_name_map
                    .get(&question.bank_id)
                    .map(String::as_str)
                    .unwrap_or("未知题库");
                let mut tags = Vec::new();
                if let Some(sim) = score {
                    tags.push(format!("相关度 {}%", (sim * 100.0).round() as i64));
                } else {
                    tags.push("题库代表题".to_string());
                }
                if wrong_id_set.contains(&question.id) {
                    tags.push("在错题本中".to_string());
                }
                let tag_text = tags.join(" · ");
                lines.push(format_question_line(question, bname, Some(&tag_text)));
            }
        }

        lines.push(String::new());
        lines.push(
            "### QuestPilot 桌面端能力边界（内置事实）\n\
            - 你运行在 QuestPilot 桌面端内置 AI 问答页中，拥有本地题库与学情的只读检索能力，不能直接写入、修改或删除数据库中的题目。\n\
            - 若用户询问如何导入题目，请准确引导前往左侧「题目导入」页：支持 **AI 智能解析**（Word `.docx`/`.doc`、PDF 含扫描件自动抽图 OCR、Excel `.xlsx`/`.xls`/`.ods`、截图 `Ctrl+V` / 图片上传、Markdown/文本逐题流式入库）、**JSON / TOML / CSV 批量导入**与**手动录入**；你也可以先把零散题目整理成清晰文本或标准 JSON/TOML 方便用户直接导入。"
                .to_string(),
        );

        lines.push(String::new());
        if tools_active {
            lines.push(
                "使用要求（工具调用模式）：\n\
                1. 你已配备 5 个本地只读题库工具：`get_bank_outline`（按题库高密度总览精简题干大纲，每页最多 300 题，大题库知识点划分/章节聚类/考点盘点首选，300 题以内一次全量取完）、`list_bank_questions`（分页查看完整原题、选项、答案与解析，每页最多 100 题，可设 `onlyWithoutAnalysis: true` 筛查无解析题目）、`get_question_by_id`（按题号批量精确查题，单次最多 100 题）、`search_questions`（题干/选项/答案/解析混合检索，最多 50 题）、`get_wrong_book_and_weakness`（查错题本与薄弱点，最多 50 条）。\n\
                2. 对大题库做知识点划分、章节梳理、高频考点归纳或全库盘点时，**优先调用 `get_bank_outline`（默认 `pageSize: 300` 即可一次覆盖 300 题，超过 300 题可同一步并行拉取后续页）**；需要逐题审阅完整选项/解析或批量补写解析时调用 `list_bank_questions`（可设 `pageSize: 50~100`）或 `get_question_by_id`。\n\
                3. 当用户询问具体题号（如 `#388`）、查找特定知识点原题（如「双边滤波」）或梳理题库内容时，请**主动调用对应工具获取真实原题后再作答**，切勿直接说「我看不到完整题库」。调用工具期间不必输出「我先翻几页」「继续往下翻」等过程性过渡语，待取数完成后一次性输出完整、结构化的回答。\n\
                4. 严禁编造工具未返回的题目编号或题干；多轮对话中，早期轮次你已查到并引用过的题目属于真实历史记录，若后续需要复核某道题，请直接调用 `get_question_by_id` 查证，切勿因为当前系统概况未展示该题就误以为自己之前编造了它。\n\
                5. 若用户只是普通问候或纯通用概念问答，直接回答即可，不必强行调用工具或生硬复述统计表。"
                    .to_string(),
            );
        } else {
            lines.push(
                "使用要求：\n\
                1. 当用户询问学情、复习计划、错题规律或题库内容时，请优先结合以上真实数据给出具体、可执行的回答，引用原题时请标明 [题目#ID] 或所属题库名。\n\
                2. 严禁编造上下文中不存在的题库名称、题目编号或练习数据；注意每轮系统仅注入与当轮提问相关的原题子集，早期轮次你引用过的题号来自上一轮真实检索结果，切勿因本轮未再列出而轻易自我否定。\n\
                3. 若用户本次提问与本地题库无关（如通用概念问答），正常直接解答即可，不必生硬复述统计数据。"
                    .to_string(),
            );
        }

        let summary = AiStudyContextSummary {
            enabled: true,
            bank_count: scoped_banks.len().min(u32::MAX as usize) as u32,
            total_questions: total_questions.clamp(0, u32::MAX as i64) as u32,
            wrong_count: total_wrong_scoped.clamp(0, u32::MAX as i64) as u32,
            due_review_count: due_reviews.len().min(u32::MAX as usize) as u32,
            matched_question_count: matched_questions.len().min(u32::MAX as usize) as u32,
            focused_bank_name,
        };

        Ok(BuiltAiStudyContext {
            prompt_block: lines.join("\n"),
            summary,
        })
    }
}

const GENERIC_BANK_STEMS: &[&str] = &[
    "测试", "默认", "练习", "模拟", "复习", "错题", "考试", "期末", "综合", "基础", "进阶", "高级",
    "示例", "样例", "新建", "临时", "题库",
];

fn matches_bank_in_query(query_lower: &str, bank_name: &str) -> bool {
    let trimmed = bank_name.trim();
    if trimmed.is_empty() {
        return false;
    }
    let full_lower = trimmed.to_lowercase();
    if query_lower.contains(&full_lower) {
        return true;
    }
    const SUFFIXES: &[&str] = &[
        "精选题库",
        "核心题库",
        "复习题库",
        "专项题库",
        "模拟题库",
        "练习题库",
        "错题库",
        "题库",
        "精选",
        "专项",
        "练习",
    ];
    for suffix in SUFFIXES {
        if let Some(stem) = trimmed.strip_suffix(suffix) {
            let stem = stem.trim();
            let stem_lower = stem.to_lowercase();
            if stem.chars().count() >= 2
                && !GENERIC_BANK_STEMS.contains(&stem_lower.as_str())
                && query_lower.contains(&stem_lower)
            {
                return true;
            }
        }
    }
    // 复合题库名按分隔符（如 `神经网络与深度学习_高华期末题`）切段，允许 4 字以上非泛化子段命中
    for seg in trimmed.split(['_', '-', '—', '·', '：', ':', '/', ' ']) {
        let seg = seg.trim();
        let seg_lower = seg.to_lowercase();
        if seg.chars().count() >= 4
            && !GENERIC_BANK_STEMS.contains(&seg_lower.as_str())
            && query_lower.contains(&seg_lower)
        {
            return true;
        }
    }
    false
}

fn question_type_label(raw: &str) -> &'static str {
    match raw {
        "single" => "单选",
        "multiple" => "多选",
        "boolean" | "judge" => "判断",
        "fill" => "填空",
        "short" | "essay" => "简答",
        _ => "题目",
    }
}

fn compact_text(input: &str, max_chars: usize) -> String {
    let cleaned = qp_domain::strip_media_tokens(input);
    let collapsed = cleaned.split_whitespace().collect::<Vec<_>>().join(" ");
    truncate_chars(&collapsed, max_chars)
}

fn truncate_chars(input: &str, max_chars: usize) -> String {
    if input.chars().count() <= max_chars {
        return input.to_string();
    }
    let prefix: String = input.chars().take(max_chars).collect();
    format!("{prefix}…")
}

fn format_options_brief(options: Option<&Value>) -> Option<String> {
    let arr = options?.as_array()?;
    if arr.is_empty() {
        return None;
    }
    let parts: Vec<String> = arr
        .iter()
        .take(6)
        .filter_map(|item| {
            let id = item.get("id").and_then(Value::as_str).unwrap_or_default();
            let text = item.get("text").and_then(Value::as_str).unwrap_or_default();
            if id.is_empty() && text.is_empty() {
                return None;
            }
            Some(format!("{id}. {}", compact_text(text, MAX_OPTION_CHARS)))
        })
        .collect();
    if parts.is_empty() {
        None
    } else {
        Some(parts.join(" | "))
    }
}

fn format_question_line(question: &Question, bank_name: &str, extra: Option<&str>) -> String {
    let mut header = format!(
        "- [题目#{} · {} · {}]",
        question.id,
        bank_name,
        question_type_label(&question.r#type)
    );
    if let Some(meta) = extra.filter(|s| !s.is_empty()) {
        header.push_str(&format!("（{meta}）"));
    }
    let mut parts = vec![format!(
        "{header} 题干：{}",
        compact_text(&question.content, MAX_STEM_CHARS)
    )];
    if let Some(opts) = format_options_brief(question.options.as_ref()) {
        parts.push(format!("选项：{opts}"));
    }
    if !question.answer.trim().is_empty() {
        parts.push(format!("答案：{}", compact_text(&question.answer, 90)));
    }
    if let Some(analysis) = question
        .analysis
        .as_deref()
        .map(str::trim)
        .filter(|a| !a.is_empty())
    {
        parts.push(format!(
            "解析：{}",
            compact_text(analysis, MAX_ANALYSIS_CHARS)
        ));
    }
    parts.join("｜")
}
