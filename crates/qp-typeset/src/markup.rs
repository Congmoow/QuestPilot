//! 题干与解析的 Markdown + LaTeX 数学公式到纯 Typst 源码转换器（零外部包依赖）。
//!
//! 特点：
//! - 完整区分行内公式 `$...$`（Typst 无首尾空格）与块级公式 `$$...$$`（Typst 带首尾空格）；
//! - 遵循 Pandoc/KaTeX 定界规范，避免将 `$100` 等货币金额误判为公式；
//! - 支持 `\frac`、`\sqrt`、`\int`、`\sum`、`\lim`、矩阵 `pmatrix`/`bmatrix`、`cases`、
//!   希腊字母、集合/逻辑符号、上下标分组与常见算子，全部映射为 Typst 原生标准库语法（离线可编译）；
//! - 支持行内加粗 `**...**`、行内代码 `` `...` `` 以及简单 Markdown 管道表格转 Typst `#table(...)`。

use std::collections::HashSet;
use std::fmt::Write as _;

use qp_domain::parse_media_token_at;

/// 转义纯文本片段中的 Typst 标记字符。
pub fn escape_typst_plain(input: &str) -> String {
    let mut out = String::with_capacity(input.len() + 8);
    for ch in input.chars() {
        match ch {
            '#' | '[' | ']' | '$' | '*' | '_' | '<' | '>' | '@' | '\\' | '`' | '~' | '/' => {
                out.push('\\');
                out.push(ch);
            }
            _ => out.push(ch),
        }
    }
    out
}

/// 将包含 Markdown 表格、行内加粗/代码与 LaTeX 数学公式的题干或解析转换为原生 Typst 源码。
pub fn render_rich_typst(input: &str) -> String {
    render_rich_typst_with_media(input, None)
}

/// 同 [`render_rich_typst`]，额外支持将预加载的 `![alt](qp-media://<sha256>.<ext>)` 渲染为沙箱 `#image("media/<file>")`。
pub fn render_rich_typst_with_media(
    input: &str,
    available_media: Option<&HashSet<String>>,
) -> String {
    let normalized = input.replace("\r\n", "\n").replace('\r', "\n");
    let lines: Vec<&str> = normalized.split('\n').collect();
    let mut out = String::with_capacity(input.len() + 32);
    let mut i = 0;

    while i < lines.len() {
        // 检测 Markdown 管道表格（至少表头 + 分隔行）
        if i + 1 < lines.len() && is_pipe_row(lines[i]) && is_table_separator(lines[i + 1]) {
            let headers = split_pipe_row(lines[i]);
            i += 2;
            let mut body_rows: Vec<Vec<String>> = Vec::new();
            while i < lines.len() && is_pipe_row(lines[i]) {
                body_rows.push(split_pipe_row(lines[i]));
                i += 1;
            }
            if !out.is_empty() && !out.ends_with('\n') {
                out.push('\n');
            }
            emit_typst_table(&mut out, &headers, &body_rows, available_media);
            if i < lines.len() {
                out.push('\n');
            }
            continue;
        }

        // 检测块级公式（单行或多行 $$ ... $$）
        let trimmed = lines[i].trim();
        if trimmed.starts_with("$$") {
            if trimmed.len() > 4 && trimmed.ends_with("$$") {
                let inner = &trimmed[2..trimmed.len() - 2];
                if !out.is_empty() && !out.ends_with('\n') {
                    out.push('\n');
                }
                let converted = latex_to_typst_math(inner);
                let _ = writeln!(out, "$ {converted} $");
                i += 1;
                continue;
            } else if trimmed == "$$" {
                let mut block = String::new();
                let mut j = i + 1;
                let mut closed = false;
                while j < lines.len() {
                    if lines[j].trim() == "$$" {
                        closed = true;
                        break;
                    }
                    if !block.is_empty() {
                        block.push('\n');
                    }
                    block.push_str(lines[j]);
                    j += 1;
                }
                if closed {
                    if !out.is_empty() && !out.ends_with('\n') {
                        out.push('\n');
                    }
                    let converted = latex_to_typst_math(&block);
                    let _ = writeln!(out, "$ {converted} $");
                    i = j + 1;
                    continue;
                }
            }
        }

        if i > 0 && !out.ends_with('\n') {
            out.push_str(" \\\n");
        }
        out.push_str(&render_inline_typst_with_media(lines[i], available_media));
        i += 1;
    }

    out.trim_end().to_string()
}

fn is_pipe_row(line: &str) -> bool {
    let t = line.trim();
    t.starts_with('|') && t.ends_with('|') && t.matches('|').count() >= 2
}

fn is_table_separator(line: &str) -> bool {
    if !is_pipe_row(line) {
        return false;
    }
    let cells = split_pipe_row(line);
    !cells.is_empty()
        && cells.iter().all(|c| {
            let s = c.trim();
            !s.is_empty() && s.chars().all(|ch| matches!(ch, '-' | ':' | ' ')) && s.contains('-')
        })
}

fn split_pipe_row(line: &str) -> Vec<String> {
    let t = line.trim();
    let inner = t
        .strip_prefix('|')
        .unwrap_or(t)
        .strip_suffix('|')
        .unwrap_or(t);
    inner.split('|').map(|s| s.trim().to_string()).collect()
}

fn emit_typst_table(
    out: &mut String,
    headers: &[String],
    rows: &[Vec<String>],
    available_media: Option<&HashSet<String>>,
) {
    let cols = headers.len().max(1);
    let _ = writeln!(
        out,
        "#v(0.3em)\n#table(\n  columns: {cols},\n  stroke: 0.5pt + luma(160),\n  inset: (x: 6pt, y: 4pt),\n  fill: (_, y) => if y == 0 {{ luma(242) }},"
    );
    out.push_str("  table.header(");
    for (idx, h) in headers.iter().enumerate() {
        if idx > 0 {
            out.push_str(", ");
        }
        let _ = write!(
            out,
            "[*{}*]",
            render_inline_typst_with_media(h, available_media)
        );
    }
    out.push_str("),\n");
    for row in rows {
        out.push_str("  ");
        for col_idx in 0..cols {
            let cell = row.get(col_idx).map(String::as_str).unwrap_or("");
            let _ = write!(
                out,
                "[{}], ",
                render_inline_typst_with_media(cell, available_media)
            );
        }
        out.push('\n');
    }
    out.push_str(")\n#v(0.3em)");
}

/// 渲染单行中的行内公式 (`$...$` / `$$...$$`)、行内代码 (`` `...` ``) 与粗体 (`**...**`)。
pub fn render_inline_typst(line: &str) -> String {
    render_inline_typst_with_media(line, None)
}

fn render_inline_typst_with_media(line: &str, available_media: Option<&HashSet<String>>) -> String {
    let char_indices: Vec<(usize, char)> = line.char_indices().collect();
    let chars: Vec<char> = char_indices.iter().map(|&(_, c)| c).collect();
    let n = chars.len();
    let mut out = String::with_capacity(line.len() + 16);
    let mut i = 0;

    while i < n {
        // 0. 题目本地图片 ![alt](qp-media://<sha256>.<ext>)
        if chars[i] == '!' {
            let byte_pos = char_indices[i].0;
            if let Some((alt, filename, end_byte)) = parse_media_token_at(line, byte_pos) {
                if available_media.is_some_and(|set| set.contains(filename)) {
                    let _ = write!(
                        out,
                        "\n#align(center)[#image(\"media/{filename}\", width: 72%)]\n"
                    );
                } else {
                    let label = if alt.trim().is_empty() {
                        "配图"
                    } else {
                        alt.trim()
                    };
                    let _ = write!(out, "\\[{}\\]", escape_typst_plain(label));
                }
                while i < n && char_indices[i].0 < end_byte {
                    i += 1;
                }
                continue;
            }
        }

        // 1. 行内块级公式 $$...$$
        if i + 1 < n
            && chars[i] == '$'
            && chars[i + 1] == '$'
            && let Some(end) = find_double_dollar(&chars, i + 2)
        {
            let inner: String = chars[i + 2..end].iter().collect();
            let math = latex_to_typst_math(&inner);
            let _ = write!(out, "$ {math} $");
            i = end + 2;
            continue;
        }

        // 2. 行内公式 $...$（遵循 Pandoc 规则：开 $ 后不可紧跟空白，闭 $ 前不可紧跟空白）
        if chars[i] == '$'
            && (i == 0 || chars[i - 1] != '\\')
            && i + 1 < n
            && !chars[i + 1].is_whitespace()
            && let Some(end) = find_inline_dollar(&chars, i + 1)
        {
            let inner: String = chars[i + 1..end].iter().collect();
            let math = latex_to_typst_math(&inner);
            if !math.is_empty() {
                let _ = write!(out, "${math}$");
                i = end + 1;
                continue;
            }
        }

        // 3. 行内代码 `...`
        if chars[i] == '`'
            && let Some(end) = find_char(&chars, i + 1, '`')
        {
            let code: String = chars[i + 1..end].iter().collect();
            let escaped = code.replace('`', "\\`");
            let _ = write!(out, "#raw({escaped:?})");
            i = end + 1;
            continue;
        }

        // 4. 粗体 **...**
        if i + 1 < n
            && chars[i] == '*'
            && chars[i + 1] == '*'
            && let Some(end) = find_double_star(&chars, i + 2)
        {
            let inner: String = chars[i + 2..end].iter().collect();
            let _ = write!(
                out,
                "#strong[{}]",
                render_inline_typst_with_media(&inner, available_media)
            );
            i = end + 2;
            continue;
        }

        // 5. 普通字符转义
        let ch = chars[i];
        match ch {
            '#' | '[' | ']' | '$' | '*' | '_' | '<' | '>' | '@' | '\\' | '`' | '~' | '/' => {
                out.push('\\');
                out.push(ch);
            }
            _ => out.push(ch),
        }
        i += 1;
    }

    out
}

fn find_double_dollar(chars: &[char], start: usize) -> Option<usize> {
    let mut i = start;
    while i + 1 < chars.len() {
        if chars[i] == '$' && chars[i + 1] == '$' && chars[i - 1] != '\\' {
            return Some(i);
        }
        i += 1;
    }
    None
}

fn find_inline_dollar(chars: &[char], start: usize) -> Option<usize> {
    let mut i = start;
    while i < chars.len() {
        if chars[i] == '$' && chars[i - 1] != '\\' {
            // 闭合 $ 前不可为空白，且其后不可紧跟数字（避免 `$50 和 $80` 被当成公式）
            let prev_ok = i > start && !chars[i - 1].is_whitespace();
            let next_is_digit = i + 1 < chars.len() && chars[i + 1].is_ascii_digit();
            if prev_ok && !next_is_digit {
                return Some(i);
            }
            return None;
        }
        i += 1;
    }
    None
}

fn find_char(chars: &[char], start: usize, target: char) -> Option<usize> {
    (start..chars.len()).find(|&i| chars[i] == target)
}

fn find_double_star(chars: &[char], start: usize) -> Option<usize> {
    let mut i = start;
    while i + 1 < chars.len() {
        if chars[i] == '*' && chars[i + 1] == '*' {
            return Some(i);
        }
        i += 1;
    }
    None
}

// ── LaTeX 数学表达式 -> 原生 Typst 数学表达式 ─────────────────────────────────

/// 将 LaTeX 数学表达式（不含外围 `$`）转换为合法的 Typst 原生数学代码。
pub fn latex_to_typst_math(latex: &str) -> String {
    let mut parser = MathConverter::new(latex.trim());
    let result = parser.convert_until(None);
    // 清理多余空白，同时避免首尾空格触发 Typst 行内公式变块级公式
    collapse_spaces(&result)
}

fn collapse_spaces(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut prev_space = true;
    for ch in s.chars() {
        if ch.is_whitespace() {
            if !prev_space {
                out.push(' ');
                prev_space = true;
            }
        } else {
            out.push(ch);
            prev_space = false;
        }
    }
    out.trim().to_string()
}

struct MathConverter {
    chars: Vec<char>,
    pos: usize,
}

impl MathConverter {
    fn new(input: &str) -> Self {
        Self {
            chars: input.chars().collect(),
            pos: 0,
        }
    }

    fn peek(&self) -> Option<char> {
        self.chars.get(self.pos).copied()
    }

    fn next(&mut self) -> Option<char> {
        let ch = self.peek()?;
        self.pos += 1;
        Some(ch)
    }

    fn skip_ws(&mut self) {
        while let Some(ch) = self.peek() {
            if ch.is_whitespace() {
                self.pos += 1;
            } else {
                break;
            }
        }
    }

    fn read_braced(&mut self) -> String {
        self.skip_ws();
        if self.peek() == Some('{') {
            self.pos += 1;
            let content = self.convert_until(Some('}'));
            if self.peek() == Some('}') {
                self.pos += 1;
            }
            content.trim().to_string()
        } else if let Some(ch) = self.peek() {
            if ch == '\\' {
                self.pos += 1;
                self.convert_command()
            } else {
                self.pos += 1;
                ch.to_string()
            }
        } else {
            String::new()
        }
    }

    fn read_raw_braced(&mut self) -> String {
        self.skip_ws();
        if self.peek() != Some('{') {
            return String::new();
        }
        self.pos += 1;
        let mut depth = 1usize;
        let mut out = String::new();
        while let Some(ch) = self.next() {
            match ch {
                '{' => {
                    depth += 1;
                    out.push(ch);
                }
                '}' => {
                    depth -= 1;
                    if depth == 0 {
                        break;
                    }
                    out.push(ch);
                }
                _ => out.push(ch),
            }
        }
        out
    }

    fn read_optional_bracket(&mut self) -> Option<String> {
        self.skip_ws();
        if self.peek() != Some('[') {
            return None;
        }
        self.pos += 1;
        let content = self.convert_until(Some(']'));
        if self.peek() == Some(']') {
            self.pos += 1;
        }
        Some(content.trim().to_string())
    }

    fn convert_until(&mut self, stop: Option<char>) -> String {
        let mut out = String::new();
        while let Some(ch) = self.peek() {
            if Some(ch) == stop {
                break;
            }
            match ch {
                '\\' => {
                    self.pos += 1;
                    let part = self.convert_command();
                    push_math_token(&mut out, &part);
                }
                '{' => {
                    self.pos += 1;
                    let inner = self.convert_until(Some('}'));
                    if self.peek() == Some('}') {
                        self.pos += 1;
                    }
                    // 分组内表达式在 Typst 中使用圆括号避免运算优先级错误
                    if !inner.trim().is_empty() {
                        push_math_token(&mut out, &format!("({})", inner.trim()));
                    }
                }
                '_' | '^' => {
                    self.pos += 1;
                    out.push(ch);
                    self.skip_ws();
                    if self.peek() == Some('{') {
                        let inner = self.read_braced();
                        let _ = write!(out, "({inner})");
                    } else if self.peek() == Some('\\') {
                        self.pos += 1;
                        let cmd = self.convert_command();
                        let _ = write!(out, "({cmd})");
                    } else if let Some(c) = self.next() {
                        if matches!(c, '+' | '-') {
                            let _ = write!(out, "({c})");
                        } else {
                            out.push(c);
                        }
                    }
                }
                '&' => {
                    self.pos += 1;
                    out.push_str(" & ");
                }
                '"' => {
                    self.pos += 1;
                    out.push_str("\\\"");
                }
                '#' => {
                    self.pos += 1;
                    out.push_str("\\#");
                }
                c if c.is_ascii_alphabetic() => {
                    // 收集连续 ASCII 字母段：LaTeX 中 `dx`/`ax`/`QK` 为隐式相乘变量，
                    // 而 Typst 数学模式会把连续多字母当成单一标识符报错，因此除已知算子外逐字母空格拆开
                    let mut word = String::new();
                    while let Some(next_ch) = self.peek() {
                        if next_ch.is_ascii_alphabetic() {
                            word.push(next_ch);
                            self.pos += 1;
                        } else {
                            break;
                        }
                    }
                    let mapped = map_bare_math_word(&word);
                    push_math_token(&mut out, &mapped);
                }
                _ => {
                    self.pos += 1;
                    // 若字符本身为非 ASCII 中文，放进引号以免 Typst 数学模式将其拆成斜体符号
                    if !ch.is_ascii() {
                        let mut cjk = String::new();
                        cjk.push(ch);
                        while let Some(next_ch) = self.peek() {
                            if !next_ch.is_ascii() {
                                cjk.push(next_ch);
                                self.pos += 1;
                            } else {
                                break;
                            }
                        }
                        push_math_token(&mut out, &format!("\"{cjk}\""));
                    } else {
                        out.push(ch);
                    }
                }
            }
        }
        out
    }

    fn convert_command(&mut self) -> String {
        let Some(first) = self.peek() else {
            return String::new();
        };

        // 单字符转义命令
        if !first.is_ascii_alphabetic() {
            self.pos += 1;
            return match first {
                ',' => "thin".into(),
                ';' | ':' => "med".into(),
                '!' => "".into(),
                ' ' => " ".into(),
                '\\' => " \\ ".into(),
                '{' => "\\{".into(),
                '}' => "\\}".into(),
                '|' => "bar.v.double".into(),
                '%' => "\\%".into(),
                '&' => "\\&".into(),
                '_' => "\\_".into(),
                _ => first.to_string(),
            };
        }

        let mut cmd = String::new();
        while let Some(ch) = self.peek() {
            if ch.is_ascii_alphabetic() {
                cmd.push(ch);
                self.pos += 1;
            } else {
                break;
            }
        }

        match cmd.as_str() {
            // 结构化函数（采用 Typst 原生 `(num)/(den)` 语法，避免分子/分母含逗号如 `<u, v>` 触发多参错误）
            "frac" | "dfrac" | "tfrac" => {
                let num = self.read_braced();
                let den = self.read_braced();
                format!("({num})/({den})")
            }
            "sqrt" => {
                if let Some(root_n) = self.read_optional_bracket() {
                    let body = self.read_braced();
                    format!("root({root_n}, {body})")
                } else {
                    let body = self.read_braced();
                    format!("sqrt({body})")
                }
            }
            "text" | "textrm" | "mathrm" | "operatorname" | "mbox" => {
                let raw = self.read_raw_braced();
                format!("\"{}\"", raw.replace('"', "\\\""))
            }
            "mathbf" | "textbf" | "boldsymbol" | "bm" => {
                let body = self.read_braced();
                format!("bold({body})")
            }
            "mathit" => {
                let body = self.read_braced();
                format!("italic({body})")
            }
            "mathcal" => {
                let body = self.read_braced();
                format!("cal({body})")
            }
            "mathbb" => {
                let raw = self.read_raw_braced();
                match raw.trim() {
                    "R" => "RR".into(),
                    "N" => "NN".into(),
                    "Z" => "ZZ".into(),
                    "Q" => "QQ".into(),
                    "C" => "CC".into(),
                    "E" => "EE".into(),
                    "P" => "PP".into(),
                    other => format!("bb({other})"),
                }
            }
            "hat" | "widehat" => format!("hat({})", self.read_braced()),
            "bar" => format!("macron({})", self.read_braced()),
            "overline" => format!("overline({})", self.read_braced()),
            "underline" => format!("underline({})", self.read_braced()),
            "tilde" | "widetilde" => format!("tilde({})", self.read_braced()),
            "vec" => format!("arrow({})", self.read_braced()),
            "dot" => format!("dot({})", self.read_braced()),
            "ddot" => format!("dot.double({})", self.read_braced()),

            // 环境（矩阵 / 分段函数 / 对齐）
            "begin" => {
                let env = self.read_raw_braced();
                self.convert_environment(env.trim())
            }
            "end" => {
                let _ = self.read_raw_braced();
                String::new()
            }

            // 伸缩定界符
            "left" | "right" | "big" | "Big" | "bigg" | "Bigg" => {
                self.skip_ws();
                match self.peek() {
                    Some('.') => {
                        self.pos += 1;
                        String::new()
                    }
                    Some('\\') => {
                        self.pos += 1;
                        self.convert_command()
                    }
                    Some(c) => {
                        self.pos += 1;
                        c.to_string()
                    }
                    None => String::new(),
                }
            }

            // 巨型算子与函数
            "int" => "integral".into(),
            "iint" => "integral.double".into(),
            "iiint" => "integral.triple".into(),
            "oint" => "integral.cont".into(),
            "sum" => "sum".into(),
            "prod" => "product".into(),
            "lim" => "lim".into(),
            "sin" | "cos" | "tan" | "cot" | "sec" | "csc" | "arcsin" | "arccos" | "arctan"
            | "sinh" | "cosh" | "tanh" | "ln" | "log" | "exp" | "det" | "max" | "min" | "sup"
            | "inf" | "arg" | "deg" | "dim" | "gcd" | "hom" | "ker" | "Pr" => cmd,

            // 希腊字母（Typst 与 LaTeX 名称基本一致，仅少数特例映射）
            "varepsilon" => "epsilon".into(),
            "epsilon" => "epsilon.alt".into(),
            "varphi" => "phi".into(),
            "phi" => "phi.alt".into(),
            "vartheta" => "theta.alt".into(),
            "varrho" => "rho.alt".into(),
            "alpha" | "beta" | "gamma" | "delta" | "zeta" | "eta" | "theta" | "iota" | "kappa"
            | "lambda" | "mu" | "nu" | "xi" | "pi" | "rho" | "sigma" | "tau" | "upsilon"
            | "chi" | "psi" | "omega" | "Gamma" | "Delta" | "Theta" | "Lambda" | "Xi" | "Pi"
            | "Sigma" | "Upsilon" | "Phi" | "Psi" | "Omega" => cmd,

            // 常用二元算子、关系与逻辑符号
            "to" | "rightarrow" => "->".into(),
            "leftarrow" => "<-".into(),
            "leftrightarrow" => "<->".into(),
            "Rightarrow" | "implies" => "=>".into(),
            "Leftarrow" => "arrow.l.double".into(),
            "Leftrightarrow" | "iff" => "<=>".into(),
            "mapsto" => "|->".into(),
            "le" | "leq" => "<=".into(),
            "ge" | "geq" => ">=".into(),
            "ne" | "neq" => "!=".into(),
            "approx" => "approx".into(),
            "equiv" => "equiv".into(),
            "sim" => "tilde.op".into(),
            "propto" => "prop".into(),
            "times" => "times".into(),
            "cdot" => "dot.op".into(),
            "cdots" => "dots.c".into(),
            "ldots" | "dots" => "dots.h".into(),
            "vdots" => "dots.v".into(),
            "ddots" => "dots.down".into(),
            "pm" => "plus.minus".into(),
            "mp" => "minus.plus".into(),
            "div" => "div".into(),
            "infty" => "infinity".into(),
            "partial" => "diff".into(),
            "nabla" => "nabla".into(),
            "in" => "in".into(),
            "notin" => "in.not".into(),
            "subset" => "subset".into(),
            "subseteq" => "subset.eq".into(),
            "supset" => "supset".into(),
            "supseteq" => "supset.eq".into(),
            "cup" => "union".into(),
            "cap" => "sect".into(),
            "emptyset" | "varnothing" => "emptyset".into(),
            "forall" => "forall".into(),
            "exists" => "exists".into(),
            "neg" | "lnot" => "not".into(),
            "land" | "wedge" => "and".into(),
            "lor" | "vee" => "or".into(),
            "oplus" => "plus.circle".into(),
            "otimes" => "times.circle".into(),
            "perp" => "perp".into(),
            "parallel" => "parallel".into(),
            "angle" => "angle".into(),
            "triangle" => "triangle.t".into(),
            "circ" => "circle.small".into(),
            "star" => "star.op".into(),
            "langle" => "chevron.l".into(),
            "rangle" => "chevron.r".into(),
            "lfloor" => "floor.l".into(),
            "rfloor" => "floor.r".into(),
            "lceil" => "ceil.l".into(),
            "rceil" => "ceil.r".into(),
            "quad" => "quad".into(),
            "qquad" => "wide".into(),
            "displaystyle" | "textstyle" | "limits" | "nolimits" => String::new(),

            // 未显式映射的宏名安全转为正体文本，避免 Typst 编译期未定义标识符报错
            other => format!("\"{other}\""),
        }
    }

    fn convert_environment(&mut self, env: &str) -> String {
        let end_marker = format!("\\end{{{env}}}");
        let rest: String = self.chars[self.pos..].iter().collect();
        let body = if let Some(idx) = rest.find(&end_marker) {
            let slice = &rest[..idx];
            let advance_chars = slice.chars().count() + end_marker.chars().count();
            self.pos += advance_chars;
            slice.to_string()
        } else {
            self.pos = self.chars.len();
            rest
        };

        match env {
            "pmatrix" | "bmatrix" | "Bmatrix" | "vmatrix" | "Vmatrix" | "matrix" => {
                let delim = match env {
                    "pmatrix" => "\"(\"",
                    "bmatrix" => "\"[\"",
                    "Bmatrix" => "\"{\"",
                    "vmatrix" => "\"|\"",
                    "Vmatrix" => "\"||\"",
                    _ => "#none",
                };
                let rows: Vec<String> = body
                    .split("\\\\")
                    .map(str::trim)
                    .filter(|r| !r.is_empty())
                    .map(|row| {
                        row.split('&')
                            .map(latex_to_typst_math)
                            .collect::<Vec<_>>()
                            .join(", ")
                    })
                    .collect();
                format!("mat(delim: {delim}, {})", rows.join("; "))
            }
            "cases" => {
                let rows: Vec<String> = body
                    .split("\\\\")
                    .map(str::trim)
                    .filter(|r| !r.is_empty())
                    .map(|row| {
                        row.split('&')
                            .map(latex_to_typst_math)
                            .collect::<Vec<_>>()
                            .join(" & ")
                    })
                    .collect();
                format!("cases({})", rows.join(", "))
            }
            _ => latex_to_typst_math(&body),
        }
    }
}

fn map_bare_math_word(word: &str) -> String {
    if word.len() <= 1 {
        return word.to_string();
    }
    match word {
        // 微分写法 dx / dt / du / dy -> Typst 规范正体微分算子 dif x
        "dx" => "dif x".into(),
        "dt" => "dif t".into(),
        "du" => "dif u".into(),
        "dy" => "dif y".into(),
        "dz" => "dif z".into(),
        // Typst 原生内置数学算子
        "sin" | "cos" | "tan" | "cot" | "sec" | "csc" | "ln" | "log" | "exp" | "lim" | "det"
        | "max" | "min" | "sup" | "inf" | "arg" | "gcd" | "mod" | "Pr" | "dif" => word.to_string(),
        // 其余 2+ 字母序列按 LaTeX 语义拆为独立变量隐式相乘（如 ax -> a x, QK -> Q K, ac -> a c）
        _ => word
            .chars()
            .map(|c| c.to_string())
            .collect::<Vec<_>>()
            .join(" "),
    }
}

fn push_math_token(out: &mut String, token: &str) {
    if token.is_empty() {
        return;
    }
    let need_space = out
        .chars()
        .last()
        .is_some_and(|c| c.is_ascii_alphanumeric() || c == ')')
        && token
            .chars()
            .next()
            .is_some_and(|c| c.is_ascii_alphanumeric());
    if need_space {
        out.push(' ');
    }
    out.push_str(token);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn converts_common_latex_formulas_to_valid_native_typst_math() {
        assert_eq!(
            latex_to_typst_math(r"\int_0^1 x^2 \, dx"),
            "integral_0^1 x^2 thin dif x"
        );
        assert_eq!(
            latex_to_typst_math(r"\frac{-b \pm \sqrt{b^2 - 4ac}}{2a}"),
            "(-b plus.minus sqrt(b^2 - 4 a c))/(2 a)"
        );
        assert_eq!(
            latex_to_typst_math(r"\lim_{x \to 0} \frac{\sin x}{x} = 1"),
            "lim_(x -> 0) (sin x)/(x) = 1"
        );
        assert_eq!(
            latex_to_typst_math(r"\text{Softmax}\left(\frac{QK^T}{\sqrt{d_k}}\right)V"),
            "\"Softmax\"((Q K^T)/(sqrt(d_k))) V"
        );
        assert_eq!(
            latex_to_typst_math(r"\begin{pmatrix} 1 & 2 \\ 3 & 4 \end{pmatrix}"),
            "mat(delim: \"(\", 1, 2; 3, 4)"
        );
    }

    #[test]
    fn keeps_currency_literal_while_converting_inline_and_block_math() {
        let rendered = render_rich_typst(
            "商品单价 $100 美元，计算定积分 $\\int_0^1 x^2 \\, dx$：\n$$T(n) = 2T(n/2) + O(n)$$",
        );
        assert!(rendered.contains("\\$100"), "got: {rendered}");
        assert!(
            rendered.contains("$integral_0^1 x^2 thin dif x$"),
            "got: {rendered}"
        );
        assert!(
            rendered.contains("$ T(n) = 2 T(n/2) + O(n) $"),
            "got: {rendered}"
        );
    }

    #[test]
    fn converts_markdown_pipe_table_into_typst_table() {
        let md = "对比如下：\n| 算法 | 平均复杂度 |\n| --- | --- |\n| 快速排序 | $O(n \\log n)$ |\n| 冒泡排序 | $O(n^2)$ |";
        let rendered = render_rich_typst(md);
        assert!(rendered.contains("#table("), "got: {rendered}");
        assert!(rendered.contains("table.header([*算法*], [*平均复杂度*])"));
        assert!(rendered.contains("[$O(n log n)$]"), "got: {rendered}");
    }
}
