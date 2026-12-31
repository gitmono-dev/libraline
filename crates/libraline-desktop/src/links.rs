use super::*;
use libraline_core::{
    Span,
    graph::{Graph, Target},
};
use std::{collections::BTreeSet, ops::Range};
use unicode_segmentation::UnicodeSegmentation;

pub struct Menu {
    pub items: Vec<(Target, libraline_core::graph::Hit, bool)>,
    pub index: usize,
    pub heading: &'static str,
    owner: ViewId,
    revision: u64,
    source: Option<(Id, Range<usize>)>,
}
pub struct Return {
    from: ViewId,
    to: ViewId,
    previous: libraline_core::View,
    root: Option<Id>,
    y: f32,
    saved_y: f32,
    saved_anchor: Option<projection::Bookmark>,
}
fn prompt(body: &Body, gap: usize) -> Option<(bool, Range<usize>, String)> {
    let mut run = String::new();
    for s in body.slice(0..gap).ok()?.0 {
        match s {
            Span::Text(t, m) if !m.code && m.href.is_none() => run.push_str(&t),
            _ => run.clear(),
        }
    }
    let pos = ["((", "[["].iter().filter_map(|p| run.rfind(p)).max()?;
    let q = &run[pos + 2..];
    if q.contains([']', ')', '[', '(', '\n']) {
        return None;
    }
    Some((
        run[pos..].starts_with("[["),
        gap - run[pos..].graphemes(true).count()..gap,
        q.to_string(),
    ))
}
fn under(body: &Body, s: Selection) -> Result<(Range<usize>, Target, String)> {
    let p = s.focus;
    if s.anchor.block != p.block {
        return Err(Error::Range);
    }
    let mut start = 0;
    for span in &body.0 {
        let end = start + span.width();
        if let Some(target) = Target::of(span)
            && ((s.anchor == p && (start..=end).contains(&p.gap))
                || (s.anchor.gap.min(p.gap) == start && s.anchor.gap.max(p.gap) == end))
        {
            return Ok((start..end, target, span.label().to_owned()));
        }
        start = end;
    }
    Err(Error::Missing)
}
impl Desktop {
    fn committed(&self) -> BTreeSet<Target> {
        self.disk
            .store
            .as_ref()
            .and_then(|s| s.targets().ok())
            .unwrap_or_default()
    }
    pub fn refresh_labels(&self) {
        let mut assets = self.assets.borrow_mut();
        assets.labels.clear();
        let Ok(session) = self.workspace.session(self.active().id) else {
            return;
        };
        let refs = session
            .doc()
            .blocks
            .iter()
            .flat_map(|b| &b.content.body.0)
            .filter_map(|s| Target::of(s).map(|t| (t, s.label())));
        let mut graph = None;
        for (t, alias) in refs {
            let g = graph.get_or_insert_with(|| Graph::new(self.workspace.documents()));
            assets
                .labels
                .insert((t, alias.to_owned()), g.label(t, alias));
        }
    }
    pub fn complete(&mut self) -> Result<()> {
        self.menu = None;
        let owner = self.active().id;
        let session = self.workspace.session(owner)?;
        let d = session.doc();
        let Some(s) = session.view(owner)?.selection else {
            return Ok(());
        };
        let b = d.block(s.focus.block)?;
        if s.anchor != s.focus || matches!(b.content.style, libraline_core::Style::Code { .. }) {
            return Ok(());
        }
        let Some((pages, range, q)) = prompt(&b.content.body, s.focus.gap) else {
            return Ok(());
        };
        let saved = self.committed();
        let items = Graph::new(self.workspace.documents())
            .hits(pages, !pages, &q)
            .into_iter()
            .filter(|hit| hit.target.block != Some(b.id))
            .map(|h| {
                let ok = self.check_day_link(h.target.document).is_ok()
                    && (h.target.document == d.id || saved.contains(&h.target));
                (h.target, h, ok)
            })
            .collect::<Vec<_>>();
        self.menu = Some(Menu {
            owner,
            revision: d.revision,
            source: Some((b.id, range)),
            items,
            index: 0,
            heading: if pages { "页面链接" } else { "块引用" },
        });
        Ok(())
    }
    pub fn links(&mut self, op: Op, cx: &mut Context<Self>) -> Result<()> {
        let owner = self.active().id;
        let session = self.workspace.session(owner)?;
        let d = session.doc();
        let revision = d.revision;
        let s = session.view(owner)?.selection;
        let current = || s.ok_or(Error::Range);
        match op {
            Op::Choose(i) => {
                let menu = self.menu.as_ref().ok_or(Error::Missing)?;
                if menu.owner != owner || menu.revision != revision {
                    return Err(Error::Stale);
                }
                let (t, _, _) = menu.items.get(i).ok_or(Error::Range)?;
                let t = *t;
                if let Some((block, r)) = menu.source.clone() {
                    self.check_day_link(t.document)?;
                    if !Graph::new(self.workspace.documents()).exists(t) {
                        return Err(Error::Missing);
                    }
                    if t.document != d.id && !self.committed().contains(&t) {
                        self.status = "请先保存来源".into();
                        return Ok(());
                    }
                    let point = Point::new(block, r.end);
                    if s != Some(Selection::caret(point)) {
                        return Err(Error::Stale);
                    }
                    self.workspace.edit(
                        owner,
                        revision,
                        vec![Edit::Replace(block, r, Body(vec![t.span(String::new())]))],
                    )?;
                    self.menu = None;
                } else {
                    self.menu = None;
                    self.jump(t, cx)?
                }
            }
            Op::Backlinks(page) => {
                let t = if page {
                    Target::page(d.id)
                } else {
                    Target::row(d.id, current()?.focus.block)
                };
                let graph = Graph::new(self.workspace.documents());
                let incoming = graph.backlinks(t);
                let items = graph
                    .hits(false, true, "")
                    .into_iter()
                    .filter(|h| incoming.contains(&h.target))
                    .map(|h| (h.target, h, true))
                    .collect();
                self.menu = Some(Menu {
                    owner,
                    revision,
                    source: None,
                    items,
                    index: 0,
                    heading: if page {
                        "页面反链"
                    } else {
                        "当前块反链"
                    },
                });
            }
            Op::CopyRef => {
                let id = current()?.focus.block;
                d.block(id)?;
                let span = Target::row(d.id, id).span(String::new());
                let f = Forest {
                    source: None,
                    rows: vec![(
                        None,
                        0,
                        Content {
                            body: Body(vec![span]),
                            ..Default::default()
                        },
                    )],
                };
                let tag = format!("libraline/ref/{}/{id}", d.id);
                cx.write_to_clipboard(ClipboardItem::new_string_with_metadata(
                    f.text(),
                    tag.clone(),
                ));
                self.clipboard = Some((tag, f, true));
                self.status = format!("已复制块引用 (({id}))");
            }
            Op::Follow | Op::Alias | Op::RemoveRef => {
                let sel = current()?;
                let id = sel.focus.block;
                let (r, t, label) = under(&d.block(id)?.content.body, sel)?;
                match op {
                    Op::Follow => self.jump(t, cx)?,
                    Op::Alias => {
                        self.show_field(None, Some(media::Target::alias(id, r, t)), label, cx)
                    }
                    _ => {
                        self.workspace.edit(
                            owner,
                            revision,
                            vec![Edit::Replace(id, r, Body::default())],
                        )?;
                    }
                }
            }
            _ => return Err(Error::Range),
        }
        Ok(())
    }
    fn locate(&self, id: ViewId) -> Option<(usize, usize)> {
        self.tabs
            .iter()
            .enumerate()
            .find_map(|(i, t)| Some((i, t.iter().position(|p| p.id == id)?)))
    }
    pub fn jump(&mut self, t: Target, cx: &mut Context<Self>) -> Result<()> {
        if !Graph::new(self.workspace.documents()).exists(t) {
            return Err(Error::Missing);
        }
        let from = self.active().id;
        let tab = self
            .tabs
            .iter()
            .position(|tab| {
                self.workspace
                    .session(tab[0].id)
                    .is_ok_and(|s| s.doc().id == t.document)
            })
            .ok_or(Error::Missing)?;
        let side = if self.tab == tab { self.side } else { 0 };
        let p = &self.tabs[tab][side];
        let to = p.id;
        let session = self.workspace.session(to)?;
        let d = session.doc();
        if self.active().marked || p.marked {
            return Err(Error::Composing);
        }
        let previous = session.view(to)?.clone();
        let mut folded = previous.folded.clone();
        let block = t.block.or_else(|| d.blocks.first().map(|b| b.id));
        if let Some(id) = block {
            let mut ancestor = d.parent(id)?;
            while let Some(a) = ancestor {
                folded.remove(&a);
                ancestor = d.parent(a)?;
            }
        }
        let revision = d.revision;
        let ret = Return {
            from,
            to,
            previous,
            root: p.root,
            y: p.y,
            saved_y: p.saved_y,
            saved_anchor: p.saved_anchor.clone(),
        };
        self.workspace.update_view(
            to,
            revision,
            block.map(|id| Selection::caret(Point::new(id, 0))),
            block,
            folded,
        )?;
        self.returns.push(ret);
        self.tab = tab;
        self.side = side;
        let p = &mut self.tabs[tab][side];
        p.root = None;
        p.restore_y = None;
        p.typing = None;
        self.sync(cx);
        if let Some(id) = block {
            self.tabs[tab][side].reveal_target(id, 3, cx)
        }
        Ok(())
    }
    pub fn return_jump(&mut self, cx: &mut Context<Self>) -> Result<()> {
        let ret = self.returns.last().ok_or(Error::Missing)?;
        if ret.to != self.active().id {
            return Ok(());
        }
        let origin = self.locate(ret.from).ok_or(Error::Missing)?;
        let (i, j) = self.locate(ret.to).ok_or(Error::Missing)?;
        let session = self.workspace.session(ret.to)?;
        let d = session.doc();
        let valid = |id: &Id| d.index(*id).is_ok();
        let clamp = |p: Point| {
            Some(Point::new(
                p.block,
                p.gap.min(d.block(p.block).ok()?.content.body.len()),
            ))
        };
        let prior = ret.previous.selection.and_then(|s| {
            Some(Selection {
                anchor: clamp(s.anchor)?,
                focus: clamp(s.focus)?,
            })
        });
        let root = ret.root.filter(valid);
        let fallback = root
            .or_else(|| d.blocks.first().map(|b| b.id))
            .map(|id| Selection::caret(Point::new(id, 0)));
        let mut folded = ret.previous.folded.clone();
        folded.retain(valid);
        let selection = prior.or(fallback);
        if let Some(s) = selection {
            for p in [s.anchor, s.focus] {
                let mut parent = d.parent(p.block)?;
                while let Some(id) = parent {
                    folded.remove(&id);
                    parent = d.parent(id)?
                }
            }
        }
        self.workspace.update_view(
            ret.to,
            d.revision,
            selection,
            ret.previous.scroll.filter(valid),
            folded,
        )?;
        self.tabs[i][j].root = root;
        self.tabs[i][j].saved_y = ret.saved_y;
        self.tabs[i][j].saved_anchor = ret.saved_anchor.clone();
        self.tabs[i][j].restore_y = None;
        {
            self.tab = i;
            self.side = j;
            self.sync(cx);
            let p = &mut self.tabs[i][j];
            let y = self.returns.last().unwrap().y;
            p.view.update(cx, |v, cx| projection::scroll_to(v, y, cx));
        }
        (self.tab, self.side) = origin;
        self.returns.pop();
        Ok(())
    }
    pub fn forget_pane(&mut self, id: ViewId) {
        self.returns.retain(|r| r.from != id && r.to != id)
    }
    pub fn can_paste(&self, f: &Forest, doc: Id, structural: bool) -> bool {
        let copied: BTreeSet<_> = f.rows.iter().filter_map(|r| r.0).collect();
        let targets: Vec<_> = f
            .rows
            .iter()
            .flat_map(|r| &r.2.body.0)
            .filter_map(Target::of)
            .filter(|t| {
                !(structural
                    && f.source == Some(t.document)
                    && t.block.is_some_and(|b| copied.contains(&b)))
            })
            .collect();
        if targets.is_empty() {
            return true;
        }
        let saved = self.committed();
        let graph = Graph::new(self.workspace.documents());
        targets
            .into_iter()
            .all(|t| (doc == t.document || saved.contains(&t)) && graph.exists(t))
    }
}

// Virtual layout estimates heights until the destination is measured.
impl Pane {
    pub fn reveal_target(&mut self, target: Id, left: u8, cx: &mut Context<Desktop>) {
        use gpui_rich::model::anchors::{AnchorCommand, AnchorPosition};
        if let Some(block_id) = self.map.target(target) {
            self.reveal = Some((target, left));
            self.view.update(cx, |v, cx| {
                v.dispatch_command(
                    RichCommand::Anchor(AnchorCommand::Reveal {
                        position: AnchorPosition {
                            block_id,
                            offset: 0,
                        },
                    }),
                    cx,
                )
            });
        }
    }
}
