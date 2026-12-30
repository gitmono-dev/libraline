use libraline_core::{Block, Content, Document, Id};
use std::sync::Arc;
#[test]
fn literal_parents_stay_list_items() {
    for value in [
        "---",
        "- 文字",
        "1. 文字",
        "1) 文字",
        "===",
        "    缩进",
        "<script>",
        "### 标题",
        "* 文字",
        "- - -",
    ] {
        let row = |depth: usize, s: &str| {
            Arc::new(Block {
                id: Id::encode([depth as u8; 12]),
                depth,
                content: Content::from(s),
            })
        };
        let d = Document {
            id: Id::encode([5; 12]),
            title: "正文".into(),
            revision: 1,
            blocks: vec![row(0, value), row(1, "子项")],
        };
        let md = libraline_core::markdown::render(&d, |_| false, |_| unreachable!());
        let html = markdown::to_html(&md);
        let text = value.replace('<', "&lt;").replace('>', "&gt;");
        assert_eq!(
            html.trim_end(),
            format!("<h1>正文</h1>\n<ul>\n<li>{text}\n<ul>\n<li>子项</li>\n</ul>\n</li>\n</ul>"),
            "{md}"
        );
    }
}

#[test]
fn inline_code_suppresses_link_until_code_is_removed() {
    use libraline_core::{Body, Format, Marks, Span};
    let url = "https://example.invalid/api";
    let mut marks = Marks {
        href: Some(url.into()),
        ..Default::default()
    };
    let export = |m: &Marks| {
        let content = Content {
            body: Body(vec![Span::Text("说明".into(), m.clone())]),
            ..Default::default()
        };
        let doc = Document {
            id: Id::encode([5; 12]),
            title: "正文".into(),
            revision: 1,
            blocks: vec![Arc::new(Block {
                id: Id::encode([1; 12]),
                depth: 0,
                content,
            })],
        };
        libraline_core::markdown::render(&doc, |_| false, |_| unreachable!())
    };
    Format::Code.set(&mut marks, true);
    let md = export(&marks);
    assert!(!md.contains(url), "{md}");
    let html = markdown::to_html(&md);
    assert!(
        html.contains("<code>说明</code>") && !html.contains("<a "),
        "{html}"
    );
    Format::Code.set(&mut marks, false);
    assert!(markdown::to_html(&export(&marks)).contains(&format!("<a href=\"{url}\">说明</a>")));
}
#[test]
fn adjacent_code_and_formula_keep_literal_text() {
    use libraline_core::{Body, Marks, Span};
    let label = "[说明](https://example.invalid/api)";
    let code = |text: &str, href: Option<String>| {
        Span::Text(
            text.into(),
            Marks {
                code: true,
                href,
                ..Default::default()
            },
        )
    };
    for formula in [false, true] {
        let mut spans = Vec::new();
        if formula {
            spans.push(Span::Formula("a+b".into()));
        }
        spans.push(code(label, Some("https://example.invalid/hidden".into())));
        spans.push(code("x``y", None));
        spans.push(Span::Formula("z".into()));
        spans.push(code("  ", None));
        let doc = Document {
            id: Id::encode([5; 12]),
            title: "正文".into(),
            revision: 1,
            blocks: vec![Arc::new(Block {
                id: Id::encode([1; 12]),
                depth: 0,
                content: Content {
                    body: Body(spans),
                    ..Default::default()
                },
            })],
        };
        let md = libraline_core::markdown::render(&doc, |_| false, |_| unreachable!());
        let html = markdown::to_html(&md);
        assert!(html.contains("<code>z</code> <code>  </code>"), "{html}");
        assert!(!html.contains("<a ") && !html.contains("hidden"), "{html}");
        assert!(
            html.contains(&format!("<code>{label}x``y</code>")),
            "{html}"
        );
        if formula {
            assert!(html.contains("<code>a+b</code>"), "{html}");
        }
    }
}
#[test]
fn code_after_empty_metadata_is_literal() {
    use libraline_core::{Body, Kind, Marks, Span};
    for source in [false, true] {
        let kind = if source {
            Kind::Source {
                category: "文档".into(),
                label: "示例".into(),
                locator: String::new(),
            }
        } else {
            Kind::Paragraph
        };
        for prefix in ["", " ", "a", "`", "``", "\\", "\n"] {
            for ticks in ["", "`", "``", "```"] {
                let text = format!("[说明](https://example.invalid/api)x{ticks}y");
                let mut body = vec![];
                if !source {
                    body.push(Span::Formula(prefix.into()));
                } else if !prefix.is_empty() {
                    body.push(Span::Text(prefix.into(), Marks::default()));
                }
                body.push(Span::Text(
                    text.clone(),
                    Marks {
                        code: true,
                        ..Default::default()
                    },
                ));
                let d = Document {
                    id: Id::encode([5; 12]),
                    title: "正文".into(),
                    revision: 1,
                    blocks: vec![Arc::new(Block {
                        id: Id::encode([1; 12]),
                        depth: 0,
                        content: Content {
                            kind: kind.clone(),
                            body: Body(body),
                            ..Default::default()
                        },
                    })],
                };
                let md = libraline_core::markdown::render(&d, |_| false, |_| unreachable!());
                let html = markdown::to_html(&md);
                assert!(
                    !html.contains("<a ") && html.contains(&format!("<code>{text}</code>")),
                    "{md:?} {html}"
                );
            }
        }
    }
}
