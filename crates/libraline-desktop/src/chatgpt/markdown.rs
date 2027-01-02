//! Parse the current Markdown prefix and the final reply with the same rules.
//! Never interpret generated HTML, fetch assets, or create workspace references.
use libraline_core::{Content, Kind, Marks, Span, Style};
use pulldown_cmark::{CodeBlockKind, Event, HeadingLevel, Options, Parser, Tag, TagEnd};

pub type Rows = Vec<(usize, Content)>;

#[derive(Default)]
struct Outline {
    rows: Rows,
    current: Content,
    sections: Vec<HeadingLevel>,
    // Each list item owns its first paragraph and any continuation blocks.
    items: Vec<(usize, bool)>,
    marks: Marks,
    stack: Vec<Marks>,
    cells: usize,
}

impl Outline {
    fn depth(&self) -> usize {
        self.items
            .last()
            .map_or(self.sections.len(), |(level, written)| {
                level + usize::from(*written)
            })
    }

    fn flush(&mut self) {
        let mut row = std::mem::take(&mut self.current);
        if matches!(row.style, Style::Code { .. }) && matches!(row.body.0.last(), Some(Span::Break))
        {
            row.body.0.pop();
        }
        if row.body.is_empty() && row.kind == Kind::Paragraph {
            return;
        }
        row.body.normalize();
        let depth = self.depth().min(self.rows.last().map_or(0, |(d, _)| d + 1));
        self.rows.push((depth, row));
        if let Some((_, written)) = self.items.last_mut() {
            *written = true;
        }
    }

    fn text(&mut self, text: &str) {
        for (i, part) in text.split('\n').enumerate() {
            if i != 0 {
                self.current.body.0.push(Span::Break);
            }
            if !part.is_empty() {
                self.current
                    .body
                    .0
                    .push(Span::Text(part.to_owned(), self.marks.clone()));
            }
        }
    }

    fn mark(&mut self, change: impl FnOnce(&mut Marks)) {
        self.stack.push(self.marks.clone());
        change(&mut self.marks);
    }

    fn event(&mut self, event: Event<'_>) {
        match event {
            Event::Start(Tag::Heading { level, .. }) => {
                self.flush();
                if self.items.is_empty() {
                    while self.sections.last().is_some_and(|h| *h >= level) {
                        self.sections.pop();
                    }
                }
                self.current.style = match level {
                    HeadingLevel::H1 => Style::H1,
                    HeadingLevel::H2 => Style::H2,
                    _ => Style::H3,
                }
            }
            Event::End(TagEnd::Heading(level)) => {
                let has_title = !self.current.body.is_empty();
                self.flush();
                if has_title && self.items.is_empty() {
                    self.sections.push(level);
                }
            }
            Event::Start(Tag::Item) => {
                self.flush();
                self.items.push((self.depth(), false));
            }
            Event::End(TagEnd::Item) => {
                self.flush();
                self.items.pop();
            }
            Event::TaskListMarker(done) => self.current.kind = Kind::Task { done },
            Event::Start(Tag::CodeBlock(kind)) => {
                self.flush();
                let language = match kind {
                    CodeBlockKind::Fenced(info) => info
                        .split_whitespace()
                        .next()
                        .unwrap_or("")
                        .chars()
                        .filter(|c| c.is_ascii_alphanumeric() || "+_-".contains(*c))
                        .take(64)
                        .collect(),
                    CodeBlockKind::Indented => String::new(),
                };
                self.current.style = Style::Code { language };
            }
            Event::Start(Tag::TableHead | Tag::TableRow) => {
                self.flush();
                self.cells = 0;
            }
            Event::Start(Tag::TableCell) => {
                if self.cells > 0 {
                    self.text(" | ");
                }
                self.cells += 1;
            }
            Event::Start(Tag::Paragraph | Tag::BlockQuote(_) | Tag::List(_) | Tag::HtmlBlock)
            | Event::End(
                TagEnd::Paragraph
                | TagEnd::CodeBlock
                | TagEnd::BlockQuote(_)
                | TagEnd::HtmlBlock
                | TagEnd::TableRow
                | TagEnd::TableHead,
            )
            | Event::Rule => self.flush(),
            Event::Start(Tag::Strong) => self.mark(|m| m.bold = true),
            Event::Start(Tag::Emphasis) => self.mark(|m| m.italic = true),
            Event::Start(Tag::Strikethrough) => self.mark(|m| m.strike = true),
            Event::Start(Tag::Link { dest_url, .. }) => {
                self.mark(|m| m.href = libraline_editor::html::web_url(&dest_url))
            }
            Event::End(
                TagEnd::Strong | TagEnd::Emphasis | TagEnd::Strikethrough | TagEnd::Link,
            ) => {
                self.marks = self.stack.pop().unwrap_or_default();
            }
            Event::Text(s) | Event::Html(s) | Event::InlineHtml(s) => self.text(&s),
            Event::Code(s) => {
                let old = self.marks.code;
                self.marks.code = true;
                self.text(&s);
                self.marks.code = old;
            }
            Event::HardBreak | Event::SoftBreak => self.current.body.0.push(Span::Break),
            _ => (),
        }
    }
}

pub fn parse(input: &str) -> Rows {
    let options =
        Options::ENABLE_STRIKETHROUGH | Options::ENABLE_TASKLISTS | Options::ENABLE_TABLES;
    let mut parsed = Outline::default();
    for event in Parser::new_ext(input, options) {
        parsed.event(event);
    }
    parsed.flush();
    if parsed.rows.is_empty() {
        parsed.rows.push((
            0,
            Content {
                body: libraline_editor::text_body(input),
                ..Default::default()
            },
        ));
    }
    parsed.rows
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn sections_nested_lists_and_fences() {
        let input = "# Title\n\nIntro\n\n## Steps\n1. Start\n   - [x] Done\n   - [ ] Next\n2. Finish\n\n## Example\n\n```rust\nlet x = 1;\n// **literal**\n```\n\n# End";
        let rows = parse(input);
        assert_eq!(
            rows.iter()
                .map(|(d, c)| (*d, c.body.plain()))
                .collect::<Vec<_>>(),
            [
                (0, "Title"),
                (1, "Intro"),
                (1, "Steps"),
                (2, "Start"),
                (3, "Done"),
                (3, "Next"),
                (2, "Finish"),
                (1, "Example"),
                (2, "let x = 1;\n// **literal**"),
                (0, "End")
            ]
            .map(|(d, t)| (d, t.to_owned()))
        );
        assert_eq!(rows[0].1.style, Style::H1);
        assert_eq!(rows[2].1.style, Style::H2);
        assert_eq!(rows[4].1.kind, Kind::Task { done: true });
        assert_eq!(rows[5].1.kind, Kind::Task { done: false });
        assert_eq!(
            rows[8].1.style,
            Style::Code {
                language: "rust".into()
            }
        );
        assert!(rows[8].1.body.0.iter().all(
            |s| matches!(s, Span::Break) || matches!(s,Span::Text(_,m) if *m==Marks::default())
        ));
    }

    #[test]
    fn inline_markdown_is_native_and_only_web_links_are_active() {
        let rows = parse(
            "**bold *nested*** ~~old~~ `raw` [link](https://example.org) [text](file:///tmp/no) ![alt](https://example.org/x)",
        );
        let body = &rows[0].1.body;
        assert_eq!(body.plain(), "bold nested old raw link text alt");
        let marks = |part: &str| {
            body.0
                .iter()
                .find_map(|s| match s {
                    Span::Text(t, m) if t == part => Some(m),
                    _ => None,
                })
                .unwrap()
        };
        assert!(marks("nested").bold && marks("nested").italic);
        assert!(marks("old").strike);
        assert!(marks("raw").code);
        assert_eq!(marks("link").href.as_deref(), Some("https://example.org/"));
        assert_eq!(
            body.0
                .iter()
                .filter(|s| matches!(s,Span::Text(_,m) if m.href.is_some()))
                .count(),
            1
        );
        assert!(!body.0.iter().any(|s| matches!(s, Span::Image { .. })));
    }

    #[test]
    fn partial_markdown_always_forms_a_valid_forest() {
        let input = "- 观察 **加粗**\n  - 下级\n\n    第二段\n- 下一步\n\n| A | B |\n|---|---|\n| α | 🌍 |\n\n```js\n1+1\n```";
        for (i, _) in input.char_indices() {
            let mut max = 0;
            for (d, _) in parse(&input[..i]) {
                assert!(d <= max);
                max = d + 1;
            }
        }
        let rows = parse(input);
        assert_eq!(rows[2].1.body.plain(), "第二段");
        assert_eq!(rows[4].1.body.plain(), "A | B");
        assert_eq!(rows[5].1.body.plain(), "α | 🌍");
    }
}
