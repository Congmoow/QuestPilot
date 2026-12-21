//! Markdown 题库文本智能分块器（优先按标题与题号边界切分）。

pub fn split_markdown_into_chunks(content: &str, max_chars_per_chunk: usize) -> Vec<String> {
    let max_chars = max_chars_per_chunk.max(1);
    let text = content
        .replace("\r\n", "\n")
        .replace('\r', "\n")
        .trim()
        .to_string();
    if text.is_empty() {
        return Vec::new();
    }
    if text.chars().count() <= max_chars {
        return vec![text];
    }

    let boundaries = collect_boundaries(&text);
    let chars = text.chars().collect::<Vec<_>>();
    let mut chunks = Vec::new();
    let mut start = 0usize;

    while start < chars.len() {
        let remaining = chars.len() - start;
        if remaining <= max_chars {
            push_chunk(&mut chunks, chars[start..].iter().collect::<String>());
            break;
        }

        let limit = start + max_chars;
        let split_at = choose_boundary(&boundaries, start, limit).unwrap_or(limit);
        push_chunk(
            &mut chunks,
            chars[start..split_at].iter().collect::<String>(),
        );
        start = skip_leading_whitespace(&chars, split_at);
    }

    chunks
}

fn collect_boundaries(text: &str) -> Vec<(usize, u8)> {
    let mut boundaries = Vec::new();
    let mut offset = 0usize;
    let lines = text.lines().collect::<Vec<_>>();

    for (index, line) in lines.iter().enumerate() {
        if is_top_heading(line) {
            boundaries.push((offset, 1));
        }
        if is_question_line(line) {
            boundaries.push((offset, 2));
            if index > 0 && lines[index - 1].trim().is_empty() {
                let blank_start = offset.saturating_sub(lines[index - 1].chars().count() + 1);
                boundaries.push((blank_start, 3));
            }
        }
        offset += line.chars().count() + 1;
    }

    boundaries
        .into_iter()
        .filter(|(position, _)| *position > 0)
        .collect()
}

fn choose_boundary(boundaries: &[(usize, u8)], start: usize, limit: usize) -> Option<usize> {
    let mut candidates = boundaries
        .iter()
        .copied()
        .filter(|(position, _)| *position > start && *position <= limit)
        .collect::<Vec<_>>();
    candidates.sort_by(|a, b| a.1.cmp(&b.1).then_with(|| b.0.cmp(&a.0)));
    candidates.first().map(|(position, _)| *position)
}

fn push_chunk(chunks: &mut Vec<String>, chunk: String) {
    let value = chunk.trim().to_string();
    if !value.is_empty() {
        chunks.push(value);
    }
}

fn skip_leading_whitespace(chars: &[char], mut index: usize) -> usize {
    while index < chars.len() && chars[index].is_whitespace() {
        index += 1;
    }
    index
}

fn is_top_heading(line: &str) -> bool {
    let trimmed = line.trim_start();
    trimmed.starts_with("# ") || trimmed.starts_with("## ")
}

fn is_question_line(line: &str) -> bool {
    let trimmed = line.trim_start();
    let lower = trimmed.to_ascii_lowercase();
    lower.starts_with('q')
        || lower.starts_with('第')
        || lower.starts_with('【')
        || lower.starts_with('(')
        || lower.starts_with('（')
        || trimmed.chars().next().is_some_and(|ch| ch.is_ascii_digit())
}
