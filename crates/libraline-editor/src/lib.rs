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
