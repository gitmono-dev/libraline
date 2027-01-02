use super::*;

const ROW: f32 = 33.;
const FOOT: f32 = 26.;
const PREVIEW: f32 = 84.;
const LIMIT: usize = 8;

impl Desktop {
    pub(super) fn page_search(
        &self,
        mut root: gpui_kit::Div,
        m: &links::Menu,
        page: &links::PageSearch,
        paired: bool,
        w: &mut Window,
        cx: &Context<Self>,
    ) -> gpui_kit::Div {
        let empty = page.prompt || m.len() == 0;
        let selected = m.items.get(m.index).filter(|_| !empty);
        let preview = selected
            .filter(|_| page.preview)
            .and_then(|(t, _, _)| self.workspace.documents().find(|d| d.id == t.document));
        let rows = if empty {
            42.
        } else {
            8. + ROW * m.len().min(LIMIT) as f32
        };
        let want = 2. + rows + FOOT + if preview.is_some() { PREVIEW } else { 0. };
        let pos = self.popup_placement(w, cx, want, paired);
        // GPUI reports the previous layout until the first frame for this edit is painted.
        // Wait for the current caret before showing a non-persisted closing pair.
        if !page.laid_out.replace(true) {
            cx.on_next_frame(w, |_, _, cx| cx.notify());
        } else if page.suffix
            && !self.active().marked
            && let Some((x, y)) = pos.suffix
        {
            root = root.child(
                div()
                    .absolute()
                    .left(px(x))
                    .top(px(y))
                    .text_size(px(14.))
                    .line_height(px(21.))
                    .text_color(rgb(0x202b33))
                    .child("]]"),
            );
        }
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
            .border_1()
            .border_color(rgb(0xdcdcdc))
            .text_color(rgb(0x444444))
            .text_size(px(14.));
        if empty {
            let hint = div();
            #[cfg(test)]
            let hint = hint.debug_selector(|| "reference-empty".into());
            list = list.child(
                hint.px(px(10.))
                    .h(px(42.))
                    .flex()
                    .items_center()
                    .text_color(rgb(if page.prompt { 0xd3d3d3 } else { 0x8395a7 }))
                    .child(if page.prompt {
                        "Search for a Page"
                    } else {
                        "No matching pages"
                    }),
            );
        } else {
            let first = m.index.saturating_sub(LIMIT - 1);
            let mut results = div().py(px(4.));
            for i in first..(first + LIMIT).min(m.len()) {
                let row = div().id(("reference", i));
                #[cfg(test)]
                let row = row.debug_selector(move || format!("reference-hit-{}", i + 1));
                let mut row = row
                    .flex()
                    .items_center()
                    .gap(px(2.))
                    .px(px(10.))
                    .h(px(ROW))
                    .cursor_pointer()
                    .when(i == m.index, |s| s.font_weight(gpui_kit::FontWeight::BOLD))
                    .hover(|s| s.bg(rgb(0xf2f4f5)))
                    .on_click(cx.listener(move |h, _, w, cx| h.act(Op::Choose(i), w, cx)));
                if let Some((t, hit, allowed)) = m.items.get(i) {
                    let count = page.counts.get(&t.document).copied().unwrap_or_default();
                    row = row
                        .child(
                            div()
                                .min_w_0()
                                .truncate()
                                .child(inline_link::page_label(&hit.title).to_owned()),
                        )
                        .child(
                            div()
                                .flex_none()
                                .mb(px(7.))
                                .text_size(px(10.))
                                .font_weight(gpui_kit::FontWeight::NORMAL)
                                .text_color(rgb(0x879bab))
                                .child(count.to_string()),
                        )
                        .when(!allowed, |s| {
                            s.child(
                                div()
                                    .text_xs()
                                    .text_color(rgb(0x90451d))
                                    .child("Save the source first"),
                            )
                        });
                } else if let Some(label) = m.day_label() {
                    row = row.child(div().truncate().child(label));
                }
                results = results.child(row);
            }
            list = list.child(results);
        }
        if let Some(doc) = preview {
            let graph = libraline_core::graph::Graph::new(self.workspace.documents());
            let mut snippet = div()
                .h(px(PREVIEW))
                .overflow_hidden()
                .border_t_1()
                .border_color(rgb(0xe5e5e5))
                .px(px(10.))
                .py_1()
                .text_size(px(12.))
                .line_height(px(18.))
                .text_color(rgb(0x607383));
            #[cfg(test)]
            {
                snippet = snippet.debug_selector(|| "reference-preview".into());
            }
            let mut lines = doc
                .blocks
                .iter()
                .map(|b| inline_link::Excerpt::new(&b.content.body, |t, a| graph.label(t, a)))
                .filter(|s| !s.text.trim().is_empty())
                .take(4)
                .peekable();
            if lines.peek().is_none() {
                snippet = snippet.child("Empty page");
            }
            for line in lines {
                snippet = snippet.child(div().truncate().child(line.styled("")));
            }
            list = list.child(snippet);
        }
        let cap = |text: &'static str| {
            div()
                .bg(rgb(0xdadada))
                .rounded(px(2.))
                .px(px(3.))
                .text_size(px(9.))
                .line_height(px(12.))
                .child(text)
        };
        let action = || div().flex().items_center().gap(px(6.)).flex_none();
        let index = m.index;
        let footer = div()
            .flex()
            .items_center()
            .gap(px(7.))
            .h(px(FOOT))
            .px(px(6.))
            .overflow_hidden()
            .border_t_1()
            .border_color(rgb(0xd4d4d4))
            .bg(rgb(0xebebeb))
            .text_size(px(10.5))
            .child(div().flex_1().min_w_0().truncate().child("Page search"))
            .when(pos.width >= 220., |s| {
                s.child(
                    action()
                        .when(selected.is_some(), |a| {
                            a.cursor_pointer().on_mouse_down(
                                gpui_kit::MouseButton::Left,
                                cx.listener(|h, _, w, cx| {
                                    w.prevent_default();
                                    cx.stop_propagation();
                                    if let Some(m) = &mut h.menu {
                                        m.toggle_preview();
                                        cx.notify();
                                    }
                                }),
                            )
                        })
                        .child("Preview")
                        .child(cap("Ctrl-O")),
                )
                .child(div().h(px(13.)).w(px(1.)).bg(rgb(0xcccccc)))
            })
            .child(
                action()
                    .when(!empty, |a| {
                        a.cursor_pointer().on_mouse_down(
                            gpui_kit::MouseButton::Left,
                            cx.listener(move |h, _, w, cx| {
                                w.prevent_default();
                                cx.stop_propagation();
                                h.act(Op::Choose(index), w, cx)
                            }),
                        )
                    })
                    .child("Insert reference")
                    .child(cap("↵")),
            );
        root.child(list.child(footer))
    }
}
