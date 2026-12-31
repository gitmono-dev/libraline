use crate::{id::Pool, *};
use std::collections::BTreeMap;

use unicode_segmentation::UnicodeSegmentation;

// Coordinates survive resegmentation. Text uses UTF-8 bytes, atoms occupy
// one opaque unit. A gap inside a newly joined grapheme snaps to its end.
fn offsets(body: &Body) -> Vec<usize> {
    let mut result = vec![0];
    let mut n = 0;
    for span in &body.0 {
        if let Span::Text(text, _) = span {
            for g in text.graphemes(true) {
                n += g.len();
                result.push(n)
            }
        } else {
            n += 1;
            result.push(n)
        }
    }
    result
}
fn gap(offsets: &[usize], at: usize) -> usize {
    offsets.partition_point(|&v| v < at).min(offsets.len() - 1)
}
fn byte(offsets: &[usize], i: usize) -> usize {
    offsets[i.min(offsets.len() - 1)]
}
#[derive(Clone, Debug)]
pub(crate) enum Map {
    Split(Id, usize, Id),
    Join {
        left: Id,
        right: Id,
        a: Vec<usize>,
        b: Vec<usize>,
        joined: Vec<usize>,
    },
    Replace {
        block: Id,
        at: usize,
        before: Vec<usize>,
        after: Vec<usize>,
        removed: usize,
        inserted: usize,
    },
}
impl Map {
    pub fn apply(&self, p: &mut Point, inverse: bool) {
        match self {
            Self::Split(a, n, b) if !inverse && p.block == *a && p.gap > *n => {
                p.block = *b;
                p.gap -= n
            }
            Self::Split(a, n, b) if inverse && p.block == *b => {
                p.block = *a;
                p.gap += n
            }
            Self::Join {
                left,
                right,
                a,
                b,
                joined,
            } => {
                let cut = a[a.len() - 1];
                if inverse && p.block == *left {
                    let i = byte(joined, p.gap);
                    if i > cut {
                        *p = Point::new(*right, gap(b, i - cut))
                    } else {
                        p.gap = gap(a, i)
                    }
                } else if !inverse && p.block == *right {
                    *p = Point::new(*left, gap(joined, cut + byte(b, p.gap)));
                } else if !inverse && p.block == *left {
                    p.gap = gap(joined, byte(a, p.gap))
                }
            }
            Self::Replace {
                block,
                at,
                before,
                after,
                removed,
                inserted,
            } if *block == p.block => {
                let (src, dst, from, to) = if inverse {
                    (after, before, *inserted, *removed)
                } else {
                    (before, after, *removed, *inserted)
                };
                let i = byte(src, p.gap);
                let target = if i <= *at {
                    i
                } else if i >= at + from {
                    i - from + to
                } else {
                    i.min(at + to)
                };
                p.gap = gap(dst, target);
            }
            _ => {}
        }
    }
}
impl Document {
    fn row(&mut self, id: Id) -> Result<&mut Block> {
        let i = self.index(id)?;
        Ok(Arc::make_mut(&mut self.blocks[i]))
    }
    fn slot(&self, slot: Slot) -> Result<(usize, usize)> {
        let (range, depth) = match slot.parent {
            Some(parent) => {
                let r = self.subtree(parent)?;
                (r.start + 1..r.end, self.blocks[r.start].depth + 1)
            }
            None => (0..self.blocks.len(), 0),
        };
        let end = range.end;
        let mut n = 0;
        for i in range {
            if self.blocks[i].depth == depth {
                if n == slot.index {
                    return Ok((i, depth));
                }
                n += 1;
            }
        }
        if slot.index == n {
            Ok((end, depth))
        } else {
            Err(Error::Range)
        }
    }
    fn shift(&mut self, id: Id, out: bool) -> Result<()> {
        let r = self.subtree(id)?;
        let depth = self.blocks[r.start].depth;
        if out {
            let parent = self.parent(id)?.ok_or(Error::Structure)?;
            let end = self.subtree(parent)?.end;
            for b in &mut self.blocks[r.clone()] {
                Arc::make_mut(b).depth -= 1
            }
            self.blocks[r.start..end].rotate_left(r.len());
        } else {
            if r.start == 0 || self.blocks[r.start - 1].depth < depth {
                return Err(Error::Structure);
            }
            for b in &mut self.blocks[r] {
                Arc::make_mut(b).depth += 1
            }
        }
        Ok(())
    }
    fn relocate(&mut self, id: Id, slot: Slot, copy: bool, pool: &mut Pool) -> Result<()> {
        let r = self.subtree(id)?;
        let mut rows: Vec<_> = if copy {
            self.blocks[r].to_vec()
        } else {
            self.blocks.drain(r).collect()
        };
        // A parent inside a moved subtree is no longer resolvable.
        let (at, depth) = self.slot(slot)?;
        let base = rows[0].depth;
        let mut ids = BTreeMap::new();
        if copy {
            for row in &rows {
                ids.insert(row.id, pool.next()?);
            }
        }
        for row in &mut rows {
            let b = Arc::make_mut(row);
            b.depth = b.depth - base + depth;
            if copy {
                b.id = ids[&b.id];
                for span in &mut b.content.body.0 {
                    if let Span::Reference {
                        document, block, ..
                    } = span
                        && *document == self.id
                        && let Some(target) = ids.get(block)
                    {
                        *block = *target;
                    }
                }
            }
        }
        self.blocks.splice(at..at, rows);
        Ok(())
    }
    pub(crate) fn apply(
        &mut self,
        edit: Edit,
        pool: &mut Pool,
        maps: &mut Vec<Map>,
    ) -> Result<Option<Point>> {
        match edit {
            Edit::UpdateExcerpt(id, content) => {
                if !matches!(self.block(id)?.content.kind, Kind::ExcerptV1(_))
                    || !matches!(content.kind, Kind::ExcerptV1(_))
                {
                    return Err(Error::Structure);
                }
                let n = self.block(id)?.content.body.len();
                let point =
                    self.apply(Edit::Replace(id, 0..n, content.body.clone()), pool, maps)?;
                self.row(id)?.content = content;
                return Ok(point);
            }
            Edit::Rename(t) => self.title = t,
            Edit::Insert(slot, mut content) => {
                let (i, depth) = self.slot(slot)?;
                let id = pool.next()?;
                content.body.normalize();
                self.blocks
                    .insert(i, Arc::new(Block { id, depth, content }));
                return Ok(Some(Point::new(id, 0)));
            }
            Edit::Paste(slot, source, rows) => {
                let (at, depth) = self.slot(slot)?;
                let mut ids = BTreeMap::new();
                let mut fresh = Vec::with_capacity(rows.len());
                let mut max = 0;
                for (old, level, mut content) in rows {
                    if level > max {
                        return Err(Error::Structure);
                    }
                    max = level + 1;
                    let id = pool.next()?;
                    if let Some(old) = old
                        && ids.insert(old, id).is_some()
                    {
                        return Err(Error::Duplicate);
                    }
                    content.body.normalize();
                    fresh.push(Block {
                        id,
                        depth: depth + level,
                        content,
                    });
                }
                for b in &mut fresh {
                    for span in &mut b.content.body.0 {
                        if let Span::Reference {
                            document, block, ..
                        } = span
                            && Some(*document) == source
                            && let Some(target) = ids.get(block)
                        {
                            *document = self.id;
                            *block = *target;
                        }
                    }
                }
                let last = fresh.last().ok_or(Error::NoChange)?;
                let caret = Point::new(last.id, last.content.body.len());
                self.blocks.splice(at..at, fresh.into_iter().map(Arc::new));
                return Ok(Some(caret));
            }
            Edit::DeleteForest(first, last) => {
                let start = self.index(first)?;
                let end = self.index(last)? + 1;
                let depth = self.blocks[start].depth;
                if end <= start
                    || self.blocks[start..end].iter().any(|b| b.depth < depth)
                    || self.blocks.get(end).is_some_and(|b| b.depth > depth)
                {
                    return Err(Error::Structure);
                }
                self.blocks.drain(start..end);
            }
            Edit::Delete(id) => {
                let range = self.subtree(id)?;
                self.blocks.drain(range);
            }
            Edit::Move(id, slot) => self.relocate(id, slot, false, pool)?,
            Edit::Copy(id, slot) => self.relocate(id, slot, true, pool)?,
            Edit::Indent(id) => self.shift(id, false)?,
            Edit::Outdent(id) => self.shift(id, true)?,
            Edit::Split(Point { block, gap }) => {
                let r = self.subtree(block)?;
                let mut b = (*self.blocks[r.start]).clone();
                let len = b.content.body.len();
                if gap > len {
                    return Err(Error::Range);
                }
                let front = gap == 0 && len != 0;
                let id = pool.next()?;
                b.id = id;
                if front || gap == len {
                    b.content = Content::default()
                } else {
                    self.row(block)?.content.body = b.content.body.slice(0..gap)?;
                    b.content.body = b.content.body.slice(gap..len)?;
                    maps.push(Map::Split(block, gap, id));
                }
                self.blocks
                    .insert(if front { r.start } else { r.end }, Arc::new(b));
                return Ok(Some(Point::new(id, 0)));
            }
            Edit::Merge(id) => {
                let i = self.index(id)?;
                let d = self.blocks[i].depth;
                let j = (0..i)
                    .rev()
                    .find(|&k| self.blocks[k].depth <= d)
                    .ok_or(Error::Structure)?;
                if self.blocks[j].depth != d
                    || [i, j]
                        .iter()
                        .any(|&k| self.blocks[k].content.kind != Kind::Paragraph)
                    || self.blocks[i].content.style != self.blocks[j].content.style
                {
                    return Err(Error::Structure);
                }
                let right = self.blocks.remove(i);
                let left = Arc::make_mut(&mut self.blocks[j]);
                let body = &mut left.content.body;
                let a = offsets(body);
                let b = offsets(&right.content.body);
                body.0.extend(right.content.body.0.iter().cloned());
                body.normalize();
                let joined = offsets(body);
                let gap = gap(&joined, a[a.len() - 1]);
                maps.push(Map::Join {
                    left: left.id,
                    right: id,
                    a,
                    b,
                    joined,
                });
                return Ok(Some(Point::new(left.id, gap)));
            }
            Edit::Replace(id, r, new) => {
                let body = &mut self.row(id)?.content.body;
                if r.start > r.end {
                    return Err(Error::Range);
                }
                let mut merged = body.slice(0..r.start)?;
                let suffix = body.slice(r.end..body.len())?;
                let before = offsets(body);
                let at = before[r.start];
                let removed = before[r.end] - at;
                let inserted = *offsets(&new).last().unwrap();
                merged.0.extend(new.0);
                merged.0.extend(suffix.0);
                merged.normalize();
                let after = offsets(&merged);
                let gap = gap(&after, at + inserted);
                maps.push(Map::Replace {
                    block: id,
                    at,
                    before,
                    after,
                    removed,
                    inserted,
                });
                *body = merged;
                return Ok(Some(Point::new(id, gap)));
            }
            Edit::SetKind(id, k) => self.row(id)?.content.kind = k,
            Edit::Format(selection, format) => self.format(selection, format)?,
            Edit::SetStyle(id, k) => self.row(id)?.content.style = k,
            Edit::Toggle(id) => {
                if let Kind::Task { done } = &mut self.row(id)?.content.kind {
                    *done = !*done
                } else {
                    return Err(Error::Structure);
                }
            }
        }
        Ok(None)
    }
}
