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
        let Some((f, lang)) = self.field.as_ref().and_then(|f| Some((f, f.settings?))) else {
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
                    .child(tr(cx, "SETTINGS", "设置")),
            )
            .child(
                div()
                    .px_4()
                    .py_2()
                    .bg(rgb(0x202b33))
                    .border_l_2()
                    .border_color(blue)
                    .child(tr(cx, "Preferences", "偏好设置")),
            );
        let mut choices = div().flex().flex_wrap().gap_2();
        for (option, label) in [
            (Language::System, tr(cx, "Follow system", "跟随系统")),
            (Language::English, "English"),
            (Language::Chinese, "简体中文"),
        ] {
            choices = choices.child(choice(label, Op::SetLanguage(option), lang == option, cx));
        }
        let divider = || div().my_5().h(px(1.)).bg(rgb(0x30404d));
        let mut content = div()
            .id("settings-content")
            .min_h_0()
            .flex_1()
            .overflow_y_scroll()
            .px(px(inset))
            .pt_4()
            .pb_3()
            .when(self.disk.store.is_some(), |panel| {
                panel
                    .child(tr(cx, "Graph name", "工作区名称"))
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
            .when(locale::temporary(cx), |s| {
                s.child(tr(
                    cx,
                    "No HOME directory. Language applies to this session only.",
                    "HOME 目录不可用，语言仅在本次运行生效。",
                ))
            })
            .child(tr(cx, "Language", "界面语言"))
            .child(div().mt_1().mb_3().text_sm().text_color(blue).child(tr(
                cx,
                "Applies to all local graphs. Unsupported system languages use English.",
                "对本机所有工作区生效。系统语言不受支持时使用英文。",
            )))
            .child(choices)
            .child(divider())
            .child(tr(cx, "Keyboard shortcuts", "快捷键"));
        for (label, key) in [
            (tr(cx, "Settings", "设置"), "⇧ ⌘ ,"),
            (tr(cx, "Commands", "命令菜单"), "⌘ /"),
            (tr(cx, "Find a page", "查找页面"), "⌘ F"),
        ] {
            content = content.child(
                div()
                    .mt_2()
                    .flex()
                    .justify_between()
                    .text_sm()
                    .text_color(blue)
                    .child(label)
                    .child(key),
            );
        }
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
                    .child(if wide {
                        ""
                    } else {
                        tr(cx, "Settings", "设置")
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
            .child(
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
                    .child(choice(tr(cx, "Cancel", "取消"), Op::Cancel, false, cx))
                    .child(choice(tr(cx, "Save", "保存"), Op::Apply, true, cx)),
            );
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
