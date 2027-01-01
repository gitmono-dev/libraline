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
    ("页面引用", "page reference [[", Op::InsertTrigger("[[")),
    ("块引用", "block reference ((", Op::InsertTrigger("((")),
    ("查找", "search view find", Op::Search),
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
    ("新建文档", "new page", Op::New),
    ("改名", "rename", Op::Rename),
    ("左右分栏", "split", Op::Split),
    ("关闭当前栏", "close pane", Op::Close),
    ("切换栏", "other", Op::Other),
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
            .filter(|(label, alias, op)| {
                label.to_ascii_lowercase().contains(&q)
                    || alias.contains(&q)
                    || command_row(label, *op).0.to_ascii_lowercase().contains(&q)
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
        self.show_filter("", cx);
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
                    Op::InsertTrigger(if query == "/" { "/" } else { "／" }),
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
                menu.last.set(None);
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
        let action = match op {
            Op::InsertTrigger(_) => op,
            Op::Apply | Op::Enter | Op::Execute(_) => {
                let index = if let Op::Execute(i) = op {
                    i
                } else {
                    menu.index
                };
                let Some(&(_, _, action)) = menu.entries().get(index) else {
                    return Ok(());
                };
                action
            }
            _ => return Err(Error::Range),
        };
        self.field = None;
        if let Op::InsertTrigger(ch) = action {
            if self.daily.unbound() {
                self.materialize(ch, w, cx)?;
                return self.complete();
            }
            self.focus(w, cx);
            self.active().view.update(cx, |v, cx| {
                v.dispatch_command(RichCommand::InsertText(ch.into()), cx);
            });
            self.receive(self.side, false, None, cx)?;
            return Ok(());
        }
        self.prune |= matches!(action, Op::Copy | Op::CopyTree | Op::CopyRef);
        self.run(action, w, cx)
    }
}

pub(super) struct Placement {
    pub left: f32,
    pub top: f32,
    pub width: f32,
    pub height: f32,
    pub input_x: f32,
    pub input_y: f32,
    pub input_width: f32,
}

impl Palette {
    pub fn placement(
        &self,
        host: &Desktop,
        w: &mut Window,
        cx: &Context<Desktop>,
        n: usize,
        split: bool,
    ) -> Placement {
        use gpui_rich::gpui::view::{CaretBounds, ViewportBounds};
        let size = w.viewport_size();
        let first = self.window.replace(Some(size));
        if first != Some(size) {
            cx.on_next_frame(w, |_, _, cx| cx.notify());
        }
        let v = host
            .daily
            .blank
            .as_ref()
            .unwrap_or(&host.active().view)
            .read(cx);
        // Rich-editor geometry is window-relative. The popup lives inside the writing pane.
        let rail = if host.sidebar_visible(size.width.into()) {
            appearance::RAIL
        } else {
            0.
        };
        let available = (f32::from(size.width) - rail).max(1.);
        let column = if split {
            (available - 8.) / 2.
        } else {
            available
        };
        let fallback = if split && host.side == 1 {
            column + 8.
        } else {
            0.
        };
        let port = v.query(ViewportBounds);
        let left = port
            .map_or(fallback, |b| f32::from(b.origin.x) - rail)
            .clamp(0., available - 1.);
        let right = port
            .map_or(fallback + column, |b| f32::from(b.right()) - rail)
            .clamp(left + 1., available);
        let width = (right - left).min(400.);
        // A daily block can be only one line tall; use the entire stream for the popup.
        let max_y = (f32::from(size.height) - 4.).max(1.);
        let (top, end) = if host.daily.current.is_some() {
            (
                appearance::TOP.min(max_y),
                (max_y - 36.).max(appearance::TOP.min(max_y)),
            )
        } else {
            let top = port
                .map_or(appearance::TOP, |b| f32::from(b.origin.y))
                .clamp(0., max_y);
            (
                top,
                port.map_or(max_y, |b| f32::from(b.bottom()))
                    .clamp(top, max_y),
            )
        };
        let caret = v
            .query(CaretBounds)
            .or(self
                .anchor
                .filter(|_| first.is_none() || first == Some(size)))
            .filter(|c| port.is_some_and(|p| p.contains(&c.center())));
        let line = caret
            .and_then(|c| {
                v.query(gpui_rich::model::query::SelectionState)
                    .active_block_id
                    .and_then(|id| v.query(gpui_rich::gpui::view::BlockBounds(id)))
                    .filter(|b| {
                        b.size.height <= px(21.1 * v.query(gpui_rich::gpui::view::ViewState).zoom)
                            && b.contains(&c.center())
                    })
            })
            .or(caret);
        let x = caret.map_or(left, |c| f32::from(c.origin.x) - rail);
        let start = line.map_or(top, |b| f32::from(b.origin.y)).clamp(top, end);
        let finish = line
            .map_or(top + 21., |b| f32::from(b.bottom()))
            .clamp(start, end);
        let above = (start - 4. - top).max(0.);
        let below = (end - finish - 4.).max(0.);
        let want = 10. + ROW * n.clamp(1, 9) as f32;
        let (y, height) = if below < want && above > below {
            let h = above.min(want);
            (start - 4. - h, h)
        } else {
            (finish + 4., below.min(want))
        };
        let input_width = (if self.composing {
            width
        } else {
            32. + self.query.chars().count() as f32 * 16.
        })
        .min(width);
        Placement {
            left: (x + 4.).clamp(left, (right - width).max(left)),
            top: y,
            width,
            height,
            input_x: x.clamp(left, (right - input_width).max(left)),
            input_y: ((start + finish) / 2. - 12.).max(0.),
            input_width,
        }
    }
}

pub(super) const ROW: f32 = 32.;
pub(super) fn command_row(
    label: &'static str,
    op: Op,
) -> (&'static str, &'static str, &'static str) {
    use Op::*;
    match op {
        Task => ("TODO", "Cmd-enter", "✓"),
        InsertTrigger("[[") => ("Page Reference", "[[", "⑂"),
        InsertTrigger("((") => ("Block Reference", "((", "⊹"),
        Search => ("Search View", "Cmd-f", "⌕"),
        Style(Format::H1) => ("Heading 1", "Cmd-alt-1", "H₁"),
        Style(Format::H2) => ("Heading 2", "Cmd-alt-2", "H₂"),
        Style(Format::H3) => ("Heading 3", "Cmd-alt-3", "H₃"),
        Style(Format::Body) => ("Normal Text", "Cmd-alt-0", "T"),
        Paragraph => ("Paragraph", "", "¶"),
        Proposal => ("Proposal", "", "◇"),
        Decision => ("Decision", "", "◆"),
        Source => ("Source", "", "≡"),
        CodeBlock => ("Code Block", "Cmd-shift-e", "{}"),
        Style(Format::Code) => ("Inline Code", "Cmd-e", "<>"),
        Style(Format::Bold) => ("Bold", "Cmd-b", "B"),
        Style(Format::Italic) => ("Italic", "Cmd-i", "I"),
        Style(Format::Strike) => ("Strikethrough", "Cmd-shift-x", "S"),
        Style(Format::Highlight) => ("Highlight", "Cmd-shift-h", "▰"),
        Style(Format::Clear) => ("Clear Formatting", "Cmd-shift-k", "×"),
        Link => ("Link", "Cmd-k", "↗"),
        Image => ("Image", "", "▧"),
        Formula => ("Formula", "", "∑"),
        Alias => ("Alias", "", "Aa"),
        Undo => ("Undo", "Cmd-z", "↶"),
        Redo => ("Redo", "Cmd-shift-z", "↷"),
        New => ("New Page", "Cmd-n", "+"),
        Split => ("Split View", "Cmd-d", "◫"),
        Diary => ("Daily Notes", "", "▦"),
        PickDay => ("Go to Date", "", "▦"),
        _ => (locale::english(label), "", "›"),
    }
}
