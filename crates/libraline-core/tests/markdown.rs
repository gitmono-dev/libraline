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
