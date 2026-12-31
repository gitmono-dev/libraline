//! Proof of the structural edits in a frozen save. Text and view history stay
//! in the editor. Only the writer advances committed versions.
use crate::{Document, Error, Id, Result, Session};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

type Row = (Id, usize);

fn rows(doc: &Document) -> Vec<Row> {
    doc.blocks.iter().map(|b| (b.id, b.depth)).collect()
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub(crate) struct Delta {
    from: usize,
    removed: Vec<Row>,
    // Position in the remaining sequence, after removing the source.
    to: usize,
    inserted: Vec<Row>,
}

impl Delta {
    pub(crate) fn between(
        old: &Document,
        new: &Document,
        moved: Option<Id>,
    ) -> Result<Option<Self>> {
        if let Some(id) = moved {
            let a = old.subtree(id)?;
            let b = new.subtree(id)?;
            if a == b && old.blocks[a.start].depth == new.blocks[b.start].depth {
                return Ok(None);
            }
            let range = |doc: &Document, r: std::ops::Range<usize>| {
                doc.blocks[r].iter().map(|b| (b.id, b.depth)).collect()
            };
            return Ok(Some(Self {
                from: a.start,
                to: b.start,
                removed: range(old, a),
                inserted: range(new, b),
            }));
        }
        if old.blocks.len() == new.blocks.len() {
            return Ok(None);
        }
        // All remaining structural commands insert or remove a contiguous run.
        // Merge may also reparent the following rows without changing depth.
        let at = old
            .blocks
            .iter()
            .zip(&new.blocks)
            .take_while(|(a, b)| a.id == b.id)
            .count();
        let extra = |a: &Document, b: &Document| {
            a.blocks
                .iter()
                .skip(at)
                .take(a.blocks.len().saturating_sub(b.blocks.len()))
                .map(|r| (r.id, r.depth))
                .collect()
        };
        Ok(Some(Self {
            from: at,
            to: at,
            removed: extra(old, new),
            inserted: extra(new, old),
        }))
    }

    pub(crate) fn inverse(&self) -> Self {
        Self {
            from: self.to,
            removed: self.inserted.clone(),
            to: self.from,
            inserted: self.removed.clone(),
        }
    }

    fn replay(&self, tree: &mut Vec<Row>) -> Result<()> {
        let end = self
            .from
            .checked_add(self.removed.len())
            .ok_or(Error::Overflow)?;
        if tree.get(self.from..end) != Some(self.removed.as_slice()) {
            return Err(Error::Stale);
        }
        let moving = !self.removed.is_empty() && !self.inserted.is_empty();
        if moving {
            let a = self.removed[0].1;
            let b = self.inserted[0].1;
            if self.removed.len() != self.inserted.len()
                || tree.get(end).is_some_and(|r| r.1 > a)
                || self
                    .removed
                    .iter()
                    .zip(&self.inserted)
                    .enumerate()
                    .any(|(i, (x, y))| {
                        x.0 != y.0
                            || (i != 0 && (x.1 <= a || y.1 <= b))
                            || x.1.checked_sub(a) != y.1.checked_sub(b)
                    })
            {
                return Err(Error::Structure);
            }
        } else if self.from != self.to || self.removed == self.inserted {
            return Err(Error::Structure);
        }
        tree.drain(self.from..end);
        if self.to > tree.len()
            || (moving && tree.get(self.to).is_some_and(|r| r.1 > self.inserted[0].1))
        {
            return Err(Error::Structure);
        }
        tree.splice(self.to..self.to, self.inserted.iter().copied());
        Ok(())
    }
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct Prefix {
    document: Id,
    base: Option<u64>,
    through: u64,
    // A round trip can disappear without changing the final tree. Retain
    // the original operation count independently of the serialized list.
    count: usize,
    changes: Vec<(u64, Delta)>,
}

impl Session {
    /// Freeze together with doc().clone() under the same immutable borrow.
    pub fn prefix(&self) -> Prefix {
        Prefix {
            document: self.doc().id,
            base: self.saved_revision(),
            through: self.doc().revision,
            count: self.pending.len(),
            changes: self.pending.clone(),
        }
    }
}

#[derive(Debug, Clone, Eq, PartialEq, Serialize, Deserialize)]
pub struct Versions {
    document: Id,
    body: Option<u64>,
    tree: u64,
    #[serde(default)]
    dependencies: Vec<(Id, crate::collaboration::Vector)>,
    blocks: BTreeMap<Id, u64>,
    children: BTreeMap<Id, u64>,
}

#[derive(Default)]
struct Layout {
    parents: BTreeMap<Id, Id>,
    children: BTreeMap<Id, Vec<Id>>,
}

impl Layout {
    fn parse(document: Id, tree: &[Row]) -> Result<Self> {
        let mut layout = Self::default();
        let mut path = vec![document];
        for &(id, depth) in tree {
            let parent = *path.get(depth).ok_or(Error::Structure)?;
            if id == document || layout.parents.insert(id, parent).is_some() {
                return Err(Error::Duplicate);
            }
            path.truncate(depth + 1);
            path.push(id);
            layout.children.entry(parent).or_default().push(id);
        }
        Ok(layout)
    }
}

fn advance(table: &mut BTreeMap<Id, u64>, ids: BTreeSet<Id>) -> Result<()> {
    for id in ids {
        let rev = table.entry(id).or_default();
        *rev = rev.checked_add(1).ok_or(Error::Overflow)?;
    }
    Ok(())
}

impl Versions {
    pub fn empty(document: Id) -> Self {
        Self {
            document,
            body: None,
            tree: 0,
            dependencies: vec![],
            blocks: BTreeMap::new(),
            children: BTreeMap::new(),
        }
    }

    /// Migration starts an explicit baseline, without fabricating old edits.
    pub fn baseline(doc: &Document) -> Result<Self> {
        doc.validate()?;
        let layout = Layout::parse(doc.id, &rows(doc))?;
        Ok(Self {
            document: doc.id,
            body: Some(doc.revision),
            tree: 1,
            dependencies: vec![],
            blocks: layout.parents.keys().map(|id| (*id, 1)).collect(),
            children: layout.children.keys().map(|id| (*id, 1)).collect(),
        })
    }

    pub fn body(&self) -> Option<u64> {
        self.body
    }
    pub fn tree(&self) -> u64 {
        self.tree
    }
    /// Includes tombstones. Use the matching document to check liveness.
    pub fn block(&self, id: Id) -> Option<u64> {
        self.blocks.get(&id).copied()
    }
    pub fn children(&self, parent: Id) -> u64 {
        self.children.get(&parent).copied().unwrap_or(0)
    }

    /// Strict saved-body CAS also guards every parent sequence. Replay against
    /// the writer's own snapshot, never against a client-supplied tree head.
    pub fn next(&self, old: Option<&Document>, doc: &Document, prefix: &Prefix) -> Result<Self> {
        if doc.id != self.document
            || prefix.document != doc.id
            || prefix.through != doc.revision
            || self.body != prefix.base
            || self.body != old.map(|d| d.revision)
            || old.is_some_and(|d| d.id != doc.id || d.revision >= doc.revision)
        {
            return Err(Error::Stale);
        }
        doc.validate()?;
        if prefix.count != prefix.changes.len() {
            return Err(Error::Structure);
        }
        let mut tree = old.map(rows).unwrap_or_default();
        let mut layout = Layout::parse(doc.id, &tree)?;
        let mut touched = BTreeSet::new();
        let mut parents = BTreeSet::new();
        let mut previous = prefix.base.unwrap_or(0);
        for (rev, delta) in &prefix.changes {
            if *rev <= prefix.base.unwrap_or(0) || *rev < previous || *rev > prefix.through {
                return Err(Error::Stale);
            }
            previous = *rev;
            delta.replay(&mut tree)?;
            let after = Layout::parse(doc.id, &tree)?;
            touched.extend(delta.removed.iter().chain(&delta.inserted).map(|r| r.0));
            let mut reparented = BTreeSet::new();
            for &(id, _) in &tree {
                let parent = after.parents[&id];
                if layout.parents.get(&id) != Some(&parent) || reparented.contains(&parent) {
                    reparented.insert(id);
                }
            }
            touched.extend(reparented);
            for key in layout.children.keys().chain(after.children.keys()) {
                if layout.children.get(key) != after.children.get(key) {
                    parents.insert(*key);
                }
            }
            layout = after;
        }
        if tree != rows(doc) {
            return Err(Error::Structure);
        }
        let prior: BTreeMap<_, _> = old
            .into_iter()
            .flat_map(|d| &d.blocks)
            .map(|b| (b.id, &b.content))
            .collect();
        for b in &doc.blocks {
            if prior.get(&b.id).copied() != Some(&b.content) {
                touched.insert(b.id);
            }
        }
        let mut next = self.clone();
        next.body = Some(doc.revision);
        if !prefix.changes.is_empty() {
            next.tree = next.tree.checked_add(1).ok_or(Error::Overflow)?;
        }
        advance(&mut next.blocks, touched)?;
        advance(&mut next.children, parents)?;
        next.revalidate_records();
        Ok(next)
    }
}

impl Versions {
    /// Local summary identity, never the other Note's version vector.
    pub fn register_cross(&mut self, x: &crate::memory::Cross) {
        self.blocks.insert(x.id, 1);
        self.dependencies.push((x.id, vec![(x.task, x.revision)]));
    }
    pub fn register_reply(&mut self, id: Id, grant: &crate::access::Grant) {
        let mut pins = BTreeMap::<Id, u64>::new();
        for c in &grant.clips {
            let latest = pins.entry(c.block).or_default();
            *latest = (*latest).max(c.revision);
        }
        self.dependencies.push((id, pins.into_iter().collect()));
        self.blocks.insert(id, 1);
    }
    pub fn ancestors(&self, items: &[crate::access::Clip]) -> BTreeSet<Id> {
        let mut ids = items.iter().map(|c| c.block).collect::<BTreeSet<_>>();
        for (id, pins) in self.dependencies.iter().rev() {
            if ids.contains(id) {
                ids.extend(pins.iter().map(|p| p.0))
            }
        }
        ids
    }
    // Historical context inherits sharing restrictions, but an already
    // stale draft is not a dependency on the previous task text.
    pub fn register_context(&mut self, id: Id, rev: u64, pins: BTreeSet<Id>) {
        self.blocks.insert(id, rev);
        if !pins.is_empty() {
            self.dependencies
                .push((id, pins.into_iter().map(|id| (id, 1)).collect()))
        }
    }
    pub fn register_share(&mut self, s: &crate::memory::Share, grant: &crate::access::Grant) {
        self.register_reply(s.id, grant);
        self.dependencies
            .last_mut()
            .unwrap()
            .1
            .extend([(s.decision, s.version), (s.target, s.target_rev)]);
    }
    pub fn record_revision(&mut self, id: Id, version: u64) {
        self.blocks.insert(id, version);
        self.revalidate_records();
    }
    // Approvals and replies can only refer to earlier records. Insertion order propagates
    // invalidation through successive revision rounds without disclosing pins.
    fn revalidate_records(&mut self) {
        for (id, pins) in &self.dependencies {
            if pins
                .iter()
                .any(|(key, rev)| self.blocks.get(key) != Some(rev))
            {
                self.blocks.insert(*id, u64::MAX);
            }
        }
    }
    pub fn checkbox(&mut self, old: &Document, task: Id, done: bool) -> Result<Document> {
        let mut d = old.clone();
        let index = d.index(task)?;
        if d.blocks[index].content.kind != (crate::Kind::Task { done: !done }) {
            return Err(Error::Stale);
        }
        std::sync::Arc::make_mut(&mut d.blocks[index]).content.kind = crate::Kind::Task { done };
        d.revision = d.revision.checked_add(1).ok_or(Error::Overflow)?;
        *self = self.next(
            Some(old),
            &d,
            &Prefix {
                document: d.id,
                base: Some(old.revision),
                through: d.revision,
                count: 0,
                changes: vec![],
            },
        )?;
        Ok(d)
    }
}

impl Versions {
    /// Evidence binds only to a committed block, not a proposed edit.
    pub fn check_anchor(&self, doc: &Document, anchor: crate::evidence::Anchor) -> Result<()> {
        if doc.id != self.document
            || Some(doc.revision) != self.body
            || !doc.blocks.iter().any(|b| b.id == anchor.block)
            || anchor.document != self.document
            || self.block(anchor.block) != Some(anchor.revision.get())
        {
            return Err(Error::Stale);
        }
        Ok(())
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Block, Content, Edit, Slot, System, Workspace};
    use std::sync::Arc;

    fn id(n: u8) -> Id {
        Id::encode([n; 12])
    }
    fn sample() -> Document {
        Document {
            id: id(0),
            title: "D".into(),
            revision: 7,
            blocks: [0, 1, 2, 0, 1]
                .into_iter()
                .enumerate()
                .map(|(i, depth)| {
                    Arc::new(Block {
                        id: id(i as u8 + 1),
                        depth,
                        content: Content::from("同名"),
                    })
                })
                .collect(),
        }
    }
    #[test]
    fn anchors_require_a_live_saved_block() {
        let mut d = sample();
        let v = Versions::baseline(&d).unwrap();
        let mut a = crate::evidence::Anchor {
            document: d.id,
            block: id(5),
            revision: std::num::NonZeroU64::MIN,
        };
        assert_eq!(v.check_anchor(&d, a), Ok(()));
        a.document = id(9);
        assert_eq!(v.check_anchor(&d, a), Err(Error::Stale));
        a.document = d.id;
        d.blocks.pop();
        assert_eq!(v.check_anchor(&d, a), Err(Error::Stale));
    }

    fn slot(index: usize) -> Slot {
        Slot {
            parent: None,
            index,
        }
    }
    fn restored(d: &Document) -> Workspace {
        Workspace::restore(System, vec![d.clone()], BTreeSet::new()).unwrap()
    }

    #[test]
    fn identical_swaps_keep_distinct_moved_subtrees() -> Result<()> {
        let old = sample();
        let head = Versions::baseline(&old)?;
        let mut outputs = vec![];
        for (target, dest) in [(1, 1), (4, 0)] {
            let mut workspace = restored(&old);
            let view = workspace.open(old.id)?;
            workspace.edit(view, 7, vec![Edit::Move(id(target), slot(dest))])?;
            let session = workspace.session(view)?;
            let new = session.doc();
            let frozen = serde_json::to_vec(&(new, session.prefix(), &head)).unwrap();
            let (doc, prefix, reloaded): (Document, Prefix, Versions) =
                serde_json::from_slice(&frozen).unwrap();
            let saved = reloaded.next(Some(&old), &doc, &prefix)?;
            assert_eq!(saved.body(), Some(8));
            assert_eq!(saved.children(old.id), 2);
            assert_eq!(saved.tree(), 2);
            for n in 1..=5 {
                assert_eq!(
                    saved.block(id(n)),
                    Some(if (n < 4) == (target == 1) { 2 } else { 1 })
                );
            }
            assert_eq!(saved.next(Some(&doc), &doc, &prefix), Err(Error::Stale));
            let mut missing = prefix.clone();
            missing.changes.clear();
            assert_eq!(head.next(Some(&old), &doc, &missing), Err(Error::Structure));
            outputs.push(doc);
        }
        assert_eq!(outputs[0], outputs[1]);
        Ok(())
    }

    #[test]
    fn in_flight_prefix_and_inverse_moves() -> Result<()> {
        let old = sample();
        let mut w = restored(&old);
        let left = w.open(old.id)?;
        let right = w.open(old.id)?;
        w.edit(left, 7, vec![Edit::Move(id(1), slot(1))])?;
        let first = w.session(left)?.doc().clone();
        let prefix = w.session(left)?.prefix();
        w.edit(right, 8, vec![Edit::Move(id(4), slot(1))])?;
        let all = w.session(left)?.prefix();
        assert_eq!(w.acknowledge(old.id, Some(6), 8), Err(Error::Stale));
        assert_eq!(all, w.session(left)?.prefix());
        let head = Versions::baseline(&old)?.next(Some(&old), &first, &prefix)?;
        w.acknowledge(old.id, Some(7), 8)?;
        let mut last = first;
        let mut head = head;
        for rev in 9..=11 {
            if rev > 9 {
                w.history_step(right, rev - 1, rev == 10)?;
            }
            let s = w.session(left)?;
            assert_eq!(s.saved_revision(), Some(rev - 1));
            assert!(s.dirty());
            assert_eq!(s.prefix().changes.len(), 1);
            head = head.next(Some(&last), s.doc(), &s.prefix())?;
            assert_eq!(head.block(id(3)), Some(2));
            assert_eq!(head.block(id(5)), Some(rev - 7));
            last = s.doc().clone();
            w.acknowledge(old.id, Some(rev - 1), rev)?;
        }
        assert_eq!(last.blocks, old.blocks);
        assert!(w.session(left)?.prefix().changes.is_empty());
        Ok(())
    }

    #[test]
    fn delete_restore_copy_and_text_are_local() -> Result<()> {
        let mut old = sample();
        let mut head = Versions::baseline(&old)?;
        let mut w = restored(&old);
        let v = w.open(old.id)?;
        for rev in 8..=11 {
            match rev {
                8 => w.edit(v, 7, vec![Edit::Delete(id(1))])?,
                9 => w.history_step(v, 8, true)?,
                10 => w.edit(v, 9, vec![Edit::Copy(id(1), slot(2))])?,
                _ => w.edit(v, 10, vec![Edit::Replace(id(1), 0..1, "改".into())])?,
            };
            let s = w.session(v)?;
            head = head.next(Some(&old), s.doc(), &s.prefix())?;
            assert_eq!(head.block(id(4)), Some(1));
            assert_eq!(head.block(id(1)), Some([2, 3, 3, 4][rev as usize - 8]));
            assert_eq!(head.block(id(3)), Some(if rev == 8 { 2 } else { 3 }));
            if rev >= 10 {
                for b in &s.doc().blocks[5..] {
                    assert!(s.allocated().contains(&b.id));
                    assert_eq!(head.block(b.id), Some(1));
                }
            }
            old = s.doc().clone();
            w.acknowledge(old.id, Some(rev - 1), rev)?;
        }
        assert_eq!(head.tree(), 4);
        Ok(())
    }

    #[test]
    fn reparenting_merge_and_batch_return_to_origin() -> Result<()> {
        let mut old = sample();
        let mut head = Versions::baseline(&old)?;
        let mut w = restored(&old);
        let v = w.open(old.id)?;
        w.edit(v, 7, vec![Edit::Indent(id(4)), Edit::Outdent(id(4))])?;
        assert_eq!(old.blocks, w.session(v)?.doc().blocks);
        for rev in 8..=10 {
            if rev == 9 {
                w.edit(v, 8, vec![Edit::Merge(id(4))])?;
            }
            if rev == 10 {
                w.history_step(v, 9, true)?;
            }
            let s = w.session(v)?;
            head = head.next(Some(&old), s.doc(), &s.prefix())?;
            assert_eq!(head.block(id(5)), Some(rev - 6));
            old = s.doc().clone();
            w.acknowledge(old.id, Some(rev - 1), rev)?;
        }
        Ok(())
    }

    #[test]
    fn invalid_or_overflow_cannot_partially_publish() -> Result<()> {
        let old = sample();
        let mut w = restored(&old);
        let v = w.open(old.id)?;
        let state = w.session(v)?.view(v)?.clone();
        let invalid = Slot {
            parent: Some(id(2)),
            index: 0,
        };
        assert!(
            w.edit(v, 7, vec![Edit::Delete(id(4)), Edit::Move(id(1), invalid)])
                .is_err()
        );
        assert_eq!(w.session(v)?.doc(), &old);
        assert_eq!(w.session(v)?.view(v)?, &state);
        assert!(w.session(v)?.prefix().changes.is_empty());
        w.edit(v, 7, vec![Edit::Move(id(1), slot(1))])?;
        let s = w.session(v)?;
        let mut head = Versions::baseline(&old)?;
        head.blocks.insert(id(3), u64::MAX);
        let before = head.clone();
        let view = s.view(v)?.clone();
        assert_eq!(
            head.next(Some(&old), s.doc(), &s.prefix()),
            Err(Error::Overflow)
        );
        assert_eq!(head, before);
        let mut dup = s.doc().clone();
        dup.blocks.push(dup.blocks[0].clone());
        assert_eq!(
            head.next(Some(&old), &dup, &s.prefix()),
            Err(Error::Duplicate)
        );
        assert_eq!(s.view(v)?, &view);
        assert_eq!(s.saved_revision(), Some(7));
        Ok(())
    }

    #[test]
    fn first_save_and_split_roundtrip() -> Result<()> {
        let mut w = Workspace::default();
        let doc = w.create("new")?;
        let v = w.open(doc)?;
        w.edit(v, 0, vec![Edit::Insert(slot(0), Content::from("abc"))])?;
        let root = w.session(v)?.doc().blocks[0].id;
        w.edit(v, 1, vec![Edit::Split(crate::Point::new(root, 1))])?;
        let first = w.session(v)?.doc().clone();
        let head = Versions::empty(doc).next(None, &first, &w.session(v)?.prefix())?;
        assert_eq!(head.tree(), 1);
        assert_eq!(head.block(root), Some(1));
        w.history_step(v, 2, true)?;
        w.acknowledge(doc, None, 2)?;
        let s = w.session(v)?;
        let head = head.next(Some(&first), s.doc(), &s.prefix())?;
        assert_eq!(head.block(root), Some(2));
        assert_eq!(head.block(first.blocks[1].id), Some(2));
        assert_eq!(s.doc().blocks.len(), 1);
        Ok(())
    }

    #[test]
    fn omitted_round_trip_does_not_disappear_behind_another_move() -> Result<()> {
        let old = sample();
        let head = Versions::baseline(&old)?;
        let mut w = restored(&old);
        let v = w.open(old.id)?;
        w.edit(
            v,
            7,
            vec![
                Edit::Indent(id(4)),
                Edit::Outdent(id(4)),
                Edit::Move(id(1), slot(1)),
            ],
        )?;
        let s = w.session(v)?;
        let full = s.prefix();
        let next = head.next(Some(&old), s.doc(), &full)?;
        assert_eq!(next.block(id(4)), Some(2));
        assert_eq!(next.block(id(5)), Some(2));
        let mut json = serde_json::to_value(&full).unwrap();
        json["changes"].as_array_mut().unwrap().drain(..2);
        let partial = serde_json::from_value(json).unwrap();
        assert_eq!(
            head.next(Some(&old), s.doc(), &partial),
            Err(Error::Structure)
        );
        Ok(())
    }
}
