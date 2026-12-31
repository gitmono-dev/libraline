//! A one-document readable copy. Callers supply existence, never target content.
use crate::{Document, Kind, Span, Style, graph::Target};
fn escape(s: &str) -> String {
    let mut out = String::new();
    for c in s.chars() {
        if out.is_empty() && (c == ' ' || c.is_control()) {
            out.push_str("&#32;");
            continue;
        }
        if c.is_control() {
            out.push(' ');
            continue;
        }
        if r"\`*_{}[]<>()#+!|~&$-.=".contains(c) {
            out.push('\\')
        }
        out.push(c);
    }
    out
}
fn fence(s: &str, min: usize) -> String {
    "`".repeat(min.max(1 + s.split(|c| c != '`').map(str::len).max().unwrap_or(0)))
}
fn inline(s: &str) -> String {
    // An empty pair would form one open fence and consume the next span.
    if s.is_empty() {
        return "【空】".into();
    }
    let f = fence(s, 1);
    let text = s.replace(['\r', '\n'], " ");
    if text.trim_matches(' ').is_empty() {
        format!("{f}{text}{f}")
    } else {
        format!("{f} {text} {f}")
    }
}

pub fn render(
    d: &Document,
    exists: impl Fn(Target) -> bool,
    image: impl Fn(&str) -> String,
) -> String {
    let mut md = format!("# {}\n\n", escape(&d.title));
    for b in &d.blocks {
        let indent = "  ".repeat(b.depth);
        let pad = format!("{indent}  ");
        md.push_str(&format!("{indent}- "));
        let c = &b.content;
        match &c.kind {
            Kind::Paragraph => {}
            Kind::Task { done } => md.push_str(if *done { "[x] " } else { "[ ] " }),
            Kind::Proposal => md.push_str("【提案】"),
            Kind::Decision => md.push_str("【决定】"),
            Kind::ExcerptV1(meta) => {
                md.push_str(&format!("【资料选段 {}..{}】", meta.start, meta.end))
            }
            Kind::Source {
                category,
                label,
                locator,
            } => md.push_str(&format!(
                "【资料 · {}】{} {} ",
                escape(category),
                escape(label),
                inline(locator)
            )),
        }
        match &c.style {
            Style::Body => {}
            Style::H1 => md.push_str("# "),
            Style::H2 => md.push_str("## "),
            Style::H3 => md.push_str("### "),
            Style::Code { language } => {
                if c.kind != Kind::Paragraph {
                    md.push_str(&format!("\n{pad}"));
                }
                let raw = c.body.plain().replace("\r\n", "\n").replace('\r', "\n");
                let f = fence(&raw, 3);
                let lang: String = language
                    .chars()
                    .filter(|c| c.is_ascii_alphanumeric() || "+-_".contains(*c))
                    .collect();
                md.push_str(&format!(
                    "{f}{lang}\n{pad}{}\n{pad}{f}\n",
                    raw.replace('\n', &format!("\n{pad}"))
                ));
                continue;
            }
        }
        // Hidden links and overlapping styles may split one code run. A pair
        // of touching fences would parse as one delimiter and expose its text.
        let code = |span: &Span| matches!(span, Span::Text(_, m) if m.code);
        let mut after_formula = false;
        for run in c.body.0.chunk_by(|a, b| code(a) && code(b)) {
            let span = &run[0];
            if after_formula && code(span) {
                md.push(' ');
            }
            after_formula = matches!(span, Span::Formula(_));
            match span {
                Span::Text(s, m) => {
                    let mut v = if m.code {
                        inline(&run.iter().map(Span::label).collect::<String>())
                    } else {
                        escape(s)
                    };
                    let shared = |enabled: fn(&crate::Marks) -> bool| {
                        run.iter()
                            .all(|span| matches!(span, Span::Text(_, marks) if enabled(marks)))
                    };
                    for (on, marker) in [
                        (shared(|m| m.bold), "**"),
                        (shared(|m| m.italic), "*"),
                        (shared(|m| m.strike), "~~"),
                    ] {
                        if on {
                            v = format!("{marker}{v}{marker}")
                        }
                    }
                    if shared(|m| m.highlight) {
                        v = format!("【高亮：{v}】")
                    }
                    if let Some(href) = m.href.as_deref().filter(|_| !m.code) {
                        let url = href
                            .replace('\\', "%5C")
                            .replace('<', "%3C")
                            .replace('>', "%3E")
                            .replace('&', "&amp;")
                            .replace(['\r', '\n'], "")
                            .replace(' ', "%20");
                        v = format!("[{v}](<{url}>)");
                    }
                    md.push_str(&v);
                }
                Span::Break => md.push_str(&format!("  \n{pad}")),
                Span::Page { label, .. } | Span::Reference { label, .. } => {
                    let t = Target::of(span).unwrap();
                    let name = if label.is_empty() {
                        inline(t.block.unwrap_or(t.document).as_str())
                    } else {
                        escape(label)
                    };
                    let kind = if t.block.is_some() { "块" } else { "页面" };
                    let state = if exists(t) { "" } else { " · 失效" };
                    md.push_str(&format!("【{kind} · {name}{state}】"));
                }
                Span::Formula(s) => md.push_str(&format!("公式 {}", inline(s))),
                Span::Image { asset, alt } => {
                    let label = escape(alt);
                    if asset.is_empty() {
                        md.push_str(&format!("【图片缺失 · {label}】"))
                    } else {
                        md.push_str(&format!("![{label}]({})", image(asset)))
                    }
                }
            }
        }
        md.push('\n');
    }
    md
}
