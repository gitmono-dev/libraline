use super::*;
use std::sync::{Arc, LazyLock};

static WORKSPACE_ICON: LazyLock<Arc<gpui_kit::Image>> = LazyLock::new(|| {
    Arc::new(gpui_kit::Image::from_bytes(
        gpui_kit::ImageFormat::Png,
        include_bytes!("../../../../assets/libraline-macos.png").to_vec(),
    ))
});

fn workspace_label(name: &str, cx: &Context<Desktop>) -> impl IntoElement {
    let logo = div()
        .flex_none()
        .size(px(24.))
        .child(gpui_kit::img(WORKSPACE_ICON.clone()).size_full());
    let title = div()
        .min_w_0()
        .truncate()
        .line_height(px(22.))
        .child(name.to_owned());
    let arrow = div()
        .flex_none()
        .size(px(16.))
        .child(symbol("chevron", 0xb0c7d6));
    #[cfg(test)]
    let (logo, title, arrow) = (
        logo.debug_selector(|| "workspace-icon".into()),
        title.debug_selector(|| "workspace-name".into()),
        arrow.debug_selector(|| "workspace-arrow".into()),
    );
    div()
        .id("workspace-settings")
        .keyboard("Switch graph")
        .cursor_pointer()
        .flex()
        .items_center()
        .gap(px(6.))
        .flex_1()
        .min_w_0()
        .h_full()
        .on_click(cx.listener(|h, _, w, c| h.act(Op::Workspaces, w, c)))
        .child(logo)
        .child(title)
        .child(arrow)
}

struct WriteTooltip(SharedString);

impl Render for WriteTooltip {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .bg(rgb(0x273640))
            .text_color(rgb(0xffffff))
            .text_sm()
            .px_2()
            .py_1()
            .rounded_md()
            .max_w(px(380.))
            .child(self.0.clone())
    }
}

struct Toolbar {
    search: f32,
    pair: bool,
    commands: bool,
}
impl Toolbar {
    fn new(width: f32, leading: usize) -> Self {
        // Padding, status, spacer, gaps and More always stay on screen.
        let free = width - 24. - 10. - 28. - 12. - leading as f32 * 32.;
        let pair = free >= 296.;
        let commands = free >= 232.;
        Self {
            search: free.clamp(76., 200.),
            pair,
            commands,
        }
    }
}

pub(super) fn tool(
    label: &'static str,
    glyph: &'static str,
    op: Op,
    cx: &Context<Desktop>,
) -> impl IntoElement {
    let item = div().id(label).keyboard(label);
    #[cfg(test)]
    let item = item.debug_selector(move || label.into());
    item.flex_none()
        .cursor_pointer()
        .rounded_md()
        .size(px(28.))
        .flex()
        .items_center()
        .justify_center()
        .hover(|s| s.bg(rgb(0xedf2f5)))
        .on_click(cx.listener(move |h, _, w, c| h.act(op, w, c)))
        .child(symbol(glyph, 0x586e7e))
}

fn row(label: &'static str, icon: &'static str, op: Op, cx: &Context<Desktop>) -> impl IntoElement {
    let item = div().id(label).keyboard(label);
    #[cfg(test)]
    let item = item.debug_selector(move || label.into());
    item.cursor_pointer()
        .flex()
        .items_center()
        .px_3()
        .h(px(34.))
        .hover(|s| s.bg(rgb(0x253540)).text_color(rgb(0xd5e3ed)))
        .child(div().w(px(25.)).child(symbol(icon, 0x849eae)))
        .child(label)
        .on_click(cx.listener(move |h, _, w, c| h.act(op, w, c)))
}

impl Desktop {
    pub(crate) fn sidebar_visible(&self, width: f32) -> bool {
        (!self.focus_writing || self.calendar.visible)
            && self.disk.store.is_some()
            && !self.prefs.collapsed
            && self.nav.is_none()
            && appearance::docked(width)
            && (self.daily.current.is_some()
                || self.calendar.visible
                || (!self.paired() && self.repository.is_none())
                || appearance::fits_pair(width - appearance::RAIL))
    }

    pub(crate) fn save_warning(&self, id: Id) -> Option<&'static str> {
        if self.disk.uncertain.contains(&id) {
            Some("Waiting for save confirmation")
        } else if self.disk.failed.contains(&id) && !self.disk.pending.contains_key(&id) {
            Some("Save failed · Retry with ⌘S")
        } else if self.needs_binding(id) {
            Some("⌘S to add this draft to the graph")
        } else {
            None
        }
    }

    pub(crate) fn write_state(&self) -> &'static str {
        if !self.disk.uncertain.is_empty() {
            "Pending confirmation"
        } else if self
            .disk
            .failed
            .iter()
            .any(|id| !self.disk.pending.contains_key(id))
        {
            "Save failed · Retry"
        } else if !self.disk.pending.is_empty() {
            "Saving"
        } else if self.disk.store.as_ref().is_none_or(|s| s.stopped())
            || self.field.as_ref().is_some_and(|f| f.title)
            || self.daily.composing
            || self.daily.retained
            || self
                .tabs
                .iter()
                .flatten()
                .any(|p| p.marked || self.unsaved(p.id))
        {
            "Unsaved"
        } else {
            "Saved"
        }
    }

    // Keep routine feedback out of the writing surface. Failed operations
    // and validation errors share the existing header without shifting text.
    fn toolbar_notice(&self) -> bool {
        !self.status.is_empty()
            && !self.transient_save_hint()
            && self.status != disk::GRAPH_OPENED
            && !self.status.starts_with("Block reference copied ((")
            && !matches!(
                self.status.as_str(),
                "Copied"
                    | "Daily note reference inserted"
                    | calendar::TASK_DATE_UPDATED
                    | "Memory index rebuilt"
                    | "Template ready · Choose Insert template in this page"
                    | "Back in the editor. Confirmation canceled."
                    | "Recorded. Original text unchanged."
                    | "Source located · ⌘, to return to your selection"
            )
            && self.field.as_ref().is_none_or(|f| {
                f.title
                    || f.inline_prompt()
                    || self.daily.form.is_some()
                    || self.daily.picker.is_some()
                    || f.palette.is_some()
                    || f.search.as_ref().is_some_and(|s| s.pages.is_none())
            })
    }

    pub(super) fn notice_space(&self) -> impl IntoElement {
        div()
            .id("action-notice")
            .flex_1()
            .min_w_0()
            .truncate()
            .text_sm()
            .text_color(rgb(0x536879))
            .when(self.toolbar_notice(), |s| {
                #[cfg(test)]
                let s = s.debug_selector(|| "toolbar-notice".into());
                let text = SharedString::from(self.status.clone());
                s.child(text.clone())
                    .tooltip(move |_, cx| cx.new(|_| WriteTooltip(text.clone())).into())
            })
    }

    pub(super) fn writing_bar(
        &self,
        width: f32,
        split: bool,
        cx: &Context<Self>,
    ) -> impl IntoElement {
        use Op::*;
        let expand = self.prefs.collapsed
            && self.disk.store.is_some()
            && appearance::docked(width)
            && (!split || appearance::fits_pair(width - appearance::RAIL))
            && self.repository.is_none();
        let today = self
            .daily
            .current
            .is_some_and(|k| k.1 != self.calendar.today);
        let other = split && self.repository.is_none();
        let resume = self.daily.current.is_some() && self.daily.flow.borrow().hidden;
        let filter = self.can_filter_page();
        let layout = Toolbar::new(
            width,
            usize::from(filter)
                + usize::from(expand)
                + usize::from(today)
                + usize::from(other)
                + usize::from(resume),
        );
        let find = div().id("find-note").keyboard("Find a page or block");
        #[cfg(test)]
        let find = find.debug_selector(|| "writing-search".into());
        let state = self.write_state();
        let warning = matches!(state, "Save failed · Retry" | "Pending confirmation");
        let label = match state {
            "Save failed · Retry" => "Save failed",
            "Pending confirmation" => "Checking save",
            _ => state,
        };
        let dot = div()
            .id(state)
            .tooltip(move |_, cx| cx.new(|_| WriteTooltip(label.into())).into())
            .flex_none()
            .size(px(10.))
            .rounded_full()
            .bg(rgb(match state {
                "Saved" => 0x69b999,
                "Save failed · Retry" | "Pending confirmation" => 0xb64040,
                _ => 0x849eae,
            }));
        #[cfg(test)]
        let dot = dot.debug_selector(|| state.into());
        appearance::header()
            .id("writing-bar")
            .gap(px(4.))
            .when(expand, |s| {
                s.child(tool("Show sidebar", "expand", Sidebar, cx))
            })
            .when(today, |s| {
                s.child(tool("Back to today", "today", Diary, cx))
            })
            .when(other, |s| s.child(tool("Switch pane", "switch", Other, cx)))
            .when(resume, |s| {
                s.child(tool("Return to cursor", "switch", JumpFocus, cx))
            })
            .child(self.notice_space())
            .when(warning, |s| {
                let text = div()
                    .min_w_0()
                    .truncate()
                    .text_xs()
                    .text_color(rgb(if warning { 0xb64040 } else { 0x657a88 }))
                    .child(label);
                #[cfg(test)]
                let text = text.debug_selector(|| "write-label".into());
                s.child(text)
            })
            .when(filter, |s| {
                s.child(tool("Filter page", "funnel", FilterPage, cx))
            })
            .when(warning, |s| s.child(dot))
            .child(
                find.flex_none()
                    .w(px(layout.search))
                    .h(px(30.))
                    .bg(rgb(0xffffff))
                    .border_1()
                    .border_color(rgb(0xc4ccd2))
                    .rounded_full()
                    .flex()
                    .items_center()
                    .px_2()
                    .gap_2()
                    .text_sm()
                    .text_color(rgb(0x637381))
                    .cursor_pointer()
                    .hover(|s| s.bg(rgb(0xf6f9fa)))
                    .on_click(cx.listener(|h, _, w, c| h.act(Search, w, c)))
                    .child(symbol("search", 0x526575))
                    .child(div().truncate().min_w_0().child(if layout.search < 190. {
                        "Find"
                    } else {
                        "Find or Create Page"
                    })),
            )
            .when(layout.pair, |s| s.child(tool("New", "new", New, cx)))
            .child(tool("More actions", "more", Tools, cx))
            .when(layout.pair, |s| {
                s.child(if split {
                    tool("Close pane", "split", Close, cx)
                } else {
                    tool("Split view", "split", Split, cx)
                })
            })
            .when(layout.commands, |s| {
                s.child(tool(
                    "Commands",
                    "commands",
                    Commands { typed_slash: false },
                    cx,
                ))
            })
    }

    pub(super) fn sidebar(
        &self,
        body: gpui_kit::Div,
        w: &Window,
        cx: &Context<Self>,
    ) -> gpui_kit::Div {
        if !self.sidebar_visible(w.viewport_size().width.into()) {
            return body;
        }
        let mut list = div().id("shortcuts").flex_1().min_h_0().overflow_y_scroll();
        if !self.prefs.stars.is_empty() {
            for (index, t) in self.tabs.iter().enumerate() {
                let Ok(session) = self.workspace.session(t[0].id) else {
                    continue;
                };
                let doc = session.doc();
                if !self.prefs.stars.contains(&doc.id.to_string()) {
                    continue;
                }
                let view = t[0].id;
                let entry = div()
                    .id(("shortcut", index))
                    .keyboard(doc.title.clone())
                    .cursor_pointer()
                    .px_3()
                    .py_1()
                    .text_sm()
                    .hover(|s| s.bg(rgb(0x304351)))
                    .child(div().truncate().child(doc.title.clone()))
                    .on_click(cx.listener(move |h, _, w, c| {
                        if h.field.is_some()
                            || h.disk.confirm.is_some()
                            || h.tabs.get(index).is_none_or(|t| t[0].id != view)
                        {
                            return;
                        }
                        if h.calendar.visible {
                            h.act(Op::Resume, w, c)
                        }
                        h.act(Op::Show(index), w, c)
                    }));
                list = list.child(entry);
            }
        }
        let rail = div()
            .absolute()
            .left_0()
            .top_0()
            .h_full()
            .w(px(appearance::RAIL))
            .bg(rgb(0x182026))
            .text_color(rgb(0x849eae))
            .text_size(px(16.))
            .font_weight(gpui_kit::FontWeight::MEDIUM)
            .flex()
            .flex_col()
            .capture_key_down(cx.listener(Self::key))
            .child(
                div()
                    .flex()
                    .items_center()
                    .px_3()
                    .h(px(38.))
                    .mb_1()
                    .text_color(rgb(0xd5e3ed))
                    .child(workspace_label(&self.prefs.name, cx))
                    .child(
                        div()
                            .id("collapse")
                            .keyboard("Hide sidebar")
                            .cursor_pointer()
                            .px_1()
                            .flex()
                            .items_center()
                            .child(symbol("collapse", 0xd5e3ed))
                            .on_click(cx.listener(|h, _, w, c| h.act(Op::Sidebar, w, c))),
                    ),
            )
            .when(self.diary_available(), |s| {
                s.child(row("Daily Notes", "calendar", Op::Diary, cx))
            })
            .child(row("Today · Tasks", "tasks", Op::Daily, cx))
            .child(row("Graph Overview", "graph", Op::Overview, cx))
            .child(
                {
                    let row = div().id("all-pages");
                    #[cfg(test)]
                    let row = row.debug_selector(|| "pages-sidebar".into());
                    row
                }
                .keyboard("All Pages")
                .cursor_pointer()
                .h(px(34.))
                .px_3()
                .flex()
                .items_center()
                .hover(|s| s.bg(rgb(0x253540)))
                .on_click(cx.listener(|h, _, w, c| h.act(Op::Pages, w, c)))
                .child(div().w(px(25.)).child("≡"))
                .child("All Pages"),
            )
            .child(div().mx_3().my_2().h(px(1.)).bg(rgb(0x394b59)))
            .child(
                div()
                    .flex()
                    .items_center()
                    .h(px(38.))
                    .px_3()
                    .text_xs()
                    .font_weight(gpui_kit::FontWeight::BOLD)
                    .child("★    SHORTCUTS")
                    .child(div().flex_1())
                    .when(!self.daily.unbound() && !self.calendar.visible, |s| {
                        let added = self
                            .workspace
                            .session(self.active().id)
                            .is_ok_and(|s| self.prefs.stars.contains(&s.doc().id.to_string()));
                        s.child(
                            div()
                                .id("pin-page")
                                .keyboard("Toggle shortcut")
                                .cursor_pointer()
                                .text_lg()
                                .child(if added { "−" } else { "＋" })
                                .on_click(cx.listener(|h, _, w, c| h.act(Op::Star, w, c))),
                        )
                    }),
            )
            .child(list);
        div()
            .size_full()
            .relative()
            .child(
                div()
                    .absolute()
                    .inset_0()
                    .left(px(appearance::RAIL))
                    .child(body),
            )
            .child(rail)
    }
}

fn symbol(icon: &'static str, color: u32) -> impl IntoElement {
    use gpui_kit::{PathBuilder, canvas, fill, point};
    canvas(
        |_, _, _| (),
        move |b, _, w, _| {
            let at = |x: f32, y: f32| b.origin + point(px(x), px(y));
            let mut path = PathBuilder::stroke(px(1.6));
            let mut line = |x, y, u, v| {
                path.move_to(at(x, y));
                path.line_to(at(u, v));
            };
            match icon {
                "funnel" => {
                    path.move_to(at(1., 2.));
                    for (x, y) in [
                        (15., 2.),
                        (9.5, 8.),
                        (9.5, 13.),
                        (6.5, 14.),
                        (6.5, 8.),
                        (1., 2.),
                    ] {
                        path.line_to(at(x, y));
                    }
                }
                "chevron" => {
                    path.move_to(at(4., 6.));
                    path.line_to(at(8., 10.));
                    path.line_to(at(12., 6.));
                }
                "collapse" => {
                    for x in [3., 8.] {
                        path.move_to(at(x + 4., 4.));
                        path.line_to(at(x, 8.));
                        path.line_to(at(x + 4., 12.));
                    }
                }
                "expand" => {
                    for x in [3., 8.] {
                        line(x, 4., x + 4., 8.);
                        line(x + 4., 8., x, 12.);
                    }
                }
                "new" => {
                    line(2., 8., 14., 8.);
                    line(8., 2., 8., 14.);
                }
                "more" => {
                    for x in [2.5, 8., 13.5] {
                        w.paint_quad(
                            fill(
                                Bounds::new(at(x - 1.65, 6.35), size(px(3.3), px(3.3))),
                                rgb(color),
                            )
                            .corner_radii(px(1.65)),
                        );
                    }
                    return;
                }
                "commands" => line(5., 15., 11., 1.),
                "split" => {
                    for x in [1.5, 8., 14.5] {
                        line(x, 2., x, 14.);
                    }
                    for y in [2., 14.] {
                        line(1., y, 15., y);
                    }
                }
                "switch" => {
                    line(1., 5., 14., 5.);
                    line(11., 2., 14., 5.);
                    line(15., 11., 2., 11.);
                    line(2., 11., 5., 14.);
                }
                "today" => {
                    line(2., 8., 8., 2.);
                    line(8., 2., 14., 8.);
                    line(8., 2., 8., 15.);
                }
                "tasks" => {
                    line(1., 8., 5., 12.);
                    line(5., 12., 15., 2.);
                }
                "calendar" => {
                    for y in [3., 7., 11., 15.] {
                        line(1., y, 15., y);
                    }
                    for x in [1.5, 14.5] {
                        line(x, 3., x, 15.);
                    }
                    for x in [5.5, 10.5] {
                        line(x, 0., x, 4.5);
                        line(x, 7., x, 15.);
                    }
                }
                "search" => {
                    line(10., 10., 15., 15.);
                    for i in 0..=32 {
                        let t = i as f32 * std::f32::consts::TAU / 32.;
                        let p = at(6.5 + 5.25 * t.cos(), 6.5 + 5.25 * t.sin());
                        if i == 0 {
                            path.move_to(p)
                        } else {
                            path.line_to(p)
                        }
                    }
                }
                _ => {
                    for (x, y) in [(2., 3.), (14., 3.), (6., 14.), (8., 8.)] {
                        line(x, y, 8., 8.);
                        let r = if x == 8. { 3. } else { 2. };
                        w.paint_quad(
                            fill(
                                Bounds::new(at(x - r, y - r), size(px(2. * r), px(2. * r))),
                                rgb(color),
                            )
                            .corner_radii(px(r)),
                        );
                    }
                }
            }
            if let Ok(path) = path.build() {
                w.paint_path(path, rgb(color));
            }
        },
    )
    .size(px(16.))
}

fn workspace_action(label: &'static str, op: Op, cx: &Context<Desktop>) -> impl IntoElement {
    let item = div().id(label).keyboard(label);
    #[cfg(test)]
    let item = item.debug_selector(move || label.to_string());
    item.cursor_pointer()
        .flex_none()
        .h(px(29.))
        .flex()
        .items_center()
        .rounded_sm()
        .px_2()
        .text_sm()
        .text_color(rgb(0x516271))
        .when(matches!(op, Op::Settings), |s| {
            s.bg(rgb(0xf3f7f9))
                .font_weight(gpui_kit::FontWeight::MEDIUM)
        })
        .hover(|s| s.bg(rgb(0xe5eff5)))
        .child(label)
        .on_click(cx.listener(move |h, _, w, c| h.act(op, w, c)))
}

impl Desktop {
    pub(super) fn workspace_popup(
        &self,
        body: gpui_kit::Div,
        w: &Window,
        cx: &Context<Self>,
    ) -> gpui_kit::Div {
        let Some((view, menu)) = self
            .field
            .as_ref()
            .and_then(|f| f.switcher.as_ref().map(|m| (&f.view, m)))
        else {
            return body;
        };
        let hits = self.recents.matching(&menu.query);
        let mut list = div()
            .id("recent-workspaces")
            .overflow_y_scroll()
            .track_scroll(&menu.scroll)
            .max_h(px(
                (f32::from(w.viewport_size().height) - 230.).clamp(52., 246.)
            ));
        if hits.is_empty() {
            list = list.child(div().px_2().py_1().text_sm().child("No matching graphs"))
        }
        for (pos, &index) in hits.iter().enumerate() {
            let (path, name) = &self.recents.entries[index];
            let current = *path == self.disk.path;
            let duplicate = self
                .recents
                .entries
                .iter()
                .any(|(p, n)| n == name && p != path);
            let item = div()
                .id(("workspace-choice", index))
                .keyboard(name.clone())
                .cursor_pointer()
                .rounded_sm()
                .px_2()
                .py_1()
                .text_sm()
                .when(pos == menu.selected, |s| s.bg(rgb(0xeaf3fa)))
                .hover(|s| s.bg(rgb(0xe0ecf4)))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .child(div().flex_1().min_w_0().truncate().child(name.clone()))
                        .when(current, |s| {
                            s.child(div().text_color(rgb(0x277b69)).child("✓"))
                        }),
                )
                .when(duplicate, |s| {
                    s.child(div().text_xs().truncate().child(path.display().to_string()))
                })
                .on_click(cx.listener(move |h, _, w, c| h.act(Op::SelectWorkspace(index), w, c)));
            list = list.child(item);
        }
        let search = div()
            .h(px(28.))
            .flex_none()
            .flex()
            .items_center()
            .rounded_full()
            .border_1()
            .border_color(rgb(0xced7dd))
            .px_1()
            .child(symbol("search", 0x899ba8))
            .child(div().relative().flex_1().min_w_0().h(px(28.)).child(
                gpui_kit::base::FocusableExt::focus_ring(RichEditor::new(view), false).size_full(),
            ))
            .child(
                div()
                    .id("clear-graph-query")
                    .keyboard("Clear search")
                    .cursor_pointer()
                    .text_lg()
                    .text_color(rgb(0x8195a4))
                    .on_click(cx.listener(|h, _, w, c| h.act(Op::ClearWorkspace, w, c)))
                    .child("⊗"),
            );
        let popup = div()
            .absolute()
            .top(px(36.))
            .left(px(12.))
            .w(px(202.))
            .p_2()
            .bg(rgb(0xffffff))
            .text_color(rgb(0x475662))
            .rounded_md()
            .shadow_lg()
            .occlude()
            .flex()
            .flex_col()
            .capture_key_down(cx.listener(Self::key))
            .capture_action(cx.listener(|h, _: &gpui_rich::gpui::view::MoveDown, w, c| {
                c.stop_propagation();
                h.act(Op::CycleWorkspace(true), w, c);
            }))
            .capture_action(cx.listener(|h, _: &gpui_rich::gpui::view::MoveUp, w, c| {
                c.stop_propagation();
                h.act(Op::CycleWorkspace(false), w, c);
            }))
            .child(search)
            .child(
                div()
                    .px_2()
                    .mt_3()
                    .mb_1()
                    .text_xs()
                    .text_color(rgb(0x697e8d))
                    .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                    .child("LOCAL GRAPHS"),
            )
            .child(list)
            .child(div().my_2().h(px(1.)).bg(rgb(0xe3e9ed)))
            .child(workspace_action("Open Graph…", Op::OpenWorkspace, cx))
            .child(workspace_action("New Graph…", Op::CreateWorkspace, cx))
            .child(workspace_action("⚙︎  Graphs and Settings", Op::Settings, cx));
        overlay(body, popup, Op::Cancel, cx)
    }
}

fn overlay(
    body: gpui_kit::Div,
    popup: gpui_kit::Div,
    dismiss: Op,
    cx: &Context<Desktop>,
) -> gpui_kit::Div {
    div()
        .size_full()
        .relative()
        .child(body)
        .child(div().absolute().inset_0().occlude().on_mouse_down(
            gpui_kit::MouseButton::Left,
            cx.listener(move |h, _, w, c| {
                w.prevent_default();
                c.stop_propagation();
                h.act(dismiss, w, c)
            }),
        ))
        .child(popup)
}

impl Desktop {
    fn day_actions(&self) -> Vec<(&'static str, Op)> {
        let Some(key) = self.daily.current else {
            return vec![];
        };
        let mut items = vec![("Go to date", Op::PickDay)];
        if let Some(day) = key.1.pred_opt() {
            items.push(("Previous day", Op::BrowseDay(self.daily.key(day))));
        }
        if let Some(day) = key.1.succ_opt() {
            items.push(("Next day", Op::BrowseDay(self.daily.key(day))));
        }
        if let Some(id) = self.daily.bound {
            items.push(("Open original", Op::Original(key, id)));
            let pinned = self.prefs.stars.contains(&id.to_string());
            items.push((
                if pinned {
                    "Remove shortcut"
                } else {
                    "Add shortcut"
                },
                Op::Star,
            ));
        }
        items
    }

    fn more_actions(&self) -> Vec<(&'static str, Op)> {
        use Op::*;
        let mut items = self.day_actions();
        if self.diary_available() && self.daily.current.is_none() {
            items.push(("Go to date", PickDay));
        }
        if self.repository.is_none() {
            items.push(("All Pages", Pages));
            if self.disk.store.is_some() {
                items.extend([("Graph Overview", Overview), ("Graph", Workspaces)]);
            }
        }
        items.push(("New", New));
        items.push(if self.daily.current.is_none() && self.paired() {
            ("Close pane", Close)
        } else {
            ("Split view", Split)
        });
        items.push(("Commands", Commands { typed_slash: false }));
        items
    }

    pub(super) fn more_key(
        &mut self,
        key: &str,
        shift: bool,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let items = self.more_actions();
        let Some(index) = self.daily.more else { return };
        let n = items.len();
        match key {
            "enter" | "space" => {
                if let Some(&(_, op)) = items.get(index) {
                    self.act(op, w, cx)
                }
            }
            "escape" => self.act(Op::Tools, w, cx),
            "down" | "tab" | "up" if n > 0 => {
                let back = key == "up" || (key == "tab" && shift);
                self.daily.more = Some((index + if back { n - 1 } else { 1 }) % n);
                cx.notify();
            }
            _ => (),
        }
    }

    pub(super) fn more_popup(
        &self,
        body: gpui_kit::Div,
        w: &Window,
        cx: &Context<Self>,
    ) -> gpui_kit::Div {
        let Some(index) = self.daily.more else {
            return body;
        };
        let mut popup = div()
            .absolute()
            .top(px(appearance::TOP - 4.))
            .right(px(
                (f32::from(w.viewport_size().width) - 200.).clamp(4., 68.)
            ))
            .w(px(192.))
            .p_1()
            .rounded_md()
            .bg(rgb(0xffffff))
            .border_1()
            .border_color(rgb(0xe1e8ed))
            .shadow_lg()
            .occlude()
            .track_focus(&self.nav_focus)
            .capture_key_down(cx.listener(Self::key));
        for (i, (label, op)) in self.more_actions().into_iter().enumerate() {
            let item = div().id(("more-item", i));
            #[cfg(test)]
            let item = item.debug_selector(move || label.into());
            popup = popup.child(
                item.flex()
                    .items_center()
                    .h(px(32.))
                    .px_3()
                    .rounded_sm()
                    .cursor_pointer()
                    .text_sm()
                    .text_color(rgb(0x384f60))
                    .when(i == index, |s| s.bg(rgb(0xf0f5f8)))
                    .hover(|s| s.bg(rgb(0xe0ecf4)))
                    .on_click(cx.listener(move |h, _, w, c| h.act(op, w, c)))
                    .child(label),
            );
        }
        overlay(body, popup, Op::Tools, cx)
    }
}
