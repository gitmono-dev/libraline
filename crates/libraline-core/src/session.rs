use crate::{edit::Map, id::Pool, *};
use std::collections::BTreeMap;

#[derive(Debug, Clone, Copy, Eq, PartialEq, Ord, PartialOrd)]
pub struct ViewId(u64);
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Point {
    pub block: Id,
    pub gap: usize,
}
impl Point {
    pub fn new(block: Id, gap: usize) -> Self {
        Self { block, gap }
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Selection {
    pub anchor: Point,
    pub focus: Point,
}
impl Selection {
    pub fn caret(p: Point) -> Self {
        Self {
            anchor: p,
            focus: p,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct View {
    pub selection: Option<Selection>,
    pub folded: BTreeSet<Id>,
    pub scroll: Option<Id>,
    composition: Option<Id>,
    retired_folds: BTreeSet<Id>,
}
impl View {
    pub fn composition(&self) -> Option<Id> {
        self.composition
    }
    // Map each row to the first folded ancestor, or to itself when visible.
    fn visible_targets(&self, d: &Document) -> BTreeMap<Id, Id> {
        let mut result = BTreeMap::new();
        let mut folded = None;
        for row in &d.blocks {
            if let Some((depth, parent)) = folded
                && depth < row.depth
            {
                result.insert(row.id, parent);
            } else {
                result.insert(row.id, row.id);
                folded = (self.folded.contains(&row.id) || self.retired_folds.contains(&row.id))
                    .then_some((row.depth, row.id));
            }
        }
        result
    }
    fn check(&self, d: &Document) -> Result<()> {
        if let Some(s) = self.selection {
            for p in [s.anchor, s.focus] {
                if p.gap > d.block(p.block)?.content.body.len() {
                    return Err(Error::Range);
                }
            }
        }
        for id in self.folded.iter().chain(self.scroll.iter()) {
            d.index(*id)?;
        }
        Ok(())
    }
    fn map(&mut self, map: &Map, undo: bool) {
        if let Some(id) = self.scroll {
            let mut p = Point::new(id, 0);
            map.apply(&mut p, undo);
            self.scroll = Some(p.block);
        }
        if self.composition.is_none()
            && let Some(s) = &mut self.selection
        {
            map.apply(&mut s.anchor, undo);
            map.apply(&mut s.focus, undo)
        }
    }
    fn repair(&mut self, old: &Document, new: &Document) {
        if old.blocks.is_empty()
            && self.selection.is_none()
            && let Some(first) = new.blocks.first()
        {
            self.selection = Some(Selection::caret(Point::new(first.id, 0)));
        }
        let ids: BTreeSet<_> = new.blocks.iter().map(|b| b.id).collect();
        // Folds are a per-pane preference. Keep them while an ID is absent
        // so undo/redo revives the preference without unfolding other branches.
        self.retired_folds
            .extend(self.folded.difference(&ids).copied());
        self.folded.retain(|id| ids.contains(id));
        self.folded
            .extend(self.retired_folds.intersection(&ids).copied());
        self.retired_folds.retain(|id| !ids.contains(id));
        let targets = self.visible_targets(new);
        let visible = |id: Id| targets.get(&id) == Some(&id);
        let fallback = |id: Id| -> Option<Point> {
            let index = old.index(id).ok()?;
            if let Some(b) = old.blocks[index + 1..].iter().find(|b| visible(b.id)) {
                return Some(Point::new(b.id, 0));
            }
            if let Some(b) = old.blocks[..index].iter().rev().find(|b| visible(b.id)) {
                return Some(Point::new(b.id, new.block(b.id).ok()?.content.body.len()));
            }
            new.blocks.first().map(|b| Point::new(b.id, 0))
        };
        if let Some(id) = self.scroll {
            self.scroll = targets
                .get(&id)
                .copied()
                .or_else(|| fallback(id).map(|p| p.block));
        }
        let fix = |p: Point| {
            if let Some(&target) = targets.get(&p.block) {
                let len = new.block(target).ok()?.content.body.len();
                Some(Point::new(
                    target,
                    if target == p.block {
                        p.gap.min(len)
                    } else {
                        len
                    },
                ))
            } else {
                fallback(p.block)
            }
        };
        self.selection = self.selection.and_then(|s| {
            // Never expand a selection through unrelated rows when a boundary
            // disappears. Commit and history use exactly the same repair rule.
            let focus = fix(s.focus)?;
            if !ids.contains(&s.anchor.block) || !ids.contains(&s.focus.block) {
                return Some(Selection::caret(focus));
            }
            Some(Selection {
                anchor: fix(s.anchor)?,
                focus,
            })
        });
    }
}
#[derive(Clone)]
struct Change {
    delta: Option<revision::Delta>,
    snapshot: Document,
    maps: Vec<Map>,
    explicit: Option<Point>,
}
#[derive(Clone)]
struct Record {
    author: ViewId,
    // Keep the original direction even after another pane traverses history.
    author_range: Option<(Selection, Selection)>,
    changes: Vec<Change>,
    positions: BTreeMap<ViewId, (View, View)>,
}
#[derive(Clone)]
pub struct Session {
    pub(crate) pending: Vec<(u64, revision::Delta)>,
    lineage: Arc<()>,
    doc: Document,
    views: BTreeMap<ViewId, View>,
    undo: Vec<Record>,
    redo: Vec<Record>,
    allocated: BTreeSet<Id>,
    saved: Option<u64>,
}
impl Session {
    fn new(doc: Document, saved: Option<u64>) -> Self {
        Self {
            doc,
            views: BTreeMap::new(),
            undo: vec![],
            redo: vec![],
            pending: vec![],
            lineage: Arc::new(()),
            allocated: BTreeSet::new(),
            saved,
        }
    }
    pub fn doc(&self) -> &Document {
        &self.doc
    }
    pub fn lineage(&self) -> std::sync::Weak<()> {
        Arc::downgrade(&self.lineage)
    }
    pub fn saved_revision(&self) -> Option<u64> {
        self.saved
    }
    pub fn allocated(&self) -> &BTreeSet<Id> {
        &self.allocated
    }
    pub fn dirty(&self) -> bool {
        self.saved != Some(self.doc.revision)
    }
    pub fn view(&self, v: ViewId) -> Result<&View> {
        self.views.get(&v).ok_or(Error::Missing)
    }
    pub fn view_count(&self) -> usize {
        self.views.len()
    }
    pub fn history_title(&self, undo: bool) -> Option<&str> {
        let batch = if undo {
            self.undo.last()
        } else {
            self.redo.last()
        }?;
        let change = if undo {
            batch.changes.first()
        } else {
            batch.changes.last()
        }?;
        Some(change.snapshot.title.as_str())
    }
    pub fn history(&self) -> (usize, usize) {
        (self.undo.len(), self.redo.len())
    }
    fn protect(&self, next: &Document) -> Result<()> {
        for state in self.views.values() {
            let Some(id) = state.composition else {
                continue;
            };
            if self.doc.block(id).ok() != next.block(id).ok()
                || state.visible_targets(next).get(&id) != Some(&id)
            {
                return Err(Error::Composing);
            }
        }
        Ok(())
    }
    fn commit(&mut self, view: ViewId, ops: Vec<Edit>, pool: &mut Pool) -> Result<()> {
        let mut doc = self.doc.clone();
        let mut views = self.views.clone();

        let mut changes = vec![];
        let restore_range = ops
            .iter()
            .any(|op| matches!(op, Edit::Format(..) | Edit::Split(_) | Edit::Merge(_)));
        for op in ops {
            if let Edit::Move(target, _) = &op {
                let subtree = doc.subtree(*target)?;
                if views
                    .values()
                    .filter_map(View::composition)
                    .any(|id| doc.blocks[subtree.clone()].iter().any(|b| b.id == id))
                {
                    return Err(Error::Composing);
                }
            }
            let prior = doc.clone();
            let mut maps = vec![];
            let moved = match &op {
                Edit::Move(id, _) | Edit::Indent(id) | Edit::Outdent(id) => Some(*id),
                _ => None,
            };
            let explicit = doc.apply(op, pool, &mut maps)?;
            let delta = revision::Delta::between(&prior, &doc, moved)?;
            self.protect(&doc)?;
            for (v, state) in &mut views {
                for map in &maps {
                    state.map(map, false)
                }
                if *v == view
                    && let Some(p) = explicit
                {
                    state.selection = Some(Selection::caret(p))
                }
                state.repair(&prior, &doc);
            }
            changes.push(Change {
                delta,
                snapshot: prior,
                explicit,
                maps,
            });
        }
        if doc == self.doc && !changes.iter().any(|c| c.delta.is_some()) {
            return Err(Error::NoChange);
        }
        doc.validate()?;
        doc.revision = self.doc.revision.checked_add(1).ok_or(Error::Overflow)?;
        let rec = Record {
            author: view,
            author_range: if restore_range {
                self.views[&view].selection.zip(views[&view].selection)
            } else {
                None
            },
            changes,
            positions: self
                .views
                .iter()
                .map(|(k, v)| (*k, (v.clone(), views[k].clone())))
                .collect(),
        };
        self.pending.extend(
            rec.changes
                .iter()
                .filter_map(|c| c.delta.clone().map(|d| (doc.revision, d))),
        );
        self.doc = doc;
        self.views = views;
        self.undo.push(rec);
        self.redo.clear();
        Ok(())
    }
    fn step(&mut self, caller: ViewId, undo: bool) -> Result<()> {
        let from = if undo { &self.undo } else { &self.redo };
        let rec = from.last().ok_or(Error::EmptyHistory)?;
        for change in &rec.changes {
            self.protect(&change.snapshot)?;
        }
        let revision = self.doc.revision.checked_add(1).ok_or(Error::Overflow)?;
        let mut rec = if undo {
            self.undo.pop()
        } else {
            self.redo.pop()
        }
        .unwrap();
        // A deletion must fall back against its actual neighbouring rows, even
        // when the batch reordered rows before deleting. Nothing publishes
        // until every intermediate state has been processed.
        let initial = self.views.clone();
        let mut selection_fallback = BTreeSet::new();
        let mut scroll_fallback = BTreeSet::new();
        if undo {
            rec.changes.reverse()
        }
        for change in &mut rec.changes {
            if let Some(d) = &change.delta {
                self.pending
                    .push((revision, if undo { d.inverse() } else { d.clone() }));
            }
            for (id, state) in &mut self.views {
                if undo {
                    for map in change.maps.iter().rev() {
                        state.map(map, true)
                    }
                } else {
                    for map in &change.maps {
                        state.map(map, false)
                    }
                }
                // A join maps the disappearing row to its surviving sibling
                // above. Remaining missing anchors are true fallback cases.
                let missing = |block| change.snapshot.index(block).is_err();
                if state
                    .selection
                    .is_some_and(|s| missing(s.anchor.block) || missing(s.focus.block))
                {
                    selection_fallback.insert(*id);
                }
                if state.scroll.is_some_and(missing) {
                    scroll_fallback.insert(*id);
                }
                // A later insertion, split or text edit supersedes an earlier
                // deletion fallback in this batch. It affects only the writer
                // and only while that pane has not independently navigated.
                if !undo
                    && *id == rec.author
                    && state.composition.is_none()
                    && let Some(point) = change.explicit
                    && rec
                        .positions
                        .get(id)
                        .is_some_and(|(start, _)| initial[id].selection == start.selection)
                {
                    state.selection = Some(Selection::caret(point));
                    selection_fallback.remove(id);
                }
                state.repair(&self.doc, &change.snapshot);
            }
            std::mem::swap(&mut self.doc, &mut change.snapshot);
        }
        if undo {
            rec.changes.reverse()
        }
        for (v, state) in &mut self.views {
            if let Some((before, after)) = rec.positions.get(v) {
                let (from, to) = if undo {
                    (after, before)
                } else {
                    (before, after)
                };
                let targets = state.visible_targets(&self.doc);
                let visible = |id: Id| targets.get(&id) == Some(&id);
                // Never replay a prior fallback over a newly computed one.
                // Undo restores each unchanged pane to its pre-batch selection.
                if state.composition.is_none()
                    && (!selection_fallback.contains(v) || undo)
                    && initial[v].selection == from.selection
                    && to
                        .selection
                        .is_none_or(|s| visible(s.anchor.block) && visible(s.focus.block))
                {
                    state.selection = to.selection;
                }
                if *v == caller
                    && *v == rec.author
                    && let Some((before, after)) = rec.author_range
                {
                    let target = if undo { before } else { after };
                    if visible(target.anchor.block) && visible(target.focus.block) {
                        state.selection = Some(target)
                    }
                }
                if initial[v].scroll == from.scroll
                    && (!scroll_fallback.contains(v) || undo)
                    && to.scroll.is_none_or(visible)
                {
                    state.scroll = to.scroll;
                }
            }
        }
        // Reversing again should restore the actual positions from this
        // traversal, including panes created after the original transaction.
        rec.positions = self
            .views
            .iter()
            .map(|(id, now)| {
                let previous = initial[id].clone();
                let pair = if undo {
                    (now.clone(), previous)
                } else {
                    (previous, now.clone())
                };
                (*id, pair)
            })
            .collect();
        self.doc.revision = revision;
        if undo {
            self.redo.push(rec)
        } else {
            self.undo.push(rec)
        }
        Ok(())
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Close {
    IfClean,
    Discard,
    Cancel,
}

/// A single owner per workspace. View handles never grant mutable document access.
pub struct Workspace<R = System> {
    docs: BTreeMap<Id, Session>,
    views: BTreeMap<ViewId, Id>,
    serial: u64,
    issued: BTreeSet<Id>,
    rng: R,
}
impl Workspace<System> {
    /// Private editor state for one frozen save. Other sessions never move
    /// across this boundary. The owner publishes only a matching receipt.
    pub fn stage_excerpt(
        &self,
        v: ViewId,
        expected: u64,
        target: Id,
        content: Content,
    ) -> Result<Staged> {
        let session = self.session(v)?;
        if !matches!(content.kind, Kind::ExcerptV1(_))
            || session.saved_revision() != Some(expected)
            || session.dirty()
            || session.views.values().any(|s| s.composition.is_some())
        {
            return Err(Error::Dirty);
        }
        let doc = session.doc();
        let op = if matches!(doc.block(target)?.content.kind, Kind::ExcerptV1(_)) {
            Edit::UpdateExcerpt(target, content)
        } else {
            Edit::Insert(
                Slot {
                    parent: Some(target),
                    index: 0,
                },
                content,
            )
        };
        let mut temp = Self {
            docs: BTreeMap::from([(doc.id, session.clone())]),
            views: self.views.clone(),
            serial: self.serial,
            issued: self.issued.clone(),
            rng: System,
        };
        temp.edit(v, expected, vec![op])?;
        Ok(Staged {
            session: temp.docs.remove(&doc.id).ok_or(Error::Missing)?,
            base: expected,
        })
    }
    pub fn publish_excerpt(&mut self, mut stage: Staged, revision: u64) -> Result<()> {
        let id = stage.session.doc.id;
        let live = self.docs.get(&id).ok_or(Error::Missing)?;
        if !Arc::ptr_eq(&live.lineage, &stage.session.lineage)
            || live.dirty()
            || live.saved != Some(stage.base)
            || revision != stage.session.doc.revision
            || !live.views.keys().eq(stage.session.views.keys())
        {
            return Err(Error::Stale);
        }
        self.issued.extend(&stage.session.allocated);
        stage.session.saved = Some(revision);
        stage.session.pending.clear();
        self.docs.insert(id, stage.session);
        Ok(())
    }
}
pub struct Staged {
    session: Session,
    base: u64,
}
impl Staged {
    pub fn session(&self) -> &Session {
        &self.session
    }
}
impl Default for Workspace<System> {
    fn default() -> Self {
        Self::new(System)
    }
}
impl<R: Entropy> Workspace<R> {
    pub fn new(rng: R) -> Self {
        Self {
            docs: BTreeMap::new(),
            views: BTreeMap::new(),
            issued: BTreeSet::new(),
            serial: 0,
            rng,
        }
    }
    pub fn issued(&self) -> &BTreeSet<Id> {
        &self.issued
    }
    pub fn create(&mut self, title: impl Into<String>) -> Result<Id> {
        let id = Pool {
            issued: &self.issued,
            new: BTreeSet::new(),
            rng: &mut self.rng,
        }
        .next()?;
        self.issued.insert(id);
        self.docs.insert(
            id,
            Session::new(
                Document {
                    id,
                    title: title.into(),
                    revision: 0,
                    blocks: vec![],
                },
                None,
            ),
        );
        Ok(id)
    }
    /// Hydrate an entire new workspace, reserving even deleted IDs.
    pub fn restore(rng: R, docs: Vec<Document>, tombstones: BTreeSet<Id>) -> Result<Self> {
        let mut w = Self::new(rng);
        w.issued = tombstones;
        for d in docs {
            d.validate()?;
            for id in std::iter::once(d.id).chain(d.blocks.iter().map(|b| b.id)) {
                if !w.issued.insert(id) {
                    return Err(Error::Duplicate);
                }
            }
            w.docs
                .insert(d.id, Session::new(d.clone(), Some(d.revision)));
        }
        Ok(w)
    }
    /// Resources referenced by history are live until their branch is discarded.
    pub fn retained_bodies(&self) -> impl Iterator<Item = &Body> {
        self.docs.values().flat_map(|session| {
            std::iter::once(&session.doc)
                .chain(
                    session
                        .undo
                        .iter()
                        .chain(&session.redo)
                        .flat_map(|r| r.changes.iter().map(|c| &c.snapshot)),
                )
                .flat_map(|doc| doc.blocks.iter().map(|b| &b.content.body))
        })
    }
    pub fn documents(&self) -> impl Iterator<Item = &Document> {
        self.docs.values().map(Session::doc)
    }
    pub fn open(&mut self, id: Id) -> Result<ViewId> {
        let s = self.docs.get_mut(&id).ok_or(Error::Missing)?;
        self.serial = self.serial.checked_add(1).ok_or(Error::Overflow)?;
        let v = ViewId(self.serial);
        let selection = s
            .doc
            .blocks
            .first()
            .map(|b| Selection::caret(Point::new(b.id, 0)));
        s.views.insert(
            v,
            View {
                selection,
                ..Default::default()
            },
        );
        self.views.insert(v, id);
        Ok(v)
    }
    pub fn acknowledge(&mut self, id: Id, base: Option<u64>, revision: u64) -> Result<()> {
        let s = self.docs.get_mut(&id).ok_or(Error::Missing)?;
        if s.saved != base || revision > s.doc.revision || base.is_some_and(|old| old >= revision) {
            return Err(Error::Stale);
        }
        s.pending.retain(|(r, _)| *r > revision);
        s.saved = Some(revision);
        Ok(())
    }
    pub fn session(&self, v: ViewId) -> Result<&Session> {
        self.docs
            .get(self.views.get(&v).ok_or(Error::Missing)?)
            .ok_or(Error::Missing)
    }
    fn current(&mut self, v: ViewId, expected: u64) -> Result<&mut Session> {
        let s = self
            .docs
            .get_mut(self.views.get(&v).ok_or(Error::Missing)?)
            .ok_or(Error::Missing)?;
        if expected != s.doc.revision {
            return Err(Error::Stale);
        }
        Ok(s)
    }
    pub fn update_view(
        &mut self,
        v: ViewId,
        rev: u64,
        selection: Option<Selection>,
        scroll: Option<Id>,
        folded: BTreeSet<Id>,
    ) -> Result<()> {
        let s = self.current(v, rev)?;
        if s.view(v)?.composition.is_some() {
            return Err(Error::Composing);
        }
        let state = View {
            selection,
            scroll,
            folded,
            composition: None,
            retired_folds: s.view(v)?.retired_folds.clone(),
        };
        state.check(&s.doc)?;
        let mut state = state;
        state.repair(&s.doc, &s.doc);
        s.views.insert(v, state);
        Ok(())
    }
    pub fn begin_ime(&mut self, v: ViewId, rev: u64) -> Result<()> {
        let s = self.current(v, rev)?;
        let sel = s.view(v)?.selection.ok_or(Error::Range)?;
        if sel.anchor.block != sel.focus.block {
            return Err(Error::Range);
        }
        s.views.get_mut(&v).unwrap().composition = Some(sel.focus.block);
        Ok(())
    }
    pub fn cancel_ime(&mut self, v: ViewId) -> Result<()> {
        let rev = self.session(v)?.doc.revision;
        self.current(v, rev)?.views.get_mut(&v).unwrap().composition = None;
        Ok(())
    }
    pub fn commit_ime(&mut self, v: ViewId, rev: u64, text: Body) -> Result<u64> {
        let view = self.current(v, rev)?.view(v)?;
        let id = view.composition.ok_or(Error::Composing)?;
        let sel = view.selection.ok_or(Error::Range)?;
        let (a, b) = (sel.anchor.gap, sel.focus.gap);
        self.cancel_ime(v)?;
        let result = self.edit(v, rev, vec![Edit::Replace(id, a.min(b)..a.max(b), text)]);
        if result.is_err() {
            self.current(v, rev)?.views.get_mut(&v).unwrap().composition = Some(id)
        }
        result
    }
    pub fn edit(&mut self, v: ViewId, expected: u64, ops: Vec<Edit>) -> Result<u64> {
        let s = self.current(v, expected)?;
        if s.view(v)?.composition.is_some() {
            return Err(Error::Composing);
        }
        let id = s.doc.id;
        let mut pool = Pool {
            issued: &self.issued,
            new: BTreeSet::new(),
            rng: &mut self.rng,
        };
        let s = self.docs.get_mut(&id).unwrap();
        s.commit(v, ops, &mut pool)?;
        s.allocated.extend(&pool.new);
        self.issued.extend(pool.new);
        Ok(s.doc.revision)
    }
    pub fn history_step(&mut self, v: ViewId, expected: u64, undo: bool) -> Result<u64> {
        let s = self.current(v, expected)?;
        if s.view(v)?.composition.is_some() {
            return Err(Error::Composing);
        }
        s.step(v, undo)?;
        Ok(s.doc.revision)
    }
    pub fn close(&mut self, v: ViewId, decision: Close) -> Result<bool> {
        let session = self.session(v)?;
        if decision == Close::Cancel {
            return Ok(false);
        }
        if session.view(v)?.composition.is_some() {
            return Err(Error::Composing);
        }
        let id = session.doc.id;
        if session.view_count() == 1 {
            if session.dirty() && decision != Close::Discard {
                return Err(Error::Dirty);
            }
            self.docs.remove(&id);
        } else {
            self.docs.get_mut(&id).unwrap().views.remove(&v);
        }
        self.views.remove(&v);
        Ok(true)
    }
}

impl<R: crate::Entropy> Workspace<R> {
    /// An explicit task confirmation creates an undo boundary, retaining both views.
    pub fn adopt_checkbox(&mut self, doc: &Document, task: Id) -> Result<()> {
        let s = self.docs.get_mut(&doc.id).ok_or(Error::Missing)?;
        let Kind::Task { done } = doc.block(task)?.content.kind else {
            return Err(Error::Structure);
        };
        if s.dirty()
            || s.views.values().any(|v| v.composition.is_some())
            || revision::Versions::baseline(&s.doc)?.checkbox(&s.doc, task, done)? != *doc
        {
            return Err(Error::Stale);
        }
        s.doc = doc.clone();
        s.saved = Some(doc.revision);
        s.undo.clear();
        s.redo.clear();
        Ok(())
    }
}
