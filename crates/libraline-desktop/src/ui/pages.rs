//! All Pages is a read-only projection. Quick switching stays on Shift-Command-B.
use super::*;
use libraline_core::graph::{Graph, Target};
use std::collections::{BTreeMap, BTreeSet};
use unicode_segmentation::UnicodeSegmentation;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Column {
    #[default]
    Title,
    Blocks,
    Links,
    Revision,
}
const COLUMNS: [(Column, &str); 4] = [
    (Column::Title, "Title"),
    (Column::Blocks, "Blocks"),
    (Column::Links, "Backlinks"),
    (Column::Revision, "Revision"),
];
struct Row {
    id: Id,
    title: String,
    summary: String,
    blocks: usize,
    links: usize,
    revision: u64,
}
#[derive(Default)]
pub(crate) struct Table {
    rows: Vec<Row>,
    pub(crate) visible: Vec<usize>,
    column: Column,
    reverse: bool,
}
impl Table {
    fn project<'a>(documents: impl Iterator<Item = &'a libraline_core::Document>) -> Self {
        let docs = documents.collect::<Vec<_>>();
        let graph = Graph::new(docs.iter().copied());
        let mut sources = BTreeMap::<Id, BTreeSet<(Id, Id)>>::new();
        for doc in &docs {
            for block in &doc.blocks {
                for span in &block.content.body.0 {
                    if let Some(Target {
                        document,
                        block: None,
                    }) = Target::of(span)
                    {
                        sources
                            .entry(document)
                            .or_default()
                            .insert((doc.id, block.id));
                    }
                }
            }
        }
        let rows = docs
            .into_iter()
            .map(|d| {
                let summary = d
                    .blocks
                    .iter()
                    .map(|b| graph.visible(&b.content.body))
                    .find(|s| !s.trim().is_empty())
                    .unwrap_or_default();
                Row {
                    id: d.id,
                    title: d.title.clone(),
                    summary: summary.trim().graphemes(true).take(100).collect(),
                    blocks: d.blocks.len(),
                    links: sources.get(&d.id).map_or(0, BTreeSet::len),
                    revision: d.revision,
                }
            })
            .collect();
        let mut table = Self {
            rows,
            ..Default::default()
        };
        table.filter("");
        table
    }
    fn filter(&mut self, query: &str) {
        let q = query.trim().to_lowercase();
        let rows = &self.rows;
        self.visible = (0..rows.len())
            .filter(|i| {
                let r = &rows[*i];
                q.is_empty()
                    || r.title.to_lowercase().contains(&q)
                    || r.summary.to_lowercase().contains(&q)
                    || r.id.as_str().to_ascii_lowercase().contains(&q)
            })
            .collect();
        self.visible.sort_unstable_by(|a, b| {
            let (a, b) = (&rows[*a], &rows[*b]);
            let order = match self.column {
                Column::Title => a.title.cmp(&b.title),
                Column::Blocks => a.blocks.cmp(&b.blocks),
                Column::Links => a.links.cmp(&b.links),
                Column::Revision => a.revision.cmp(&b.revision),
            };
            (if self.reverse { order.reverse() } else { order }).then(a.id.cmp(&b.id))
        });
    }
}
impl Desktop {
    pub(crate) fn open_pages(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.nav.is_some()
            || self.field.is_some()
            || self.menu.is_some()
            || self.repository.is_some()
            || self.delegation.is_some()
            || self.daily.composing
            || self.daily.retained
            || self.daily.picker.is_some()
            || self.daily.confirm.is_some()
            || self.disk.confirm.is_some()
            || self.disk.choosing
            || self.disk.publishing
            || self.tabs.iter().flatten().any(|p| p.marked)
        {
            return;
        }
        let pages = Table::project(self.tabs.iter().filter_map(|tab| {
            let s = self.workspace.session(tab[0].id).ok()?;
            let d = s.doc();
            if s.dirty() && !self.unsaved(tab[0].id) {
                return None;
            }
            Some(d)
        }));
        self.show_filter("Filter by title, summary or ID", cx);
        let field = self.field.as_mut().unwrap();
        field.search = Some(search::Search {
            pages: Some(pages),
            ..Default::default()
        });
        cx.observe_in(&field.view, w, |h, v, w, c| {
            let Some(s) = h
                .field
                .as_mut()
                .filter(|f| f.view == v)
                .and_then(|f| f.search.as_mut())
            else {
                return;
            };
            let Some(table) = s.pages.as_mut() else {
                return;
            };
            let composing = v.update(c, |v, c| v.marked_text_range(w, c)).is_some();
            let q = v
                .read(c)
                .document()
                .blocks()
                .first()
                .map(text)
                .unwrap_or_default();
            if q == s.query && s.composing == composing {
                return;
            }
            s.composing = composing;
            s.query = q.to_owned();
            if !composing {
                table.filter(q);
                s.index = 0;
                s.last.set(None);
            }
            c.notify();
        })
        .detach();
        self.focus(w, cx);
        cx.notify();
    }
    pub(crate) fn pages_op(
        &mut self,
        op: Op,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<()> {
        let f = self.field.as_mut().ok_or(Error::Stale)?;
        let field = f.view.entity_id();
        let s = f.search.as_mut().ok_or(Error::Stale)?;
        let table = s.pages.as_mut().ok_or(Error::Stale)?;
        if s.composing
            || f.view
                .update(cx, |v, c| v.marked_text_range(w, c))
                .is_some()
        {
            return Err(Error::Composing);
        }
        let id = match op {
            Op::Cancel => {
                self.field = None;
                return Ok(());
            }
            Op::PageOrder(token, key) if token == field => {
                table.reverse = key == table.column && !table.reverse;
                table.column = key;
                table.filter(&s.query);
                s.index = 0;
                s.last.set(None);
                return Ok(());
            }
            Op::SearchPage(next) => {
                let n = table.visible.len().div_ceil(8);
                if n > 0 {
                    s.index = ((s.index / 8 + if next { 1 } else { n - 1 }) % n) * 8;
                }
                return Ok(());
            }
            Op::Apply | Op::Enter => {
                let Some(&row) = table.visible.get(s.index) else {
                    return Ok(());
                };
                table.rows[row].id
            }
            Op::PageHit(token, id)
                if token == field && table.visible.iter().any(|i| table.rows[*i].id == id) =>
            {
                id
            }
            _ => return Err(Error::Stale),
        };
        self.jump(Target::page(id), cx)?;
        self.field = None;
        self.calendar.visible = false;
        self.daily.leave();
        Ok(())
    }

    pub(super) fn pages_screen(
        &self,
        f: &Field,
        s: &search::Search,
        table: &Table,
        w: &Window,
        cx: &Context<Self>,
    ) -> gpui_kit::Div {
        let field = f.view.entity_id();
        let compact = f32::from(w.viewport_size().width) < 720.;
        let width = if compact { 72. } else { 112. };
        let count = table.visible.len();
        let mut header = div().flex().px_2().text_sm().text_color(rgb(0x536879));
        for (key, label) in COLUMNS {
            let caption = format!(
                "{}{}",
                label,
                if key != table.column {
                    ""
                } else if table.reverse {
                    " ↓"
                } else {
                    " ↑"
                }
            );
            let col = div()
                .id(label)
                .cursor_pointer()
                .py_2()
                .hover(|r| r.text_color(rgb(0x137cbd)))
                .when(key == Column::Title, |r| r.flex_1())
                .when(key != Column::Title, |r| r.w(px(width)))
                .on_mouse_down(gpui_kit::MouseButton::Left, |_, w, _| w.prevent_default())
                .on_click(cx.listener(move |h, _, w, c| h.act(Op::PageOrder(field, key), w, c)))
                .child(caption);
            #[cfg(test)]
            let col = col.debug_selector(move || format!("order-{label}"));
            header = header.child(col);
        }
        let mut rows = div()
            .id("page-table")
            .min_h_0()
            .flex_1()
            .overflow_y_scroll()
            .track_scroll(&s.scroll);
        if s.last.replace(Some(s.index)) != Some(s.index) {
            s.scroll.scroll_to_item(s.index % 8);
        }
        for (i, &at) in table
            .visible
            .iter()
            .enumerate()
            .skip(s.index / 8 * 8)
            .take(8)
        {
            let row = &table.rows[at];
            let id = row.id;
            let mut item = div()
                .id(("page", i))
                .flex()
                .items_center()
                .px_2()
                .py_2()
                .border_t_1()
                .border_color(rgb(0xe1e8ed))
                .cursor_pointer()
                .when(i == s.index, |s| s.bg(rgb(0xeaf3fb)))
                .hover(|r| r.bg(rgb(0xf1f6fa)))
                .on_mouse_down(gpui_kit::MouseButton::Left, |_, w, _| w.prevent_default())
                .on_click(cx.listener(move |h, _, w, c| h.act(Op::PageHit(field, id), w, c)))
                .child(
                    div()
                        .min_w_0()
                        .flex_1()
                        .pr_3()
                        .child(
                            div()
                                .truncate()
                                .text_color(rgb(0x137cbd))
                                .child(row.title.clone()),
                        )
                        .child(
                            div()
                                .text_xs()
                                .truncate()
                                .text_color(rgb(0x657a88))
                                .child(format!("{}  ·  {}", id, row.summary)),
                        ),
                );
            for n in [
                row.blocks.to_string(),
                row.links.to_string(),
                row.revision.to_string(),
            ] {
                item = item.child(div().w(px(width)).text_sm().child(n));
            }
            #[cfg(test)]
            let item = item.debug_selector(move || format!("page-{i}"));
            rows = rows.child(item);
        }
        let mut top = bar()
            .child(div().text_xl().child("All Pages"))
            .child(
                gpui_kit::base::FocusableExt::focus_ring(RichEditor::new(&f.view), false)
                    .flex_1()
                    .min_w_0()
                    .h(px(36.)),
            )
            .child(button("Esc", Op::Cancel, false, cx));
        if count > 8 {
            top = top
                .child(button("‹", Op::SearchPage(false), false, cx))
                .child(button("›", Op::SearchPage(true), false, cx));
        }
        let info = if count == 0 {
            "No pages".to_owned()
        } else {
            format!(
                "{}–{} of {count}",
                s.index / 8 * 8 + 1,
                (s.index / 8 * 8 + 8).min(count)
            )
        };
        let root = div()
            .size_full()
            .bg(rgb(0xffffff))
            .text_color(rgb(appearance::INK))
            .flex()
            .flex_col()
            .px_3()
            .py_2()
            .capture_key_down(cx.listener(Self::key))
            .capture_action(
                cx.listener(|h, _: &gpui_rich::gpui::view::MoveDown, _, c| h.cycle_menu(true, c)),
            )
            .capture_action(
                cx.listener(|h, _: &gpui_rich::gpui::view::MoveUp, _, c| h.cycle_menu(false, c)),
            )
            .capture_action(cx.listener(|h, _: &gpui_rich::gpui::view::PageDown, w, c| {
                c.stop_propagation();
                h.act(Op::SearchPage(true), w, c)
            }))
            .capture_action(cx.listener(|h, _: &gpui_rich::gpui::view::PageUp, w, c| {
                c.stop_propagation();
                h.act(Op::SearchPage(false), w, c)
            }))
            .child(top);
        self.safety_bars(root, cx)
            .child(header)
            .child(rows)
            .child(div().text_sm().py_2().child(info))
    }
}

#[cfg(test)]
impl Table {
    pub(crate) fn snapshot(&self) -> Vec<(Id, String, usize, usize, u64)> {
        self.visible
            .iter()
            .map(|&i| {
                let r = &self.rows[i];
                (r.id, r.summary.clone(), r.blocks, r.links, r.revision)
            })
            .collect()
    }
}

#[test]
fn pages_projection_order() {
    use libraline_core::{Block, Content, Document, Span};
    let id = |i: u32| {
        Id::encode(std::array::from_fn(|k| {
            ((i as u128) >> (6 * (11 - k))) as u8
        }))
    };
    let mut docs = Vec::new();
    let mut expected = Vec::new();
    for i in (0..1000u32).rev() {
        let title = match i {
            0 => "A".into(),
            1 | 2 => "a".into(),
            3 => "岸".into(),
            4 => "é".into(),
            5 => "e\u{301}".into(),
            _ => format!("t-{}", i % 99),
        };
        let n = i % 5 + 1;
        let revision = u64::from(i % 17 + 1);
        let blocks = (0..n)
            .map(|b| {
                let mut content = Content::from("sample");
                let target = id((i + 1) % 1000);
                if b < i % 3 {
                    let link = Span::Page {
                        document: target,
                        label: "target".into(),
                    };
                    content.body.0.extend([link.clone(), link]);
                }
                content.body.0.push(Span::Reference {
                    document: target,
                    block: id(2000 + ((i + 1) % 1000) * 5),
                    label: "block".into(),
                });
                Block {
                    id: id(2000 + i * 5 + b),
                    depth: 0,
                    content,
                }
                .into()
            })
            .collect();
        let prior = (i + 999) % 1000;
        expected.push((
            id(i),
            title.clone(),
            n,
            (prior % 3).min(prior % 5 + 1),
            revision,
        ));
        docs.push(Document {
            id: id(i),
            title,
            blocks,
            revision,
        });
    }
    expected.sort_by_key(|r| r.0);
    assert!(expected.windows(2).all(|p| p[0].0 < p[1].0));
    let mut small = Table::project(docs.iter().rev().take(4));
    for (reverse, ids) in [(false, [0, 1, 2, 3]), (true, [3, 1, 2, 0])] {
        small.reverse = reverse;
        small.filter("");
        assert_eq!(
            small.snapshot().iter().map(|r| r.0).collect::<Vec<_>>(),
            ids.map(id)
        );
    }
    let mut t = Table::project(docs.iter());
    for (column, _) in COLUMNS {
        for reverse in [false, true] {
            let mut order = expected.clone();
            order.sort_by(|a, b| {
                let (a, b) = if reverse { (b, a) } else { (a, b) };
                match column {
                    Column::Title => a.1.chars().cmp(b.1.chars()),
                    Column::Blocks => a.2.cmp(&b.2),
                    Column::Links => a.3.cmp(&b.3),
                    Column::Revision => a.4.cmp(&b.4),
                }
            });
            t.column = column;
            t.reverse = reverse;
            t.filter("");
            let actual = t.snapshot();
            assert_eq!(actual.len(), 1000);
            for (a, b) in actual.iter().zip(&order) {
                assert_eq!((a.0, a.2, a.3, a.4), (b.0, b.2 as usize, b.3 as usize, b.4));
            }
        }
    }
}
