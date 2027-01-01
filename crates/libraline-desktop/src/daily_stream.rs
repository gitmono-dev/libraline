//! One vertical coordinate space. Date keys are cheap (all sessions already
//! exist); only the neighbourhood of the viewport builds editor elements.
use super::*;
use chrono::NaiveDate as Day;
use daily::Key;
use gpui_kit::{InteractiveElement, ParentElement, Styled, div, px, rgb};
use gpui_rich::gpui::view::ViewState;
use std::collections::BTreeMap;

const BATCH: usize = 14;
const HEADER: f32 = 113.;
fn date_label(day: Day) -> String {
    use chrono::Datelike;
    let suffix = match day.day() {
        1 | 21 | 31 => "st",
        2 | 22 => "nd",
        3 | 23 => "rd",
        _ => "th",
    };
    format!(
        "{} {}{}, {}",
        day.format("%B"),
        day.day(),
        suffix,
        day.year()
    )
}
const HINT: &str = "Click here to start writing. Type '/' to see commands.";

const TAIL: f32 = 32.;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Request {
    origin: Key,
    serial: u64,
    newer: bool,
    cursor: Day,
}

#[derive(Default)]
pub struct Flow {
    origin: Option<Key>,
    pub top: Option<Day>,
    pub offset: f32,
    pub port: f32,
    pub hidden: bool,
    pub reading: bool,
    caret: f32,
    pub mounted: usize,
    // The preloaded date range includes offscreen editors. Record the actual
    // intersection with the stream for actions that outlive a paint.
    pub editor_clips: Vec<(gpui_kit::EntityId, gpui_kit::Bounds<gpui_kit::Pixels>)>,
    range: Option<(Day, Day)>,
    serial: u64,
    waiting: Option<Request>,
    pub failed: bool,
    anchor: Option<(Id, ViewId, projection::Bookmark)>,
}

#[derive(Clone, Copy)]
struct Row {
    day: Day,
    doc: Option<(usize, Id)>,
    height: f32,
    minimum: f32,
}
impl Row {
    fn extent(self) -> f32 {
        (HEADER + self.height + TAIL).max(self.minimum)
    }
}

impl Flow {
    pub fn reset(&mut self, key: Key) {
        *self = Self {
            origin: Some(key),
            top: Some(key.1),
            serial: self.serial + 1,
            ..Default::default()
        };
    }
    fn request(&mut self, newer: bool, cursor: Day) -> Request {
        self.serial += 1;
        let r = Request {
            origin: self.origin.unwrap(),
            serial: self.serial,
            newer,
            cursor,
        };
        self.waiting = Some(r);
        r
    }
    fn accept(&mut self, r: Request, result: Result<Day>) {
        if self.waiting != Some(r) || self.origin != Some(r.origin) {
            return;
        }
        self.waiting = None;
        let Ok(end) = result else {
            self.failed = true;
            return;
        };
        if (r.newer && end <= r.cursor) || (!r.newer && end >= r.cursor) {
            self.failed = true;
            return;
        }
        let range = self.range.get_or_insert((r.cursor, r.cursor));
        if r.newer {
            range.1 = end
        } else {
            range.0 = end
        }
        self.failed = false;
    }

    // Local in-memory index, no disk requests or outstanding worker to race.
    // Fetch a batch strictly past the edge. A changed edge (including a new
    // draft after an old end marker) is observed on the next layout.
    fn cover(&mut self, rows: &[Row], first: usize, last: usize) {
        if self.failed {
            return;
        }
        let top = self.top.unwrap();
        self.range.get_or_insert((top, top));
        loop {
            let (old, new) = self.range.unwrap();
            let low = rows.partition_point(|r| r.day > new);
            let high = rows.partition_point(|r| r.day >= old);
            if first < low {
                let req = self.request(true, new);
                self.accept(req, Ok(rows[low.saturating_sub(BATCH)].day));
            } else if last >= high && high < rows.len() {
                let req = self.request(false, old);
                self.accept(req, Ok(rows[(high + BATCH).min(rows.len()) - 1].day));
            } else {
                break;
            }
            if self.failed {
                break;
            }
        }
    }

    fn layout(&mut self, rows: &[Row]) -> Vec<(Row, f32)> {
        let port = self.port;
        let mut index = rows
            .iter()
            .position(|r| Some(r.day) == self.top)
            .unwrap_or_default();
        while self.offset < 0. && index > 0 {
            index -= 1;
            self.offset += rows[index].extent();
        }
        self.offset = self.offset.max(0.);
        while index + 1 < rows.len() && self.offset >= rows[index].extent() {
            self.offset -= rows[index].extent();
            index += 1;
        }
        // At the end allow the last date to land at the top.
        if index + 1 == rows.len() {
            self.offset = self.offset.min((rows[index].extent() - port + 48.).max(0.));
        }
        self.top = Some(rows[index].day);
        let mut first = index;
        let mut y = -self.offset;
        while y > -2. * port && first > 0 {
            first -= 1;
            y -= rows[first].extent();
        }
        let mut last = first;
        let mut out = vec![];
        while last < rows.len() && y < 3. * port {
            let row = rows[last];
            out.push((row, y));
            y += row.extent();
            last += 1;
        }
        self.cover(rows, first, last.saturating_sub(1));
        out.retain(|(r, _)| self.range.is_some_and(|(a, b)| r.day >= a && r.day <= b));
        out
    }
}

impl Desktop {
    pub fn scroll_days(&mut self, delta: f32, cx: &mut Context<Self>) {
        if self.daily.confirm.is_some()
            || self.bullet_menu.is_some()
            || !delta.is_finite()
            || self.daily.current.is_none()
            || self.field.is_some()
            || self.nav.is_some()
        {
            return;
        }
        self.daily.engaged = true;
        let f = self.daily.flow.get_mut();
        f.reading = true;
        f.offset += delta;
        f.anchor = None;
        cx.notify()
    }
    pub fn jump_day_focus(&mut self, cx: &mut Context<Self>) {
        if let Some(key) = self.daily.current {
            let flow = self.daily.flow.get_mut();
            let y = flow.caret;
            let port = flow.port;
            flow.reset(key);
            flow.port = port;
            flow.offset = (y - port * 0.45).max(0.);
            cx.notify()
        }
    }
    fn day_rows(&self, key: Key, height: f32, cx: &Context<Self>) -> Vec<Row> {
        // Preserve a visible target on the following day in short windows.
        let minimum = |day| {
            if day == self.calendar.today {
                (height - 290.).clamp(270., 597.)
            } else {
                270.
            }
        };
        let mut days: BTreeMap<Day, Row> = BTreeMap::new();
        let end = self
            .calendar
            .today
            .max(key.1)
            .max(self.daily.flow.borrow().origin.unwrap_or(key).1);
        for (i, tab) in self.tabs.iter().enumerate() {
            let p = &tab[0];
            let Ok(s) = self.workspace.session(p.id) else {
                continue;
            };
            let d = s.doc();
            let Some(day) = daily::parse(d.title.trim()).filter(|d| *d <= end) else {
                continue;
            };
            if let Some(old) = days.get_mut(&day) {
                old.height = if old.doc.take().is_some() {
                    120.
                } else {
                    old.height + 40.
                };
                continue;
            }
            if d.title.trim() != d.title
                || (self.daily.bound != Some(d.id)
                    && (self.disk.uncertain.contains(&d.id)
                        || (self.disk.pending.contains_key(&d.id)
                            && self.disk.automatic != Some(d.id))))
                || (day == key.1 && self.daily.bound.is_none())
            {
                days.insert(
                    day,
                    Row {
                        minimum: minimum(day),
                        day,
                        doc: None,
                        height: 80.,
                    },
                );
                continue;
            }
            let natural = p.view.read(cx).query(ViewState).total_height_px;
            let height = if natural > 0. {
                natural.ceil()
            } else {
                p.map.rows.len() as f32 * 28.
            };
            days.insert(
                day,
                Row {
                    minimum: minimum(day),
                    day,
                    doc: Some((i, d.id)),
                    height: height.max(32.) + 8.,
                },
            );
        }
        // Give a new graph the same writing targets as a populated stream.
        // These dates are virtual and do not enter the store or search.
        let today = self.calendar.today;
        let mut visible_days = vec![today, key.1];
        if !days.keys().any(|d| *d < today) {
            visible_days
                .extend((1..=2).filter_map(|n| today.checked_sub_days(chrono::Days::new(n))));
        }
        for day in visible_days {
            days.entry(day).or_insert(Row {
                minimum: minimum(day),
                day,
                doc: None,
                height: 60.,
            });
        }
        days.into_values().rev().collect()
    }

    fn activate_row(
        &mut self,
        key: Key,
        doc: Option<Id>,
        row_y: f32,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.daily.current.is_none()
            || self.daily.composing
            || self.daily.confirm.is_some()
            || self.active().marked
            || self.field.is_some()
            || self.disk.confirm.is_some()
            || self.nav.is_some()
        {
            return;
        }
        let Ok(page) = self.resolve_day(key) else {
            return;
        };
        let matches = match (page, doc) {
            (daily::Page::One(a), Some(b)) => a == b,
            (daily::Page::Empty, None) => true,
            _ => self.daily.current == Some(key) && self.daily.bound == doc && doc.is_some(),
        };
        if !matches {
            self.status = "Date changed or save pending. Locate the day again.".into();
            self.focus(w, cx);
            cx.notify();
            return;
        }
        if self.daily.current != Some(key) {
            let flow = std::mem::take(self.daily.flow.get_mut());
            let result = self.open_day(key, w, cx);
            *self.daily.flow.get_mut() = flow;
            if result.is_err() {
                self.focus(w, cx);
                return;
            }
            self.menu = None;
            // An unused date may disappear above this row. Keep the clicked
            // body under the pointer while layout walks back to the new top.
            let f = self.daily.flow.get_mut();
            f.top = Some(key.1);
            f.offset = -row_y;
            f.anchor = None;
            f.caret = 0.;
        }
        self.daily.engaged = true;
        self.daily.flow.get_mut().reading = false;
        self.daily.flow.get_mut().hidden = false;
        self.focus(w, cx);
        cx.notify();
    }

    pub fn stream(
        &self,
        key: Key,
        width: f32,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> gpui_kit::Div {
        let rows = self.day_rows(key, w.viewport_size().height.into(), cx);
        let mut f = self.daily.flow.borrow_mut();
        if f.origin.is_none() {
            f.reset(key)
        }
        if f.port <= 0. {
            f.port = (f32::from(w.viewport_size().height) - 120.).max(100.);
        }
        let port = f.port;
        if let Some((doc, view, mark)) = &f.anchor
            && let Some((i, found)) = rows
                .iter()
                .find(|r| Some(r.day) == f.top)
                .and_then(|r| r.doc)
            && found == *doc
            && self.tabs[i][0].id == *view
        {
            let p = &self.tabs[i][0];
            if let Some((block, offset)) = mark.resolve(&p.map) {
                if let Some(pos) = p.map.position(p.view.read(cx), block, offset) {
                    f.offset = HEADER + pos;
                }
            } else {
                f.offset = 0.;
                f.anchor = None;
            }
        }
        let visible = f.layout(&rows);
        let locked = self.daily.confirm.is_some()
            || self.daily.composing
            || self.active().marked
            || self.field.is_some()
            || self.disk.confirm.is_some()
            || self.nav.is_some();
        let mut stack = div()
            .relative()
            .flex_1()
            .min_h_0()
            .overflow_hidden()
            .w_full()
            .track_focus(&self.calendar.focus)
            .capture_action(cx.listener(|h, _: &gpui_rich::gpui::view::PageDown, _, c| {
                let step = h.daily.flow.borrow().port * 0.9;
                h.scroll_days(step, c);
                c.stop_propagation()
            }))
            .capture_action(cx.listener(|h, _: &gpui_rich::gpui::view::PageUp, _, c| {
                let step = h.daily.flow.borrow().port * 0.9;
                h.scroll_days(-step, c);
                c.stop_propagation()
            }))
            .on_scroll(cx.listener(|h, event: &gpui_kit::ScrollEvent, _, c| {
                let dy = match event.delta {
                    gpui_kit::ScrollDelta::Pixels(d) => f32::from(d.y),
                    gpui_kit::ScrollDelta::Lines(d) => d.y * 36.,
                };
                h.scroll_days(-dy, c);
                c.stop_propagation()
            }));
        #[cfg(test)]
        {
            stack = stack.debug_selector(|| "daily-stream".into());
        }
        let mut hidden = true;
        let mut mounted = 0;
        let mut check = vec![];
        let mut top_pane = None;
        let mut visible = visible;
        if locked
            && !visible.iter().any(|(r, _)| r.day == key.1)
            && let Some(r) = rows.iter().find(|r| r.day == key.1)
        {
            visible.push((*r, -r.extent() - port));
        }
        let inset = ((width - appearance::WIDTH) / 2.).max(0.) + appearance::inset(width);
        for (row, y) in visible {
            let day = self.daily.key(row.day);
            let active = day == key;
            let id = row.doc.map(|(_, id)| id);
            let top = y + HEADER;
            let in_view = top < port && top + row.height > 0.;
            if active && in_view {
                hidden = false;
            }
            let mut conflict = false;
            let mut heading = div()
                .absolute()
                .top(px(y + 36.))
                .left(px(inset))
                .right(px(inset))
                .child(
                    appearance::title()
                        .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                        .child(date_label(row.day)),
                );
            let mut note = String::new();
            let mut body = div()
                .absolute()
                .left(px(inset - 13.))
                .right(px(inset))
                .flex();
            let mut local = 0.;
            let mut size = row.height;
            if let Some((index, id)) = row.doc {
                let p = &self.tabs[index][0];
                let s = self.workspace.session(p.id).unwrap();
                if self.disk.uncertain.contains(&id) {
                    note.push_str("Pending confirmation");
                } else if self.disk.failed.contains(&id) && !self.disk.pending.contains_key(&id) {
                    note.push_str("Save failed · Retry with ⌘S");
                }
                // A long day has a moving editor viewport. The outer offset
                // alone drives the slice, including over nested rich text.
                size = size.min(port * 2.);
                local = (-top - port * 0.5).clamp(0., (row.height - size - 9.).max(0.));
                let view = &p.view;
                let state = view.read(cx).query(ViewState);
                if active && in_view {
                    let v = view.read(cx);
                    if let (Some(caret), Some(bounds)) = (
                        v.query(gpui_rich::gpui::view::CaretBounds),
                        v.query(gpui_rich::gpui::view::ViewportBounds),
                    ) {
                        let y = f32::from(caret.center().y - bounds.origin.y) + state.scroll_y;
                        if !f.reading || (0.0..port).contains(&(top + y)) {
                            f.caret = HEADER + y;
                        }
                        if f.reading && !(0.0..port).contains(&(top + y)) {
                            hidden = true;
                        }
                    } else if f.reading && row.height > port {
                        hidden = true;
                    }
                }
                if f.top == Some(row.day) && top <= 0. && in_view {
                    top_pane = Some((index, id, -top - local));
                }
                if (state.scroll_y - local).abs() > 0.5 {
                    view.update(cx, |v, c| projection::scroll_to(v, local, c));
                }
                check.push((view.clone(), row.height, local));
                body = body
                    .child(
                        gpui_kit::base::FocusableExt::focus_ring(RichEditor::new(view), false)
                            .size_full(),
                    )
                    .child(ui::outline(p, s.view(p.id).unwrap()));
                mounted += 1;
            } else if active && let Some(view) = &self.daily.blank {
                body = body.left(px(inset + 13.)).child(
                    gpui_kit::base::FocusableExt::focus_ring(RichEditor::new(view), false)
                        .size_full(),
                );
                if !self.daily.composing
                    && !self.field.as_ref().is_some_and(|f| f.palette.is_some())
                    && !self.daily.retained
                    && view
                        .read(cx)
                        .document()
                        .blocks()
                        .iter()
                        .all(|b| text(b).is_empty())
                {
                    body = body.child(
                        div()
                            .absolute()
                            .left(px(1.))
                            .top_0()
                            .text_sm()
                            .text_color(rgb(0xa6b8c4))
                            .child(HINT),
                    );
                }
                stack = stack.child(
                    div()
                        .absolute()
                        .left(px(inset - 2.5))
                        .top(px(top + 8.))
                        .size(px(5.))
                        .rounded_full()
                        .bg(rgb(0x394b59)),
                );
                mounted += 1;
            } else {
                match self.resolve_day(day) {
                    Ok(daily::Page::Empty) => {
                        body = body
                            .left(px(inset - 3.))
                            .text_sm()
                            .text_color(rgb(0xa6b8c4))
                            .cursor_pointer()
                            .child(div().w(px(16.)).text_color(rgb(0x394b59)).child("•"))
                            .child(HINT)
                    }
                    result => {
                        conflict = true;
                        let ids = match result {
                            Ok(daily::Page::Conflict(ids)) => ids,
                            Ok(daily::Page::One(id)) => vec![id],
                            _ => vec![],
                        };
                        note.push_str("Title conflict or save needs review");
                        body = body.flex_col();
                        for id in ids {
                            body = body.child(ui::button(
                                format!("Check original {id}"),
                                Op::Original(day, id),
                                false,
                                cx,
                            ));
                        }
                    }
                }
            }
            if !locked && !conflict {
                heading = heading.cursor_pointer().on_mouse_down(
                    gpui_kit::MouseButton::Left,
                    cx.listener(move |h, _, w, c| {
                        w.prevent_default();
                        c.stop_propagation();
                        h.act(Op::SingleDay(day, id), w, c)
                    }),
                );
            }
            if row.day != rows[0].day {
                stack = stack.child(
                    div()
                        .absolute()
                        .left(px(inset))
                        .right(px(inset))
                        .top(px(y - 30.))
                        .h(px(1.))
                        .bg(rgb(0x8395a1)),
                );
            }
            heading = heading.child(div().text_xs().text_color(rgb(0x536879)).child(note));
            body = body.top(px(top + local)).h(px(size));
            #[cfg(test)]
            {
                body = body.debug_selector(move || format!("daily-{}", day.1));
            }
            if locked
                && (self.daily.confirm.is_some()
                    || !active
                    || self.field.is_some()
                    || self.nav.is_some()
                    || self.disk.confirm.is_some())
            {
                body = body.child(div().absolute().inset_0().occlude());
            } else {
                if !conflict {
                    body = body.on_mouse_down(
                        gpui_kit::MouseButton::Left,
                        cx.listener(move |h, _, w, c| h.activate_row(day, id, y, w, c)),
                    );
                }
            }
            stack = stack.child(heading).child(body);
            if row.day == rows.last().unwrap().day {
                stack = stack.child(
                    div()
                        .absolute()
                        .top(px(y + row.extent() - TAIL))
                        .left(px(inset))
                        .text_sm()
                        .child("Start of history"),
                );
            }
        }
        let weak = cx.weak_entity();
        if let Some((i, doc, offset)) = top_pane {
            let expected = f.offset;
            let weak = weak.clone();
            stack = stack.child(
                gpui_kit::canvas(
                    |_, _, _| (),
                    move |_, _, _, c| {
                        let Some(host) = weak.upgrade() else { return };
                        let h = host.read(c);
                        if h.daily.current != Some(key) {
                            return;
                        }
                        let p = &h.tabs[i][0];
                        let mut flow = h.daily.flow.borrow_mut();
                        if flow.offset == expected
                            && flow.anchor.is_none()
                            && let Some(mark) = p.map.stream_mark(p.view.read(c), offset)
                        {
                            flow.anchor = Some((doc, p.id, mark));
                        }
                    },
                )
                .absolute()
                .inset_0(),
            );
        } else {
            f.anchor = None;
        }
        f.mounted = mounted;
        if f.hidden && f.reading {
            hidden = true;
        }
        f.hidden = hidden;
        if !locked
            && hidden
            && ui::focused_control(w, cx).is_none()
            && !self.calendar.focus.is_focused(w)
        {
            w.focus(&self.calendar.focus, cx);
        }
        stack = stack.child(
            gpui_kit::canvas(
                |_, _, _| (),
                move |b, _, _w, c| {
                    let height = f32::from(b.size.height);
                    let mut follow = None;
                    let mut missing = false;
                    if let Some(host) = weak.upgrade() {
                        let h = host.read(c);
                        let mut f = h.daily.flow.borrow_mut();
                        f.editor_clips.clear();
                        for (view, _, _) in &check {
                            if let Some(bounds) =
                                view.read(c).query(gpui_rich::gpui::view::ViewportBounds)
                            {
                                f.editor_clips
                                    .push((view.entity_id(), b.intersect(&bounds)));
                            }
                        }
                        if h.daily.current == Some(key)
                            && h.daily.bound.is_some()
                            && !f.reading
                            && !f.hidden
                            && !locked
                        {
                            let v = h.active().view.read(c);
                            if let (Some(caret), Some(bounds)) = (
                                v.query(gpui_rich::gpui::view::CaretBounds),
                                v.query(gpui_rich::gpui::view::ViewportBounds),
                            ) {
                                let y = f32::from(caret.center().y - b.origin.y);
                                let target = HEADER
                                    + f32::from(caret.center().y - bounds.origin.y)
                                    + v.query(ViewState).scroll_y;
                                f.caret = target;
                                if height > 48. && (y < 0. || y >= height) {
                                    follow = Some((target - height * 0.55).max(0.));
                                }
                            } else if v.query(ViewState).total_height_px > height && height > 48. {
                                // Do not allow the next edit to land in an unmeasured block.
                                missing = true;
                            }
                        }
                    }
                    if missing
                        || follow.is_some()
                        || (height > 0. && (height - port).abs() > 0.5)
                        || check.iter().any(|(view, h, y)| {
                            let v = view.read(c).query(ViewState);
                            (v.total_height_px.ceil().max(32.) + 8. - h).abs() > 0.5
                                || (v.scroll_y - y).abs() > 1.
                        })
                    {
                        let weak = weak.clone();
                        c.defer(move |c| {
                            let _ = weak.update(c, |h, c| {
                                if h.daily.current == Some(key) {
                                    let f = h.daily.flow.get_mut();
                                    if missing {
                                        f.hidden = true;
                                        f.reading = true;
                                    }
                                    if let Some(y) = follow
                                        && !f.reading
                                    {
                                        f.top = Some(key.1);
                                        f.offset = y;
                                        f.anchor = None;
                                    }
                                    if height > 0. {
                                        h.daily.flow.get_mut().port = height;
                                    }
                                    c.notify()
                                }
                            });
                        });
                    }
                },
            )
            .absolute()
            .inset_0(),
        );
        stack
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn daily_stream_batches() {
        let start = Day::from_ymd_opt(2028, 12, 31).unwrap();
        let mut diary = daily::Daily::default();
        let rows: Vec<_> = (0..365)
            .map(|i| Row {
                minimum: 270.,
                day: start - chrono::Duration::days(i),
                doc: None,
                height: if i == 13 { 28000. } else { 280. },
            })
            .collect();
        let mut f = Flow::default();
        f.reset(diary.key(start));
        f.port = 680.;
        f.layout(&rows);
        let loaded = f.range;
        let cursor = loaded.unwrap().0;
        let stale = f.request(false, cursor);
        let req = f.request(false, cursor);
        f.accept(stale, Ok(rows[40].day));
        assert_eq!(f.range, loaded);
        f.accept(req, Err(Error::Stale));
        assert!(f.failed && f.range == loaded);
        f.accept(req, Ok(rows[40].day));
        assert!(f.failed && f.range == loaded);
        f.failed = false;
        let new = f.request(false, cursor);
        f.accept(new, Ok(rows[28].day));
        assert_eq!(f.range.unwrap().0, rows[28].day);
        let old = f.request(false, rows[28].day);
        diary.switched();
        f.reset(diary.key(rows[71].day));
        f.port = 680.;
        f.accept(old, Ok(rows[80].day));
        assert_eq!(f.range, None);
        f.offset = -1e6;
        for _ in 0..10 {
            let mut seen = std::collections::BTreeSet::new();
            loop {
                let visible = f.layout(&rows);
                for pair in visible.windows(2) {
                    assert_eq!(pair[0].0.day.pred_opt().unwrap(), pair[1].0.day);
                    assert!((pair[0].1 + pair[0].0.extent() - pair[1].1).abs() <= 2.);
                }
                seen.extend(visible.iter().map(|(r, _)| r.day));
                if f.top == Some(rows[364].day) {
                    break;
                }
                f.offset += 360.;
            }
            assert_eq!(seen.len(), 365);
            let serial = f.serial;
            f.layout(&rows);
            assert_eq!(f.serial, serial);
            while f.top != Some(start) || f.offset > 0. {
                f.offset -= 360.;
                f.layout(&rows);
            }
            assert_eq!(f.offset, 0.);
        }
        let mut more = rows.clone();
        more.insert(
            0,
            Row {
                minimum: 270.,
                day: start.succ_opt().unwrap(),
                doc: None,
                height: 60.,
            },
        );
        let shown = f.layout(&more);
        assert_eq!(shown[1].0.day, start);
        assert_eq!(shown[1].1, 0.);
        assert_eq!(shown[0].0.day, more[0].day);
    }
}
