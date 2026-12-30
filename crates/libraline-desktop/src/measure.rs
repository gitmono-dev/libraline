//! Explicit, in-memory LL-10 workload. Never inspect key values or emit user text.
use super::*;
use objc2_app_kit::{NSApplication, NSEventType};
use std::time::Instant;

#[derive(Default)]
pub(super) struct Measurement {
    opened: Option<Instant>,
    pending: Option<f64>,
    previous: f64,
    samples: Vec<u64>,
}
impl Measurement {
    pub(super) fn changed(&mut self) {
        let time = objc2::MainThreadMarker::new()
            .and_then(|mtm| NSApplication::sharedApplication(mtm).currentEvent())
            .filter(|e| e.r#type() == NSEventType::KeyDown)
            .map(|e| e.timestamp());
        self.pending = Some(match time {
            Some(t) if self.pending.is_none() && t > self.previous => {
                self.previous = t;
                t
            }
            _ => f64::NAN,
        });
    }
}
impl Desktop {
    pub(super) fn measure(&mut self, start: Instant, cx: &mut Context<Self>) {
        let view = self.active().id;
        let d = self.workspace.session(view).unwrap().doc();
        let original: Id = "LLLLLLLL0001".parse().unwrap();
        let rows = include_str!("../../../tests/fixtures/work-note/long.md")
            .lines()
            .enumerate()
            .map(|(i, line)| {
                let raw = line.strip_prefix("- ").unwrap();
                let content = if let Some(prefix) = raw.strip_suffix("((0001))") {
                    let mut c = Content::from(prefix);
                    c.body.0.push(libraline_core::Span::Reference {
                        document: d.id,
                        block: original,
                        label: "((0001))".into(),
                    });
                    c
                } else {
                    Content::from(raw)
                };
                ((i == 0).then_some(original), 0, content)
            })
            .collect();
        let edits = Forest {
            source: Some(d.id),
            rows,
        }
        .paste(d, Selection::caret(Point::new(d.blocks[0].id, 0)))
        .unwrap();
        let rev = self.workspace.edit(view, d.revision, edits).unwrap();
        let first = &self.workspace.session(view).unwrap().doc().blocks[0];
        let at = Point::new(first.id, first.content.body.len());
        self.workspace
            .update_view(
                view,
                rev,
                Some(Selection::caret(at)),
                None,
                Default::default(),
            )
            .unwrap();
        self.measurement = Some(Measurement {
            opened: Some(start),
            ..Default::default()
        });
        self.status = "千块测量 · 在首行末尾逐键输入 abcdefghij 共十轮".into();
        self.sync(cx);
    }
    pub(super) fn measure_frame(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let Some(m) = &mut self.measurement else {
            return;
        };
        let open = m.opened.take();
        let event = m.pending.take();
        if open.is_none() && event.is_none() {
            return;
        }
        let weak = cx.weak_entity();
        w.on_next_frame(move |_, cx| {
            if let Some(t) = open {
                eprintln!("LL10 open_us={}", t.elapsed().as_micros())
            }
            let Some(t) = event else { return };
            let elapsed = objc2_foundation::NSProcessInfo::processInfo().systemUptime() - t;
            let _ = weak.update(cx, |h, cx| {
                let id = h.active().id;
                let Some(m) = &mut h.measurement else { return };
                let n = m.samples.len() + 1;
                let d = h.workspace.session(id).unwrap().doc();
                if !elapsed.is_finite()
                    || elapsed < 0.
                    || d.revision != 2 + n as u64
                    || d.blocks.len() != 1000
                    || d.blocks[0].content.body.plain()
                        != format!("记录 0001 • 摘要{}", &"abcdefghij".repeat(10)[..n])
                {
                    h.status = format!("测量无效 · 第 {n} 次");
                    eprintln!("LL10 invalid={n}");
                    h.measurement = None;
                    cx.notify();
                    return;
                }
                m.samples.push((elapsed * 1_000_000.).round() as u64);
                if n == 100 {
                    eprintln!("LL10 samples_us={:?}", m.samples);
                    m.samples.sort_unstable();
                    h.status = format!("100 次输入 · p95 {} µs", m.samples[94]);
                    eprintln!("LL10 p95_us={}", m.samples[94]);
                    h.measurement = None;
                    cx.notify()
                }
            });
        });
    }
}
