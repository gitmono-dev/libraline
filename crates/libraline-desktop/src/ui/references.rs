//! A collapsed section never scans the graph or changes the editor selection.
use super::*;
use gpui_kit::EntityId;
use libraline_core::graph::{Graph, Hit, Target};
use std::{collections::BTreeMap, rc::Rc};

#[derive(Clone)]
pub(crate) struct Source {
    owner: EntityId,
    target: Target,
    revision: u64,
    source: Target,
    versions: Rc<BTreeMap<Id, u64>>,
}

impl Desktop {
    fn reference_ready(&self, owner: EntityId) -> bool {
        self.active().view.entity_id() == owner
            && self.active().root.is_none()
            && self.daily.current.is_none()
            && self.nav.is_none()
            && self.field.is_none()
            && self.bullet_menu.is_none()
            && self.daily.more.is_none()
            && self.menu.is_none()
            && !self.calendar.visible
            && self.daily.confirm.is_none()
            && self.daily.picker.is_none()
            && !self.disk.choosing
            && !self.disk.publishing
            && self.disk.confirm.is_none()
            && self.repository.is_none()
            && self.delegation.is_none()
            && !self.tabs.iter().flatten().any(|p| p.marked)
    }
    pub(crate) fn incoming(&self, target: Target) -> Vec<(Source, Hit)> {
        let graph = Graph::new(self.workspace.documents());
        let Some(revision) = self
            .workspace
            .documents()
            .find(|d| d.id == target.document)
            .map(|d| d.revision)
        else {
            return Vec::new();
        };
        if !graph.exists(target) {
            return Vec::new();
        }
        let revisions = Rc::new(
            self.workspace
                .documents()
                .map(|d| (d.id, d.revision))
                .collect::<BTreeMap<_, _>>(),
        );
        let owner = self.active().view.entity_id();
        let linked = graph.backlinks(target);
        // Only materialize previews for actual sources and their ancestor paths.
        if linked.is_empty() {
            return vec![];
        }
        let mut rows = vec![];
        let mut docs = self.workspace.documents().collect::<Vec<_>>();
        docs.sort_by_key(|d| d.id);
        for d in docs {
            let mut path: Vec<&libraline_core::Body> = Vec::new();
            for b in &d.blocks {
                path.truncate(b.depth);
                let source = Target::row(d.id, b.id);
                if linked.contains(&source) {
                    let hit = Hit {
                        target: source,
                        title: d.title.clone(),
                        path: path.iter().map(|body| graph.visible(body)).collect(),
                        preview: graph.visible(&b.content.body),
                    };
                    rows.push((
                        Source {
                            owner,
                            target,
                            revision,
                            source,
                            versions: revisions.clone(),
                        },
                        hit,
                    ));
                }
                path.push(&b.content.body);
            }
        }
        rows
    }
    pub(crate) fn follow_source(&mut self, link: Source, cx: &mut Context<Self>) -> Result<()> {
        if !self.reference_ready(link.owner) || self.references != Some(link.owner) {
            return Err(Error::Stale);
        }
        let d = self.workspace.session(self.active().id)?.doc();
        if d.id != link.target.document
            || d.revision != link.revision
            || *link.versions
                != self
                    .workspace
                    .documents()
                    .map(|s| (s.id, s.revision))
                    .collect::<BTreeMap<_, _>>()
        {
            return Err(Error::Stale);
        }
        let graph = Graph::new(self.workspace.documents());
        if !graph.exists(link.target) || !graph.backlinks(link.target).contains(&link.source) {
            return Err(Error::Stale);
        }
        self.jump(link.source, cx)
    }
    pub(super) fn references(
        &self,
        p: &Pane,
        id: Id,
        w: &Window,
        cx: &Context<Self>,
    ) -> impl IntoElement {
        let owner = p.view.entity_id();
        let open = self.references == Some(owner);
        let mut panel = div()
            .id("reference-section")
            .flex_none()
            .px_4()
            .text_sm()
            .text_color(rgb(0x536879))
            .bg(rgb(0xffffff));
        let links = if open {
            self.incoming(Target::page(id))
        } else {
            vec![]
        };
        let label = if open {
            format!("⌄  Linked References ({})", links.len())
        } else {
            "›  Linked References".to_owned()
        };
        let head = div()
            .id("toggle-links")
            .keyboard("Linked References")
            .cursor_pointer()
            .py_2()
            .hover(|s| s.text_color(rgb(0x137cbd)))
            .on_click(cx.listener(move |h, _, w, c| {
                if h.reference_ready(owner) {
                    h.references = if h.references == Some(owner) {
                        None
                    } else {
                        Some(owner)
                    };
                    h.focus(w, c);
                    c.notify();
                }
            }))
            .child(label);
        #[cfg(test)]
        let head = head.debug_selector(|| "toggle-links".into());
        panel = panel.child(head);
        if open {
            let mut body = div()
                .id("linked-sources")
                .overflow_y_scroll()
                .max_h(px((f32::from(w.viewport_size().height) * 0.26).min(235.)))
                .pb_2();
            let mut group = None;
            if links.is_empty() {
                body = body.child(
                    div()
                        .py_1()
                        .text_color(rgb(0x657a88))
                        .child("No linked references"),
                )
            }
            for (i, (source, hit)) in links.into_iter().enumerate() {
                if group != Some(hit.target.document) {
                    group = Some(hit.target.document);
                    body = body.child(
                        div()
                            .pt_2()
                            .pb_1()
                            .truncate()
                            .border_t_1()
                            .border_color(rgb(0xe1e8ed))
                            .text_color(rgb(0x137cbd))
                            .child(hit.title),
                    );
                }
                let item = div()
                    .id(("linked-source", i))
                    .keyboard(format!("Linked source {}", i + 1))
                    .pl_3()
                    .py_1()
                    .cursor_pointer()
                    .hover(|s| s.bg(rgb(0xf3f7fa)))
                    .when(!hit.path.is_empty(), |r| {
                        r.child(
                            div()
                                .text_xs()
                                .text_color(rgb(0x657a88))
                                .child(hit.path.join("  ›  ")),
                        )
                    })
                    .child(
                        div()
                            .text_color(rgb(0x202b33))
                            .child(format!("•  {}", hit.preview)),
                    )
                    .on_click(cx.listener(move |h, _, w, c| {
                        if !h.reference_ready(owner) {
                            return;
                        }
                        if h.follow_source(source.clone(), c).is_err() {
                            h.status = "References changed. Select a current result.".into();
                        }
                        h.focus(w, c);
                        c.notify();
                    }));
                #[cfg(test)]
                let item = item.debug_selector(move || format!("source-{i}"));
                body = body.child(item);
            }
            panel = panel.child(body);
        }
        panel
    }
}
