pub(super) mod overview;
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
                    .child(format!(
                        "{dirty} {}",
                        tr(cx, "unsaved documents", "份未保存")
                    ))
                    .child(button("放弃全部并继续", DiscardAll, false, cx))
                    .child(button("取消 Esc", CancelExit, false, cx)),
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
                .child("⌃⌘L · 组字时用快捷键");
            if let Some(h) = &self.board.current {
                for g in h
                    .access
                    .grants
                    .values()
                    .filter(|g| !h.access.ended.contains(&g.id))
                {
                    let state = if h.access.frozen.contains(&g.id) {
                        "冻结 · 请重试"
                    } else {
                        "任务许可"
                    };
                    strip = strip.child(format!(
                        "{state} · {} · 截止 {}",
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
                        "冻结 · 重试"
                    } else {
                        "撤回"
                    };
                    strip = strip
                        .child(button(format!("{status} {id}"), CrossStop(*id), false, cx))
                        .child(format!(
                            "{} → {} · 任务 {} · 截止 {}",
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
                    .child(button("锁定全部协作", CrossLock, false, cx))
                    .child(strip),
            );
        }
        root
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
            let n = m.len();
            if n > 0 {
                m.index = (m.index + if down { 1 } else { n - 1 }) % n;
            }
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
            && self.has_active_excerpts()
        {
            self.act(Op::CrossLock, w, cx);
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
        if self.daily.current.is_some()
            && !cmd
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
            if f.view
                .update(cx, |v, cx| v.marked_text_range(w, cx))
                .is_some()
            {
                return;
            }
            match (cmd, key) {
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
                (_, "enter") => self.act(Op::Apply, w, cx),
                (true, "v") => {
                    if let Some(s) = cx.read_from_clipboard().and_then(|item| item.text()) {
                        // A pasted slash is a query, never a second keystroke.
                        let view = f.view.clone();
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
                "escape" => self.menu = None,
                "enter" => {
                    let i = menu.index;
                    if n > 0 && !e.is_held {
                        self.act(Op::Choose(i), w, cx)
                    }
                }
                "up" if n > 0 => menu.index = (menu.index + n - 1) % n,
                "down" if n > 0 => menu.index = (menu.index + 1) % n,
                _ => return,
            }
            cx.notify();
            cx.stop_propagation();
            return;
        }
        let op = match (cmd, shift, key) {
            (_, false, "/" | "／")
                if !k.modifiers.alt && !k.modifiers.control && (cmd || self.can_slash()) =>
            {
                Op::Commands { typed_slash: !cmd }
            }
            (false, false, "escape") if self.board.memory.is_some() => Op::CloseMemory,
            (true, false, "f")
                if self.board.memory
                    == self
                        .workspace
                        .session(self.active().id)
                        .ok()
                        .map(|s| s.doc().id) =>
            {
                Op::Browse
            }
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
        if self.daily.unbound() || self.field.is_some() || self.active().marked {
            return;
        }
        let p = self.active();
        if let Some(s) = p.map.selection(p.view.read(cx))
            && s.anchor == s.focus
            && s.focus.gap == 0
        {
            cx.stop_propagation();
            self.act(Op::Merge, w, cx)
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
    let label = label.into();
    let control = div().id(label.clone()).keyboard(label.clone());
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
        .cursor_pointer()
        .when(active, |s| s.underline())
        .bg(rgb(if active { 0xddeeea } else { 0xf2f5f7 }))
        .text_color(rgb(if active { 0x146955 } else { 0x415465 }))
        .text_sm()
        .hover(|s| s.bg(rgb(0xe0e9ef)))
        .on_click(cx.listener(move |this, _, w, cx| this.act(op, w, cx)))
        .child(locale::label(cx, &label).to_owned())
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
    pub(super) fn sync_title(&mut self, zh: bool, publish: impl FnOnce(&str)) {
        let title = if self.calendar.visible {
            if zh {
                "今天 — LibraLine"
            } else {
                "Today — LibraLine"
            }
            .to_owned()
        } else if let Some(key) = self.daily.current {
            let composing = self.daily.composing || self.active().marked;
            format!(
                "{} · {} — LibraLine{}",
                if zh { "每日日记" } else { "Daily Notes" },
                key.1,
                if composing {
                    if zh { " · 拼音" } else { " · IME" }
                } else {
                    ""
                }
            )
        } else {
            let pane = self.active();
            let doc = self.workspace.session(pane.id).unwrap().doc();
            format!(
                "{} — LibraLine · r{} · {}{}{}{}",
                doc.title,
                doc.revision,
                if zh { "" } else { "Pane " },
                self.side + 1,
                if zh { " 栏" } else { "" },
                if pane.marked {
                    if zh { " · 拼音" } else { " · IME" }
                } else {
                    ""
                }
            )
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
        self.sync_title(locale::zh(cx), |title| w.set_window_title(title));
        if let Some(f) = &self.field
            && let Some(map) = &f.overview
        {
            return map.render(&f.view, w, cx);
        }
        let window_width = f32::from(w.viewport_size().width);
        let dock = self.nav.is_some()
            && appearance::docked(window_width)
            && (self.calendar.visible
                || (self.tabs[self.tab].len() == 1 && self.repository.is_none())
                || appearance::fits_pair(window_width - appearance::RAIL));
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
        let p = self.active();
        let session = self.workspace.session(p.id).unwrap();
        let d = session.doc();
        let state = session.view(p.id).unwrap();
        let current = state.selection.and_then(|s| d.block(s.focus.block).ok());
        let kind = current.map(|b| &b.content.kind);
        let split = self.daily.current.is_none() && self.tabs[self.tab].len() == 2;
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
        let top = appearance::header()
            .id("editor-top")
            .overflow_x_scroll()
            .text_sm()
            .child(self.nav_button(cx))
            .when(self.diary_available(), |s| {
                s.child(button("日历", PickDay, self.daily.picker.is_some(), cx))
            })
            .when(split && !self.daily.unbound(), |s| {
                s.child(button(
                    if self.side == 0 {
                        "① → ②"
                    } else {
                        "② → ①"
                    },
                    Other,
                    true,
                    cx,
                ))
            })
            .child(div().flex_1())
            .child(
                div()
                    .id("find-note")
                    .keyboard("查找文档或块")
                    .flex_none()
                    .w(px(if width >= 640. { 200. } else { 76. }))
                    .h(px(30.))
                    .px_2()
                    .flex()
                    .items_center()
                    .rounded_md()
                    .bg(rgb(0xf5f7f9))
                    .text_color(rgb(0x485f70))
                    .cursor_pointer()
                    .on_click(cx.listener(|h, _, w, cx| h.act(Search, w, cx)))
                    .child(if width >= 640. {
                        tr(cx, "⌕  Find a page   ⌘F", "⌕  查找文档或块   ⌘F")
                    } else {
                        tr(cx, "Find", "查找")
                    }),
            )
            .child(button("新建", New, false, cx))
            .child(button(
                if split { "关栏" } else { "分栏" },
                if split { Close } else { Split },
                false,
                cx,
            ))
            .child(button(
                "/  命令",
                Commands { typed_slash: false },
                false,
                cx,
            ));
        let top = top.when(
            self.disk.store.is_some() && !self.sidebar_visible(window_width),
            |s| {
                s.child(button("Graph Overview", Overview, false, cx))
                    .child(button("工作区", Workspaces, false, cx))
                    .when(
                        self.prefs.collapsed && appearance::docked(window_width),
                        |s| s.child(button("展开侧栏", Sidebar, false, cx)),
                    )
            },
        );
        let mut root = div()
            .size_full()
            .flex()
            .flex_col()
            .when(panel_only, |s| s.track_focus(&self.panel_focus))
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
                    if h.field.as_ref().is_some_and(|f| f.palette.is_some()) {
                        cx.stop_propagation();
                        h.act(Op::CommandPage(true), w, cx);
                    }
                }),
            )
            .capture_action(cx.listener(|h, _: &gpui_rich::gpui::view::PageUp, w, cx| {
                if h.field.as_ref().is_some_and(|f| f.palette.is_some()) {
                    cx.stop_propagation();
                    h.act(Op::CommandPage(false), w, cx);
                }
            }))
            .capture_action(cx.listener(Self::backspace))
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
            .when(self.daily.current.is_none(), |s| s.child(top))
            .when(self.daily.current.is_some(), |s| {
                s.child(self.diary_bar(window_width, cx))
            });
        root = self.safety_bars(root, cx);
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
            !f.title && f.settings.is_none() && f.palette.is_none() && f.switcher.is_none()
        }) {
            root = root.child(
                bar()
                    .child(
                        locale::label(
                            cx,
                            if let Some(browser) = &f.memory {
                                browser.label()
                            } else if self.daily.picker.is_some() {
                                "跳转日期 · YYYY-MM-DD"
                            } else if f.date.is_some() {
                                "日期 YYYY-MM-DD · 留空取消安排"
                            } else if let Some(r) = &f.review {
                                r.label()
                            } else if f.search.is_some() {
                                "搜索工作区"
                            } else if let Some(form) = self.daily.form {
                                match form {
                                    Source => "类别 | 标签 | 位置",
                                    Formula => "公式源码 · LaTeX",
                                    Image => "图片替代文本",
                                    _ => "标签 | https://…",
                                }
                            } else if let Some(detail) = &f.detail {
                                detail.label()
                            } else if f.excerpt.is_some() {
                                "资料行号 · 首行-末行 · 回车预览，再次确认保存"
                            } else if f.source.is_some() {
                                "类型 | 标签 | 定位符"
                            } else {
                                "文档标题"
                            },
                        )
                        .to_owned(),
                    )
                    .child(
                        gpui_kit::base::FocusableExt::focus_ring(RichEditor::new(&f.view), false)
                            .flex_1()
                            .h(px(48.)),
                    )
                    .child(button("确定 ↵", Apply, true, cx))
                    .child(button("取消", Cancel, false, cx)),
            );
        } else {
            if let Some(m) = &self.menu {
                let mut list = div()
                    .flex()
                    .flex_col()
                    .bg(rgb(0xf0f6fa))
                    .px_3()
                    .text_sm()
                    .child(format!(
                        "{} · {} {}",
                        locale::label(cx, m.heading),
                        m.len(),
                        tr(
                            cx,
                            "results   ↑↓ Select   ↵ Confirm   Esc Cancel",
                            "项   ↑↓ 选择   ↵ 确定   Esc 取消"
                        )
                    ));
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
                root = root.child(list);
            }

            if !self.daily.unbound()
                && let Some(Kind::Source {
                    category,
                    label,
                    locator,
                }) = kind
            {
                root = root.child(
                    bar()
                        .text_sm()
                        .text_color(rgb(0x20618b))
                        .child(format!("{category}  /  {label}    {locator}")),
                );
            }
        }
        if let Some(key) = self.daily.picker {
            root = root.child(self.month_grid(key, cx));
        }
        if let Some((key, split)) = self.daily.confirm {
            root = root.child(
                bar()
                    .id("make-day")
                    .overflow_x_scroll()
                    .child(format!("{} · {}", key.1, tr(cx, "No page yet", "尚未建页")))
                    .child(button(
                        if split {
                            "建立草稿并分栏"
                        } else {
                            "建立单日草稿"
                        },
                        MakeDay(key),
                        true,
                        cx,
                    ))
                    .child(button("取消 Esc", Cancel, false, cx)),
            );
        }
        if let Some(search) = self.field.as_ref().and_then(|f| f.search.as_ref()) {
            let total = search.hits.len();
            let summary = if search.composing {
                locale::label(cx, "正在输入").into()
            } else if search.query.trim().is_empty() {
                locale::label(cx, "输入标题或正文片段").into()
            } else if total == 0 {
                locale::label(cx, "没有匹配项").into()
            } else if !locale::zh(cx) {
                format!(
                    "{} / {total}    ↑↓ Select   ↵ Open    Esc Cancel",
                    search.index + 1
                )
            } else {
                format!(
                    "第 {} / {total} 项    ↑↓ 选择   ↵ 打开    Esc 取消",
                    search.index + 1
                )
            };
            let mut header = bar()
                .id("search-header")
                .overflow_x_scroll()
                .px_3()
                .text_sm()
                .child(summary);
            if !search.composing
                && !search.query.trim().is_empty()
                && !self
                    .workspace
                    .documents()
                    .any(|d| d.title == search.query.trim())
            {
                header = header.child(button("创建此页面", CreateFound, false, cx));
            }
            if total > 8 {
                header = header
                    .child(button("上一页", SearchPage(false), false, cx))
                    .child(button("下一页", SearchPage(true), false, cx))
            }
            if search.last.replace(Some(search.index)) != Some(search.index) {
                search.scroll.scroll_to_item(search.index % 8);
            }
            let mut results = div()
                .id("search-results")
                .track_scroll(&search.scroll)
                .max_h(px(f32::from(w.viewport_size().height) * 0.44))
                .flex()
                .flex_col()
                .min_h_0()
                .overflow_y_scroll()
                .px_3();
            for (i, hit) in search
                .hits
                .iter()
                .enumerate()
                .skip(search.index / 8 * 8)
                .take(8)
            {
                results = results.child(location_row(
                    i,
                    hit,
                    &search.snippet(hit),
                    true,
                    Found(hit.target),
                    i == search.index,
                    cx,
                ));
            }
            root = root.child(header).child(results);
        }
        if let Some(key) = self.daily.current {
            let stream = self.stream(key, width, w, cx);
            let hidden = self.daily.flow.borrow().hidden;
            if self.daily.flow.borrow().failed {
                root = root.child(bar().child(button("加载失败 · 重试", RetryDays, true, cx)));
            }
            let status = if self.status.is_empty() {
                "按规范标题识别 · 与原文共享草稿".to_owned()
            } else {
                self.status.clone()
            };
            let idle = !hidden
                && self.daily.unbound()
                && self.field.as_ref().is_none_or(|f| f.palette.is_some())
                && (self.status.is_empty() || self.status.starts_with("工作区已打开"));
            root = root.child(stream);
            if !idle {
                root = root.child(
                    bar()
                        .text_sm()
                        .child(button(
                            format!("{} {}", tr(cx, "Editing", "编辑"), key.1),
                            JumpFocus,
                            hidden,
                            cx,
                        ))
                        .child(div().flex_1().truncate().child(if hidden {
                            locale::label(cx, "已离开编辑位置 · 点击日期跳回").into()
                        } else {
                            locale::label(cx, &status).to_owned()
                        })),
                );
            }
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
                        "决定 v{} → 仅限 {} r{} · {}",
                        card.reviews.len(),
                        target,
                        rev,
                        d.block(*target)
                            .map(|b| b.content.body.plain())
                            .unwrap_or_default()
                    ))
                    .child(
                        div().child(
                            preview
                                .clone()
                                .unwrap_or_else(|| "仅交付脱敏文字，请先删除敏感内容".into()),
                        ),
                    ),
            );
        }
        if let Some(browser) = self.field.as_ref().and_then(|f| f.memory.as_ref()) {
            root = root.child(browser.panel(self.experimental, cx));
        }
        if self.field.as_ref().is_some_and(|f| {
            !f.title
                && f.settings.is_none()
                && f.palette.is_none()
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
        if self.board.memory == Some(d.id)
            && self.field.is_none()
            && self.delegation.is_none()
            && let Some(h) = &self.board.current
            && let Some(s) = &self.disk.store
        {
            root = root.child(note_memory(
                h,
                d.id,
                session.dirty(),
                s.identity().generation,
                cx,
            ));
        }
        if let Some(panel) = &self.delegation {
            use delegation::{Choice as C, Panel};
            let mut header = bar().id("grant-header").overflow_x_scroll().child(button(
                "取消委派预览",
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
                        .child("仅本人可见 · 已导出副本无法收回");
                    if items.is_empty() {
                        list = list.child(div().child("暂无交付记录"));
                    }
                    for (id, active, description) in items {
                        list = list.child(
                            div()
                                .py_2()
                                .when(*active, |el| {
                                    el.child(button(
                                        format!("停止交付 {id}"),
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
                        "交接 · 截止 {} · 导出的副本无法收回",
                        delegation::cutoff(draft.expires())
                    ));
                    if let Some(pair) = pair {
                        header = header.child(button("刷新连接", Delegate(C::Refresh), false, cx));
                        header = match pair.stage() {
                            Stage::Listening => header.child(format!(
                                "私密终端运行 libraline-mcp host {}",
                                pair.path().display()
                            )),
                            Stage::Check { label, proof } => header.child(format!(
                                "在对应终端核对 {} 并输入 {}",
                                String::from_utf8_lossy(&label),
                                String::from_utf8_lossy(&proof)
                            )),
                            Stage::Matched => header.child(button(
                                if *write {
                                    "确认交接并允许追加"
                                } else {
                                    "确认只读交接"
                                },
                                Delegate(C::Approve),
                                true,
                                cx,
                            )),
                            _ => header.child(button("重新连接", Delegate(C::Connect), false, cx)),
                        };
                    } else {
                        header = header
                            .child(button(
                                "导出 Markdown",
                                Delegate(C::ExportHandoff),
                                false,
                                cx,
                            ))
                            .child(button("允许追加", Delegate(C::Write), *write, cx))
                            .child(button("连接接手者", Delegate(C::Connect), true, cx));
                    }
                    let mut options = div()
                        .id("handoff-options")
                        .flex_1()
                        .min_w_0()
                        .h(px(216.))
                        .overflow_y_scroll()
                        .child("按已保存版本勾选资料。跨文档摘录须再次勾选。");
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
                    header = header.child(button("刷新连接", Delegate(C::Refresh), false, cx));
                    match pair.stage() {
                        Stage::Listening => {
                            header = header.child(format!(
                                "私密终端运行 libraline-mcp host {}",
                                pair.path().display()
                            ))
                        }
                        Stage::Check { label, proof } => {
                            header = header.child(format!(
                                "核对终端 {} · 仅在该终端输入 {} · 60 秒内完成授权",
                                String::from_utf8_lossy(&label),
                                String::from_utf8_lossy(&proof)
                            ))
                        }
                        Stage::Matched => {
                            header = header.child(button(
                                format!("确认配对并预览任务 {task}"),
                                Delegate(C::Match),
                                true,
                                cx,
                            ))
                        }
                        _ => header = header.child("连接已关闭，请重试"),
                    }
                    root = root.child(header);
                }
                Panel::Locked(grants) => {
                    header = header.child("已锁定 · 待核对的历史授权");
                    for (id, task) in grants {
                        header = header.child(button(
                            format!("撤销 {id} · 任务 {task}"),
                            Delegate(C::End(*id)),
                            false,
                            cx,
                        ));
                    }
                    root = root.child(header);
                }
                Panel::Convert(..) => {
                    header = header
                        .child("保留原文、位置与 ID，保存后再授权")
                        .child(button("确认转为任务", Delegate(C::Convert), true, cx));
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
                            "{} · {} · 任务 {}",
                            if pair.is_some() {
                                "已核对"
                            } else {
                                "仅本机"
                            },
                            g.actor,
                            g.task
                        ))
                        .child(button("允许追加", Delegate(C::Write), g.write, cx));
                    for (seconds, label) in [(600, "10 分钟"), (1800, "30 分钟"), (3600, "1 小时")]
                    {
                        header = header.child(button(
                            label,
                            Delegate(C::Duration(seconds)),
                            g.expires - g.issued == seconds,
                            cx,
                        ));
                    }
                    header = header.child(button("批准所选版本", Delegate(C::Approve), true, cx));
                    let mut list = div()
                        .id("grant-options")
                        .max_h(px(195.))
                        .overflow_y_scroll()
                        .px_4()
                        .text_sm();
                    for id in previous {
                        list = list.child(bar().child(button(
                            format!("结束旧委派 {id}"),
                            Delegate(C::End(*id)),
                            false,
                            cx,
                        )));
                    }
                    list = list.child(format!(
                        "已选 {} 项 · 截止 {} · 仅交付所示已保存版本，已送达的副本无法收回。",
                        g.clips.len(),
                        delegation::cutoff(g.expires)
                    ));
                    for (i, c) in preview.options().iter().enumerate() {
                        let selected = g.clips.contains(c);
                        let marker = if c == &g.clips[0] {
                            "任务"
                        } else if selected {
                            "已选"
                        } else {
                            "未选"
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
        for (i, pane) in self.tabs[self.tab].iter().enumerate() {
            if panel_only || ((compact || self.repository.is_some()) && i != self.side) {
                continue;
            }
            let mut path = bar().text_sm().text_color(rgb(0x547382));
            if let Some(id) = pane.root {
                path = path
                    .child(button(
                        format!("‹ 返回整页 {}", i + 1),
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
                    || i != self.side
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
                    s.keyboard(format!("第 {} 栏 · 重命名", i + 1))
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
                        && !h.tabs[h.tab].iter().any(|p| p.marked)
                        && h.disk.confirm.is_none()
                    {
                        h.side = i;
                        h.act(Rename, w, cx);
                    }
                }))
                .when_some(
                    self.field.as_ref().filter(|f| f.title && i == self.side),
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
                    i != self.side || !self.field.as_ref().is_some_and(|f| f.title),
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
                    .when(split, |s| {
                        s.child(
                            div()
                                .px(px(inset))
                                .mt_1()
                                .text_xs()
                                .text_color(rgb(0x42596b))
                                .child(format!(
                                    "第 {} 栏{}",
                                    i + 1,
                                    if i == self.side { " · 编辑中" } else { "" }
                                )),
                        )
                    })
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
                    ),
            )
        }
        if let Some(repo) = &self.repository {
            panes = panes.child(repo.render(cx));
        }
        let state = if self.disk.uncertain.contains(&d.id) {
            "结果待确认"
        } else if self.disk.pending.contains_key(&d.id) {
            "保存中"
        } else if self.disk.failed.contains(&d.id) && session.dirty() {
            "保存失败 · 重试"
        } else if session.dirty() {
            "未保存"
        } else {
            "已保存"
        };
        let indicator = div().text_xs().text_color(rgb(0x768b99));
        #[cfg(test)]
        let indicator = indicator.debug_selector(|| state.into());
        let hint = if p.marked {
            "正在组合输入"
        } else if self.status.is_empty() {
            "输入 / 查看命令 · F6 选择按钮"
        } else {
            self.status.as_str()
        };
        root = root.child(panes).child(
            bar()
                .text_sm()
                .text_color(rgb(0x536879))
                .child(
                    div()
                        .flex_1()
                        .truncate()
                        .child(locale::label(cx, hint).to_string()),
                )
                .when_some(
                    current.and_then(|b| {
                        self.board
                            .current
                            .as_ref()?
                            .access
                            .children
                            .values()
                            .any(|c| c.task == b.id)
                            .then_some(b.id)
                    }),
                    |bar, _| {
                        bar.child(button(
                            if session.dirty() {
                                "协作 · 尚未核对草稿"
                            } else {
                                "协作记录"
                            },
                            Collaborate,
                            false,
                            cx,
                        ))
                    },
                )
                .when_some(current.filter(|b| b.depth > 7), |s, b| {
                    s.child(format!("{} {}", tr(cx, "Level", "层级"), b.depth + 1))
                })
                .child(format!(
                    "{} {}",
                    d.blocks.len(),
                    tr(
                        cx,
                        if d.blocks.len() == 1 {
                            "block"
                        } else {
                            "blocks"
                        },
                        "块"
                    )
                ))
                .child(indicator.child(if state == "保存失败 · 重试" {
                    tr(cx, "Save failed · Retry with ⌘S", "保存失败 · ⌘S 重试")
                } else if self.needs_binding(d.id) {
                    tr(
                        cx,
                        "⌘S to add this draft to the graph",
                        "按 ⌘S 将本草稿加入工作区",
                    )
                } else if state == "未保存" && self.unsaved(p.id) {
                    tr(cx, "Unsaved", "未保存")
                } else if state == "已保存" || state == "未保存" {
                    ""
                } else {
                    locale::label(cx, state)
                })),
        );
        self.shell(
            self.with_commands(root, split && !compact, w, cx),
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
        if let Some(f) = &self.field
            && let Some(commands) = &f.palette
        {
            let entries = commands.entries();
            let n = entries.len();
            let pos = commands.placement(self, w, cx, n, paired);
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
                    locale::label(cx, "正在输入")
                } else {
                    locale::label(cx, "没有匹配的命令")
                }));
            } else {
                for (i, (label, _, action)) in entries.into_iter().enumerate() {
                    let (name, shortcut, icon) = commands::command_row(label, action);
                    let name = tr(cx, name, label);
                    let row = div().id(("cmd", i));
                    #[cfg(test)]
                    let row = row.debug_selector(move || format!("slash-row-{i}"));
                    list = list.child(
                        row.flex()
                            .items_center()
                            .h(px(commands::ROW))
                            .px(px(6.))
                            .gap_2()
                            .rounded_sm()
                            .cursor_pointer()
                            .when(i == commands.index, |s| s.bg(rgb(0xd5dade)))
                            .when(i != commands.index, |s| s.hover(|s| s.bg(rgb(0xe8edf0))))
                            .child(div().flex_1().min_w_0().truncate().child(name))
                            .child(
                                div()
                                    .text_color(rgb(0x91a0ad))
                                    .text_size(px(12.))
                                    .child(shortcut),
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
                            .on_click(cx.listener(move |h, _, w, c| h.act(Execute(i), w, c))),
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
            .child(button("收起协作", Op::HideBoard, false, cx))
            .child(format!(
                "任务 {task} · {} 条记录{}",
                cards.len(),
                if dirty { " · 尚未核对草稿" } else { "" }
            )),
    );
    let history = h.board.current.as_ref().unwrap();
    let access = &history.access;
    if access.managed(task) {
        use libraline_core::workflow::{Change::*, State::*};
        let state = access.state(task, &history.versions[&doc]);
        let (label, actions): (_, &[_]) = match state {
            Paused => ("暂停", &[(Resume, "重启")]),
            Failed => ("失败", &[(Resume, "重启")]),
            Done => ("完成", &[(Reopen, "重开")]),
            s => (
                match s {
                    Pending => "待处理",
                    Running => "执行中",
                    Question => "待决策",
                    _ => "待确认",
                },
                &[(Pause, "暂停"), (Fail, "失败"), (Complete, "完成")],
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
                    format!("结束委派 {}", g.id),
                    Op::Delegate(delegation::Choice::End(g.id)),
                    false,
                    cx,
                ));
            }
        }
        panel = panel.child(controls);
        for t in access.transitions.get(&task).into_iter().flatten() {
            let action = match t.change {
                Pause => "暂停",
                Fail => "失败",
                Resume => "重启",
                Complete => "完成",
                Reopen => "重开",
            };
            panel = panel.child(
                div()
                    .text_xs()
                    .child(format!("本人 · {action}　{}", t.reason)),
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
                        " · 依据已变更，请重新委派"
                    } else {
                        ""
                    }
                )));
        row = row.child(
            div()
                .text_xs()
                .child(format!("记录 {id} · 委派 {}", child.grant)),
        );
        if let Some(old) = access.supersedes.get(&id) {
            row = row.child(div().child(format!("修改自 {old}")))
        }
        for clip in &card.basis {
            row = row.child(div().text_color(rgb(0x637381)).child(format!(
                "依据 {} r{}　{}",
                clip.block, clip.revision, clip.text
            )));
        }
        match &child.submission {
            Submission::Propose(p) => {
                row = row
                    .child(div().child(format!("建议　{}", p.suggestion)))
                    .child(div().child(format!("下一步　{}", p.next_step)));
            }
            Submission::Append(a) => {
                use libraline_core::collaboration::Report::*;
                let label = match a.kind {
                    Rationale => "理由",
                    Progress => "进展",
                    Question => "问题",
                    Result => "结果",
                };
                row = row.child(div().child(format!("{label}　{}", a.text)))
            }
        }
        for (index, r) in card.reviews.iter().enumerate() {
            let label = match r.action {
                Action::Reply => "本人答复",
                Action::Resolve => "本人已处理",
                Action::Changes => "本人要求修改",
                Action::Accept => "已确认决定",
                Action::Replace => "已替代决定",
                Action::Reject => "已驳回",
                Action::Withdraw => "已撤回",
            };
            row = row.child(div().pl_3().text_color(rgb(0x166756)).child(format!(
                "{label} · v{}　{}{}",
                index + 1,
                r.text,
                if let Some(reply) = r.reply {
                    if access.delivered.contains(&reply) {
                        " · 已授权"
                    } else {
                        " · 私有"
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
                "摘要 v{} → {}　{}",
                share.version, share.target, share.summary
            ));
            if !active {
                line = line.child(" · 已失效")
            } else {
                if !h
                    .disk
                    .store
                    .as_ref()
                    .is_some_and(|o| o.share_enabled(share.id))
                {
                    line = line.child(" · 已冻结，需重新批准")
                }
                line = line.child(button(
                    format!("撤销分享 {}", share.id),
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
                            format!("分享给 {name} · {}", b.id),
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
                (Action::Reply, "回复"),
                (Action::Changes, "要求修改"),
                (Action::Resolve, "确认处理"),
                (Action::Accept, "接受"),
                (Action::Reject, "驳回"),
                (Action::Replace, "替代"),
                (Action::Withdraw, "撤回"),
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
    let mut originals = column("来源 · 已保存");
    let mut candidates = column("本地候选 · 仅本人");
    let mut decisions = column("本人确认的决定");
    let rows = a.candidates(doc, v);
    if rows.is_empty() {
        candidates = candidates.child(div().child("暂无可用候选"))
    }
    for c in rows {
        let key = c.identity;
        let id = key.source;
        let author = if c.agent.is_some() { "Agent" } else { "本人" };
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
            "仅供核对 · 复用冻结"
        } else {
            "未确认"
        };
        candidates = candidates.child(
            div()
                .py_1()
                .child(format!(
                    "{author} · {mode} · {id} r{}　{}",
                    key.revision, c.text
                ))
                .child(button(
                    format!("撤回候选 {id}"),
                    Op::Suppress(key),
                    false,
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
            "已确认"
        } else {
            "待复核"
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
                .child(button("检索与确认 ⌘F", Op::Browse, true, cx))
                .child(button("收起记忆", Op::CloseMemory, false, cx))
                .child(if dirty {
                    "仅显示持久版本 · 尚未核对草稿"
                } else {
                    "当前文档 · 撤回同时隐藏同工作区重复摘录，保留原文"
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
            None => "全部",
            Some(Current) => "当前决定",
            Some(History) => "历史",
            Some(Original) => "原始记录",
            Some(Candidate) => "候选",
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
                    .child(button("上一条 ↑", Op::MemoryNext(false), false, cx))
                    .child(format!(
                        "{} / {}",
                        (self.selected + 1).min(self.rows.len()),
                        self.rows.len()
                    ))
                    .child(button("下一条 ↓", Op::MemoryNext(true), false, cx))
                    .child(button("定位 ⌘L", Op::MemoryJump, false, cx))
                    .child(button("确认或替代 ⌘↵", Op::MemoryEdit(false), true, cx))
                    .child(button("隐藏或撤回 ⌘⌫", Op::MemoryEdit(true), false, cx)),
            );
        }
        if experimental
            && let Some(row) = self.rows.get(self.selected).filter(|r| r.kind == Current)
        {
            if self.action.is_none() {
                panel = panel.child(
                    bar()
                        .child(button("跨文档摘录 ⌘G", Op::CrossPick, false, cx))
                        .child("只向选定任务提供本人填写的摘录"),
                );
            } else if let Some((_, _, target)) = self.targets.get(self.target) {
                if let Some(preview) = &self.preview {
                    let x = preview.record();
                    return panel.child(div().id("cross-preview").max_h(px(365.)).overflow_y_scroll()
                        .child(format!("来源 {} · 决定 {} v{} · {}\n目标 {target}\n本机截止 {} · {}\n再次勾选后才能交付，已导出副本无法收回。",x.source,x.decision,x.version,row.scope,delegation::cutoff(x.expires),x.previous.map(|id|format!("替代 {id} 并停用旧连接")).unwrap_or_else(||"仅本次会话".into())))
                        .child(div().p_3().bg(rgb(0xffffff)).child(x.summary.clone())));
                }
                panel = panel
                    .child(
                        bar()
                            .child(button("上个目标 ↑", Op::MemoryNext(false), false, cx))
                            .child(format!("{} / {}", self.target + 1, self.targets.len()))
                            .child(button("下个目标 ↓", Op::MemoryNext(true), false, cx)),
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
            panel = panel.child("多条有效决定 · 请逐条核对适用范围和冲突");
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
        .map(|t| format!(" · 跨文档摘录 · {}", delegation::cutoff(t)))
        .unwrap_or_default()
}

impl Desktop {
    fn toggle_nav(&mut self, w: &mut Window, cx: &mut Context<Self>) {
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
            self.status = "请先结束输入或关闭当前面板".into();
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
    pub(super) fn nav_button(&self, cx: &Context<Self>) -> impl IntoElement {
        div()
            .id("nav-toggle")
            .keyboard("文档")
            .flex_none()
            .text_sm()
            .text_color(rgb(0x415465))
            .px_2()
            .py_1()
            .cursor_pointer()
            .hover(|s| s.bg(rgb(0xe8eef3)))
            .on_click(cx.listener(|h, _, w, cx| h.toggle_nav(w, cx)))
            .child(locale::label(cx, "☰  文档"))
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
                    .bottom(px(48.))
                    .px_3()
                    .py_1()
                    .rounded_md()
                    .bg(rgb(0x182026))
                    .text_color(rgb(0xffffff))
                    .text_sm()
                    .truncate()
                    .child(format!(
                        "{}   ·   {}",
                        locale::label(cx, &label),
                        tr(
                            cx,
                            "Tab Next    ↵ Activate    Esc Back",
                            "Tab 切换    ↵ 执行    Esc 返回"
                        )
                    )),
            )
        });
        let Some(cursor) = self.nav else {
            let body = self.sidebar(body, w, cx);
            let body = self.more_popup(body, w, cx);
            let body = self.workspace_popup(body, w, cx);
            return self.settings_popup(body, w, cx);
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
                (
                    None,
                    locale::label(cx, "今天").to_string(),
                    self.calendar.visible,
                )
            } else {
                if row == extra {
                    (
                        None,
                        locale::label(cx, "每日日记").to_string(),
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
                    .child(locale::label(cx, "‹  本地文档   ⇧⌘B")),
            )
            .when(self.has_active_excerpts(), |s| {
                s.child(button("锁定全部协作 ⌃⌘L", Op::CrossLock, false, cx))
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
    let folded = state
        .folded
        .iter()
        .filter_map(|id| pane.map.target(*id))
        .collect::<std::collections::HashSet<_>>();
    canvas(
        |_, _, _| (),
        move |bounds, _, w, cx| {
            let v = view.read(cx);
            let z = v.query(ViewState).zoom;
            w.with_content_mask(Some(ContentMask { bounds }), |w| {
                for block in v.document().blocks() {
                    let Some(rect) = v.query(BlockBounds(block.id())) else {
                        continue;
                    };
                    let Some(item) = block.kind().list_item_data() else {
                        continue;
                    };
                    let depth = usize::from(item.indent_level);
                    let x = rect.origin.x + px((block.style().indent_start_pt * 4. / 3. - 13.) * z);
                    let y = rect.origin.y + px(10.5 * z);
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
                                rgb(0xdce3e8),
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
        "块"
    } else {
        "页面"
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
                            .child("请先保存来源"),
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
