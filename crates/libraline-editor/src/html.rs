//! Inert HTML fragment import. No resource resolver, scripting or CSS engine.
use super::*;
use html5ever::{parse_document, tendril::TendrilSink};
use markup5ever_rcdom::{Handle, NodeData, RcDom};

pub fn web_url(raw: &str) -> Option<String> {
    let url = url::Url::parse(raw.trim()).ok()?;
    (matches!(url.scheme(), "http" | "https") && url.has_host()).then(|| url.to_string())
}

#[derive(Default)]
struct Reader {
    rows: Vec<(Option<Id>, usize, Content)>,
    current: Option<(usize, Content)>,
    lost: bool,
    space: Option<Marks>,
}
impl Reader {
    fn inline(&mut self, level: usize, span: Span) {
        if let Some(mark) = self.space.take() {
            self.row(level).body.0.push(Span::Text(" ".into(), mark));
        }
        self.row(level).body.0.push(span)
    }
    fn flush(&mut self) {
        self.space = None;
        if let Some((level, mut row)) = self.current.take() {
            row.body.normalize();
            let level = level.min(self.rows.last().map_or(0, |r| r.1 + 1));
            self.rows.push((None, level, row))
        }
    }
    fn row(&mut self, level: usize) -> &mut Content {
        &mut self
            .current
            .get_or_insert_with(|| (level, Content::default()))
            .1
    }
    fn visit(
        &mut self,
        node: &Handle,
        level: usize,
        mut marks: Marks,
        depth: usize,
        pre: bool,
    ) -> Result<()> {
        if depth > 96 || self.rows.len() > 10_000 {
            return Err(Error::Range);
        }
        let mut children_level = level;
        let mut verbatim = pre;
        let mut close = false;
        match &node.data {
            NodeData::Text { contents } => {
                let value = contents.borrow().to_string();
                if pre || marks.code {
                    let mut body = text_body(&value);
                    if !pre {
                        body.apply_marks(&marks);
                    }
                    for span in body.0 {
                        self.inline(level, span)
                    }
                } else {
                    // Collapse normal HTML whitespace only between visible runs. Defer
                    // emitting it until we know the next node isn't a block boundary.
                    for part in value.split_inclusive([' ', '\n', '\r', '\t', '\x0c']) {
                        let word = part.trim_end_matches([' ', '\n', '\r', '\t', '\x0c']);
                        if !word.is_empty() {
                            self.inline(level, Span::Text(word.into(), marks.clone()));
                        }
                        if word.len() != part.len()
                            && self.current.as_ref().is_some_and(|(_, c)| {
                                !matches!(c.body.0.last(), None | Some(Span::Break))
                            })
                        {
                            self.space.get_or_insert_with(|| marks.clone());
                        }
                    }
                }
                return Ok(());
            }
            NodeData::Element { name, attrs, .. } => {
                let tag = name.local.as_ref();
                let attr = |k: &str| {
                    attrs
                        .borrow()
                        .iter()
                        .find(|a| a.name.local.as_ref() == k)
                        .map(|a| a.value.to_string())
                };
                if matches!(
                    tag,
                    "head"
                        | "script"
                        | "style"
                        | "noscript"
                        | "iframe"
                        | "svg"
                        | "object"
                        | "embed"
                        | "template"
                        | "audio"
                        | "video"
                        | "canvas"
                ) || attr("hidden").is_some()
                {
                    return Ok(());
                }
                if !pre && !marks.code {
                    match tag {
                        "html" | "body" | "span" => {}
                        "ul" | "ol" => self.flush(),
                        "li" => {
                            self.flush();
                            let row = self.row(level);
                            if attr("data-type").as_deref() == Some("taskItem")
                                || attr("data-checked").is_some()
                            {
                                row.kind = Kind::Task {
                                    done: attr("data-checked").as_deref() == Some("true"),
                                };
                            }
                            children_level = level + 1;
                            close = true;
                        }
                        "input" => {
                            if attr("type").is_some_and(|t| t.eq_ignore_ascii_case("checkbox")) {
                                self.row(level).kind = Kind::Task {
                                    done: attr("checked").is_some(),
                                }
                            }
                            return Ok(());
                        }
                        "p" | "div" | "section" | "article" | "blockquote" | "pre" | "h1"
                        | "h2" | "h3" | "h4" | "h5" | "h6" => {
                            let wrap = self
                                .current
                                .as_ref()
                                .is_some_and(|(n, c)| *n + 1 == level && c.body.is_empty());
                            if !wrap {
                                self.flush()
                            }
                            if !matches!(tag, "div" | "section" | "article" | "blockquote") {
                                let row = self.row(level);
                                row.style = match tag {
                                    "h1" => Style::H1,
                                    "h2" => Style::H2,
                                    "h3" | "h4" | "h5" | "h6" => Style::H3,
                                    "pre" => {
                                        verbatim = true;
                                        Style::Code {
                                            language: String::new(),
                                        }
                                    }
                                    _ => Style::Body,
                                }
                            }
                            close = true;
                        }
                        "b" | "strong" => marks.bold = true,
                        "i" | "em" => marks.italic = true,
                        "s" | "del" | "strike" => marks.strike = true,
                        "mark" => marks.highlight = true,
                        "code" | "kbd" => {
                            marks = Marks {
                                code: true,
                                ..Default::default()
                            }
                        }
                        "a" => {
                            marks.href = attr("href").as_deref().and_then(web_url);
                            self.lost |= marks.href.is_none();
                        }
                        "img" => {
                            self.lost = true;
                            let alt = attr("alt")
                                .filter(|s| !s.is_empty())
                                .unwrap_or_else(|| "外部图片".into());
                            self.inline(
                                level,
                                Span::Image {
                                    asset: String::new(),
                                    alt,
                                },
                            );
                            return Ok(());
                        }
                        "br" => {
                            self.space = None;
                            self.row(level).body.0.push(Span::Break)
                        }
                        _ => self.lost = true,
                    }
                    if let Some(css) = attr("style").filter(|_| !marks.code) {
                        for (key, value) in css.split(';').filter_map(|s| s.split_once(':')) {
                            let val = value.trim().to_ascii_lowercase();
                            match key.trim().to_ascii_lowercase().as_str() {
                                "font-weight"
                                    if val == "bold"
                                        || val.parse::<u16>().is_ok_and(|n| n >= 600) =>
                                {
                                    marks.bold = true
                                }
                                "font-style" if val == "italic" => marks.italic = true,
                                "text-decoration" | "text-decoration-line"
                                    if val.contains("line-through") =>
                                {
                                    marks.strike = true
                                }
                                "background-color" if val != "transparent" => {
                                    marks.highlight = true
                                }
                                _ => self.lost = true,
                            }
                        }
                    }
                } else if tag == "br" {
                    self.row(level).body.0.push(Span::Break)
                }
            }
            _ => {}
        }
        for child in node.children.borrow().iter() {
            self.visit(child, children_level, marks.clone(), depth + 1, verbatim)?
        }
        if close {
            self.flush()
        }
        Ok(())
    }
}
pub fn read(input: &str) -> Result<(Forest, bool)> {
    if input.len() > 4 * 1024 * 1024 {
        return Err(Error::Range);
    }
    let doc = parse_document(RcDom::default(), Default::default()).one(input);
    let mut reader = Reader::default();
    reader.visit(&doc.document, 0, Marks::default(), 0, false)?;
    reader.flush();
    if reader.rows.is_empty() {
        return Err(Error::NoChange);
    }
    Ok((
        Forest {
            source: None,
            rows: reader.rows,
        },
        reader.lost,
    ))
}
