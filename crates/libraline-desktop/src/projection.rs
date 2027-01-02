//! Stable local IDs keep the native IME and layout anchored across remote edits.
use gpui_kit::Context;
use gpui_rich::gpui::view::{BlockBounds, ViewState, ViewportBounds};
use gpui_rich::{
    model::{
        block::{BlockId, BlockKind, BlockNode, ListId, ListKind},
        query::SelectionState,
        style::{BlockStyle, FontWeight, RgbaColor, StyleId},
        transaction::{Step, Transaction},
    },
    prelude::*,
};
use libraline_core as core;
use libraline_editor::visible;
use std::collections::BTreeMap;
use unicode_segmentation::UnicodeSegmentation;

type LinkHits = Vec<(gpui_kit::Bounds<gpui_kit::Pixels>, core::graph::Target)>;
#[derive(Default)]
pub struct Projection {
    pub link_press: std::rc::Rc<std::cell::RefCell<Option<super::inline_link::Press>>>,
    pub anchors: std::rc::Rc<std::cell::RefCell<LinkHits>>,
    pub reply_caret: Option<DocumentSelection>,
    tracked: Option<(u64, Vec<core::Id>)>,
    overlay_count: usize,
    pub assets: std::rc::Rc<std::cell::RefCell<super::Assets>>,
    ids: BTreeMap<core::Id, BlockId>,
    pub rows: Vec<core::Id>,
    pub revision: u64,
    pub family: Option<&'static str>,
}
pub fn text(node: &BlockNode) -> &str {
    node.kind().inline_content().map_or("", |c| c.text.as_ref())
}
fn inline(family: &str, content: &core::Content, assets: &mut super::Assets) -> InlineContent {
    let mut out = InlineContent::empty();
    let code = matches!(content.style, core::Style::Code { .. });
    let color = match content.kind {
        core::Kind::Proposal => RgbaColor::rgb(92, 73, 150),
        core::Kind::Decision => RgbaColor::rgb(16, 115, 93),
        core::Kind::Source { .. } => RgbaColor::rgb(28, 103, 160),
        core::Kind::Task { done: true } => RgbaColor::rgb(84, 102, 114),
        _ => RgbaColor::rgb(32, 43, 51),
    };
    let size = match content.style {
        core::Style::H1 => 22.,
        core::Style::H2 => 18.,
        core::Style::H3 => 15.,
        _ => 10.5,
    };
    for span in &content.body.0 {
        let default = core::Marks::default();
        let m = if let core::Span::Text(_, m) = span {
            m
        } else {
            &default
        };
        let mut style = InlineStyle::default()
            .with_color(color)
            .with_font_family(if m.code || code { "Menlo" } else { family })
            .with_font_size(size)
            .with_italic(m.italic)
            .with_strikethrough(
                m.strike || matches!(content.kind, core::Kind::Task { done: true }),
            );
        if m.bold {
            style = style.with_weight(FontWeight::BOLD)
        } else if size > 12. {
            style = style.with_weight(FontWeight::SEMIBOLD)
        }
        if m.code {
            style.inline_code = Some(true);
            style = style.with_background(RgbaColor::rgb(234, 239, 243));
        }
        if m.highlight {
            style = style.with_background(RgbaColor::rgb(255, 239, 144));
        }
        // Let gpui-rich hit-test the actual glyphs, including wrapped lines.
        // Its native links default to a solid underline. Use the explicit
        // transparent decoration to keep the editor's colour-only styling.
        if !code
            && !m.code
            && let Some(url) = m.href.as_deref().and_then(libraline_editor::html::web_url)
        {
            let [_, r, g, b] = super::inline_link::WEB.to_be_bytes();
            style = style
                .with_color(RgbaColor::rgb(r, g, b))
                .with_link(url)
                .with_underline(gpui_rich::model::style::UnderlineKind::Wavy(
                    RgbaColor::rgba(0, 0, 0, 0),
                ));
        }
        match span {
            core::Span::Text(..) | core::Span::Break => {
                if !code
                    && out.text.is_empty()
                    && !m.code
                    && m.href.is_none()
                    && let core::Span::Text(s, _) = span
                    && let Some(rest) = s.strip_prefix(super::chatgpt::TAG)
                    && (rest.is_empty() || rest.starts_with(' '))
                {
                    out.push_text(
                        super::chatgpt::TAG,
                        style.clone().with_color(RgbaColor::rgb(83, 104, 121)),
                    );
                    if !rest.is_empty() {
                        out.push_text(rest, style);
                    }
                } else {
                    out.push_text(span.label(), style);
                }
            }
            _ => {
                out.push_object(assets.object(span), style);
            }
        }
    }
    out
}
impl Projection {
    pub fn build(
        &mut self,
        d: &core::Document,
        v: &core::View,
        root: Option<core::Id>,
    ) -> Document {
        self.build_with_reply(d, v, root, None)
    }
    pub(super) fn build_with_reply(
        &mut self,
        d: &core::Document,
        v: &core::View,
        root: Option<core::Id>,
        reply: Option<super::chatgpt::Preview<'_>>,
    ) -> Document {
        self.revision = d.revision;
        self.rows = visible(d, &v.folded, root);
        if self.rows.is_empty() {
            self.rows.push(d.id)
        }
        // Only persistent rows enter the core ID map. The transient native
        // blocks use a separate local range above every possible ID this frame.
        self.reply_caret = None;
        let mut transient = self.ids.len() as u64 + self.rows.len() as u64 + 1;
        let mut doc = Document::new();
        doc.config.horizontal_layout = gpui_rich::model::style::HorizontalLayout::Fill;
        doc.config.fill_margins_pt = gpui_rich::model::style::Edges::all(0.);
        let base = root.and_then(|id| d.block(id).ok()).map_or(0, |b| b.depth);
        let make = |local, content: &core::Content, depth: usize, blank: bool, waiting: bool| {
            let (list, checked) = if let core::Kind::Task { done } = &content.kind {
                (ListKind::Checklist, Some(*done))
            } else {
                (ListKind::Bullet, None)
            };
            let mut style = BlockStyle::default().with_indent(super::appearance::indent(depth), 0.);
            style.space_after_pt = Some(5.25);
            if matches!(content.style, core::Style::Body | core::Style::Code { .. })
                && content
                    .body
                    .0
                    .iter()
                    .all(|s| !matches!(s, core::Span::Image { .. } | core::Span::Formula(_)))
            {
                style.line_height = Some(gpui_rich::model::style::LineHeight::ExactPt(15.75));
            }
            let level = match content.style {
                core::Style::H1 => 1,
                core::Style::H2 => 2,
                core::Style::H3 => 3,
                _ => 0,
            };
            if level > 0 {
                style.named_style = Some(StyleId::heading(level));
                style.space_before_pt = Some(10.);
                style.space_after_pt = Some(6.)
            }
            BlockNode::new(
                local,
                if blank {
                    BlockKind::paragraph(InlineContent::empty())
                } else {
                    BlockKind::list_item(
                        ListId(1),
                        list,
                        depth.min(255) as u8,
                        checked,
                        if waiting {
                            let mut out = InlineContent::empty();
                            out.push_text(
                                &content.body.plain(),
                                InlineStyle::default()
                                    .with_font_family(self.family.unwrap_or("PingFang SC"))
                                    .with_font_size(10.5)
                                    .with_color(RgbaColor::rgb(112, 132, 146)),
                            );
                            out
                        } else {
                            inline(
                                self.family.unwrap_or("PingFang SC"),
                                content,
                                &mut self.assets.borrow_mut(),
                            )
                        },
                    )
                },
                style,
            )
        };

        let mut blocks = d.blocks.iter();
        let empty = core::Content::default();
        for id in &self.rows {
            let next = self.ids.len() as u64 + 1;
            let local = *self.ids.entry(*id).or_insert(BlockId(next));
            let Some(block) = blocks.find(|b| b.id == *id) else {
                doc.push_block(make(local, &empty, 0, true, false));
                continue;
            };
            let depth = block.depth.saturating_sub(base);
            doc.push_block(make(local, &block.content, depth, false, false));
            if let Some(r) = reply.filter(|r| r.parent == *id) {
                for (level, content) in r.rows {
                    let id = BlockId(transient);
                    transient += 1;
                    let node = make(id, content, depth + 1 + level, false, r.status);
                    self.reply_caret = Some(DocumentSelection::caret(
                        DocPos::top_level(id, text(&node).len()),
                        Affinity::Downstream,
                    ));
                    doc.push_block(node);
                }
            }
        }
        doc.reserve_block_ids_up_to(self.ids.len() as u64 + 1);
        doc
    }
    pub fn stream_mark(&self, v: &RichDocumentView, local_y: f32) -> Option<Bookmark> {
        let port = v.query(ViewportBounds)?;
        self.rows.iter().enumerate().find_map(|(index, id)| {
            let rect = v.query(BlockBounds(self.ids[id]))?;
            let offset = local_y - f32::from(rect.origin.y - port.origin.y);
            (offset < f32::from(rect.size.height)).then(|| Bookmark {
                rows: self.rows.clone().into(),
                index,
                offset,
            })
        })
    }
    pub fn bookmark(&self, v: &RichDocumentView) -> Option<Bookmark> {
        let (id, offset) = self.anchor(v)?;
        let index = self.rows.iter().position(|x| *x == id)?;
        Some(Bookmark {
            rows: self.rows.clone().into(),
            index,
            offset,
        })
    }
    pub fn anchor(&self, v: &RichDocumentView) -> Option<(core::Id, f32)> {
        let viewport = v.query(ViewportBounds)?;
        self.rows.iter().find_map(|id| {
            let rect = v.query(BlockBounds(self.ids[id]))?;
            let offset = f32::from(viewport.origin.y - rect.origin.y);
            (offset < f32::from(rect.size.height)).then_some((*id, offset))
        })
    }
    pub fn position(&self, v: &RichDocumentView, id: core::Id, offset: f32) -> Option<f32> {
        let port = v.query(ViewportBounds)?;
        let rect = v.query(BlockBounds(self.target(id)?))?;
        Some(v.query(ViewState).scroll_y + f32::from(rect.origin.y - port.origin.y) + offset)
    }
    pub fn target(&self, id: core::Id) -> Option<BlockId> {
        self.ids.get(&id).copied()
    }
    pub fn native(&self, doc: &Document, s: Option<core::Selection>) -> Option<DocumentSelection> {
        let pos = |p: core::Point| {
            let local = *self.ids.get(&p.block)?;
            let row = doc.blocks().iter().find(|b| b.id() == local)?;
            let t = coordinates(text(row));
            let off = t
                .grapheme_indices(true)
                .nth(p.gap)
                .map_or(t.len(), |(x, _)| x);
            Some(DocPos::top_level(local, off))
        };
        let s = s?;
        Some(DocumentSelection::Text {
            anchor: pos(s.anchor)?,
            focus: pos(s.focus)?,
            affinity: Affinity::Downstream,
            goal_x: None,
            stored_marks: None,
        })
    }
    pub fn selection(&self, v: &RichDocumentView) -> Option<core::Selection> {
        let DocumentSelection::Text { anchor, focus, .. } = v.query(SelectionState).selection?
        else {
            return None;
        };
        let point = |p: DocPos| {
            let local = p.leaf_block_id()?;
            let (i, b) = v
                .document()
                .blocks()
                .iter()
                .enumerate()
                .find(|(_, b)| b.id() == local)?;
            let id = *self.rows.get(i)?;
            if self.ids.get(&id) != Some(&local) {
                return None;
            }
            let gap = coordinates(text(b))
                .grapheme_indices(true)
                .take_while(|(x, _)| *x < p.offset)
                .count();
            Some(core::Point::new(id, gap))
        };
        Some(core::Selection {
            anchor: point(anchor)?,
            focus: point(focus)?,
        })
    }
    pub fn changes(
        &self,
        v: &RichDocumentView,
        d: &core::Document,
        sel: Option<core::Selection>,
    ) -> core::Result<Vec<core::Edit>> {
        if self.reply_caret.is_some() || self.revision != d.revision {
            return Err(core::Error::Stale);
        }
        let blocks = v.document().blocks();
        if blocks.len() != self.rows.len() {
            return Err(core::Error::Structure);
        }
        let mut edits = vec![];
        let mut iter = d.blocks.iter();
        for (b, id) in blocks.iter().zip(&self.rows) {
            if self.ids.get(id) != Some(&b.id()) {
                return Err(core::Error::Structure);
            }
            if *id == d.id {
                if !d.blocks.is_empty() {
                    return Err(core::Error::Stale);
                }
                if !text(b).is_empty() {
                    edits.push(core::Edit::Insert(
                        Default::default(),
                        core::Content::from(text(b)),
                    ))
                }
                continue;
            }
            let row = iter.find(|r| r.id == *id).ok_or(core::Error::Missing)?;
            let before = display_text(&row.content.body);
            if before != text(b) {
                // A diff alone cannot tell Delete from Backspace in "人人人".
                // Read the native post-delete gap before rebasing the peer.
                let before = coordinates(&before);
                let projected = coordinates(text(b));
                let after = projected.as_ref();
                let mut target = sel;
                if let Some(s) = sel
                    && s.anchor == s.focus
                    && s.focus.block == *id
                    && let Some(end) = self.selection(v)
                    && end.anchor == end.focus
                    && end.focus.block == *id
                    && let Some(n) = before
                        .graphemes(true)
                        .count()
                        .checked_sub(after.graphemes(true).count())
                    && n > 0
                {
                    target = Some(core::Selection {
                        anchor: end.focus,
                        focus: core::Point::new(*id, end.focus.gap + n),
                    });
                }
                edits.push(libraline_editor::change(*id, &before, after, target))
            }
            if let core::Kind::Task { done } = row.content.kind
                && let Some(checked) = b.kind().list_item_data().and_then(|l| l.checked)
                && done != checked
            {
                edits.push(core::Edit::Toggle(*id))
            }
        }
        Ok(edits)
    }
}

pub fn project(
    view: &mut RichDocumentView,
    doc: Document,
    selection: Option<DocumentSelection>,
    composing: bool,
    peer: bool,
    anchor: Option<(BlockId, f32)>,
    cx: &mut Context<RichDocumentView>,
) {
    let old = view.document().blocks();
    let new = doc.blocks();
    let mut steps = vec![];
    let mut prefix = 0;
    while prefix < old.len().min(new.len()) && old[prefix].id() == new[prefix].id() {
        prefix += 1
    }
    let mut suffix = 0;
    while suffix < old.len().min(new.len()) - prefix
        && old[old.len() - 1 - suffix].id() == new[new.len() - 1 - suffix].id()
    {
        suffix += 1
    }
    // A reorder crossing the preedit must never transiently remove its anchor.
    let pinned = if composing {
        view.query(SelectionState).active_block_id
    } else {
        None
    };
    for i in (prefix..old.len() - suffix).rev() {
        if Some(old[i].id()) == pinned {
            continue;
        }

        steps.push(Step::RemoveBlock { index: i })
    }
    for (i, b) in new.iter().enumerate() {
        if i >= prefix && i < new.len() - suffix {
            if Some(b.id()) == pinned {
                continue;
            }
            steps.push(Step::InsertBlock {
                index: i,
                block: b.clone(),
            });
            continue;
        }
        let prior = if i < prefix {
            &old[i]
        } else {
            &old[old.len() - (new.len() - i)]
        };
        if prior.kind() != b.kind() {
            steps.push(Step::SetBlockKind {
                block_id: b.id(),
                kind: b.kind().clone(),
            })
        }
        if prior.style() != b.style() {
            steps.push(Step::SetBlockStyle {
                block_id: b.id(),
                style: b.style().clone(),
            })
        }
    }
    let current = view.query(SelectionState).selection;
    let change = !composing && current != selection;
    // On deletion position the native layout on the core fallback before
    // applying steps. GPUI carries its stable ID and local offset across reflow.
    if peer
        && let Some((id, offset)) = anchor
        && let (Some(bounds), Some(port)) =
            (view.query(BlockBounds(id)), view.query(ViewportBounds))
    {
        let y =
            view.query(ViewState).scroll_y + f32::from(bounds.origin.y - port.origin.y) + offset;
        scroll_to(view, y, cx);
    }
    if !steps.is_empty() {
        let mut tx = Transaction::new(steps);
        if change && !peer {
            tx = tx.with_selections(current, selection.clone())
        }
        view.apply_transaction(tx, false, cx);
    }
    let mapped_y = view.query(ViewState).scroll_y;
    if !composing && view.query(SelectionState).selection != selection {
        view.dispatch_command(RichCommand::SetSelection(selection.map(Box::new)), cx);
    }

    if change && peer {
        scroll_to(view, mapped_y, cx)
    }
}
pub fn scroll_to(v: &mut RichDocumentView, y: f32, cx: &mut Context<RichDocumentView>) {
    let delta_y = v.query(ViewState).scroll_y - y;
    if delta_y.abs() > 0.01 {
        v.dispatch_command(
            RichCommand::ScrollBy {
                delta_x: 0.,
                delta_y,
            },
            cx,
        );
    }
}

pub fn display_text(body: &core::Body) -> String {
    body.0
        .iter()
        .map(|s| match s {
            core::Span::Text(..) | core::Span::Break => s.label(),
            _ => "\u{fffc}",
        })
        .collect()
}

// GPUI uses U+FFFC for one atomic object. Use an equal-byte-length
// grapheme boundary in coordinate calculations so a following combining
// mark cannot fuse to it. Never persist the surrogate.
fn coordinates(t: &str) -> std::borrow::Cow<'_, str> {
    if t.contains('\u{fffc}') {
        std::borrow::Cow::Owned(t.replace('\u{fffc}', "\u{2028}"))
    } else {
        std::borrow::Cow::Borrowed(t)
    }
}

impl Projection {
    pub fn attachment_top(&self, view: &RichDocumentView, task: core::Id) -> Option<f32> {
        let rect = view.query(BlockBounds(self.target(task)?))?;
        let port = view.query(ViewportBounds)?;
        let bottom = f32::from(rect.origin.y + rect.size.height - port.origin.y);
        let height = f32::from(port.size.height);
        if bottom < 0. || bottom > height + f32::from(rect.size.height) {
            return None;
        }
        Some(bottom.clamp(0., (height - 375.).max(0.)))
    }
}

// Search the original visible order, preferring the successor on a tie.
#[derive(Clone)]
pub struct Bookmark {
    rows: std::rc::Rc<[core::Id]>,
    index: usize,
    offset: f32,
}
impl Bookmark {
    pub fn resolve(&self, map: &Projection) -> Option<(core::Id, f32)> {
        let visible: std::collections::HashSet<_> = map.rows.iter().copied().collect();
        let (idx, id) = self
            .rows
            .iter()
            .enumerate()
            .filter(|(_, id)| visible.contains(*id))
            .min_by_key(|(i, _)| (i.abs_diff(self.index), *i < self.index))?;
        Some((*id, if idx == self.index { self.offset } else { 0. }))
    }
}

// The hit test API returns a caret, which also matches whitespace after the
// last character. Use the layout engine's precise visible inline box instead.
impl Projection {
    pub fn track_links(
        &mut self,
        v: &mut RichDocumentView,
        d: &core::Document,
        cx: &mut Context<RichDocumentView>,
    ) {
        use gpui_kit::{IntoElement, div};
        use gpui_rich::gpui::overlay::{
            OverlayAnchor, OverlayDismissPolicy, OverlayId, OverlaySpec,
        };
        if self.reply_caret.is_some() {
            return;
        }
        if self
            .tracked
            .as_ref()
            .is_some_and(|(rev, rows)| *rev == d.revision && *rows == self.rows)
        {
            return;
        }
        self.tracked = Some((d.revision, self.rows.clone()));
        self.anchors.borrow_mut().clear();
        let key = |i| OverlayId::new(format!("libraline/reference/{i}"));
        for i in 0..self.overlay_count {
            v.remove_overlay(&key(i), cx);
        }
        self.overlay_count = 0;
        for (index, id) in self.rows.iter().enumerate() {
            let Some(block) = v.document().blocks().get(index) else {
                continue;
            };
            let Some(body) = block.kind().inline_content() else {
                continue;
            };
            if body.objects.is_empty() {
                continue;
            }
            let Ok(source) = d.block(*id) else { continue };
            let block_id = block.id();
            let entries = body.objects.iter().map(|o| o.id).collect::<Vec<_>>();
            for (object_id, span) in entries.into_iter().zip(
                source
                    .content
                    .body
                    .0
                    .iter()
                    .filter(|s| !matches!(s, core::Span::Text(..) | core::Span::Break)),
            ) {
                let Some(target) = core::graph::Target::of(span) else {
                    continue;
                };
                let hits = self.anchors.clone();
                let spec = OverlaySpec::new(
                    key(self.overlay_count),
                    OverlayAnchor::InlineObject {
                        block_id,
                        object_id,
                    },
                    move |ctx, _, _| {
                        hits.borrow_mut()
                            .push((ctx.anchor_bounds.intersect(&ctx.viewport_bounds), target));
                        div().into_any_element()
                    },
                )
                .with_dismiss_policy({
                    let mut policy = OverlayDismissPolicy::selection_toolbar();
                    policy.on_blur = false;
                    policy
                });
                v.set_overlay(spec, cx);
                self.overlay_count += 1;
            }
        }
    }
}
