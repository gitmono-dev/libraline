use super::*;

fn choice(label: &'static str, op: Op, active: bool, cx: &Context<Desktop>) -> impl IntoElement {
    let control = div().id(label);
    #[cfg(test)]
    let control = control.debug_selector(move || label.into());
    control
        .flex_none()
        .px_3()
        .h(px(32.))
        .flex()
        .items_center()
        .rounded_md()
        .cursor_pointer()
        .text_sm()
        .bg(rgb(if active { 0x137cbd } else { 0x30404d }))
        .text_color(rgb(if active { 0xffffff } else { 0xd8e1e8 }))
        .hover(move |s| s.bg(rgb(if active { 0x106ba3 } else { 0x394b59 })))
        .on_mouse_down(gpui_kit::MouseButton::Left, |_, w, _| w.prevent_default())
        .on_click(cx.listener(move |h, _, w, c| h.act(op, w, c)))
        .child(label)
}

impl Desktop {
    pub(super) fn settings_popup(
        &self,
        body: gpui_kit::Div,
        w: &Window,
        cx: &Context<Self>,
    ) -> gpui_kit::Div {
        let Some(f) = self.field.as_ref().filter(|f| f.settings) else {
            return body;
        };
        let width = (f32::from(w.viewport_size().width) - 48.).clamp(240., 940.);
        let height = (f32::from(w.viewport_size().height) - 64.).clamp(170., 506.);
        let wide = width >= 650.;
        let inset = if wide { 48. } else { 18. };
        let blue = rgb(0x93a6b4);
        let rail = div()
            .w(px(166.))
            .h_full()
            .bg(rgb(0x293742))
            .flex_none()
            .pt_6()
            .child(
                div()
                    .px_4()
                    .py_2()
                    .text_sm()
                    .text_color(blue)
                    .child("SETTINGS"),
            )
            .child(section(
                "Preferences",
                false,
                self.shortcut_filter.is_none(),
                cx,
            ))
            .child(section("Hotkeys", true, self.shortcut_filter.is_some(), cx));
        let divider = || div().my_5().h(px(1.)).bg(rgb(0x30404d));
        let hot = self.shortcut_filter.is_some();
        let content = div()
            .id("settings-content")
            .min_h_0()
            .flex_1()
            .overflow_y_scroll()
            .px(px(inset))
            .pt_4()
            .pb_3()
            .when(!hot && self.disk.store.is_some(), |panel| {
                panel
                    .child("Graph name")
                    .child(
                        div()
                            .mt_2()
                            .w_full()
                            .max_w(px(380.))
                            .h(px(38.))
                            .bg(rgb(0x182026))
                            .rounded_md()
                            .border_1()
                            .border_color(rgb(0x455b69))
                            .overflow_hidden()
                            .child(
                                gpui_kit::base::FocusableExt::focus_ring(
                                    RichEditor::new(&f.view),
                                    false,
                                )
                                .size_full(),
                            ),
                    )
                    .child(
                        div()
                            .mt_2()
                            .text_sm()
                            .text_color(blue)
                            .truncate()
                            .child(self.disk.path.display().to_string()),
                    )
                    .child(divider())
            })
            .when(!hot, |s| {
                s.child("Keyboard shortcuts").child(
                    div()
                        .mt_2()
                        .text_sm()
                        .text_color(blue)
                        .child("Use ⌘F here to search Hotkeys. Tab switches sections."),
                )
            });
        let content = if let Some(filter) = &self.shortcut_filter {
            let query = filter
                .read(cx)
                .document()
                .blocks()
                .first()
                .map(text)
                .unwrap_or_default()
                .trim()
                .to_lowercase();
            let mut found = 0;
            let mut group = "";
            let mut rows = div()
                .id(SharedString::from(format!("hotkeys-{query}")))
                .flex_1()
                .min_h_0()
                .overflow_y_scroll();
            for &(category, label, binding, alias) in HOTKEYS {
                if !format!("{category} {label} {binding} {alias}")
                    .to_lowercase()
                    .contains(&query)
                {
                    continue;
                }
                found += 1;
                if group != category {
                    group = category;
                    rows = rows.child(
                        div()
                            .mt_3()
                            .pb_1()
                            .text_xs()
                            .text_color(blue)
                            .child(category),
                    );
                }
                let row = div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .py_2()
                    .text_sm()
                    .border_b_1()
                    .border_color(rgb(0x30404d))
                    .child(div().flex_1().min_w_0().child(label))
                    .child(div().flex_none().text_color(rgb(0xb9d9ed)).child(binding));
                #[cfg(test)]
                let row = row.debug_selector(move || format!("hotkey-{label}"));
                rows = rows.child(row);
            }
            if found == 0 {
                rows = rows.child(div().mt_4().text_color(blue).child("No matching shortcuts"));
            }
            div()
                .flex()
                .flex_col()
                .min_h_0()
                .flex_1()
                .px(px(inset))
                .py_2()
                .child(
                    div()
                        .flex_none()
                        .h(px(34.))
                        .rounded_md()
                        .overflow_hidden()
                        .child(
                            gpui_kit::base::FocusableExt::focus_ring(
                                RichEditor::new(filter),
                                false,
                            )
                            .size_full(),
                        ),
                )
                .child(rows)
                .into_any_element()
        } else {
            content.into_any_element()
        };
        let panel = div()
            .relative()
            .flex()
            .flex_col()
            .flex_1()
            .min_w_0()
            .h_full()
            .child(
                div()
                    .flex_none()
                    .h(px(32.))
                    .flex()
                    .items_center()
                    .justify_between()
                    .pl(px(inset))
                    .pr_2()
                    .when(wide, |s| s.child(div().flex_1()))
                    .when(!wide, |s| {
                        s.child(section("Preferences", false, !hot, cx))
                            .child(section("Hotkeys", true, hot, cx))
                    })
                    .child(
                        div()
                            .id("close-settings")
                            .cursor_pointer()
                            .text_xl()
                            .px_2()
                            .text_color(blue)
                            .hover(|s| s.text_color(rgb(0xffffff)))
                            .on_click(cx.listener(|h, _, w, c| h.act(Op::Cancel, w, c)))
                            .child("×"),
                    ),
            )
            .child(content)
            .when(!hot && self.disk.store.is_some(), |panel| {
                panel.child(
                    div()
                        .flex_none()
                        .px(px(inset))
                        .py_3()
                        .flex()
                        .items_center()
                        .gap_2()
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .text_sm()
                                .text_color(rgb(0xffba91))
                                .child(self.status.clone()),
                        )
                        .child(choice("Cancel", Op::Cancel, false, cx))
                        .child(choice("Save", Op::Apply, true, cx)),
                )
            });
        let dialog = div().id("settings-dialog");
        #[cfg(test)]
        let dialog = dialog.debug_selector(|| "settings-dialog".into());
        let dialog = dialog
            .w(px(width))
            .h(px(height))
            .rounded_md()
            .shadow_lg()
            .overflow_hidden()
            .occlude()
            .flex()
            .text_size(px(15.))
            .text_color(rgb(0xe1e8ed))
            .bg(rgb(0x202b33))
            .when(self.disk.store.is_none(), |d| {
                d.track_focus(&self.nav_focus)
            })
            .capture_key_down(cx.listener(Self::key))
            .capture_action(cx.listener(|h, _: &gpui_rich::gpui::view::Indent, w, c| {
                c.stop_propagation();
                h.act(Op::ShortcutTab(h.shortcut_filter.is_none()), w, c);
            }))
            .capture_action(cx.listener(|h, _: &gpui_rich::gpui::view::Outdent, w, c| {
                c.stop_propagation();
                h.act(Op::ShortcutTab(h.shortcut_filter.is_none()), w, c);
            }))
            .when(wide, |s| s.child(rail))
            .child(panel);
        div().size_full().relative().child(body).child(
            div()
                .absolute()
                .inset_0()
                .occlude()
                .bg(gpui_kit::rgba(0x10161aa8))
                .flex()
                .items_center()
                .justify_center()
                .child(dialog),
        )
    }
}

fn section(
    label: &'static str,
    hotkeys: bool,
    active: bool,
    cx: &Context<Desktop>,
) -> impl IntoElement {
    let row = div().id(label);
    #[cfg(test)]
    let row = row.debug_selector(move || label.into());
    row.flex_none()
        .text_sm()
        .px_3()
        .py_2()
        .cursor_pointer()
        .border_l_2()
        .bg(rgb(if active { 0x202b33 } else { 0x293742 }))
        .border_color(rgb(if active { 0xa2bccd } else { 0x293742 }))
        .hover(|s| s.bg(rgb(0x344655)))
        .on_mouse_down(gpui_kit::MouseButton::Left, |_, w, _| w.prevent_default())
        .on_click(cx.listener(move |h, _, w, c| h.act(Op::ShortcutTab(hotkeys), w, c)))
        .child(label)
}

// Aliases are lookup terms only. The desktop always displays English labels.
const HOTKEYS: &[(&str, &str, &str, &str)] = &[
    ("In Settings", "Search hotkeys", "⌘F", "快捷键 搜索"),
    (
        "In Settings",
        "Switch settings section",
        "Tab / ⇧Tab",
        "切换分区",
    ),
    ("In Settings", "Discard changes", "Esc", "取消"),
    ("Graph preferences", "Apply graph name", "↵", "工作区名称"),
    (
        "Navigation",
        "Find a page or block",
        "⌘F",
        "查找 搜索 search",
    ),
    (
        "Navigation",
        "Create page from search",
        "⌘↵",
        "搜索新建 create",
    ),
    ("Navigation", "Page list", "⇧⌘B", "所有页面 pages"),
    ("Navigation", "New page", "⌘N", "新建页面"),
    ("Navigation", "Rename page", "⌘R", "重命名 标题"),
    ("Navigation", "Focus block", "⌘.", "聚焦 zoom"),
    ("Navigation", "Go back", "⌘,", "返回"),
    ("Navigation", "Open reference", "⌘L", "打开引用"),
    ("Navigation", "Settings", "⇧⌘,", "设置"),
    ("Writing", "Commands", "⌘/", "命令"),
    ("Writing", "Block menu", "⇧F10", "块菜单"),
    ("Writing", "Toggle task", "⌘↵", "任务 todo"),
    ("Writing", "Indent", "Tab", "缩进"),
    ("Writing", "Outdent", "⇧Tab", "减少缩进"),
    ("Writing", "Fold or unfold", "⌘↑ / ⌘↓", "折叠 展开"),
    ("Writing", "Move block", "⇧⌘↑ / ⇧⌘↓", "移动"),
    ("Writing", "Copy subtree", "⇧⌘C", "复制子树"),
    ("Writing", "Copy block reference", "⇧⌘L", "复制块引用"),
    ("Writing", "Paste plain text", "⇧⌘V", "粘贴纯文本"),
    ("Writing", "Soft break", "⇧↵", "换行"),
    ("Writing", "Undo", "⌘Z", "撤销"),
    ("Writing", "Redo", "⇧⌘Z", "重做"),
    ("Formatting", "Bold", "⌘B", "粗体"),
    ("Formatting", "Italic", "⌘I", "斜体"),
    ("Formatting", "Add link", "⌘K", "链接"),
    ("Formatting", "Highlight", "⇧⌘H", "高亮"),
    ("Formatting", "Strikethrough", "⇧⌘X", "删除线"),
    ("Formatting", "Inline code", "⌘E", "代码"),
    ("Formatting", "Code block", "⇧⌘E", "代码块"),
    ("Formatting", "Clear formatting", "⇧⌘K", "清除格式"),
    ("Formatting", "Headings 1–3", "⌥⌘1 / ⌥⌘2 / ⌥⌘3", "标题"),
    ("Formatting", "Body text", "⌥⌘0", "正文"),
    ("Window", "Split view", "⌘D", "分栏"),
    ("Window", "Switch pane", "⌘J", "切换栏"),
    ("Window", "Close pane or quit", "⌘W", "关闭"),
    ("Window", "Focus toolbar", "F6", "工具栏"),
    ("Graph", "Retry save", "⌘S", "保存"),
    ("Graph", "Open graph", "⌘O", "打开工作区"),
    ("Graph", "Export Markdown", "⇧⌘M", "导出"),
    ("Graph", "Back up graph", "⇧⌘S", "备份"),
    ("Graph", "Restore graph", "⇧⌘O", "恢复"),
    (
        "Active collaboration",
        "Emergency lock",
        "⌃⌘L",
        "紧急锁 协作",
    ),
];
