use super::*;
use gpui_kit::{
    InteractiveElement, IntoElement, KeyBinding, KeyDownEvent, ParentElement, Render, SharedString,
    StatefulInteractiveElement, Styled, div, rgb,
};

pub fn register(cx: &mut App) {
    use gpui_rich::gpui::view::*;
    let context = Some("RichDocument");
    cx.bind_keys([
        KeyBinding::new("tab", Indent, context),
        KeyBinding::new("shift-tab", Outdent, context),
        KeyBinding::new("left", MoveLeft, context),
        KeyBinding::new("right", MoveRight, context),
        KeyBinding::new("up", MoveUp, context),
        KeyBinding::new("down", MoveDown, context),
        KeyBinding::new("shift-left", SelectLeft, context),
        KeyBinding::new("shift-right", SelectRight, context),
        KeyBinding::new("shift-up", SelectUp, context),
        KeyBinding::new("shift-down", SelectDown, context),
        KeyBinding::new("home", MoveLineStart, context),
        KeyBinding::new("end", MoveLineEnd, context),
        KeyBinding::new("shift-home", SelectLineStart, context),
        KeyBinding::new("shift-end", SelectLineEnd, context),
        KeyBinding::new("pageup", PageUp, context),
        KeyBinding::new("pagedown", PageDown, context),
        KeyBinding::new("backspace", Backspace, context),
        KeyBinding::new("delete", Delete, context),
        KeyBinding::new("alt-left", MoveWordLeft, context),
        KeyBinding::new("alt-right", MoveWordRight, context),
        KeyBinding::new("alt-shift-left", SelectWordLeft, context),
        KeyBinding::new("alt-shift-right", SelectWordRight, context),
        KeyBinding::new("cmd-left", MoveLineStart, context),
        KeyBinding::new("cmd-right", MoveLineEnd, context),
        KeyBinding::new("cmd-shift-left", SelectLineStart, context),
        KeyBinding::new("cmd-shift-right", SelectLineEnd, context),
        KeyBinding::new("cmd-a", SelectAll, context),
        KeyBinding::new("cmd-alt-up", MoveDocStart, context),
        KeyBinding::new("cmd-alt-down", MoveDocEnd, context),
        KeyBinding::new("alt-backspace", BackspaceWord, context),
        KeyBinding::new("alt-delete", DeleteWord, context),
    ]);
}
impl Desktop {
    fn cycle_menu(&mut self, down: bool, cx: &mut Context<Self>) {
        if self.active().marked {
            return;
        }
        if let Some(search) = self.field.as_mut().and_then(|f| f.search.as_mut()) {
            if !search.composing {
                search.cycle(down);
                cx.stop_propagation();
                cx.notify();
            }
            return;
        }
        if let Some(m) = &mut self.menu {
            let n = m.items.len();
            if n > 0 {
                m.index = (m.index + if down { 1 } else { n - 1 }) % n;
            }
            cx.stop_propagation();
            cx.notify();
        }
    }
    fn key(&mut self, e: &KeyDownEvent, w: &mut Window, cx: &mut Context<Self>) {
        let k = &e.keystroke;
        let key = k.key.as_str();
        let cmd = k.modifiers.platform;
        let shift = k.modifiers.shift;
        #[cfg(debug_assertions)]
        if cmd
            && key == "s"
            && std::env::args_os().nth(1).as_deref() == Some(std::ffi::OsStr::new("--ll05-ime"))
        {
            self.inspect_probe(cx);
            cx.stop_propagation();
            return;
        }
        if cmd && key == "q" {
            self.intent(Intent::Quit, false, w, cx);
            cx.notify();
            cx.stop_propagation();
            return;
        }
        if self.disk.confirm.is_some() && key == "escape" {
            self.act(Op::CancelExit, w, cx);
            cx.stop_propagation();
            return;
        }
        if let Some(f) = &self.field {
            if f.view
                .update(cx, |v, cx| v.marked_text_range(w, cx))
                .is_some()
            {
                return;
            }
            match (cmd, key) {
                (false, "up" | "down") if f.search.is_some() => self.cycle_menu(key == "down", cx),
                (false, "escape") => self.act(Op::Cancel, w, cx),
                (_, "enter") => self.act(Op::Apply, w, cx),
                (true, "v") => {
                    if let Some(s) = cx.read_from_clipboard().and_then(|item| item.text()) {
                        f.view.update(cx, |v, cx| {
                            v.dispatch_command(
                                RichCommand::InsertText(s.replace(['\r', '\n'], " ")),
                                cx,
                            );
                        });
                    }
                }
                _ => return,
            }
            cx.stop_propagation();
            return;
        }
        if self.active().marked {
            return;
        }
        if !cmd && let Some(menu) = &mut self.menu {
            let n = menu.items.len();
            match key {
                "escape" => self.menu = None,
                "enter" => {
                    let i = menu.index;
                    if n > 0 {
                        self.act(Op::Choose(i), w, cx)
                    }
                }
                "up" if n > 0 => menu.index = (menu.index + n - 1) % n,
                "down" if n > 0 => menu.index = (menu.index + 1) % n,
                _ => return,
            }
            cx.notify();
            cx.stop_propagation();
            return;
        }
        let op = match (cmd, shift, key) {
            (true, false, "f") => Op::Search,
            (true, false, "l") => Op::Follow,
            (true, true, "l") => Op::CopyRef,

            (true, false, "s") => Op::Save,
            (true, true, "m") => Op::Export,
            (true, true, "s") => Op::Backup,
            (true, true, "o") => Op::Restore,
            (true, false, "o") => Op::OpenWorkspace,
            (true, false, "k") => Op::Link,
            (true, true, "e") => Op::CodeBlock,
            (true, false, "b") => Op::Style(Format::Bold),
            (true, false, "i") => Op::Style(Format::Italic),
            (true, true, "x") => Op::Style(Format::Strike),
            (true, true, "h") => Op::Style(Format::Highlight),
            (true, false, "e") => Op::Style(Format::Code),
            (true, true, "k") => Op::Style(Format::Clear),
            (true, _, "1") if k.modifiers.alt => Op::Style(Format::H1),
            (true, _, "2") if k.modifiers.alt => Op::Style(Format::H2),
            (true, _, "3") if k.modifiers.alt => Op::Style(Format::H3),
            (true, _, "0") if k.modifiers.alt => Op::Style(Format::Body),
            (true, _, "n") => Op::New,
            (true, _, "r") => Op::Rename,
            (true, _, "d") => Op::Split,
            (true, _, "j") => Op::Other,
            (true, _, "w") => Op::Close,
            (true, false, "z") => Op::Undo,
            (true, true, "z") => Op::Redo,
            (true, true, "up") => Op::Up,
            (true, true, "down") => Op::Down,
            (true, false, "up" | "down") => Op::Fold,
            (true, _, ".") => Op::Zoom,
            (true, _, ",") => Op::Back,
            (true, _, "enter") => Op::Task,
            (true, true, "backspace") => Op::Delete,
            (true, false, "c") => Op::Copy,
            (true, true, "c") => Op::CopyTree,
            (true, false, "v") => Op::Paste,
            (true, true, "v") => Op::Plain,
            (false, false, "enter") => Op::Enter,
            (false, true, "enter") => Op::Break,
            (false, false, "tab") => Op::Indent,
            (false, true, "tab") => Op::Outdent,
            _ => return,
        };
        cx.stop_propagation();
        self.act(op, w, cx)
    }
    fn backspace(
        &mut self,
        _: &gpui_rich::gpui::view::Backspace,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.field.is_some() || self.active().marked {
            return;
        }
        let p = self.active();
        if let Some(s) = p.map.selection(p.view.read(cx))
            && s.anchor == s.focus
            && s.focus.gap == 0
        {
            cx.stop_propagation();
            self.act(Op::Merge, w, cx)
        }
    }
}
fn button(
    label: impl Into<SharedString>,
    op: Op,
    active: bool,
    cx: &Context<Desktop>,
) -> impl IntoElement {
    let label = label.into();
    div()
        .id(label.clone())
        .flex_none()
        .rounded_md()
        .px_2()
        .py_1()
        .cursor_pointer()
        .bg(rgb(if active { 0xddeeea } else { 0xf2f5f7 }))
        .text_color(rgb(if active { 0x146955 } else { 0x415465 }))
        .text_sm()
        .hover(|s| s.bg(rgb(0xe0e9ef)))
        .on_click(cx.listener(move |this, _, w, cx| this.act(op, w, cx)))
        .child(label)
}
fn bar() -> gpui_kit::Div {
    div()
        .flex()
        .items_center()
        .gap_2()
        .px_4()
        .py_2()
        .flex_none()
}
impl Render for Desktop {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        use Op::*;
        let p = self.active();
        let session = self.workspace.session(p.id).unwrap();
        let d = session.doc();
        let state = session.view(p.id).unwrap();
        let current = state.selection.and_then(|s| d.block(s.focus.block).ok());
        let kind = current.map(|b| &b.content.kind);
        let split = self.tabs[self.tab].len() == 2;
        w.set_window_title(&format!(
            "{} — LibraLine · r{} · {} 栏{}",
            d.title,
            d.revision,
            self.side + 1,
            if p.marked { " · 拼音" } else { "" }
        ));
        let mut tabs = bar()
            .id("tabs")
            .overflow_x_scroll()
            .bg(rgb(0xf2f5f7))
            .child(div().px_2().text_lg().child("LibraLine"))
            .child(button("查找 ⌘F", Search, false, cx))
            .child(button("新工作区", CreateWorkspace, false, cx))
            .child(button("打开 ⌘O", OpenWorkspace, false, cx))
            .child(button("保存 ⌘S", Save, false, cx))
            .child(button("导出 MD", Export, false, cx))
            .child(button("备份", Backup, false, cx))
            .child(button("恢复", Restore, false, cx))
            .child(button("＋ 文档", New, false, cx));
        for (i, t) in self.tabs.iter().enumerate() {
            let name = &self.workspace.session(t[0].id).unwrap().doc().title;
            tabs = tabs.child(button(
                format!(
                    "{}  {name}{}",
                    i + 1,
                    if self.workspace.session(t[0].id).unwrap().dirty() {
                        " •"
                    } else {
                        ""
                    }
                ),
                Show(i),
                i == self.tab,
                cx,
            ))
        }
        let mut root = div()
            .size_full()
            .flex()
            .flex_col()
            .bg(rgb(0xffffff))
            .text_color(rgb(0x263b49))
            .font_family("PingFang SC")
            .capture_key_down(cx.listener(Self::key))
            .capture_action(
                cx.listener(|h, _: &gpui_rich::gpui::view::MoveDown, _, cx| h.cycle_menu(true, cx)),
            )
            .capture_action(
                cx.listener(|h, _: &gpui_rich::gpui::view::MoveUp, _, cx| h.cycle_menu(false, cx)),
            )
            .capture_action(cx.listener(Self::backspace))
            .capture_action(
                cx.listener(|this, _: &gpui_rich::gpui::view::Indent, w, cx| {
                    cx.stop_propagation();
                    this.act(Indent, w, cx)
                }),
            )
            .capture_action(
                cx.listener(|this, _: &gpui_rich::gpui::view::Outdent, w, cx| {
                    cx.stop_propagation();
                    this.act(Outdent, w, cx)
                }),
            )
            .child(tabs);
        if self.disk.confirm.is_some() {
            let dirty = self
                .tabs
                .iter()
                .filter(|t| self.workspace.session(t[0].id).unwrap().dirty())
                .count();
            root = root.child(
                bar()
                    .child(format!("工作区有 {dirty} 份未保存文档"))
                    .child(button("保存一份并留在此处", SaveDirty, true, cx))
                    .child(button("放弃全部并继续", DiscardAll, false, cx))
                    .child(button("取消 Esc", CancelExit, false, cx)),
            );
        }

        if let Some(f) = &self.field {
            root = root.child(
                bar()
                    .child(if f.search.is_some() {
                        "搜索工作区"
                    } else if let Some(detail) = &f.detail {
                        detail.label()
                    } else if f.source.is_some() {
                        "类型 | 标签 | 定位符"
                    } else {
                        "文档标题"
                    })
                    .child(
                        gpui_kit::base::FocusableExt::focus_ring(RichEditor::new(&f.view), false)
                            .flex_1()
                            .h(px(76.)),
                    )
                    .child(button("确定 ↵", Apply, true, cx))
                    .child(button("取消", Cancel, false, cx)),
            );
        } else {
            let mut title = bar()
                .child(div().text_xl().flex_1().truncate().child(d.title.clone()))
                .child(button("改名", Rename, false, cx))
                .child(button("撤销", Undo, false, cx))
                .child(button("重做", Redo, false, cx));
            title = if split {
                title
                    .child(button("切换栏 ⌘J", Other, true, cx))
                    .child(button("关闭栏 ⌘W", Close, false, cx))
            } else {
                title.child(button("左右分栏 ⌘D", Split, true, cx))
            };
            let mut tools = bar()
                .id("tools")
                .overflow_x_scroll()
                .child(button(
                    "正文",
                    Paragraph,
                    matches!(kind, Some(Kind::Paragraph)),
                    cx,
                ))
                .child(button(
                    "任务",
                    Task,
                    matches!(kind, Some(Kind::Task { .. })),
                    cx,
                ));
            if let Some(Kind::Task { done }) = kind {
                tools = tools.child(button(
                    if *done { "☑ 已完成" } else { "☐ 待办" },
                    Toggle,
                    *done,
                    cx,
                ))
            }
            tools = tools
                .child(button(
                    "提案",
                    Proposal,
                    matches!(kind, Some(Kind::Proposal)),
                    cx,
                ))
                .child(button(
                    "决定",
                    Decision,
                    matches!(kind, Some(Kind::Decision)),
                    cx,
                ))
                .child(button(
                    "资料",
                    Source,
                    matches!(kind, Some(Kind::Source { .. })),
                    cx,
                ))
                .child(button("上移", Up, false, cx))
                .child(button("下移", Down, false, cx))
                .child(button(
                    if current.is_some_and(|b| state.folded.contains(&b.id)) {
                        "展开"
                    } else {
                        "折叠"
                    },
                    Fold,
                    false,
                    cx,
                ))
                .child(button("聚焦", Zoom, p.root.is_some(), cx))
                .child(button("复制子树", CopyTree, false, cx));
            let (mut marks, heading) = state
                .selection
                .and_then(|s| d.common_styles(s).ok())
                .unwrap_or_else(|| (Marks::default(), Some(libraline_core::Style::Body)));
            if let Some(typing) = &p.typing
                && state.selection.is_none_or(|s| s.anchor == s.focus)
            {
                marks = typing.clone()
            }
            let mut formats = bar().id("formats").overflow_x_scroll();
            for (label, fmt) in [
                ("H1", Format::H1),
                ("H2", Format::H2),
                ("H3", Format::H3),
                ("常规", Format::Body),
                ("粗体 ⌘B", Format::Bold),
                ("斜体 ⌘I", Format::Italic),
                ("删除线", Format::Strike),
                ("高亮", Format::Highlight),
                ("行内代码", Format::Code),
                ("清除样式", Format::Clear),
            ] {
                let active = fmt.heading().map_or_else(
                    || fmt.active(&marks),
                    |style| heading.as_ref() == Some(&style),
                );
                formats = formats.child(button(label, Style(fmt), active, cx));
            }
            let media = bar()
                .id("media")
                .overflow_x_scroll()
                .child(button(
                    "代码块",
                    CodeBlock,
                    current.is_some_and(|b| {
                        matches!(b.content.style, libraline_core::Style::Code { .. })
                    }),
                    cx,
                ))
                .child(button("链接 ⌘K", Link, marks.href.is_some(), cx))
                .child(button("打开链接", OpenLink, false, cx))
                .child(button("移除链接", Unlink, false, cx))
                .child(button("公式", Formula, false, cx))
                .child(button("本地图片", Image, false, cx))
                .child(button("替代文本", ImageAlt, false, cx))
                .child(button("粘贴", Paste, false, cx))
                .child(button("粘贴纯文本", Plain, false, cx));
            let media = media
                .child(button("复制引用", CopyRef, false, cx))
                .child(button("打开引用", Follow, false, cx))
                .child(button("别名", Alias, false, cx))
                .child(button("移除引用", RemoveRef, false, cx))
                .child(button("块反链", Backlinks(false), false, cx))
                .child(button("页反链", Backlinks(true), false, cx))
                .child(button("返回 ⌘,", Back, false, cx));
            root = root.child(title).child(tools).child(formats).child(media);
            if let Some(m) = &self.menu {
                let mut list = div()
                    .flex()
                    .flex_col()
                    .bg(rgb(0xf0f6fa))
                    .px_3()
                    .text_sm()
                    .child(format!(
                        "{} · {} 项   ↑↓ 选择   ↵ 确定   Esc 取消",
                        m.heading,
                        m.items.len()
                    ));
                for (i, (_, label, allowed)) in m
                    .items
                    .iter()
                    .enumerate()
                    .skip(m.index.saturating_sub(2))
                    .take(4)
                {
                    list = list.child(bar().id(("option", i)).overflow_x_scroll().child(button(
                        format!(
                            "{}  {}{}",
                            i + 1,
                            if *allowed {
                                ""
                            } else {
                                "请先保存来源 · "
                            },
                            label
                        ),
                        Choose(i),
                        i == m.index,
                        cx,
                    )));
                }
                root = root.child(list);
            }

            if let Some(Kind::Source {
                category,
                label,
                locator,
            }) = kind
            {
                root = root.child(
                    bar()
                        .text_sm()
                        .text_color(rgb(0x20618b))
                        .child(format!("{category}  /  {label}    {locator}")),
                );
            }
        }
        if let Some(search) = self.field.as_ref().and_then(|f| f.search.as_ref()) {
            let total = search.hits.len();
            let summary = if search.composing {
                "正在输入".into()
            } else if search.query.trim().is_empty() {
                "输入标题或正文片段".into()
            } else if total == 0 {
                "没有匹配项".into()
            } else {
                format!(
                    "第 {} / {total} 项    ↑↓ 选择   ↵ 打开    Esc 取消",
                    search.index + 1
                )
            };
            let mut header = bar().px_3().text_sm().child(summary);
            if total > 8 {
                header = header
                    .child(button("上一页", SearchPage(false), false, cx))
                    .child(button("下一页", SearchPage(true), false, cx))
            }
            let mut results = div()
                .id("search-results")
                .flex()
                .flex_col()
                .min_h_0()
                .overflow_y_scroll()
                .px_3();
            for (i, hit) in search
                .hits
                .iter()
                .enumerate()
                .skip(search.index / 8 * 8)
                .take(8)
            {
                let kind = if hit.target.block.is_some() {
                    "块"
                } else {
                    "页面"
                };
                let label = format!(
                    "{}  {kind}   {}",
                    i + 1,
                    search.describe(hit).replace(['\r', '\n'], " ")
                );
                results = results.child(bar().id(("result", i)).overflow_x_scroll().child(button(
                    label,
                    Found(hit.target),
                    i == search.index,
                    cx,
                )));
            }
            root = root.child(header).child(results);
        }
        if self.field.is_some() {
            return root.child(bar().text_sm().child(self.status.clone()));
        }
        let mut panes = div().flex().flex_1().min_h_0().px_3().gap_2();
        for (i, pane) in self.tabs[self.tab].iter().enumerate() {
            let mut path = bar().text_sm().text_color(rgb(0x547382));
            if let Some(id) = pane.root {
                path = path
                    .child(button(
                        format!("‹ 返回整页 {}", i + 1),
                        ReturnPane(i),
                        false,
                        cx,
                    ))
                    .child(
                        div()
                            .truncate()
                            .child(d.block(id).unwrap().content.body.plain()),
                    );
            } else {
                path = path.child(format!(
                    "{}  /  {} 块",
                    if split {
                        if i == 0 { "左栏" } else { "右栏" }
                    } else {
                        "整页"
                    },
                    d.blocks.len()
                ))
            }
            panes = panes.child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .border_t_2()
                    .border_color(rgb(if self.side == i { 0x4a9989 } else { 0xe3eaed }))
                    .child(path)
                    .child(
                        gpui_kit::base::FocusableExt::focus_ring(
                            RichEditor::new(&pane.view),
                            false,
                        )
                        .flex_1()
                        .size_full(),
                    ),
            )
        }
        root.child(panes).child(
            bar()
                .bg(rgb(0xf6f8f9))
                .text_sm()
                .text_color(rgb(0x587080))
                .child(format!(
                    "{}  ·  {}  ·  r{}    {}    {}",
                    self.disk
                        .path
                        .file_name()
                        .and_then(|v| v.to_str())
                        .unwrap_or("未选工作区"),
                    if self.disk.uncertain.contains(&d.id) {
                        "结果待确认 · 未保存"
                    } else if self.disk.pending.contains_key(&d.id) {
                        "保存中 · 未保存"
                    } else if session.dirty() {
                        "未保存"
                    } else {
                        "已保存"
                    },
                    d.revision,
                    if p.marked {
                        "正在组合输入"
                    } else {
                        "Tab 缩进    ⇧↵ 换行    ⌘↵ 任务    ⌘. 聚焦    ⌘, 返回"
                    },
                    self.status
                )),
        )
    }
}
