pub(super) mod block_menu;
pub(super) mod filters;
pub(super) mod overview;
mod page_search;
pub(super) mod pages;
pub(super) mod query_builder;
pub(super) mod references;
mod settings;
mod sidebar;
use super::*;
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::{
    InteractiveElement, IntoElement, KeyBinding, KeyDownEvent, ParentElement, Render, SharedString,
    StatefulInteractiveElement, Styled, div, rgb,
};

pub fn register(cx: &mut App) {
    use gpui_rich::gpui::view::*;
    let context = Some("RichDocument");
    cx.bind_keys([
        KeyBinding::new("tab", Indent, context),
        KeyBinding::new("shift-tab", Outdent, context),
        KeyBinding::new("left", MoveLeft, context),
        KeyBinding::new("right", MoveRight, context),
        KeyBinding::new("up", MoveUp, context),
        KeyBinding::new("down", MoveDown, context),
        KeyBinding::new("shift-left", SelectLeft, context),
        KeyBinding::new("shift-right", SelectRight, context),
        KeyBinding::new("shift-up", SelectUp, context),
        KeyBinding::new("shift-down", SelectDown, context),
        KeyBinding::new("home", MoveLineStart, context),
        KeyBinding::new("end", MoveLineEnd, context),
        KeyBinding::new("shift-home", SelectLineStart, context),
        KeyBinding::new("shift-end", SelectLineEnd, context),
        KeyBinding::new("pageup", PageUp, context),
        KeyBinding::new("pagedown", PageDown, context),
        KeyBinding::new("backspace", Backspace, context),
        KeyBinding::new("delete", Delete, context),
        KeyBinding::new("alt-left", MoveWordLeft, context),
        KeyBinding::new("alt-right", MoveWordRight, context),
        KeyBinding::new("alt-shift-left", SelectWordLeft, context),
        KeyBinding::new("alt-shift-right", SelectWordRight, context),
        KeyBinding::new("cmd-left", MoveLineStart, context),
        KeyBinding::new("cmd-right", MoveLineEnd, context),
        KeyBinding::new("cmd-shift-left", SelectLineStart, context),
        KeyBinding::new("cmd-shift-right", SelectLineEnd, context),
        KeyBinding::new("cmd-a", SelectAll, context),
        KeyBinding::new("cmd-alt-up", MoveDocStart, context),
        KeyBinding::new("cmd-alt-down", MoveDocEnd, context),
        KeyBinding::new("alt-backspace", BackspaceWord, context),
        KeyBinding::new("alt-delete", DeleteWord, context),
    ]);
}
impl Desktop {
    pub(super) fn has_active_excerpts(&self) -> bool {
        self.repository.is_some()
            || self
                .board
                .current
                .iter()
                .chain(self.board.queued.iter())
                .any(|h| {
                    h.access
                        .grants
                        .keys()
                        .any(|id| !h.access.ended.contains(id))
                })
            || self.repo_evidence
                && self
                    .disk
                    .store
                    .as_ref()
                    .is_some_and(|o| o.has_registered_sources())
            || self.experimental
                && self
                    .board
                    .current
                    .as_ref()
                    .is_some_and(|h| h.access.cross.len() != h.access.cross_ended.len())
    }

    pub(super) fn safety_bars(&self, mut root: gpui_kit::Div, cx: &Context<Self>) -> gpui_kit::Div {
        use Op::*;
        if self.disk.confirm.is_some() {
            let dirty = self.tabs.iter().filter(|t| self.unsaved(t[0].id)).count();
            root = root.child(
                bar()
                    .id("exit-choices")
                    .overflow_x_scroll()
                    .bg(rgb(0xfff6dc))
                    .child(format!("{dirty} {}", "unsaved documents"))
                    .child(button("Discard all and continue", DiscardAll, false, cx))
                    .child(button("Cancel Esc", CancelExit, false, cx)),
            );
        }

        if self.has_active_excerpts() {
            let mut strip = div()
                .flex()
                .items_center()
                .gap_2()
                .min_w_0()
                .flex_1()
                .id("active-excerpts")
                .overflow_x_scroll()
                .bg(rgb(0xfff6dc))
                .text_sm()
                .child("⌃⌘L · Use the shortcut while composing");
            if let Some(h) = &self.board.current {
                for g in h
                    .access
                    .grants
                    .values()
                    .filter(|g| !h.access.ended.contains(&g.id))
                {
                    let state = if h.access.frozen.contains(&g.id) {
                        "Frozen · Try again"
                    } else {
                        "Task access"
                    };
                    strip = strip.child(format!(
                        "{state} · {} · Expires {}",
                        g.task,
                        delegation::cutoff(g.expires)
                    ));
                }
                for (id, (_, x)) in
                    h.access.cross.iter().filter(|(id, _)| {
                        self.experimental && !h.access.cross_ended.contains_key(id)
                    })
                {
                    let status = if h.access.frozen.contains(id) {
                        "Frozen · Retry"
                    } else {
                        "Withdraw"
                    };
                    strip = strip
                        .child(button(format!("{status} {id}"), CrossStop(*id), false, cx))
                        .child(format!(
                            "{} → {} · Task {} · Expires {}",
                            h.snapshot.docs[&x.source].title,
                            h.snapshot.docs[&x.target].title,
                            x.task,
                            delegation::cutoff(x.expires)
                        ));
                }
            }
            root = root.child(
                bar()
                    .bg(rgb(0xfff6dc))
                    .child(button("Lock all collaboration", CrossLock, false, cx))
                    .child(strip),
            );
        }
        root
    }

    // A delegation temporarily hides Memory without forgetting its owner.
    // Render and keyboard dispatch must agree on which surface owns Find.
    fn shows_memory(&self) -> bool {
        self.board.memory.is_some_and(|owner| {
            self.workspace
                .session(self.active().id)
                .is_ok_and(|s| s.doc().id == owner)
        }) && self.delegation.is_none()
            && self.daily.current.is_none()
            && self.board.current.is_some()
            && self.disk.store.is_some()
            && self
                .field
                .as_ref()
                .is_none_or(|f| f.search.is_some() || f.palette.is_some() || f.inline_prompt())
    }

    fn cycle_menu(&mut self, down: bool, cx: &mut Context<Self>) {
        if self.active().marked {
            return;
        }
        if let Some(menu) = self.field.as_mut().and_then(|f| f.palette.as_mut()) {
            if menu.composing {
                return;
            }
            menu.cycle(down);
            cx.stop_propagation();
            cx.notify();
            return;
        }
        if let Some(search) = self.field.as_mut().and_then(|f| f.search.as_mut()) {
            if !search.composing {
                search.cycle(down);
                cx.stop_propagation();
                cx.notify();
            }
            return;
        }
        if let Some(m) = &mut self.menu {
            m.cycle(down);
            cx.stop_propagation();
            cx.notify();
        }
    }
    pub(super) fn key(&mut self, e: &KeyDownEvent, w: &mut Window, cx: &mut Context<Self>) {
        if self.daily.blank.is_some() {
            self.daily.engaged = true;
        }
        if !self.daily.flow.get_mut().hidden && self.field.is_none() {
            self.daily.flow.get_mut().reading = false;
        }
        let k = &e.keystroke;
        let key = k.key.as_str();
        let cmd = k.modifiers.platform;
        let shift = k.modifiers.shift;
        #[cfg(debug_assertions)]
        if cmd
            && key == "s"
            && std::env::args_os().nth(1).as_deref() == Some(std::ffi::OsStr::new("--ll05-ime"))
        {
            self.inspect_probe(cx);
            cx.stop_propagation();
            return;
        }
        // Clicking outside marked text can make a native IME commit raw pinyin
        // before GPUI receives the click. Offer a focus-neutral emergency lock.
        if cmd
            && k.modifiers.control
            && !shift
            && !k.modifiers.alt
            && key == "l"
            && (self.has_active_excerpts() || self.chat.armed() || self.chat.showing())
        {
            self.act(Op::CrossLock, w, cx);
            cx.stop_propagation();
            return;
        }
        if self.preview.is_some() || self.query.is_some() {
            if key == "escape" || cmd && key == "q" {
                self.preview = None;
                self.query = None;
                self.focus(w, cx);
                cx.notify();
                if cmd && key == "q" {
                    self.intent(Intent::Quit, false, w, cx);
                }
            } else if matches!(key, "tab" | "f6") {
                if shift {
                    w.focus_prev(cx)
                } else {
                    w.focus_next(cx)
                }
            } else if matches!(key, "enter" | "space") && focused_control(w, cx).is_some() {
                return;
            }
            cx.stop_propagation();
            return;
        }
        if self.chat.showing() {
            if !self.chat.running() && key == "enter" && !cmd && !shift && !e.is_held {
                self.act(Op::Enter, w, cx);
            }
            if key == "escape" || cmd && key == "q" {
                self.act(Op::Cancel, w, cx);
                if cmd && key == "q" {
                    self.intent(Intent::Quit, false, w, cx);
                }
            }
            cx.stop_propagation();
            return;
        }
        if self.page_filter.is_some() {
            if key == "escape" && !cmd {
                self.toggle_filter(w, cx);
            } else if cmd && key == "q" {
                self.toggle_filter(w, cx);
                self.intent(Intent::Quit, false, w, cx);
            } else if matches!(key, "tab" | "f6") {
                if shift {
                    w.focus_prev(cx)
                } else {
                    w.focus_next(cx)
                }
            } else if matches!(key, "enter" | "space") && focused_control(w, cx).is_some() {
                return;
            }
            cx.stop_propagation();
            return;
        }
        if self.bullet_menu.is_some() {
            if !cmd {
                self.bullet_key(key, w, cx);
                cx.stop_propagation();
                return;
            }
            self.dismiss_bullet(w, cx);
        }
        if key == "f10" && shift && !cmd && self.bullet_keyboard(w, cx) {
            cx.stop_propagation();
            return;
        }
        if self.daily.more.is_some() {
            if !cmd {
                self.more_key(key, shift, w, cx);
                cx.stop_propagation();
                return;
            }
            self.act(Op::Tools, w, cx);
        }
        if key == "escape"
            && self.repository.is_some()
            && self.nav.is_none()
            && self.field.is_none()
            && self.disk.confirm.is_none()
            && !self.active().marked
        {
            self.act(Op::Evidence(repository::Action::Close), w, cx);
            cx.stop_propagation();
            return;
        }
        if let Some((key_day, _)) = self.daily.confirm {
            if cmd && key == "q" {
                self.act(Op::Cancel, w, cx);
                self.intent(Intent::Quit, false, w, cx);
                cx.stop_propagation();
                return;
            }
            match key {
                "escape" => self.act(Op::Cancel, w, cx),
                "enter" => self.act(Op::MakeDay(key_day), w, cx),
                _ => (),
            }
            cx.stop_propagation();
            return;
        }
        if cmd
            && ((key == "," && shift) || key == "<")
            && self.nav.is_none()
            && self.field.is_none()
        {
            self.act(Op::Settings, w, cx);
            cx.stop_propagation();
            return;
        }
        let toggle = cmd && shift && !k.modifiers.control && !k.modifiers.alt && key == "b";
        if toggle || (self.nav.is_some() && !(cmd && key == "q")) {
            if toggle || key == "escape" {
                self.toggle_nav(w, cx);
            } else if let Some(row) = self.nav {
                let count = self.tabs.len() + 1 + usize::from(self.diary_available());
                match key {
                    "up" | "down" => {
                        let next = (row + if key == "up" { count - 1 } else { 1 }) % count;
                        self.nav = Some(next);
                        self.nav_scroll.scroll_to_item(next);
                        cx.notify();
                    }
                    "enter" => self.choose_nav(row, w, cx),
                    _ => {}
                }
            }
            cx.stop_propagation();
            return;
        }
        if cmd && key == "q" {
            if self.nav.is_some() {
                self.toggle_nav(w, cx);
            }
            self.intent(Intent::Quit, false, w, cx);
            cx.notify();
            cx.stop_propagation();
            return;
        }
        if self.disk.confirm.is_some() && key == "escape" {
            self.act(Op::CancelExit, w, cx);
            cx.stop_propagation();
            return;
        }
        let on_control = focused_control(w, cx).is_some();
        let enter_controls = key == "f6"
            && !cmd
            && !k.modifiers.control
            && !k.modifiers.alt
            && self.field.is_none()
            && self.menu.is_none()
            && !self.disk.choosing
            && !self.daily.composing
            && !self.tabs.iter().flatten().any(|p| p.marked);
        if enter_controls || on_control {
            if cmd || k.modifiers.control || k.modifiers.alt {
                cx.stop_propagation();
                return;
            }
            match key {
                "escape" => self.focus(w, cx),
                "tab" | "f6" => {
                    if shift {
                        w.focus_prev(cx)
                    } else {
                        w.focus_next(cx)
                    }
                }
                // GPUI matches a down/up pair on the same control.
                "enter" | "space" if !e.is_held => return,
                _ => (),
            }
            cx.notify();
            cx.stop_propagation();
            return;
        }
        if self.panel_focus.is_focused(w) && !(cmd && matches!(key, "s" | "j")) {
            cx.stop_propagation();
            return;
        }
        if self.daily.current.is_some()
            && self.field.is_none()
            && self.menu.is_none()
            && matches!(key, "pageup" | "pagedown")
        {
            let step = self.daily.flow.borrow().port * 0.9;
            self.scroll_days(if key == "pageup" { -step } else { step }, cx);
            cx.stop_propagation();
            return;
        }
        if self.daily.composing {
            return;
        }
        if self.focus_writing
            && !cmd
            && key == "escape"
            && !self.calendar.visible
            && self.field.is_none()
            && self.menu.is_none()
            && !self.shows_memory()
            && self.delegation.is_none()
            && !self.tabs.iter().flatten().any(|p| p.marked)
        {
            if !e.is_held {
                self.act(Op::FocusWriting, w, cx);
            }
            cx.stop_propagation();
            return;
        }
        if self.daily.current.is_some()
            && !cmd
            && !e.is_held
            && key == "escape"
            && self.field.is_none()
            && self.menu.is_none()
            && !self.active().marked
        {
            self.act(Op::Resume, w, cx);
            cx.stop_propagation();
            return;
        }
        if self.calendar.visible && self.field.is_none() {
            let op = match (cmd, shift, key) {
                (false, _, "escape" | "enter") => Op::Resume,
                (true, false, "o") => Op::OpenWorkspace,
                (true, true, "o") => Op::Restore,
                (true, _, "n") => Op::New,
                _ => return,
            };
            self.act(op, w, cx);
            cx.stop_propagation();
            return;
        }
        if self.field.as_ref().is_some_and(|f| {
            (f.review.is_some() || f.date.is_some() || f.memory.is_some())
                && !f.view.read(cx).focus_handle(cx).is_focused(w)
        }) {
            let Some(i) = self.tabs[self.tab]
                .iter()
                .position(|p| p.view.read(cx).focus_handle(cx).is_focused(w))
            else {
                return;
            };
            self.side = i;
            self.field = None;
            cx.notify();
        }
        if let Some(f) = &self.field {
            let input = if f.settings {
                self.shortcut_filter.as_ref().unwrap_or(&f.view)
            } else {
                &f.view
            };
            if input
                .update(cx, |v, cx| v.marked_text_range(w, cx))
                .is_some()
            {
                return;
            }
            match (cmd, key) {
                (true, "f") if f.settings => self.act(Op::ShortcutTab(true), w, cx),
                (false, "tab") if f.settings => {
                    self.act(Op::ShortcutTab(self.shortcut_filter.is_none()), w, cx)
                }
                (false, "up" | "down") if f.overview.is_some() => {
                    self.act(Op::Graph(overview::Action::Next(key == "down")), w, cx)
                }
                (false, "up" | "down") if f.switcher.is_some() => {
                    self.act(Op::CycleWorkspace(key == "down"), w, cx)
                }
                (false, "up" | "down") if self.daily.picker.is_some() => {
                    self.move_picker(key == "down", w, cx)
                }
                (true, "g") if self.experimental && f.memory.is_some() => {
                    self.act(Op::CrossPick, w, cx)
                }
                (true, "j") if f.palette.is_some() => {
                    self.act(Op::Cancel, w, cx);
                    if self.field.is_none() {
                        self.act(Op::Other, w, cx);
                    }
                }
                (true, "j") if f.memory.is_some() => self.act(Op::Other, w, cx),
                (false, "up" | "down") if f.memory.is_some() => {
                    self.act(Op::MemoryNext(key == "down"), w, cx)
                }
                (false, "tab") if f.memory.is_some() => self.act(Op::MemoryKind, w, cx),
                (true, "enter" | "backspace") if f.memory.is_some() => {
                    self.act(Op::MemoryEdit(key == "backspace"), w, cx)
                }
                (true, "l") if f.memory.is_some() => self.act(Op::MemoryJump, w, cx),
                (false, "/" | "／")
                    if !shift
                        && !k.modifiers.alt
                        && !k.modifiers.control
                        && f.palette.as_ref().is_some_and(|m| m.escape_armed) =>
                {
                    self.act(
                        Op::InsertTrigger(if key == "/" { "/" } else { "／" }),
                        w,
                        cx,
                    )
                }
                (false, "backspace") if f.palette.as_ref().is_some_and(|m| m.query.is_empty()) => {
                    self.act(Op::Cancel, w, cx)
                }
                (false, "up" | "down") if f.search.is_some() || f.palette.is_some() => {
                    self.cycle_menu(key == "down", cx)
                }
                (false, "escape") => self.act(Op::Cancel, w, cx),
                (true, "s") if f.title => {
                    self.finish_title(w, cx);
                    if self.field.is_none() {
                        self.act(Op::Save, w, cx);
                    }
                }
                (false, "pagedown" | "pageup") if f.search.is_some() => {
                    self.act(Op::SearchPage(key == "pagedown"), w, cx)
                }
                (true, "enter") if f.search.is_some() => {
                    let search = f.search.as_ref().unwrap();
                    if search.can_create(self) {
                        self.act(
                            Op::CreateFound(f.view.entity_id(), search.generation),
                            w,
                            cx,
                        )
                    }
                }
                (_, "enter") if e.is_held && f.palette.is_some() => (),
                (_, "enter") => self.act(Op::Apply, w, cx),
                (true, "v") => {
                    if let Some(s) = cx.read_from_clipboard().and_then(|item| item.text()) {
                        // A pasted slash is a query, never a second keystroke.
                        let view = input.clone();
                        if let Some(menu) = self.field.as_mut().and_then(|f| f.palette.as_mut()) {
                            menu.escape_armed = false;
                        }
                        view.update(cx, |v, cx| {
                            v.dispatch_command(
                                RichCommand::InsertText(s.replace(['\r', '\n'], " ")),
                                cx,
                            );
                        });
                    }
                }
                _ => return,
            }
            cx.stop_propagation();
            return;
        }
        if self.active().marked {
            return;
        }
        if !cmd && let Some(menu) = &mut self.menu {
            let n = menu.len();
            match key {
                "o" if k.modifiers.control && menu.page.is_some() => {
                    if !e.is_held {
                        menu.toggle_preview()
                    }
                }
                "escape" if menu.page.as_ref().is_some_and(|p| p.preview) => {
                    menu.page.as_mut().unwrap().preview = false
                }
                "escape" => self.menu = None,
                "enter" => {
                    let i = menu.index;
                    if n > 0 && !menu.prompting() && !e.is_held {
                        self.act(Op::Choose(i), w, cx)
                    }
                }
                "up" | "down" => menu.cycle(key == "down"),
                _ => return,
            }
            cx.notify();
            cx.stop_propagation();
            return;
        }
        if self.chat.armed() && !cmd && !shift {
            if key == "escape" {
                self.chat = Default::default();
                cx.stop_propagation();
                return;
            }
            if key == "enter" && e.is_held {
                cx.stop_propagation();
                return;
            }
        }
        let op = match (cmd, shift, key) {
            (_, false, "/" | "／")
                if !k.modifiers.alt && !k.modifiers.control && (cmd || self.can_slash()) =>
            {
                Op::Commands { typed_slash: !cmd }
            }
            (false, false, "escape") if self.delegation.is_some() => {
                Op::Delegate(delegation::Choice::Cancel)
            }
            (false, false, "escape") if self.shows_memory() => Op::CloseMemory,
            (true, false, "f") if self.shows_memory() => Op::Browse,
            (true, false, "f") => Op::Search,
            (true, false, "l") => Op::Follow,
            (true, true, "l") => Op::CopyRef,

            (true, false, "s") => Op::Save,
            (true, true, "m") => Op::Export,
            (true, true, "s") => Op::Backup,
            (true, true, "o") => Op::Restore,
            (true, false, "o") => Op::OpenWorkspace,
            (true, false, "k") => Op::Link,
            (true, true, "e") => Op::CodeBlock,
            (true, false, "b") => Op::Style(Format::Bold),
            (true, false, "i") => Op::Style(Format::Italic),
            (true, true, "x") => Op::Style(Format::Strike),
            (true, true, "h") => Op::Style(Format::Highlight),
            (true, false, "e") => Op::Style(Format::Code),
            (true, true, "k") => Op::Style(Format::Clear),
            (true, _, "1") if k.modifiers.alt => Op::Style(Format::H1),
            (true, _, "2") if k.modifiers.alt => Op::Style(Format::H2),
            (true, _, "3") if k.modifiers.alt => Op::Style(Format::H3),
            (true, _, "0") if k.modifiers.alt => Op::Style(Format::Body),
            (true, _, "n") => Op::New,
            (true, _, "r") => Op::Rename,
            (true, _, "d") => Op::Split,
            (true, _, "j") => Op::Other,
            (true, _, "w") => Op::Close,
            (true, false, "z") => Op::Undo,
            (true, true, "z") => Op::Redo,
            (true, true, "up") => Op::Up,
            (true, true, "down") => Op::Down,
            (true, false, "up" | "down") => Op::Fold,
            (true, _, ".") => Op::Zoom,
            (true, _, ",") => Op::Back,
            (true, _, "enter") => Op::Task,
            (true, true, "backspace") => Op::Delete,
            (true, false, "c") => Op::Copy,
            (true, true, "c") => Op::CopyTree,
            (true, false, "v") => Op::Paste,
            (true, true, "v") => Op::Plain,
            (false, false, "enter") => Op::Enter,
            (false, true, "enter") => Op::Break,
            (false, false, "tab") => Op::Indent,
            (false, true, "tab") => Op::Outdent,
            _ => return,
        };
        cx.stop_propagation();
        self.act(op, w, cx)
    }
    fn backspace(
        &mut self,
        _: &gpui_rich::gpui::view::Backspace,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self
            .field
            .as_ref()
            .and_then(|f| f.palette.as_ref())
            .is_some_and(|m| !m.composing && m.query.is_empty())
        {
            self.act(Op::Cancel, w, cx);
            cx.stop_propagation();
            return;
        }
        self.erase_boundary(false, w, cx);
    }
    fn erase_boundary(&mut self, forward: bool, w: &mut Window, cx: &mut Context<Self>) {
        if self.daily.unbound() || self.field.is_some() || self.active().marked {
            return;
        }
        let p = self.active();
        if !p.view.read(cx).focus_handle(cx).is_focused(w) {
            return;
        }
        if let Some(s) = p.map.selection(p.view.read(cx)) {
            let at_boundary = if forward {
                self.workspace
                    .session(p.id)
                    .ok()
                    .and_then(|sesh| sesh.doc().block(s.focus.block).ok())
                    .is_some_and(|b| s.focus.gap == b.content.body.len())
            } else {
                s.focus.gap == 0
            };
            if s.anchor.block != s.focus.block || (s.anchor == s.focus && at_boundary) {
                cx.stop_propagation();
                self.act(Op::Erase { forward }, w, cx);
            }
        }
    }
}
// Toolbar navigation is opt-in. Keep Tab for the outliner until F6.
pub(super) trait KeyboardControl: InteractiveElement {
    fn keyboard(self, label: impl Into<SharedString>) -> Self {
        let mut context = gpui_kit::KeyContext::default();
        context.set("libraline_control", label);
        self.tab_index(1)
            .key_context(context)
            .on_mouse_down(gpui_kit::MouseButton::Left, |_, w, _| w.prevent_default())
            .focus(|s| s.bg(rgb(0xc9e6ff)).text_color(rgb(0x123957)).underline())
    }
}
impl<T: InteractiveElement> KeyboardControl for T {}

pub(super) fn focused_control(w: &Window, cx: &App) -> Option<SharedString> {
    w.focused(cx).filter(|h| h.tab_index == 1 && h.tab_stop)?;
    w.context_stack()
        .iter()
        .rev()
        .find_map(|c| c.get("libraline_control").cloned())
}

pub(super) fn button(
    label: impl Into<SharedString>,
    op: Op,
    active: bool,
    cx: &Context<Desktop>,
) -> impl IntoElement {
    panel_button(label, op, active, true, cx)
}

fn panel_button(
    label: impl Into<SharedString>,
    op: Op,
    active: bool,
    enabled: bool,
    cx: &Context<Desktop>,
) -> impl IntoElement {
    let label = label.into();
    let control = div()
        .id(label.clone())
        .when(enabled, |control| control.keyboard(label.clone()));
    #[cfg(test)]
    let control = control.debug_selector(|| match op {
        Op::CrossStop(_) => "stop-excerpt".into(),
        Op::Found(_) => format!("search-hit-{}", label.split_whitespace().next().unwrap()),
        _ => label.to_string(),
    });
    control
        .flex_none()
        .rounded_md()
        .px_2()
        .py_1()
        .when(active, |s| s.underline())
        .bg(rgb(if active { 0xddeeea } else { 0xf2f5f7 }))
        .text_color(rgb(if active { 0x146955 } else { 0x415465 }))
        .text_sm()
        .when(enabled, |s| {
            s.cursor_pointer()
                .hover(|s| s.bg(rgb(0xe0e9ef)))
                .on_click(cx.listener(move |this, _, w, cx| this.act(op, w, cx)))
        })
        .child(label)
}
pub(super) fn bar() -> gpui_kit::Div {
    div()
        .flex()
        .items_center()
        .gap_2()
        .px_4()
        .py_2()
        .flex_none()
}
impl Desktop {
    // AppKit also updates the Window menu. Publish only the final title for this frame.
    pub(super) fn sync_title(&mut self, publish: impl FnOnce(&str)) {
        let title = if self.calendar.visible {
            "Today — LibraLine".to_owned()
        } else if let Some(key) = self.daily.current {
            format!("Daily Notes · {} — LibraLine", key.1)
        } else {
            let doc = self.workspace.session(self.active().id).unwrap().doc();
            format!("{} — LibraLine", doc.title)
        };
        if self.last_title != title {
            publish(&title);
            self.last_title = title;
        }
    }
}

impl Render for Desktop {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        use Op::*;
        #[cfg(target_os = "macos")]
        self.measure_frame(w, cx);
        if !self.tabs.iter().flatten().any(|p| p.marked) && self.field.is_none() {
            self.board.flush();
        }
        self.prune_repository();
        self.dismiss_hidden_bullet(w, cx);
        self.sync_title(|title| w.set_window_title(title));
        if let Some(f) = &self.field
            && let Some(map) = &f.overview
        {
            return map.render(&f.view, w, cx);
        }
        if let Some(f) = &self.field
            && let Some(s) = &f.search
            && let Some(table) = &s.pages
        {
            return self.pages_screen(f, s, table, w, cx);
        }
        let window_width = f32::from(w.viewport_size().width);
        let dock = self.nav_docked(window_width);
        let width = window_width
            - if dock || self.sidebar_visible(window_width) {
                appearance::RAIL
            } else {
                0.
            };
        if self.calendar.visible {
            return self.shell(
                self.daily_view(width, self.sidebar_visible(window_width), cx),
                dock,
                w,
                cx,
            );
        }
        // Compute caret visibility before either toolbar reads it so the
        // return action is correct even on the last frame of a scroll.
        let stream = self.daily.current.map(|key| self.stream(key, width, w, cx));
        let p = self.active();
        let session = self.workspace.session(p.id).unwrap();
        let d = session.doc();
        let state = session.view(p.id).unwrap();
        let current = state.selection.and_then(|s| d.block(s.focus.block).ok());
        let split = self.daily.current.is_none() && self.paired();
        let compact = !appearance::fits_pair(width);
        let panel_only = compact && self.repository.is_some() && self.field.is_none() && !p.marked;
        if panel_only
            && focused_control(w, cx).is_none()
            && self.nav.is_none()
            && !self.panel_focus.is_focused(w)
        {
            w.focus(&self.panel_focus, cx);
        } else if !panel_only && self.nav.is_none() && self.panel_focus.is_focused(w) {
            self.focus(w, cx);
        }
        let mut root = div()
            .size_full()
            .flex()
            .flex_col()
            .when(panel_only, |s| s.track_focus(&self.panel_focus))
            .when(self.chat.showing(), |s| s.track_focus(&self.nav_focus))
            .bg(rgb(0xffffff))
            .text_color(rgb(appearance::INK))
            .font_family(self.font.family)
            .capture_key_down(cx.listener(Self::key))
            .capture_action(
                cx.listener(|h, _: &gpui_rich::gpui::view::MoveDown, w, cx| {
                    if h.daily.picker.is_some() {
                        cx.stop_propagation();
                        h.move_picker(true, w, cx)
                    } else if h.field.as_ref().is_some_and(|f| f.memory.is_some()) {
                        cx.stop_propagation();
                        h.act(Op::MemoryNext(true), w, cx)
                    } else {
                        h.cycle_menu(true, cx)
                    }
                }),
            )
            .capture_action(cx.listener(|h, _: &gpui_rich::gpui::view::MoveUp, w, cx| {
                if h.daily.picker.is_some() {
                    cx.stop_propagation();
                    h.move_picker(false, w, cx)
                } else if h.field.as_ref().is_some_and(|f| f.memory.is_some()) {
                    cx.stop_propagation();
                    h.act(Op::MemoryNext(false), w, cx)
                } else {
                    h.cycle_menu(false, cx)
                }
            }))
            .capture_action(
                cx.listener(|h, _: &gpui_rich::gpui::view::PageDown, w, cx| {
                    if h.field.as_ref().is_some_and(|f| f.search.is_some()) {
                        cx.stop_propagation();
                        h.act(Op::SearchPage(true), w, cx);
                    } else if h.field.as_ref().is_some_and(|f| f.palette.is_some()) {
                        cx.stop_propagation();
                        h.act(Op::CommandPage(true), w, cx);
                    }
                }),
            )
            .capture_action(cx.listener(|h, _: &gpui_rich::gpui::view::PageUp, w, cx| {
                if h.field.as_ref().is_some_and(|f| f.search.is_some()) {
                    cx.stop_propagation();
                    h.act(Op::SearchPage(false), w, cx);
                } else if h.field.as_ref().is_some_and(|f| f.palette.is_some()) {
                    cx.stop_propagation();
                    h.act(Op::CommandPage(false), w, cx);
                }
            }))
            .capture_action(cx.listener(Self::backspace))
            .capture_action(
                cx.listener(|h, _: &gpui_rich::gpui::view::BackspaceWord, w, c| {
                    h.erase_boundary(false, w, c)
                }),
            )
            .capture_action(
                cx.listener(|h, _: &gpui_rich::gpui::view::DeleteWord, w, c| {
                    h.erase_boundary(true, w, c)
                }),
            )
            .capture_action(cx.listener(|h, _: &gpui_rich::gpui::view::Delete, w, c| {
                h.erase_boundary(true, w, c)
            }))
            .capture_action(
                cx.listener(|this, _: &gpui_rich::gpui::view::Indent, w, cx| {
                    cx.stop_propagation();
                    if this.field.as_ref().is_some_and(|f| f.memory.is_some()) {
                        this.act(Op::MemoryKind, w, cx)
                    } else if this.field.is_none() {
                        this.act(Indent, w, cx)
                    }
                }),
            )
            .capture_action(
                cx.listener(|this, _: &gpui_rich::gpui::view::Outdent, w, cx| {
                    cx.stop_propagation();
                    if this.field.is_none() {
                        this.act(Outdent, w, cx)
                    }
                }),
            )
            .when(!self.focus_writing, |root| {
                root.child(self.writing_bar(width, split, cx))
            })
            .when(self.focus_writing, |root| {
                let status = self.write_state();
                root.child(
                    appearance::header()
                        .when(
                            matches!(status, "Save failed · Retry" | "Pending confirmation"),
                            |line| {
                                let label = if status == "Save failed · Retry" {
                                    "Save failed"
                                } else {
                                    status
                                };
                                let warning =
                                    div().text_sm().text_color(rgb(0xb64040)).child(label);
                                #[cfg(test)]
                                let warning = warning.debug_selector(|| "focus-warning".into());
                                line.child(warning)
                            },
                        )
                        .child(self.notice_space())
                        .when(
                            self.daily.current.is_some() && self.daily.flow.borrow().hidden,
                            |s| s.child(button("Return to cursor", JumpFocus, false, cx)),
                        )
                        .child(button("Exit focus · Esc", FocusWriting, false, cx)),
                )
            });
        root = self.safety_bars(root, cx);
        let failures = self.failed_pages();
        if !failures.is_empty() {
            root = root.child(
                div()
                    .px_3()
                    .text_sm()
                    .text_color(rgb(0xb64040))
                    .id("failed-pages")
                    .max_h(px(88.))
                    .overflow_y_scroll()
                    .children(failures.into_iter().map(|warning| div().child(warning))),
            );
        }
        if let Some(preview) = self
            .field
            .as_ref()
            .and_then(|f| f.excerpt.as_ref())
            .and_then(|x| x.comparison.as_ref())
        {
            root = root.child(
                div()
                    .id("excerpt-preview")
                    .max_h(px(264.))
                    .overflow_y_scroll()
                    .p_3()
                    .bg(rgb(0xf1f6fb))
                    .text_sm()
                    .child(preview.clone()),
            );
        }
        if let Some(f) = self.field.as_ref().filter(|f| {
            !f.inline_prompt()
                && self.daily.picker.is_none()
                && self.daily.form.is_none()
                && !f.title
                && !f.settings
                && f.search.is_none()
                && f.palette.is_none()
                && f.switcher.is_none()
        }) {
            root = root.child(
                bar()
                    .child(
                        (if let Some(browser) = &f.memory {
                            browser.label()
                        } else if let Some(r) = &f.review {
                            r.label()
                        } else if f.excerpt.is_some() {
                            "Source lines · First-last · Enter to preview, then confirm to save"
                        } else {
                            "Page title"
                        })
                        .to_owned(),
                    )
                    .child(
                        gpui_kit::base::FocusableExt::focus_ring(RichEditor::new(&f.view), false)
                            .flex_1()
                            .h(px(48.)),
                    )
                    .child(button("Confirm ↵", Apply, true, cx))
                    .child(button("Cancel", Cancel, false, cx)),
            );
        }
        if let Some(stream) = stream {
            if self.daily.flow.borrow().failed {
                root = root.child(bar().child(button("Load failed · Retry", RetryDays, true, cx)));
            }
            root = root.child(stream);
            return self.shell(self.with_commands(root, false, w, cx), dock, w, cx);
        }
        if let Some(collaboration::Confirmation {
            intent: collaboration::Intent::Share(card, target, (rev, _), preview),
            ..
        }) = self.field.as_ref().and_then(|f| f.review.as_ref())
        {
            root = root.child(
                div()
                    .id("share-preview")
                    .max_h(px(175.))
                    .overflow_y_scroll()
                    .bg(rgb(0xe8f5f1))
                    .px_4()
                    .py_2()
                    .child(format!(
                        "Decision v{} → Only {} r{} · {}",
                        card.reviews.len(),
                        target,
                        rev,
                        d.block(*target)
                            .map(|b| b.content.body.plain())
                            .unwrap_or_default()
                    ))
                    .child(div().child(preview.clone().unwrap_or_else(|| {
                        "Only redacted text will be shared. Remove sensitive details first.".into()
                    }))),
            );
        }
        if let Some(browser) = self.field.as_ref().and_then(|f| f.memory.as_ref()) {
            root = root.child(browser.panel(self.experimental, cx));
        }
        if self.field.as_ref().is_some_and(|f| {
            !f.inline_prompt()
                && self.daily.picker.is_none()
                && self.daily.form.is_none()
                && !f.title
                && !f.settings
                && f.palette.is_none()
                && f.search.is_none()
                && f.review.is_none()
                && f.switcher.is_none()
        }) {
            return self.shell(
                root.child(bar().text_sm().child(self.status.clone())),
                dock,
                w,
                cx,
            );
        }
        // Floating queries keep the saved projection in the layout, with its
        // controls out of pointer and keyboard navigation until dismissal.
        if self.shows_memory()
            && let Some(h) = &self.board.current
            && let Some(s) = &self.disk.store
        {
            root = root.child(note_memory(
                h,
                d.id,
                session.dirty(),
                s.identity().generation,
                self.field.is_none(),
                cx,
            ));
        }
        if let Some(panel) = &self.delegation {
            use delegation::{Choice as C, Panel};
            let mut header = bar().id("grant-header").overflow_x_scroll().child(button(
                "Cancel delegation preview",
                Delegate(C::Cancel),
                false,
                cx,
            ));
            match panel {
                Panel::Log(items) => {
                    let mut list = div()
                        .id("cross-log")
                        .overflow_y_scroll()
                        .max_h(px(280.))
                        .px_4()
                        .text_sm()
                        .child("Private · Exported copies cannot be recalled");
                    if items.is_empty() {
                        list = list.child(div().child("No deliveries yet"));
                    }
                    for (id, active, description) in items {
                        list = list.child(
                            div()
                                .py_2()
                                .when(*active, |el| {
                                    el.child(button(
                                        format!("Stop delivery {id}"),
                                        CrossStop(*id),
                                        false,
                                        cx,
                                    ))
                                })
                                .child(div().child(format!("{id} · {description}"))),
                        );
                    }
                    root = root.child(header).child(list);
                }
                Panel::Handoff(draft, pair, write) => {
                    use libraline_service::ipc::Stage;
                    header = header.child(format!(
                        "Handoff · Expires {} · Exported copies cannot be recalled",
                        delegation::cutoff(draft.expires())
                    ));
                    if let Some(pair) = pair {
                        header = header.child(button(
                            "Refresh connection",
                            Delegate(C::Refresh),
                            false,
                            cx,
                        ));
                        header = match pair.stage() {
                            Stage::Listening => header.child(format!(
                                "Run libraline-mcp host {} in a private terminal",
                                pair.path().display()
                            )),
                            Stage::Check { label, proof } => header.child(format!(
                                "Verify {} and enter {} in that terminal",
                                String::from_utf8_lossy(&label),
                                String::from_utf8_lossy(&proof)
                            )),
                            Stage::Matched => header.child(button(
                                if *write {
                                    "Confirm handoff and allow appends"
                                } else {
                                    "Confirm read-only handoff"
                                },
                                Delegate(C::Approve),
                                true,
                                cx,
                            )),
                            _ => header.child(button("Reconnect", Delegate(C::Connect), false, cx)),
                        };
                    } else {
                        header = header
                            .child(button(
                                "Export Markdown",
                                Delegate(C::ExportHandoff),
                                false,
                                cx,
                            ))
                            .child(button("Allow appends", Delegate(C::Write), *write, cx))
                            .child(button("Connect recipient", Delegate(C::Connect), true, cx));
                    }
                    let mut options = div()
                        .id("handoff-options")
                        .flex_1()
                        .min_w_0()
                        .h(px(216.))
                        .overflow_y_scroll()
                        .child("Select saved sources. Select cross-page excerpts again to include them.");
                    if pair.is_none() {
                        for (i, c) in draft.options().iter().enumerate() {
                            if c.block != draft.task() {
                                options = options.child(
                                    div()
                                        .py_1()
                                        .child(button(
                                            format!(
                                                "{} r{}{}",
                                                c.block,
                                                c.revision,
                                                cross_label(draft.expires_for(c.block))
                                            ),
                                            Delegate(C::Toggle(i)),
                                            draft.clips().contains(c),
                                            cx,
                                        ))
                                        .child(div().child(c.text.clone())),
                                );
                            }
                        }
                    }
                    let preview = div()
                        .id("handoff-preview")
                        .flex_1()
                        .min_w_0()
                        .h(px(216.))
                        .overflow_y_scroll()
                        .bg(rgb(0xf2f7f7))
                        .p_2()
                        .child(draft.markdown());
                    root = root.child(header).child(
                        div()
                            .flex()
                            .text_sm()
                            .px_4()
                            .gap_2()
                            .when(pair.is_none(), |s| s.child(options))
                            .child(preview),
                    );
                }
                Panel::Pending(pair, _, task) => {
                    use libraline_service::ipc::Stage;
                    header = header.child(button(
                        "Refresh connection",
                        Delegate(C::Refresh),
                        false,
                        cx,
                    ));
                    match pair.stage() {
                        Stage::Listening => {
                            header = header.child(format!(
                                "Run libraline-mcp host {} in a private terminal",
                                pair.path().display()
                            ))
                        }
                        Stage::Check { label, proof } => {
                            header = header.child(format!(
                                "Verify terminal {} · Enter {} only there · Authorize within 60 seconds",
                                String::from_utf8_lossy(&label),
                                String::from_utf8_lossy(&proof)
                            ))
                        }
                        Stage::Matched => {
                            header = header.child(button(
                                format!("Confirm pairing and preview task {task}"),
                                Delegate(C::Match),
                                true,
                                cx,
                            ))
                        }
                        _ => header = header.child("Connection closed. Retry."),
                    }
                    root = root.child(header);
                }
                Panel::Locked(grants) => {
                    header = header.child("Locked · Review previous grants");
                    for (id, task) in grants {
                        header = header.child(button(
                            format!("Revoke {id} · Task {task}"),
                            Delegate(C::End(*id)),
                            false,
                            cx,
                        ));
                    }
                    root = root.child(header);
                }
                Panel::Convert(..) => {
                    header = header
                        .child("Keep the text, position and ID. Save before granting access.")
                        .child(button("Convert to task", Delegate(C::Convert), true, cx));
                    root = root.child(header);
                }
                Panel::Task {
                    preview,
                    previous,
                    pair,
                } => {
                    let g = preview.grant();
                    header = header
                        .child(format!(
                            "{} · {} · Task {}",
                            if pair.is_some() {
                                "Verified"
                            } else {
                                "Local only"
                            },
                            g.actor,
                            g.task
                        ))
                        .child(button("Allow appends", Delegate(C::Write), g.write, cx));
                    for (seconds, label) in
                        [(600, "10 minutes"), (1800, "30 minutes"), (3600, "1 hour")]
                    {
                        header = header.child(button(
                            label,
                            Delegate(C::Duration(seconds)),
                            g.expires - g.issued == seconds,
                            cx,
                        ));
                    }
                    header = header.child(button(
                        "Approve selected versions",
                        Delegate(C::Approve),
                        true,
                        cx,
                    ));
                    let mut list = div()
                        .id("grant-options")
                        .max_h(px(195.))
                        .overflow_y_scroll()
                        .px_4()
                        .text_sm();
                    for id in previous {
                        list = list.child(bar().child(button(
                            format!("End previous delegation {id}"),
                            Delegate(C::End(*id)),
                            false,
                            cx,
                        )));
                    }
                    list = list.child(format!(
                        "{} selected · Expires {} · Only the saved versions shown will be delivered. Delivered copies cannot be recalled.",
                        g.clips.len(),
                        delegation::cutoff(g.expires)
                    ));
                    for (i, c) in preview.options().iter().enumerate() {
                        let selected = g.clips.contains(c);
                        let marker = if c == &g.clips[0] {
                            "Task"
                        } else if selected {
                            "Selected"
                        } else {
                            "Not selected"
                        };
                        list = list.child(
                            div()
                                .py_1()
                                .child(button(
                                    format!(
                                        "{marker} · {} r{}{}",
                                        c.block,
                                        c.revision,
                                        cross_label(preview.expires_for(c.block))
                                    ),
                                    Delegate(C::Toggle(i)),
                                    selected,
                                    cx,
                                ))
                                .child(div().child(c.text.clone())),
                        );
                    }
                    root = root.child(header).child(list);
                }
            }
        }
        let mut panes = div().flex().flex_1().min_h_0().gap_2();
        for (i, (tab, side)) in self.columns().into_iter().enumerate() {
            let pane = &self.tabs[tab][side];
            let session = self.workspace.session(pane.id).unwrap();
            let d = session.doc();
            if panel_only || ((compact || self.repository.is_some()) && i != self.column()) {
                continue;
            }
            let mut path = bar().text_sm().text_color(rgb(0x547382));
            if let Some(id) = pane.root {
                path = path
                    .child(button(
                        format!("‹ Back to page {}", i + 1),
                        ReturnPane(i),
                        false,
                        cx,
                    ))
                    .child(
                        div()
                            .truncate()
                            .child(d.block(id).unwrap().content.body.plain()),
                    );
            }
            let overlay = self.board.task.and_then(|(doc, task)| {
                if doc != d.id
                    || i != self.column()
                    || self.field.is_some()
                    || self.delegation.is_some()
                    || !pane.map.rows.contains(&task)
                    || !d
                        .block(task)
                        .is_ok_and(|b| matches!(b.content.kind, Kind::Task { .. }))
                {
                    return None;
                }
                let top = pane.map.attachment_top(pane.view.read(cx), task)?;
                Some(task_records(
                    self,
                    task,
                    doc,
                    session.dirty()
                        || !self.disk.pending.is_empty()
                        || self.tabs.iter().flatten().any(|p| p.marked),
                    top,
                    cx,
                ))
            });
            let single = (!split || compact) && self.repository.is_none();
            let inset = appearance::inset(if single { width } else { 0. });
            let heading = div()
                .id(("page-title", i))
                .when(!self.field.as_ref().is_some_and(|f| f.title), |s| {
                    s.keyboard(format!("Pane {} · Rename", i + 1))
                })
                .flex_none()
                .max_h(px(90.))
                .mt(px(if single { 36. } else { 12. }))
                .mb(px(if single { 32. } else { 12. }))
                .px(px(inset))
                .overflow_y_scroll()
                .cursor_pointer()
                .on_click(cx.listener(move |h, _, w, cx| {
                    if h.field.is_none()
                        && !h.tabs.iter().flatten().any(|p| p.marked)
                        && h.disk.confirm.is_none()
                    {
                        (h.tab, h.side) = (tab, side);
                        h.act(Rename, w, cx);
                    }
                }))
                .when_some(
                    self.field
                        .as_ref()
                        .filter(|f| f.title && i == self.column()),
                    |s, f| {
                        s.cursor_text()
                            .on_mouse_down_out(cx.listener(|h, _, w, c| {
                                h.finish_title(w, c);
                                if h.field.as_ref().is_some_and(|f| f.title) {
                                    // GPUI dispatches outside press in capture before the body editor.
                                    h.focus(w, c);
                                    c.stop_propagation();
                                }
                            }))
                            .child(
                                div()
                                    .w_full()
                                    .relative()
                                    // Keep the measured title height so the body stays under the pointer.
                                    .child(
                                        appearance::title()
                                            .max_h(px(90.))
                                            .invisible()
                                            .child(d.title.clone()),
                                    )
                                    .child(
                                        div().absolute().inset_0().child(
                                            gpui_kit::base::FocusableExt::focus_ring(
                                                RichEditor::new(&f.view),
                                                false,
                                            )
                                            .size_full(),
                                        ),
                                    ),
                            )
                    },
                )
                .when(
                    i != self.column() || !self.field.as_ref().is_some_and(|f| f.title),
                    |s| s.child(appearance::title().child(d.title.clone())),
                );
            #[cfg(test)]
            let heading = heading.debug_selector(|| format!("page-title-{i}"));
            panes = panes.child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .when(single, |s| s.max_w(px(appearance::WIDTH)).mx_auto())
                    .when(
                        split && !compact && i == 1 && self.repository.is_none(),
                        |s| s.border_l_1().border_color(rgb(0xdce3e8)),
                    )
                    .child(heading)
                    .when(pane.root.is_some(), |s| s.child(path))
                    .child(
                        div()
                            .flex_1()
                            .min_h_0()
                            // Root list indent is 20 pt. Body starts 13 px after title.
                            .ml(px(inset + 13. - 20. * 4. / 3.))
                            .mr(px(inset))
                            .relative()
                            .flex()
                            .child(
                                gpui_kit::base::FocusableExt::focus_ring(
                                    RichEditor::new(&pane.view),
                                    false,
                                )
                                .flex_1()
                                .size_full(),
                            )
                            .child(outline(pane, session.view(pane.id).unwrap()))
                            .children(overlay),
                    )
                    .when(
                        !self.focus_writing
                            && i == self.column()
                            && self.daily.current.is_none()
                            && pane.root.is_none()
                            && self.repository.is_none()
                            && self.disk.store.is_some()
                            && (!session.dirty() || self.unsaved(pane.id)),
                        |column| column.child(self.references(pane, d.id, w, cx)),
                    ),
            )
        }
        if let Some(repo) = &self.repository
            && (!compact || panel_only)
        {
            // Keep padding and borders inside the panel's half of the row.
            panes = panes.child(
                div()
                    .flex()
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .child(repo.render(cx)),
            );
        }
        let message = self.save_warning(d.id);
        let related = current.is_some_and(|b| {
            self.board
                .current
                .as_ref()
                .is_some_and(|board| board.access.children.values().any(|c| c.task == b.id))
        });
        if related || message.is_some() {
            root = root.child(
                bar()
                    .text_sm()
                    .children(message.map(|m| div().text_color(rgb(0x8a5314)).child(m)))
                    .when(related, |bar| {
                        bar.child(button(
                            if session.dirty() {
                                "Collaboration · Draft not reviewed"
                            } else {
                                "Collaboration history"
                            },
                            Collaborate,
                            false,
                            cx,
                        ))
                    }),
            );
        }
        root = root.child(panes);
        self.shell(
            self.with_commands(
                root,
                (split || self.repository.is_some()) && !compact,
                w,
                cx,
            ),
            dock,
            w,
            cx,
        )
    }
}
impl Desktop {
    fn with_commands(
        &self,
        mut root: gpui_kit::Div,
        paired: bool,
        w: &mut Window,
        cx: &Context<Self>,
    ) -> gpui_kit::Div {
        use Op::*;
        if self.field.is_none()
            && let Some(m) = &self.menu
        {
            if let Some(page) = &m.page {
                return self.page_search(root, m, page, paired, w, cx);
            }
            let pos = self.placement(w, cx, 9, paired);
            let panel = div().id("reference-menu");
            #[cfg(test)]
            let panel = panel.debug_selector(|| "reference-menu".into());
            let mut list = panel
                .absolute()
                .left(px(pos.left))
                .top(px(pos.top))
                .w(px(pos.width))
                .max_h(px(pos.height))
                .occlude()
                .overflow_y_scroll()
                .bg(rgb(0xffffff))
                .shadow_lg()
                .rounded_md()
                .border_1()
                .border_color(rgb(0xd5dce2))
                .p_1()
                .text_sm()
                .child(m.heading);
            for (i, (_, label, allowed)) in m
                .items
                .iter()
                .enumerate()
                .skip(m.index.saturating_sub(2))
                .take(4)
            {
                list = list.child(location_row(
                    i,
                    label,
                    &label.preview,
                    *allowed,
                    Choose(i),
                    i == m.index,
                    cx,
                ));
            }
            if let Some(label) = m.day_label() {
                list = list.child(button(
                    label,
                    Choose(m.items.len()),
                    m.index == m.items.len(),
                    cx,
                ));
            }

            return root.child(list);
        }
        let dismiss = || {
            div().absolute().inset_0().occlude().on_mouse_down(
                gpui_kit::MouseButton::Left,
                cx.listener(|h, _, w, c| {
                    w.prevent_default();
                    c.stop_propagation();
                    h.act(Cancel, w, c);
                }),
            )
        };
        if let Some((key, split)) = self.daily.confirm {
            return root.child(dismiss()).child(
                div()
                    .absolute()
                    .inset_0()
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(
                        bar()
                            .id("make-day")
                            .max_w_full()
                            .occlude()
                            .bg(rgb(0xffffff))
                            .rounded_md()
                            .shadow_lg()
                            .overflow_x_scroll()
                            .child(format!("{} · {}", key.1, "No page yet"))
                            .child(button(
                                if split {
                                    "Create draft and split"
                                } else {
                                    "Create daily draft"
                                },
                                MakeDay(key),
                                true,
                                cx,
                            ))
                            .child(button("Cancel Esc", Cancel, false, cx)),
                    ),
            );
        }
        let input = |f: &Field| {
            div()
                .flex()
                .items_center()
                .min_h_0()
                .w_full()
                .pr_1()
                .child(
                    gpui_kit::base::FocusableExt::focus_ring(RichEditor::new(&f.view), false)
                        .flex_1()
                        .min_w_0()
                        .h_full(),
                )
                .child(sidebar::tool("Apply", "tasks", Apply, cx))
        };
        if let Some(key) = self.daily.picker
            && let Some(f) = &self.field
        {
            let panel = div().id("date-picker");
            #[cfg(test)]
            let panel = panel.debug_selector(|| "date-picker".into());
            let picker = panel
                .w_full()
                .max_w(px(520.))
                .max_h_full()
                .occlude()
                .overflow_y_scroll()
                .bg(rgb(0xffffff))
                .shadow_lg()
                .rounded_md()
                .border_1()
                .border_color(rgb(0xd5dce2))
                .p_2()
                .child(input(f).h(px(42.)))
                .child(self.month_grid(key, cx));
            return root.child(dismiss()).child(
                div()
                    .absolute()
                    .inset_0()
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(picker),
            );
        }
        if let Some(f) = self
            .field
            .as_ref()
            .filter(|f| f.inline_prompt() || self.daily.form.is_some())
        {
            let label = if let Some(detail) = &f.detail {
                detail.label()
            } else if f.date.is_some() {
                "Date · YYYY-MM-DD · Clear to unschedule"
            } else {
                match self.daily.form {
                    Some(Formula) => "LaTeX source",
                    Some(Image) => "Image description",
                    Some(Link) => "Label | https://…",
                    _ => "Source · Category | Label | Location",
                }
            };
            let pos = self.placement(w, cx, 2, paired);
            let panel = div().id("inline-prompt");
            #[cfg(test)]
            let panel = panel.debug_selector(|| "inline-prompt".into());
            let prompt = panel
                .absolute()
                .left(px(pos.left))
                .top(px(pos.top))
                .w(px(pos.width))
                .h(px(pos.height))
                .flex()
                .flex_col()
                .occlude()
                .bg(rgb(0xffffff))
                .border_1()
                .border_color(rgb(0xd5dce2))
                .shadow_lg()
                .rounded_md()
                .overflow_hidden()
                .child(
                    div()
                        .px_2()
                        .pt_1()
                        .text_xs()
                        .text_color(rgb(0x536879))
                        .child(label),
                )
                .child(input(f).flex_1());
            return root.child(dismiss()).child(prompt);
        }
        if let Some(field) = self.field.as_ref()
            && let Some(search) = &field.search
        {
            let total = search.hits.len();
            let height = f32::from(w.viewport_size().height);
            let width = f32::from(w.viewport_size().width);
            let rail = if self.sidebar_visible(width) {
                appearance::RAIL
            } else {
                0.
            };
            let pane = if paired {
                (width - rail - 8.) / 2.
            } else {
                width - rail
            };
            let offset = if paired && (self.repository.is_some() || self.column() == 0) {
                pane + 8.
            } else {
                0.
            };
            let panel = div().id("search-popover");
            #[cfg(test)]
            let panel = panel.debug_selector(|| "search-popover".into());
            let mut panel = panel
                .absolute()
                .right(px(offset + 12.))
                .top(px(appearance::TOP))
                .w(px((pane - 24.).clamp(1., 540.)))
                .flex()
                .flex_col()
                .occlude()
                .bg(rgb(0xffffff))
                .rounded_md()
                .shadow_lg()
                .border_1()
                .border_color(rgb(0xd5dce2))
                .p_2()
                .text_sm()
                .text_color(rgb(0x33495a))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .border_b_1()
                        .border_color(rgb(0xe1e8ed))
                        .child(
                            gpui_kit::base::FocusableExt::focus_ring(
                                RichEditor::new(&field.view),
                                false,
                            )
                            .min_w_0()
                            .flex_1()
                            .h(px(38.)),
                        )
                        .child(button("Esc", Cancel, false, cx)),
                );
            let summary = if search.composing {
                "Composing…".into()
            } else if search.query.trim().is_empty() {
                "Find a page or block".into()
            } else if total == 0 {
                "No matches".into()
            } else {
                format!("{} of {}   ↑↓ Select   ↵ Open", search.index + 1, total)
            };
            let mut header = div()
                .flex()
                .items_center()
                .py_1()
                .gap_1()
                .text_xs()
                .text_color(rgb(0x657a88))
                .child(div().min_w_0().flex_1().truncate().child(summary));
            if total > 8 {
                header = header
                    .child(button("Previous", SearchPage(false), false, cx))
                    .child(button("Next", SearchPage(true), false, cx));
            }
            panel = panel.child(header);
            if search.can_create(self) {
                let op = CreateFound(field.view.entity_id(), search.generation);
                let row = div().id("create-result").keyboard("Create page");
                #[cfg(test)]
                let row = row.debug_selector(|| "create-result".into());
                panel = panel.child(
                    row.flex()
                        .items_center()
                        .gap_2()
                        .rounded_md()
                        .cursor_pointer()
                        .px_2()
                        .py_1()
                        .text_color(rgb(0x1976aa))
                        .hover(|s| s.bg(rgb(0xeaf2f8)))
                        .on_click(cx.listener(move |h, _, w, c| h.act(op, w, c)))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .truncate()
                                .child(format!("+ Create page “{}”", search.query.trim())),
                        )
                        .child(div().text_xs().child("⌘↵")),
                );
            }
            let mut results = div()
                .id("search-results")
                .track_scroll(&search.scroll)
                .max_h(px((height - appearance::TOP - 166.).clamp(40., 460.)))
                .flex()
                .flex_col()
                .min_h_0()
                .overflow_y_scroll();
            let mut group = None;
            let changed = search.last.replace(Some(search.index)) != Some(search.index);
            let mut row = 0;
            for (i, hit) in search
                .hits
                .iter()
                .enumerate()
                .skip(search.index / 8 * 8)
                .take(8)
            {
                let block = hit.target.block.is_some();
                if group != Some(block) {
                    group = Some(block);
                    results = results.child(
                        div()
                            .flex_none()
                            .text_xs()
                            .text_color(rgb(0x738795))
                            .px_2()
                            .py_1()
                            .child(if block { "BLOCKS" } else { "PAGES" }),
                    );
                    row += 1;
                }
                if changed && i == search.index {
                    search.scroll.scroll_to_item(row);
                }
                results = results.child(location_row(
                    i,
                    hit,
                    &search.snippet(hit),
                    true,
                    Found(hit.target),
                    i == search.index,
                    cx,
                ));
                row += 1;
            }
            return root
                .child(div().absolute().inset_0().occlude().on_mouse_down(
                    gpui_kit::MouseButton::Left,
                    cx.listener(|h, _, w, c| {
                        w.prevent_default();
                        c.stop_propagation();
                        h.act(Cancel, w, c)
                    }),
                ))
                .child(panel.child(results));
        }
        if let Some(f) = &self.field
            && let Some(commands) = &f.palette
        {
            let entries = commands.entries();
            let n = entries.len();
            let pos = self.placement(w, cx, n, paired);
            if commands.last.replace(Some(commands.index)) != Some(commands.index) {
                commands.scroll.scroll_to_item(commands.index);
            }
            let list = div().id("commands");
            #[cfg(test)]
            let list = list.debug_selector(|| "palette".into());
            let mut list = list
                .absolute()
                .left(px(pos.left))
                .top(px(pos.top))
                .w(px(pos.width))
                .h(px(pos.height))
                .overflow_y_scroll()
                .track_scroll(&commands.scroll)
                .bg(rgb(0xffffff))
                .border_1()
                .border_color(rgb(0xd6dadd))
                .shadow_lg()
                .occlude()
                .p(px(4.))
                .text_size(px(14.))
                .text_color(rgb(0x444444));
            if commands.composing || n == 0 {
                list = list.child(div().px_2().py_1().child(if commands.composing {
                    "Composing"
                } else {
                    "No matching commands"
                }));
            } else {
                for (i, (label, _, action)) in entries.into_iter().enumerate() {
                    let (name, shortcut, icon) = commands::command_row(label, action);
                    let execute = Execute(i, f.view.entity_id(), commands.generation);
                    let row = div().id(("cmd", i)).keyboard(name.to_owned());
                    #[cfg(test)]
                    let row = row.debug_selector(move || format!("slash-row-{i}"));
                    list = list.child(
                        row.flex()
                            .flex_none()
                            .items_center()
                            .h(px(commands::ROW))
                            .px(px(6.))
                            .gap_2()
                            .rounded_sm()
                            .cursor_pointer()
                            .when(i == commands.index, |s| s.bg(rgb(0xd5dade)))
                            .when(i != commands.index, |s| s.hover(|s| s.bg(rgb(0xe8edf0))))
                            .child(div().flex_1().min_w_0().truncate().child(name.to_owned()))
                            .when(
                                !shortcut.is_empty()
                                    && pos.width
                                        >= 56.
                                            + name.chars().count() as f32 * 8.
                                            + shortcut.chars().count() as f32 * 7.,
                                |row| {
                                    row.child(
                                        div()
                                            .flex_none()
                                            .text_color(rgb(0x91a0ad))
                                            .text_size(px(12.))
                                            .child(shortcut),
                                    )
                                },
                            )
                            .child(
                                div()
                                    .w(px(16.))
                                    .flex()
                                    .justify_center()
                                    .text_color(rgb(0x8293a2))
                                    .child(icon),
                            )
                            .on_mouse_down(gpui_kit::MouseButton::Left, |_, w, _| {
                                w.prevent_default()
                            })
                            .on_click(cx.listener(move |h, _, w, c| h.act(execute, w, c))),
                    );
                }
            }
            let query = div()
                .absolute()
                .left(px(pos.input_x))
                .top(px(pos.input_y))
                .w(px(pos.input_width))
                .h(px(24.))
                .flex()
                .items_center()
                .occlude()
                .bg(rgb(0xffffff))
                .text_size(px(14.))
                .child("/")
                .child(
                    gpui_kit::base::FocusableExt::focus_ring(RichEditor::new(&f.view), false)
                        .flex_1()
                        .min_w_0()
                        .h_full(),
                );
            root = root
                .child(div().absolute().inset_0().occlude().on_mouse_down(
                    gpui_kit::MouseButton::Left,
                    cx.listener(|h, _, w, c| {
                        w.prevent_default();
                        c.stop_propagation();
                        h.act(Cancel, w, c)
                    }),
                ))
                .child(query)
                .child(list);
        }
        root
    }
}

fn task_records(
    h: &Desktop,
    task: Id,
    doc: Id,
    dirty: bool,
    top: f32,
    cx: &Context<Desktop>,
) -> impl IntoElement {
    use libraline_core::{collaboration::Submission, review::Action};
    let panel = div()
        .id("task-records")
        .absolute()
        .top(px(top))
        .left(px(44.))
        .right(px(15.))
        .max_h(px(365.))
        .overflow_y_scroll()
        .shadow_lg()
        .rounded_md()
        .bg(rgb(0xf5f9fb))
        .occlude()
        .p_2()
        .text_sm();
    #[cfg(test)]
    let panel = panel.debug_selector(|| "records".into());
    let mut panel = panel;
    let cards = h.board.cards(doc, task);
    panel = panel.child(
        bar()
            .id("review-head")
            .overflow_x_scroll()
            .child(button("Hide collaboration", Op::HideBoard, false, cx))
            .child(format!(
                "Task {task} · {} records{}",
                cards.len(),
                if dirty { " · Draft not reviewed" } else { "" }
            )),
    );
    let history = h.board.current.as_ref().unwrap();
    let access = &history.access;
    if access.managed(task) {
        use libraline_core::workflow::{Change::*, State::*};
        let state = access.state(task, &history.versions[&doc]);
        let (label, actions): (_, &[_]) = match state {
            Paused => ("Paused", &[(Resume, "Restart")]),
            Failed => ("Failed", &[(Resume, "Restart")]),
            Done => ("Complete", &[(Reopen, "Reopen")]),
            s => (
                match s {
                    Pending => "Pending",
                    Running => "In progress",
                    Question => "Awaiting decision",
                    _ => "Awaiting confirmation",
                },
                &[(Pause, "Pause"), (Fail, "Fail"), (Complete, "Complete")],
            ),
        };
        let mut controls = bar().id("workflow").overflow_x_scroll().child(label);
        if !dirty {
            for &(change, title) in actions {
                controls = controls.child(button(title, Op::Transition(change), false, cx));
            }
            for g in access
                .grants
                .values()
                .filter(|g| g.task == task && !access.ended.contains(&g.id))
            {
                controls = controls.child(button(
                    format!("End delegation {}", g.id),
                    Op::Delegate(delegation::Choice::End(g.id)),
                    false,
                    cx,
                ));
            }
        }
        panel = panel.child(controls);
        for t in access.transitions.get(&task).into_iter().flatten() {
            let action = match t.change {
                Pause => "Pause",
                Fail => "Fail",
                Resume => "Restart",
                Complete => "Complete",
                Reopen => "Reopen",
            };
            panel = panel.child(
                div()
                    .text_xs()
                    .child(format!("You · {action}  {}", t.reason)),
            );
        }
    }
    for card in cards {
        let child = &card.child;
        let id = child.id;
        let mut row = div()
            .border_t_1()
            .border_color(rgb(0xdce8ee))
            .px_3()
            .py_2()
            .child(div().text_xs().text_color(rgb(0x536a79)).child(format!(
                    "Agent {} · {} UTC · {}{}",
                    child.actor,
                    chrono::DateTime::from_timestamp(child.at as i64, 0)
                        .unwrap_or_default()
                        .format("%Y-%m-%d %H:%M:%S"),
                    child.submission.op(),
                    if card.stale {
                        " · Evidence changed. Delegate again."
                    } else {
                        ""
                    }
                )));
        row = row.child(
            div()
                .text_xs()
                .child(format!("Record {id} · Delegation {}", child.grant)),
        );
        if let Some(old) = access.supersedes.get(&id) {
            row = row.child(div().child(format!("Revised from {old}")))
        }
        for clip in &card.basis {
            row = row.child(div().text_color(rgb(0x637381)).child(format!(
                "Based on {} r{}  {}",
                clip.block, clip.revision, clip.text
            )));
        }
        match &child.submission {
            Submission::Propose(p) => {
                row = row
                    .child(div().child(format!("Suggestion  {}", p.suggestion)))
                    .child(div().child(format!("Next  {}", p.next_step)));
            }
            Submission::Append(a) => {
                use libraline_core::collaboration::Report::*;
                let label = match a.kind {
                    Rationale => "Reason",
                    Progress => "Progress",
                    Question => "Question",
                    Result => "Result",
                };
                row = row.child(div().child(format!("{label}　{}", a.text)))
            }
        }
        for (index, r) in card.reviews.iter().enumerate() {
            let label = match r.action {
                Action::Reply => "Your reply",
                Action::Resolve => "Handled by you",
                Action::Changes => "Changes requested by you",
                Action::Accept => "Decision confirmed",
                Action::Replace => "Decision superseded",
                Action::Reject => "Rejected",
                Action::Withdraw => "Withdrawn",
            };
            row = row.child(div().pl_3().text_color(rgb(0x166756)).child(format!(
                "{label} · v{}　{}{}",
                index + 1,
                r.text,
                if let Some(reply) = r.reply {
                    if access.delivered.contains(&reply) {
                        " · Authorized"
                    } else {
                        " · Private"
                    }
                } else {
                    ""
                }
            )));
        }
        for share in access.shares.values().filter(|s| s.proposal == id) {
            let active = access
                .active_share(share.id, &history.versions[&doc])
                .is_some();
            let mut line = div().text_sm().child(format!(
                "Summary v{} → {}  {}",
                share.version, share.target, share.summary
            ));
            if !active {
                line = line.child(" · Expired")
            } else {
                if !h
                    .disk
                    .store
                    .as_ref()
                    .is_some_and(|o| o.share_enabled(share.id))
                {
                    line = line.child(" · Frozen, approval required")
                }
                line = line.child(button(
                    format!("Revoke sharing {}", share.id),
                    Op::Unshare(share.id),
                    false,
                    cx,
                ));
            }
            row = row.child(line);
        }
        if !dirty && !access.stopped(task) {
            if card.decision().is_some() && !card.stale {
                let mut recipients = bar().id(format!("target-{id}")).overflow_x_scroll();
                for b in &history.snapshot.docs[&doc].blocks {
                    if b.id != task && b.content.kind == (Kind::Task { done: false }) {
                        let name = b.content.body.plain().chars().take(16).collect::<String>();
                        recipients = recipients.child(button(
                            format!("Share with {name} · {}", b.id),
                            Op::Share(
                                id,
                                card.reviews.len(),
                                b.id,
                                history.versions[&doc].block(b.id).unwrap(),
                            ),
                            false,
                            cx,
                        ));
                    }
                }
                row = row.child(recipients);
            }
            let mut controls = bar().id(format!("review-{id}")).overflow_x_scroll();
            for (action, label) in [
                (Action::Reply, "Reply"),
                (Action::Changes, "Request changes"),
                (Action::Resolve, "Mark resolved"),
                (Action::Accept, "Accept"),
                (Action::Reject, "Reject"),
                (Action::Replace, "Supersede"),
                (Action::Withdraw, "Withdraw"),
            ] {
                if card.allowed(action) {
                    controls = controls.child(button(
                        label,
                        Op::Review(id, card.reviews.len(), action),
                        action == Action::Accept,
                        cx,
                    ));
                }
            }
            row = row.child(controls)
        }
        panel = panel.child(row);
    }
    panel
}

fn note_memory(
    h: &libraline_store::journal::History,
    doc: Id,
    dirty: bool,
    generation: Id,
    enabled: bool,
    cx: &Context<Desktop>,
) -> impl IntoElement {
    use libraline_core::collaboration::Submission;
    let v = &h.versions[&doc];
    let a = &h.access;
    let column = |name: &'static str| {
        div()
            .flex_1()
            .min_w_0()
            .id(name)
            .h(px(188.))
            .overflow_y_scroll()
            .px_3()
            .child(div().text_color(rgb(0x176a5e)).child(name))
    };
    let mut originals = column("Source · Saved");
    let mut candidates = column("Local suggestion · Private");
    let mut decisions = column("Your confirmed decisions");
    let rows = a.candidates(doc, v);
    if rows.is_empty() {
        candidates = candidates.child(div().child("No suggestions available"))
    }
    for c in rows {
        let key = c.identity;
        let id = key.source;
        let author = if c.agent.is_some() { "Agent" } else { "You" };
        let source = match a.children.get(&id).map(|child| &child.submission) {
            Some(Submission::Append(r)) => Some(r.text.clone()),
            _ => h.snapshot.docs[&doc]
                .block(id)
                .ok()
                .and_then(libraline_core::access::excerpt),
        };
        originals = originals.child(div().py_1().child(format!(
            "{author} · {id} r{}　{}",
            key.revision,
            source.unwrap_or_default()
        )));
        let mode = if a.candidates.frozen.contains(&id) {
            "Review only · Reuse frozen"
        } else {
            "Unconfirmed"
        };
        candidates = candidates.child(
            div()
                .py_1()
                .child(format!(
                    "{author} · {mode} · {id} r{}　{}",
                    key.revision, c.text
                ))
                .child(panel_button(
                    format!("Withdraw suggestion {id}"),
                    Op::Suppress(key),
                    false,
                    enabled,
                    cx,
                )),
        );
    }
    let mut latest = a
        .decisions
        .values()
        .filter_map(|chain| chain.last())
        .filter(|d| d.document == doc && !d.withdrawn)
        .collect::<Vec<_>>();
    latest.sort_by_key(|d| std::cmp::Reverse(d.version));
    for d in latest {
        let state = if a.current_decision(d.id, generation, v).is_some() {
            "Confirmed"
        } else {
            "Needs review"
        };
        decisions = decisions.child(div().py_1().child(format!(
            "{state} · {} v{}　{}　{}",
            d.id, d.version, d.scope, d.summary
        )));
    }
    div()
        .flex_none()
        .bg(rgb(0xf2f7f7))
        .text_sm()
        .child(
            bar()
                .child(panel_button("Search and confirm ⌘F", Op::Browse, true, enabled, cx))
                .child(panel_button("Hide memory", Op::CloseMemory, false, enabled, cx))
                .child(if dirty {
                    "Saved versions only · Draft not reviewed"
                } else {
                    "Current page · Withdrawal hides duplicate excerpts in this graph and keeps the original text"
                }),
        )
        .child(
            div()
                .flex()
                .child(originals)
                .child(candidates)
                .child(decisions),
        )
}

impl collaboration::Browser {
    fn panel(&self, experimental: bool, cx: &Context<Desktop>) -> impl IntoElement {
        use libraline_core::memory::MemoryKind::*;
        let section = match self.filter {
            None => "All",
            Some(Current) => "Current decision",
            Some(History) => "History",
            Some(Original) => "Original record",
            Some(Candidate) => "Suggestion",
        };
        let mut panel = div()
            .flex()
            .flex_col()
            .p_3()
            .gap_2()
            .text_sm()
            .bg(rgb(0xf2f7f7));
        if self.action.is_none() {
            panel = panel.child(
                bar()
                    .id("memory-actions")
                    .overflow_x_scroll()
                    .child(button(format!("{section} ⇥"), Op::MemoryKind, false, cx))
                    .child(button("Previous ↑", Op::MemoryNext(false), false, cx))
                    .child(format!(
                        "{} / {}",
                        (self.selected + 1).min(self.rows.len()),
                        self.rows.len()
                    ))
                    .child(button("Next ↓", Op::MemoryNext(true), false, cx))
                    .child(button("Locate ⌘L", Op::MemoryJump, false, cx))
                    .child(button(
                        "Confirm or supersede ⌘↵",
                        Op::MemoryEdit(false),
                        true,
                        cx,
                    ))
                    .child(button(
                        "Hide or withdraw ⌘⌫",
                        Op::MemoryEdit(true),
                        false,
                        cx,
                    )),
            );
        }
        if experimental
            && let Some(row) = self.rows.get(self.selected).filter(|r| r.kind == Current)
        {
            if self.action.is_none() {
                panel = panel.child(
                    bar()
                        .child(button("Cross-page excerpt ⌘G", Op::CrossPick, false, cx))
                        .child("Share your excerpt only with the selected task"),
                );
            } else if let Some((_, _, target)) = self.targets.get(self.target) {
                if let Some(preview) = &self.preview {
                    let x = preview.record();
                    return panel.child(div().id("cross-preview").max_h(px(365.)).overflow_y_scroll()
                        .child(format!("Source {} · Decision {} v{} · {}\nTarget {target}\nLocal expiry {} · {}\nSelect again to deliver. Exported copies cannot be recalled.",x.source,x.decision,x.version,row.scope,delegation::cutoff(x.expires),x.previous.map(|id|format!("Supersede {id} and disable previous connections")).unwrap_or_else(||"This session only".into())))
                        .child(div().p_3().bg(rgb(0xffffff)).child(x.summary.clone())));
                }
                panel = panel
                    .child(
                        bar()
                            .child(button(
                                "Previous target ↑",
                                Op::MemoryNext(false),
                                false,
                                cx,
                            ))
                            .child(format!("{} / {}", self.target + 1, self.targets.len()))
                            .child(button("Next target ↓", Op::MemoryNext(true), false, cx)),
                    )
                    .child(
                        div()
                            .id("target-detail")
                            .max_h(px(105.))
                            .overflow_y_scroll()
                            .child(target.clone()),
                    );
            }
        }
        if self.rows.iter().filter(|r| r.kind == Current).count() > 1 {
            panel = panel.child("Multiple active decisions. Check scope and conflicts for each.");
        }
        panel.child(
            div()
                .id("memory-detail")
                .max_h(px(310.))
                .overflow_y_scroll()
                .child(self.detail.clone()),
        )
    }
}

fn cross_label(expiry: Option<u64>) -> String {
    expiry
        .map(|t| format!(" · Cross-page excerpt · {}", delegation::cutoff(t)))
        .unwrap_or_default()
}

impl Desktop {
    pub(super) fn toggle_nav(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.daily.confirm.is_some() {
            return;
        }
        if self.nav.take().is_some() {
            self.focus(w, cx);
        } else if self.field.is_none()
            && self.repository.is_none()
            && self.delegation.is_none()
            && self.disk.confirm.is_none()
            && !self.disk.choosing
            && !self.disk.publishing
            && !self.daily.composing
            && !self.tabs.iter().flatten().any(|p| p.marked)
        {
            self.menu = None;
            let row = if self.calendar.visible {
                0
            } else if self.daily.current.is_some() {
                1
            } else {
                self.tab + 1 + usize::from(self.diary_available())
            };
            self.nav = Some(row);
            self.nav_scroll.scroll_to_item(row);
            w.focus(&self.nav_focus, cx);
        } else {
            self.status = "Finish typing or close the current panel first".into();
        }
        cx.notify();
    }
    fn choose_nav(&mut self, row: usize, w: &mut Window, cx: &mut Context<Self>) {
        let extra = usize::from(self.diary_available());
        if self.nav.is_none() || row > self.tabs.len() + extra {
            return;
        }
        self.toggle_nav(w, cx);
        if row == 0 {
            if !self.calendar.visible {
                self.act(Op::Daily, w, cx)
            }
        } else {
            if row == extra {
                self.act(Op::Diary, w, cx);
                return;
            }
            let row = row - extra;
            if self.calendar.visible || self.daily.current.is_some() {
                self.act(Op::Resume, w, cx);
            }
            if row - 1 != self.tab {
                self.act(Op::Show(row - 1), w, cx);
            }
        }
    }
    fn shell(
        &self,
        body: gpui_kit::Div,
        dock: bool,
        w: &Window,
        cx: &Context<Self>,
    ) -> gpui_kit::Div {
        // A focused action can be inside a scrolled strip. Echo its name in
        // the viewport without changing text layout or scroll position.
        let body = body.when_some(focused_control(w, cx), |body, label| {
            body.child(
                div()
                    .absolute()
                    .left(px(20.))
                    .right(px(20.))
                    .top(px(appearance::TOP))
                    .px_3()
                    .py_1()
                    .rounded_md()
                    .bg(rgb(0x182026))
                    .text_color(rgb(0xffffff))
                    .text_sm()
                    .truncate()
                    .child(format!(
                        "{}   ·   {}",
                        label, "Tab Next    ↵ Activate    Esc Back"
                    )),
            )
        });
        if let Some(p) = &self.preview {
            return self.preview_panel(p, cx);
        }
        if let Some(q) = &self.query {
            return self.query_panel(q, cx);
        }
        if let Some(filter) = &self.page_filter {
            return self.filter_panel(
                div()
                    .size_full()
                    .relative()
                    .capture_key_down(cx.listener(Self::key)),
                filter,
                cx,
            );
        }
        let body = self.bullet_popup(body, w, cx);
        let Some(cursor) = self.nav else {
            let body = self.sidebar(body, w, cx);
            let body = self.more_popup(body, w, cx);
            let body = self.workspace_popup(body, w, cx);
            return self
                .settings_popup(body, w, cx)
                .when(self.chat.showing(), |s| {
                    s.child(div().absolute().inset_0().block_mouse_except_scroll())
                });
        };
        let mut list = div()
            .id("notes")
            .overflow_y_scroll()
            .track_scroll(&self.nav_scroll)
            .flex_1()
            .min_h_0();
        let extra = usize::from(self.diary_available());
        for row in 0..=self.tabs.len() + extra {
            let (id, label, current) = if row == 0 {
                (None, "Today".to_string(), self.calendar.visible)
            } else {
                if row == extra {
                    (
                        None,
                        "Daily Notes".to_string(),
                        self.daily.current.is_some(),
                    )
                } else {
                    let row = row - extra;
                    let id = self.tabs[row - 1][0].id;
                    let s = self.workspace.session(id).unwrap();
                    (
                        Some(id),
                        format!(
                            "{}  {}{}",
                            row,
                            if s.dirty() && !(self.diary_available() && self.pristine()) {
                                "• "
                            } else {
                                ""
                            },
                            s.doc().title
                        ),
                        !self.calendar.visible
                            && self.daily.current.is_none()
                            && row - 1 == self.tab,
                    )
                }
            };
            list = list.child(
                div()
                    .id(("note-nav", row))
                    .h(px(34.))
                    .px_3()
                    .flex()
                    .items_center()
                    .cursor_pointer()
                    .text_size(px(16.))
                    .line_height(px(24.))
                    .font_weight(gpui_kit::FontWeight::MEDIUM)
                    .when(row == cursor, |s| {
                        s.bg(rgb(0x394b59)).border_l_2().border_color(rgb(0x91cdff))
                    })
                    .hover(|s| s.bg(rgb(0x304351)))
                    .on_click(cx.listener(move |h, _, w, cx| {
                        if extra == usize::from(h.diary_available())
                            && (row <= extra || h.tabs.get(row - 1 - extra).map(|t| t[0].id) == id)
                        {
                            h.choose_nav(row, w, cx);
                        }
                    }))
                    .child(if current { "›" } else { " " })
                    .child(div().ml_2().truncate().child(label)),
            );
        }
        let rail = div()
            .w(px(appearance::RAIL))
            .max_w_full()
            .h_full()
            .bg(rgb(0x182026))
            .text_color(rgb(0xd5e3ed))
            .flex()
            .flex_col()
            .occlude()
            .track_focus(&self.nav_focus)
            .capture_key_down(cx.listener(Self::key))
            .child(
                div()
                    .id("close-nav")
                    .h(px(45.))
                    .flex_none()
                    .px_3()
                    .flex()
                    .items_center()
                    .cursor_pointer()
                    .on_click(cx.listener(|h, _, w, cx| h.toggle_nav(w, cx)))
                    .child("‹  Local pages   ⇧⌘B"),
            )
            .when(self.has_active_excerpts(), |s| {
                s.child(button(
                    "Lock all collaboration ⌃⌘L",
                    Op::CrossLock,
                    false,
                    cx,
                ))
            })
            .child(list);
        div()
            .size_full()
            .relative()
            .child(
                div()
                    .absolute()
                    .inset_0()
                    .when(dock, |s| s.left(px(appearance::RAIL)))
                    .child(body),
            )
            .child(div().absolute().inset_0().occlude().on_mouse_down(
                gpui_kit::MouseButton::Left,
                cx.listener(|h, _, w, cx| h.toggle_nav(w, cx)),
            ))
            .child(
                div()
                    .absolute()
                    .top_0()
                    .left_0()
                    .h_full()
                    .w(px(appearance::RAIL))
                    .max_w_full()
                    .child(rail),
            )
    }
}

// Decoration only: no second text or input layer. Query the current frame
// at paint time so scroll and composition use the editor's actual geometry.
pub(super) fn outline(pane: &Pane, state: &libraline_core::View) -> impl IntoElement {
    use gpui_kit::{ContentMask, canvas, fill, point};
    use gpui_rich::gpui::view::{BlockBounds, ViewState};
    let view = pane.view.clone();
    let host = pane.host.clone();
    let pairs = pane.map.anchors.clone();
    let press = pane.map.link_press.clone();
    let rev = pane.map.revision;
    let folded = state
        .folded
        .iter()
        .filter_map(|id| pane.map.target(*id))
        .collect::<std::collections::HashSet<_>>();
    canvas(
        |bounds, w, _| w.insert_hitbox(bounds, gpui_kit::HitboxBehavior::Normal),
        move |bounds, hitbox, w, cx| {
            use gpui_kit::MouseButton;
            let v = view.read(cx);
            let z = v.query(ViewState).zoom;
            let mask = bounds.intersect(&w.content_mask().bounds);
            let entity = view.entity_id();
            let hits = pairs.take();
            let pick = std::rc::Rc::new({
                let view = view.clone();
                move |pos, c: &App| {
                    if !mask.contains(&pos) {
                        return None;
                    }
                    inline_link::hit(view.read(c), &hits, pos)
                }
            });
            let hovered = pick(w.mouse_position(), cx).is_some();
            if hovered {
                w.set_cursor_style(gpui_kit::CursorStyle::PointingHand, &hitbox);
            }
            w.on_mouse_event({
                let pick = pick.clone();
                let press = press.clone();
                move |e: &gpui_kit::MouseMoveEvent, phase, w, c| {
                    if !phase.capture() {
                        return;
                    }
                    let mut pending = press.borrow_mut();
                    if pending.as_ref().is_some_and(|p| p.moved(e.position)) {
                        pending.take();
                    }
                    if hovered != pick(e.position, c).is_some() {
                        w.refresh();
                    }
                }
            });
            // Allow the editor to select text. Only follow a click released
            // on the original link, even if layout changed during the press.
            w.on_mouse_event({
                let pick = pick.clone();
                let host = host.clone();
                let press = press.clone();
                let hitbox = hitbox.clone();
                move |e: &gpui_kit::MouseUpEvent, phase, w, c| {
                    if phase.capture()
                        && e.button == MouseButton::Left
                        && let Some(start) = press.borrow_mut().take()
                        && start.revision == rev
                        && !start.moved(e.position)
                        && hitbox.is_hovered_at(e.position, w)
                        && pick(e.position, c).as_ref() == Some(&start.link)
                    {
                        let _ = host
                            .update(c, |h, c| h.click_link(entity, rev, start.link, false, w, c));
                    }
                }
            });
            w.on_mouse_event(move |e: &gpui_kit::MouseDownEvent, phase, w, c| {
                if !phase.capture() {
                    return;
                }
                press.borrow_mut().take();
                if !mask.contains(&e.position) {
                    return;
                }
                if e.button == MouseButton::Left
                    && let Some(link) = pick(e.position, c)
                {
                    if e.modifiers.shift && matches!(link, inline_link::Destination::Reference(_)) {
                        let _ = host.update(c, |h, c| {
                            if h.click_link(entity, rev, link, true, w, c) {
                                w.prevent_default();
                                c.stop_propagation();
                            }
                        });
                    } else if hitbox.is_hovered_at(e.position, w) {
                        *press.borrow_mut() = Some(inline_link::Press {
                            position: e.position,
                            revision: rev,
                            link,
                        });
                    }
                } else if e.button == MouseButton::Right {
                    let _ = host.update(c, |h, c| {
                        if h.bullet_mouse(entity, rev, e.position, w, c) {
                            w.prevent_default();
                            c.stop_propagation();
                        }
                    });
                }
            });
            w.with_content_mask(Some(ContentMask { bounds }), |w| {
                for block in v.document().blocks() {
                    let Some(rect) = v.query(BlockBounds(block.id())) else {
                        continue;
                    };
                    let Some(item) = block.kind().list_item_data() else {
                        continue;
                    };
                    let depth = usize::from(item.indent_level);
                    let center = block_menu::center(block, rect, z);
                    let (x, y) = (center.x, center.y);
                    // Draw every distinct ancestor rail through the full row gap.
                    for ancestor in 0..depth.min(7) {
                        let parent =
                            rect.origin.x + px((appearance::indent(ancestor) * 4. / 3. - 13.) * z);
                        let clearance = if item.checked.is_some() {
                            12.
                        } else if folded.contains(&block.id()) {
                            7.
                        } else {
                            3.
                        };
                        if x - parent > px(clearance * z) {
                            let before = block.style().space_before_pt.unwrap_or(0.) * 4. / 3. * z;
                            let after = block.style().space_after_pt.unwrap_or(0.) * 4. / 3. * z;
                            w.paint_quad(fill(
                                Bounds::new(
                                    point(parent, rect.origin.y - px(before)),
                                    size(px(1.), rect.size.height + px(before + after)),
                                ),
                                rgb(0xbeccd6),
                            ));
                        }
                    }
                    let circle = |w: &mut Window, diam: f32, color| {
                        let r = px(diam * z / 2.);
                        w.paint_quad(
                            fill(
                                Bounds::new(point(x - r, y - r), size(r + r, r + r)),
                                rgb(color),
                            )
                            .corner_radii(r),
                        );
                    };
                    if folded.contains(&block.id()) {
                        if item.checked.is_some() {
                            w.paint_quad(fill(
                                Bounds::new(
                                    point(x - px(10. * z), y + px(10. * z)),
                                    size(px(16. * z), px(2.)),
                                ),
                                rgb(0x394b59),
                            ));
                        } else {
                            circle(w, 13., 0xd6e1eb);
                        }
                    }
                    if item.checked.is_none() {
                        circle(w, 5., 0x394b59);
                    }
                }
            });
        },
    )
    .absolute()
    .inset_0()
}

fn location_row(
    index: usize,
    hit: &libraline_core::graph::Hit,
    preview: &str,
    allowed: bool,
    op: Op,
    selected: bool,
    cx: &Context<Desktop>,
) -> impl IntoElement {
    let line = |s: &str| s.replace(['\n', '\r'], " ");
    let number = index + 1;
    let kind = if hit.target.block.is_some() {
        "Block"
    } else {
        "Page"
    };
    let title = if hit.target.block.is_some() {
        line(preview)
    } else {
        line(&hit.title)
    };
    let id = hit.target.block.unwrap_or(hit.target.document);
    let path = std::iter::once(&hit.title)
        .chain(hit.path.iter())
        .map(|s| line(s))
        .collect::<Vec<_>>()
        .join(" › ");
    let row = div().id(("location", index));
    #[cfg(test)]
    let row = row.debug_selector(move || {
        if matches!(op, Op::Found(_)) {
            format!("search-hit-{number}")
        } else {
            format!("reference-hit-{number}")
        }
    });
    row.flex_none()
        .cursor_pointer()
        .py_1()
        .px_3()
        .text_sm()
        .rounded_md()
        .when(selected, |s| {
            s.bg(rgb(0xe4f0fa)).border_l_2().border_color(rgb(0x246995))
        })
        .hover(|s| s.bg(rgb(0xeaf2f8)))
        .on_click(cx.listener(move |h, _, w, cx| h.act(op, w, cx)))
        .child(
            div()
                .flex()
                .items_center()
                .gap_2()
                .child(
                    div()
                        .flex_none()
                        .text_color(rgb(0x245b85))
                        .child(format!("{number}  {kind}")),
                )
                .when(!allowed, |s| {
                    s.child(
                        div()
                            .flex_none()
                            .text_color(rgb(0x90451d))
                            .child("Save the source first"),
                    )
                })
                .child(div().truncate().child(title)),
        )
        .child(
            div()
                .flex()
                .gap_2()
                .text_xs()
                .text_color(rgb(0x526575))
                .child(div().truncate().flex_1().child(path))
                .child(div().flex_none().child(id.to_string())),
        )
}

impl Desktop {
    pub(super) fn nav_docked(&self, window_width: f32) -> bool {
        self.nav.is_some()
            && appearance::docked(window_width)
            && (self.calendar.visible
                || (!self.paired() && self.repository.is_none())
                || appearance::fits_pair(window_width - appearance::RAIL))
    }
}
