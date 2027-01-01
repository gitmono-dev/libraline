//! Outline commands between native text input and the revisioned workspace.
pub mod html;
use libraline_core::*;
use std::collections::BTreeSet;
use unicode_segmentation::UnicodeSegmentation;

pub fn visible(doc: &Document, folded: &BTreeSet<Id>, root: Option<Id>) -> Vec<Id> {
    let range = root
        .and_then(|id| doc.subtree(id).ok())
        .unwrap_or(0..doc.blocks.len());
    let mut hidden = usize::MAX;
    doc.blocks[range]
        .iter()
        .filter_map(|b| {
            if b.depth >= hidden {
                return None;
            }
            hidden = if folded.contains(&b.id) {
                b.depth + 1
            } else {
                usize::MAX
            };
            Some(b.id)
        })
        .collect()
}
pub fn sibling(doc: &Document, id: Id) -> Result<Slot> {
    let parent = doc.parent(id)?;
    let i = doc.index(id)?;
    let depth = doc.blocks[i].depth;
    let index = doc.blocks[..i]
        .iter()
        .rev()
        .take_while(|b| b.depth >= depth)
        .filter(|b| b.depth == depth)
        .count();
    Ok(Slot { parent, index })
}
pub fn move_by(doc: &Document, id: Id, down: bool) -> Result<Edit> {
    let mut slot = sibling(doc, id)?;
    slot.index = slot
        .index
        .checked_add_signed(if down { 1 } else { -1 })
        .ok_or(Error::Structure)?;
    Ok(Edit::Move(id, slot))
}
pub fn ordered(doc: &Document, s: Selection) -> Result<(Point, Point)> {
    let key = |p: Point| -> Result<_> { Ok((doc.index(p.block)?, p.gap)) };
    Ok(if key(s.anchor)? <= key(s.focus)? {
        (s.anchor, s.focus)
    } else {
        (s.focus, s.anchor)
    })
}
pub fn text_body(s: &str) -> Body {
    let mut out = Body::default();
    for (i, line) in s.split('\n').enumerate() {
        if i != 0 {
            out.0.push(Span::Break)
        }
        out.0.extend(Body::from(line).0)
    }
    out
}
/// Prefer the actual selection on repetitive text. Fall back to a bounded
/// grapheme diff for composition, autocorrection and forward/backward deletes.
pub fn change(id: Id, before: &str, after: &str, sel: Option<Selection>) -> Edit {
    let a: Vec<_> = before.graphemes(true).collect();
    let b: Vec<_> = after.graphemes(true).collect();
    let mut start = a.iter().zip(&b).take_while(|(x, y)| x == y).count();
    let mut tail = a[start..]
        .iter()
        .rev()
        .zip(b[start..].iter().rev())
        .take_while(|(x, y)| x == y)
        .count();
    if let Some(Selection {
        anchor: p,
        focus: q,
    }) = sel
        && p.block == id
        && q.block == id
    {
        let left = p.gap.min(q.gap);
        let right = p.gap.max(q.gap);
        // A combining mark or joiner may change the grapheme count on
        // either side. Preserve the original bytes in their existing runs.
        if right <= a.len() {
            let head = a[..left].iter().map(|s| s.len()).sum::<usize>();
            let suffix = a[right..].iter().map(|s| s.len()).sum::<usize>();
            if let Some(insert) = after
                .strip_prefix(&before[..head])
                .and_then(|s| s.strip_suffix(&before[before.len() - suffix..]))
            {
                return Edit::Replace(id, left..right, text_body(insert));
            }
        }
        if left == right && right <= a.len() && a.len() > b.len() {
            let removed = a.len() - b.len();
            if right >= removed && right - removed <= start && a[right..] == b[right - removed..] {
                start = right - removed;
                tail = a.len() - right;
            }
        }
    }
    Edit::Replace(
        id,
        start..a.len() - tail,
        text_body(&b[start..b.len() - tail].concat()),
    )
}

#[derive(Clone, Debug)]
pub struct Forest {
    pub source: Option<Id>,
    pub rows: Vec<(Option<Id>, usize, Content)>,
}
impl Forest {
    pub fn copy(doc: &Document, s: Selection) -> Result<Self> {
        let (a, b) = ordered(doc, s)?;
        let start = doc.index(a.block)?;
        let end = doc.index(b.block)?;
        let mut rows = vec![];
        let mut stack = vec![];
        for row in &doc.blocks[start..=end] {
            while stack.last().is_some_and(|n| *n >= row.depth) {
                stack.pop();
            }
            let mut c = row.content.clone();
            let from = if row.id == a.block { a.gap } else { 0 };
            let to = if row.id == b.block {
                b.gap
            } else {
                c.body.len()
            };
            c.body = c.body.slice(from..to)?;
            rows.push((Some(row.id), stack.len(), c));
            stack.push(row.depth);
        }
        Ok(Self {
            source: Some(doc.id),
            rows,
        })
    }
    pub fn plain(text: &str) -> Self {
        let mut max = 0;
        let rows = text
            .replace("\r\n", "\n")
            .replace('\r', "\n")
            .split('\n')
            .map(|line| {
                let prefix = line.len() - line.trim_start_matches([' ', '\t']).len();
                let cols = line[..prefix]
                    .bytes()
                    .map(|c| if c == b'\t' { 4 } else { 1 })
                    .sum::<usize>();
                let depth = (cols / 4).min(max);
                max = depth + 1;
                let content = if depth > 0 { &line[prefix..] } else { line };
                (None, depth, Content::from(content))
            })
            .collect();
        Self { source: None, rows }
    }
    pub fn text(&self) -> String {
        self.rows
            .iter()
            .map(|(_, n, c)| {
                format!(
                    "{}{}",
                    "    ".repeat(*n),
                    c.body
                        .0
                        .iter()
                        .map(|s| match s {
                            Span::Page { document, label } if label.is_empty() =>
                                format!("[[{document}]]"),
                            Span::Reference { block, label, .. } if label.is_empty() =>
                                format!("(({block}))"),
                            _ => s.label().to_owned(),
                        })
                        .collect::<String>()
                )
            })
            .collect::<Vec<_>>()
            .join("\n")
    }
    pub fn paste(self, doc: &Document, s: Selection) -> Result<Vec<Edit>> {
        let (a, b) = ordered(doc, s)?;
        let row = doc.block(a.block)?;
        let mut slot = sibling(doc, a.block)?;
        let mut edits = vec![];
        if a.block != b.block {
            // Do not consume unselected descendants or change the parent of
            // either surviving boundary. Keep partial rows under their IDs.
            let last = doc.block(b.block)?;
            let i = doc.index(a.block)?;
            let j = doc.index(b.block)?;
            if a.gap > row.content.body.len() || b.gap > last.content.body.len() {
                return Err(Error::Range);
            }
            let keep_left = a.gap != 0;
            let keep_right = b.gap < last.content.body.len() || doc.subtree(b.block)?.len() > 1;
            if keep_right && doc.parent(b.block)? != slot.parent {
                return Err(Error::Structure);
            }
            if keep_left {
                slot.index += 1;
                edits.push(Edit::Replace(
                    a.block,
                    a.gap..row.content.body.len(),
                    Body::default(),
                ));
            }
            if keep_right {
                edits.push(Edit::Replace(b.block, 0..b.gap, Body::default()))
            }
            let start = i + usize::from(keep_left);
            let end = j + usize::from(!keep_right);
            if start < end {
                edits.push(Edit::DeleteForest(
                    doc.blocks[start].id,
                    doc.blocks[end - 1].id,
                ));
            }
            edits.push(Edit::Paste(slot, self.source, self.rows));
            return Ok(edits);
        }
        if a.gap == 0
            && b.gap == row.content.body.len()
            && doc.subtree(a.block)?.len() == 1
            && (a != b || row.content == Content::default())
        {
            edits.push(Edit::Delete(a.block));
        } else {
            if a.gap != b.gap {
                edits.push(Edit::Replace(a.block, a.gap..b.gap, Body::default()))
            }
            if a.gap != 0 {
                slot.index += 1;
                if b.gap < row.content.body.len() {
                    edits.push(Edit::Split(a));
                }
            }
        }
        edits.push(Edit::Paste(slot, self.source, self.rows));
        Ok(edits)
    }
}

/// Session-only identity: retain neither the contents nor access decisions.
pub struct Template {
    lineage: std::sync::Weak<()>,
    parent: Id,
    rows: Vec<std::sync::Weak<Block>>,
}
impl Template {
    fn validate_paragraph(content: &Content, graph: &graph::Graph<'_>) -> Result<()> {
        if !matches!(content.kind, Kind::Paragraph) || content.style != Style::Body {
            return Err(Error::Structure);
        }
        for span in &content.body.0 {
            match span {
                Span::Image { .. } | Span::Formula(_) => return Err(Error::Structure),
                Span::Text(_, m)
                    if m.href
                        .as_ref()
                        .is_some_and(|href| html::web_url(href).is_none()) =>
                {
                    return Err(Error::Range);
                }
                _ => {}
            }
            if graph::Target::of(span).is_some_and(|target| !graph.exists(target)) {
                return Err(Error::Missing);
            }
        }
        Ok(())
    }
    pub fn alive(&self) -> bool {
        self.lineage.strong_count() != 0
    }
    pub fn capture(
        session: &Session,
        parent: Id,
        protected: &BTreeSet<Id>,
        graph: &graph::Graph<'_>,
    ) -> Result<Self> {
        let doc = session.doc();
        let source = &doc.blocks[doc.subtree(parent)?];
        if !(2..=101).contains(&source.len()) {
            return Err(Error::Range);
        }
        let mut bytes = 0usize;
        let mut has_content = false;
        for (index, row) in source.iter().enumerate() {
            let content = &row.content;
            if protected.contains(&row.id) {
                return Err(Error::Structure);
            }
            Self::validate_paragraph(content, graph)?;
            for span in &content.body.0 {
                if index != 0 {
                    has_content |=
                        graph::Target::of(span).is_some() || !span.label().trim().is_empty();
                    bytes = bytes
                        .checked_add(span.label().len())
                        .ok_or(Error::Overflow)?;
                    if bytes > 65536 {
                        return Err(Error::Range);
                    }
                }
            }
        }
        if !has_content || Self::name(doc, parent)?.trim().is_empty() {
            return Err(Error::Range);
        }
        Ok(Self {
            lineage: session.lineage(),
            parent,
            rows: source.iter().map(std::sync::Arc::downgrade).collect(),
        })
    }
    fn name(doc: &Document, id: Id) -> Result<String> {
        Ok(doc
            .block(id)?
            .content
            .body
            .0
            .iter()
            .map(Span::label)
            .collect())
    }
    pub fn current_name(&self, session: &Session) -> Result<String> {
        if !self.lineage.ptr_eq(&session.lineage()) {
            return Err(Error::Stale);
        }
        let doc = session.doc();
        let rows = &doc.blocks[doc.subtree(self.parent)?];
        if rows.len() != self.rows.len()
            || rows
                .iter()
                .zip(&self.rows)
                .any(|(row, old)| !old.ptr_eq(&std::sync::Arc::downgrade(row)))
        {
            return Err(Error::Stale);
        }
        Self::name(doc, self.parent)
    }
    pub fn insertion(
        &self,
        session: &Session,
        destination: Id,
        protected: &BTreeSet<Id>,
        graph: &graph::Graph<'_>,
    ) -> Result<Edit> {
        self.current_name(session)?;
        Self::capture(session, self.parent, protected, graph)?;
        let doc = session.doc();
        let source = doc.subtree(self.parent)?;
        let dest = doc.block(destination)?;
        if source.contains(&doc.index(destination)?) || protected.contains(&destination) {
            return Err(Error::Structure);
        }
        Self::validate_paragraph(&dest.content, graph)?;
        let mut slot = sibling(doc, destination)?;
        slot.index += 1;
        let base = doc.blocks[source.start].depth + 1;
        let rows = doc.blocks[source.start + 1..source.end]
            .iter()
            .map(|row| (Some(row.id), row.depth - base, row.content.clone()))
            .collect();
        Ok(Edit::Paste(slot, Some(doc.id), rows))
    }
}

#[cfg(test)]
mod template_checks {
    use super::*;
    fn sample(rows: Vec<(Option<Id>, usize, Content)>) -> (Workspace, ViewId) {
        let mut w = Workspace::default();
        let page = w.create("Template").unwrap();
        let view = w.open(page).unwrap();
        let mut all = vec![(None, 0, Content::from("Parent"))];
        all.extend(rows);
        all.push((None, 0, Content::from("Destination")));
        w.edit(view, 0, vec![Edit::Paste(Slot::default(), None, all)])
            .unwrap();
        (w, view)
    }
    #[test]
    fn template_boundaries() {
        let valid = |rows| {
            let (w, v) = sample(rows);
            let s = w.session(v).unwrap();
            Template::capture(
                s,
                s.doc().blocks[0].id,
                &Default::default(),
                &graph::Graph::new(w.documents()),
            )
            .is_ok()
        };
        assert!(!valid(vec![]));
        assert!(!valid(vec![
            (None, 1, Content::default()),
            (None, 2, Content::from(" 　"))
        ]));
        assert!(valid(vec![(None, 1, Content::from("A")); 100]));
        assert!(!valid(vec![(None, 1, Content::from("A")); 101]));
        let full = Content::from("🪐".repeat(1024).as_str());
        assert!(valid(vec![(None, 1, full.clone()); 16]));
        assert!(!valid(vec![(None, 1, full); 17]));
        for content in [
            Content {
                kind: Kind::Task { done: false },
                ..Default::default()
            },
            Content {
                kind: Kind::Decision,
                ..Default::default()
            },
            Content {
                style: Style::H1,
                ..Default::default()
            },
            Content {
                body: Body(vec![Span::Image {
                    asset: "test".into(),
                    alt: "".into(),
                }]),
                ..Default::default()
            },
            Content {
                body: Body(vec![Span::Formula("x".into())]),
                ..Default::default()
            },
            Content {
                body: Body(vec![Span::Text(
                    "link".into(),
                    Marks {
                        href: Some("file:///local".into()),
                        ..Default::default()
                    },
                )]),
                ..Default::default()
            },
        ] {
            assert!(!valid(vec![(None, 1, content.clone())]));
            let (w, v) = sample(vec![(None, 1, Content::from("Text")), (None, 0, content)]);
            let s = w.session(v).unwrap();
            let graph = graph::Graph::new(w.documents());
            let protected = BTreeSet::new();
            let t = Template::capture(s, s.doc().blocks[0].id, &protected, &graph).unwrap();
            assert!(
                t.insertion(s, s.doc().blocks[2].id, &protected, &graph)
                    .is_err()
            );
        }
    }
    #[test]
    fn template_revalidates_and_nests() {
        let (mut w, v) = sample(vec![
            (None, 1, Content::from("One")),
            (None, 2, Content::from("Two")),
        ]);
        let s = w.session(v).unwrap();
        let d = s.doc().clone();
        let rows = &d.blocks;
        let graph = graph::Graph::new(w.documents());
        let blocked = BTreeSet::from([rows[2].id]);
        assert!(Template::capture(s, rows[0].id, &blocked, &graph).is_err());
        let t = Template::capture(s, rows[0].id, &Default::default(), &graph).unwrap();
        let dest = rows[3].id;
        assert!(t.insertion(s, dest, &blocked, &graph).is_err());
        let (other, view) = sample(vec![(None, 1, Content::from("One"))]);
        assert!(t.current_name(other.session(view).unwrap()).is_err());
        assert_eq!(&d, w.session(v).unwrap().doc());
        let op = t.insertion(s, dest, &Default::default(), &graph).unwrap();
        w.edit(v, d.revision, vec![op]).unwrap();
        let s = w.session(v).unwrap();
        assert_eq!(
            s.doc().blocks.iter().map(|b| b.depth).collect::<Vec<_>>(),
            [0, 1, 2, 0, 0, 1]
        );
        let id = s.doc().blocks[5].id;
        w.edit(
            v,
            s.doc().revision,
            vec![Edit::Replace(
                rows[1].id,
                0..0,
                Body(vec![graph::Target::row(d.id, id).span("External".into())]),
            )],
        )
        .unwrap();
        let s = w.session(v).unwrap();
        assert!(t.current_name(s).is_err());
        let t = Template::capture(
            s,
            rows[0].id,
            &Default::default(),
            &graph::Graph::new(w.documents()),
        )
        .unwrap();
        w.edit(v, s.doc().revision, vec![Edit::Delete(id)]).unwrap();
        assert!(
            t.insertion(
                w.session(v).unwrap(),
                dest,
                &Default::default(),
                &graph::Graph::new(w.documents())
            )
            .is_err()
        );
    }
}
