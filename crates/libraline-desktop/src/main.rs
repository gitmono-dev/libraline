mod appearance;
mod calendar;
mod collaboration;
mod commands;
mod daily;
mod daily_stream;
mod delegation;
mod disk;
mod inline_link;
mod links;
#[cfg(target_os = "macos")]
mod measure;
#[cfg(target_os = "macos")]
mod native_lock;
mod repository;
mod search;
use disk::{Disk, Intent};
mod assets;
mod media;
#[cfg(debug_assertions)]
mod probe;
mod projection;
use assets::{Assets, Raster};
use std::{cell::RefCell, rc::Rc};
mod home;
mod locale;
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
    zoom_epoch: u64,
    host: gpui_kit::WeakEntity<Desktop>,
    id: ViewId,
    view: Entity<RichDocumentView>,
    map: Projection,
    root: Option<Id>,
    y: f32,
    saved_y: f32,
    saved_anchor: Option<projection::Bookmark>,
    restore_y: Option<(f32, Option<(Id, f32)>)>,
    reveal: Option<(Id, u8)>,
    typing: Option<Marks>,
    marked: bool,
}
#[derive(Clone, Copy)]
enum Op {
    ChatGPT,
    Workspaces,
    ClearWorkspace,
    CycleWorkspace(bool),
    SelectWorkspace(usize),
    CreateFound(gpui_kit::EntityId, u64),
    Settings,
    ShortcutTab(bool),
    Star,
    Tools,
    Pages,
    PageOrder(gpui_kit::EntityId, ui::pages::Column),
    PageHit(gpui_kit::EntityId, Id),
    BrowseDay(daily::Key),
    Sidebar,
    QueryPages,
    SaveTemplate,
    InsertTemplate,
    UseTemplate(Id),
    PreviewReference,
    FilterPage,
    FocusWriting,
    Overview,
    Graph(ui::overview::Action),
    Evidence(repository::Action),
    Daily,
    Diary,
    Original(daily::Key, Id),
    PickDay,
    InsertDay(Option<i8>),
    DateMove(daily::Key, daily::Key),
    DateGo(daily::Key, daily::Key),
    SingleDay(daily::Key, Option<Id>),
    MakeDay(daily::Key),
    JumpFocus,
    RetryDays,
    Resume,
    Schedule,
    Visit(Id, Id, u64),
    Memory,
    Browse,
    RebuildMemory,
    MemoryNext(bool),
    MemoryKind,
    MemoryEdit(bool),
    MemoryJump,
    CrossPick,
    CrossStop(Id),
    CrossLock,
    CloseMemory,
    Suppress(libraline_core::candidate::Suppression),
    Collaborate,
    HideBoard,
    Share(Id, usize, Id, u64),
    Unshare(Id),
    Transition(libraline_core::workflow::Change),
    Review(Id, usize, libraline_core::review::Action),
    Delegate(delegation::Choice),
    Commands { typed_slash: bool },
    Execute(usize, gpui_kit::EntityId, u64),
    InsertTrigger(&'static str),
    CommandPage(bool),
    Search,
    SearchPage(bool),
    Found(libraline_core::graph::Target),
    Choose(usize),
    Backlinks(bool),
    CopyRef,
    Follow,
    Alias,
    RemoveRef,
    Save,
    Export,
    Backup,
    Restore,
    Upgrade,
    UpgradeEvidence,
    OpenWorkspace,
    CreateWorkspace,
    DiscardAll,
    CancelExit,
    Style(Format),
    New,
    Show(usize),
    Split,
    Other,
    Close,
    Rename,
    Source,
    Excerpt,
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
    Erase { forward: bool },
    Delete,
    Copy,
    CopyTree,
    Paste,
    Plain,
    CodeBlock,
    Link,
    Unlink,
    OpenLink,
    Formula,
    Image,
    ImageAlt,
}
struct Field {
    anchor: Option<Bounds<gpui_kit::Pixels>>,
    window: std::cell::Cell<Option<gpui_kit::Size<gpui_kit::Pixels>>>,
    overview: Option<ui::overview::Map>,
    switcher: Option<home::Switcher>,
    title: bool,
    settings: bool,
    excerpt: Option<disk::Excerpt>,
    memory: Option<collaboration::Browser>,
    date: Option<(Id, libraline_core::access::Schedule)>,
    review: Option<collaboration::Confirmation>,
    palette: Option<commands::Palette>,
    search: Option<search::Search>,
    detail: Option<media::Target>,
    source: Option<Id>,
    revision: u64,
    view: Entity<RichDocumentView>,
}
impl Field {
    fn inline_prompt(&self) -> bool {
        self.source.is_some() || self.detail.is_some() || self.date.is_some()
    }
}
struct Desktop {
    chat: chatgpt::State,
    shortcut_filter: Option<Entity<RichDocumentView>>,
    bullet_menu: Option<ui::block_menu::Menu>,
    bullet_scroll: gpui_kit::ScrollHandle,
    autosave: bool,
    recents: home::Recents,
    prefs: home::Preferences,
    repo_evidence: bool,
    repository: Option<repository::Panel>,
    experimental: bool,
    #[cfg(target_os = "macos")]
    native_lock: Option<native_lock::Monitor>,
    font: appearance::WritingFont,
    nav: Option<usize>,
    panel_focus: gpui_kit::FocusHandle,
    nav_focus: gpui_kit::FocusHandle,
    nav_scroll: gpui_kit::ScrollHandle,
    daily: daily::Daily,
    last_title: String,
    calendar: calendar::Calendar,
    board: collaboration::Board,
    delegation: Option<delegation::Panel>,
    #[cfg(target_os = "macos")]
    measurement: Option<measure::Measurement>,
    #[cfg(target_os = "macos")]
    replay: Option<measure::Replay>,
    menu: Option<links::Menu>,
    mention_offset: usize,
    mention: Option<ui::references::Mention>,
    references: Option<gpui_kit::EntityId>,
    templates: std::collections::BTreeMap<Id, libraline_editor::Template>,
    query_epoch: u64,
    preview: Option<std::rc::Rc<ui::references::Preview>>,
    query: Option<ui::query_builder::Builder>,
    page_filter: Option<ui::filters::Filter>,
    focus_writing: bool,
    pair: Option<[ViewId; 2]>,
    returns: Vec<links::Return>,
    disk: Disk,
    #[cfg(debug_assertions)]
    probe: bool,
    assets: Rc<RefCell<Assets>>,
    prune: bool,
    workspace: Workspace,
    tabs: Vec<Vec<Pane>>,
    tab: usize,
    side: usize,
    field: Option<Field>,
    status: String,
    clipboard: Option<(String, Forest, bool)>,
    #[cfg(test)]
    html: Option<String>,
}
fn empty_leaf(d: &libraline_core::Document, id: Id) -> Result<bool> {
    let c = &d.block(id)?.content;
    Ok(c.body.is_empty()
        && matches!(c.kind, Kind::Paragraph | Kind::Task { .. })
        && d.subtree(id)?.len() == 1)
}

// Native text editing handles individual characters. Structural erasure must
// go through the workspace so both panes, history and persistence agree.
fn erase_blocks(
    d: &libraline_core::Document,
    selection: Selection,
    forward: bool,
    visible: &[Id],
) -> Result<Vec<Edit>> {
    let (a, b) = ordered(d, selection)?;
    let first = d.index(a.block)?;
    let last = d.index(b.block)?;
    let left = &d.blocks[first];
    let mut edits = vec![];
    if first != last {
        // The caller verified that the entire selected interval is visible.
        // Remove whole trees only. A partially selected boundary keeps its
        // identity, especially when it owns unselected descendants.
        let right = &d.blocks[last];
        let keep_left = a.gap != 0;
        // An end at gap zero excludes even an empty task. Its marker is
        // metadata and the text range does not include it.
        let has_children = d.subtree(b.block)?.len() > 1;
        let keep_right = b.gap == 0 || b.gap < right.content.body.len() || has_children;
        let start = first + usize::from(keep_left);
        let end = last + usize::from(!keep_right);
        // Split the range into complete sibling forests. When the selection
        // ends inside a tree, keep its ancestors for the surviving children.
        let mut i = start;
        while i < end {
            let row = &d.blocks[i];
            let mut stop = i + 1;
            while stop < end && d.blocks[stop].depth > row.depth {
                stop += 1;
            }
            if d.blocks
                .get(stop)
                .is_some_and(|next| next.depth > row.depth)
            {
                if !row.content.body.is_empty() {
                    edits.push(Edit::Replace(
                        row.id,
                        0..row.content.body.len(),
                        Body::default(),
                    ));
                }
                if matches!(row.content.kind, Kind::Task { .. }) {
                    edits.push(Edit::SetKind(row.id, Kind::Paragraph));
                }
                i += 1;
                continue;
            }
            while stop < end && d.blocks[stop].depth == row.depth {
                let mut next = stop + 1;
                while next < end && d.blocks[next].depth > row.depth {
                    next += 1;
                }
                if d.blocks.get(next).is_some_and(|b| b.depth > row.depth) {
                    break;
                }
                stop = next;
            }
            edits.push(Edit::DeleteForest(row.id, d.blocks[stop - 1].id));
            i = stop;
        }
        if keep_left && a.gap < left.content.body.len() {
            edits.push(Edit::Replace(
                a.block,
                a.gap..left.content.body.len(),
                Body::default(),
            ));
        }
        if keep_right && b.gap > 0 {
            edits.push(Edit::Replace(b.block, 0..b.gap, Body::default()));
        }
        if keep_left
            && keep_right
            && !has_children
            && d.parent(a.block)? == d.parent(b.block)?
            && left.content.kind == Kind::Paragraph
            && right.content.kind == Kind::Paragraph
            && left.content.style == right.content.style
        {
            edits.push(Edit::Merge(b.block));
        }
        return Ok(edits);
    }
    if a != b || a.gap != if forward { left.content.body.len() } else { 0 } {
        return Err(Error::Stale);
    }
    if empty_leaf(d, a.block)? {
        return Ok(vec![Edit::Delete(a.block)]);
    }
    if !forward && matches!(left.content.kind, Kind::Task { .. }) {
        return Ok(vec![Edit::SetKind(a.block, Kind::Paragraph)]);
    }
    let i = visible
        .iter()
        .position(|id| *id == a.block)
        .ok_or(Error::Stale)?;
    let neighbor = if forward {
        visible.get(i + 1)
    } else {
        i.checked_sub(1).and_then(|i| visible.get(i))
    };
    let Some(&other) = neighbor else {
        return Ok(edits);
    };
    let next = d.block(other)?;
    if next.depth != left.depth || d.parent(a.block)? != d.parent(other)? {
        return Ok(edits);
    }
    // A join keeps the left block ID, including when its text is empty.
    if first.abs_diff(d.index(other)?) == 1
        && left.content.kind == Kind::Paragraph
        && next.content.kind == Kind::Paragraph
        && left.content.style == next.content.style
    {
        let right = if forward { other } else { a.block };
        // Backspace on an expanded parent deliberately joins its line to
        // the previous sibling, keeping all visible children under the join.
        // Never pull in a folded subtree or another parent's children on Delete.
        let tree = d.subtree(right)?;
        let expanded = !forward
            && visible.get(i..i + tree.len()).is_some_and(|rows| {
                rows.iter()
                    .copied()
                    .eq(d.blocks[tree.clone()].iter().map(|r| r.id))
            });
        if tree.len() == 1 || expanded {
            edits.push(Edit::Merge(right));
        }
    }
    Ok(edits)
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
        .with_theme_customizer(|theme, _| {
            theme.scrollbar.visibility = gpui_rich::gpui::theme::ScrollbarVisibility::Hidden
        })
    })
}
fn daily_enabled(args: impl IntoIterator<Item = impl AsRef<std::ffi::OsStr>>) -> bool {
    !args
        .into_iter()
        .any(|arg| arg.as_ref() == "--no-daily-notes")
}

impl Desktop {
    fn new(w: &mut Window, cx: &mut Context<Self>, enable_daily: bool) -> Self {
        cx.on_app_quit(|desktop, _| {
            desktop.shutdown_connections();
            std::future::ready(())
        })
        .detach();
        let mut this = Self {
            chat: Default::default(),
            shortcut_filter: None,
            bullet_menu: None,
            bullet_scroll: Default::default(),
            recents: Default::default(),
            prefs: Default::default(),
            #[cfg(target_os = "macos")]
            measurement: None,
            #[cfg(target_os = "macos")]
            native_lock: None,
            #[cfg(target_os = "macos")]
            replay: None,
            font: appearance::WritingFont::select(&cx.text_system().all_font_names()),
            nav: None,
            panel_focus: cx.focus_handle(),
            nav_focus: cx.focus_handle(),
            nav_scroll: Default::default(),
            daily: daily::Daily::default(),
            last_title: String::new(),
            calendar: calendar::Calendar::new(cx),
            repository: None,
            repo_evidence: std::env::args_os().skip(1).any(|a| a == "--repo-evidence"),
            experimental: std::env::args_os().skip(1).any(|a| a == "--cross-memory"),
            board: Default::default(),
            delegation: None,
            menu: None,
            mention_offset: 0,
            mention: None,
            references: None,
            templates: Default::default(),
            query_epoch: 0,
            preview: None,
            query: None,
            page_filter: None,
            focus_writing: false,
            pair: None,
            returns: vec![],
            disk: Disk::default(),
            #[cfg(debug_assertions)]
            probe: false,
            assets: Default::default(),
            prune: false,
            workspace: Workspace::default(),
            autosave: false,
            tabs: vec![],
            tab: 0,
            side: 0,
            field: None,
            status: String::new(),
            clipboard: None,
            #[cfg(test)]
            html: None,
        };
        this.daily.enabled = enable_daily;
        cx.observe_in(&cx.entity(), w, |h, _, w, c| h.finish_day_link(w, c))
            .detach();
        this.run(Op::New, w, cx).expect("initial document");
        this.sync(cx);
        #[cfg(debug_assertions)]
        if std::env::args_os().nth(1).as_deref() == Some(std::ffi::OsStr::new("--ll05-ime")) {
            this.prepare_probe(w, cx).unwrap();
            this.sync(cx);
        }
        let weak = cx.weak_entity();
        w.on_window_should_close(cx, move |w, cx| {
            weak.update(cx, |h, cx| {
                if h.nav.take().is_some() {
                    h.focus(w, cx);
                }
                h.request_exit(w, cx)
            })
            .unwrap_or(true)
        });
        // Ordinary task grants also require the pre-IME emergency chord.
        // The local monitor passes it through when no access is at stake.
        #[cfg(target_os = "macos")]
        {
            this.native_lock = native_lock::Monitor::install(w, cx);
        }
        if this.experimental {
            this.watch_cross(w, cx);
        }
        this.focus(w, cx);
        this
    }
    fn active(&self) -> &Pane {
        &self.tabs[self.tab][self.side]
    }
    fn focus(&self, w: &mut Window, cx: &mut Context<Self>) {
        if self.chat.showing()
            || self.preview.is_some()
            || self.page_filter.is_some()
            || self.query.is_some()
        {
            w.focus(&self.nav_focus, cx);
            return;
        }
        if self.field.as_ref().is_some_and(|f| f.settings)
            && let Some(filter) = &self.shortcut_filter
        {
            w.focus(&filter.read(cx).focus_handle(cx), cx);
            return;
        }
        if self.disk.store.is_none() && self.field.as_ref().is_some_and(|f| f.settings) {
            w.focus(&self.nav_focus, cx);
            return;
        }
        if self.daily.more.is_some() {
            w.focus(&self.nav_focus, cx);
            return;
        }
        if self.daily.confirm.is_some() {
            w.focus(&self.calendar.focus, cx);
            return;
        }
        if self.daily.flow.borrow().hidden
            && !self.daily.composing
            && !self.active().marked
            && self.field.is_none()
        {
            w.focus(&self.calendar.focus, cx);
            return;
        }
        if self.field.is_none()
            && let Some(v) = &self.daily.blank
        {
            w.focus(&v.read(cx).focus_handle(cx), cx);
            return;
        }
        if (self.calendar.visible || self.daily.unbound()) && self.field.is_none() {
            w.focus(&self.calendar.focus, cx);
            return;
        }
        if self.repository.is_some()
            && self.field.is_none()
            && !self.active().marked
            && !appearance::fits_pair(w.viewport_size().width.into())
        {
            w.focus(&self.panel_focus, cx);
            return;
        }
        let view = self.field.as_ref().map_or(&self.active().view, |f| &f.view);
        w.focus(&view.read(cx).focus_handle(cx), cx)
    }

    fn writing_editor(
        &self,
        initial: Document,
        cx: &mut Context<Self>,
    ) -> Entity<RichDocumentView> {
        self.styled_editor(initial, false, cx)
    }
    fn styled_editor(
        &self,
        initial: Document,
        title: bool,
        cx: &mut Context<Self>,
    ) -> Entity<RichDocumentView> {
        let font = self.font;
        cx.new(move |cx| {
            let mut sheet = gpui_rich::model::style::StyleSheet::default();
            let normal = sheet
                .styles
                .get_mut(&gpui_rich::model::style::StyleId::NORMAL)
                .unwrap();
            normal.text = InlineStyle::default()
                .with_font_size(if title { 27. } else { 10.5 })
                .with_font_family(font.family);
            if title {
                normal.text.weight = Some(gpui_rich::model::style::FontWeight(500));
                normal.line_height = gpui_rich::model::style::LineHeight::ExactPt(33.75);
                normal.space_after_pt = 0.;
                normal.space_before_pt = 0.;
            } else {
                // Only the transient empty-day paragraph uses compact caret metrics.
                let mut hint = normal.clone();
                hint.id = daily::HINT_STYLE;
                hint.name = "Empty day".into();
                hint.text.font_size_pt = Some(9.);
                sheet.styles.insert(hint.id, hint);
            }
            let config = ViewConfig::default()
                .with_policy(InteractionPolicy::editable())
                .with_open_external_links(false)
                .with_style_override(Some(sheet));
            let mut view = RichDocumentView::new_with_config(initial, config, cx)
                .with_font_resolver(move |run, _| {
                    font.resolve(&run.font_family, run.weight.0, run.italic)
                })
                .with_theme_customizer(|theme, _| {
                    *theme = RichTheme::light();
                    theme.scrollbar.visibility =
                        gpui_rich::gpui::theme::ScrollbarVisibility::Hidden;
                    theme.canvas.muted_text = gpui_kit::transparent_black();
                    theme.canvas.surface_background = gpui_kit::rgb(0xffffff).into();
                    theme.canvas.text = gpui_kit::rgb(appearance::INK).into();
                    theme.canvas.caret_width = 1.5;
                    theme.canvas.caret_color = gpui_kit::rgb(appearance::INK).into();
                });
            view.register_inline_renderer(inline_link::Renderer(font), cx)
                .expect("unique reference renderer");
            view
        })
    }
    fn pane(&mut self, doc: Id, w: &mut Window, cx: &mut Context<Self>) -> Result<Pane> {
        let id = self.workspace.open(doc)?;
        let mut map = Projection::default();
        map.assets = self.assets.clone();
        let session = self.workspace.session(id)?;
        map.family = Some(self.font.family);
        let initial = map.build(session.doc(), session.view(id)?, None);
        let view = self.writing_editor(initial, cx);
        view.update(cx, |v, cx| {
            v.set_asset_provider(Some(self.assets.borrow().provider.clone()), cx);
            map.track_links(v, session.doc(), cx)
        });
        let entity = view.entity_id();
        cx.on_focus(&view.read(cx).focus_handle(cx), w, move |this, _, cx| {
            if let Some((t, i)) = this.shown(id, entity) {
                if this
                    .field
                    .as_ref()
                    .is_some_and(|f| f.review.is_some() || f.date.is_some() || f.memory.is_some())
                {
                    this.field = None;
                    this.status = "Back in the editor. Confirmation canceled.".into();
                }
                if (this.tab, this.side) != (t, i) {
                    this.menu = None;
                }
                (this.tab, this.side) = (t, i);
                cx.notify();
            }
        })
        .detach();
        cx.subscribe(&view, move |this, _, e: &RichDocumentEvent, cx| {
            if let RichDocumentEvent::ViewportChanged { scroll_y, .. } = e
                && let Some(p) = this
                    .tabs
                    .iter_mut()
                    .flatten()
                    .find(|p| p.id == id && p.view.entity_id() == entity)
            {
                p.y = *scroll_y;
                if let Some((target, left)) = p.reveal.take()
                    && left > 0
                    && !p.marked
                    && p.map.selection(p.view.read(cx))
                        == Some(Selection::caret(Point::new(target, 0)))
                    && p.map.position(p.view.read(cx), target, 0.).is_none()
                {
                    p.reveal_target(target, left - 1, cx);
                }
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
                if let Some((fallback, mark)) = p.restore_y.take() {
                    let y = mark
                        .and_then(|(id, offset)| p.map.position(p.view.read(cx), id, offset))
                        .unwrap_or(fallback);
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
            // Streaming is a read-only projection. Never feed it back into the draft.
            if this.chat.showing() {
                return;
            }
            let Some((t, i)) = this.shown(id, entity) else {
                return;
            };
            if v.read(cx).focus_handle(cx).is_focused(w) && (this.tab, this.side) != (t, i) {
                if (this.tab, this.side) != (t, i) {
                    this.menu = None;
                }
                (this.tab, this.side) = (t, i);
                cx.notify()
            }
            let marked = v.update(cx, |v, cx| v.marked_text_range(w, cx)).is_some();
            let previous = (this.tab, this.side);
            if this.tab != t {
                (this.tab, this.side) = (t, i);
            }
            match this.receive(i, marked, Some(w), cx) {
                Ok(true) => {
                    #[cfg(target_os = "macos")]
                    if let Some(m) = &mut this.measurement {
                        m.changed();
                    }
                    this.sync(cx)
                }
                Ok(false) => {}
                Err(e) => {
                    this.status = format!("Input rejected · {e}");
                    this.sync(cx)
                }
            }
            if previous.0 != t && this.tab == t {
                (this.tab, this.side) = previous;
            }
            #[cfg(target_os = "macos")]
            if let Some(replay) = &mut this.replay {
                replay.input(marked, cx);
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
            zoom_epoch: 0,
            host: cx.weak_entity(),
            id,
            view,
            map,
            root: None,
            y: 0.,
            saved_y: 0.,
            saved_anchor: None,
            restore_y: None,
            reveal: None,
            typing: None,
            marked: false,
        })
    }
    fn receive(
        &mut self,
        i: usize,
        marked: bool,
        mut window: Option<&mut Window>,
        cx: &mut Context<Self>,
    ) -> Result<bool> {
        if self.disk.publishing {
            return Err(Error::Dirty);
        }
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
                    let content = &d.block(*block)?.content;
                    if matches!(content.style, libraline_core::Style::Code { .. }) {
                        body.apply_marks(&Marks::default());
                        continue;
                    }
                    let inherited = content.body.marks_at(range.start);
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
        let was_marked = p.marked;
        if was_marked {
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
            // macOS can commit printable text through NSTextInputClient without
            // delivering a key-down to the root. Intercept before committing.
            if let Some(w) = window.as_deref_mut()
                && !was_marked
                && i == self.side
                && self.field.is_none()
                && self.menu.is_none()
                && match changes.as_slice() {
                    [Edit::Replace(_, _, body)] => matches!(body.plain().as_str(), "/" | "／"),
                    [Edit::Insert(_, c)] => matches!(c.body.plain().as_str(), "/" | "／"),
                    _ => false,
                }
                && self.can_slash()
            {
                self.act(Op::Commands { typed_slash: true }, w, cx);
                return Ok(false);
            }
            if let [Edit::Toggle(task)] = changes.as_slice() {
                let doc = self.workspace.session(id)?.doc().id;
                if self.check_task(doc, *task, cx)? {
                    if let Some(w) = window {
                        self.focus(w, cx)
                    }
                    return Ok(true);
                }
            }
            self.prune |= self.workspace.session(id)?.history().1 > 0;
            let next = self.workspace.edit(id, rev, changes)?;
            self.disk.confirm = None;
            if empty && let Some(b) = self.workspace.session(id)?.doc().blocks.first() {
                let caret = Selection::caret(Point::new(b.id, b.content.body.len()));
                self.workspace
                    .update_view(id, next, Some(caret), None, Default::default())?
            }
            self.status.clear();
            if i == self.side {
                self.complete()?
            }
            return Ok(true);
        }
        if !empty && selection.is_some() && selection != state.selection {
            p.typing = None;
            if i == self.side {
                self.menu = None;
            }
            self.workspace
                .update_view(id, rev, selection, state.scroll, state.folded)?;
            cx.notify()
        }
        Ok(false)
    }
    fn sync(&mut self, cx: &mut Context<Self>) {
        self.check_chat_owner();
        self.templates.retain(|_, t| t.alive());
        if self
            .mention
            .as_ref()
            .is_some_and(|m| !self.current_mention(m))
        {
            self.mention = None;
        }
        if self
            .pair
            .is_some_and(|pair| !pair.contains(&self.active().id))
        {
            self.pair = None;
        }
        self.refresh_labels();
        if std::mem::take(&mut self.prune) {
            let clip = self
                .clipboard
                .iter()
                .flat_map(|(_, f, _)| f.rows.iter().map(|(_, _, c)| &c.body));
            let dropped = self
                .assets
                .borrow_mut()
                .collect(self.workspace.retained_bodies().chain(clip));
            for asset in dropped {
                for pane in self.tabs.iter().flatten() {
                    pane.view.update(cx, |v, cx| v.invalidate_asset(&asset, cx));
                }
            }
        }
        let peer = self
            .current_pair()
            .and_then(|pair| self.locate(pair[1 - self.column()]))
            .map(|p| p.0)
            .filter(|t| *t != self.tab);
        for tab in std::iter::once(self.tab).chain(peer) {
            for (side, p) in self.tabs[tab].iter_mut().enumerate() {
                let session = self.workspace.session(p.id).unwrap();
                let d = session.doc();
                let state = session.view(p.id).unwrap();
                if p.typing.is_some()
                    && (state.selection.is_some_and(|s| {
                        d.block(s.focus.block).is_ok_and(|b| {
                            matches!(b.content.style, libraline_core::Style::Code { .. })
                        })
                    }) || (tab, side) != (self.tab, self.side)
                        && p.map.selection(p.view.read(cx)).map(|s| s.focus.block)
                            != state.selection.map(|s| s.focus.block))
                {
                    p.typing = None;
                }
                if let Some(root) = p.root
                    && d.subtree(root).is_err()
                {
                    p.root = None
                }
                let anchor = if (tab, side) != (self.tab, self.side) {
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
                let reply = self.chat.preview(d);
                let mut doc = p.map.build_with_reply(d, state, p.root, reply);
                // Follow the transient row in the sending pane only. The shared
                // selection remains on the question until the final insertion.
                let mut selection = p.map.native(&doc, state.selection);
                if (tab, side) == (self.tab, self.side)
                    && let Some(caret) = &p.map.reply_caret
                {
                    selection = Some(caret.clone());
                }
                if selection.is_none() && p.root.take().is_some() {
                    doc = p.map.build_with_reply(d, state, None, self.chat.preview(d));
                    selection = p.map.native(&doc, state.selection)
                }
                if selection.is_none() {
                    selection = Some(DocumentSelection::caret(
                        DocPos::top_level(doc.blocks()[0].id(), 0),
                        Affinity::Downstream,
                    ))
                }
                p.view.update(cx, |v, cx| {
                    project(
                        v,
                        doc,
                        selection,
                        p.marked,
                        (tab, side) != (self.tab, self.side),
                        anchor,
                        cx,
                    );
                    if !p.marked {
                        p.map.track_links(v, d, cx);
                    }
                })
            }
        }
        cx.notify()
    }
    fn accept_popover_action(&mut self) {
        self.delegation = None;
        self.menu = None;
        self.status.clear();
    }
    fn act(&mut self, op: Op, w: &mut Window, cx: &mut Context<Self>) {
        if matches!(op, Op::CrossLock) && (self.chat.armed() || self.chat.showing())
            || matches!(op, Op::Cancel) && self.chat.showing()
        {
            self.chat = Default::default();
            self.sync(cx);
            self.focus(w, cx);
            if matches!(op, Op::Cancel) {
                return;
            }
        } else if self.chat.showing() {
            if !self.chat.running() && matches!(op, Op::Enter) {
                self.chat.dismiss();
            } else {
                return;
            }
        }
        if (self.disk.confirm.is_some() || self.field.is_some())
            && matches!(op, Op::Search | Op::Commands { .. })
        {
            return;
        }
        // Only restore focus for navigation surfaces removed by this action.
        // A detached IME query also uses nav_focus to quarantine late commits.
        let closing_navigation = matches!(op, Op::CrossLock | Op::CrossStop(_))
            && (self.preview.is_some()
                || self.query.is_some()
                || self.page_filter.is_some()
                || self.bullet_menu.is_some()
                || self.daily.more.is_some())
            && self.nav_focus.is_focused(w);
        self.preview = None;
        self.query = None;
        if matches!(op, Op::FilterPage) {
            self.toggle_filter(w, cx);
            return;
        }
        self.page_filter = None;
        self.bullet_menu = None;
        if matches!(op, Op::Pages) {
            if self.daily.more.take().is_some() {
                // All Pages can decline to open while a preview is pending.
                self.focus(w, cx);
                cx.notify();
            }
            self.open_pages(w, cx);
            return;
        }
        if matches!(op, Op::Tools)
            && (self.field.is_some()
                || self.menu.is_some()
                || self.daily.confirm.is_some()
                || self.daily.picker.is_some())
        {
            return;
        }
        if !matches!(op, Op::Tools) {
            self.daily.more = None;
        }
        if matches!(op, Op::Workspaces | Op::Overview | Op::Tools | Op::Daily)
            && self.disk.confirm.is_some()
        {
            return;
        }
        if self.nav.take().is_some() {
            self.focus(w, cx);
        }
        // A Return or click is only a request. The field handler validates
        // its target before discarding the underlying preview or suggestions.
        let browsing = matches!(op, Op::Search | Op::Commands { .. } | Op::Tools)
            || self.field.as_ref().is_some_and(|f| {
                f.palette.is_some() || f.search.as_ref().is_some_and(|s| s.pages.is_none())
            });
        if !browsing {
            self.status.clear();
        }
        if matches!(op, Op::CrossStop(_) | Op::CrossLock) {
            self.mention = None;
            self.references = None;
            self.emergency_stop(op);
            let lock = matches!(op, Op::CrossLock);
            if lock {
                self.menu = None;
            }
            if lock
                && let Some(field) = self.field.take_if(|f| {
                    f.search.is_some()
                        || f.overview.is_some()
                        || f.palette.is_some()
                        || f.switcher.is_some()
                        || f.memory.as_ref().is_some_and(|b| b.action.is_none())
                })
            {
                // Never redirect a pending IME commit from a query to the document.
                if field
                    .view
                    .update(cx, |v, c| v.marked_text_range(w, c))
                    .is_some()
                {
                    w.focus(&self.nav_focus, cx);
                } else {
                    self.focus(w, cx);
                }
            } else if closing_navigation || ui::focused_control(w, cx).is_some() {
                self.focus(w, cx);
            }
            cx.notify();
            return;
        }
        if !browsing && !matches!(op, Op::Delegate(_)) {
            self.delegation = None;
        }
        if !matches!(op, Op::DiscardAll) {
            self.disk.confirm = None;
        }
        if !browsing && !matches!(op, Op::Choose(_)) {
            self.menu = None;
        }
        self.prune |= matches!(op, Op::Copy | Op::CopyTree | Op::CopyRef)
            || self
                .workspace
                .session(self.active().id)
                .is_ok_and(|s| s.history().1 > 0);
        if let Err(e) = self.run(op, w, cx) {
            self.status = match e {
                Error::Dirty => "Save and wait for writing to finish".into(),
                Error::Composing => "Finish composing first".into(),
                Error::EmptyHistory => "No more history".into(),
                Error::Structure => "Action unavailable here".into(),
                Error::Range => "Check your selection or input".into(),
                Error::Missing if matches!(op, Op::Follow | Op::Choose(_)) => {
                    "Broken reference or no link selected".into()
                }
                Error::Duplicate if self.daily.enabled => {
                    "Duplicate or reserved daily title. Open by date or disable Daily Notes.".into()
                }
                Error::Duplicate => "Title already exists. Open the existing page.".into(),
                _ => format!("Action failed · {e}"),
            }
        }
        if let Some(doc) = self.daily.bound
            && self
                .workspace
                .session(self.active().id)
                .is_ok_and(|s| s.doc().id != doc)
        {
            self.daily.leave();
        }
        self.sync(cx);
        self.focus(w, cx)
    }
    fn create_named(&mut self, name: String, w: &mut Window, cx: &mut Context<Self>) -> Result<()> {
        self.daily.ordinary(&name)?;
        let doc = self.workspace.create(name)?;
        let p = self.pane(doc, w, cx)?;
        self.workspace.edit(
            p.id,
            0,
            vec![Edit::Insert(Slot::default(), Content::default())],
        )?;
        self.tab = self.tabs.len();
        self.tabs.push(vec![p]);
        self.side = 0;
        Ok(())
    }
    fn run(&mut self, op: Op, w: &mut Window, cx: &mut Context<Self>) -> Result<()> {
        use Op::*;
        if matches!(op,Show(i) if i>=self.tabs.len()) {
            return Err(Error::Stale);
        }
        if self.disk.publishing {
            return Err(Error::Dirty);
        }
        if self.daily.confirm.is_some() {
            return self.confirm_day(op, w, cx);
        }
        if self.daily.picker.is_some() {
            return self.picker_op(op, w, cx);
        }
        if self.daily.form.is_some() {
            return self.blank_form(op, w, cx);
        }
        if let Some(f) = &self.field {
            if f.overview.is_some() {
                return self.graph_action(op, w, cx);
            }
            if f.switcher.is_some() {
                return self.switcher_action(op, w, cx);
            }
            if f.settings {
                return self.settings(op, w, cx);
            }
            // A delayed file picker from an ordinary pane must never target its
            // selection once the user has moved to an unbound day.
            if self.daily.unbound() && f.search.is_none() && f.palette.is_none() {
                self.field = None;
                return Err(Error::Stale);
            }
            if f.excerpt.is_some() {
                return self.excerpt_op(op, cx);
            }
            if f.memory.is_some() {
                return self.browser_op(op, w, cx);
            }
            if f.date.is_some() {
                return match op {
                    Apply => self.set_date(cx),
                    Cancel => {
                        self.field = None;
                        Ok(())
                    }
                    _ => Err(Error::Stale),
                };
            }
            if f.review.is_some() {
                return match op {
                    Apply => self.finish_review(w, cx),
                    Cancel => {
                        self.field = None;
                        Ok(())
                    }
                    _ => Err(Error::Stale),
                };
            }
            if f.palette.is_some() {
                return self.palette_op(op, w, cx);
            }
            if f.search.as_ref().is_some_and(|s| s.pages.is_some()) {
                return self.pages_op(op, w, cx);
            }
            if let Some(search) = &f.search {
                if let CreateFound(field, generation) = op {
                    if field != f.view.entity_id()
                        || generation != search.generation
                        || !search.can_create(self)
                    {
                        return Err(Error::Stale);
                    }
                    let name = search.query.trim().to_owned();
                    self.create_named(name, w, cx)?;
                    self.accept_popover_action();
                    self.field = None;
                    self.daily.leave();
                    return Ok(());
                }
                let result = self.search_op(op, cx);
                if result.is_ok() && self.field.is_none() && !matches!(op, Cancel) {
                    self.daily.leave();
                }
                return result;
            }
            match op {
                Cancel => self.field = None,
                Apply | Enter => {
                    if f.title && f.view.read(cx).document().blocks().len() != 1 {
                        return Err(Error::Range);
                    }
                    let value = text(&f.view.read(cx).document().blocks()[0]);
                    let edit = if let Some(detail) = &f.detail {
                        detail.edit(value, self.workspace.session(self.active().id)?.doc())?
                    } else if let Some(id) = f.source {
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
                        let current = self.workspace.session(self.active().id)?.doc();
                        if current.title == value && current.revision == f.revision {
                            self.field = None;
                            return Ok(());
                        }
                        self.daily.ordinary(&current.title)?;
                        self.daily.ordinary(value.trim())?;
                        self.check_rename(current.id, value)?;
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
                    if let Some(media::Target {
                        kind:
                            media::Detail::Image {
                                pending: Some(image),
                                ..
                            },
                        ..
                    }) = self.field.take().and_then(|f| f.detail)
                    {
                        self.assets.borrow_mut().insert(image);
                    }
                    self.field = None
                }
                _ => return Err(Error::Range),
            }
            return Ok(());
        }
        if matches!(op, SaveTemplate | InsertTemplate | UseTemplate(_)) {
            return self.template_action(op, w, cx);
        }
        if matches!(op, PreviewReference) {
            return self.open_preview();
        }
        if matches!(op, QueryPages) {
            return self.open_query();
        }
        if matches!(op, FocusWriting) {
            if self.disk.choosing
                || self.calendar.visible
                || self.repository.is_some()
                || self.daily.composing
                || self.tabs.iter().flatten().any(|p| p.marked)
            {
                return Err(Error::Stale);
            }
            self.focus_writing = !self.focus_writing;
            return Ok(());
        }
        if let InsertDay(offset) = op {
            return self.start_date_link(offset, w, cx);
        }
        if let Choose(i) = op
            && self.is_day_choice(i)
            && self.daily.unbound()
        {
            return self.choose_day_link(w, cx);
        }
        if matches!(op, PickDay) {
            return self.pick_day(cx);
        }
        if let SingleDay(key, id) = op {
            return self.single_day(key, id, false, w, cx);
        }
        if matches!(op, Back) && self.back_to_stream(w, cx)? {
            return Ok(());
        }
        if let Original(key, id) = op {
            if self.daily.current.is_none()
                || self.active().marked
                || self.daily.composing
                || self.daily.retained
            {
                return Err(Error::Stale);
            }
            let valid = match self.resolve_day(key)? {
                daily::Page::One(found) => found == id,
                daily::Page::Conflict(ids) => ids.contains(&id),
                _ => false,
            };
            if !valid {
                return Err(Error::Stale);
            }
            let index = self
                .tabs
                .iter()
                .position(|t| {
                    self.workspace
                        .session(t[0].id)
                        .is_ok_and(|s| s.doc().id == id)
                })
                .ok_or(Error::Missing)?;
            return self.run(Show(index), w, cx);
        }
        if matches!(op, RetryDays) {
            self.daily.flow.get_mut().failed = false;
            return Ok(());
        }
        if matches!(op, JumpFocus) {
            self.jump_day_focus(cx);
            return Ok(());
        }
        if self.daily.retained {
            return Err(Error::Dirty);
        }
        if self.daily.composing {
            return Err(Error::Composing);
        }
        if matches!(
            op,
            Workspaces | Settings | Star | Tools | Sidebar | Overview
        ) {
            if (self.disk.store.is_none() && !matches!(op, Settings | Tools))
                || self.disk.choosing
                || self.active().marked
                || (self.repository.is_some() && !matches!(op, Tools))
            {
                return Err(Error::Stale);
            }
            match op {
                Workspaces => self.show_switcher(w, cx),
                Settings => self.show_settings(cx),
                Star => {
                    if self.daily.unbound() || self.calendar.visible {
                        return Err(Error::Missing);
                    }
                    self.toggle_star(self.workspace.session(self.active().id)?.doc().id);
                }
                Tools => self.daily.more = self.daily.more.is_none().then_some(0),
                Sidebar => self.prefs.collapsed = !self.prefs.collapsed,
                Overview => self.show_graph(w, cx),
                _ => unreachable!(),
            }
            return Ok(());
        }
        if let BrowseDay(key) = op {
            if self.daily.current.is_none() {
                return Err(Error::Stale);
            }
            return self.open_day(key, w, cx);
        }
        if matches!(op, Diary) {
            return self.open_diary(w, cx);
        }
        if matches!(op, ChatGPT) {
            return self.tag_chat(w, cx);
        }
        if matches!(op, Enter) && self.chat.armed() && self.send_chat(w, cx)? {
            return Ok(());
        }
        if self.daily.current.is_some() {
            if self.active().marked {
                return Err(Error::Composing);
            }
            match op {
                Resume => {
                    self.resume_editor();
                    return Ok(());
                }
                Daily => {
                    self.today()?;
                    self.daily.leave();
                    return Ok(());
                }
                New if self.pristine() => {
                    self.daily.leave();
                    return Ok(());
                }
                Show(i) if i == self.tab && self.daily.bound.is_some() => {
                    return self.push_stream();
                }
                New | Show(_) => self.daily.leave(),
                OpenWorkspace | CreateWorkspace | CancelExit | DiscardAll | Restore | Upgrade
                | UpgradeEvidence | Backup => (),
                Search => return self.start_search(w, cx),
                Delegate(delegation::Choice::Lock) => {
                    self.mention = None;
                    self.references = None;
                    self.emergency_stop(CrossLock);
                    return Ok(());
                }
                // Keep this guard after navigation, recovery and emergency controls.
                _ if self.daily.flow.borrow().hidden && !matches!(op, Save | Close) => {
                    self.status =
                        "The caret is off screen. Click the text or return to editing.".into();
                    return Ok(());
                }
                Commands { typed_slash } => return self.start_commands(typed_slash, w, cx),
                Close if self.daily.unbound() => {
                    self.intent(Intent::Quit, false, w, cx);
                    return Ok(());
                }
                Split => {
                    return self.single_day(
                        self.daily.current.unwrap(),
                        self.daily.bound,
                        true,
                        w,
                        cx,
                    );
                }
                Zoom if self.daily.bound.is_some() => self.push_stream()?,
                Paste | Plain if self.daily.blank.is_some() => {
                    return self.first_edit(Content::default(), Some(op), w, cx);
                }
                Source | Formula | Image | Link if self.daily.blank.is_some() => {
                    return self.blank_prompt(op, w, cx);
                }
                Save | Enter | Break | Task | Paragraph | Proposal | Decision | Style(_)
                | CodeBlock
                    if self.daily.blank.is_some() =>
                {
                    self.materialize("", w, cx)?;
                }
                _ if self.daily.unbound() => {
                    self.status = "Enter a daily note or open the original first".into();
                    return Ok(());
                }
                Delegate(_) | Memory | Collaborate | Browse | Evidence(_) => self.push_stream()?,
                Back | Other | Close => self.daily.leave(),
                _ => (),
            }
        }
        if self.calendar.visible {
            match op {
                Daily => return self.today(),
                Resume => {
                    self.calendar.visible = false;
                    return Ok(());
                }
                Visit(doc, task, epoch) => return self.visit(doc, task, epoch, cx),
                New => {
                    self.calendar.visible = false;
                    if self.pristine() {
                        return Ok(());
                    }
                }
                OpenWorkspace | CreateWorkspace | Restore | Upgrade | UpgradeEvidence
                | CancelExit | DiscardAll => (),
                _ => return Err(Error::Stale),
            }
        }
        if let Some(pair) = self.current_pair() {
            if matches!(op, Split | Other | Close | Back)
                && self.tabs.iter().flatten().any(|p| p.marked)
            {
                return Err(Error::Composing);
            }
            match op {
                Split | Other => {
                    (self.tab, self.side) =
                        self.locate(pair[1 - self.column()]).ok_or(Error::Stale)?;
                    return Ok(());
                }
                Close => return self.close_pair(w, cx),
                _ => {}
            }
        }
        if matches!(op, New | Show(_)) && self.current_pair().is_some() {
            if self.tabs.iter().flatten().any(|p| p.marked) {
                return Err(Error::Composing);
            }
            self.close_pair(w, cx)?;
            if self.daily.current.is_some() {
                self.daily.leave();
            }
        }
        if matches!(op, New) {
            if !self.tabs.is_empty() && self.active().marked {
                return Err(Error::Composing);
            }
            let name = (self.tabs.len() + 1..)
                .map(|n| format!("{} {n}", "Untitled"))
                .find(|title| !self.workspace.documents().any(|d| d.title.trim() == *title))
                .unwrap();
            return self.create_named(name, w, cx);
        }
        let p = &self.tabs[self.tab][self.side];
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
        if s.anchor.block != s.focus.block
            && matches!(op, Copy | Paste | Plain | Style(_) | Erase { .. })
        {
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
        if p.root == Some(at) && matches!(op, Indent | Outdent | Up | Down) {
            return Err(Error::Structure);
        }
        if matches!(op, Outdent) && p.root.is_some() && d.parent(at)? == p.root {
            return Err(Error::Structure);
        }
        let code = d
            .block(at)
            .is_ok_and(|b| matches!(b.content.style, libraline_core::Style::Code { .. }));
        if code && matches!(op, Style(_)) {
            return Err(Error::Structure);
        }
        let mut ops = vec![];
        match op {
            Daily => return self.today(),
            ChatGPT | Workspaces | ClearWorkspace | SelectWorkspace(_) | CycleWorkspace(_)
            | CreateFound(..) | Settings | ShortcutTab(_) | Star | Tools | Pages | BrowseDay(_)
            | Sidebar | FilterPage | SaveTemplate | InsertTemplate | UseTemplate(_)
            | PreviewReference | QueryPages | FocusWriting | Overview | Graph(_) | PickDay
            | InsertDay(_) | DateMove(..) | DateGo(..) | SingleDay(..) | MakeDay(_)
            | Original(..) | RetryDays | JumpFocus | Diary | Visit(..) | Resume => {
                return Err(Error::Stale);
            }
            Schedule => return self.start_date(d.id, at, cx),
            Memory => return self.memory(d.id, None),
            RebuildMemory => {
                self.disk
                    .store
                    .as_ref()
                    .ok_or(Error::Dirty)?
                    .rebuild_recall()
                    .map_err(|_| Error::Stale)?;
                self.status = "Memory index rebuilt".into();
                return Ok(());
            }
            Browse => {
                return self.browse(
                    String::new(),
                    Some(libraline_core::memory::MemoryKind::Current),
                    cx,
                );
            }
            CrossStop(_) | CrossLock | CrossPick | MemoryNext(_) | MemoryKind | MemoryEdit(_)
            | MemoryJump => return Err(Error::Stale),
            CloseMemory => self.board.memory = None,
            Suppress(key) => return self.memory(d.id, Some(key)),
            Collaborate => return self.open_board(d.id, at),
            Transition(change) => return self.begin_transition(change, cx),
            Share(proposal, version, target, rev) => {
                return self.start_share(proposal, version, target, rev, cx);
            }
            Unshare(id) => {
                let (doc, task) = self.board.task.ok_or(Error::Missing)?;
                self.disk
                    .store
                    .as_ref()
                    .ok_or(Error::Missing)?
                    .unshare(doc, id)
                    .map_err(|_| Error::Stale)?;
                self.status = "Sharing stopped. External copies cannot be recalled.".into();
                return self.open_board(doc, task);
            }
            HideBoard => self.board.task = None,
            Review(proposal, expected, action) => {
                return self.start_review(proposal, expected, action, cx);
            }
            Delegate(delegation::Choice::ExportHandoff) => self.export_handoff(w, cx),
            Delegate(choice) => {
                if let Err(e) = self.delegate(choice) {
                    // Keep the action's English guidance, without the service error chain.
                    let message = e.to_string();
                    self.status = if message.is_ascii() {
                        message
                    } else {
                        "Collaboration action failed. Check the task and connection status.".into()
                    };
                }
            }
            New => unreachable!(),
            Commands { typed_slash } => return self.start_commands(typed_slash, w, cx),
            Execute(..) | InsertTrigger(_) | CommandPage(_) => return Err(Error::Stale),
            Search => return self.start_search(w, cx),
            PageOrder(..) | PageHit(..) | SearchPage(_) | Found(_) => return Err(Error::Stale),
            Choose(i) if self.is_day_choice(i) => return self.choose_day_link(w, cx),
            Choose(_) | CopyRef | Backlinks(_) | Follow | Alias | RemoveRef => {
                return self.links(op, cx);
            }
            Save => {
                if let Err(e) = self.save_active(w, cx) {
                    let doc = self.workspace.session(self.active().id)?.doc().id;
                    self.save_hint(doc, format!("Not saved · {}", locale::diagnostic(e)));
                }
            }
            Export | Backup | Restore | Upgrade | UpgradeEvidence => self.exchange(op, w, cx),
            OpenWorkspace => self.intent(Intent::Open, false, w, cx),
            CreateWorkspace => self.intent(Intent::Create, false, w, cx),
            CancelExit => self.disk.confirm = None,
            DiscardAll => {
                if let Some(intent) = self.disk.confirm {
                    self.intent(intent, true, w, cx)
                }
            }

            CodeBlock => {
                if s.anchor.block != at {
                    return Err(Error::Range);
                }
                if code {
                    ops.push(Edit::SetStyle(at, libraline_core::Style::Body))
                } else {
                    let body = &d.block(at)?.content.body;
                    if body.0.iter().any(|s| {
                        !matches!(
                            s,
                            libraline_core::Span::Text(..) | libraline_core::Span::Break
                        )
                    }) {
                        return Err(Error::Structure);
                    }
                    if !body.is_empty() {
                        ops.push(Edit::Format(
                            Selection {
                                anchor: Point::new(at, 0),
                                focus: Point::new(at, body.len()),
                            },
                            Format::Clear,
                        ))
                    }
                    ops.push(Edit::SetStyle(
                        at,
                        libraline_core::Style::Code {
                            language: String::new(),
                        },
                    ))
                }
            }
            Formula | ImageAlt | Link => return self.edit_detail(s, op, cx),
            Image => {
                media::selected(d, s)?;
                self.pick_image(s, w, cx)
            }
            Unlink | OpenLink => {
                let (block, range, mut body) = media::target(d, s, op)?;
                let url = media::href(&body).ok_or(Error::Range)?;
                if matches!(op, OpenLink) {
                    cx.open_url(&url);
                    return Ok(());
                }
                for span in &mut body.0 {
                    if let libraline_core::Span::Text(_, m) = span {
                        m.href = None
                    }
                }
                ops.push(Edit::Replace(block, range, body))
            }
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
                    self.forget_pane(id);
                    self.side = 0
                } else {
                    self.intent(Intent::Quit, false, w, cx)
                }
            }
            Evidence(action) => return self.repository_op(at, action, w, cx),
            Excerpt => return self.choose_excerpt(at, w, cx),
            Rename | Source => {
                if matches!(op, Rename) {
                    self.daily.ordinary(&d.title)?;
                }
                let source = matches!(op, Source).then_some(at);
                let value = if source.is_some() {
                    match &d.block(at)?.content.kind {
                        Kind::Source {
                            category,
                            label,
                            locator,
                        } => format!("{category} | {label} | {locator}"),
                        _ => "Web | Title | URL".to_owned(),
                    }
                } else {
                    d.title.clone()
                };
                if source.is_none() {
                    self.show_title(value, cx);
                } else {
                    self.show_field(source, None, value, cx);
                }
            }
            Apply | Cancel => {}
            Undo | Redo => {
                if let Some(title) = session.history_title(matches!(op, Undo))
                    && title != d.title
                {
                    self.daily.ordinary(title)?;
                    self.daily.ordinary(&d.title)?;
                    self.check_rename(d.id, title)?;
                }
                self.workspace.history_step(id, rev, matches!(op, Undo))?;
                self.tabs[self.tab][self.side].typing = None;
            }
            Zoom => {
                d.block(at)?;
                let p = &mut self.tabs[self.tab][self.side];
                if p.root.is_none() {
                    p.saved_y = p.y;
                    p.saved_anchor = p.map.bookmark(p.view.read(cx));
                }
                p.zoom_epoch = p.zoom_epoch.wrapping_add(1);
                p.root = Some(at)
            }
            Back if self.return_from_source() || (p.root.is_none() && !self.returns.is_empty()) => {
                return self.return_jump(w, cx);
            }
            ReturnPane(_) | Back => {
                if let ReturnPane(i) = op {
                    (self.tab, self.side) = *self.columns().get(i).ok_or(Error::Stale)?;
                }
                let p = &mut self.tabs[self.tab][self.side];
                if p.root.take().is_some() {
                    let y = p.saved_y;
                    let saved = p.saved_anchor.take();
                    self.sync(cx);
                    let p = &mut self.tabs[self.tab][self.side];
                    let mark = saved.and_then(|m| m.resolve(&p.map));
                    if let Some((id, _)) = mark {
                        p.reveal_target(id, 0, cx);
                    }
                    let target = mark
                        .and_then(|(id, offset)| p.map.position(p.view.read(cx), id, offset))
                        .unwrap_or(y);
                    p.restore_y = (target != p.y).then_some((target, mark));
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
                let tag = format!("libraline/{id:?}/{rev}/{at}");
                cx.write_to_clipboard(ClipboardItem::new_string_with_metadata(
                    f.text(),
                    tag.clone(),
                ));
                self.clipboard = Some((tag, f, !tree && range.anchor.block == range.focus.block));
                self.status = "Copied".into();
            }
            Paste | Plain => {
                let item = cx.read_from_clipboard();
                let value = item.as_ref().and_then(|i| i.text());
                let local = self.clipboard.as_ref().filter(|(tag, f, _)| {
                    matches!(op, Paste)
                        && item.as_ref().and_then(|i| i.metadata()) == Some(tag)
                        && value.as_ref() == Some(&f.text())
                });
                #[cfg(test)]
                let html = self.html.clone();
                #[cfg(not(test))]
                let html = if !code && local.is_none() && matches!(op, Paste) {
                    media::clipboard_html()
                } else {
                    None
                };
                let rich = if code || matches!(op, Plain) {
                    None
                } else if let Some((_, f, partial)) = local {
                    if !self.can_paste(f, d.id, !*partial || s.anchor.block != s.focus.block) {
                        self.status = "Save the source or select a reference again".into();
                        return Ok(());
                    }
                    Some((f.clone(), *partial))
                } else if let Some(raw) = html {
                    match libraline_editor::html::read(&raw) {
                        Ok((f, lost)) => {
                            if lost {
                                self.status = "Some formatting was simplified. Remote images were not downloaded.".into()
                            }
                            let partial = f.rows.len() == 1
                                && f.rows[0].2.kind == Kind::Paragraph
                                && f.rows[0].2.style == libraline_core::Style::Body;
                            Some((f, partial))
                        }
                        Err(e) if value.as_ref().is_none_or(String::is_empty) => return Err(e),
                        Err(_) => {
                            self.status = "HTML import failed. Pasted plain text.".into();
                            None
                        }
                    }
                } else {
                    None
                };
                let single = s.anchor.block == s.focus.block && !d.blocks.is_empty();
                if code {
                    let (a, b) = ordered(d, s)?;
                    if !single {
                        return Err(Error::Range);
                    }
                    let raw = value
                        .ok_or(Error::Missing)?
                        .replace("\r\n", "\n")
                        .replace('\r', "\n");
                    ops.push(Edit::Replace(
                        at,
                        a.gap..b.gap,
                        libraline_editor::text_body(&raw),
                    ))
                } else if single && rich.as_ref().is_some_and(|(_, partial)| *partial) {
                    let (a, b) = ordered(d, s)?;
                    let (f, _) = rich.unwrap();
                    ops.push(Edit::Replace(at, a.gap..b.gap, f.rows[0].2.body.clone()))
                } else if single
                    && rich.is_none()
                    && value.as_ref().is_some_and(|v| !v.contains(['\n', '\r']))
                {
                    let (a, b) = ordered(d, s)?;
                    let mut body = Body::from(value.unwrap().as_str());
                    body.apply_marks(
                        p.typing
                            .as_ref()
                            .unwrap_or(&d.block(at)?.content.body.marks_at(a.gap)),
                    );
                    ops.push(Edit::Replace(at, a.gap..b.gap, body));
                } else {
                    let f = match rich {
                        Some((f, _)) => f,
                        None => Forest::plain(&value.ok_or(Error::Missing)?),
                    };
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
                if code || matches!(op, Break) {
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
            Erase { forward } => {
                if !d.blocks.is_empty() {
                    ops = erase_blocks(d, s, forward, &p.map.rows)?;
                }
            }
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
        if matches!(op, Toggle | Task) {
            let doc = self.workspace.session(id)?.doc();
            if doc
                .block(at)
                .is_ok_and(|b| matches!(b.content.kind, Kind::Task { .. }))
                && self.check_task(doc.id, at, cx)?
            {
                return Ok(());
            }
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
    #[cfg(target_os = "macos")]
    if std::env::args_os().nth(1).as_deref() == Some(std::ffi::OsStr::new("--ll44-reader")) {
        if measure::isolated_reader().is_err() {
            eprintln!("LL44 refresh invalid");
            std::process::exit(1);
        }
        return;
    }
    #[cfg(target_os = "macos")]
    let start = std::time::Instant::now();
    gpui_kit::application().run(move |cx: &mut App| {
        gpui_kit::init(cx);
        ui::register(cx);
        let bounds = Bounds::centered(None, size(px(1150.), px(760.)), cx);
        gpui_kit::open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                ..Default::default()
            },
            cx,
            move |w, cx| {
                cx.new(|cx| {
                    let desktop = Desktop::new(w, cx, daily_enabled(std::env::args_os().skip(1)));
                    #[cfg(target_os = "macos")]
                    if std::env::args_os().nth(1).as_deref()
                        == Some(std::ffi::OsStr::new("--ll10-measure"))
                    {
                        let mut desktop = desktop;
                        desktop.measure(start, cx);
                        return desktop;
                    }
                    let mut desktop = desktop;
                    #[cfg(target_os = "macos")]
                    if let Some(
                        mode @ ("--ll22-load" | "--ll22-ime" | "--ll22-idle" | "--ll44-idle"
                        | "--ll44-ime" | "--ll44-refresh"),
                    ) = std::env::args_os()
                        .nth(1)
                        .as_deref()
                        .and_then(|a| a.to_str())
                    {
                        desktop.measure(start, cx);
                        desktop
                            .prepare_replay(mode, w, cx)
                            .expect("isolated LL22 fixture");
                        return desktop;
                    }
                    #[cfg(debug_assertions)]
                    if desktop.probe {
                        return desktop;
                    }
                    desktop.start_calendar(w, cx);
                    desktop.start_home(w, cx);
                    desktop.start_autosave(w, cx);
                    desktop
                })
            },
        )
        .unwrap();
        cx.activate(true);
    });
}

mod chatgpt;
#[cfg(test)]
mod tests;
