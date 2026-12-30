//! LL-03. One isolated fixture, never a product storage format.
use gpui_kit::{
    App, AppContext, Bounds, Context, Entity, EntityInputHandler, Focusable, InteractiveElement,
    IntoElement, KeyDownEvent, ParentElement, Render, Styled, Window, WindowBounds, WindowOptions,
    div, px, rgb, size,
};
use gpui_rich::{
    model::{
        block::ListKind,
        payload::CustomPayload,
        query::SelectionState,
        style::RgbaColor,
        transaction::{Step, Transaction},
    },
    prelude::*,
};
use libraline_editor_spike::{Reject, check_revision};
use std::{fs, path::PathBuf, time::Instant};

fn file(name: &str) -> PathBuf {
    let exe = std::env::current_exe().unwrap();
    let dir = exe.ancestors().nth(4).unwrap();
    assert!(
        dir.file_name()
            .unwrap()
            .to_string_lossy()
            .starts_with("ll03."),
        "launch via package-mac.sh"
    );
    dir.join(name)
}
fn preview(doc: &Document) -> String {
    for row in doc.blocks() {
        if let Some(body) = row.kind().inline_content() {
            for entry in &body.objects {
                if let InlineObject::Custom { kind, data } = &entry.object
                    && kind.as_ref() == "reference"
                    && let Some(target) = data.raw_json().and_then(|v| v["target"].as_str())
                {
                    let text = if target == "Q00000000001" {
                        "只显示摘要"
                    } else {
                        "目标不存在"
                    };
                    return format!("引用预览   ·   {target}   /   {text}");
                }
            }
        }
    }
    "未找到引用".into()
}
fn fixture() -> Document {
    let mut doc = Document::new();
    let list = doc.alloc_list_id();
    for (i, line) in include_str!("../../../tests/fixtures/work-note/long.md")
        .lines()
        .enumerate()
    {
        let mut body = InlineContent::empty();
        body.push_text(
            line.trim_start_matches("- "),
            InlineStyle::default()
                .with_font_family("PingFang SC")
                .with_font_size(11.),
        );
        if i == 2 {
            body.push_text(
                "  中文🧭格式",
                InlineStyle::bold()
                    .with_italic(true)
                    .with_background(RgbaColor::rgb(255, 239, 144)),
            );
        }
        if i == 3 {
            body.push_text(
                "  ((Q))",
                InlineStyle::default().with_link("libraline://A/Q00000000001"),
            );
            body.push_object(
                InlineObject::Custom {
                    kind: "reference".into(),
                    data: CustomPayload::from_json(serde_json::json!({"target":"Q00000000001"})),
                },
                Default::default(),
            );
        }
        doc.add_list_item(list, ListKind::Bullet, 0, None, body);
    }
    doc
}
fn move_row(view: &mut RichDocumentView, down: bool, cx: &mut Context<RichDocumentView>) {
    let s = view.query(SelectionState);
    let rows = view.document().blocks();
    let Some(index) = rows.iter().position(|r| Some(r.id()) == s.active_block_id) else {
        return;
    };
    let Some(dest) = index
        .checked_add_signed(if down { 1 } else { -1 })
        .filter(|i| *i < rows.len())
    else {
        return;
    };
    let tx = Transaction::new(vec![
        Step::RemoveBlock { index },
        Step::InsertBlock {
            index: dest,
            block: rows[index].clone(),
        },
    ])
    .with_selections(s.selection.clone(), s.selection);
    view.apply_transaction(tx, true, cx);
}
#[cfg(target_os = "macos")]
fn timestamp() -> Option<f64> {
    use objc2_app_kit::{NSApplication, NSEventType};
    let event = NSApplication::sharedApplication(objc2::MainThreadMarker::new()?).currentEvent()?;
    (event.r#type() == NSEventType::KeyDown).then(|| event.timestamp())
}
#[cfg(target_os = "macos")]
fn uptime() -> f64 {
    objc2_foundation::NSProcessInfo::processInfo().systemUptime()
}
#[cfg(not(target_os = "macos"))]
fn timestamp() -> Option<f64> {
    None
}
#[cfg(not(target_os = "macos"))]
fn uptime() -> f64 {
    unreachable!()
}

#[derive(Default)]
struct Metrics {
    start: Option<f64>,
    last: f64,
    mutated: bool,
    times: Vec<u128>,
    error: bool,
}
struct Probe {
    view: Entity<RichDocumentView>,
    rev: u64,
    rejected: usize,
    expanded: bool,
    metrics: Option<Metrics>,
    opened: Option<Instant>,
    status: String,
}
impl Probe {
    fn external(
        &self,
        expected: u64,
        command: RichCommand,
        cx: &mut Context<Self>,
    ) -> Result<(), Reject> {
        check_revision(self.rev, expected)?;
        self.view
            .update(cx, |v, cx| v.dispatch_programmatic_command(command, cx));
        Ok(())
    }

    fn new(window: &mut Window, cx: &mut Context<Self>, started: Instant) -> Self {
        let doc = match fs::read(file("probe.json")) {
            Ok(bytes) => serde_json::from_slice(&bytes).expect("invalid probe snapshot"),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => fixture(),
            Err(e) => panic!("{e}"),
        };
        let first = &doc.blocks()[0];
        let caret = DocumentSelection::caret(
            DocPos::top_level(
                first.id(),
                first.kind().inline_content().unwrap().text.len(),
            ),
            Affinity::Downstream,
        );
        let view = cx.new(|cx| {
            let mut v = RichDocumentView::new_with_config(
                doc,
                ViewConfig::default().with_policy(InteractionPolicy::editable()),
                cx,
            );
            v.dispatch_command(RichCommand::SetSelection(Some(Box::new(caret))), cx);
            v
        });
        window.focus(&view.read(cx).focus_handle(cx), cx);
        cx.subscribe(&view, |this, _, event: &RichDocumentEvent, cx| {
            if matches!(event, RichDocumentEvent::DocumentMutated { .. }) {
                this.rev += 1;
                if let Some(m) = &mut this.metrics {
                    m.start = timestamp();
                    m.error |= m.mutated || m.start.is_none_or(|t| t <= m.last);
                    m.last = m.start.unwrap_or_default();
                    m.mutated = true;
                }
                cx.notify();
            }
        })
        .detach();
        cx.observe_in(&view, window, |this, v, w, cx| {
            let range = v.update(cx, |v, cx| v.marked_text_range(w, cx));
            if let Some(range) = range {
                // Inject at the actual host boundary while macOS still owns the marked text.
                let selection = v.read(cx).query(SelectionState).selection;
                let result =
                    this.external(this.rev - 1, RichCommand::InsertText("STALE".into()), cx);
                assert_eq!(result, Err(Reject::Stale));
                assert_eq!(selection, v.read(cx).query(SelectionState).selection);
                assert_eq!(
                    Some(range.clone()),
                    v.update(cx, |v, cx| v.marked_text_range(w, cx))
                );
                this.rejected += 1;
                this.status = format!("拼音 {:?} · 旧修订已拒绝", range);
                cx.notify();
            }
        })
        .detach();
        Self {
            view,
            rev: 1,
            rejected: 0,
            expanded: false,
            metrics: None,
            opened: Some(started),
            status: "".into(),
        }
    }
    #[cfg(target_os = "macos")]
    fn paste(&mut self, _: &gpui_rich::gpui::view::Paste, _: &mut Window, cx: &mut Context<Self>) {
        // Only inspect public.html on a paste gesture. Retain the editor's native
        // structured fragment route for in-app copies and plain paste shortcuts.
        #[cfg(target_os = "macos")]
        {
            use objc2_app_kit::NSPasteboard;
            let item = cx.read_from_clipboard();
            if item.as_ref().is_none_or(|i| i.metadata().is_none())
                && let Some(html) = NSPasteboard::generalPasteboard()
                    .stringForType(&objc2_foundation::NSString::from_str("public.html"))
            {
                let plain_text = item.and_then(|i| i.text());
                self.view.update(cx, |v, cx| {
                    v.dispatch_command(
                        RichCommand::PasteHtml {
                            html: html.to_string(),
                            plain_text,
                        },
                        cx,
                    )
                });
                cx.stop_propagation();
                cx.notify();
                self.status = "HTML · public.html".into();
            }
        }
    }
    fn key(&mut self, e: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        let k = &e.keystroke;
        let key = k.key.as_str();
        if k.modifiers.platform && key == "q" {
            cx.quit();
            return;
        }
        if k.modifiers.platform && key == "s" {
            let bytes = serde_json::to_vec(self.view.read(cx).document()).unwrap();
            fs::write(file("probe.json"), bytes).unwrap();
            let v = self.view.read(cx);
            let sel = v.query(SelectionState);
            let info = serde_json::json!({"revision":self.rev,"rejections":self.rejected,
            "selection":sel.selection,"status":self.status,"expanded":self.expanded,
            "source":cx.keyboard_layout().id(),"preview":preview(v.document()),
            "samples":self.metrics.as_ref().map(|m|m.times.len())});
            fs::write(
                file("state.json"),
                serde_json::to_vec_pretty(&info).unwrap(),
            )
            .unwrap();
        } else if k.modifiers.alt && k.modifiers.platform {
            match key {
                "up" | "down" => self.view.update(cx, |v, cx| move_row(v, key == "down", cx)),
                "h" => {
                    self.view.update(cx, |v, cx| {
                        v.dispatch_command(
                            RichCommand::SetInlineStyle(
                                InlineStyle::default()
                                    .with_background(RgbaColor::rgb(255, 239, 144)),
                            ),
                            cx,
                        )
                    });
                }
                "p" => {
                    self.metrics = Some(Metrics::default());
                    self.status = "采样中".into();
                }
                "r" => self.expanded = !self.expanded,
                _ => return,
            }
        } else {
            return;
        }
        cx.stop_propagation();
        cx.notify();
    }
}
impl Render for Probe {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let mut sample = None;
        if let Some(m) = &mut self.metrics
            && m.mutated
        {
            m.mutated = false;
            sample = m.start.take();
        }
        let open = self.opened.take();
        if open.is_some() || sample.is_some() {
            let weak = cx.weak_entity();
            w.on_next_frame(move |_, cx| {
                let _ = weak.update(cx, |this, cx| {
                    if let Some(t) = open {
                        this.status = format!("打开 {} ms", t.elapsed().as_millis());
                    }
                    if let (Some(t), Some(m)) = (sample, &mut this.metrics) {
                        let elapsed = uptime() - t;
                        m.error |= elapsed < 0.;
                        m.times.push((elapsed * 1_000_000.).round() as u128);
                        assert!(m.times.len() <= 100);
                        if m.times.len() == 100 {
                            let doc = this.view.read(cx).document();
                            m.error |= doc.blocks().len() != 1000
                                || doc.blocks()[0].kind().inline_content().unwrap().text
                                    != format!("记录 0001 • 摘要{}", "abcdefghij".repeat(10))
                                || this.rev != 101;
                            fs::write(file("times.json"), serde_json::to_vec(&m.times).unwrap())
                                .unwrap();
                            m.times.sort_unstable();
                            this.status = format!("p95 {} µs · 异常 {}", m.times[94], m.error);
                            fs::write(file("result.txt"), &this.status).unwrap();
                            this.metrics = None;
                        }
                    }
                    cx.notify();
                });
            });
        }
        let v = self.view.read(cx);
        let n = self.metrics.as_ref().map_or(0, |m| m.times.len());
        let title = format!(
            "LibraLine • {} • r{} • IME {} • n={} • {}",
            cx.keyboard_layout().name(),
            self.rev,
            self.rejected,
            n,
            self.status
        );
        w.set_window_title(&title);
        let mut layout = div()
            .size_full()
            .flex()
            .flex_col()
            .bg(rgb(0xffffff))
            .text_color(rgb(0x273849))
            .capture_key_down(cx.listener(Self::key))
            .child(div().p_3().text_sm().child(format!(
                "LibraLine   /   {} 块   ·   r{}   ·   拒绝 {}   ·   采样 {}   {}",
                v.document().blocks().len(),
                self.rev,
                self.rejected,
                n,
                self.status
            )));
        #[cfg(target_os = "macos")]
        {
            layout = layout.capture_action(cx.listener(Self::paste));
        }
        if self.expanded {
            layout = layout.child(div().p_3().bg(rgb(0xf1f6fa)).child(preview(v.document())));
        }
        layout.child(
            gpui_kit::base::FocusableExt::focus_ring(RichEditor::new(&self.view), false)
                .flex_1()
                .size_full(),
        )
    }
}
fn main() {
    let start = Instant::now();
    gpui_kit::application().run(move |cx: &mut App| {
        gpui_kit::init(cx);
        register_default_keybindings(cx);
        let bounds = Bounds::centered(None, size(px(900.), px(680.)), cx);
        gpui_kit::open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                ..Default::default()
            },
            cx,
            move |w, cx| cx.new(|cx| Probe::new(w, cx, start)),
        )
        .unwrap();
        cx.activate(true);
    });
}
