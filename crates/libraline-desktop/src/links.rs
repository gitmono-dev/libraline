use super::*;
use libraline_core::{
    Span,
    graph::{Graph, Target},
};
use std::{collections::BTreeSet, ops::Range};
use unicode_segmentation::UnicodeSegmentation;

#[derive(Clone, Copy)]
struct Offer {
    key: daily::Key,
    target: Option<(Id, u64)>,
    confirm: bool,
    request: Option<Id>,
}
impl Menu {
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
    offer: Option<Offer>,
    pub items: Vec<(Target, libraline_core::graph::Hit, bool)>,
    pub index: usize,
    pub heading: &'static str,
    owner: ViewId,
    revision: u64,
    source: Option<(Id, Range<usize>)>,
}
pub struct Return {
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
fn under(body: &Body, s: Selection) -> Result<(Range<usize>, Target, String)> {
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
        let Ok(session) = self.workspace.session(self.active().id) else {
            return;
        };
        let refs = session
            .doc()
            .blocks
            .iter()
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
                    key,
                    target,
                    confirm: false,
                    request: None,
                })
            })
        } else {
            None
        };
        let items = Graph::new(self.workspace.documents())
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
        self.menu = Some(Menu {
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
    fn locate(&self, id: ViewId) -> Option<(usize, usize)> {
        self.tabs
            .iter()
            .enumerate()
            .find_map(|(i, t)| Some((i, t.iter().position(|p| p.id == id)?)))
    }
    pub fn jump(&mut self, t: Target, cx: &mut Context<Self>) -> Result<()> {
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
        let side = if self.tab == tab { self.side } else { 0 };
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
        if ret.to != self.active().id {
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
        if let Some(stream) = self.returns.pop().unwrap().stream {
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

    fn insert_day_link(&mut self) -> Result<()> {
        let (id, _) = self.link_source()?.target.ok_or(Error::Missing)?;
        let target = Target::page(id);
        if !self.committed().contains(&target) {
            return Err(Error::Dirty);
        }
        let m = self.menu.take().ok_or(Error::Missing)?;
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
        let mut o = self.link_source()?;
        if o.request.is_some() {
            return Err(Error::Dirty);
        }
        if let Some((id, _)) = o.target
            && self.committed().contains(&Target::page(id))
        {
            return self.insert_day_link();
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
        let source = (self.tab, self.side);
        self.tab = tab;
        self.side = 0;
        self.sync(cx);
        let result = self.save_active(w, cx);
        (self.tab, self.side) = source;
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
    pub fn finish_day_link(&mut self, cx: &mut Context<Self>) {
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
        if saved && self.insert_day_link().is_ok() {
            self.sync(cx);
        } else {
            self.menu = None;
            self.status.push_str(" · Daily note reference not inserted");
        }
        cx.notify();
    }
}
