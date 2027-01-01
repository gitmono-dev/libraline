//! Ephemeral page-link predicates, never stored as content or indexed.
use super::*;
use gpui_kit::EntityId;
use libraline_core::graph::{Graph, PageQuery, Target};
use std::collections::BTreeMap;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Join {
    And,
    Or,
    Not,
    Group,
}
impl Join {
    fn label(self) -> &'static str {
        match self {
            Self::And => "AND",
            Self::Or => "OR",
            Self::Not => "AND NOT",
            Self::Group => "AND (OR)",
        }
    }
}
pub(crate) struct Builder {
    owner: EntityId,
    versions: BTreeMap<Id, u64>,
    terms: PageQuery,
    join: Join,
    error: Option<&'static str>,
    generation: u64,
}
impl Builder {
    fn add(&mut self, id: Id) -> std::result::Result<(), &'static str> {
        let q = &mut self.terms;
        if q.terms().count() >= 8 {
            return Err("Limit of eight conditions reached.");
        }
        if q.terms().any(|p| p == id) {
            return Err("Page already selected. Remove it before changing operators.");
        }
        match self.join {
            Join::And => q.groups.push(vec![id]),
            Join::Not if q.groups.is_empty() => return Err("Choose a positive page first."),
            Join::Not => q.none.push(id),
            Join::Group if q.groups.is_empty() => {
                return Err("Choose an AND page before starting a group.");
            }
            Join::Group => {
                q.groups.push(vec![id]);
                self.join = Join::Or;
            }
            Join::Or => {
                if let Some(last) = q.groups.last_mut() {
                    last.push(id);
                } else {
                    q.groups.push(vec![id]);
                }
            }
        }
        Ok(())
    }
    fn describe(&self, g: &Graph) -> String {
        let label = |id: &Id| format!("[[{}]]", g.label(Target::page(*id), ""));
        let mut parts = self
            .terms
            .groups
            .iter()
            .map(|group| {
                if group.len() == 1 {
                    label(&group[0])
                } else {
                    format!(
                        "({})",
                        group.iter().map(label).collect::<Vec<_>>().join(" OR ")
                    )
                }
            })
            .collect::<Vec<_>>();
        parts.extend(
            self.terms
                .none
                .iter()
                .map(|id| format!("NOT {}", label(id))),
        );
        parts.join(" AND ")
    }
}
impl Desktop {
    fn query_versions(&self) -> BTreeMap<Id, u64> {
        self.workspace
            .documents()
            .map(|d| (d.id, d.revision))
            .collect()
    }
    pub(crate) fn open_query(&mut self) -> Result<()> {
        if self.disk.store.is_none()
            || self.disk.choosing
            || self.repository.is_some()
            || self.calendar.visible
            || self.daily.composing
            || self.tabs.iter().flatten().any(|p| p.marked)
        {
            return Err(Error::Stale);
        }
        self.query_epoch = self.query_epoch.checked_add(1).ok_or(Error::Overflow)?;
        self.query = Some(Builder {
            owner: self.active().view.entity_id(),
            versions: self.query_versions(),
            terms: PageQuery::default(),
            join: Join::And,
            error: None,
            generation: 0,
        });
        Ok(())
    }
    fn live_query(&self, b: &Builder) -> bool {
        self.active().view.entity_id() == b.owner && b.versions == self.query_versions()
    }
    pub(crate) fn query_result(
        &mut self,
        owner: EntityId,
        generation: u64,
        epoch: u64,
        t: Target,
        cx: &mut Context<Self>,
    ) -> Result<()> {
        let b = self.query.as_ref().ok_or(Error::Stale)?;
        if self.query_epoch != epoch
            || owner != b.owner
            || b.generation != generation
            || !self.live_query(b)
            || !Graph::new(self.workspace.documents())
                .query_pages(&b.terms)?
                .0
                .iter()
                .any(|h| h.target == t)
        {
            return Err(Error::Stale);
        }
        self.query = None;
        self.jump(t, cx)?;
        self.sync(cx);
        Ok(())
    }
    pub(super) fn query_panel(&self, b: &Builder, cx: &Context<Self>) -> gpui_kit::Div {
        let owner = b.owner;
        let generation = b.generation;
        let epoch = self.query_epoch;
        let mut root = div()
            .size_full()
            .flex()
            .flex_col()
            .p_3()
            .text_sm()
            .bg(rgb(0xffffff))
            .text_color(rgb(0x202b33))
            .track_focus(&self.nav_focus)
            .capture_key_down(cx.listener(Self::key))
            .child(
                bar().child("Temporary query").child(div().flex_1()).child(
                    div()
                        .id("close-query")
                        .keyboard("Close query")
                        .cursor_pointer()
                        .child("Close · Esc")
                        .on_click(cx.listener(move |h, _, w, c| {
                            if h.query_epoch != epoch {
                                return;
                            }
                            h.query = None;
                            h.focus(w, c);
                            c.notify();
                        })),
                ),
            );
        root = self.safety_bars(root, cx);
        if !self.live_query(b) {
            return root.child("Pages changed. Close and start a new query.");
        }
        let g = Graph::new(self.workspace.documents());
        let mut tools = bar().id("query-operators").overflow_x_scroll();
        for op in [Join::And, Join::Or, Join::Not, Join::Group] {
            let label = op.label();
            let button = div()
                .id(label)
                .keyboard(label)
                .px_2()
                .py_1()
                .rounded_md()
                .cursor_pointer()
                .when(op == b.join, |x| x.bg(rgb(0xdceef8)).underline())
                .child(label)
                .on_click(cx.listener(move |h, _, _, c| {
                    if h.query_epoch == epoch
                        && let Some(q) = h.query.as_mut().filter(|q| q.generation == generation)
                    {
                        q.join = op;
                        q.error = None;
                        q.generation += 1;
                        c.notify();
                    }
                }));
            #[cfg(test)]
            let button = button.debug_selector(move || label.into());
            tools = tools.child(button);
        }
        let mut pages = div()
            .id("query-pages")
            .w(px(224.))
            .flex_none()
            .overflow_y_scroll();
        let mut choices = self.workspace.documents().collect::<Vec<_>>();
        choices.sort_by_key(|d| (&d.title, d.id));
        for (i, d) in choices.into_iter().enumerate() {
            let id = d.id;
            let selected = b.terms.terms().any(|p| p == id);
            let label = format!("{} {} · {id}", if selected { "−" } else { "+" }, d.title);
            let page = div()
                .id(("pick-query", i))
                .keyboard(label.clone())
                .px_2()
                .py_1()
                .cursor_pointer()
                .hover(|x| x.bg(rgb(0xedf2f5)))
                .when(selected, |x| x.text_color(rgb(0x137cbd)))
                .child(label)
                .on_click(cx.listener(move |h, _, _, c| {
                    if h.query_epoch == epoch
                        && let Some(q) = h
                            .query
                            .as_mut()
                            .filter(|q| q.owner == owner && q.generation == generation)
                    {
                        q.generation += 1;
                        if selected {
                            for list in &mut q.terms.groups {
                                list.retain(|k| *k != id);
                            }
                            q.terms.groups.retain(|list| !list.is_empty());
                            q.terms.none.retain(|k| *k != id);
                            if q.terms.groups.is_empty() {
                                q.terms.none.clear();
                                q.join = Join::And;
                            }
                            q.error = None;
                        } else {
                            q.error = q.add(id).err();
                        }
                        c.notify();
                    }
                }));
            #[cfg(test)]
            let page = page.debug_selector(move || format!("query-{id}"));
            pages = pages.child(page);
        }
        let mut results = div()
            .id("query-results")
            .flex_1()
            .min_w_0()
            .overflow_y_scroll()
            .px_3();
        if let Some(error) = b.error {
            root = root.child(div().flex_none().text_color(rgb(0x963c21)).child(error));
        }
        if b.terms.terms().count() == 0 {
            results =
                results.child("Choose pages to match their links on a block or its ancestors.");
        } else if let Ok((hits, more)) = g.query_pages(&b.terms) {
            results = results.child(b.describe(&g));
            root = root.child(div().flex_none().text_sm().child(if more {
                "First 200 results · Narrow the query".into()
            } else {
                format!("{} results", hits.len())
            }));
            let mut group = None;
            for (i, hit) in hits.into_iter().enumerate() {
                let target = hit.target;
                if group != Some(target.document) {
                    group = Some(target.document);
                    results = results.child(
                        div()
                            .pt_3()
                            .text_color(rgb(0x137cbd))
                            .child(format!("{} · {}", hit.title, target.document)),
                    );
                }
                let row = div()
                    .id(("query-result", i))
                    .keyboard(format!("Result {}", i + 1))
                    .py_1()
                    .cursor_pointer()
                    .hover(|x| x.bg(rgb(0xf2f6fb)))
                    .child(format!("• {}", hit.preview))
                    .on_click(cx.listener(move |h, _, w, c| {
                        if h.query_epoch != epoch {
                            return;
                        }
                        if h.query_result(owner, generation, epoch, target, c).is_err()
                            && let Some(q) = h.query.as_mut()
                        {
                            q.error = Some("Results changed. Choose again.");
                        }
                        h.focus(w, c);
                        c.notify();
                    }));
                #[cfg(test)]
                let row = row.debug_selector(move || format!("query-result-{i}"));
                results = results.child(row);
            }
        } else {
            results = results.child("Invalid query. Select the pages again.");
        }
        root.child(tools)
            .child(div().flex().flex_1().min_h_0().child(pages).child(results))
    }
}

#[test]
fn query_pages_builder_bounds() {
    let mut b = Builder {
        owner: gpui_kit::EntityId::from(u64::from(1u8)),
        versions: BTreeMap::new(),
        terms: PageQuery::default(),
        join: Join::Not,
        error: None,
        generation: 0,
    };
    let id = |n| Id::encode([n; 12]);
    assert!(b.add(id(1)).is_err());
    b.join = Join::And;
    b.add(id(1)).unwrap();
    b.join = Join::Or;
    b.add(id(2)).unwrap();
    b.join = Join::And;
    b.add(id(3)).unwrap();
    b.join = Join::Or;
    b.add(id(4)).unwrap();
    assert_eq!(b.terms.groups, [vec![id(1), id(2)], vec![id(3), id(4)]]);
    b.join = Join::Group;
    for i in 5..=8 {
        b.add(id(i)).unwrap();
    }
    assert!(b.add(id(9)).is_err());
    assert_eq!(b.terms.terms().count(), 8);
}
