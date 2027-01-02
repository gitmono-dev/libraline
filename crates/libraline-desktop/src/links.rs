use super::*;
use libraline_core::{
    Span,
    graph::{Graph, Target},
};
use std::{collections::BTreeSet, ops::Range};
use unicode_segmentation::UnicodeSegmentation;

#[derive(Clone, Copy)]
struct Offer {
    blank: Option<DateOrigin>,
    key: daily::Key,
    target: Option<(Id, u64)>,
    confirm: bool,
    request: Option<Id>,
}
pub(super) struct PageSearch {
    pub prompt: bool,
    pub preview: bool,
    pub suffix: bool,
    pub laid_out: std::cell::Cell<bool>,
    pub counts: std::collections::BTreeMap<Id, usize>,
}
impl Menu {
    pub fn prompting(&self) -> bool {
        self.page.as_ref().is_some_and(|p| p.prompt)
    }
    pub fn cycle(&mut self, down: bool) {
        let n = self.len();
        if n == 0 {
            return;
        }
        if self.prompting() {
            self.page.as_mut().unwrap().prompt = false;
            self.index = if down { 0 } else { n - 1 };
        } else {
            self.index = (self.index + if down { 1 } else { n - 1 }) % n;
        }
    }
    pub fn toggle_preview(&mut self) {
        if let Some(p) = &mut self.page
            && !p.prompt
            && self.index < self.items.len()
        {
            p.preview = !p.preview;
        }
    }
    pub fn len(&self) -> usize {
        self.items.len() + usize::from(self.offer.is_some())
    }
    pub fn day_label(&self) -> Option<String> {
        let o = self.offer?;
        let action = if o.request.is_some() {
            "Saving · Esc to cancel insertion"
        } else if o.confirm {
            "Save and reference the entire daily note"
        } else if o.target.is_some() {
            "Reference daily note"
        } else {
            "Create and reference daily note"
        };
        Some(format!("{action} · {}", o.key.1))
    }
}
pub struct Menu {
    pub page: Option<PageSearch>,
    offer: Option<Offer>,
    pub items: Vec<(Target, libraline_core::graph::Hit, bool)>,
    pub index: usize,
    pub heading: &'static str,
    owner: ViewId,
    revision: u64,
    source: Option<(Id, Range<usize>)>,
}
pub struct Return {
    source_zoom: u64,
    previous_zoom: u64,
    previous_pair: Option<[ViewId; 2]>,
    opened_pair: Option<[ViewId; 2]>,
    temporary_peer: bool,
    stream: Option<daily::Trail>,
    from: ViewId,
    to: ViewId,
    previous: libraline_core::View,
    root: Option<Id>,
    y: f32,
    saved_y: f32,
    saved_anchor: Option<projection::Bookmark>,
}
fn prompt(body: &Body, gap: usize) -> Option<(bool, Range<usize>, String)> {
    let mut run = String::new();
    for s in body.slice(0..gap).ok()?.0 {
        match s {
            Span::Text(t, m) if !m.code && m.href.is_none() => run.push_str(&t),
            _ => run.clear(),
        }
    }
    let pos = ["((", "[["].iter().filter_map(|p| run.rfind(p)).max()?;
    let q = &run[pos + 2..];
    if q.contains([']', ')', '[', '(', '\n']) {
        return None;
    }
    Some((
        run[pos..].starts_with("[["),
        gap - run[pos..].graphemes(true).count()..gap,
        q.to_string(),
    ))
}
pub(crate) fn under(body: &Body, s: Selection) -> Result<(Range<usize>, Target, String)> {
    let p = s.focus;
    if s.anchor.block != p.block {
        return Err(Error::Range);
    }
    let mut start = 0;
    for span in &body.0 {
        let end = start + span.width();
        if let Some(target) = Target::of(span)
            && ((s.anchor == p && (start..=end).contains(&p.gap))
                || (s.anchor.gap.min(p.gap) == start && s.anchor.gap.max(p.gap) == end))
        {
            return Ok((start..end, target, span.label().to_owned()));
        }
        start = end;
    }
    Err(Error::Missing)
}
impl Desktop {
    fn committed(&self) -> BTreeSet<Target> {
        self.disk
            .store
            .as_ref()
            .and_then(|s| s.targets().ok())
            .unwrap_or_default()
    }
    pub fn refresh_labels(&self) {
        let mut assets = self.assets.borrow_mut();
        assets.labels.clear();
        let peer = self.current_pair().map(|pair| pair[1 - self.column()]);
        let refs = std::iter::once(self.active().id)
            .chain(peer)
            .filter_map(|v| self.workspace.session(v).ok())
            .flat_map(|s| &s.doc().blocks)
            .flat_map(|b| &b.content.body.0)
            .filter_map(|s| Target::of(s).map(|t| (t, s.label())));
        let mut graph = None;
        for (t, alias) in refs {
            let g = graph.get_or_insert_with(|| Graph::new(self.workspace.documents()));
            assets
                .labels
                .insert((t, alias.to_owned()), g.label(t, alias));
        }
    }
    pub fn complete(&mut self) -> Result<()> {
        self.menu = None;
        let owner = self.active().id;
        let session = self.workspace.session(owner)?;
        let d = session.doc();
        let Some(s) = session.view(owner)?.selection else {
            return Ok(());
        };
        let b = d.block(s.focus.block)?;
        if s.anchor != s.focus || matches!(b.content.style, libraline_core::Style::Code { .. }) {
            return Ok(());
        }
        let Some((pages, range, q)) = prompt(&b.content.body, s.focus.gap) else {
            return Ok(());
        };
        let saved = self.committed();
        let offer = if pages && self.diary_available() {
            daily::parse(&format!("Daily · {q}")).and_then(|date| {
                let key = self.daily.key(date);
                let target = match self.resolve_day(key).ok()? {
                    daily::Page::One(id) => Some((
                        id,
                        self.workspace.documents().find(|d| d.id == id)?.revision,
                    )),
                    daily::Page::Empty => None,
                    _ => return None,
                };
                Some(Offer {
                    blank: None,
                    key,
                    target,
                    confirm: false,
                    request: None,
                })
            })
        } else {
            None
        };
        let mut items = Graph::new(self.workspace.documents())
            .hits(pages, !pages, &q)
            .into_iter()
            .filter(|hit| {
                hit.target.block != Some(b.id)
                    && Some(hit.target.document) != offer.and_then(|o| o.target).map(|t| t.0)
            })
            .map(|h| {
                let ok = self.check_day_link(h.target.document).is_ok()
                    && (h.target.document == d.id || saved.contains(&h.target));
                (h.target, h, ok)
            })
            .collect::<Vec<_>>();
        let page = pages.then(|| {
            // Count each source block once, even when it mentions the same page twice.
            let mut counts = std::collections::BTreeMap::new();
            let mut seen = BTreeSet::new();
            for row in self.workspace.documents().flat_map(|doc| &doc.blocks) {
                seen.clear();
                for t in row.content.body.0.iter().filter_map(Target::of) {
                    if t.block.is_none() && seen.insert(t.document) {
                        *counts.entry(t.document).or_default() += 1;
                    }
                }
            }
            let needle = q.to_ascii_lowercase();
            items.sort_by_cached_key(|(_, hit, _)| {
                let title = hit.title.to_ascii_lowercase();
                (title != needle, !title.starts_with(&needle), title)
            });
            PageSearch {
                prompt: q.is_empty(),
                preview: false,
                suffix: s.focus.gap == b.content.body.len(),
                laid_out: Default::default(),
                counts,
            }
        });
        self.menu = Some(Menu {
            page,
            offer,
            index: if offer.is_some() { items.len() } else { 0 },
            owner,
            revision: d.revision,
            source: Some((b.id, range)),
            items,
            heading: if pages {
                "Page Reference"
            } else {
                "Block Reference"
            },
        });
        Ok(())
    }
    pub fn links(&mut self, op: Op, cx: &mut Context<Self>) -> Result<()> {
        let owner = self.active().id;
        let session = self.workspace.session(owner)?;
        let d = session.doc();
        let revision = d.revision;
        let s = session.view(owner)?.selection;
        let current = || s.ok_or(Error::Range);
        match op {
            Op::Choose(i) => {
                let menu = self.menu.as_ref().ok_or(Error::Missing)?;
                if menu.owner != owner || menu.revision != revision {
                    return Err(Error::Stale);
                }
                let (t, _, _) = menu.items.get(i).ok_or(Error::Range)?;
                let t = *t;
                if let Some((block, r)) = menu.source.clone() {
                    self.check_day_link(t.document)?;
                    if !Graph::new(self.workspace.documents()).exists(t) {
                        return Err(Error::Missing);
                    }
                    if t.document != d.id && !self.committed().contains(&t) {
                        self.status = "Save the source first".into();
                        return Ok(());
                    }
                    let point = Point::new(block, r.end);
                    if s != Some(Selection::caret(point)) {
                        return Err(Error::Stale);
                    }
                    self.workspace.edit(
                        owner,
                        revision,
                        vec![Edit::Replace(block, r, Body(vec![t.span(String::new())]))],
                    )?;
                    self.menu = None;
                } else {
                    self.menu = None;
                    self.jump(t, cx)?
                }
            }
            Op::Backlinks(page) => {
                let t = if page {
                    Target::page(d.id)
                } else {
                    Target::row(d.id, current()?.focus.block)
                };
                let graph = Graph::new(self.workspace.documents());
                let incoming = graph.backlinks(t);
                let items = graph
                    .hits(false, true, "")
                    .into_iter()
                    .filter(|h| incoming.contains(&h.target))
                    .map(|h| (h.target, h, true))
                    .collect();
                self.menu = Some(Menu {
                    page: None,
                    offer: None,
                    owner,
                    revision,
                    source: None,
                    items,
                    index: 0,
                    heading: if page {
                        "Page backlinks"
                    } else {
                        "Block backlinks"
                    },
                });
            }
            Op::CopyRef => {
                let id = current()?.focus.block;
                d.block(id)?;
                let span = Target::row(d.id, id).span(String::new());
                let f = Forest {
                    source: None,
                    rows: vec![(
                        None,
                        0,
                        Content {
                            body: Body(vec![span]),
                            ..Default::default()
                        },
                    )],
                };
                let tag = format!("libraline/ref/{}/{id}", d.id);
                cx.write_to_clipboard(ClipboardItem::new_string_with_metadata(
                    f.text(),
                    tag.clone(),
                ));
                self.clipboard = Some((tag, f, true));
                self.status = format!("Block reference copied (({id}))");
            }
            Op::Follow | Op::Alias | Op::RemoveRef => {
                let sel = current()?;
                let id = sel.focus.block;
                let (r, t, label) = under(&d.block(id)?.content.body, sel)?;
                match op {
                    Op::Follow => self.jump(t, cx)?,
                    Op::Alias => {
                        self.show_field(None, Some(media::Target::alias(id, r, t)), label, cx)
                    }
                    _ => {
                        self.workspace.edit(
                            owner,
                            revision,
                            vec![Edit::Replace(id, r, Body::default())],
                        )?;
                    }
                }
            }
            _ => return Err(Error::Range),
        }
        Ok(())
    }
    pub(super) fn locate(&self, id: ViewId) -> Option<(usize, usize)> {
        self.tabs
            .iter()
            .enumerate()
            .find_map(|(i, t)| Some((i, t.iter().position(|p| p.id == id)?)))
    }
    pub fn jump(&mut self, t: Target, cx: &mut Context<Self>) -> Result<()> {
        self.jump_at(t, None, cx)
    }
    fn jump_at(&mut self, t: Target, beside: Option<usize>, cx: &mut Context<Self>) -> Result<()> {
        if !Graph::new(self.workspace.documents()).exists(t) {
            return Err(Error::Missing);
        }
        let from = self.active().id;
        let tab = self
            .tabs
            .iter()
            .position(|tab| {
                self.workspace
                    .session(tab[0].id)
                    .is_ok_and(|s| s.doc().id == t.document)
            })
            .ok_or(Error::Missing)?;
        let side = beside.unwrap_or(if self.tab == tab { self.side } else { 0 });
        let p = &self.tabs[tab][side];
        let to = p.id;
        let session = self.workspace.session(to)?;
        let d = session.doc();
        if self.active().marked || p.marked {
            return Err(Error::Composing);
        }
        let previous = session.view(to)?.clone();
        let mut folded = previous.folded.clone();
        let block = t.block.or_else(|| d.blocks.first().map(|b| b.id));
        if let Some(id) = block {
            let mut ancestor = d.parent(id)?;
            while let Some(a) = ancestor {
                folded.remove(&a);
                ancestor = d.parent(a)?;
            }
        }
        let revision = d.revision;
        let mut ret = Return {
            source_zoom: self.active().zoom_epoch,
            previous_zoom: p.zoom_epoch,
            previous_pair: self.current_pair(),
            opened_pair: None,
            temporary_peer: false,
            stream: None,
            from,
            to,
            previous,
            root: p.root,
            y: p.y,
            saved_y: p.saved_y,
            saved_anchor: p.saved_anchor.clone(),
        };
        if self.daily.current.is_some() {
            let source = self.workspace.session(from)?.doc().id;
            ret.stream = Some(self.take_stream(source)?);
        }
        self.workspace.update_view(
            to,
            revision,
            block.map(|id| Selection::caret(Point::new(id, 0))),
            block,
            folded,
        )?;
        let mut pair = [from, to];
        if self.column() == 1 {
            pair.swap(0, 1)
        }
        self.pair = beside.map(|_| pair);
        ret.opened_pair = self.pair;
        self.returns.push(ret);
        self.tab = tab;
        self.side = side;
        let p = &mut self.tabs[tab][side];
        p.root = None;
        p.restore_y = None;
        p.typing = None;
        self.sync(cx);
        if let Some(id) = block {
            self.tabs[tab][side].reveal_target(id, 3, cx)
        }
        Ok(())
    }
    pub fn return_jump(&mut self, w: &mut Window, cx: &mut Context<Self>) -> Result<()> {
        let ret = self.returns.last().ok_or(Error::Missing)?;
        if ret.to != self.active().id
            && !(ret.opened_pair.is_some() && ret.opened_pair == self.current_pair())
        {
            return Ok(());
        }
        let origin = self.locate(ret.from).ok_or(Error::Missing)?;
        let (i, j) = self.locate(ret.to).ok_or(Error::Missing)?;
        let session = self.workspace.session(ret.to)?;
        let d = session.doc();
        let valid = |id: &Id| d.index(*id).is_ok();
        let clamp = |p: Point| {
            Some(Point::new(
                p.block,
                p.gap.min(d.block(p.block).ok()?.content.body.len()),
            ))
        };
        let prior = ret.previous.selection.and_then(|s| {
            Some(Selection {
                anchor: clamp(s.anchor)?,
                focus: clamp(s.focus)?,
            })
        });
        let root = ret.root.filter(valid);
        let fallback = root
            .or_else(|| d.blocks.first().map(|b| b.id))
            .map(|id| Selection::caret(Point::new(id, 0)));
        let mut folded = ret.previous.folded.clone();
        folded.retain(valid);
        let selection = prior.or(fallback);
        if let Some(s) = selection {
            for p in [s.anchor, s.focus] {
                let mut parent = d.parent(p.block)?;
                while let Some(id) = parent {
                    folded.remove(&id);
                    parent = d.parent(id)?
                }
            }
        }
        self.workspace.update_view(
            ret.to,
            d.revision,
            selection,
            ret.previous.scroll.filter(valid),
            folded,
        )?;
        self.tabs[i][j].root = root;
        self.tabs[i][j].zoom_epoch = ret.previous_zoom;
        self.tabs[i][j].saved_y = ret.saved_y;
        self.tabs[i][j].saved_anchor = ret.saved_anchor.clone();
        self.tabs[i][j].restore_y = None;
        {
            self.tab = i;
            self.side = j;
            self.sync(cx);
            let p = &mut self.tabs[i][j];
            let y = self.returns.last().unwrap().y;
            p.view.update(cx, |v, cx| projection::scroll_to(v, y, cx));
        }
        (self.tab, self.side) = origin;
        let ret = self.returns.pop().unwrap();
        if ret.temporary_peer && j == 1 && self.tabs[i].len() == 2 {
            self.workspace
                .close(ret.to, libraline_core::Close::IfClean)?;
            self.tabs[i].remove(j);
        }
        self.pair = ret
            .previous_pair
            .filter(|pair| pair.iter().all(|id| self.locate(*id).is_some()));
        if ret.previous_pair != self.pair {
            self.status = "The previous pane is no longer available.".into();
        }
        if let Some(stream) = ret.stream {
            self.daily.trail = Some(stream);
            self.back_to_stream(w, cx)?;
        }
        Ok(())
    }
    pub fn forget_pane(&mut self, id: ViewId) {
        self.returns.retain(|r| r.from != id && r.to != id)
    }
    pub fn can_paste(&self, f: &Forest, doc: Id, structural: bool) -> bool {
        let copied: BTreeSet<_> = f.rows.iter().filter_map(|r| r.0).collect();
        let targets: Vec<_> = f
            .rows
            .iter()
            .flat_map(|r| &r.2.body.0)
            .filter_map(Target::of)
            .filter(|t| {
                !(structural
                    && f.source == Some(t.document)
                    && t.block.is_some_and(|b| copied.contains(&b)))
            })
            .collect();
        if targets.is_empty() {
            return true;
        }
        let saved = self.committed();
        let graph = Graph::new(self.workspace.documents());
        targets
            .into_iter()
            .all(|t| (doc == t.document || saved.contains(&t)) && graph.exists(t))
    }
}

// Virtual layout estimates heights until the destination is measured.
impl Pane {
    pub fn reveal_target(&mut self, target: Id, left: u8, cx: &mut Context<Desktop>) {
        use gpui_rich::model::anchors::{AnchorCommand, AnchorPosition};
        if let Some(block_id) = self.map.target(target) {
            self.reveal = Some((target, left));
            self.view.update(cx, |v, cx| {
                v.dispatch_command(
                    RichCommand::Anchor(AnchorCommand::Reveal {
                        position: AnchorPosition {
                            block_id,
                            offset: 0,
                        },
                    }),
                    cx,
                )
            });
        }
    }
}

impl Desktop {
    pub fn is_day_choice(&self, index: usize) -> bool {
        self.menu
            .as_ref()
            .is_some_and(|m| m.offer.is_some() && index == m.items.len())
    }

    fn link_source(&self) -> Result<Offer> {
        let m = self.menu.as_ref().ok_or(Error::Missing)?;
        let o = m.offer.ok_or(Error::Missing)?;
        if let Some(origin) = o.blank {
            if !o.confirm || self.date_origin()? != origin || self.day_target(o.key)? != o.target {
                return Err(Error::Stale);
            }
            return Ok(o);
        }
        let s = self.workspace.session(m.owner)?;
        let (block, r) = m.source.as_ref().ok_or(Error::Stale)?;
        if !self.diary_available()
            || self.disk.choosing
            || self.disk.confirm.is_some()
            || self.field.is_some()
            || self.active().marked
            || self.active().id != m.owner
            || self.daily.unbound()
            || self.daily.flow.borrow().hidden
            || s.doc().revision != m.revision
            || s.view(m.owner)?.selection != Some(Selection::caret(Point::new(*block, r.end)))
            || self.resolve_day(o.key)?
                != o.target
                    .map_or(daily::Page::Empty, |(id, _)| daily::Page::One(id))
            || o.target.is_some_and(|(id, rev)| {
                !self
                    .workspace
                    .documents()
                    .any(|d| d.id == id && d.revision == rev)
            })
        {
            return Err(Error::Stale);
        }
        Ok(o)
    }

    fn insert_day_link(&mut self, w: &mut Window, cx: &mut Context<Self>) -> Result<()> {
        let (id, _) = self.link_source()?.target.ok_or(Error::Missing)?;
        let target = Target::page(id);
        if !self.committed().contains(&target) {
            return Err(Error::Dirty);
        }
        let m = self.menu.take().ok_or(Error::Missing)?;
        if m.offer.is_some_and(|o| o.blank.is_some()) {
            return self.first_edit(
                Content {
                    body: Body(vec![target.span(String::new())]),
                    ..Default::default()
                },
                None,
                w,
                cx,
            );
        }
        let (block, r) = m.source.ok_or(Error::Stale)?;
        self.workspace.edit(
            m.owner,
            m.revision,
            vec![Edit::Replace(
                block,
                r,
                Body(vec![target.span(String::new())]),
            )],
        )?;
        self.status = "Daily note reference inserted".into();
        Ok(())
    }

    pub fn choose_day_link(&mut self, w: &mut Window, cx: &mut Context<Self>) -> Result<()> {
        if let Some(o) = self.menu.as_ref().and_then(|m| m.offer)
            && let Some(origin) = o.blank
            // A self-reference needs the current day's ID before saving it.
            && origin.day==Some(o.key)
        {
            if self.date_origin()? != origin || !o.confirm || self.day_target(o.key)? != o.target {
                self.menu = None;
                return Err(Error::Stale);
            }
            self.menu = None;
            self.materialize("", w, cx)?;
            self.prepare_date(self.date_origin()?, o.key, true)?;
        }
        let mut o = self.link_source()?;
        if o.request.is_some() {
            return Err(Error::Dirty);
        }
        if let Some((id, _)) = o.target
            && self.committed().contains(&Target::page(id))
        {
            return self.insert_day_link(w, cx);
        }
        if !o.confirm {
            o.confirm = true;
            let m = self.menu.as_mut().unwrap();
            m.offer = Some(o);
            m.index = m.items.len();
            m.heading = "Target unsaved · Confirm again to save all content";
            return Ok(());
        }
        if self.disk.store.as_ref().is_none_or(|s| s.stopped()) {
            return Err(Error::Dirty);
        }
        let (tab, id, rev) = if let Some((id, rev)) = o.target {
            let tab = self
                .tabs
                .iter()
                .position(|t| {
                    self.workspace
                        .session(t[0].id)
                        .is_ok_and(|s| s.doc().id == id)
                })
                .ok_or(Error::Missing)?;
            (tab, id, rev)
        } else {
            let id = self.workspace.create(daily::title(o.key.1))?;
            let pane = self.pane(id, w, cx)?;
            let rev = match self.workspace.edit(
                pane.id,
                0,
                vec![Edit::Insert(Slot::default(), Content::default())],
            ) {
                Ok(rev) => rev,
                Err(e) => {
                    self.workspace
                        .close(pane.id, libraline_core::Close::Discard)?;
                    return Err(e);
                }
            };
            self.tabs.push(vec![pane]);
            (self.tabs.len() - 1, id, rev)
        };
        let source = (self.tab, self.side, self.pair.take());
        self.tab = tab;
        self.side = 0;
        self.sync(cx);
        let result = self.save_active(w, cx);
        (self.tab, self.side, self.pair) = source;
        result.map_err(|_| Error::Dirty)?;
        let request = *self.disk.pending.get(&id).ok_or(Error::Dirty)?;
        if let Some(m) = self.menu.as_mut() {
            o.target = Some((id, rev));
            o.request = Some(request);
            m.offer = Some(o);
            m.items.clear();
            m.index = 0;
            m.heading = "Waiting for a save receipt";
        }
        Ok(())
    }

    // The menu owns the continuation. Esc, edits, navigation and selection changes
    // discard it; only the original request can complete the insertion.
    pub fn finish_day_link(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let Some(Offer {
            target: Some((id, rev)),
            request: Some(req),
            ..
        }) = self.menu.as_ref().and_then(|m| m.offer)
        else {
            return;
        };
        if self.disk.pending.get(&id) == Some(&req) && !self.disk.uncertain.contains(&id) {
            return;
        }
        let saved = !self.disk.pending.contains_key(&id)
            && !self.disk.uncertain.contains(&id)
            && !self.disk.failed.contains(&id)
            && self.tabs.iter().any(|tab| {
                self.workspace
                    .session(tab[0].id)
                    .is_ok_and(|s| s.doc().id == id && s.saved_revision() == Some(rev))
            });
        if saved && self.insert_day_link(w, cx).is_ok() {
            self.sync(cx);
            self.focus(w, cx);
        } else {
            self.menu = None;
            self.status.push_str(" · Daily note reference not inserted");
        }
        cx.notify();
    }
}

impl Desktop {
    pub(super) fn current_pair(&self) -> Option<[ViewId; 2]> {
        self.pair.filter(|p| {
            self.daily.current.is_none()
                && p.contains(&self.active().id)
                && p.iter().all(|v| self.locate(*v).is_some())
        })
    }
    pub(super) fn paired(&self) -> bool {
        self.current_pair().is_some() || self.tabs[self.tab].len() == 2
    }
    pub(super) fn columns(&self) -> Vec<(usize, usize)> {
        if let Some(pair) = self.current_pair() {
            pair.into_iter().filter_map(|id| self.locate(id)).collect()
        } else {
            (0..self.tabs[self.tab].len())
                .map(|side| (self.tab, side))
                .collect()
        }
    }
    pub(super) fn column(&self) -> usize {
        self.current_pair()
            .map_or(self.side, |p| usize::from(p[1] == self.active().id))
    }
    pub(super) fn shown(&self, id: ViewId, entity: gpui_kit::EntityId) -> Option<(usize, usize)> {
        let pos = if let Some(pair) = self.current_pair() {
            if !pair.contains(&id) {
                return None;
            }
            self.locate(id)?
        } else {
            (
                self.tab,
                self.tabs[self.tab].iter().position(|p| p.id == id)?,
            )
        };
        (self.tabs[pos.0][pos.1].view.entity_id() == entity).then_some(pos)
    }
    pub(super) fn return_from_source(&self) -> bool {
        self.current_pair().is_some_and(|pair| {
            self.returns.last().is_some_and(|r| {
                r.opened_pair == Some(pair)
                    && r.to != self.active().id
                    && self.active().zoom_epoch == r.source_zoom
            })
        })
    }
    pub(super) fn close_pair(&mut self, w: &mut Window, cx: &mut Context<Self>) -> Result<()> {
        while self.current_pair().is_some() {
            let count = self.returns.len();
            self.return_jump(w, cx)?;
            if self.returns.len() == count {
                self.pair = None;
                return Err(Error::Stale);
            }
        }
        Ok(())
    }
    pub(super) fn click_link(
        &mut self,
        entity: gpui_kit::EntityId,
        rev: u64,
        link: inline_link::Destination,
        beside: bool,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if self.chat.showing()
            || self.preview.is_some()
            || self.query.is_some()
            || self.page_filter.is_some()
            || self.field.is_some()
            || (self.nav.is_some() && !self.nav_docked(w.viewport_size().width.into()))
            || self.menu.is_some()
            || self.bullet_menu.is_some()
            || self.daily.picker.is_some()
            || self.daily.more.is_some()
            || self.daily.confirm.is_some()
            || self.daily.composing
            || self.daily.retained
            || self.disk.confirm.is_some()
            || self.disk.choosing
            || self.disk.publishing
            || self.calendar.visible
            || self.delegation.is_some()
            || self.repository.is_some()
            || self.tabs.iter().flatten().any(|p| p.marked)
        {
            return false;
        }
        let Some(source) = self
            .tabs
            .iter()
            .flatten()
            .find(|p| p.view.entity_id() == entity && p.map.revision == rev)
        else {
            return false;
        };
        let Some((tab, side)) = self.locate(source.id) else {
            return false;
        };
        let Ok(session) = self.workspace.session(source.id) else {
            return false;
        };
        let doc = session.doc();
        if doc.revision != rev {
            return false;
        }
        let target = match link {
            inline_link::Destination::Reference(t) => t,
            inline_link::Destination::Web(url) => {
                if self.daily.current.is_none() && self.shown(source.id, entity).is_none() {
                    return false;
                }
                let Some(checked) = libraline_editor::html::web_url(&url) else {
                    return false;
                };
                cx.open_url(&checked);
                return true;
            }
        };
        if !Graph::new(self.workspace.documents()).exists(target) {
            return false;
        }
        let same = doc.id == target.document;
        let original = self.daily.current.is_none().then(|| self.active().id);
        if self.daily.current.is_some() {
            let Some(day) = daily::parse(&doc.title) else {
                return false;
            };
            let key = self.daily.key(day);
            if side != 0 || !matches!(self.resolve_day(key),Ok(daily::Page::One(id)) if id==doc.id)
            {
                return false;
            }
            let flow = std::mem::take(self.daily.flow.get_mut());
            let result = self.open_day(key, w, cx);
            *self.daily.flow.get_mut() = flow;
            if result.is_err() || self.tab != tab || self.side != side {
                return false;
            }
        } else if self.shown(source.id, entity).is_none() {
            return false;
        }
        self.nav = None;
        (self.tab, self.side) = (tab, side);
        let new_peer = beside && same && self.tabs[tab].len() == 1;
        if new_peer {
            let Ok(peer) = self.pane(target.document, w, cx) else {
                return false;
            };
            self.tabs[tab].push(peer);
        }
        if self
            .jump_at(
                target,
                beside.then_some(if same { 1 - side } else { 0 }),
                cx,
            )
            .is_err()
        {
            self.status = "Unable to open the reference.".into();
            if new_peer {
                let peer = self.tabs[tab].pop().unwrap();
                let _ = self
                    .workspace
                    .close(peer.id, libraline_core::Close::IfClean);
            }
            return false;
        } else if let Some(ret) = self.returns.last_mut() {
            ret.temporary_peer = new_peer;
            if let Some(previous) = original {
                ret.from = previous;
            }
        }
        self.focus(w, cx);
        cx.notify();
        true
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct DateOrigin {
    owner: ViewId,
    entity: gpui_kit::EntityId,
    rev: u64,
    day: Option<daily::Key>,
    caret: Option<Point>,
}
impl Desktop {
    fn date_origin(&self) -> Result<DateOrigin> {
        if !self.diary_available()
            || self.daily.composing
            || self.daily.retained
            || self.daily.flow.borrow().hidden
            || self.disk.choosing
            || self.disk.publishing
            || self.disk.confirm.is_some()
            || self.repository.is_some()
            || self.calendar.visible
            || self.field.is_some()
            || self.tabs.iter().flatten().any(|p| p.marked)
        {
            return Err(Error::Stale);
        }
        let pane = self.active();
        let owner = pane.id;
        let session = self.workspace.session(owner)?;
        let (entity, caret) = if self.daily.unbound() {
            (
                self.daily.blank.as_ref().ok_or(Error::Stale)?.entity_id(),
                None,
            )
        } else {
            let sel = session.view(owner)?.selection.ok_or(Error::Range)?;
            let content = &session.doc().block(sel.focus.block)?.content;
            if sel.anchor != sel.focus
                || matches!(content.style, libraline_core::Style::Code { .. })
            {
                return Err(Error::Range);
            }
            (pane.view.entity_id(), Some(sel.focus))
        };
        Ok(DateOrigin {
            owner,
            entity,
            rev: session.doc().revision,
            day: self.daily.current,
            caret,
        })
    }
    fn day_target(&self, key: daily::Key) -> Result<Option<(Id, u64)>> {
        match self.resolve_day(key)? {
            daily::Page::Conflict(_) => Err(Error::Duplicate),
            daily::Page::Empty => Ok(None),
            daily::Page::One(id) => self
                .workspace
                .documents()
                .find(|d| d.id == id)
                .map(|d| Some((id, d.revision)))
                .ok_or(Error::Stale),
        }
    }
    fn prepare_date(&mut self, origin: DateOrigin, key: daily::Key, confirm: bool) -> Result<()> {
        let target = self.day_target(key)?;
        self.menu = Some(Menu {
            page: None,
            offer: Some(Offer {
                key,
                target,
                blank: origin.caret.is_none().then_some(origin),
                confirm,
                request: None,
            }),
            items: vec![],
            owner: origin.owner,
            revision: origin.rev,
            index: 0,
            source: origin.caret.map(|p| (p.block, p.gap..p.gap)),
            heading: "Target unsaved · Confirm again to save all content",
        });
        Ok(())
    }
    pub(super) fn offer_date(
        &mut self,
        origin: DateOrigin,
        key: daily::Key,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<()> {
        if self.date_origin()? != origin {
            return Err(Error::Stale);
        }
        if origin.caret.is_none() {
            if let Some((id, _)) = self.day_target(key)?
                && self.committed().contains(&Target::page(id))
            {
                return self.first_edit(
                    Content {
                        body: Body(vec![Target::page(id).span(String::new())]),
                        ..Default::default()
                    },
                    None,
                    w,
                    cx,
                );
            }
            return self.prepare_date(origin, key, true);
        }
        self.prepare_date(origin, key, false)?;
        self.choose_day_link(w, cx)
    }
    pub(super) fn start_date_link(
        &mut self,
        offset: Option<i8>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<()> {
        let origin = self.date_origin()?;
        if let Some(offset) = offset {
            self.calendar.refresh(chrono::Utc::now(), &chrono::Local);
            let key = self.daily.key(relative_day(self.calendar.today, offset)?);
            self.offer_date(origin, key, w, cx)
        } else {
            self.pick_day(cx)?;
            self.daily.insertion = Some(origin);
            Ok(())
        }
    }
}
fn relative_day(day: chrono::NaiveDate, offset: i8) -> Result<chrono::NaiveDate> {
    day.checked_add_signed(chrono::Duration::days(offset.into()))
        .ok_or(Error::Range)
}
#[test]
fn insert_date_relative() {
    use chrono::NaiveDate;
    let d = |year, month, day| NaiveDate::from_ymd_opt(year, month, day).unwrap();
    assert_eq!(relative_day(d(2026, 12, 31), 1), Ok(d(2027, 1, 1)));
    assert_eq!(relative_day(d(2028, 3, 1), -1), Ok(d(2028, 2, 29)));
    assert_eq!(relative_day(d(2028, 2, 29), 0), Ok(d(2028, 2, 29)));
}
