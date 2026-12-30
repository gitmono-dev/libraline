#[cfg(debug_assertions)]
mod probe;
mod projection;
mod ui;
use gpui_kit::{
    App, AppContext, Bounds, ClipboardItem, Context, Entity, EntityInputHandler, Focusable, Window,
    WindowBounds, WindowOptions, px, size,
};
use gpui_rich::prelude::*;
use libraline_core::{
    Body, Content, Edit, Error, Format, Id, Kind, Marks, Point, Result, Selection, Slot, ViewId,
    Workspace,
};
use libraline_editor::{Forest, move_by, ordered};
use projection::{Projection, project, text};

struct Pane {
    id: ViewId,
    view: Entity<RichDocumentView>,
    map: Projection,
    root: Option<Id>,
    y: f32,
    saved_y: f32,
    saved_anchor: Option<(Id, f32)>,
    restore_y: Option<f32>,
    typing: Option<Marks>,
    marked: bool,
}
#[derive(Clone, Copy)]
enum Op {
    Style(Format),
    New,
    Show(usize),
    Split,
    Other,
    Close,
    Rename,
    Source,
    Apply,
    Cancel,
    Undo,
    Redo,
    Indent,
    Outdent,
    Up,
    Down,
    Fold,
    Zoom,
    Back,
    ReturnPane(usize),
    Task,
    Toggle,
    Paragraph,
    Proposal,
    Decision,
    Enter,
    Break,
    Merge,
    Delete,
    Copy,
    CopyTree,
    Paste,
    Plain,
}
struct Field {
    source: Option<Id>,
    revision: u64,
    view: Entity<RichDocumentView>,
}
struct Desktop {
    #[cfg(debug_assertions)]
    probe: bool,
    workspace: Workspace,
    tabs: Vec<Vec<Pane>>,
    tab: usize,
    side: usize,
    field: Option<Field>,
    status: String,
    clipboard: Option<(String, Forest)>,
}
fn editor(doc: Document, cx: &mut Context<Desktop>) -> Entity<RichDocumentView> {
    cx.new(|cx| {
        RichDocumentView::new_with_config(
            doc,
            ViewConfig::default()
                .with_policy(InteractionPolicy::editable())
                .with_open_external_links(false),
            cx,
        )
    })
}
impl Desktop {
    fn new(w: &mut Window, cx: &mut Context<Self>) -> Self {
        let mut this = Self {
            #[cfg(debug_assertions)]
            probe: false,
            workspace: Workspace::default(),
            tabs: vec![],
            tab: 0,
            side: 0,
            field: None,
            status: String::new(),
            clipboard: None,
        };
        this.run(Op::New, w, cx).expect("initial document");
        this.sync(cx);
        #[cfg(debug_assertions)]
        if std::env::args_os().nth(1).as_deref() == Some(std::ffi::OsStr::new("--ll05-ime")) {
            this.prepare_probe(w, cx).unwrap();
            this.sync(cx);
        }
        this.focus(w, cx);
        this
    }
    fn active(&self) -> &Pane {
        &self.tabs[self.tab][self.side]
    }
    fn focus(&self, w: &mut Window, cx: &mut Context<Self>) {
        let view = self.field.as_ref().map_or(&self.active().view, |f| &f.view);
        w.focus(&view.read(cx).focus_handle(cx), cx)
    }
    fn pane(&mut self, doc: Id, w: &mut Window, cx: &mut Context<Self>) -> Result<Pane> {
        let id = self.workspace.open(doc)?;
        let mut map = Projection::default();
        let session = self.workspace.session(id)?;
        let initial = map.build(session.doc(), session.view(id)?, None);
        let view = editor(initial, cx);
        cx.on_focus(&view.read(cx).focus_handle(cx), w, move |this, _, cx| {
            if let Some(i) = this.tabs[this.tab].iter().position(|p| p.id == id) {
                this.side = i;
                cx.notify();
            }
        })
        .detach();
        cx.subscribe(&view, move |this, _, e: &RichDocumentEvent, cx| {
            if let RichDocumentEvent::ViewportChanged { scroll_y, .. } = e
                && let Some(p) = this.tabs.iter_mut().flatten().find(|p| p.id == id)
            {
                p.y = *scroll_y;
                if let Some((top, _)) = p.map.anchor(p.view.read(cx))
                    && let Ok(session) = this.workspace.session(id)
                    && let Ok(state) = session.view(id)
                    && session.doc().index(top).is_ok()
                    && state.scroll != Some(top)
                    && !p.marked
                {
                    let _ = this.workspace.update_view(
                        id,
                        p.map.revision,
                        state.selection,
                        Some(top),
                        state.folded.clone(),
                    );
                }
                if let Some(y) = p.restore_y.take() {
                    p.view.update(cx, |v, cx| {
                        v.dispatch_command(
                            RichCommand::ScrollBy {
                                delta_x: 0.,
                                delta_y: *scroll_y - y,
                            },
                            cx,
                        );
                    });
                }
            }
        })
        .detach();
        cx.observe_in(&view, w, move |this, v, w, cx| {
            let Some(i) = this.tabs[this.tab].iter().position(|p| p.id == id) else {
                return;
            };
            if v.read(cx).focus_handle(cx).is_focused(w) && this.side != i {
                this.side = i;
                cx.notify()
            }
            let marked = v.update(cx, |v, cx| v.marked_text_range(w, cx)).is_some();
            match this.receive(i, marked, cx) {
                Ok(true) => this.sync(cx),
                Ok(false) => {}
                Err(e) => {
                    this.status = format!("未接受输入 · {e}");
                    this.sync(cx)
                }
            }
            #[cfg(debug_assertions)]
            if this.probe
                && marked
                && i == 0
                && this.tab == 0
                && this.tabs[0].len() == 2
                && this.side == 0
            {
                this.inject_probe(w, cx);
            }
        })
        .detach();
        Ok(Pane {
            id,
            view,
            map,
            root: None,
            y: 0.,
            saved_y: 0.,
            saved_anchor: None,
            restore_y: None,
            typing: None,
            marked: false,
        })
    }
    fn receive(&mut self, i: usize, marked: bool, cx: &mut Context<Self>) -> Result<bool> {
        let peer_marked = self.tabs[self.tab]
            .iter()
            .enumerate()
            .any(|(j, p)| j != i && p.marked);
        let p = &mut self.tabs[self.tab][i];
        let id = p.id;
        let session = self.workspace.session(id)?;
        let state = session.view(id)?.clone();
        let d = session.doc();
        let rev = p.map.revision;
        let native = p.view.read(cx);
        if marked {
            if !p.marked {
                if !d.blocks.is_empty() {
                    self.workspace.begin_ime(id, rev)?
                }
                p.marked = true;
                cx.notify()
            }
            return Ok(false);
        }
        let changes = p.map.changes(native, d, state.selection);
        let selection = p.map.selection(native);
        let empty = d.blocks.is_empty();
        let mut changes = changes;
        for op in changes.iter_mut().flatten() {
            match op {
                Edit::Replace(block, range, body) if !body.is_empty() => {
                    let original = &d.block(*block)?.content.body;
                    let inherited = original.marks_at(range.start);
                    body.apply_marks(p.typing.as_ref().unwrap_or(&inherited));
                }
                Edit::Insert(_, c) if empty => {
                    if let Some(m) = &p.typing {
                        c.body.apply_marks(m)
                    }
                }
                _ => {}
            }
        }
        if p.marked {
            p.marked = false;
            self.workspace.cancel_ime(id)?;
            cx.notify()
        }
        let changes = changes?;
        if !changes.is_empty() {
            // The empty document has no persistent block for begin_ime.
            // Protect its shared placeholder at the native input boundary too.
            if empty && peer_marked {
                return Err(Error::Composing);
            }
            let next = self.workspace.edit(id, rev, changes)?;
            if empty && let Some(b) = self.workspace.session(id)?.doc().blocks.first() {
                let caret = Selection::caret(Point::new(b.id, b.content.body.len()));
                self.workspace
                    .update_view(id, next, Some(caret), None, Default::default())?
            }
            self.status.clear();
            return Ok(true);
        }
        if !empty && selection.is_some() && selection != state.selection {
            p.typing = None;
            self.workspace
                .update_view(id, rev, selection, state.scroll, state.folded)?;
            cx.notify()
        }
        Ok(false)
    }
    fn sync(&mut self, cx: &mut Context<Self>) {
        for (side, p) in self.tabs[self.tab].iter_mut().enumerate() {
            let session = self.workspace.session(p.id).unwrap();
            let d = session.doc();
            let state = session.view(p.id).unwrap();
            if p.typing.is_some()
                && side != self.side
                && p.map.selection(p.view.read(cx)).map(|s| s.focus.block)
                    != state.selection.map(|s| s.focus.block)
            {
                p.typing = None;
            }
            if let Some(root) = p.root
                && d.subtree(root).is_err()
            {
                p.root = None
            }
            let anchor = if side != self.side {
                p.map.anchor(p.view.read(cx)).and_then(|(old, offset)| {
                    let target = state.scroll.unwrap_or(old);
                    Some((
                        p.map.target(target)?,
                        if old == target { offset } else { 0. },
                    ))
                })
            } else {
                None
            };
            let mut doc = p.map.build(d, state, p.root);
            let mut selection = p.map.native(&doc, state.selection);
            if selection.is_none() && p.root.take().is_some() {
                doc = p.map.build(d, state, None);
                selection = p.map.native(&doc, state.selection)
            }
            if selection.is_none() {
                selection = Some(DocumentSelection::caret(
                    DocPos::top_level(doc.blocks()[0].id(), 0),
                    Affinity::Downstream,
                ))
            }
            p.view.update(cx, |v, cx| {
                project(v, doc, selection, p.marked, side != self.side, anchor, cx)
            })
        }
        cx.notify()
    }
    fn act(&mut self, op: Op, w: &mut Window, cx: &mut Context<Self>) {
        self.status.clear();
        if let Err(e) = self.run(op, w, cx) {
            self.status = match e {
                Error::Composing => "请先完成当前输入".into(),
                Error::EmptyHistory => "没有更多历史记录".into(),
                Error::Structure => "当前位置不支持该操作".into(),
                Error::Range => "请检查选区或输入内容".into(),
                _ => format!("未执行 · {e}"),
            }
        }
        self.sync(cx);
        self.focus(w, cx)
    }
    fn run(&mut self, op: Op, w: &mut Window, cx: &mut Context<Self>) -> Result<()> {
        use Op::*;
        if let Some(f) = &self.field {
            match op {
                Cancel => self.field = None,
                Apply | Enter => {
                    let value = text(&f.view.read(cx).document().blocks()[0]);
                    let edit = if let Some(id) = f.source {
                        let mut fields = value.splitn(3, '|').map(str::trim);
                        let [Some(category), Some(label), Some(locator)] =
                            [fields.next(), fields.next(), fields.next()]
                        else {
                            return Err(Error::Range);
                        };
                        Edit::SetKind(
                            id,
                            Kind::Source {
                                category: category.into(),
                                label: label.into(),
                                locator: locator.into(),
                            },
                        )
                    } else {
                        if value.trim().is_empty() {
                            return Err(Error::Range);
                        }
                        Edit::Rename(value.trim().into())
                    };
                    let result = self
                        .workspace
                        .edit(self.active().id, f.revision, vec![edit]);
                    if let Err(e) = result
                        && e != Error::NoChange
                    {
                        return Err(e);
                    }
                    self.field = None
                }
                _ => return Err(Error::Range),
            }
            return Ok(());
        }
        if matches!(op, New) {
            if !self.tabs.is_empty() && self.active().marked {
                return Err(Error::Composing);
            }
            let doc = self
                .workspace
                .create(format!("未命名 {}", self.tabs.len() + 1))?;
            let p = self.pane(doc, w, cx)?;
            self.workspace.edit(
                p.id,
                0,
                vec![Edit::Insert(Slot::default(), Content::default())],
            )?;
            self.tab = self.tabs.len();
            self.tabs.push(vec![p]);
            self.side = 0;
            return Ok(());
        }
        let p = self.active();
        let id = p.id;
        let rev = p.map.revision;
        let session = self.workspace.session(id)?;
        let state = session.view(id)?;
        let d = session.doc();
        let s = state
            .selection
            .unwrap_or(Selection::caret(Point::new(d.id, 0)));
        let at = s.focus.block;
        if p.marked || (d.blocks.is_empty() && self.tabs[self.tab].iter().any(|p| p.marked)) {
            return Err(Error::Composing);
        }
        // Text selections span visible rows only. Hidden descendants are
        // included solely by an explicit whole-subtree copy.
        if s.anchor.block != s.focus.block && matches!(op, Copy | Paste | Plain | Style(_)) {
            let (a, b) = ordered(d, s)?;
            let range = d.index(a.block)?..=d.index(b.block)?;
            let start = p
                .map
                .rows
                .iter()
                .position(|id| *id == a.block)
                .ok_or(Error::Range)?;
            if p.map
                .rows
                .get(start..start + range.clone().count())
                .is_none_or(|rows| {
                    rows.iter()
                        .copied()
                        .ne(d.blocks[range].iter().map(|r| r.id))
                })
            {
                return Err(Error::Structure);
            }
        }
        // Do not operate on invisible siblings or reparent outside the focused subtree.
        if p.root == Some(at) && matches!(op, Merge | Indent | Outdent | Up | Down) {
            return Err(Error::Structure);
        }
        if matches!(op, Outdent) && p.root.is_some() && d.parent(at)? == p.root {
            return Err(Error::Structure);
        }
        let mut ops = vec![];
        match op {
            New => unreachable!(),
            Style(f) if s.anchor == s.focus && f.heading().is_none() => {
                let mut marks = p.typing.clone().unwrap_or_else(|| {
                    d.block(at)
                        .map(|b| b.content.body.marks_at(s.focus.gap))
                        .unwrap_or_default()
                });
                let enable = !f.active(&marks);
                f.set(&mut marks, enable);
                self.tabs[self.tab][self.side].typing = Some(marks);
                return Ok(());
            }
            Style(f) if d.blocks.is_empty() => {
                let style = f.heading().ok_or(Error::Range)?;
                if style == libraline_core::Style::Body {
                    return Ok(());
                }
                ops.push(Edit::Insert(
                    Slot::default(),
                    Content {
                        style,
                        ..Default::default()
                    },
                ))
            }
            Style(f) => ops.push(Edit::Format(s, f)),
            Show(i) => {
                self.tab = i;
                self.side = 0
            }
            Split if self.tabs[self.tab].len() == 1 => {
                let peer = self.pane(d.id, w, cx)?;
                self.tabs[self.tab].push(peer);
                self.side = 1
            }
            Split | Other => self.side = (self.side + 1) % self.tabs[self.tab].len(),
            Close => {
                if self.tabs[self.tab].len() == 2 {
                    self.workspace.close(id, libraline_core::Close::IfClean)?;
                    self.tabs[self.tab].remove(self.side);
                    self.side = 0
                } else {
                    self.status = "草稿仅在内存中 · 已保留最后一栏".into()
                }
            }
            Rename | Source => {
                let mut doc = Document::new();
                let source = matches!(op, Source).then_some(at);
                let value = if source.is_some() {
                    match &d.block(at)?.content.kind {
                        Kind::Source {
                            category,
                            label,
                            locator,
                        } => format!("{category} | {label} | {locator}"),
                        _ => "网页 | 标题 | 地址".to_owned(),
                    }
                } else {
                    d.title.clone()
                };
                let mut body = InlineContent::empty();
                body.push_text(&value, InlineStyle::default());
                let local = doc.add_paragraph(body, Default::default());
                let view = editor(doc, cx);
                let sel = DocumentSelection::Text {
                    anchor: DocPos::top_level(local, 0),
                    focus: DocPos::top_level(local, value.len()),
                    goal_x: None,
                    stored_marks: None,
                    affinity: Affinity::Downstream,
                };
                view.update(cx, |v, cx| {
                    v.dispatch_command(RichCommand::SetSelection(Some(Box::new(sel))), cx);
                });
                self.field = Some(Field {
                    source,
                    revision: rev,
                    view,
                });
            }
            Apply | Cancel => {}
            Undo | Redo => {
                self.workspace.history_step(id, rev, matches!(op, Undo))?;
                self.tabs[self.tab][self.side].typing = None;
            }
            Zoom => {
                d.block(at)?;
                let p = &mut self.tabs[self.tab][self.side];
                if p.root.is_none() {
                    p.saved_y = p.y;
                    p.saved_anchor = p.map.anchor(p.view.read(cx));
                }
                p.root = Some(at)
            }
            ReturnPane(i) => {
                self.side = i;
                return self.run(Back, w, cx);
            }
            Back => {
                let p = &mut self.tabs[self.tab][self.side];
                if p.root.take().is_some() {
                    let y = p.saved_y;
                    let saved = p.saved_anchor.take();
                    self.sync(cx);
                    let p = &mut self.tabs[self.tab][self.side];
                    let target = saved
                        .and_then(|(id, offset)| p.map.position(p.view.read(cx), id, offset))
                        .unwrap_or(y);
                    p.restore_y = (target != p.y).then_some(target);
                    p.view
                        .update(cx, |v, cx| projection::scroll_to(v, target, cx));
                }
            }
            Fold => {
                let mut folded = state.folded.clone();
                if !folded.remove(&at) && d.subtree(at)?.len() > 1 {
                    folded.insert(at);
                }
                self.workspace.update_view(
                    id,
                    rev,
                    Some(Selection::caret(s.focus)),
                    state.scroll,
                    folded,
                )?
            }
            Copy | CopyTree => {
                let tree = matches!(op, CopyTree) || s.anchor == s.focus;
                let range = if tree {
                    let last = &d.blocks[d.subtree(at)?.end - 1];
                    Selection {
                        anchor: Point::new(at, 0),
                        focus: Point::new(last.id, last.content.body.len()),
                    }
                } else {
                    s
                };
                let f = Forest::copy(d, range)?;
                if !tree && range.anchor.block == range.focus.block {
                    self.clipboard = None;
                    cx.write_to_clipboard(ClipboardItem::new_string(f.text()))
                } else {
                    let tag = format!("libraline/{id:?}/{rev}/{at}");
                    cx.write_to_clipboard(ClipboardItem::new_string_with_metadata(
                        f.text(),
                        tag.clone(),
                    ));
                    self.clipboard = Some((tag, f))
                }
                self.status = "已复制".into();
            }
            Paste | Plain => {
                let item = cx.read_from_clipboard().ok_or(Error::Missing)?;
                let value = item.text().ok_or(Error::Missing)?;
                let local = self.clipboard.as_ref().filter(|(tag, f)| {
                    matches!(op, Paste) && item.metadata() == Some(tag) && f.text() == value
                });
                if s.anchor.block == s.focus.block
                    && local.is_none()
                    && !value.contains(['\n', '\r'])
                    && !d.blocks.is_empty()
                {
                    let (a, b) = ordered(d, s)?;
                    if a.block != b.block {
                        return Err(Error::Range);
                    }
                    let mut body = Body::from(value.as_str());
                    let inherited = d.block(at)?.content.body.marks_at(a.gap);
                    body.apply_marks(p.typing.as_ref().unwrap_or(&inherited));
                    ops.push(Edit::Replace(at, a.gap..b.gap, body));
                } else {
                    let f = local.map_or_else(|| Forest::plain(&value), |(_, f)| f.clone());
                    if d.blocks.is_empty() {
                        ops.push(Edit::Paste(Slot::default(), f.source, f.rows))
                    } else {
                        ops = f.paste(d, s)?
                    }
                }
            }
            Enter if d.blocks.is_empty() => {
                ops.push(Edit::Insert(Slot::default(), Content::default()))
            }
            Enter | Break => {
                let (a, b) = ordered(d, s)?;
                if a.block != b.block {
                    return Err(Error::Range);
                }
                if matches!(op, Break) {
                    ops.push(Edit::Replace(
                        at,
                        a.gap..b.gap,
                        libraline_editor::text_body("\n"),
                    ))
                } else {
                    if a != b {
                        ops.push(Edit::Replace(at, a.gap..b.gap, Body::default()))
                    }
                    ops.push(Edit::Split(a))
                }
            }
            Merge => ops.push(Edit::Merge(at)),
            Delete => ops.push(Edit::Delete(at)),
            Up | Down => ops.push(move_by(d, at, matches!(op, Down))?),
            Indent => ops.push(Edit::Indent(at)),
            Outdent => ops.push(Edit::Outdent(at)),
            Toggle => ops.push(Edit::Toggle(at)),
            Task | Paragraph | Proposal | Decision => ops.push(Edit::SetKind(
                at,
                match op {
                    Task => match d.block(at)?.content.kind {
                        Kind::Task { done: false } => Kind::Task { done: true },
                        Kind::Task { done: true } => Kind::Paragraph,
                        _ => Kind::Task { done: false },
                    },
                    Proposal => Kind::Proposal,
                    Decision => Kind::Decision,
                    _ => Kind::Paragraph,
                },
            )),
        }
        if !ops.is_empty() {
            self.workspace.edit(id, rev, ops)?;
            if !matches!(op, Style(_)) {
                self.tabs[self.tab][self.side].typing = None;
            }
        }
        Ok(())
    }
}
fn main() {
    gpui_kit::application().run(|cx: &mut App| {
        gpui_kit::init(cx);
        ui::register(cx);
        let bounds = Bounds::centered(None, size(px(1150.), px(760.)), cx);
        gpui_kit::open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                ..Default::default()
            },
            cx,
            |w, cx| cx.new(|cx| Desktop::new(w, cx)),
        )
        .unwrap();
        cx.activate(true);
    });
}

#[cfg(test)]
mod tests;
