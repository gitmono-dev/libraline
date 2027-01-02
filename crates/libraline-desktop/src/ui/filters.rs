//! Live, read-only page path projection. No folding or editing commands.
use super::*;
use gpui_kit::EntityId;
use libraline_core::graph::Graph;
use std::collections::BTreeSet;

pub(crate) struct Filter {
    owner: EntityId,
    include: BTreeSet<Id>,
    exclude: BTreeSet<Id>,
}
impl Filter {
    fn toggle(&mut self, page: Id, exclude: bool) {
        let (selected, other) = if exclude {
            (&mut self.exclude, &mut self.include)
        } else {
            (&mut self.include, &mut self.exclude)
        };
        other.remove(&page);
        if !selected.insert(page) {
            selected.remove(&page);
        }
    }
}
impl Desktop {
    pub(super) fn can_filter_page(&self) -> bool {
        self.daily.current.is_none()
            && !self.calendar.visible
            && self.repository.is_none()
            && self.active().root.is_none()
            && self.disk.store.is_some()
    }
    pub(crate) fn toggle_filter(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.page_filter.take().is_none() {
            if !self.can_filter_page()
                || self.nav.is_some()
                || self.field.is_some()
                || self.menu.is_some()
                || self.disk.choosing
                || self.disk.confirm.is_some()
                || self.disk.publishing
                || self.daily.more.is_some()
                || self.bullet_menu.is_some()
                || self.daily.confirm.is_some()
                || self.tabs.iter().flatten().any(|p| p.marked)
            {
                return;
            }
            self.page_filter = Some(Filter {
                owner: self.active().view.entity_id(),
                include: BTreeSet::new(),
                exclude: BTreeSet::new(),
            });
        }
        self.focus(w, cx);
        cx.notify();
    }
    pub(super) fn filter_panel(
        &self,
        body: gpui_kit::Div,
        state: &Filter,
        cx: &Context<Self>,
    ) -> gpui_kit::Div {
        let owner = state.owner;
        let mut panel = div()
            .absolute()
            .inset_0()
            .occlude()
            .track_focus(&self.nav_focus)
            .bg(rgb(0xffffff))
            .flex()
            .flex_col()
            .px_4()
            .py_2()
            .text_sm()
            .text_color(rgb(0x202b33))
            .child(
                bar()
                    .child("Filter page · Read only")
                    .child(div().flex_1())
                    .child(button("Clear & close · Esc", Op::FilterPage, false, cx)),
            );
        panel = self.safety_bars(panel, cx);
        if self.active().view.entity_id() != owner || !self.can_filter_page() {
            return body.child(panel.child("Page changed. Close and reopen the filter."));
        }
        let graph = Graph::new(self.workspace.documents());
        let doc = self.workspace.session(self.active().id).unwrap().doc();
        let choices = doc
            .blocks
            .iter()
            .flat_map(|b| graph.page_links(&b.content.body))
            .collect::<BTreeSet<_>>();
        if !state.include.is_subset(&choices) || !state.exclude.is_subset(&choices) {
            return body
                .child(panel.child("A page link changed. Clear and select the filters again."));
        }
        let mut list = div()
            .id("filters")
            .max_h(px(156.))
            .overflow_y_scroll()
            .flex_none();
        if choices.is_empty() {
            list = list.child("No page links in this note.");
        }
        for (i, id) in choices.iter().copied().enumerate() {
            let (prefix, color) = if state.include.contains(&id) {
                ("+ Include", 0x146955)
            } else if state.exclude.contains(&id) {
                ("− Exclude", 0xb64040)
            } else {
                ("○", 0x526575)
            };
            let label = format!(
                "{prefix}   {} · {id}",
                graph.label(libraline_core::graph::Target::page(id), "")
            );
            let item = div()
                .id(("filter-choice", i))
                .keyboard(label.clone())
                .py_1()
                .cursor_pointer()
                .truncate()
                .text_color(rgb(color))
                .hover(|s| s.bg(rgb(0xe8f1fa)))
                .child(label)
                .on_click(cx.listener(move |h, e: &gpui_kit::ClickEvent, _, c| {
                    if h.active().view.entity_id() == owner
                        && let Some(filter) = h.page_filter.as_mut().filter(|s| s.owner == owner)
                    {
                        filter.toggle(id, e.modifiers().shift);
                        c.notify();
                    }
                }));
            #[cfg(test)]
            let item = item.debug_selector(move || format!("filter-{id}"));
            list = list.child(item);
        }
        let rows = graph
            .filter_paths(doc.id, &state.include, &state.exclude)
            .unwrap_or_default();
        let total = rows.values().filter(|v| **v).count();
        let mut results = div()
            .id("filter-results")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll();
        if total == 0 {
            results = results.child("No matching blocks.");
        }
        for (i, matched) in rows {
            let b = &doc.blocks[i];
            let label = if matched { "•" } else { "Context ·" };
            let row = div()
                .pl(px((b.depth.min(12) * 16) as f32))
                .py_1()
                .text_color(rgb(if matched { 0x202b33 } else { 0x647988 }))
                .child(
                    inline_link::Excerpt::new(&b.content.body, |t, a| graph.label(t, a))
                        .styled(&format!("{label}  ")),
                );
            #[cfg(test)]
            let row = row.debug_selector(move || format!("filtered-{i}-{matched}"));
            results = results.child(row);
        }
        body.child(
            panel
                .child(
                    "Click to include · Shift-click to exclude · Repeat the same gesture to remove",
                )
                .child(list)
                .child(
                    div()
                        .py_2()
                        .border_t_1()
                        .border_color(rgb(0xdce5ec))
                        .child(format!("{total} matching blocks")),
                )
                .child(results),
        )
    }
}
