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
            edges,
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
        map.filter(String::new());
        map
    }
    fn visible(&self, n: &Node) -> bool {
        !self.linked || n.degree() > 0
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
                map.filter(map.query.clone());
            }
            Op::Graph(Action::Open(_)) | Op::Apply | Op::Enter => {
                let id = if let Op::Graph(Action::Open(id)) = op {
                    id
                } else if let Some(i) = map.selected() {
                    map.nodes[i].id
                } else {
                    return Ok(());
                };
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
            .child(button("‹ 返回", Op::Cancel, false, cx))
            .when(width > 720., |s| {
                s.child(
                    div()
                        .flex_none()
                        .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                        .child(locale::label(cx, "Graph Overview")),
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
            } else if Some(n.id) == self.current {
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
                        locale::label(cx, "还没有页面。写下第一篇笔记后再来查看。")
                    } else {
                        locale::label(cx, "暂无跨页引用，点击 Linked only 显示所有页面。")
                    }),
            );
        }
        let detail = if !self.query.is_empty() && focus.is_none() {
            locale::label(cx, "未找到匹配页面").to_owned()
        } else if let Some(i) = hot {
            let n = &self.nodes[i];
            format!(
                "{}   ·   {} {}   /   {} {}",
                n.title,
                n.incoming,
                tr(cx, "incoming", "引入"),
                n.outgoing,
                tr(cx, "outgoing", "引出")
            )
        } else {
            locale::label(cx, "拖动画布平移，滚轮缩放，点击节点打开页面").into()
        };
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
                        tr(cx, "pages", "页"),
                        self.edges.len(),
                        tr(cx, "links", "条链接")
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
