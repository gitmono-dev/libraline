//! Date identity is derived from open sessions, never a second source of truth.
use super::*;
use chrono::{Datelike, NaiveDate};

#[derive(Default)]
pub struct Daily {
    pub enabled: bool,
    pub picker: Option<Key>,
    pub(super) insertion: Option<links::DateOrigin>,
    pub more: Option<usize>,
    pub confirm: Option<(Key, bool)>,
    pub(super) trail: Option<Trail>,
    pub flow: RefCell<daily_stream::Flow>,
    generation: u64,
    pub current: Option<Key>,
    pub bound: Option<Id>,
    pub blank: Option<Entity<RichDocumentView>>,
    pub composing: bool,
    pub engaged: bool,
    pub retained: bool,
    pub form: Option<Op>,
    pub image: Option<Raster>,
    previous: Option<ViewId>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Key(u64, pub NaiveDate);

#[derive(Debug, PartialEq, Eq)]
pub enum Page {
    Empty,
    One(Id),
    Conflict(Vec<Id>),
}

pub fn title(day: NaiveDate) -> String {
    format!("Daily · {day}")
}

pub fn parse(name: &str) -> Option<NaiveDate> {
    let iso = name.strip_prefix("Daily · ")?;
    let day = NaiveDate::parse_from_str(iso, "%Y-%m-%d").ok()?;
    ((1..=9999).contains(&day.year()) && name == title(day)).then_some(day)
}

impl Daily {
    pub fn switched(&mut self) {
        self.trail = None;
        self.generation += 1;
        self.leave();
    }
    pub fn key(&self, day: NaiveDate) -> Key {
        Key(self.generation, day)
    }
    pub fn ordinary(&self, name: &str) -> Result<()> {
        if self.enabled && parse(name.trim()).is_some() {
            return Err(Error::Duplicate);
        }
        Ok(())
    }
}

impl Desktop {
    // Rebuild the requested bucket on demand. A session cannot leave the
    // namespace during a write, so a pending title always has a live owner.
    pub fn resolve_day(&self, key: Key) -> Result<Page> {
        if !self.daily.enabled || key != self.daily.key(key.1) {
            return Err(Error::Stale);
        }
        if !(1..=9999).contains(&key.1.year()) {
            return Err(Error::Range);
        }
        let name = title(key.1);
        let docs: Vec<_> = self
            .workspace
            .documents()
            .filter(|d| d.title.trim() == name)
            .collect();
        Ok(match docs.as_slice() {
            [] => Page::Empty,
            [d] if d.title == name
                && (!self.disk.pending.contains_key(&d.id)
                    || self.disk.automatic == Some(d.id))
                && !self.disk.uncertain.contains(&d.id) =>
            {
                Page::One(d.id)
            }
            _ => Page::Conflict(docs.iter().map(|d| d.id).collect()),
        })
    }

    pub fn check_day_link(&self, id: Id) -> Result<()> {
        if !self.daily.enabled {
            return Ok(());
        }
        let doc = self
            .workspace
            .documents()
            .find(|d| d.id == id)
            .ok_or(Error::Missing)?;
        if let Some(day) = parse(doc.title.trim())
            && self.resolve_day(self.daily.key(day))? != Page::One(id)
        {
            return Err(Error::Duplicate);
        }
        Ok(())
    }
}

impl Desktop {
    pub fn diary_available(&self) -> bool {
        self.daily.enabled && self.disk.store.is_some()
    }

    pub fn open_diary(&mut self, w: &mut Window, cx: &mut Context<Self>) -> Result<()> {
        self.calendar.refresh(chrono::Utc::now(), &chrono::Local);
        self.open_day(self.daily.key(self.calendar.today), w, cx)
    }

    fn full_days(&mut self, cx: &mut Context<Self>) {
        let current = (self.tab, self.side);
        for i in 0..self.tabs.len() {
            let p = &mut self.tabs[i][0];
            if p.root.is_some()
                && self
                    .workspace
                    .session(p.id)
                    .is_ok_and(|s| parse(&s.doc().title).is_some())
            {
                p.root = None;
                p.saved_anchor = None;
                self.tab = i;
                self.side = 0;
                self.sync(cx);
            }
        }
        (self.tab, self.side) = current;
    }

    pub fn open_day(&mut self, key: Key, w: &mut Window, cx: &mut Context<Self>) -> Result<()> {
        if !self.diary_available() || self.disk.choosing || self.repository.is_some() {
            return Err(Error::Dirty);
        }
        if self.daily.retained {
            return Err(Error::Dirty);
        }
        if self.daily.composing || self.tabs.iter().flatten().any(|p| p.marked) {
            return Err(Error::Composing);
        }
        let page = self.resolve_day(key)?;
        // Re-entry abandons preview navigation. Restore the previous views and
        // release any temporary same-document peer before capturing the stream.
        self.close_pair(w, cx)?;
        if self.daily.current.is_none() {
            self.full_days(cx);
            self.daily.trail = None;
            self.daily.previous = Some(self.active().id);
        }
        self.daily.blank = None;
        self.daily.bound = None;
        match page {
            Page::One(id) => {
                self.tab = self
                    .tabs
                    .iter()
                    .position(|tab| {
                        self.workspace
                            .session(tab[0].id)
                            .is_ok_and(|s| s.doc().id == id)
                    })
                    .ok_or(Error::Stale)?;
                self.side = 0;
                self.daily.bound = Some(id);
            }
            Page::Empty => self.init_blank(key, w, cx),
            Page::Conflict(_) => {
                self.status = "Title conflict or pending save. Check the original.".into()
            }
        }
        self.calendar.visible = false;
        self.board.task = None;
        self.board.memory = None;
        self.daily.engaged = false;
        self.pair = None;
        self.daily.current = Some(key);
        self.daily.flow.get_mut().reset(key);
        Ok(())
    }

    pub fn resume_editor(&mut self) {
        if let Some(previous) = self.daily.previous {
            for (i, t) in self.tabs.iter().enumerate() {
                if let Some(j) = t.iter().position(|p| p.id == previous) {
                    self.tab = i;
                    self.side = j;
                    break;
                }
            }
        }
        self.daily.leave()
    }

    fn init_blank(&mut self, key: Key, w: &mut Window, cx: &mut Context<Self>) {
        let mut doc = Document::new();
        doc.config.horizontal_layout = gpui_rich::model::style::HorizontalLayout::Fill;
        // Center a 15px insertion caret on the 21px hint line without
        // changing the hit area or drawing over the native IME.
        doc.config.fill_margins_pt = gpui_rich::model::style::Edges::all(0.);
        let mut style = BlockStyle::named(HINT_STYLE);
        style.line_height = Some(gpui_rich::model::style::LineHeight::ExactPt(15.75));
        let block = doc.add_paragraph(InlineContent::empty(), style);
        let view = self.writing_editor(doc, cx);
        view.update(cx, |v, c| {
            v.dispatch_command(
                RichCommand::SetSelection(Some(Box::new(DocumentSelection::caret(
                    DocPos::top_level(block, 0),
                    Affinity::Downstream,
                )))),
                c,
            );
        });
        cx.observe_in(&view, w, move |h, v, w, c| {
            if h.daily.current != Some(key) || h.daily.blank.as_ref() != Some(&v) {
                return;
            }
            let marked = v.update(c, |v, c| v.marked_text_range(w, c)).is_some();
            let was = std::mem::replace(&mut h.daily.composing, marked);
            if was != marked {
                c.notify();
            }
            if marked {
                h.daily.engaged = true;
                return;
            }
            let value = v
                .read(c)
                .document()
                .blocks()
                .iter()
                .map(text)
                .collect::<Vec<_>>()
                .join("\n");
            h.daily.retained = false;
            if value.is_empty() {
                return;
            }
            if !was && matches!(value.as_str(), "/" | "／") {
                h.init_blank(key, w, c);
                h.act(Op::Commands { typed_slash: true }, w, c);
                return;
            }
            match h.materialize(&value, w, c) {
                Ok(()) => {
                    let _ = h.complete();
                    h.sync(c);
                    h.focus(w, c);
                }
                Err(e) => {
                    h.daily.retained = true;
                    h.status = format!("First edit failed. Keep your draft and retry · {e}");
                    c.notify()
                }
            }
        })
        .detach();
        self.daily.blank = Some(view);
    }

    pub fn materialize(
        &mut self,
        value: &str,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<()> {
        self.first_edit(
            Content {
                body: libraline_editor::text_body(value),
                ..Default::default()
            },
            None,
            w,
            cx,
        )
    }

    // A rejected paste must not turn either the placeholder or its source into a dirty page.
    pub fn first_edit(
        &mut self,
        content: Content,
        action: Option<Op>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<()> {
        self.first_transaction(Edit::Insert(Slot::default(), content), action, w, cx)
    }
    pub(super) fn first_transaction(
        &mut self,
        edit: Edit,
        action: Option<Op>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<()> {
        let previous = (self.tab, self.side);
        let blank = self.daily.blank.clone();
        let key = self.daily.current.ok_or(Error::Stale)?;
        if self.daily.composing {
            return Err(Error::Composing);
        }
        if self.daily.blank.is_none() || self.resolve_day(key)? != Page::Empty {
            return Err(Error::Duplicate);
        }
        let replace = self.pristine()
            && self.disk.pending.is_empty()
            && self.disk.uncertain.is_empty()
            && self.disk.failed.is_empty();
        let doc = self.workspace.create(title(key.1))?;
        let pane = self.pane(doc, w, cx)?;
        let id = pane.id;
        let revision = match self.workspace.edit(id, 0, vec![edit]) {
            Ok(r) => r,
            Err(e) => {
                self.workspace.close(id, libraline_core::Close::Discard)?;
                return Err(e);
            }
        };
        self.tab = self.tabs.len();
        self.side = 0;
        self.tabs.push(vec![pane]);
        self.daily.blank = None;
        self.daily.bound = Some(doc);
        self.disk.confirm = None;
        let first = &self.workspace.session(id)?.doc().blocks[0];
        let caret = Selection::caret(Point::new(first.id, first.content.body.len()));
        self.workspace
            .update_view(id, revision, Some(caret), None, Default::default())?;
        self.sync(cx);
        if let Some(op) = action {
            let result = self.run(op, w, cx);
            if self.workspace.session(id)?.doc().revision == revision {
                self.workspace.close(id, libraline_core::Close::Discard)?;
                self.tabs.pop();
                self.forget_pane(id);
                (self.tab, self.side) = previous;
                self.daily.blank = blank;
                self.daily.bound = None;
                return result;
            }
        }
        if replace {
            self.tab -= 1;
            for old in self.tabs.remove(0) {
                self.workspace
                    .close(old.id, libraline_core::Close::Discard)?;
                self.forget_pane(old.id);
            }
        }
        self.sync(cx);
        Ok(())
    }
}
impl Daily {
    pub fn leave(&mut self) {
        self.more = None;
        self.picker = None;
        self.insertion = None;
        self.confirm = None;
        self.form = None;
        self.image = None;
        self.current = None;
        self.flow = Default::default();
        self.previous = None;
        self.blank = None;
        self.bound = None;
        self.composing = false;
        self.retained = false;
    }
    pub fn unbound(&self) -> bool {
        self.current.is_some() && self.bound.is_none()
    }
}

impl Desktop {
    pub fn blank_prompt(&mut self, op: Op, w: &mut Window, cx: &mut Context<Self>) -> Result<()> {
        self.daily.engaged = true;
        if matches!(op, Op::Image) {
            let origin = self.daily.blank.clone().ok_or(Error::Stale)?;
            let chosen = cx.prompt_for_paths(disk::picker(true, "Select a PNG or JPEG"));
            cx.spawn_in(w, async move |weak, cx| {
                let Ok(Ok(Some(paths))) = chosen.await else {
                    return;
                };
                let Some(path) = paths.into_iter().next() else {
                    return;
                };
                let alt = path
                    .file_name()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .into_owned();
                let image = cx
                    .background_executor()
                    .spawn(async move { Raster::read(&path) })
                    .await;
                let _ = weak.update_in(cx, |h, w, c| {
                    if h.daily.blank.as_ref() != Some(&origin)
                        || h.daily.composing
                        || h.daily.retained
                        || h.field.is_some()
                        || h.nav.is_some()
                        || h.disk.choosing
                        || h.disk.confirm.is_some()
                    {
                        return;
                    }
                    if let Ok(image) = image {
                        h.daily.image = Some(image);
                        h.daily.form = Some(op);
                        h.show_field(None, None, alt, c);
                        h.focus(w, c);
                    } else {
                        h.status = "Image unavailable. Select a valid PNG or JPEG.".into();
                    }
                    c.notify();
                });
            })
            .detach();
        } else {
            self.daily.form = Some(op);
            self.show_field(
                None,
                None,
                match op {
                    Op::Link => " | https://",
                    Op::Source => "Web | Title | URL",
                    _ => "",
                }
                .into(),
                cx,
            );
        }
        Ok(())
    }

    pub fn blank_form(&mut self, op: Op, w: &mut Window, cx: &mut Context<Self>) -> Result<()> {
        use libraline_core::Span;
        if !matches!(op, Op::Cancel) {
            if !matches!(op, Op::Apply | Op::Enter) {
                return Err(Error::Stale);
            }
            let f = self.field.as_ref().ok_or(Error::Stale)?;
            if f.view
                .update(cx, |v, c| v.marked_text_range(w, c))
                .is_some()
            {
                return Err(Error::Composing);
            }
            let value = text(&f.view.read(cx).document().blocks()[0]);
            let mut content = Content::default();
            match self.daily.form {
                Some(Op::Source) => {
                    let mut parts = value
                        .splitn(3, '|')
                        .map(str::trim)
                        .filter(|s| !s.is_empty());
                    content.kind = Kind::Source {
                        category: parts.next().ok_or(Error::Range)?.into(),
                        label: parts.next().ok_or(Error::Range)?.into(),
                        locator: parts.next().ok_or(Error::Range)?.into(),
                    };
                }
                Some(Op::Formula) if !value.trim().is_empty() => {
                    content.body = Body(vec![Span::Formula(value.into())])
                }
                Some(Op::Link) => {
                    let (label, url) = value.rsplit_once('|').ok_or(Error::Range)?;
                    if label.trim().is_empty() {
                        return Err(Error::Range);
                    }
                    let href = libraline_editor::html::web_url(url).ok_or(Error::Range)?;
                    content.body = Body(vec![Span::Text(
                        label.trim_end().into(),
                        Marks {
                            href: Some(href),
                            ..Default::default()
                        },
                    )]);
                }
                Some(Op::Image) => {
                    let image = self.daily.image.as_ref().ok_or(Error::Stale)?;
                    content.body = Body(vec![Span::Image {
                        asset: image.key.clone(),
                        alt: value.into(),
                    }]);
                    self.assets.borrow_mut().insert(image.clone());
                }
                _ => return Err(Error::Range),
            }
            self.first_edit(content, None, w, cx)?;
        }
        self.daily.form = None;
        self.daily.image = None;
        self.field = None;
        Ok(())
    }
}

pub(super) struct Trail {
    day: Key,
    target: Id,
    doc: Option<Id>,
    pane: ViewId,
    previous: Option<ViewId>,
    flow: daily_stream::Flow,
    selection: Option<Selection>,
    depth: usize,
}

impl Desktop {
    pub fn single_day(
        &mut self,
        key: Key,
        doc: Option<Id>,
        split: bool,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<()> {
        if !self.diary_available()
            || self.daily.current.is_none()
            || self.daily.retained
            || self.daily.composing
            || self.active().marked
            || self.disk.choosing
        {
            return Err(Error::Stale);
        }
        let page = self.resolve_day(key)?;
        if doc.is_none() && page == Page::Empty {
            self.daily.confirm = Some((key, split));
            self.daily.engaged = true;
            return Ok(());
        }
        let id = doc.ok_or(Error::Stale)?;
        if page != Page::One(id)
            && !(self.daily.bound == Some(id) && self.daily.current == Some(key))
        {
            return Err(Error::Stale);
        }
        let tab = self
            .tabs
            .iter()
            .position(|t| {
                self.workspace
                    .session(t[0].id)
                    .is_ok_and(|s| s.doc().id == id)
            })
            .ok_or(Error::Stale)?;
        if self.tabs[tab].iter().any(|p| p.marked) {
            return Err(Error::Composing);
        }
        if !split && self.tabs[tab].len() == 2 {
            let peer = self.tabs[tab][1].id;
            self.workspace.close(peer, libraline_core::Close::IfClean)?;
            self.tabs[tab].pop();
            self.forget_pane(peer);
            if self.tab == tab {
                self.side = 0;
            }
        }
        self.capture_stream(id)?;
        self.tab = tab;
        self.side = 0;
        if split {
            self.run(Op::Split, w, cx)?
        }
        Ok(())
    }

    pub fn push_stream(&mut self) -> Result<()> {
        self.capture_stream(self.daily.bound.ok_or(Error::Stale)?)
    }

    fn capture_stream(&mut self, target: Id) -> Result<()> {
        self.daily.trail = Some(self.take_stream(target)?);
        Ok(())
    }

    pub(super) fn take_stream(&mut self, target: Id) -> Result<Trail> {
        let day = self.daily.current.ok_or(Error::Stale)?;
        let doc = self.daily.bound;
        let pane = self.active().id;
        let session = self.workspace.session(pane)?;
        if doc.is_some_and(|id| session.doc().id != id) {
            return Err(Error::Stale);
        }
        let selection = session.view(pane)?.selection;
        let trail = Trail {
            target,
            day,
            doc,
            pane,
            selection,
            previous: self.daily.previous,
            flow: std::mem::take(self.daily.flow.get_mut()),
            depth: self.returns.len(),
        };
        self.daily.leave();
        Ok(trail)
    }

    pub fn back_to_stream(&mut self, w: &mut Window, cx: &mut Context<Self>) -> Result<bool> {
        let Some(t) = self.daily.trail.as_ref() else {
            return Ok(false);
        };
        if self.daily.current.is_some()
            || !self.diary_available()
            || (t.doc.is_some() && self.active().root.is_some())
            || self.returns.len() > t.depth
            || self.workspace.session(self.active().id)?.doc().id != t.target
        {
            return Ok(false);
        }
        if self.tabs.iter().flatten().any(|p| p.marked) {
            return Err(Error::Composing);
        }
        if self.daily.key(t.day.1) != t.day {
            return Err(Error::Stale);
        }
        let origin = self
            .tabs
            .iter()
            .enumerate()
            .find_map(|(i, tab)| tab.iter().position(|p| p.id == t.pane).map(|j| (i, j)));
        if t.doc.is_none() {
            let t = self.daily.trail.take().unwrap();
            if let Some((i, j)) = origin {
                self.tab = i;
                self.side = j;
            }
            self.open_day(t.day, w, cx)?;
            self.daily.previous = t.previous;
            *self.daily.flow.get_mut() = t.flow;
            self.daily.engaged = true;
            return Ok(true);
        }
        let (tab, side) = origin
            .or_else(|| {
                self.tabs
                    .iter()
                    .position(|tab| {
                        self.workspace
                            .session(tab[0].id)
                            .is_ok_and(|s| Some(s.doc().id) == t.doc)
                    })
                    .map(|i| (i, 0))
            })
            .ok_or(Error::Stale)?;
        let view = self.tabs[tab][side].id;
        let s = self.workspace.session(view)?;
        let d = s.doc();
        if Some(d.id) != t.doc || d.title != title(t.day.1) {
            return Err(Error::Stale);
        }
        let state = s.view(view)?;
        let clamp = |p: Point| {
            Some(Point::new(
                p.block,
                p.gap.min(d.block(p.block).ok()?.content.body.len()),
            ))
        };
        if let Some(selection) = t.selection.and_then(|s| {
            Some(Selection {
                anchor: clamp(s.anchor)?,
                focus: clamp(s.focus)?,
            })
        }) {
            self.workspace.update_view(
                view,
                d.revision,
                Some(selection),
                state.scroll,
                state.folded.clone(),
            )?;
        }
        let t = self.daily.trail.take().unwrap();
        self.tab = tab;
        self.side = side;
        self.full_days(cx);
        self.daily.previous = t.previous;
        self.daily.current = Some(t.day);
        self.daily.bound = t.doc;
        self.daily.engaged = true;
        *self.daily.flow.get_mut() = t.flow;
        Ok(true)
    }

    pub fn confirm_day(&mut self, op: Op, w: &mut Window, cx: &mut Context<Self>) -> Result<()> {
        let (key, split) = self.daily.confirm.ok_or(Error::Stale)?;
        if matches!(op, Op::Cancel) {
            self.daily.confirm = None;
            return Ok(());
        }
        if !matches!(op,Op::MakeDay(k) if k==key) || self.resolve_day(key)? != Page::Empty {
            return Err(Error::Stale);
        }
        self.daily.confirm = None;
        if self.daily.current != Some(key) {
            self.open_day(key, w, cx)?;
        }
        self.materialize("", w, cx)?;
        self.single_day(key, self.daily.bound, split, w, cx)
    }
}

pub(super) const HINT_STYLE: gpui_rich::model::style::StyleId =
    gpui_rich::model::style::StyleId(1001);
