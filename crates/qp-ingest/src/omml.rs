//! Word OMML（`<m:oMath>`）数学公式 XML 到 LaTeX 转换器。
//!
//! 覆盖常见教辅与考研试卷 Word 公式节点：分式 `<m:f>`、上标 `<m:sSup>`、下标 `<m:sSub>`、
//! 上下标 `<m:sSubSup>`、根式 `<m:rad>`、求和/积分/连乘 `<m:nary>` 与普通文本 `<m:t>`。

use quick_xml::Reader;
use quick_xml::events::{BytesStart, Event};

const MAX_OMML_DEPTH: usize = 64;

#[derive(Debug, Clone)]
struct XmlNode {
    name: String,
    attrs: Vec<(String, String)>,
    text: String,
    children: Vec<XmlNode>,
}

impl XmlNode {
    fn child(&self, local: &str) -> Option<&XmlNode> {
        self.children.iter().find(|c| c.name == local)
    }

    fn attr(&self, local: &str) -> Option<&str> {
        self.attrs
            .iter()
            .find(|(k, _)| k == local)
            .map(|(_, v)| v.as_str())
    }
}

fn local_name_string(raw: &str) -> String {
    raw.rsplit(':').next().unwrap_or(raw).to_string()
}

fn parse_attrs(start: &BytesStart<'_>) -> Vec<(String, String)> {
    start
        .attributes()
        .flatten()
        .map(|attr| {
            let k = local_name_string(attr.key.as_ref());
            let v = attr.value.as_ref().to_string();
            (k, v)
        })
        .collect()
}

fn resolve_entity(raw: &str) -> String {
    match raw {
        "lt" => "<".into(),
        "gt" => ">".into(),
        "amp" => "&".into(),
        "quot" => "\"".into(),
        "apos" => "'".into(),
        s if s.starts_with("#x") || s.starts_with("#X") => u32::from_str_radix(&s[2..], 16)
            .ok()
            .and_then(char::from_u32)
            .map(|c| c.to_string())
            .unwrap_or_default(),
        s if s.starts_with('#') => s[1..]
            .parse::<u32>()
            .ok()
            .and_then(char::from_u32)
            .map(|c| c.to_string())
            .unwrap_or_default(),
        _ => String::new(),
    }
}

/// 将一段 `<m:oMath>...</m:oMath>` XML 片段转换为 LaTeX 源码（不含外层 `$`）。
pub fn omml_xml_to_latex(xml_fragment: &str) -> String {
    let mut reader = Reader::from_str(xml_fragment);
    let mut stack: Vec<XmlNode> = vec![XmlNode {
        name: "root".into(),
        attrs: Vec::new(),
        text: String::new(),
        children: Vec::new(),
    }];
    let mut skipped_depth: usize = 0;

    loop {
        match reader.read_event() {
            Ok(Event::Start(e)) => {
                if stack.len() > MAX_OMML_DEPTH || skipped_depth > 0 {
                    skipped_depth += 1;
                    continue;
                }
                stack.push(XmlNode {
                    name: local_name_string(e.local_name().as_ref()),
                    attrs: parse_attrs(&e),
                    text: String::new(),
                    children: Vec::new(),
                });
            }
            Ok(Event::Empty(e)) => {
                if skipped_depth > 0 {
                    continue;
                }
                let node = XmlNode {
                    name: local_name_string(e.local_name().as_ref()),
                    attrs: parse_attrs(&e),
                    text: String::new(),
                    children: Vec::new(),
                };
                if let Some(parent) = stack.last_mut() {
                    parent.children.push(node);
                }
            }
            Ok(Event::Text(t)) => {
                if skipped_depth == 0
                    && let Some(current) = stack.last_mut()
                {
                    current.text.push_str(&t.xml10_content());
                }
            }
            Ok(Event::GeneralRef(g)) => {
                if skipped_depth == 0
                    && let Some(current) = stack.last_mut()
                {
                    current.text.push_str(&resolve_entity(g.as_ref()));
                }
            }
            Ok(Event::End(_)) => {
                if skipped_depth > 0 {
                    skipped_depth -= 1;
                    continue;
                }
                if stack.len() > 1
                    && let Some(finished) = stack.pop()
                    && let Some(parent) = stack.last_mut()
                {
                    parent.children.push(finished);
                }
            }
            Ok(Event::Eof) | Err(_) => break,
            _ => {}
        }
    }

    let root = stack.into_iter().next().unwrap_or(XmlNode {
        name: "root".into(),
        attrs: Vec::new(),
        text: String::new(),
        children: Vec::new(),
    });
    render_node(&root, 0).trim().to_string()
}

fn render_children(node: &XmlNode, depth: usize) -> String {
    if depth >= MAX_OMML_DEPTH {
        return String::new();
    }
    let mut out = String::new();
    for child in &node.children {
        out.push_str(&render_node(child, depth + 1));
    }
    out
}

fn render_child(node: &XmlNode, local: &str, depth: usize) -> String {
    node.child(local)
        .map(|child| render_children(child, depth))
        .unwrap_or_default()
}

fn render_node(node: &XmlNode, depth: usize) -> String {
    if depth > MAX_OMML_DEPTH {
        return String::new();
    }
    match node.name.as_str() {
        "t" => normalize_math_symbols(&node.text),
        "f" => {
            let num = render_child(node, "num", depth);
            let den = render_child(node, "den", depth);
            format!("\\frac{{{}}}{{{}}}", num.trim(), den.trim())
        }
        "sSup" => {
            let base = render_child(node, "e", depth);
            let sup = render_child(node, "sup", depth);
            format!("{}^{{{}}}", base.trim(), sup.trim())
        }
        "sSub" => {
            let base = render_child(node, "e", depth);
            let sub = render_child(node, "sub", depth);
            format!("{}_{{{}}}", base.trim(), sub.trim())
        }
        "sSubSup" => {
            let base = render_child(node, "e", depth);
            let sub = render_child(node, "sub", depth);
            let sup = render_child(node, "sup", depth);
            format!("{}_{{{}}}^{{{}}}", base.trim(), sub.trim(), sup.trim())
        }
        "rad" => {
            let deg = render_child(node, "deg", depth).trim().to_string();
            let body = render_child(node, "e", depth);
            if deg.is_empty() {
                format!("\\sqrt{{{}}}", body.trim())
            } else {
                format!("\\sqrt[{deg}]{{{}}}", body.trim())
            }
        }
        "nary" => {
            let op_char = node
                .child("naryPr")
                .and_then(|pr| pr.child("chr"))
                .and_then(|chr| chr.attr("val"))
                .unwrap_or("∫");
            let op = match op_char {
                "∑" => "\\sum",
                "∏" => "\\prod",
                _ => "\\int",
            };
            let sub = render_child(node, "sub", depth).trim().to_string();
            let sup = render_child(node, "sup", depth).trim().to_string();
            let body = render_child(node, "e", depth);
            let mut out = op.to_string();
            if !sub.is_empty() {
                out.push_str(&format!("_{{{sub}}}"));
            }
            if !sup.is_empty() {
                out.push_str(&format!("^{{{sup}}}"));
            }
            if !body.trim().is_empty() {
                out.push(' ');
                out.push_str(body.trim());
            }
            out
        }
        "rPr" | "fPr" | "radPr" | "naryPr" | "sSupPr" | "sSubPr" | "sSubSupPr" => String::new(),
        _ => render_children(node, depth),
    }
}

fn normalize_math_symbols(text: &str) -> String {
    text.replace('×', "\\times ")
        .replace('÷', "\\div ")
        .replace('≤', "\\le ")
        .replace('≥', "\\ge ")
        .replace('≠', "\\ne ")
        .replace('∞', "\\infty ")
        .replace('π', "\\pi ")
        .replace('α', "\\alpha ")
        .replace('β', "\\beta ")
        .replace('θ', "\\theta ")
        .replace('→', "\\to ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn converts_word_omml_fraction_radical_and_power_to_latex() {
        let omml = r#"<m:oMath>
            <m:f>
                <m:num><m:r><m:t>1</m:t></m:r></m:num>
                <m:den><m:rad><m:e><m:sSup><m:e><m:r><m:t>x</m:t></m:r></m:e><m:sup><m:r><m:t>2</m:t></m:r></m:sup></m:sSup><m:r><m:t>+1</m:t></m:r></m:e></m:rad></m:den>
            </m:f>
        </m:oMath>"#;
        let latex = omml_xml_to_latex(omml);
        assert_eq!(latex, r"\frac{1}{\sqrt{x^{2}+1}}");
    }

    #[test]
    fn guards_against_deeply_nested_omml_recursion() {
        let mut xml = String::from("<m:oMath>");
        for _ in 0..300 {
            xml.push_str("<m:f><m:num>");
        }
        xml.push_str("<m:r><m:t>x</m:t></m:r>");
        for _ in 0..300 {
            xml.push_str("</m:num><m:den><m:r><m:t>1</m:t></m:r></m:den></m:f>");
        }
        xml.push_str("</m:oMath>");
        let _ = omml_xml_to_latex(&xml);
    }
}
