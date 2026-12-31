//! A transient slash query never becomes part of the shared draft or its history.
use super::*;
use libraline_core::Style as BlockStyle;

#[derive(Default)]
pub(super) struct Palette {
    owner: Option<(ViewId, Option<Selection>)>,
    anchor: Option<Bounds<gpui_kit::Pixels>>,
    window: std::cell::Cell<Option<gpui_kit::Size<gpui_kit::Pixels>>>,
    pub scroll: gpui_kit::ScrollHandle,
    pub last: std::cell::Cell<Option<usize>>,
    pub evidence: bool,
    pub diary: bool,
    split_available: bool,
    pub escape_armed: bool,
    pub index: usize,
    pub query: String,
    pub composing: bool,
}
type Entry = (&'static str, &'static str, Op);
const ENTRIES: &[Entry] = &[
    ("任务", "todo task done", Op::Task),
    ("一级标题", "h1 heading 1", Op::Style(Format::H1)),
    ("二级标题", "h2 heading 2", Op::Style(Format::H2)),
    ("三级标题", "h3 heading 3", Op::Style(Format::H3)),
    ("正文段落", "paragraph", Op::Paragraph),
    ("提案", "proposal", Op::Proposal),
    ("决定", "decision", Op::Decision),
    ("资料", "source", Op::Source),
    (
        "证据",
        "repo evidence",
        Op::Evidence(repository::Action::Open),
    ),
    ("选取本地资料", "excerpt", Op::Excerpt),
    ("普通字号", "body h0", Op::Style(Format::Body)),
    ("代码块", "code block", Op::CodeBlock),
    ("行内代码", "inline code", Op::Style(Format::Code)),
    ("公式", "math formula", Op::Formula),
    ("本地图片", "image photo", Op::Image),
    ("替代文本", "alt", Op::ImageAlt),
    ("链接", "link url", Op::Link),
    ("打开链接", "open link", Op::OpenLink),
    ("移除链接", "unlink", Op::Unlink),
    ("粗体", "bold", Op::Style(Format::Bold)),
    ("斜体", "italic", Op::Style(Format::Italic)),
    ("高亮", "highlight", Op::Style(Format::Highlight)),
    ("删除线", "strike", Op::Style(Format::Strike)),
    ("清除样式", "clear", Op::Style(Format::Clear)),
    ("勾选任务", "toggle", Op::Toggle),
    ("缩进", "indent", Op::Indent),
    ("提升", "outdent", Op::Outdent),
    ("上移", "move up", Op::Up),
    ("下移", "move down", Op::Down),
    ("折叠或展开", "fold expand", Op::Fold),
    ("聚焦", "zoom", Op::Zoom),
    ("返回", "back", Op::Back),
    ("删除子树", "delete tree", Op::Delete),
    ("复制", "copy", Op::Copy),
    ("复制子树", "copy tree", Op::CopyTree),
    ("复制引用", "copy ref", Op::CopyRef),
    ("打开引用", "follow", Op::Follow),
    ("引用别名", "alias", Op::Alias),
    ("移除引用", "remove ref", Op::RemoveRef),
    ("块反链", "block backlinks", Op::Backlinks(false)),
    ("页反链", "page backlinks", Op::Backlinks(true)),
    ("粘贴", "paste", Op::Paste),
    ("粘贴纯文本", "plain", Op::Plain),
    ("撤销", "undo", Op::Undo),
    ("重做", "redo", Op::Redo),
    ("查找", "search find", Op::Search),
    ("新建文档", "new page", Op::New),
    ("改名", "rename", Op::Rename),
    ("左右分栏", "split", Op::Split),
    ("关闭当前栏", "close pane", Op::Close),
    ("切换栏", "other", Op::Other),
    ("保存", "save", Op::Save),
    ("新工作区", "create workspace", Op::CreateWorkspace),
    ("打开工作区", "open workspace", Op::OpenWorkspace),
    ("导出 Markdown", "export md", Op::Export),
    ("备份", "backup", Op::Backup),
    (
        "委派",
        "delegate agent",
        Op::Delegate(delegation::Choice::Start),
    ),
    (
        "锁定协作",
        "lock collaboration",
        Op::Delegate(delegation::Choice::Lock),
    ),
    (
        "连接 Agent",
        "connect mcp",
        Op::Delegate(delegation::Choice::Connect),
    ),
    ("记忆", "memory candidates", Op::Memory),
    ("检索记忆", "find decisions", Op::Browse),
    ("重建记忆索引", "rebuild index", Op::RebuildMemory),
    ("交接", "handoff", Op::Delegate(delegation::Choice::Handoff)),
    ("协作", "collaboration review", Op::Collaborate),
    ("升级证据副本", "upgrade evidence", Op::UpgradeEvidence),
    ("升级工作区", "upgrade", Op::Upgrade),
    ("恢复", "restore", Op::Restore),
    ("跳转日期", "go to date", Op::PickDay),
    ("每日日记", "daily diary", Op::Diary),
    ("今天", "today calendar", Op::Daily),
    ("安排日期", "schedule date", Op::Schedule),
    (
        "跨文档记录",
        "cross memory log",
        Op::Delegate(delegation::Choice::Log),
    ),
];
impl Palette {
    pub fn entries(&self) -> Vec<Entry> {
        let q = self.query.trim().to_ascii_lowercase();
        ENTRIES
            .iter()
            .copied()
            .filter(|(_, _, op)| self.diary || !matches!(op, Op::Diary | Op::PickDay))
            .filter(|(_, _, op)| self.split_available || !matches!(op, Op::Close | Op::Other))
            .filter(|(_, _, op)| {
                self.evidence || !matches!(op, Op::UpgradeEvidence | Op::Evidence(_))
            })
            .filter(|(label, alias, _)| {
                label.to_ascii_lowercase().contains(&q) || alias.contains(&q)
            })
            .collect()
    }
    pub fn cycle(&mut self, down: bool) {
        let n = self.entries().len();
        if n != 0 && !self.composing {
            self.index = (self.index + if down { 1 } else { n - 1 }) % n;
        }
    }
}
impl Desktop {
    pub(super) fn can_slash(&self) -> bool {
        if self.daily.unbound() {
            return self.daily.blank.is_some();
        }
        let p = self.active();
        let Ok(s) = self.workspace.session(p.id) else {
            return false;
        };
        let Some(sel) = s.view(p.id).ok().and_then(|v| v.selection) else {
            return s.doc().blocks.is_empty();
        };
        let Ok(b) = s.doc().block(sel.focus.block) else {
            return false;
        };
        if matches!(b.content.style, BlockStyle::Code { .. }) {
            return false;
        }
        let gap = sel.focus.gap;
        let body = &b.content.body;
        if sel.anchor != sel.focus {
            if sel.anchor.block != sel.focus.block {
                return true;
            }
            let start = sel.anchor.gap.min(gap);
            return body
                .slice(start..sel.anchor.gap.max(gap))
                .is_ok_and(|part| {
                    !part
                        .0
                        .iter()
                        .all(|span| matches!(span, libraline_core::Span::Text(_, m) if m.code))
                });
        }
        if p.typing
            .as_ref()
            .map_or_else(|| body.marks_at(gap).code, |m| m.code)
        {
            return false;
        }
        gap == 0
            || body
                .slice(gap - 1..gap)
                .is_ok_and(|part| match part.0.as_slice() {
                    [libraline_core::Span::Break] => true,
                    [libraline_core::Span::Text(t, _)] => {
                        !t.is_empty() && t.chars().all(char::is_whitespace)
                    }
                    _ => false,
                })
    }
    pub(super) fn start_commands(
        &mut self,
        typed_slash: bool,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<()> {
        if self.daily.unbound() && self.daily.blank.is_none() {
            return Err(Error::Duplicate);
        }
        if self.active().marked {
            return Err(Error::Composing);
        }
        let p = self.active();
        let owner = Some((p.id, self.workspace.session(p.id)?.view(p.id)?.selection));
        let anchor = self
            .daily
            .blank
            .as_ref()
            .unwrap_or(&p.view)
            .read(cx)
            .query(gpui_rich::gpui::view::CaretBounds);
        self.show_field(None, None, String::new(), cx);
        let f = self.field.as_mut().unwrap();
        f.palette = Some(Palette {
            diary: self.daily.enabled && self.disk.store.is_some(),
            split_available: self.daily.current.is_none() && self.tabs[self.tab].len() == 2,
            owner,
            anchor,
            evidence: self.repo_evidence,
            escape_armed: typed_slash,
            ..Default::default()
        });
        cx.observe_in(&f.view, w, |h, v, w, cx| {
            let Some(menu) = h
                .field
                .as_mut()
                .filter(|f| f.view == v)
                .and_then(|f| f.palette.as_mut())
            else {
                return;
            };
            let composing = v.update(cx, |v, cx| v.marked_text_range(w, cx)).is_some();
            let query = v
                .read(cx)
                .document()
                .blocks()
                .first()
                .map(text)
                .unwrap_or_default();
            if menu.escape_armed && !composing && matches!(query, "/" | "／") {
                menu.composing = false;
                h.act(
                    Op::LiteralSlash(if query == "/" { "/" } else { "／" }),
                    w,
                    cx,
                );
                return;
            }
            if menu.composing != composing || menu.query != query {
                menu.escape_armed = false;
                menu.query = query.to_string();
                menu.composing = composing;
                menu.index = 0;
                cx.notify()
            }
        })
        .detach();
        Ok(())
    }
    pub(super) fn palette_op(
        &mut self,
        op: Op,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<()> {
        let f = self.field.as_ref().ok_or(Error::Missing)?;
        let menu = f.palette.as_ref().ok_or(Error::Missing)?;
        if menu.composing
            || f.view
                .update(cx, |v, cx| v.marked_text_range(w, cx))
                .is_some()
        {
            return Err(Error::Composing);
        }
        if matches!(op, Op::Cancel) {
            self.field = None;
            return Ok(());
        }
        let p = self.active();
        if f.revision != p.map.revision
            || menu.owner != Some((p.id, self.workspace.session(p.id)?.view(p.id)?.selection))
        {
            self.field = None;
            return Err(Error::Stale);
        }
        if let Op::CommandPage(next) = op {
            let pages = menu.entries().len().div_ceil(7);
            if pages > 1 {
                let page = (menu.index / 7 + if next { 1 } else { pages - 1 }) % pages;
                self.field.as_mut().unwrap().palette.as_mut().unwrap().index = page * 7;
            }
            return Ok(());
        }
        if let Op::LiteralSlash(ch) = op {
            self.field = None;
            if self.daily.unbound() {
                return self.materialize(ch, w, cx);
            }
            self.focus(w, cx);
            self.active().view.update(cx, |v, cx| {
                v.dispatch_command(RichCommand::InsertText(ch.into()), cx);
            });
            self.receive(self.side, false, None, cx)?;
            return Ok(());
        }
        let index = match op {
            Op::Apply | Op::Enter => menu.index,
            Op::Execute(index) => index,
            _ => return Err(Error::Range),
        };
        let Some(&(_, _, action)) = menu.entries().get(index) else {
            return Ok(());
        };
        self.field = None;
        self.prune |= matches!(action, Op::Copy | Op::CopyTree | Op::CopyRef);
        self.run(action, w, cx)
    }
}

impl Palette {
    pub fn chrome(n: usize) -> f32 {
        if n > 7 { 135. } else { 96. }
    }
    pub fn placement(
        &self,
        v: &RichDocumentView,
        w: &mut Window,
        cx: &Context<Desktop>,
        n: usize,
        side: usize,
        split: bool,
    ) -> (f32, f32, f32, f32) {
        use gpui_rich::gpui::view::{CaretBounds, ViewportBounds};
        let size = w.viewport_size();
        // Layout queries are for the last frame. Refresh once after a resize.
        let first = self.window.replace(Some(size));
        if first != Some(size) {
            cx.on_next_frame(w, |_, _, cx| cx.notify());
        }
        let Some(port) = v.query(ViewportBounds) else {
            let column = if split {
                (f32::from(size.width) - 8.).max(0.) / 2.
            } else {
                f32::from(size.width)
            };
            return (
                if split && side == 1 {
                    column + 8.
                } else {
                    (column - 800.).max(0.) / 2.
                },
                45.,
                column.min(336.),
                (f32::from(size.height) - 45.).max(0.),
            );
        };
        let width = f32::from(port.size.width.min(size.width)).min(336.);
        let left = f32::from(port.origin.x);
        let top = f32::from(port.origin.y);
        let end = f32::from(port.bottom().min(size.height));
        let caret = v
            .query(CaretBounds)
            .or(self.anchor.filter(|_| first.is_none()));
        let Some(c) = caret.filter(|c| port.contains(&c.center())) else {
            return (left, top, width, (end - top).clamp(0., 373.));
        };
        let x = f32::from(c.origin.x).clamp(left, (f32::from(port.right()) - width).max(left));
        let line = v
            .query(gpui_rich::model::query::SelectionState)
            .active_block_id
            .and_then(|id| v.query(gpui_rich::gpui::view::BlockBounds(id)))
            .filter(|b| {
                b.size.height <= px(21.1 * v.query(gpui_rich::gpui::view::ViewState).zoom)
                    && b.contains(&c.center())
            })
            .unwrap_or(c);
        let above = (f32::from(line.origin.y) - 4. - top).max(0.);
        let below = (end - f32::from(line.bottom()) - 4.).max(0.);
        let want = Self::chrome(n) + 34. * n.clamp(1, 7) as f32;
        if above.max(below) < 130. {
            return (left, top, width, (end - top).max(0.).min(want));
        }
        if below < want && above > below {
            let height = above.min(want);
            (x, top + above - height, width, height)
        } else {
            (x, f32::from(line.bottom()) + 4., width, below.min(want))
        }
    }
}
