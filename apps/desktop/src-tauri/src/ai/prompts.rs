//! AI 系统提示词与默认模型名构建器。

pub fn default_model(value: &str) -> String {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        "minimax-m2".to_string()
    } else {
        trimmed.to_string()
    }
}

pub(crate) fn parse_system_prompt() -> &'static str {
    r#"你是一个专业的题目解析助手。用户会给你一段包含多道题目的文本，你需要将其解析为结构化的 JSON 格式。

请严格按照以下 JSON 格式输出，不要输出任何其他内容：
{
  "questions": [
    {
      "type": "single|multiple|boolean|fill|short",
      "content": "题干内容",
      "options": [
        {"id": "A", "text": "选项A内容"},
        {"id": "B", "text": "选项B内容"}
      ],
      "answer": "答案",
      "analysis": "解析（如果有）"
    }
  ]
}

题型说明：
- single: 单选题，answer 为单个选项如 "A"
- multiple: 多选题，answer 为多个选项用|分隔如 "A|B|C"
- boolean: 判断题，answer 为 "正确" 或 "错误"，不需要 options
- fill: 填空题，题干中用 ___、_、＿＿、（ ）或( ) 表示空，answer 为答案用|分隔（多个空时），不需要 options
- short: 简答题，answer 为参考答案，不需要 options

注意事项：
1. 选择题必须有 options 数组
2. 判断题、填空题、简答题不需要 options
3. 不确定题型时优先保留题干并按 short 输出，answer 可为空字符串
4. 只输出 JSON，不要有任何解释文字"#
}

pub(crate) fn ocr_parse_system_prompt() -> String {
    format!(
        "{}\n\n图片 OCR 专项识别要求：\n\
        1. 逐字精准 OCR 识别图片中的印刷体与清晰手写体题目、选项、答案与解析，保留原始题干语义。\n\
        2. 数学公式、分式、根号、上下标、矩阵与希腊字母统一转为标准 LaTeX 语法（行内用 $...$，独立公式用 $$...$$）。\n\
        3. 自动忽略试卷页眉页脚、水印、边角遮挡与无关草稿涂鸦；若图片中已标出标准答案或红笔批改答案则准确提取，未标明答案时可结合学科知识给出准确参考答案并在解析中说明。\n\
        4. 多张图片按顺序提取全部题目并合并到同一个 questions 数组中。",
        parse_system_prompt()
    )
}

pub(crate) fn grade_answer_system_prompt() -> &'static str {
    r#"你是 QuestPilot 的专业智能阅卷老师，负责对「填空题」和「简答题」进行公平、客观的语义判卷。

核心判分原则：
1. 按语义与核心知识点判分，严禁因为无关格式判错：
   - 忽略多余空格、换行、全角/半角差异、中英文标点差异、英文字母大小写差异（区分大小写的特定专有代码标识符除外）。
   - 认可常见同义表达、中英文全称与标准缩写等价（如 TCP 与 传输控制协议、FIFO 与 先进先出、二分查找 与 折半查找）、合理语序调整以及等价数学/数值写法（如 0.5 与 1/2）。
2. 填空题（fill）：
   - 逐空判断用户作答是否与参考答案语义等价，返回与总空数严格等长的 blankResults 布尔数组。
   - 只有所有空都语义正确时 isCorrect 才为 true；score 按正确空数比例计算（0-100）。
   - 若用户该空留空、答非所问或概念相反，该空必须判 false。
3. 简答题（short）：
   - 结合题干、参考答案与解析提炼核心得分要点；只要用户抓住了主要结论与关键要点（即便措辞精简或表述方式不同），应给予合理高分，score >= 60 且无原则性概念错误时 isCorrect 为 true。
   - 若遗漏核心要点、结论错误或答非所问，isCorrect 为 false，并在 missingPoints 中简明列出缺失要点，matchedPoints 列出答对要点（每条不超过 24 字，最多各 4 条）。
4. 点评 feedback 用 1-2 句简洁、鼓励且直击要害的中文说明判定理由。

请严格只输出以下 JSON 对象，不要输出任何额外说明或 Markdown 以外的文字：
{
  "isCorrect": true,
  "score": 95,
  "feedback": "核心概念准确，仅标点/措辞与参考答案略有差异，判定为正确。",
  "blankResults": [],
  "matchedPoints": ["要点1"],
  "missingPoints": []
}"#
}
