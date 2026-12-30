use gpui_rich::model::{block::Document, clipboard::ClipboardFragment, style::InlineStyle};

#[test]
fn clipboard_html_carries_styles_and_href() {
    let fragment = ClipboardFragment::from_html(
        r#"<b>加粗</b> <i>斜体</i> <a href="https://example.invalid/n">链接</a>"#,
    );
    let nodes = fragment.to_block_nodes(&mut Document::new());
    let c = nodes[0].kind().inline_content().unwrap();
    assert_eq!(c.text, "加粗 斜体 链接");
    for (text, expected) in [
        ("加粗", InlineStyle::bold()),
        ("斜体", InlineStyle::default().with_italic(true)),
        (
            "链接",
            InlineStyle::default().with_link("https://example.invalid/n"),
        ),
    ] {
        let start = c.text.find(text).unwrap();
        let span = c
            .spans
            .iter()
            .find(|s| s.range.start <= start && s.range.end >= start + text.len())
            .unwrap();
        assert_eq!(span.style.weight, expected.weight);
        assert_eq!(span.style.italic, expected.italic);
        assert_eq!(span.style.link, expected.link);
    }
}
