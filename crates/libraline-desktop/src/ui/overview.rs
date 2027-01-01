//! A read-only projection of the open workspace. Never traverse external sources.
use super::*;
use gpui_kit::{MouseButton, PathBuilder, canvas, point};
use libraline_core::graph::{Graph, Target};
use std::collections::{BTreeMap, BTreeSet, VecDeque};

#[derive(Clone, Copy)]
pub(crate) enum Action {
    Next(bool),
    Open(Id),
    Fit,
    Zoom(f32),
    Linked,
    HideDays,
    Local,
    Pin,
    All,
    Depth(bool),
}
struct Node {
    id: Id,
    title: String,
    x: f32,
    y: f32,
    incoming: usize,
    outgoing: usize,
}
impl Node {
    fn degree(&self) -> usize {
        self.incoming + self.outgoing
    }
}
pub(crate) struct Map {
    nodes: Vec<Node>,
    edges: BTreeSet<(usize, usize)>,
    raw: BTreeSet<(usize, usize)>,
    shown: BTreeSet<Id>,
    centres: Vec<usize>,
    incoming: u8,
    outgoing: u8,
    hide_days: bool,
    limited: bool,
    conflict: bool,
    current: Option<Id>,
    linked: bool,
    query: String,
    hits: Vec<usize>,
    index: Option<usize>,
    hover: Option<usize>,
    zoom: f32,
    pan: (f32, f32),
    drag: Option<gpui_kit::Point<gpui_kit::Pixels>>,
}

impl Map {
    fn build(host: &Desktop) -> Self {
        let pristine = host.pristine();
        let graph = Graph::new(host.workspace.documents());
        let mut docs: Vec<_> = host.workspace.documents().filter(|_| !pristine).collect();
        docs.sort_by_key(|d| (&d.title, d.id));
        let mut nodes: Vec<_> = docs
            .iter()
            .map(|d| Node {
                id: d.id,
                title: d.title.clone(),
                x: 0.,
                y: 0.,
                incoming: 0,
                outgoing: 0,
            })
            .collect();
        let ids: BTreeMap<_, _> = nodes.iter().enumerate().map(|(i, n)| (n.id, i)).collect();
        let mut edges = BTreeSet::new();
        let mut neighbors = vec![BTreeSet::new(); nodes.len()];
        for (i, doc) in docs.iter().enumerate() {
            for target in doc
                .blocks
                .iter()
                .flat_map(|b| &b.content.body.0)
                .filter_map(Target::of)
            {
                if let Some(&j) = ids.get(&target.document)
                    && i != j
                    && graph.exists(target)
                    && edges.insert((i, j))
                {
                    nodes[i].outgoing += 1;
                    nodes[j].incoming += 1;
                    neighbors[i].insert(j);
                    neighbors[j].insert(i);
                }
            }
        }
        // Traverse each component from its hub. Fixed slots keep positions stable
        // across redraws, avoid pairwise forces and leave isolated pages outside.
        let mut order: Vec<_> = (0..nodes.len()).collect();
        order.sort_by_key(|&i| std::cmp::Reverse(neighbors[i].len()));
        let mut seen = vec![false; nodes.len()];
        let mut queue = VecDeque::new();
        let mut placed = 0;
        for root in order {
            if seen[root] {
                continue;
            }
            seen[root] = true;
            queue.push_back(root);
            while let Some(i) = queue.pop_front() {
                let (x, y) = slot(placed);
                nodes[i].x = x;
                nodes[i].y = y;
                placed += 1;
                for &j in &neighbors[i] {
                    if !seen[j] {
                        seen[j] = true;
                        queue.push_back(j);
                    }
                }
            }
        }
        let current = (!host.calendar.visible && !host.daily.unbound())
            .then(|| {
                host.workspace
                    .session(host.active().id)
                    .ok()
                    .map(|s| s.doc().id)
            })
            .flatten();
        let mut map = Self {
            nodes,
            edges: Default::default(),
            raw: edges,
            shown: Default::default(),
            centres: vec![],
            incoming: 1,
            outgoing: 1,
            hide_days: false,
            limited: false,
            conflict: false,
            current,
            linked: false,
            query: String::new(),
            hits: vec![],
            index: None,
            hover: None,
            zoom: 1.,
            pan: (0., 0.),
            drag: None,
        };
        map.rebuild();
        map
    }
    fn visible(&self, n: &Node) -> bool {
        self.shown.contains(&n.id)
    }
    fn rebuild(&mut self) {
        let visible = |i: usize| !self.hide_days || daily::parse(&self.nodes[i].title).is_none();
        let mut incoming = vec![vec![]; self.nodes.len()];
        let mut outgoing = incoming.clone();
        for &(i, j) in &self.raw {
            if (visible(i) || self.centres.contains(&i))
                && (visible(j) || self.centres.contains(&j))
            {
                outgoing[i].push(j);
                incoming[j].push(i);
            }
        }
        let linked = |i: usize| !incoming[i].is_empty() || !outgoing[i].is_empty();
        self.conflict = self
            .centres
            .iter()
            .any(|&i| !visible(i) || (self.linked && !linked(i)));
        let mut distances = vec![u8::MAX; self.nodes.len()];
        if self.centres.is_empty() {
            for (i, dist) in distances.iter_mut().enumerate() {
                if visible(i) && (!self.linked || linked(i)) {
                    *dist = 0;
                }
            }
        } else {
            for (adj, limit) in [(&incoming, self.incoming), (&outgoing, self.outgoing)] {
                let mut queue = VecDeque::new();
                let mut seen = vec![false; self.nodes.len()];
                for &i in &self.centres {
                    queue.push_back((i, 0u8));
                    seen[i] = true;
                }
                while let Some((i, d)) = queue.pop_front() {
                    distances[i] = distances[i].min(d);
                    if d < limit {
                        for &next in &adj[i] {
                            if !seen[next] {
                                seen[next] = true;
                                queue.push_back((next, d + 1));
                            }
                        }
                    }
                }
            }
        }
        let mut order = distances
            .into_iter()
            .enumerate()
            .filter(|(_, d)| *d != u8::MAX)
            .map(|(i, d)| (d, self.nodes[i].id))
            .collect::<Vec<_>>();
        order.sort_unstable();
        self.shown = order.iter().take(500).map(|&(_, id)| id).collect();
        let mut edges = self
            .raw
            .iter()
            .copied()
            .filter(|&(i, j)| self.visible(&self.nodes[i]) && self.visible(&self.nodes[j]))
            .collect::<Vec<_>>();
        edges.sort_unstable_by_key(|&(i, j)| (self.nodes[i].id, self.nodes[j].id));
        self.limited = order.len() > 500 || edges.len() > 2000;
        self.edges = edges.into_iter().take(2000).collect();
        self.filter(self.query.clone());
    }
    fn filter(&mut self, q: String) {
        self.query = q;
        self.hits = self
            .nodes
            .iter()
            .enumerate()
            .filter(|(_, n)| self.visible(n) && n.title.to_lowercase().contains(&self.query))
            .map(|(i, _)| i)
            .collect();
        self.index = (!self.query.is_empty() && !self.hits.is_empty()).then_some(0);
        self.reset();
    }
    // A second center may be disconnected, filtered, or beyond the
    // rendered cap. Exact ID/title search can still select it.
    fn pin_candidate(&self) -> Option<usize> {
        if self.selected().is_some() || self.query.is_empty() {
            return self.selected();
        }
        let mut exact = self
            .nodes
            .iter()
            .enumerate()
            .filter(|(_, n)| {
                n.id.to_string().to_ascii_lowercase() == self.query
                    || n.title.to_lowercase() == self.query
            })
            .map(|(i, _)| i);
        if let Some(i) = exact.next()
            && exact.next().is_none()
        {
            return Some(i);
        }
        None
    }
    fn selected(&self) -> Option<usize> {
        self.index.and_then(|i| self.hits.get(i).copied())
    }
    fn reset(&mut self) {
        self.zoom = 1.;
        self.pan = (0., 0.);
        self.hover = None;
        self.drag = None;
    }
    fn next(&mut self, forward: bool) {
        let n = self.hits.len();
        if n > 0 {
            self.index = Some(match self.index {
                None if forward => 0,
                None => n - 1,
                Some(i) => (i + if forward { 1 } else { n - 1 }) % n,
            });
            self.reset();
        }
    }
    fn scale(&mut self, factor: f32, x: f32, y: f32) {
        let zoom = (self.zoom * factor).clamp(0.18, 64.);
        let r = zoom / self.zoom;
        self.pan = (x + (self.pan.0 - x) * r, y + (self.pan.1 - y) * r);
        self.zoom = zoom;
    }
}

// Ring k has 6k evenly spaced slots. Elliptical spacing accounts for horizontal titles.
fn slot(i: usize) -> (f32, f32) {
    if i == 0 {
        return (0., 0.);
    }
    let k = (((12. * i as f64 - 3.).sqrt() + 3.) / 6.).floor() as usize;
    let offset = i - 1 - 3 * k * (k - 1);
    let angle = std::f32::consts::TAU * offset as f32 / (6 * k) as f32
        + if k.is_multiple_of(2) { 0.15 } else { 0. };
    (angle.cos() * k as f32 * 170., angle.sin() * k as f32 * 108.)
}

impl Desktop {
    pub(crate) fn show_graph(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let map = Map::build(self);
        self.show_filter("Find a page", cx);
        let f = self.field.as_mut().unwrap();
        f.overview = Some(map);
        cx.observe_in(&f.view, w, |h, v, _, cx| {
            let Some(map) = h
                .field
                .as_mut()
                .filter(|f| f.view == v)
                .and_then(|f| f.overview.as_mut())
            else {
                return;
            };
            let query = v
                .read(cx)
                .document()
                .blocks()
                .first()
                .map(text)
                .unwrap_or_default()
                .trim()
                .to_lowercase();
            if map.query != query {
                map.filter(query);
                cx.notify();
            }
        })
        .detach();
    }
    fn map_mut(&mut self) -> Option<&mut Map> {
        self.field.as_mut()?.overview.as_mut()
    }
    pub(crate) fn graph_action(
        &mut self,
        op: Op,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<()> {
        let f = self.field.as_mut().ok_or(Error::Missing)?;
        if f.view
            .update(cx, |v, c| v.marked_text_range(w, c))
            .is_some()
        {
            return Err(Error::Composing);
        }
        let map = f.overview.as_mut().ok_or(Error::Stale)?;
        match op {
            Op::Cancel | Op::Overview => self.field = None,
            Op::Graph(Action::Next(dir)) => map.next(dir),
            Op::Graph(Action::Zoom(z)) => map.scale(z, 0., 0.),
            Op::Graph(Action::Fit) => {
                if map.query.is_empty() {
                    map.index = None;
                }
                map.reset();
            }
            Op::Graph(Action::Linked) => {
                map.linked = !map.linked;
                map.rebuild();
            }
            Op::Graph(Action::HideDays) => {
                map.hide_days = !map.hide_days;
                map.rebuild();
            }
            Op::Graph(Action::Local) => {
                if let Some(i) = map.nodes.iter().position(|n| Some(n.id) == map.current) {
                    map.centres = vec![i];
                    map.rebuild();
                }
            }
            Op::Graph(Action::Pin) => {
                if let Some(i) = map.pin_candidate() {
                    if map.centres.contains(&i) {
                        map.centres.retain(|&k| k != i);
                    } else {
                        map.centres.truncate(1);
                        map.centres.push(i);
                    }
                    map.rebuild();
                }
            }
            Op::Graph(Action::All) => {
                map.centres.clear();
                map.hide_days = false;
                map.linked = false;
                map.incoming = 1;
                map.outgoing = 1;
                map.rebuild();
            }
            Op::Graph(Action::Depth(input)) => {
                let d = if input {
                    &mut map.incoming
                } else {
                    &mut map.outgoing
                };
                *d = (*d + 1) % 6;
                map.rebuild();
            }
            Op::Graph(Action::Open(_)) | Op::Apply | Op::Enter => {
                let id = if let Op::Graph(Action::Open(id)) = op {
                    id
                } else if let Some(i) = map.selected() {
                    map.nodes[i].id
                } else {
                    return Ok(());
                };
                if !map.shown.contains(&id) {
                    return Err(Error::Stale);
                }
                if !map.centres.is_empty() && map.current.is_some() {
                    self.field = None;
                    return self.jump(Target::page(id), cx);
                }
                let i = self
                    .tabs
                    .iter()
                    .position(|t| {
                        self.workspace
                            .session(t[0].id)
                            .is_ok_and(|s| s.doc().id == id)
                    })
                    .ok_or(Error::Missing)?;
                self.field = None;
                self.calendar.visible = false;
                return self.run(Op::Show(i), w, cx);
            }
            _ => return Err(Error::Stale),
        }
        Ok(())
    }
}

const HEADER: f32 = 58.;
const FOOTER: f32 = 44.;
impl Map {
    fn header(
        &self,
        width: f32,
        view: &Entity<RichDocumentView>,
        cx: &Context<Desktop>,
    ) -> impl IntoElement + use<> {
        div()
            .id("map-header")
            .flex_none()
            .h(px(HEADER))
            .flex()
            .items_center()
            .px_3()
            .gap_2()
            .overflow_x_scroll()
            .border_b_1()
            .border_color(rgb(0xe0e7eb))
            .child(button("‹ Back", Op::Cancel, false, cx))
            .when(width > 720., |s| {
                s.child(
                    div()
                        .flex_none()
                        .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                        .child("Graph Overview"),
                )
            })
            .child(div().flex_1())
            .child(
                div()
                    .w(px(if width > 720. { 212. } else { 130. }))
                    .h(px(32.))
                    .flex_none()
                    .rounded_full()
                    .border_1()
                    .border_color(rgb(0xc3d0da))
                    .flex()
                    .items_center()
                    .px_2()
                    .child(
                        div().flex_1().min_w_0().h(px(27.)).child(
                            gpui_kit::base::FocusableExt::focus_ring(RichEditor::new(view), false)
                                .size_full(),
                        ),
                    )
                    .when(!self.query.is_empty(), |s| {
                        s.child(div().text_xs().child(format!(
                            "{}/{}",
                            self.index.map_or(0, |i| i + 1),
                            self.hits.len()
                        )))
                    }),
            )
            .child(button(
                "Linked only",
                Op::Graph(Action::Linked),
                self.linked,
                cx,
            ))
            .child(button("−", Op::Graph(Action::Zoom(0.8)), false, cx))
            .child(button("+", Op::Graph(Action::Zoom(1.25)), false, cx))
            .child(button("Reset", Op::Graph(Action::Fit), false, cx))
            .child(button(
                "Hide daily notes",
                Op::Graph(Action::HideDays),
                self.hide_days,
                cx,
            ))
            .when(self.current.is_some(), |s| {
                s.child(button("Local graph", Op::Graph(Action::Local), false, cx))
            })
            .when_some(self.pin_candidate(), |s, i| {
                s.child(button(
                    format!(
                        "{} center · {}",
                        if self.centres.contains(&i) {
                            "Remove"
                        } else {
                            "Set"
                        },
                        self.nodes[i].title.chars().take(22).collect::<String>()
                    ),
                    Op::Graph(Action::Pin),
                    false,
                    cx,
                ))
            })
            .when(!self.centres.is_empty(), |s| {
                s.child(button(
                    format!("In {}", self.incoming),
                    Op::Graph(Action::Depth(true)),
                    false,
                    cx,
                ))
                .child(button(
                    format!("Out {}", self.outgoing),
                    Op::Graph(Action::Depth(false)),
                    false,
                    cx,
                ))
            })
            .child(button("All nodes", Op::Graph(Action::All), false, cx))
    }
    fn surface(
        width: f32,
        height: f32,
        cx: &Context<Desktop>,
    ) -> gpui_kit::Stateful<gpui_kit::Div> {
        div()
            .id("page-map")
            .relative()
            .flex_1()
            .min_h_0()
            .overflow_hidden()
            .bg(rgb(0xffffff))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|h, e: &gpui_kit::MouseDownEvent, _, _| {
                    if let Some(m) = h.map_mut() {
                        m.drag = Some(e.position)
                    }
                }),
            )
            .on_mouse_move(cx.listener(|h, e: &gpui_kit::MouseMoveEvent, _, c| {
                let Some(m) = h.map_mut() else { return };
                if e.pressed_button != Some(MouseButton::Left) {
                    m.drag = None;
                    return;
                }
                if let Some(last) = m.drag {
                    m.pan.0 += f32::from(e.position.x - last.x);
                    m.pan.1 += f32::from(e.position.y - last.y);
                    m.drag = Some(e.position);
                    c.notify()
                }
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|h, _, _, _| {
                    if let Some(m) = h.map_mut() {
                        m.drag = None
                    }
                }),
            )
            .on_mouse_up_out(
                MouseButton::Left,
                cx.listener(|h, _, _, _| {
                    if let Some(m) = h.map_mut() {
                        m.drag = None
                    }
                }),
            )
            .on_scroll(cx.listener(move |h, e: &gpui_kit::ScrollEvent, _, c| {
                if let Some(m) = h.map_mut() {
                    let dy = f32::from(e.delta.pixel_delta(px(18.)).y);
                    m.scale(
                        (dy * 0.005).clamp(-0.45, 0.45).exp(),
                        f32::from(e.position.x) - width / 2.,
                        f32::from(e.position.y) - HEADER - height / 2.,
                    );
                    c.notify()
                }
            }))
    }
    pub(super) fn render(
        &self,
        view: &Entity<RichDocumentView>,
        w: &Window,
        cx: &Context<Desktop>,
    ) -> gpui_kit::Div {
        let width = f32::from(w.viewport_size().width);
        let height = (f32::from(w.viewport_size().height) - HEADER - FOOTER).max(1.);
        let (mut left, mut right, mut top, mut bottom) = (0_f32, 0_f32, 0_f32, 0_f32);
        let mut count = 0;
        for n in self.nodes.iter().filter(|n| self.visible(n)) {
            if count == 0 {
                left = n.x;
                right = n.x;
                top = n.y;
                bottom = n.y;
            }
            left = left.min(n.x);
            right = right.max(n.x);
            top = top.min(n.y);
            bottom = bottom.max(n.y);
            count += 1;
        }
        let focus = self.selected();
        let hot = self.hover.or(focus);
        let (mx, my, fit) = if let Some(i) = focus {
            (self.nodes[i].x, self.nodes[i].y, 1.)
        } else {
            (
                (left + right) / 2.,
                (top + bottom) / 2.,
                ((width - 148.).max(40.) / (right - left).max(1.))
                    .min((height - 112.).max(30.) / (bottom - top).max(1.))
                    .min(1.45),
            )
        };
        let scale = fit * self.zoom;
        let xy: Vec<_> = self
            .nodes
            .iter()
            .map(|n| {
                (
                    width / 2. + self.pan.0 + (n.x - mx) * scale,
                    height / 2. + self.pan.1 + (n.y - my) * scale,
                )
            })
            .collect();
        let radius = |i: usize| {
            (6. + (self.nodes[i].degree() as f32).sqrt().min(8.) * 1.7) * scale.clamp(0.34, 1.15)
        };
        let mut paths = [PathBuilder::stroke(px(1.1)), PathBuilder::stroke(px(1.8))];
        for &(i, j) in &self.edges {
            let (x, y) = xy[i];
            let (u, v) = xy[j];
            if x.max(u) < 0. || x.min(u) > width || y.max(v) < 0. || y.min(v) > height {
                continue;
            }
            let dist = (x - u).hypot(y - v).max(0.01);
            let (dx, dy) = ((u - x) / dist, (v - y) / dist);
            let path = &mut paths[usize::from(hot == Some(i) || hot == Some(j))];
            let p = |x, y| point(px(x), px(y + HEADER));
            let a = u - dx * (radius(j) + 3.);
            let b = v - dy * (radius(j) + 3.);
            if dist < radius(i) + radius(j) + 5. {
                continue;
            }
            path.move_to(p(x + dx * radius(i), y + dy * radius(i)));
            path.line_to(p(a, b));
            if dist > 34. {
                path.move_to(p(a - 7. * dx - 3. * dy, b - 7. * dy + 3. * dx));
                path.line_to(p(a, b));
                path.line_to(p(a - 7. * dx + 3. * dy, b - 7. * dy - 3. * dx));
            }
        }
        let mut plot = Self::surface(width, height, cx).child(
            canvas(
                |_, _, _| (),
                move |_, _, w, _| {
                    for (path, color) in paths
                        .into_iter()
                        .zip([if hot.is_some() { 0xe3ebef } else { 0xb2c4d0 }, 0x2786ba])
                    {
                        if let Ok(line) = path.build() {
                            w.paint_path(line, rgb(color));
                        }
                    }
                },
            )
            .absolute()
            .size_full(),
        );
        for (i, n) in self.nodes.iter().enumerate() {
            let (x, y) = xy[i];
            if !self.visible(n) || x < -76. || x > width + 76. || y < -44. || y > height + 18. {
                continue;
            }
            let related =
                hot.is_some_and(|k| self.edges.contains(&(i, k)) || self.edges.contains(&(k, i)));
            let active = hot == Some(i);
            let matched = !self.query.is_empty() && self.hits.binary_search(&i).is_ok();
            let color = if active {
                0x14699b
            } else if related || matched {
                0x358dc0
            } else if hot.is_some() {
                0xb6c7d1
            } else if self.centres.contains(&i) || Some(n.id) == self.current {
                0x219878
            } else if n.degree() == 0 {
                0x93aaba
            } else {
                0x446b86
            };
            let r = radius(i);
            let title = scale > 0.73 || active;
            let span = if title {
                (144. * scale).clamp(90., 148.)
            } else {
                2. * r + 4.
            };
            let id = n.id;
            let node = div().id(("graph-node", i));
            #[cfg(test)]
            let node = node.debug_selector(move || format!("graph-node-{i}"));
            plot = plot.child(
                node.absolute()
                    .left(px(x - span / 2.))
                    .top(px(y - r))
                    .w(px(span))
                    .flex()
                    .flex_col()
                    .items_center()
                    .cursor_pointer()
                    .on_mouse_down(MouseButton::Left, |_, w, c| {
                        w.prevent_default();
                        c.stop_propagation()
                    })
                    .on_hover(cx.listener(move |h, over: &bool, _, c| {
                        if let Some(m) = h.map_mut()
                            && m.drag.is_none()
                        {
                            if *over {
                                m.hover = Some(i)
                            } else if m.hover == Some(i) {
                                m.hover = None
                            }
                            c.notify()
                        }
                    }))
                    .on_click(
                        cx.listener(move |h, _, w, c| h.act(Op::Graph(Action::Open(id)), w, c)),
                    )
                    .child(div().size(px(2. * r)).rounded_full().bg(rgb(color)))
                    .when(title, |s| {
                        s.child(
                            div()
                                .max_w_full()
                                .truncate()
                                .mt_1()
                                .px_1()
                                .rounded_sm()
                                .bg(rgb(0xffffff))
                                .text_size(px(13.))
                                .text_color(rgb(if active || related {
                                    0x125883
                                } else {
                                    0x384f60
                                }))
                                .child(n.title.clone()),
                        )
                    }),
            );
        }
        if count == 0 {
            plot = plot.child(
                div()
                    .size_full()
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_color(rgb(0x60788c))
                    .child(if self.nodes.is_empty() {
                        "Write your first note to see it here."
                    } else {
                        "No links yet. Turn off Linked only to show all pages."
                    }),
            );
        }
        let detail = if !self.query.is_empty() && focus.is_none() {
            "No matching pages".to_owned()
        } else if let Some(i) = hot {
            let n = &self.nodes[i];
            format!(
                "{}   ·   {} {}   /   {} {}",
                n.title, n.incoming, "incoming", n.outgoing, "outgoing"
            )
        } else {
            "Drag to pan, scroll to zoom, click a node to open its page".into()
        };
        let detail = format!(
            "{}{}{}{}",
            if self.limited {
                "Limit reached · Narrow the graph. "
            } else {
                ""
            },
            if self.conflict {
                "Center kept despite filter. "
            } else {
                ""
            },
            if self.centres.is_empty() {
                String::new()
            } else {
                format!(
                    "Centers: {} · ",
                    self.centres
                        .iter()
                        .map(|&i| self.nodes[i].title.clone())
                        .collect::<Vec<_>>()
                        .join(", ")
                )
            },
            detail
        );
        let header = self.header(width, view, cx);
        div()
            .size_full()
            .flex()
            .flex_col()
            .bg(rgb(0xffffff))
            .text_color(rgb(0x263e51))
            .capture_key_down(cx.listener(Desktop::key))
            .capture_action(cx.listener(|h, _: &gpui_rich::gpui::view::MoveDown, w, c| {
                c.stop_propagation();
                h.act(Op::Graph(Action::Next(true)), w, c)
            }))
            .capture_action(cx.listener(|h, _: &gpui_rich::gpui::view::MoveUp, w, c| {
                c.stop_propagation();
                h.act(Op::Graph(Action::Next(false)), w, c)
            }))
            .child(header)
            .child(plot)
            .child(
                div()
                    .flex_none()
                    .flex()
                    .items_center()
                    .gap_4()
                    .px_4()
                    .h(px(FOOTER))
                    .bg(rgb(0xf5f8fa))
                    .text_sm()
                    .text_color(rgb(0x526b7e))
                    .child(div().flex_none().child(format!(
                        "{} {}   ·   {} {}",
                        count,
                        "pages",
                        self.edges.len(),
                        "links"
                    )))
                    .child(div().flex_1().min_w_0().truncate().child(detail)),
            )
    }
}

#[cfg(test)]
impl Map {
    pub(crate) fn counts(&self) -> (usize, usize) {
        (
            self.nodes.iter().filter(|n| self.visible(n)).count(),
            self.edges.len(),
        )
    }
}

#[test]
fn layout_rings_are_finite_and_distinct() {
    let mut occupied = BTreeSet::new();
    for i in 0..10000 {
        let (x, y) = slot(i);
        assert!(x.is_finite() && y.is_finite());
        assert!(occupied.insert((x.round() as i32, y.round() as i32)));
    }
}

#[test]
fn local_graph_v3_and_limits() {
    let id = |i: usize| {
        let mut key = [0; 12];
        key[0] = (i % 64) as u8;
        key[1] = (i / 64) as u8;
        Id::encode(key)
    };
    let node = |i| Node {
        id: id(i),
        title: if i == 3 {
            "Daily · 2027-01-01".into()
        } else {
            format!("Page {i}")
        },
        x: i as f32,
        y: 0.,
        incoming: 0,
        outgoing: 0,
    };
    let mut m = Map {
        nodes: (0..5).map(node).collect(),
        raw: BTreeSet::from([(0, 1), (1, 2), (2, 0), (3, 0)]),
        edges: Default::default(),
        current: Some(id(0)),
        linked: false,
        shown: Default::default(),
        centres: vec![0],
        incoming: 1,
        outgoing: 0,
        hide_days: false,
        limited: false,
        conflict: false,
        query: String::new(),
        hits: vec![],
        index: None,
        hover: None,
        zoom: 1.,
        pan: (0., 0.),
        drag: None,
    };
    m.rebuild();
    assert_eq!(m.shown, BTreeSet::from([id(0), id(2), id(3)]));
    m.hide_days = true;
    m.rebuild();
    assert_eq!(m.shown, BTreeSet::from([id(0), id(2)]));
    m.incoming = 0;
    m.outgoing = 2;
    m.rebuild();
    assert_eq!(m.shown, BTreeSet::from([id(0), id(1), id(2)]));
    assert_eq!(m.edges.len(), 3);
    m.filter("page 4".into());
    assert_eq!(m.pin_candidate(), Some(4));
    m.filter("ge 4".into());
    assert_eq!(m.pin_candidate(), None);
    let original = m.nodes[0].title.clone();
    m.nodes[0].title = "Page 4 extras".into();
    m.filter("page 4".into());
    assert_eq!(m.pin_candidate(), Some(0));
    m.nodes[0].title = original;
    m.filter("page 4".into());
    m.centres.push(4);
    m.outgoing = 0;
    m.linked = true;
    m.rebuild();
    assert!(m.conflict);
    assert_eq!(m.shown, BTreeSet::from([id(0), id(4)]));
    assert!(m.edges.is_empty());
    m.centres = vec![3];
    m.rebuild();
    assert_eq!(m.shown, BTreeSet::from([id(3)]));
    assert!(m.conflict);
    m.centres = vec![504];
    m.nodes = (0..505).map(node).collect();
    m.hide_days = false;
    m.raw = (0..505)
        .flat_map(|i| (1..8).map(move |k| (i, (i + k) % 505)))
        .collect();
    m.rebuild();
    assert_eq!(m.shown, BTreeSet::from([id(504)]));
    m.centres.clear();
    m.rebuild();
    assert!(m.limited);
    assert_eq!(m.counts(), (500, 2000));
    assert_eq!(
        m.shown,
        (0..505)
            .map(id)
            .collect::<BTreeSet<_>>()
            .into_iter()
            .take(500)
            .collect()
    );
    assert!(
        m.edges
            .iter()
            .all(|&(i, j)| m.shown.contains(&id(i)) && m.shown.contains(&id(j)))
    );
    m.scale(1.25, 10., 10.);
    assert!(m.zoom > 1.);
}
