use super::*;
use gpui::{AnyWindowHandle, TestAppContext};
use gpui_rich::gpui::theme::ScrollbarVisibility;

struct Fixture {
    window: AnyWindowHandle,
    host: Entity<Desktop>,
}
impl Fixture {
    fn new(cx: &mut TestAppContext) -> Self {
        Self::with_daily(cx, false)
    }
    fn with_daily(cx: &mut TestAppContext, enabled: bool) -> Self {
        let (window, host) = cx.update(|cx| {
            gpui_kit::init(cx);
            ui::register(cx);
            gpui_kit::open_window(WindowOptions::default(), cx, |w, cx| {
                cx.new(|cx| Desktop::new(w, cx, enabled))
            })
            .unwrap()
        });
        let f = Self { window, host };
        f.draw(cx);
        f
    }
    fn draw(&self, cx: &mut TestAppContext) {
        cx.update_window(self.window, |_, w, cx| w.draw(cx).clear(cx))
            .unwrap();
        cx.run_until_parked()
    }
    fn keys(&self, cx: &mut TestAppContext, keys: &str) {
        for k in keys.split_whitespace() {
            cx.simulate_keystrokes(self.window, k);
            self.draw(cx);
        }
    }
    fn input(&self, cx: &mut TestAppContext, s: &str) {
        cx.simulate_input(self.window, s);
        self.draw(cx)
    }
    fn state(&self, cx: &mut TestAppContext) -> (usize, Vec<String>) {
        cx.update(|cx| {
            let host = self.host.read(cx);
            let d = host.workspace.session(host.active().id).unwrap().doc();
            for p in &host.tabs[host.tab] {
                let native = p.view.read(cx);
                assert_eq!(d.revision, p.map.revision);
                assert_eq!(native.document().blocks().len(), p.map.rows.len());
                let base = p.root.map_or(0, |r| d.block(r).unwrap().depth);
                for (row, id) in native.document().blocks().iter().zip(&p.map.rows) {
                    let b = d.block(*id).unwrap();
                    assert_eq!(text(row), projection::display_text(&b.content.body));
                    let list = row.kind().list_item_data().unwrap();
                    assert_eq!(usize::from(list.indent_level), (b.depth - base).min(255));
                    assert_eq!(
                        list.checked,
                        match b.content.kind {
                            Kind::Task { done } => Some(done),
                            _ => None,
                        }
                    );
                }
            }
            (
                host.side,
                d.blocks.iter().map(|b| b.content.body.plain()).collect(),
            )
        })
    }
}
#[gpui::test]
fn split_and_keyboard(cx: &mut TestAppContext) {
    let f = Fixture::new(cx);
    f.input(cx, "甲乙");
    assert_eq!(f.state(cx).1, ["甲乙"]);
    f.keys(cx, "left enter");
    assert_eq!(f.state(cx).1, ["甲", "乙"]);
    f.keys(cx, "backspace");
    assert_eq!(f.state(cx).1, ["甲乙"]);
    f.keys(cx, "cmd-d");
    assert_eq!(f.state(cx).0, 1);
    f.input(cx, "丙");
    assert_eq!(f.state(cx).1, ["丙甲乙"]);
    f.keys(cx, "cmd-j cmd-z");
    assert_eq!(f.state(cx), (0, vec!["甲乙".into()]));
    f.keys(cx, "cmd-shift-z cmd-w");
    assert_eq!(f.state(cx).1, ["丙甲乙"]);
}
impl Fixture {
    fn update<R>(
        &self,
        cx: &mut TestAppContext,
        body: impl FnOnce(&mut Desktop, &mut Window, &mut Context<Desktop>) -> R,
    ) -> R {
        let r = cx
            .update_window(self.window, |_, w, cx| {
                self.host.update(cx, |app, cx| body(app, w, cx))
            })
            .unwrap();
        self.draw(cx);
        r
    }
    fn op(&self, cx: &mut TestAppContext, op: Op) {
        self.update(cx, |app, w, cx| app.act(op, w, cx));
    }
    fn doc(&self, cx: &mut TestAppContext) -> libraline_core::Document {
        self.update(cx, |app, _, _| {
            app.workspace
                .session(app.active().id)
                .unwrap()
                .doc()
                .clone()
        })
    }
}
#[gpui::test]
fn document_and_kinds(cx: &mut TestAppContext) {
    let f = Fixture::new(cx);
    f.keys(cx, "cmd-r");
    f.input(cx, "接口调整");
    f.keys(cx, "enter");
    let a = f.doc(cx);
    assert_eq!(a.title, "接口调整");
    f.input(cx, "交付");
    f.keys(cx, "cmd-enter");
    assert_eq!(f.doc(cx).blocks[0].content.kind, Kind::Task { done: false });
    f.op(cx, Op::Toggle);
    assert_eq!(f.doc(cx).blocks[0].content.kind, Kind::Task { done: true });
    f.op(cx, Op::Proposal);
    f.op(cx, Op::Decision);
    f.op(cx, Op::Source);
    f.input(cx, "网址 | 未访问 | https://example.invalid");
    f.keys(cx, "enter");
    assert!(matches!(
        f.doc(cx).blocks[0].content.kind,
        Kind::Source { .. }
    ));
    f.keys(cx, "cmd-z");
    assert_eq!(f.doc(cx).blocks[0].content.kind, Kind::Decision);
    f.keys(cx, "cmd-z");
    assert_eq!(f.doc(cx).blocks[0].content.kind, Kind::Proposal);
    f.keys(cx, "cmd-n");
    assert_ne!(f.doc(cx).id, a.id);
    f.input(cx, "另一页");
    f.op(cx, Op::Show(0));
    assert_eq!(f.state(cx).1, ["交付"]);
}
#[gpui::test]
fn tree_roundtrip(cx: &mut TestAppContext) {
    let f = Fixture::new(cx);
    f.input(cx, "P");
    f.keys(cx, "enter tab");
    f.input(cx, "Q");
    f.keys(cx, "enter tab");
    f.input(cx, "R");
    assert_eq!(f.doc(cx).blocks[2].depth, 2);
    f.keys(cx, "cmd-d cmd-up");
    assert_eq!(
        f.update(cx, |h, _, _| h.tabs[0]
            .iter()
            .map(|p| p.map.rows.len())
            .collect::<Vec<_>>()),
        [3, 1]
    );
    f.keys(cx, "cmd-down cmd-shift-c cmd-j cmd-v");
    assert_eq!(f.state(cx).1, ["P", "Q", "R", "P", "Q", "R"]);
    f.keys(cx, "cmd-j cmd-z");
    assert_eq!(f.state(cx).1, ["P", "Q", "R"]);
    f.keys(cx, "cmd-shift-z");
    assert_eq!(f.doc(cx).blocks[5].depth, 4);
}
#[gpui::test]
fn preedit_and_conflict(cx: &mut TestAppContext) {
    let f = Fixture::new(cx);
    f.input(cx, "P");
    f.keys(cx, "enter");
    f.input(cx, "Q");
    f.keys(cx, "cmd-d cmd-j");
    let before = f.doc(cx);
    let mark = |h: &mut Desktop, w: &mut Window, cx: &mut Context<Desktop>| {
        h.active().view.update(cx, |v, cx| {
            v.replace_and_mark_text_in_range(None, "nihao", Some(5..5), w, cx)
        })
    };
    f.update(cx, mark);
    f.update(cx, |h, w, cx| {
        assert!(h.active().marked);
        let peer = h.tabs[0][1].id;
        let q = before.blocks[1].id;
        let rev = before.revision;
        assert_eq!(
            h.workspace.edit(peer, rev - 1, vec![Edit::Delete(q)]),
            Err(Error::Stale)
        );
        assert_eq!(
            h.workspace.edit(peer, rev, vec![Edit::Delete(q)]),
            Err(Error::Composing)
        );
        h.workspace
            .edit(
                peer,
                rev,
                vec![Edit::Replace(before.blocks[0].id, 0..1, "新".into())],
            )
            .unwrap();
        h.sync(cx);
        assert!(
            h.active()
                .view
                .update(cx, |v, cx| v.marked_text_range(w, cx))
                .is_some()
        );
    });
    assert_eq!(f.state(cx).1, ["新", "Q"]);
    f.update(cx, |h, w, cx| {
        h.active()
            .view
            .update(cx, |v, cx| v.replace_text_in_range(None, "你好", w, cx))
    });
    assert_eq!(f.state(cx).1, ["新", "Q你好"]);
    assert_eq!(f.doc(cx).revision, before.revision + 2);
    f.keys(cx, "cmd-j cmd-z");
    assert_eq!(f.state(cx).1, ["新", "Q"]);
    f.update(cx, mark);
    let start = f.doc(cx);
    f.update(cx, |h, w, cx| {
        h.active().view.update(cx, |v, cx| {
            v.replace_and_mark_text_in_range(None, "", None, w, cx)
        })
    });
    assert_eq!(f.doc(cx), start);
    assert!(!f.update(cx, |h, _, _| h.active().marked));
}
#[gpui::test]
fn long_zoom_and_peer_scroll(cx: &mut TestAppContext) {
    let f = Fixture::new(cx);
    let lines = (1..=120)
        .map(|i| format!("Row {i:03}"))
        .collect::<Vec<_>>()
        .join("\n");
    cx.update(|cx| cx.write_to_clipboard(ClipboardItem::new_string(lines)));
    f.keys(cx, "cmd-v");
    assert_eq!(f.state(cx).1.len(), 120);
    f.keys(cx, "cmd-d cmd-j");
    f.update(cx, |h, _, cx| {
        let id = h.active().id;
        let d = h.workspace.session(id).unwrap().doc();
        h.workspace
            .update_view(
                id,
                d.revision,
                Some(Selection::caret(Point::new(d.blocks[72].id, 7))),
                None,
                Default::default(),
            )
            .unwrap();
        h.sync(cx);
    });
    let offsets = |h: &mut Desktop, _: &mut Window, _: &mut Context<Desktop>| {
        (h.tabs[0][0].y, h.tabs[0][1].y)
    };
    let (start, peer) = f.update(cx, offsets);
    assert!(start > 0., "initial {start}, peer {peer}");
    f.keys(cx, "cmd-.");
    assert_eq!(f.update(cx, |h, _, _| h.active().map.rows.len()), 1);
    f.input(cx, "修订");
    f.keys(cx, "cmd-,");
    assert_eq!(f.state(cx).1[72], "Row 073修订");
    f.draw(cx);
    f.draw(cx);
    let (end, other) = f.update(cx, offsets);
    assert!((end - start).abs() < 25., "{start} -> {end}");
    assert_eq!(peer, other);
}
#[gpui::test]
fn actual_cross_block_copy(cx: &mut TestAppContext) {
    let f = Fixture::new(cx);
    let dir = tempfile::tempdir().unwrap();
    f.attach(cx, &dir, true);

    f.input(cx, "ABC");
    f.keys(cx, "enter tab");
    f.input(cx, "DEF");
    f.keys(cx, "cmd-a cmd-c right cmd-v");
    assert_eq!(f.state(cx).1, ["ABC", "DEF", "ABC", "DEF"]);
    f.keys(cx, "cmd-z");
    assert_eq!(f.state(cx).1, ["ABC", "DEF"]);
    f.keys(cx, "cmd-shift-z");
    assert_eq!(f.doc(cx).blocks[3].depth, 2);
    let d = f.doc(cx);
    assert_ne!(d.blocks[0].id, d.blocks[2].id);
    assert_ne!(d.blocks[1].id, d.blocks[3].id);
    f.keys(cx, "cmd-s");
    f.settle(cx);
    assert!(!f.dirty(cx));
    f.update(cx, |h, _, _| drop(h.disk.store.take()));
    f.attach(cx, &dir, false);
    assert_eq!(f.doc(cx), d);
}
#[gpui::test]
fn soft_break_and_direction(cx: &mut TestAppContext) {
    let f = Fixture::new(cx);
    f.input(cx, "ABC");
    f.keys(cx, "left shift-enter");
    assert_eq!(f.state(cx).1, ["AB\nC"]);
    f.keys(cx, "backspace");
    assert_eq!(f.state(cx).1, ["ABC"]);
    f.keys(cx, "home enter");
    assert_eq!(f.state(cx).1, ["", "ABC"]);
    f.keys(cx, "cmd-shift-down");
    assert_eq!(f.state(cx).1, ["ABC", ""]);
    f.keys(cx, "cmd-z");
    assert_eq!(f.state(cx).1, ["", "ABC"]);
}
#[gpui::test]
fn empty_after_delete(cx: &mut TestAppContext) {
    let f = Fixture::new(cx);
    f.input(cx, "Old");
    f.keys(cx, "cmd-d cmd-shift-backspace");
    assert!(f.doc(cx).blocks.is_empty());
    f.input(cx, "New");
    assert_eq!(f.state(cx).1, ["New"]);
    f.keys(cx, "cmd-j cmd-z cmd-z cmd-z cmd-z");
    assert_eq!(f.state(cx).1, ["Old"]);
}
#[gpui::test]
fn hidden_subtree_and_edit(cx: &mut TestAppContext) {
    let f = Fixture::new(cx);
    f.input(cx, "Parent");
    f.keys(cx, "enter tab");
    f.input(cx, "Child");
    f.keys(cx, "cmd-d cmd-up cmd-j");
    f.input(cx, "!");
    assert_eq!(f.state(cx).1, ["Parent", "Child!"]);
    f.keys(cx, "cmd-j cmd-down");
    assert_eq!(f.state(cx).1, ["Parent", "Child!"]);
    f.keys(cx, "cmd-j shift-tab");
    assert_eq!(f.doc(cx).blocks[1].depth, 0);
    f.keys(cx, "cmd-j cmd-z");
    assert_eq!(f.doc(cx).blocks[1].depth, 1);
}
#[gpui::test]
fn caret_peer_shift_does_not_force_scroll(cx: &mut TestAppContext) {
    let f = Fixture::new(cx);
    let lines = (1..=120)
        .map(|i| format!("Row {i:03}"))
        .collect::<Vec<_>>()
        .join("\n");
    cx.update(|cx| cx.write_to_clipboard(ClipboardItem::new_string(lines)));
    f.keys(cx, "cmd-v cmd-d right");
    f.update(cx, |h, _, cx| {
        h.active().view.update(cx, |v, cx| {
            v.dispatch_command(
                RichCommand::ScrollBy {
                    delta_x: 0.,
                    delta_y: -850.,
                },
                cx,
            );
        })
    });
    let before = f.update(cx, |h, _, _| h.active().y);
    assert!(before > 600.);
    f.keys(cx, "cmd-j cmd-alt-up");
    f.input(cx, "x");
    assert_eq!(f.state(cx).1[0], "xRow 001");
    let after = f.update(cx, |h, _, _| h.tabs[0][1].y);
    assert!((before - after).abs() < 25., "{before} -> {after}");
}

#[cfg(debug_assertions)]
#[gpui::test]
fn debug_probe_injection(cx: &mut TestAppContext) {
    let f = Fixture::new(cx);
    f.update(cx, |h, w, cx| {
        h.prepare_probe(w, cx).unwrap();
        h.sync(cx);
        h.focus(w, cx)
    });
    f.update(cx, |h, w, cx| {
        h.active().view.update(cx, |v, cx| {
            v.replace_and_mark_text_in_range(None, "nihao", Some(5..5), w, cx)
        })
    });
    assert_eq!(f.state(cx).1, ["P2", "Q"]);
    f.update(cx, |h, w, cx| {
        h.active()
            .view
            .update(cx, |v, cx| v.replace_text_in_range(None, "你好", w, cx))
    });
    assert_eq!(f.state(cx).1, ["P2", "你好Q"]);
    f.keys(cx, "cmd-j cmd-z");
    assert_eq!(f.state(cx).1, ["P2", "Q"]);
    f.keys(cx, "cmd-shift-z");
    assert_eq!(f.state(cx).1, ["P2", "你好Q"]);
}

#[gpui::test]
fn paste_over_selection_is_atomic(cx: &mut TestAppContext) {
    let f = Fixture::new(cx);
    cx.update(|cx| cx.write_to_clipboard(ClipboardItem::new_string("One\n    Two\nThree".into())));
    f.keys(cx, "cmd-v cmd-d cmd-a cmd-c cmd-v");
    let duplicate = f.doc(cx);
    assert_eq!(f.state(cx).1, ["One", "Two", "Three"]);
    assert_eq!(duplicate.blocks[1].depth, 1);
    f.keys(cx, "cmd-j cmd-z");
    let original = f.doc(cx);
    assert_eq!(f.state(cx).1, ["One", "Two", "Three"]);
    assert!(
        original
            .blocks
            .iter()
            .all(|r| duplicate.index(r.id).is_err())
    );
    f.keys(cx, "cmd-shift-z");
    assert_eq!(f.doc(cx).blocks, duplicate.blocks);
    f.keys(cx, "cmd-a");
    cx.update(|cx| cx.write_to_clipboard(ClipboardItem::new_string("Only".into())));
    f.keys(cx, "cmd-v");
    assert_eq!(f.state(cx).1, ["Only"]);
    f.keys(cx, "cmd-z");
    assert_eq!(f.doc(cx).blocks, duplicate.blocks);
}

#[gpui::test]
fn repeated_text_forward_delete(cx: &mut TestAppContext) {
    let f = Fixture::new(cx);
    f.input(cx, "人人人");
    f.keys(cx, "home right delete");
    assert_eq!(f.state(cx).1, ["人人"]);
    f.input(cx, "甲");
    assert_eq!(f.state(cx).1, ["人甲人"]);
}

#[gpui::test]
fn hidden_rows_do_not_enter_text_clipboard_or_get_overwritten(cx: &mut TestAppContext) {
    let f = Fixture::new(cx);
    cx.update(|cx| cx.write_to_clipboard(ClipboardItem::new_string("P\n    Hidden\nOther".into())));
    f.keys(cx, "cmd-v cmd-alt-up cmd-up cmd-a");
    let before = f.doc(cx);
    cx.update(|cx| cx.write_to_clipboard(ClipboardItem::new_string("sentinel".into())));
    f.keys(cx, "cmd-c");
    assert_eq!(
        cx.update(|cx| cx.read_from_clipboard().unwrap().text())
            .unwrap(),
        "sentinel"
    );
    f.keys(cx, "cmd-v");
    assert_eq!(f.doc(cx), before);
}

#[gpui::test]
fn focused_root_keeps_hidden_siblings(cx: &mut TestAppContext) {
    let f = Fixture::new(cx);
    cx.update(|cx| cx.write_to_clipboard(ClipboardItem::new_string("P\nQ\n    R".into())));
    f.keys(cx, "cmd-v cmd-alt-up down home cmd-.");
    let d = f.doc(cx);
    let q = d.blocks[1].id;
    let snapshot = |h: &mut Desktop, _: &mut Window, _: &mut Context<Desktop>| {
        (
            h.active().root,
            h.workspace.session(h.active().id).unwrap().history(),
        )
    };
    let before = f.update(cx, snapshot);
    assert_eq!(before.0, Some(q));
    f.keys(cx, "backspace tab cmd-shift-up");
    assert_eq!(f.doc(cx), d);
    assert_eq!(f.update(cx, snapshot), before);
    f.keys(cx, "cmd-, backspace");
    assert_eq!(f.state(cx).1, ["PQ", "R"]);
}

#[gpui::test]
fn paste_keeps_typed_empty_block(cx: &mut TestAppContext) {
    let f = Fixture::new(cx);
    for op in [Op::Source, Op::Task, Op::Decision, Op::Proposal] {
        f.keys(cx, "cmd-n");
        f.op(cx, op);
        if matches!(op, Op::Source) {
            f.input(cx, "网址 | 测试 | https://example.invalid");
            f.keys(cx, "enter");
        }
        let original = f.doc(cx);
        f.keys(cx, "cmd-d");
        cx.update(|cx| cx.write_to_clipboard(ClipboardItem::new_string("甲\n乙".into())));
        f.keys(cx, "cmd-v");
        assert_eq!(f.state(cx).1, ["甲", "乙", ""]);
        assert_eq!(f.doc(cx).blocks[2], original.blocks[0]);
        f.keys(cx, "cmd-j cmd-z");
        assert_eq!(f.doc(cx).blocks, original.blocks);
    }
}

#[gpui::test]
fn peer_moves_composing_row(cx: &mut TestAppContext) {
    let f = Fixture::new(cx);
    for commit in [true, false] {
        f.keys(cx, "cmd-n");
        f.input(cx, "P");
        f.keys(cx, "enter");
        f.input(cx, "Q");
        f.keys(cx, "cmd-d cmd-j");
        let d = f.doc(cx);
        let q = d.blocks[1].id;
        f.update(cx, |h, w, cx| {
            h.active().view.update(cx, |v, cx| {
                v.replace_and_mark_text_in_range(None, "nihao", Some(5..5), w, cx)
            })
        });
        f.update(cx, |h, w, cx| {
            let e = h.active().view.clone();
            let marked = e.update(cx, |v, cx| v.marked_text_range(w, cx)).unwrap();
            let peer = h.tabs[h.tab][1].id;
            assert_eq!(
                h.workspace
                    .edit(peer, d.revision, vec![move_by(&d, q, false).unwrap()]),
                Err(Error::Composing)
            );
            h.workspace
                .edit(
                    peer,
                    d.revision,
                    vec![move_by(&d, d.blocks[0].id, true).unwrap()],
                )
                .unwrap();
            h.sync(cx);
            assert_eq!(
                e.update(cx, |v, cx| v.marked_text_range(w, cx)),
                Some(marked)
            );
            for (pane, point) in h.tabs[h.tab]
                .iter()
                .zip([Point::new(q, 1), Point::new(d.blocks[0].id, 0)])
            {
                assert_eq!(
                    pane.map.selection(pane.view.read(cx)),
                    Some(Selection::caret(point))
                );
            }
        });
        assert_eq!(f.state(cx).1, ["Q", "P"]);
        f.update(cx, |h, w, cx| {
            h.active().view.update(cx, |v, cx| {
                if commit {
                    v.replace_text_in_range(None, "你好", w, cx)
                } else {
                    v.replace_and_mark_text_in_range(None, "", None, w, cx)
                }
            })
        });
        assert_eq!(f.doc(cx).revision, d.revision + 1 + u64::from(commit));
        f.keys(cx, "cmd-j");
        if commit {
            assert_eq!(f.state(cx).1, ["Q你好", "P"]);
            f.keys(cx, "cmd-z")
        }
        f.keys(cx, "cmd-z");
        assert_eq!(f.doc(cx).blocks, d.blocks);
        f.keys(cx, "cmd-j cmd-shift-z");
        assert_eq!(f.state(cx).1, ["Q", "P"]);
        if commit {
            f.keys(cx, "cmd-shift-z");
            assert_eq!(f.state(cx).1, ["Q你好", "P"])
        }
    }
}
#[gpui::test]
fn scroll_anchor_tracks_preceding_inserts_and_deletion(cx: &mut TestAppContext) {
    let f = Fixture::new(cx);
    let lines = (1..=120)
        .map(|i| format!("Row {i:03}"))
        .collect::<Vec<_>>()
        .join("\n");
    cx.update(|cx| cx.write_to_clipboard(ClipboardItem::new_string(lines)));
    f.keys(cx, "cmd-v cmd-d right");
    f.update(cx, |h, _, cx| {
        h.active()
            .view
            .update(cx, |v, cx| projection::scroll_to(v, 850., cx))
    });
    let anchor = |h: &mut Desktop, _: &mut Window, cx: &mut Context<Desktop>| {
        let p = &h.tabs[0][1];
        p.map.anchor(p.view.read(cx)).unwrap()
    };
    let (id, dy) = f.update(cx, anchor);
    let d = f.doc(cx);
    let i = d.index(id).unwrap();
    assert!(i > 5);
    f.keys(cx, "cmd-j cmd-alt-up cmd-shift-right");
    cx.update(|cx| cx.write_to_clipboard(ClipboardItem::new_string(vec!["Added"; 20].join("\n"))));
    for keys in ["cmd-v", "cmd-z", "cmd-shift-z"] {
        f.keys(cx, keys);
        let (now, y) = f.update(cx, anchor);
        assert_eq!(
            now,
            id,
            "{keys} original index {i}, now {}",
            f.doc(cx).index(now).unwrap()
        );
        assert!((y - dy).abs() < 1., "{keys} {dy} -> {y}");
    }
    assert_eq!(f.doc(cx).blocks.len(), 139);
    f.update(cx, |h, _, cx| {
        h.workspace
            .edit(
                h.active().id,
                h.active().map.revision,
                vec![Edit::Delete(id)],
            )
            .unwrap();
        h.sync(cx)
    });
    assert_eq!(f.update(cx, anchor).0, d.blocks[i + 1].id);
}

#[gpui::test]
fn empty_preedit_blocks_native_peer_insert(cx: &mut TestAppContext) {
    let f = Fixture::new(cx);
    for commit in [false, true] {
        f.keys(cx, "cmd-n cmd-d cmd-j cmd-shift-backspace");
        let d = f.doc(cx);
        assert!(d.blocks.is_empty());
        f.update(cx, |h, w, cx| {
            h.active().view.update(cx, |v, cx| {
                v.replace_and_mark_text_in_range(None, "nihao", Some(5..5), w, cx)
            })
        });
        let snapshot = |h: &mut Desktop, w: &mut Window, cx: &mut Context<Desktop>| {
            let p = h.active();
            (
                h.workspace.session(p.id).unwrap().history(),
                p.map.rows.clone(),
                p.map.selection(p.view.read(cx)),
                p.view
                    .update(cx, |v, cx| v.marked_text_range(w, cx))
                    .unwrap(),
            )
        };
        let before = f.update(cx, snapshot);
        f.update(cx, |h, w, cx| {
            h.tabs[h.tab][1]
                .view
                .update(cx, |v, cx| v.replace_text_in_range(None, "右", w, cx))
        });
        assert_eq!(f.doc(cx), d);
        assert_eq!(f.update(cx, snapshot), before);
        f.update(cx, |h, w, cx| {
            h.active().view.update(cx, |v, cx| {
                if commit {
                    v.replace_text_in_range(None, "你好", w, cx)
                } else {
                    v.replace_and_mark_text_in_range(None, "", None, w, cx)
                }
            })
        });
        assert_eq!(f.doc(cx).revision, d.revision + u64::from(commit));
        if commit {
            assert_eq!(f.state(cx).1, ["你好"]);
            f.keys(cx, "cmd-j cmd-z");
            assert!(f.doc(cx).blocks.is_empty())
        } else {
            assert_eq!(
                f.update(cx, |h, _, _| h
                    .workspace
                    .session(h.active().id)
                    .unwrap()
                    .history()),
                before.0
            )
        }
    }
}

impl Fixture {
    fn select(&self, cx: &mut TestAppContext, s: Selection) {
        self.update(cx, |h, _, cx| {
            let p = h.active();
            let session = h.workspace.session(p.id).unwrap();
            let state = session.view(p.id).unwrap();
            h.workspace
                .update_view(
                    p.id,
                    p.map.revision,
                    Some(s),
                    state.scroll,
                    state.folded.clone(),
                )
                .unwrap();
            h.sync(cx);
        })
    }
    fn compare_styles(&self, cx: &mut TestAppContext) {
        self.update(cx, |h, _, cx| {
            let s = h.workspace.session(h.active().id).unwrap();
            for p in &h.tabs[h.tab] {
                let mut map = Projection::default();
                map.family = p.map.family;
                let expected = map.build(s.doc(), s.view(p.id).unwrap(), p.root);
                let actual = p.view.read(cx).document();
                assert_eq!(expected.blocks().len(), actual.blocks().len());
                for (a, b) in actual.blocks().iter().zip(expected.blocks()) {
                    assert!(
                        a.kind() == b.kind() && a.style() == b.style(),
                        "native style mismatch"
                    );
                }
                assert_eq!(
                    p.map.selection(p.view.read(cx)),
                    s.view(p.id).unwrap().selection
                );
            }
        })
    }
}
/// Optional local corpus. No network access or book data in the repository.
#[gpui::test]
fn book_import(cx: &mut TestAppContext) {
    let fallback = "h1\t卷一\nh2\t节一\np\t遇见中文与简单的例子\np\t组合字符 e\u{301} 与家庭 👨‍👩‍👧‍👦\nh2\t节二\np\t末段";
    let input = std::env::var_os("LIBRALINE_BOOK_TSV")
        .map(|p| std::fs::read_to_string(p).unwrap())
        .unwrap_or_else(|| fallback.to_string());
    let rows = input
        .lines()
        .map(|l| {
            let (tag, t) = l.split_once('\t').unwrap();
            let mut c = Content::from(t);
            c.style = match tag {
                "h1" => libraline_core::Style::H1,
                "h2" => libraline_core::Style::H2,
                "p" => libraline_core::Style::Body,
                _ => panic!("unknown tag"),
            };
            (None, 0, c)
        })
        .collect::<Vec<_>>();
    let f = Fixture::new(cx);
    let dir = tempfile::tempdir().unwrap();
    f.attach(cx, &dir, true);
    let count = rows.len();
    let start = std::time::Instant::now();
    f.update(cx, |h, _, cx| {
        let p = h.active();
        let d = h.workspace.session(p.id).unwrap().doc();
        let ops = Forest { source: None, rows }
            .paste(d, Selection::caret(Point::new(d.blocks[0].id, 0)))
            .unwrap();
        h.workspace.edit(p.id, d.revision, ops).unwrap();
        h.sync(cx);
    });
    f.keys(cx, "cmd-d");
    let original = f.doc(cx);
    assert_eq!(original.blocks.len(), count);
    let mut levels = [0; 3];
    for (row, line) in original.blocks.iter().zip(input.lines()) {
        let (tag, t) = line.split_once('\t').unwrap();
        assert!(row.content.body.plain() == t);
        let (level, name) = match row.content.style {
            libraline_core::Style::H1 => (1, "h1"),
            libraline_core::Style::H2 => (2, "h2"),
            _ => (0, "p"),
        };
        levels[level] += 1;
        assert_eq!(tag, name);
    }
    let opened = start.elapsed();
    f.compare_styles(cx);
    for i in [0, count / 2, count - 2] {
        let a = &original.blocks[i];
        let b = &original.blocks[i + 1];
        let s = Selection {
            anchor: Point::new(b.id, b.content.body.len()),
            focus: Point::new(a.id, 0),
        };
        f.select(cx, s);
        let rev = f.doc(cx).revision;
        f.keys(cx, "cmd-b cmd-i cmd-shift-h");
        f.compare_styles(cx);
        let changed = f.doc(cx);
        assert_eq!(changed.revision, rev + 3);
        for row in &changed.blocks[i..=i + 1] {
            assert!(
                matches!(&row.content.body.0[0],libraline_core::Span::Text(_,m) if m.bold&&m.italic&&m.highlight)
            )
        }
        f.keys(cx, "cmd-j cmd-z cmd-z cmd-z");
        assert!(f.doc(cx).blocks == original.blocks);
        f.compare_styles(cx);
        f.keys(cx, "cmd-shift-z cmd-shift-z cmd-shift-z");
        assert!(f.doc(cx).blocks == changed.blocks);
        f.keys(cx, "cmd-z cmd-z cmd-z");
        assert!(f.doc(cx).blocks == original.blocks);
    }
    eprintln!(
        "book blocks={count} body/h1/h2={levels:?} chars={} open_split={opened:?} total={:?}",
        original
            .blocks
            .iter()
            .map(|b| b.content.body.plain().chars().count())
            .sum::<usize>(),
        start.elapsed()
    );
    let expected = f.doc(cx);
    f.keys(cx, "cmd-s");
    f.settle(cx);
    assert!(!f.dirty(cx));
    f.update(cx, |h, _, _| drop(h.disk.store.take()));
    let clock = std::time::Instant::now();
    f.attach(cx, &dir, false);
    assert!(f.doc(cx) == expected);
    eprintln!("redb reopen and compare {:?}", clock.elapsed());
    let export = tempfile::tempdir().unwrap();
    let copy = tempfile::tempdir().unwrap();
    let store = f.update(cx, |h, _, _| h.disk.store.clone().unwrap());
    let file = store.export_markdown(expected.id, export.path()).unwrap();
    let md = std::fs::read_to_string(file).unwrap();
    assert_eq!(md.lines().filter(|l| l.starts_with("- ")).count(), count);
    let archive = store.backup(export.path()).unwrap();
    libraline_service::NoteService::restore_backup(&archive, copy.path()).unwrap();
    f.attach(cx, &copy, false);
    assert!(f.doc(cx) == expected);
    let term = if count > 100 { "开源" } else { "中文" };
    let ids = input
        .lines()
        .zip(&expected.blocks)
        .filter(|(l, _)| l.split_once('\t').unwrap().1.contains(term))
        .map(|(_, b)| libraline_core::graph::Target::row(expected.id, b.id))
        .collect::<Vec<_>>();
    let t = std::time::Instant::now();
    assert_eq!(f.search(cx, term), ids);
    eprintln!("search {} hits {:?}", ids.len(), t.elapsed());
    if ids.len() > 8 {
        f.op(cx, Op::SearchPage(true));
        f.keys(cx, "enter");
        assert_eq!(Some(f.focus_point(cx).block), ids[8].block);
    } else {
        f.keys(cx, "escape");
    }
    assert_eq!(f.doc(cx), expected);
    f.keys(cx, "cmd-d");
    f.compare_styles(cx);
}

#[gpui::test]
fn style_shortcuts_and_projection(cx: &mut TestAppContext) {
    use gpui_rich::model::style::{FontWeight, RgbaColor, StyleId};
    use libraline_core::{Span, Style};
    let f = Fixture::new(cx);
    f.keys(cx, "cmd-d cmd-j cmd-b cmd-i cmd-shift-h cmd-shift-x cmd-e");
    let before = f.doc(cx);
    f.input(cx, "中");
    f.compare_styles(cx);
    let doc = f.doc(cx);
    assert_eq!(doc.revision, before.revision + 1);
    let full = Marks {
        bold: true,
        italic: true,
        strike: true,
        highlight: true,
        code: true,
        href: None,
    };
    assert_eq!(
        doc.blocks[0].content.body.0,
        [Span::Text("中".into(), full.clone())]
    );
    f.update(cx, |h, _, cx| {
        for p in &h.tabs[0] {
            let span = &p.view.read(cx).document().blocks()[0]
                .kind()
                .inline_content()
                .unwrap()
                .spans[0];
            assert_eq!(span.range, 0..3);
            assert_eq!(span.style.weight, Some(FontWeight::BOLD));
            assert_eq!(span.style.italic, Some(true));
            assert_eq!(span.style.strikethrough, Some(true));
            assert_eq!(span.style.inline_code, Some(true));
            assert_eq!(span.style.background, Some(RgbaColor::rgb(255, 239, 144)));
        }
    });
    f.keys(cx, "cmd-shift-k");
    f.input(cx, "文");
    assert_eq!(
        f.doc(cx).blocks[0].content.body.0,
        [
            Span::Text("中".into(), full),
            Span::Text("文".into(), Marks::default())
        ]
    );
    f.keys(cx, "cmd-enter cmd-a cmd-shift-k");
    assert_eq!(f.doc(cx).blocks[0].content.body, Body::from("中文"));
    for (key, style, n, pt) in [
        ("cmd-alt-1", Style::H1, 1, 22.),
        ("cmd-alt-2", Style::H2, 2, 18.),
        ("cmd-alt-3", Style::H3, 3, 15.),
    ] {
        f.keys(cx, key);
        let d = f.doc(cx);
        assert_eq!(d.blocks[0].content.style, style);
        assert_eq!(d.blocks[0].content.kind, Kind::Task { done: false });
        f.update(cx, |h, _, cx| {
            for p in &h.tabs[0] {
                let b = &p.view.read(cx).document().blocks()[0];
                assert_eq!(b.style().named_style, Some(StyleId::heading(n)));
                assert_eq!(
                    b.kind().inline_content().unwrap().spans[0]
                        .style
                        .font_size_pt,
                    Some(pt)
                );
            }
        });
        f.keys(cx, key);
        assert_eq!(f.doc(cx).blocks[0].content.style, Style::Body);
    }
}

#[gpui::test]
fn mixed_marks_reverse_range_split_and_merge(cx: &mut TestAppContext) {
    use libraline_core::Span;
    let f = Fixture::new(cx);
    let source = "甲e\u{301}👨‍👩‍👧‍👦Y";
    cx.update(|cx| cx.write_to_clipboard(ClipboardItem::new_string(format!("{source}\n末尾"))));
    f.keys(cx, "cmd-v cmd-d");
    let d = f.doc(cx);
    let p = d.blocks[0].id;
    let q = d.blocks[1].id;
    let range = Selection {
        anchor: Point::new(q, 1),
        focus: Point::new(p, 1),
    };
    for (key, fmt) in [
        ("cmd-b", Format::Bold),
        ("cmd-i", Format::Italic),
        ("cmd-shift-h", Format::Highlight),
        ("cmd-shift-x", Format::Strike),
        ("cmd-e", Format::Code),
    ] {
        f.select(
            cx,
            Selection {
                anchor: Point::new(p, 3),
                focus: Point::new(p, 1),
            },
        );
        f.keys(cx, key);
        let partial = f.doc(cx);
        f.select(cx, range);
        f.keys(cx, key);
        let all = f.doc(cx);
        assert!(fmt.active(&all.common_styles(range).unwrap().0));
        assert!(!fmt.active(&partial.common_styles(range).unwrap().0));
        assert_eq!(all.revision, partial.revision + 1);
        assert_eq!(all.blocks[0].content.body.len(), 4);
        let mut marks = Marks::default();
        fmt.set(&mut marks, true);
        assert_eq!(
            all.blocks[0].content.body.0,
            [
                Span::Text("甲".into(), Marks::default()),
                Span::Text(source[3..].into(), marks.clone())
            ]
        );
        assert_eq!(
            all.blocks[1].content.body.0,
            [
                Span::Text("末".into(), marks),
                Span::Text("尾".into(), Marks::default())
            ]
        );
        f.compare_styles(cx);
        f.keys(cx, "cmd-j cmd-z");
        assert_eq!(f.doc(cx).blocks, partial.blocks);
        f.keys(cx, "cmd-shift-z cmd-j");
        assert_eq!(f.doc(cx).blocks, all.blocks);
        assert_eq!(
            f.update(cx, |h, _, cx| h
                .active()
                .map
                .selection(h.active().view.read(cx))),
            Some(range)
        );
        f.keys(cx, key);
        assert_eq!(f.doc(cx).blocks, d.blocks);
    }
    f.keys(cx, "cmd-b cmd-i");
    let styled = f.doc(cx);
    f.select(cx, Selection::caret(Point::new(p, 2)));
    f.keys(cx, "enter");
    let split = f.doc(cx);
    assert_eq!(split.blocks[0].id, p);
    assert_eq!(
        split.blocks[0].content.body,
        styled.blocks[0].content.body.slice(0..2).unwrap()
    );
    assert_eq!(
        split.blocks[1].content.body,
        styled.blocks[0].content.body.slice(2..4).unwrap()
    );
    f.compare_styles(cx);
    f.keys(cx, "backspace");
    assert_eq!(f.doc(cx).blocks, styled.blocks);
    f.keys(cx, "cmd-j cmd-z");
    assert_eq!(f.doc(cx).blocks, split.blocks);
    f.keys(cx, "cmd-shift-z");
    assert_eq!(f.doc(cx).blocks, styled.blocks);
    f.compare_styles(cx);
}
#[gpui::test]
fn formatting_local_input_ime_and_unicode(cx: &mut TestAppContext) {
    let f = Fixture::new(cx);
    f.keys(cx, "cmd-d cmd-j cmd-b");
    f.input(cx, "e");
    f.keys(cx, "cmd-b");
    f.input(cx, "\u{301}");
    let d = f.doc(cx);
    assert!(
        d.blocks[0].content.body.marks_at(0).bold,
        "first scalar owns cluster"
    );
    f.input(cx, "Y");
    assert!(!f.doc(cx).blocks[0].content.body.marks_at(2).bold);
    f.keys(cx, "cmd-j cmd-i");
    let rev = f.doc(cx).revision;
    f.update(cx, |h, w, cx| {
        h.active().view.update(cx, |v, cx| {
            v.replace_and_mark_text_in_range(None, "nihao", Some(5..5), w, cx)
        })
    });
    assert_eq!(f.doc(cx).revision, rev);
    f.update(cx, |h, w, cx| {
        h.active()
            .view
            .update(cx, |v, cx| v.replace_text_in_range(None, "你好", w, cx))
    });
    let d = f.doc(cx);
    assert_eq!(d.revision, rev + 1);
    assert!(d.blocks[0].content.body.marks_at(1).italic);
    f.compare_styles(cx);
    f.keys(cx, "cmd-j cmd-z");
    assert_eq!(f.state(cx).1, ["e\u{301}Y"]);
}

#[gpui::test]
fn headings_on_empty_document(cx: &mut TestAppContext) {
    use libraline_core::Style;
    let f = Fixture::new(cx);
    for (key, style) in [
        ("cmd-alt-1", Style::H1),
        ("cmd-alt-2", Style::H2),
        ("cmd-alt-3", Style::H3),
    ] {
        f.keys(cx, "cmd-n cmd-d cmd-shift-backspace");
        assert!(f.doc(cx).blocks.is_empty());
        f.keys(cx, key);
        let d = f.doc(cx);
        assert_eq!(d.blocks[0].content.style, style);
        f.compare_styles(cx);
        f.keys(cx, "cmd-j cmd-z");
        assert!(f.doc(cx).blocks.is_empty());
        f.keys(cx, "cmd-j cmd-shift-z");
        assert_eq!(f.doc(cx).blocks, d.blocks);
        f.input(cx, "中文🧭");
        let filled = f.doc(cx);
        assert_eq!(filled.blocks[0].id, d.blocks[0].id);
        assert_eq!(filled.blocks[0].content.style, style);
        f.compare_styles(cx);
        f.keys(cx, key);
        assert_eq!(f.doc(cx).blocks[0].content.style, Style::Body);
        f.keys(cx, key);
        f.keys(cx, "cmd-alt-0");
        assert_eq!(f.doc(cx).blocks[0].content.style, Style::Body);
    }
}

#[gpui::test]
fn original_selection_across_format_split_merge(cx: &mut TestAppContext) {
    let f = Fixture::new(cx);
    f.input(cx, "甲e\u{301}👨‍👩‍👧‍👦Y");
    f.keys(cx, "cmd-d cmd-j");
    let original = f.doc(cx);
    let p = original.blocks[0].id;
    let reverse = Selection {
        anchor: Point::new(p, 3),
        focus: Point::new(p, 1),
    };
    f.select(cx, reverse);
    f.keys(cx, "cmd-b");
    let styled = f.doc(cx);
    let middle = Selection::caret(Point::new(p, 2));
    f.select(cx, middle);
    f.keys(cx, "enter");
    let split = f.doc(cx);
    let right = Selection::caret(Point::new(split.blocks[1].id, 0));
    f.keys(cx, "backspace");
    for (keys, doc, selection) in [
        ("cmd-z", &split, right),
        ("cmd-z", &styled, middle),
        ("cmd-z", &original, reverse),
        ("cmd-shift-z", &styled, reverse),
        ("cmd-shift-z", &split, right),
        ("cmd-shift-z", &styled, middle),
    ] {
        f.keys(cx, keys);
        assert_eq!(f.doc(cx).blocks, doc.blocks);
        f.compare_styles(cx);
        assert_eq!(
            f.update(cx, |h, _, cx| h
                .active()
                .map
                .selection(h.active().view.read(cx))),
            Some(selection)
        );
    }
    f.keys(cx, "cmd-z cmd-z cmd-j cmd-z");
    assert_eq!(
        f.update(cx, |h, _, cx| h.tabs[0][0]
            .map
            .selection(h.tabs[0][0].view.read(cx))),
        Some(middle)
    );
    f.keys(cx, "cmd-j cmd-shift-z");
    assert_eq!(
        f.update(cx, |h, _, cx| h
            .active()
            .map
            .selection(h.active().view.read(cx))),
        Some(reverse)
    );
}

#[gpui::test]
fn html_paste_and_code(cx: &mut TestAppContext) {
    let f = Fixture::new(cx);
    f.keys(cx, "cmd-d");
    f.update(cx,|h,_,cx|{
        h.html=Some(r#"<h2>标题</h2><ul><li><input type="checkbox" checked><b>任务</b><ul><li><a href="https://example.invalid/path">说明</a></li></ul></li></ul><p><img src="https://example.invalid/blocked" alt="图"></p>"#.into());
        cx.write_to_clipboard(ClipboardItem::new_string("plain".into()));
    });
    let old = f.doc(cx);
    f.keys(cx, "cmd-v");
    let d = f.doc(cx);
    assert_eq!(d.revision, old.revision + 1);
    assert_eq!(d.blocks.len(), 4);
    assert_eq!(d.blocks[1].content.kind, Kind::Task { done: true });
    assert!(d.blocks[1].content.body.marks_at(1).bold);
    assert_eq!(d.blocks[2].depth, 1);
    assert_eq!(
        d.blocks[2].content.body.marks_at(1).href.as_deref(),
        Some("https://example.invalid/path")
    );
    f.compare_styles(cx);
    f.update(cx,|h,_,cx|{
        assert!(h.assets.borrow().images.is_empty());
        for p in &h.tabs[0]{
            let rows=p.view.read(cx).document().blocks();
            assert!(matches!(&rows[3].kind().inline_content().unwrap().objects[0].object,InlineObject::SmartChip{label,..} if label.contains("图")))
        }
    });
    f.keys(cx, "cmd-j cmd-z");
    assert_eq!(f.doc(cx).blocks, old.blocks);
    f.keys(cx, "cmd-shift-z");
    assert_eq!(f.doc(cx).blocks, d.blocks);
    f.keys(cx, "cmd-z cmd-shift-v");
    assert_eq!(f.state(cx).1, ["plain"]);
    f.keys(cx, "cmd-a cmd-shift-e");
    let sample = "  [[x]]\n\t  **abc**  ";
    cx.update(|cx| cx.write_to_clipboard(ClipboardItem::new_string(sample.into())));
    f.keys(cx, "cmd-v");
    assert_eq!(f.state(cx).1, [sample]);
    let code = f.doc(cx);
    assert!(matches!(
        code.blocks[0].content.style,
        libraline_core::Style::Code { .. }
    ));
    f.keys(cx, "cmd-a cmd-b");
    assert_eq!(f.doc(cx), code);
    f.keys(cx, "right enter");
    assert_eq!(f.state(cx).1, [format!("{sample}\n")]);
}

#[gpui::test]
fn link_edit_and_remove(cx: &mut TestAppContext) {
    let f = Fixture::new(cx);
    f.keys(cx, "cmd-k");
    f.input(cx, "文档 | file:///tmp/deny");
    f.keys(cx, "enter");
    assert!(f.update(cx, |h, _, _| h.field.is_some()));
    f.keys(cx, "escape cmd-k");
    f.input(cx, "文档 | https://example.invalid");
    f.keys(cx, "enter");
    let d = f.doc(cx);
    assert_eq!(d.blocks[0].content.body.plain(), "文档");
    assert_eq!(
        media::href(&d.blocks[0].content.body).as_deref(),
        Some("https://example.invalid/")
    );
    f.keys(cx, "cmd-k");
    f.input(cx, "指南 | http://example.invalid/guide");
    f.keys(cx, "enter");
    assert_eq!(f.state(cx).1, ["指南"]);
    f.op(cx, Op::Unlink);
    assert_eq!(f.doc(cx).blocks[0].content.body, Body::from("指南"));
    f.keys(cx, "cmd-z");
    assert_eq!(
        media::href(&f.doc(cx).blocks[0].content.body).as_deref(),
        Some("http://example.invalid/guide")
    );
}

#[gpui::test]
fn offline_formula(cx: &mut TestAppContext) {
    use libraline_core::Span;
    let f = Fixture::new(cx);
    f.keys(cx, "cmd-d");
    f.op(cx, Op::Formula);
    f.input(cx, "x^2");
    f.keys(cx, "enter");
    let original = f.doc(cx);
    assert_eq!(
        original.blocks[0].content.body.0,
        [Span::Formula("x^2".into())]
    );
    f.update(cx, |h, _, cx| {
        for p in &h.tabs[0] {
            let node = &p.view.read(cx).document().blocks()[0];
            assert!(matches!(
                node.kind().inline_content().unwrap().objects[0].object,
                InlineObject::Image { .. }
            ))
        }
    });
    f.op(cx, Op::Formula);
    f.input(cx, "x^{");
    f.keys(cx, "enter");
    assert_eq!(
        f.doc(cx).blocks[0].content.body.0,
        [Span::Formula("x^{".into())]
    );
    f.update(cx,|h,_,cx|{
        let b=&h.active().view.read(cx).document().blocks()[0];
        assert!(matches!(&b.kind().inline_content().unwrap().objects[0].object,InlineObject::SmartChip{label,..} if label.contains("Formula error")));
    });
    f.keys(cx, "cmd-z");
    assert_eq!(f.doc(cx).blocks, original.blocks);
    f.input(cx, "中文");
    f.keys(cx, "home right backspace");
    assert_eq!(f.doc(cx).blocks[0].content.body, Body::from("中文"));
    f.keys(cx, "cmd-j cmd-z");
    assert_eq!(f.doc(cx).blocks[0].content.body.len(), 3);
}

#[gpui::test]
fn local_png_jpeg_atomic(cx: &mut TestAppContext) {
    use libraline_core::Span;
    assert!(Raster::decode(vec![137, 80, 78, 71]).is_err());
    let f = Fixture::new(cx);
    for format in [image::ImageFormat::Png, image::ImageFormat::Jpeg] {
        f.keys(cx, "cmd-n cmd-d");
        let before = f.doc(cx);
        let mut bytes = std::io::Cursor::new(vec![]);
        image::DynamicImage::new_rgb8(3, 4)
            .write_to(&mut bytes, format)
            .unwrap();
        let bytes = bytes.into_inner();
        let image = Raster::decode(bytes.clone()).unwrap();
        let key = image.key.clone();
        let stage = |h: &mut Desktop, w: &mut Window, cx: &mut Context<Desktop>| {
            let s = h
                .workspace
                .session(h.active().id)
                .unwrap()
                .view(h.active().id)
                .unwrap()
                .selection
                .unwrap();
            h.stage_image(s, image.clone(), "alt".into(), cx).unwrap();
            h.focus(w, cx)
        };
        f.update(cx, stage);
        f.keys(cx, "escape");
        assert!(!f.update(cx, |h, _, _| h.assets.borrow().images.contains_key(&key)));
        assert_eq!(f.doc(cx), before);
        f.update(cx, stage);
        f.input(cx, "蓝色");
        f.keys(cx, "enter");
        let d = f.doc(cx);
        assert_eq!(
            d.blocks[0].content.body.0,
            [Span::Image {
                asset: key.clone(),
                alt: "蓝色".into()
            }]
        );
        f.update(cx,|h,_,cx|{
            assert_eq!(h.assets.borrow().images[&key].bytes,bytes);
            for p in &h.tabs[h.tab]{
                let b=&p.view.read(cx).document().blocks()[0];
                assert!(matches!(&b.kind().inline_content().unwrap().objects[0].object,InlineObject::Image{alt,..} if alt=="蓝色"));
            }
        });
        f.op(cx, Op::ImageAlt);
        f.input(cx, "新标签");
        f.keys(cx, "enter");
        assert_eq!(f.doc(cx).blocks[0].content.body.plain(), "新标签");
        f.keys(cx, "cmd-j cmd-z cmd-z");
        assert_eq!(f.doc(cx).blocks, before.blocks);
        f.keys(cx, "cmd-shift-z");
        assert_eq!(f.doc(cx).blocks, d.blocks);
    }
}
#[gpui::test]
fn image_released_on_discarded_redo_branch(cx: &mut TestAppContext) {
    let f = Fixture::new(cx);
    let mut bytes = std::io::Cursor::new(vec![]);
    image::DynamicImage::new_rgb8(3, 4)
        .write_to(&mut bytes, image::ImageFormat::Png)
        .unwrap();
    f.update(cx, |h, w, cx| {
        let s = h
            .workspace
            .session(h.active().id)
            .unwrap()
            .view(h.active().id)
            .unwrap()
            .selection
            .unwrap();
        h.stage_image(
            s,
            Raster::decode(bytes.into_inner()).unwrap(),
            "alt".into(),
            cx,
        )
        .unwrap();
        h.focus(w, cx)
    });
    f.keys(cx, "enter cmd-z");
    assert_eq!(f.update(cx, |h, _, _| h.assets.borrow().images.len()), 1);
    f.input(cx, "branch");
    assert_eq!(f.update(cx, |h, _, _| h.assets.borrow().images.len()), 0);
}

#[gpui::test]
fn inline_code_ingress(cx: &mut TestAppContext) {
    let f = Fixture::new(cx);
    f.keys(cx, "cmd-d");
    let old = f.doc(cx);
    f.update(cx,|h,_,cx|{h.html=Some("<p><strong><code style='font-style:italic'><b>x</b><i>y</i><a href='https://example.invalid'>z</a>\n\t  b<br> </code></strong></p><code>   </code>".into());cx.write_to_clipboard(ClipboardItem::new_string("fallback".into()));});
    f.keys(cx, "cmd-v");
    let d = f.doc(cx);
    f.compare_styles(cx);
    let bodies = d.blocks.iter().map(|b| &b.content.body);

    assert_eq!(
        bodies.clone().map(|b| b.plain()).collect::<Vec<_>>(),
        ["xyz\n\t  b\n ", "   "]
    );
    for b in bodies {
        for span in &b.0 {
            if let libraline_core::Span::Text(_, m) = span {
                assert_eq!(
                    m,
                    &libraline_core::Marks {
                        code: true,
                        ..Default::default()
                    }
                );
            }
        }
    }
    f.keys(cx, "cmd-j cmd-z");
    assert_eq!(f.doc(cx).blocks, old.blocks);
    f.keys(cx, "cmd-shift-z");
    assert_eq!(f.doc(cx).blocks, d.blocks);
    f.compare_styles(cx);
}

#[gpui::test]
fn html_spaces(cx: &mut TestAppContext) {
    let f = Fixture::new(cx);
    f.keys(cx, "cmd-d");
    let old = f.doc(cx);
    f.update(cx,|h,_,cx|{h.html=Some("<p><b>Hello</b>\n<i>world</i></p><ul><li data-checked='true'> <p>甲</p><ul><li>乙</li></ul></li></ul>".into());cx.write_to_clipboard(ClipboardItem::new_string("fallback".into()));});
    f.keys(cx, "cmd-v");
    let d = f.doc(cx);
    f.compare_styles(cx);
    let rows = d
        .blocks
        .iter()
        .map(|b| (b.depth, &b.content))
        .collect::<Vec<_>>();

    assert_eq!(
        rows.iter()
            .map(|(level, c)| (*level, c.body.plain()))
            .collect::<Vec<_>>(),
        [
            (0, "Hello world".to_string()),
            (0, "甲".into()),
            (1, "乙".into())
        ]
    );
    assert_eq!(rows[1].1.kind, Kind::Task { done: true });
    assert!(rows[0].1.body.marks_at(2).bold && rows[0].1.body.marks_at(8).italic);
    f.keys(cx, "cmd-j cmd-z");
    assert_eq!(f.doc(cx).blocks, old.blocks);
    f.keys(cx, "cmd-shift-z");
    assert_eq!(f.doc(cx).blocks, d.blocks);
    f.compare_styles(cx);
}
#[gpui::test]
fn html_fallback_and_atom_guard(cx: &mut TestAppContext) {
    let f = Fixture::new(cx);
    f.update(cx, |h, _, cx| {
        h.html = Some("<script>ignored()</script>".into());
        cx.write_to_clipboard(ClipboardItem::new_string("fallback".into()));
    });
    f.keys(cx, "cmd-v");
    assert_eq!(f.state(cx).1, ["fallback"]);
    f.update(cx, |h, _, _| {
        h.html = Some("<img src='https://example.invalid' alt='preview'>".into())
    });
    f.keys(cx, "cmd-v");
    let d = f.doc(cx);
    assert!(matches!(
        d.blocks[0].content.body.0.last(),
        Some(libraline_core::Span::Image { .. })
    ));
    f.keys(cx, "cmd-shift-e");
    assert_eq!(f.doc(cx), d);
}
#[gpui::test]
fn code_clears_peer_format(cx: &mut TestAppContext) {
    let f = Fixture::new(cx);
    f.keys(cx, "cmd-b cmd-d cmd-shift-e cmd-j");
    let old = f.doc(cx);
    f.input(cx, "x");
    assert_eq!(f.state(cx).1, ["x"]);
    assert_eq!(f.doc(cx).blocks[0].content.body, Body::from("x"));
    f.compare_styles(cx);
    f.keys(cx, "cmd-j cmd-z");
    assert_eq!(f.doc(cx).blocks, old.blocks);
}
#[gpui::test]
fn task_heading_html(cx: &mut TestAppContext) {
    let f = Fixture::new(cx);
    f.keys(cx, "cmd-d");
    let old = f.doc(cx);
    f.update(cx, |h, _, cx| {
        h.html = Some("<ul><li data-checked='true'><h2>甲</h2></li></ul>".into());
        cx.write_to_clipboard(ClipboardItem::new_string("fallback".into()));
    });
    f.keys(cx, "cmd-v");
    let d = f.doc(cx);
    f.compare_styles(cx);
    assert_eq!(d.blocks.len(), 1);
    let c = &d.blocks[0].content;
    assert_eq!(c.body.plain(), "甲");
    assert_eq!(c.style, libraline_core::Style::H2);
    assert_eq!(c.kind, Kind::Task { done: true });
    f.keys(cx, "cmd-j cmd-z");
    assert_eq!(f.doc(cx).blocks, old.blocks);
}
#[gpui::test]
fn link_keeps_styled_space(cx: &mut TestAppContext) {
    let f = Fixture::new(cx);
    f.keys(cx, "cmd-d");
    f.update(cx, |h, _, cx| {
        h.html = Some("<p><a href='https://example.invalid'><b>Hello </b></a>world</p>".into());
        cx.write_to_clipboard(ClipboardItem::new_string("fallback".into()));
    });
    f.keys(cx, "cmd-v");
    let old = f.doc(cx);
    f.select(cx, Selection::caret(Point::new(old.blocks[0].id, 2)));
    f.keys(cx, "cmd-k enter");
    assert_eq!(f.doc(cx), old);
    f.keys(cx, "cmd-k");
    f.input(cx, "Hello  | https://example.invalid/new|page");
    f.keys(cx, "enter");
    let mut expect = old.blocks[0].content.body.clone();
    let libraline_core::Span::Text(t, m) = &mut expect.0[0] else {
        panic!()
    };
    assert!(m.bold);
    assert_eq!(t, "Hello ");
    m.href = Some("https://example.invalid/new|page".into());
    assert_eq!(f.doc(cx).blocks[0].content.body, expect);
    f.compare_styles(cx);
    f.keys(cx, "cmd-j cmd-z");
    assert_eq!(f.doc(cx).blocks, old.blocks);
}
impl Fixture {
    fn attach(&self, cx: &mut TestAppContext, dir: &tempfile::TempDir, create: bool) {
        let store = if create {
            libraline_service::NoteService::create(dir.path())
        } else {
            libraline_service::NoteService::open(dir.path())
        }
        .unwrap();
        self.update(cx, |h, w, cx| {
            h.attach(dir.path().to_owned(), store, w, cx).unwrap()
        });
    }
    fn settle(&self, cx: &mut TestAppContext) {
        let start = std::time::Instant::now();
        while self.update(cx, |h, _, _| h.disk.choosing || !h.disk.pending.is_empty()) {
            assert!(start.elapsed().as_secs() < 10);
            cx.background_executor
                .advance_clock(std::time::Duration::from_millis(20));
            std::thread::sleep(std::time::Duration::from_millis(5))
        }
    }
    fn dirty(&self, cx: &mut TestAppContext) -> bool {
        self.update(cx, |h, _, _| {
            h.workspace.session(h.active().id).unwrap().dirty()
        })
    }
}
#[gpui::test]
fn disk_two_panes(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let other = tempfile::tempdir().unwrap();
    let f = Fixture::new(cx);
    f.attach(cx, &dir, true);
    f.update(cx,|h,_,cx|{
 h.html=Some("<h2>标题</h2><ul><li data-checked='true'><b>甲</b><ul><li><a href='https://example.invalid'>乙</a></li></ul></li></ul><pre> code\n  line</pre>".into());
 cx.write_to_clipboard(ClipboardItem::new_string("fallback".into()));
 });
    f.keys(cx, "cmd-v cmd-d cmd-j");
    let frozen = f.doc(cx);
    let hold = f.update(cx, |h, _, _| h.disk.store.as_ref().unwrap().pause());
    f.keys(cx, "cmd-s cmd-j cmd-s");
    assert!(f.update(cx, |h, _, _| h.disk.pending.len() == 1
        && h.status.contains("already in progress")));
    f.input(cx, "后续输入");
    let newer = f.doc(cx);
    assert!(newer.revision > frozen.revision);
    f.keys(cx, "cmd-w");
    assert!(!f.update(cx, |h, w, cx| h.request_exit(w, cx)));
    drop(hold);
    f.settle(cx);
    assert!(f.dirty(cx));
    f.update(cx, |h, _, _| {
        assert_eq!(
            h.disk.store.as_ref().unwrap().snapshot().unwrap().docs[&frozen.id],
            frozen
        );
        assert_eq!(
            h.workspace.session(h.active().id).unwrap().saved_revision(),
            Some(frozen.revision)
        );
    });
    f.keys(cx, "cmd-w");
    assert!(f.update(cx, |h, _, _| h.disk.confirm == Some(Intent::Quit)));
    f.keys(cx, "escape");
    assert!(f.update(cx, |h, _, _| h.disk.confirm.is_none()));
    assert_eq!(newer, f.doc(cx));
    f.keys(cx, "cmd-d cmd-s");
    f.settle(cx);
    assert!(!f.dirty(cx));
    f.attach(cx, &other, true);
    assert_ne!(f.doc(cx).id, newer.id);
    f.input(cx, "其他工作区");
    f.keys(cx, "cmd-s");
    f.settle(cx);
    f.attach(cx, &dir, false);
    assert_eq!(f.doc(cx), newer);
    assert!(!f.dirty(cx));
    f.keys(cx, "cmd-d");
    f.compare_styles(cx);
    assert_eq!(
        f.update(cx, |h, _, _| h
            .workspace
            .session(h.active().id)
            .unwrap()
            .history()),
        (0, 0)
    );
}
#[gpui::test]
fn disk_image_formula_and_retry(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let f = Fixture::new(cx);
    f.attach(cx, &dir, true);
    f.keys(cx, "cmd-d");
    let mut bytes = std::io::Cursor::new(vec![]);
    image::DynamicImage::new_rgb8(3, 4)
        .write_to(&mut bytes, image::ImageFormat::Png)
        .unwrap();
    let bytes = bytes.into_inner();
    let image = Raster::decode(bytes.clone()).unwrap();
    let key = image.key.clone();
    f.update(cx, |h, w, cx| {
        let s = h
            .workspace
            .session(h.active().id)
            .unwrap()
            .view(h.active().id)
            .unwrap()
            .selection
            .unwrap();
        h.stage_image(s, image, "图片".into(), cx).unwrap();
        h.focus(w, cx);
    });
    f.keys(cx, "enter right");
    f.op(cx, Op::Formula);
    f.input(cx, "x^2");
    f.keys(cx, "enter");
    let expected = f.doc(cx);
    let bad = Id::encode([31; 12]);
    f.update(cx, |h, _, cx| {
        let v = h.active().id;
        let d = h.workspace.session(v).unwrap().doc();
        h.workspace
            .edit(
                v,
                d.revision,
                vec![Edit::Replace(
                    d.blocks[0].id,
                    0..0,
                    Body(vec![libraline_core::Span::Page {
                        document: bad,
                        label: "Unsaved".into(),
                    }]),
                )],
            )
            .unwrap();
        h.sync(cx)
    });
    f.keys(cx, "cmd-s");
    f.settle(cx);
    assert!(f.dirty(cx));
    assert!(f.update(cx, |h, _, _| {
        h.status.contains("Save")
            && h.disk
                .store
                .as_ref()
                .unwrap()
                .snapshot()
                .unwrap()
                .images
                .is_empty()
    }));
    f.keys(cx, "cmd-j cmd-z");
    assert_eq!(f.doc(cx).blocks, expected.blocks);
    f.keys(cx, "cmd-s");
    f.settle(cx);
    assert!(!f.dirty(cx));
    let saved = f.doc(cx);
    f.update(cx, |h, _, _| drop(h.disk.store.take()));
    f.attach(cx, &dir, false);
    assert_eq!(f.doc(cx), saved);
    assert!(
        saved.blocks[0]
            .content
            .body
            .0
            .iter()
            .any(|s| matches!(s,libraline_core::Span::Formula(v) if v=="x^2"))
    );
    f.update(cx, |h, _, _| {
        assert_eq!(h.assets.borrow().images[&key].bytes, bytes)
    });
}

#[gpui::test]
fn disk_inflight_timeout(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let f = Fixture::new(cx);
    f.attach(cx, &dir, true);
    // Exercise receipt recovery with a real multi-megabyte PNG in the same
    // frozen request, rather than just a large decoded, compressible bitmap.
    let mut seed = 1u32;
    let pixels = image::RgbImage::from_fn(1024, 1024, |_, _| {
        seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
        let [_, r, g, b] = seed.to_le_bytes();
        image::Rgb([r, g, b])
    });
    let mut bytes = std::io::Cursor::new(Vec::new());
    pixels
        .write_to(&mut bytes, image::ImageFormat::Png)
        .unwrap();
    let bytes = bytes.into_inner();
    assert!(bytes.len() > 2 * 1024 * 1024);
    let image = Raster::decode(bytes.clone()).unwrap();
    let key = image.key.clone();
    f.update(cx, |h, w, cx| {
        let view = h.active().id;
        let selection = h
            .workspace
            .session(view)
            .unwrap()
            .view(view)
            .unwrap()
            .selection
            .unwrap();
        h.stage_image(selection, image, "验收".into(), cx).unwrap();
        h.focus(w, cx);
    });
    f.keys(cx, "enter right");
    f.input(cx, "已提交批次");
    f.keys(cx, "cmd-d");
    let old = f.doc(cx);
    let hold = f.update(cx, |h, _, _| h.disk.store.as_ref().unwrap().pause());
    f.keys(cx, "cmd-s cmd-j");
    let start = std::time::Instant::now();
    while !f.update(cx, |h, _, _| h.disk.uncertain.contains(&old.id)) {
        assert!(start.elapsed().as_secs() < 5);
        cx.background_executor
            .advance_clock(std::time::Duration::from_millis(30));
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    f.draw(cx);
    assert!(
        gpui::VisualTestContext::from_window(f.window, cx)
            .debug_bounds("Pending confirmation")
            .is_some()
    );
    let req = f.update(cx, |h, _, _| h.disk.pending[&old.id]);
    f.input(cx, "新修改");
    f.keys(cx, "cmd-s cmd-w");
    assert!(f.dirty(cx));
    f.update(cx, |h, w, cx| {
        assert_eq!(h.disk.pending[&old.id], req);
        assert!(
            h.disk
                .store
                .as_ref()
                .unwrap()
                .receipt(req)
                .unwrap()
                .is_none()
        );
        assert!(!h.request_exit(w, cx));
    });
    drop(hold);
    f.settle(cx);
    assert!(f.dirty(cx));
    f.update(cx, |h, _, _| {
        assert!(h.disk.uncertain.is_empty());
        assert_eq!(
            h.disk.store.as_ref().unwrap().snapshot().unwrap().docs[&old.id],
            old
        );
        assert_eq!(
            h.workspace.session(h.active().id).unwrap().saved_revision(),
            Some(old.revision)
        );
    });
    f.keys(cx, "cmd-s");
    f.settle(cx);
    assert!(!f.dirty(cx));
    let expected = f.doc(cx);
    f.update(cx, |h, _, _| drop(h.disk.store.take()));
    f.attach(cx, &dir, false);
    assert_eq!(f.doc(cx), expected);
    f.update(cx, |h, _, _| {
        assert_eq!(h.assets.borrow().images[&key].bytes, bytes)
    });
}

impl Fixture {
    fn title(&self, cx: &mut TestAppContext, name: &str) {
        self.keys(cx, "cmd-r");
        self.input(cx, name);
        self.keys(cx, "enter");
    }
    fn choose(&self, cx: &mut TestAppContext, target: libraline_core::graph::Target) {
        if self.update(cx, |h, _, _| h.menu.as_ref().unwrap().prompting()) {
            self.keys(cx, "down");
        }
        let index = self.update(cx, |h, _, _| {
            h.menu
                .as_ref()
                .unwrap()
                .items
                .iter()
                .position(|row| row.0 == target)
                .unwrap()
        });
        for _ in 0..index {
            self.keys(cx, "down")
        }
        self.keys(cx, "enter")
    }
    fn focus_point(&self, cx: &mut TestAppContext) -> Point {
        self.update(cx, |h, _, _| {
            h.workspace
                .session(h.active().id)
                .unwrap()
                .view(h.active().id)
                .unwrap()
                .selection
                .unwrap()
                .focus
        })
    }
    fn chip(&self, cx: &mut TestAppContext) -> String {
        self.update(cx, |h, _, cx| {
            let row = &h.active().view.read(cx).document().blocks()[0];
            row.kind().inline_content().unwrap().objects[0]
                .object
                .read_data::<inline_link::Reference>()
                .unwrap()
                .0
                .clone()
        })
    }
}
#[gpui::test]
fn page_link_flow(cx: &mut TestAppContext) {
    use libraline_core::graph::Target;
    let dir = tempfile::tempdir().unwrap();
    let f = Fixture::new(cx);
    f.attach(cx, &dir, true);
    f.title(cx, "章节A");
    let a = f.doc(cx);
    f.keys(cx, "cmd-n");
    f.title(cx, "章节A");
    assert!(f.update(cx, |h, _, _| h.field.is_some()
        && h.status.contains("existing page")));
    f.keys(cx, "escape");
    f.title(cx, "B");
    f.input(cx, "[[章节");
    f.keys(cx, "enter");
    assert!(f.update(cx, |h, _, _| h.status.contains("Save the source")));
    f.keys(cx, "escape");
    assert_eq!(f.state(cx).1, ["[[章节"]);
    f.keys(cx, "cmd-a backspace");
    f.op(cx, Op::Show(0));
    f.keys(cx, "cmd-s");
    f.settle(cx);
    f.op(cx, Op::Show(1));
    f.input(cx, "[[");
    f.input(cx, "章节");
    f.choose(cx, Target::page(a.id));
    assert!(!f.update(cx, |h, _, _| h.can_slash()));
    assert_eq!(f.chip(cx), "章节A");
    let b = f.doc(cx);
    f.keys(cx, "cmd-l");
    assert_eq!(f.doc(cx).id, a.id);
    f.title(cx, "新标题");
    f.op(cx, Op::Backlinks(true));
    f.choose(cx, Target::row(b.id, b.blocks[0].id));
    assert_eq!(f.chip(cx), "新标题");
    assert_eq!(f.doc(cx), b);
    f.keys(cx, "right");
    f.op(cx, Op::Alias);
    assert!(f.update(cx, |h, _, _| { h.field.is_some() }));
    f.input(cx, "别名");
    f.keys(cx, "enter");
    assert_eq!(f.chip(cx), "别名");
    f.keys(cx, "cmd-l");
    assert_eq!(f.doc(cx).id, a.id);
    f.keys(cx, "cmd-,");
    assert_eq!(f.doc(cx).id, b.id);
    f.op(cx, Op::RemoveRef);
    assert!(f.doc(cx).blocks[0].content.body.is_empty());
    f.op(cx, Op::Show(0));
    f.op(cx, Op::Backlinks(true));
    assert!(f.update(cx, |h, _, _| h.menu.as_ref().unwrap().items.is_empty()));
}
#[gpui::test]
fn block_link_flow(cx: &mut TestAppContext) {
    use libraline_core::graph::Target;
    let dir = tempfile::tempdir().unwrap();
    let f = Fixture::new(cx);
    f.attach(cx, &dir, true);
    f.title(cx, "A");
    cx.update(|cx| {
        cx.write_to_clipboard(ClipboardItem::new_string(
            "左\n    同名\n右\n    同名".into(),
        ))
    });
    f.keys(cx, "cmd-v cmd-s");
    f.settle(cx);
    let a = f.doc(cx);
    let p = a.blocks[1].id;
    let q = a.blocks[3].id;
    f.keys(cx, "cmd-n");
    f.title(cx, "B");
    f.input(cx, "((同名");
    let labels = f.update(cx, |h, _, _| h.menu.as_ref().unwrap().items.clone());
    assert_eq!(labels.len(), 2);
    assert!(labels[0].1.description().contains("左") && labels[1].1.description().contains("右"));
    f.choose(cx, Target::row(a.id, q));
    assert_eq!(f.chip(cx), "同名");
    f.keys(cx, "cmd-s");
    f.settle(cx);
    let b = f.doc(cx);
    f.keys(cx, "cmd-l");
    assert_eq!(f.focus_point(cx).block, q);
    f.keys(cx, "end");
    f.input(cx, "!");
    f.keys(cx, "shift-tab cmd-shift-up");
    assert_eq!(f.focus_point(cx).block, q);
    f.op(cx, Op::Backlinks(true));
    assert!(f.update(cx, |h, _, _| h.menu.as_ref().unwrap().items.is_empty()));
    f.op(cx, Op::Backlinks(false));
    f.choose(cx, Target::row(b.id, b.blocks[0].id));
    assert_eq!(f.chip(cx), "同名!");
    f.keys(cx, "right cmd-l");
    assert_eq!(f.focus_point(cx).block, q);
    f.keys(cx, "cmd-shift-backspace cmd-s");
    f.settle(cx);
    f.op(cx, Op::Show(1));
    assert!(f.chip(cx).contains("Broken reference"));
    f.keys(cx, "cmd-l");
    assert_eq!(f.doc(cx).id, b.id);
    f.op(cx, Op::Show(0));
    f.keys(cx, "cmd-z cmd-s");
    f.settle(cx);
    assert!(!f.dirty(cx));
    f.op(cx, Op::Show(1));
    assert_eq!(f.chip(cx), "同名!");
    f.op(cx, Op::Show(0));
    f.keys(cx, "cmd-shift-z cmd-s");
    f.settle(cx);
    f.op(cx, Op::Show(1));
    f.title(cx, "B2");
    f.keys(cx, "cmd-s");
    f.settle(cx);
    assert!(!f.dirty(cx));
    f.update(cx, |h, _, _| drop(h.disk.store.take()));
    f.attach(cx, &dir, false);
    let tab = usize::from(f.doc(cx).id == b.id);
    f.op(cx, Op::Show(tab));
    f.select(cx, Selection::caret(Point::new(p, 0)));
    f.op(cx, Op::Backlinks(false));
    assert!(f.update(cx, |h, _, _| h.menu.as_ref().unwrap().items.is_empty()));
    f.keys(cx, "escape end enter");
    f.input(cx, "同名");
    assert_ne!(f.focus_point(cx).block, q);
    f.op(cx, Op::Show(1 - tab));
    assert!(f.chip(cx).contains("Broken reference"));
    f.keys(cx, "cmd-l");
    assert_eq!(f.doc(cx).id, b.id);
}

#[gpui::test]
fn link_dependencies_and_copy(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let f = Fixture::new(cx);
    f.attach(cx, &dir, true);
    f.input(cx, "来源");
    f.keys(cx, "cmd-shift-l cmd-n cmd-v");
    assert!(f.doc(cx).blocks[0].content.body.is_empty());
    f.keys(cx, "cmd-s");
    f.settle(cx);
    let b = f.doc(cx);
    f.op(cx, Op::Show(0));
    f.keys(cx, "cmd-s");
    f.settle(cx);
    let a = f.doc(cx);
    f.keys(cx, "cmd-c");
    assert_eq!(
        cx.update(|cx| cx.read_from_clipboard().unwrap().text())
            .unwrap(),
        "来源"
    );
    f.keys(cx, "cmd-shift-l");
    assert_eq!(
        cx.update(|cx| cx.read_from_clipboard().unwrap().text())
            .unwrap(),
        format!("(({}))", a.blocks[0].id)
    );
    f.op(cx, Op::Show(1));
    f.keys(cx, "cmd-v");
    assert_eq!(f.chip(cx), "来源");
    f.op(cx, Op::Show(0));
    f.keys(cx, "cmd-shift-backspace cmd-s");
    f.settle(cx);
    f.op(cx, Op::Show(1));
    assert!(f.chip(cx).contains("Broken reference"));
    f.keys(cx, "cmd-s");
    f.settle(cx);
    assert!(f.dirty(cx));
    f.update(cx, |h, _, _| {
        let s = h.disk.store.as_ref().unwrap().snapshot().unwrap();
        assert_eq!(s.docs[&b.id], b);
        assert!(s.docs[&a.id].blocks.is_empty());
    });
    f.keys(cx, "cmd-o");
    assert!(f.update(cx, |h, _, _| h.disk.confirm == Some(Intent::Open)));
    f.keys(cx, "escape");
    assert!(f.chip(cx).contains("Broken reference"));
    f.update(cx, |h, _, _| drop(h.disk.store.take()));
    f.attach(cx, &dir, false);
    f.update(cx, |h, _, _| {
        assert_eq!(h.workspace.documents().find(|d| d.id == b.id).unwrap(), &b)
    });
}
#[gpui::test]
fn cyclic_links_and_rename_history(cx: &mut TestAppContext) {
    use libraline_core::graph::{Graph, Target};
    let f = Fixture::new(cx);
    f.title(cx, "最初");
    f.title(cx, "现在");
    f.keys(cx, "cmd-n");
    f.title(cx, "最初");
    f.op(cx, Op::Show(0));
    f.keys(cx, "cmd-z");
    assert_eq!(f.doc(cx).title, "现在");
    f.input(cx, "甲");
    f.keys(cx, "enter");
    f.input(cx, "乙");
    let d = f.doc(cx);
    let x = d.blocks[0].id;
    let y = d.blocks[1].id;
    f.input(cx, "((甲");
    f.choose(cx, Target::row(d.id, x));
    f.select(cx, Selection::caret(Point::new(x, 1)));
    f.input(cx, "((乙");
    f.choose(cx, Target::row(d.id, y));
    let d = f.doc(cx);
    let g = Graph::new(std::iter::once(&d));
    for (a, b) in [(x, y), (y, x)] {
        assert_eq!(
            g.backlinks(Target::row(d.id, a)),
            [Target::row(d.id, b)].into()
        );
        assert!(g.visible(&d.block(a).unwrap().content.body).chars().count() < 10);
    }
    f.keys(cx, "cmd-l");
    assert_eq!(f.focus_point(cx).block, y);
    f.keys(cx, "cmd-,");
    assert_eq!(f.focus_point(cx).block, x);
}

#[gpui::test]
fn reject_failed_source_then_discard(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let f = Fixture::new(cx);
    f.attach(cx, &dir, true);
    f.title(cx, "B");
    f.input(cx, "已有内容");
    f.keys(cx, "cmd-s");
    f.settle(cx);
    let b = f.doc(cx);
    f.keys(cx, "cmd-n");
    f.input(cx, "不可提交");
    f.update(cx, |h, _, cx| {
        let v = h.active().id;
        let d = h.workspace.session(v).unwrap().doc();
        h.workspace
            .edit(
                v,
                d.revision,
                vec![Edit::Replace(
                    d.blocks[0].id,
                    0..0,
                    Body(vec![libraline_core::Span::Page {
                        document: Id::encode([53; 12]),
                        label: "缺失".into(),
                    }]),
                )],
            )
            .unwrap();
        h.sync(cx);
    });
    f.keys(cx, "cmd-s");
    f.settle(cx);
    assert!(f.dirty(cx));
    f.op(cx, Op::Show(0));
    f.input(cx, "((不可提交");
    f.keys(cx, "enter");
    assert!(f.update(cx, |h, _, _| h.status.contains("Save the source")));
    f.keys(cx, "escape cmd-o");
    assert!(f.update(cx, |h, _, _| h.disk.confirm == Some(Intent::Open)));
    f.update(cx, |h, _, _| drop(h.disk.store.take()));
    f.attach(cx, &dir, false);
    assert_eq!(f.doc(cx), b);
    assert_eq!(f.update(cx, |h, _, _| h.tabs.len()), 1);
}
#[gpui::test]
fn stale_undo_after_remove(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let f = Fixture::new(cx);
    f.attach(cx, &dir, true);
    f.input(cx, "target");
    f.keys(cx, "cmd-s");
    f.settle(cx);
    f.keys(cx, "cmd-shift-l cmd-n cmd-v cmd-s");
    f.settle(cx);
    f.op(cx, Op::Show(0));
    f.keys(cx, "cmd-shift-backspace cmd-s");
    f.settle(cx);
    f.op(cx, Op::Show(1));
    assert!(f.chip(cx).contains("Broken reference"));
    f.op(cx, Op::RemoveRef);
    f.keys(cx, "cmd-s");
    f.settle(cx);
    let clean = f.doc(cx);
    assert!(!f.dirty(cx));
    f.keys(cx, "cmd-z cmd-s");
    f.settle(cx);
    assert!(f.dirty(cx));
    assert!(f.chip(cx).contains("Broken reference"));
    assert_eq!(
        f.update(cx, |h, _, _| h
            .disk
            .store
            .as_ref()
            .unwrap()
            .snapshot()
            .unwrap()
            .docs[&clean.id]
            .clone()),
        clean
    );
}
#[gpui::test]
fn long_jump_to_block(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let f = Fixture::new(cx);
    f.attach(cx, &dir, true);
    let lines = (1..=150)
        .map(|i| format!("target {i}"))
        .collect::<Vec<_>>()
        .join("\n");
    cx.update(|cx| cx.write_to_clipboard(ClipboardItem::new_string(lines)));
    f.keys(cx, "cmd-v cmd-s");
    f.settle(cx);
    let a = f.doc(cx);
    let id = a.blocks[130].id;
    f.select(cx, Selection::caret(Point::new(a.blocks[0].id, 0)));
    f.keys(cx, "cmd-n");
    f.input(cx, "((target 131");
    f.keys(cx, "enter cmd-l");
    assert_eq!(f.focus_point(cx).block, id);
    f.draw(cx);
    f.draw(cx);
    f.assert_caret_visible(cx);
}

#[gpui::test]
fn durable_rename_conflict(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let f = Fixture::new(cx);
    f.attach(cx, &dir, true);
    f.title(cx, "甲");
    f.keys(cx, "cmd-s");
    f.settle(cx);
    let a = f.doc(cx);
    f.keys(cx, "cmd-n");
    f.title(cx, "乙");
    f.keys(cx, "cmd-s");
    f.settle(cx);
    let b = f.doc(cx);
    f.op(cx, Op::Show(0));
    f.title(cx, "丙");
    f.op(cx, Op::Show(1));
    f.title(cx, "甲");
    f.keys(cx, "cmd-s");
    f.settle(cx);
    assert!(f.dirty(cx));
    assert_eq!(f.doc(cx).title, "甲");
    f.update(cx, |h, _, _| {
        let snap = h.disk.store.as_ref().unwrap().snapshot().unwrap();
        assert_eq!(snap.docs[&a.id], a);
        assert_eq!(snap.docs[&b.id], b);
    });
    f.op(cx, Op::Show(0));
    f.keys(cx, "cmd-s");
    f.settle(cx);
    f.op(cx, Op::Show(1));
    f.keys(cx, "cmd-s");
    f.settle(cx);
    assert!(!f.dirty(cx));
    f.update(cx, |h, _, _| drop(h.disk.store.take()));
    f.attach(cx, &dir, false);
    f.update(cx, |h, _, _| {
        for doc in h.workspace.documents() {
            assert_eq!(doc.title, if doc.id == a.id { "丙" } else { "甲" })
        }
    });
}
#[gpui::test]
fn focused_origin_survives_target_edit(cx: &mut TestAppContext) {
    let f = Fixture::new(cx);
    f.input(cx, "X");
    f.keys(cx, "enter");
    f.input(cx, "Y");
    f.keys(cx, "cmd-shift-l");
    let d = f.doc(cx);
    let x = d.blocks[0].id;
    let y = d.blocks[1].id;
    f.select(cx, Selection::caret(Point::new(x, 1)));
    f.keys(cx, "cmd-v cmd-.");
    let before = f.focus_point(cx);
    f.keys(cx, "cmd-l");
    assert_eq!(f.focus_point(cx).block, y);
    f.input(cx, "new");
    f.keys(cx, "cmd-,");
    assert_eq!(f.focus_point(cx), before);
    assert_eq!(f.update(cx, |h, _, _| h.active().root), Some(x));
    assert_eq!(f.doc(cx).blocks[1].content.body.plain(), "newY");
}
#[gpui::test]
fn matrix_a_last_undo_and_reopen(cx: &mut TestAppContext) {
    use libraline_core::graph::{Graph, Target};
    let dir = tempfile::tempdir().unwrap();
    let f = Fixture::new(cx);
    f.attach(cx, &dir, true);
    f.input(cx, "同名");
    f.keys(cx, "enter");
    f.input(cx, "同名");
    f.keys(cx, "cmd-s");
    f.settle(cx);
    let a = f.doc(cx);
    let p = a.blocks[0].id;
    let q = a.blocks[1].id;
    f.keys(cx, "cmd-shift-l cmd-n cmd-v cmd-s");
    f.settle(cx);
    let b = f.doc(cx);
    f.keys(cx, "cmd-l");
    f.title(cx, "Rename");
    f.keys(cx, "cmd-shift-up");
    for (key, live) in [
        ("", true),
        ("cmd-shift-backspace", false),
        ("cmd-z", true),
        ("cmd-shift-z", false),
        ("cmd-z", true),
    ] {
        if !key.is_empty() {
            f.keys(cx, key)
        }
        f.keys(cx, "cmd-s");
        f.settle(cx);
        assert!(!f.dirty(cx));
        f.update(cx, |h, _, _| {
            let g = Graph::new(h.workspace.documents());
            assert!(g.backlinks(Target::row(a.id, p)).is_empty());
            assert_eq!(g.exists(Target::row(a.id, q)), live);
        });
        f.op(cx, Op::Show(1));
        assert_eq!(f.chip(cx).contains("Broken reference"), !live);
        f.keys(cx, "cmd-l");
        if live {
            assert_eq!(f.focus_point(cx).block, q)
        } else {
            assert_eq!(f.doc(cx).id, b.id);
            f.op(cx, Op::Show(0))
        }
    }
    f.update(cx, |h, _, _| drop(h.disk.store.take()));
    f.attach(cx, &dir, false);
    if f.doc(cx).id != b.id {
        f.op(cx, Op::Show(1))
    }
    f.keys(cx, "cmd-l");
    assert_eq!(f.focus_point(cx).block, q);
    f.update(cx, |h, _, _| {
        assert!(
            Graph::new(h.workspace.documents())
                .backlinks(Target::row(a.id, p))
                .is_empty()
        )
    });
}
#[gpui::test]
fn nested_jump_scroll(cx: &mut TestAppContext) {
    let f = Fixture::new(cx);
    let lines = (1..=140)
        .map(|i| format!("Row {i:03}"))
        .collect::<Vec<_>>()
        .join("\n");
    cx.update(|cx| cx.write_to_clipboard(ClipboardItem::new_string(lines)));
    f.keys(cx, "cmd-v");
    let d = f.doc(cx);
    f.select(cx, Selection::caret(Point::new(d.blocks[0].id, 0)));
    f.keys(cx, "cmd-shift-l");
    f.select(cx, Selection::caret(Point::new(d.blocks[72].id, 7)));
    f.keys(cx, "cmd-v");
    let at = f.focus_point(cx);
    let start = f.update(cx, |h, _, _| h.active().y);
    assert!(start > 0.);
    f.keys(cx, "cmd-. cmd-l cmd-.");
    assert_eq!(f.focus_point(cx).block, d.blocks[0].id);
    f.keys(cx, "cmd-, cmd-, cmd-,");
    f.draw(cx);
    f.draw(cx);
    assert_eq!(f.focus_point(cx), at);
    let end = f.update(cx, |h, _, _| h.active().y);
    assert!((start - end).abs() < 25., "{start} -> {end}");
}
#[gpui::test]
fn pasted_reference_stays_in_subtree(cx: &mut TestAppContext) {
    use libraline_core::graph::{Graph, Target};
    let dir = tempfile::tempdir().unwrap();
    let f = Fixture::new(cx);
    f.attach(cx, &dir, true);
    f.input(cx, "P");
    f.keys(cx, "enter tab");
    f.input(cx, "Q");
    let a = f.doc(cx);
    f.keys(cx, "cmd-shift-l");
    f.select(cx, Selection::caret(Point::new(a.blocks[0].id, 1)));
    f.keys(cx, "cmd-v cmd-shift-c cmd-n cmd-v");
    let b = f.doc(cx);
    assert_eq!(b.blocks.len(), 2);
    let copy = Target::row(b.id, b.blocks[1].id);
    assert_ne!(copy.block, Some(a.blocks[1].id));
    assert_eq!(
        Target::of(b.blocks[0].content.body.0.last().unwrap()),
        Some(copy)
    );
    f.keys(cx, "cmd-s");
    f.settle(cx);
    assert!(!f.dirty(cx));
    f.op(cx, Op::Show(0));
    f.select(cx, Selection::caret(Point::new(a.blocks[1].id, 0)));
    f.keys(cx, "cmd-shift-l");
    f.op(cx, Op::Show(1));
    f.keys(cx, "cmd-v");
    assert_eq!(f.doc(cx), b);
    f.select(cx, Selection::caret(Point::new(b.blocks[0].id, 2)));
    f.op(cx, Op::Alias);
    f.input(cx, "Alias");
    f.keys(cx, "enter cmd-l");
    assert_eq!(f.focus_point(cx).block, b.blocks[1].id);
    f.keys(cx, "cmd-,");
    f.op(cx, Op::RemoveRef);
    f.update(cx, |h, _, _| {
        assert!(
            Graph::new(h.workspace.documents())
                .backlinks(copy)
                .is_empty()
        )
    });
}
#[gpui::test]
fn jump_same_selection(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let f = Fixture::new(cx);
    f.attach(cx, &dir, true);
    let lines = (1..=150)
        .map(|i| format!("target {i}"))
        .collect::<Vec<_>>()
        .join("\n");
    cx.update(|cx| cx.write_to_clipboard(ClipboardItem::new_string(lines)));
    f.keys(cx, "cmd-v cmd-s");
    f.settle(cx);
    let a = f.doc(cx);
    let id = a.blocks[130].id;
    f.select(cx, Selection::caret(Point::new(id, 0)));
    f.update(cx, |h, _, cx| {
        h.active()
            .view
            .update(cx, |v, cx| projection::scroll_to(v, 0., cx))
    });
    assert!(f.update(cx, |h, _, _| h.active().y) < 10.);
    f.keys(cx, "cmd-n");
    f.input(cx, "((target 131");
    f.keys(cx, "enter cmd-l");
    assert_eq!(f.focus_point(cx).block, id);
    f.draw(cx);
    f.draw(cx);
    f.assert_caret_visible(cx);
}

#[gpui::test]
fn backlink_same_selection(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let f = Fixture::new(cx);
    f.attach(cx, &dir, true);
    f.input(cx, "来源");
    f.keys(cx, "cmd-s");
    f.settle(cx);
    f.keys(cx, "cmd-n");
    let lines = (1..=150)
        .map(|i| format!("source {i}"))
        .collect::<Vec<_>>()
        .join("\n");
    cx.update(|cx| cx.write_to_clipboard(ClipboardItem::new_string(lines)));
    f.keys(cx, "cmd-v");
    let id = f.doc(cx).blocks[130].id;
    f.select(cx, Selection::caret(Point::new(id, 0)));
    f.input(cx, "((来源");
    f.keys(cx, "enter home");
    assert_eq!(f.focus_point(cx), Point::new(id, 0));
    f.update(cx, |h, _, cx| {
        h.active()
            .view
            .update(cx, |v, cx| projection::scroll_to(v, 0., cx))
    });
    assert!(f.update(cx, |h, _, _| h.active().y) < 10.);
    f.op(cx, Op::Show(0));
    f.op(cx, Op::Backlinks(false));
    f.keys(cx, "enter");
    assert_eq!(f.focus_point(cx).block, id);
    f.draw(cx);
    f.draw(cx);
    f.assert_caret_visible(cx);
}
impl Fixture {
    fn search(&self, cx: &mut TestAppContext, q: &str) -> Vec<libraline_core::graph::Target> {
        self.keys(cx, "cmd-f");
        if !q.is_empty() {
            self.input(cx, q)
        }
        self.update(cx, |h, _, _| {
            h.field
                .as_ref()
                .unwrap()
                .search
                .as_ref()
                .unwrap()
                .hits
                .iter()
                .map(|hit| hit.target)
                .collect()
        })
    }
}
#[gpui::test]
fn search_paths_jump_back(cx: &mut TestAppContext) {
    use libraline_core::graph::Target;
    let f = Fixture::new(cx);
    f.title(cx, "项目进展");
    cx.update(|cx| {
        cx.write_to_clipboard(ClipboardItem::new_string(
            "甲\n    乙\n        进展\n丙\n    进展".into(),
        ))
    });
    f.keys(cx, "cmd-v cmd-d cmd-j");
    let d = f.doc(cx);
    for i in [1, 0] {
        f.select(cx, Selection::caret(Point::new(d.blocks[i].id, 0)));
        f.keys(cx, "cmd-up")
    }
    let before = f.focus_point(cx);
    let targets = f.search(cx, "进展");
    assert_eq!(
        targets,
        [
            Target::page(d.id),
            Target::row(d.id, d.blocks[2].id),
            Target::row(d.id, d.blocks[4].id)
        ]
    );
    f.update(cx, |h, _, _| {
        let hits = &h.field.as_ref().unwrap().search.as_ref().unwrap().hits;
        assert_eq!(hits[1].path, ["甲", "乙"]);
        assert_eq!(hits[2].path, ["丙"]);
    });
    f.keys(cx, "down enter");
    assert_eq!(f.focus_point(cx).block, d.blocks[2].id);
    assert_eq!(f.update(cx, |h, _, _| h.active().map.rows.len()), 5);
    f.keys(cx, "cmd-,");
    assert_eq!(f.focus_point(cx), before);
    assert_eq!(f.update(cx, |h, _, _| h.active().map.rows.len()), 3);
    assert_eq!(f.doc(cx), d);
    f.search(cx, "进展");
    f.op(cx, Op::Found(targets[2]));
    assert_eq!(f.focus_point(cx).block, d.blocks[4].id);
    f.keys(cx, "cmd-enter cmd-enter");
    assert!(matches!(
        f.doc(cx).blocks[4].content.kind,
        Kind::Task { done: true }
    ));
    f.keys(cx, "cmd-z cmd-z");
    assert_eq!(f.doc(cx).blocks, d.blocks);
}
#[gpui::test]
fn search_live_and_reopen(cx: &mut TestAppContext) {
    use libraline_core::graph::Target;
    let dir = tempfile::tempdir().unwrap();
    let f = Fixture::new(cx);
    f.attach(cx, &dir, true);
    f.update(cx,|h,_,cx|{
 h.html=Some("<h1><strong>跨样</strong><i>式</i><a href='https://hidden.invalid'>RoAm</a>研究</h1><p>研究</p>".into());
 cx.write_to_clipboard(ClipboardItem::new_string("fallback".into()));
 });
    f.keys(cx, "cmd-v cmd-s");
    f.settle(cx);
    let d = f.doc(cx);
    let first = Target::row(d.id, d.blocks[0].id);
    let last = Target::row(d.id, d.blocks[1].id);
    for (q, want) in [
        ("", vec![]),
        ("  ", vec![]),
        ("hidden.invalid", vec![]),
        ("strong", vec![]),
        ("跨样式roAM研", vec![first]),
        ("研究", vec![first, last]),
    ] {
        assert_eq!(f.search(cx, q), want);
        f.keys(cx, "escape");
        assert_eq!(f.doc(cx), d);
        assert!(!f.dirty(cx));
    }
    f.search(cx, "研究");
    f.keys(cx, "down enter cmd-shift-backspace");
    assert_eq!(f.search(cx, "研究"), [first]);
    f.keys(cx, "escape cmd-z");
    assert_eq!(f.search(cx, "研究"), [first, last]);
    f.keys(cx, "escape");
    f.input(cx, "更新");
    assert_eq!(f.search(cx, "更新"), [last]);
    f.keys(cx, "escape cmd-s");
    f.settle(cx);
    let expected = f.doc(cx);
    f.update(cx, |h, _, _| drop(h.disk.store.take()));
    f.attach(cx, &dir, false);
    assert_eq!(f.search(cx, "研究"), [first, last]);
    f.keys(cx, "escape");
    assert_eq!(f.doc(cx), expected);
    assert!(!f.dirty(cx));
}

#[gpui::test]
fn search_references(cx: &mut TestAppContext) {
    use libraline_core::graph::Target;
    let dir = tempfile::tempdir().unwrap();
    let f = Fixture::new(cx);
    f.attach(cx, &dir, true);
    f.title(cx, "Source");
    f.input(cx, "初稿");
    f.keys(cx, "cmd-s");
    f.settle(cx);
    let a = f.doc(cx);
    let source = Target::row(a.id, a.blocks[0].id);
    f.keys(cx, "cmd-shift-l cmd-n cmd-v");
    let b = f.doc(cx);
    let referring = Target::row(b.id, b.blocks[0].id);
    assert_eq!(
        f.search(cx, "初稿")
            .into_iter()
            .collect::<std::collections::BTreeSet<_>>(),
        [source, referring].into()
    );
    f.keys(cx, "escape");
    f.op(cx, Op::Alias);
    f.input(cx, "说明");
    f.keys(cx, "enter");
    assert_eq!(f.search(cx, "初稿"), [source]);
    f.keys(cx, "escape");
    assert_eq!(f.search(cx, "说明"), [referring]);
    f.keys(cx, "escape");
    f.op(cx, Op::Alias);
    f.keys(cx, "backspace enter");
    assert_eq!(f.chip(cx), "初稿");
    f.keys(cx, "cmd-l");
    f.input(cx, "修订");
    assert_eq!(f.search(cx, "修订").len(), 2);
    f.keys(cx, "escape cmd-shift-backspace");
    assert!(f.search(cx, "修订").is_empty());
    f.keys(cx, "escape");
    assert_eq!(f.search(cx, "Broken reference"), [referring]);
    f.keys(cx, "escape cmd-z");
    assert_eq!(f.search(cx, "修订").len(), 2);
    f.keys(cx, "escape");
    assert_eq!(f.search(cx, "soURCe"), [Target::page(a.id)]);
    f.keys(cx, "escape");
    f.title(cx, "Rename");
    assert!(f.search(cx, "Source").is_empty());
    f.keys(cx, "escape");
    f.op(cx, Op::Show(1));
    assert_eq!(f.search(cx, "Rename"), [Target::page(a.id)]);
    f.keys(cx, "enter");
    assert_eq!(f.doc(cx).id, a.id);
    f.keys(cx, "cmd-,");
    assert_eq!(f.doc(cx).id, b.id);
}

#[gpui::test]
fn search_preedit(cx: &mut TestAppContext) {
    let f = Fixture::new(cx);
    f.input(cx, "你好");
    let d = f.doc(cx);
    f.keys(cx, "cmd-f");
    f.update(cx, |h, w, cx| {
        h.field.as_ref().unwrap().view.update(cx, |v, cx| {
            v.replace_and_mark_text_in_range(None, "nihao", Some(5..5), w, cx)
        });
    });
    f.update(cx, |h, w, cx| {
        let field = h.field.as_ref().unwrap();
        assert!(field.search.as_ref().unwrap().composing);
        assert!(field.search.as_ref().unwrap().hits.is_empty());
        field
            .view
            .update(cx, |v, cx| v.replace_text_in_range(None, "你好", w, cx))
    });
    assert_eq!(
        f.update(cx, |h, _, _| h
            .field
            .as_ref()
            .unwrap()
            .search
            .as_ref()
            .unwrap()
            .hits
            .len()),
        1
    );
    f.keys(cx, "enter");
    assert_eq!(f.doc(cx), d);
}
use gpui_rich::gpui::view::{CaretBounds as SearchCaret, ViewportBounds as SearchViewport};
#[gpui::test]
fn search_thousand(cx: &mut TestAppContext) {
    let f = Fixture::new(cx);
    let lines = (1..=1000)
        .map(|i| format!("Block {i:04} 研发样本"))
        .collect::<Vec<_>>()
        .join("\n");
    cx.update(|cx| cx.write_to_clipboard(ClipboardItem::new_string(lines)));
    f.keys(cx, "cmd-v cmd-d cmd-j");
    let old = f.doc(cx);
    assert_eq!(old.blocks.len(), 1000);
    for i in [0, 499, 999, 500, 0] {
        let ids = f.search(cx, &format!("{:04} 研", i + 1));
        let expected = old.blocks[i].id;
        assert_eq!(ids.len(), 1);
        assert_eq!(ids[0].block, Some(expected));
        f.keys(cx, "enter");
        f.draw(cx);
        f.draw(cx);
        f.draw(cx);
        assert_eq!(f.focus_point(cx).block, expected);
        f.update(cx, |h, _, cx| {
            let v = h.active().view.read(cx);
            let caret = v.query(SearchCaret).unwrap();
            let viewport = v.query(SearchViewport).unwrap();
            // Window-space conversion rounds a boundary at 116 to 115.99999.
            assert!(
                caret.origin.y + px(0.001) >= viewport.origin.y
                    && caret.origin.y + caret.size.height
                        <= viewport.origin.y + viewport.size.height + px(0.1)
            );
        });
    }
    assert!(f.doc(cx) == old);
}

#[gpui::test]
fn exchange_pickers_and_dirty_guards(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let dest = tempfile::tempdir().unwrap();
    let restored = tempfile::tempdir().unwrap();
    let f = Fixture::new(cx);
    f.attach(cx, &dir, true);
    f.input(cx, "备份原文");
    f.keys(cx, "cmd-shift-s");
    assert!(!cx.did_prompt_for_paths());
    f.keys(cx, "cmd-s");
    f.settle(cx);
    let saved = f.doc(cx);
    f.keys(cx, "cmd-shift-m");
    cx.simulate_path_prompt_response(|_| None);
    cx.run_until_parked();
    assert!(!f.update(cx, |h, _, _| h.disk.choosing));
    for key in ["cmd-shift-m", "cmd-shift-s"] {
        f.keys(cx, key);
        cx.simulate_path_prompt_response(|opt| {
            assert!(opt.directories);
            Some(vec![dest.path().to_owned()])
        });
        cx.run_until_parked();
        assert!(
            f.update(cx, |h, _, _| h.status.contains("Exported")),
            "{}",
            f.update(cx, |h, _, _| h.status.clone())
        );
    }
    assert!(
        dest.path()
            .join(format!("LibraLine-{}/note.md", saved.id))
            .is_file()
    );
    f.keys(cx, "cmd-n");
    f.input(cx, "保留草稿");
    let draft = f.doc(cx);
    f.op(cx, Op::Show(0));
    f.keys(cx, "cmd-shift-s");
    assert!(!cx.did_prompt_for_paths());
    f.op(cx, Op::Show(1));
    for cancel in [true, false] {
        f.keys(cx, "cmd-shift-o");
        cx.simulate_path_prompt_response(|opt| {
            assert!(opt.files);
            Some(vec![dest.path().join("workspace.json")])
        });
        cx.run_until_parked();
        cx.simulate_path_prompt_response(|_| (!cancel).then(|| vec![restored.path().to_owned()]));
        cx.run_until_parked();
        assert_eq!(f.doc(cx), draft);
        assert!(f.dirty(cx));
        assert_eq!(
            restored.path().join(libraline_store::FILE).exists(),
            !cancel
        );
    }
    let copy = libraline_service::NoteService::open(restored.path()).unwrap();
    assert_eq!(copy.snapshot().unwrap().docs[&saved.id], saved);
}

#[cfg(target_os = "macos")]
#[gpui::test]
fn measurement_fixture_matches_ll01(cx: &mut TestAppContext) {
    let f = Fixture::new(cx);
    f.update(cx, |h, _, cx| {
        assert!(h.measurement.is_none());
        h.measure(std::time::Instant::now(), cx)
    });
    let d = f.doc(cx);
    assert_eq!(d.revision, 2);
    for i in [499, 999] {
        assert!(
            matches!(d.blocks[i].content.body.0.last(),Some(libraline_core::Span::Reference{block,document,..}) if *block==d.blocks[0].id && *document==d.id)
        );
    }
    let md = d
        .blocks
        .iter()
        .map(|b| format!("- {}\n", b.content.body.plain()))
        .collect::<String>();
    assert_eq!(
        md,
        include_str!("../../../tests/fixtures/work-note/long.md")
    );
    assert_eq!(
        f.focus_point(cx),
        Point::new(d.blocks[0].id, d.blocks[0].content.body.len())
    );
}
#[gpui::test]
fn acceptance_story_offline(cx: &mut TestAppContext) {
    use libraline_core::graph::Target;
    use std::time::Instant;
    let start = Instant::now();
    let dir = tempfile::tempdir().unwrap();
    let out = tempfile::tempdir().unwrap();
    let restored = tempfile::tempdir().unwrap();
    let f = Fixture::new(cx);
    f.attach(cx, &dir, true);
    f.title(cx, "接口调整");
    f.update(cx,|h,_,cx|{
        h.html=Some(r#"<h2>展示约束</h2><p><b>仅返回</b> <mark>脱敏摘要</mark></p><p>调用 <a href="https://example.invalid/api">接口说明</a> 时使用 <code>summary</code>。</p><p>核查 API</p><p>只显示摘要</p><p>客户端</p><p>只显示摘要</p><p>遵循当前展示约束</p><p>资料</p>"#.into());
        cx.write_to_clipboard(ClipboardItem::new_string("plain".into()));
    });
    f.keys(cx, "cmd-v");
    let a = f.doc(cx);
    assert_eq!(a.blocks.len(), 9);
    let point = |i: usize| Selection::caret(Point::new(a.blocks[i].id, 0));
    for (i, key) in [
        (1, "tab"),
        (2, "tab"),
        (3, "cmd-enter"),
        (4, "tab"),
        (6, "tab"),
    ] {
        f.select(cx, point(i));
        f.keys(cx, key)
    }
    for (i, op) in [
        (4, Op::Proposal),
        (6, Op::Proposal),
        (7, Op::Decision),
        (8, Op::Source),
    ] {
        f.select(cx, point(i));
        f.op(cx, op);
    }
    f.input(cx, "ADR | 17 | §2");
    f.keys(cx, "enter cmd-s");
    f.settle(cx);
    assert!(!f.dirty(cx));
    let q = Target::row(a.id, a.blocks[6].id);
    let p = Target::row(a.id, a.blocks[4].id);
    f.keys(cx, "cmd-n");
    f.title(cx, "客户端改动");
    f.input(cx, "((只显示摘要");
    f.choose(cx, q);
    f.op(cx, Op::Alias);
    f.input(cx, "批准方案");
    f.keys(cx, "enter end enter");
    f.input(cx, "检查空值");
    f.keys(cx, "cmd-enter cmd-enter cmd-s");
    f.settle(cx);
    let b = f.doc(cx);
    assert_eq!(b.blocks[1].content.kind, Kind::Task { done: true });
    assert!(!f.dirty(cx));
    let setup = start.elapsed();
    let steps = Instant::now();
    f.select(cx, Selection::caret(Point::new(b.blocks[0].id, 0)));
    f.keys(cx, "cmd-l");
    assert_eq!(Some(f.focus_point(cx).block), q.block);
    f.title(cx, "接口调整 v2");
    f.keys(cx, "shift-tab cmd-shift-up tab");
    assert_eq!(
        f.doc(cx).parent(q.block.unwrap()).unwrap(),
        Some(a.blocks[3].id)
    );
    for (key, live) in [
        ("cmd-shift-backspace", false),
        ("cmd-z", true),
        ("cmd-shift-z", false),
        ("cmd-z", true),
    ] {
        f.keys(cx, key);
        f.op(cx, Op::Show(1));
        f.keys(cx, "cmd-l");
        if live {
            assert_eq!(Some(f.focus_point(cx).block), q.block)
        } else {
            assert_eq!(f.doc(cx).id, b.id);
            assert!(f.chip(cx).contains("Broken reference"));
            f.op(cx, Op::Show(0))
        }
    }
    f.keys(cx, "cmd-s");
    f.settle(cx);
    assert!(!f.dirty(cx));
    f.update(cx, |h, _, _| drop(h.disk.store.take()));
    f.attach(cx, &dir, false);
    let s = f.update(cx, |h, _, _| h.disk.store.clone().unwrap());
    let md = std::fs::read_to_string(s.export_markdown(b.id, out.path()).unwrap()).unwrap();
    assert!(
        md.contains("批准方案") && md.contains("[x] 检查空值") && !md.contains("只显示摘要"),
        "{md}"
    );
    let source = std::fs::read_to_string(s.export_markdown(a.id, out.path()).unwrap()).unwrap();
    for marker in [
        "## 展示约束",
        "**仅返回**",
        "高亮",
        "接口说明",
        "summary",
        "提案",
        "决定",
        "资料 · ADR",
        "§2",
    ] {
        assert!(source.contains(marker), "{source}");
    }
    let archive = s.backup(out.path()).unwrap();
    libraline_service::NoteService::restore_backup(&archive, restored.path()).unwrap();
    let snapshot = s.snapshot().unwrap();
    f.attach(cx, &restored, false);
    assert_eq!(
        snapshot,
        f.update(cx, |h, _, _| h
            .disk
            .store
            .as_ref()
            .unwrap()
            .snapshot()
            .unwrap())
    );
    assert_eq!(f.search(cx, "只显示摘要"), [p, q]);
    f.keys(cx, "down enter");
    assert_eq!(Some(f.focus_point(cx).block), q.block);
    f.op(cx, Op::Backlinks(false));
    f.choose(cx, Target::row(b.id, b.blocks[0].id));
    assert_eq!(f.doc(cx), b);
    f.keys(cx, "cmd-l");
    assert_eq!(Some(f.focus_point(cx).block), q.block);
    eprintln!("offline setup={setup:?} steps={:?}", steps.elapsed());
}

#[cfg(debug_assertions)]
#[gpui::test]
fn click_second_search_page(cx: &mut TestAppContext) {
    let f = Fixture::new(cx);
    let lines = (0..12)
        .map(|n| format!("项目{n}"))
        .collect::<Vec<_>>()
        .join("\n");
    cx.update(|cx| cx.write_to_clipboard(ClipboardItem::new_string(lines)));
    f.keys(cx, "cmd-v");
    let d = f.doc(cx);
    let hits = f.search(cx, "项目");
    assert_eq!(hits.len(), 12);
    let mut visual = gpui::VisualTestContext::from_window(f.window, cx);
    let mut click = |s: &'static str, cx: &mut TestAppContext| {
        let bounds = visual
            .debug_bounds(s)
            .unwrap_or_else(|| panic!("没有绘制 {s}"));
        visual.simulate_click(bounds.center(), gpui::Modifiers::default());
        f.draw(cx);
    };
    click("Next", cx);
    assert_eq!(
        f.update(cx, |h, _, _| h
            .field
            .as_ref()
            .unwrap()
            .search
            .as_ref()
            .unwrap()
            .index),
        8
    );
    click("search-hit-10", cx);
    assert_eq!(f.focus_point(cx).block, d.blocks[9].id);
    assert_eq!(f.doc(cx), d);
}

#[gpui::test]
fn rapid_typing_and_held_arrows(cx: &mut TestAppContext) {
    let f = Fixture::new(cx);
    f.keys(cx, "cmd-d");
    let start = f.doc(cx);
    let text = "abcdefghij".repeat(10);
    cx.simulate_input(f.window, &text);
    f.draw(cx);
    let d = f.doc(cx);
    assert_eq!(d.blocks[0].content.body.plain(), text);
    assert_eq!(d.revision, start.revision + 100);
    let mut visual = gpui::VisualTestContext::from_window(f.window, cx);
    for (key, count, expected) in [("left", 60, 40), ("right", 40, 80)] {
        for i in 0..count {
            visual.simulate_event(gpui::KeyDownEvent {
                keystroke: gpui::Keystroke::parse(key).unwrap(),
                is_held: i > 0,
                prefer_character_input: false,
            });
        }
        f.draw(cx);
        assert_eq!(f.focus_point(cx).gap, expected);
    }
    f.keys(cx, "cmd-j");
    assert_eq!(f.doc(cx), d);
    assert_eq!(f.state(cx).1, [text]);
}

#[gpui::test]
fn slash_commands(cx: &mut TestAppContext) {
    let f = Fixture::new(cx);
    f.input(cx, "中文");
    f.keys(cx, "cmd-d");
    let block = f.doc(cx).blocks[0].id;
    f.select(cx, Selection::caret(Point::new(block, 0)));
    let before = f.doc(cx);
    f.keys(cx, "/");
    assert!(f.update(cx, |h, _, _| {
        h.field.as_ref().is_some_and(|f| f.palette.is_some())
    }));
    f.input(cx, "h2");
    assert_eq!(f.doc(cx), before);
    f.keys(cx, "enter");
    let after = f.doc(cx);
    assert_eq!(after.revision, before.revision + 1);
    assert_eq!(after.blocks[0].content.style, libraline_core::Style::H2);
    f.keys(cx, "cmd-j cmd-z");
    assert_eq!(f.doc(cx).blocks, before.blocks);
    f.keys(cx, "home /");
    f.input(cx, "Proposal");
    f.keys(cx, "enter");
    assert_eq!(f.doc(cx).blocks[0].content.kind, Kind::Proposal);
    let old = f.doc(cx);
    f.keys(cx, "home / down escape");
    assert_eq!(old, f.doc(cx));
    f.keys(cx, "home / /");
    assert_eq!(f.state(cx).1, ["/中文"]);
    f.keys(cx, "end /");
    assert_eq!(f.state(cx).1, ["/中文/"]);
}

impl Fixture {
    fn assert_caret_visible(&self, cx: &mut TestAppContext) {
        self.update(cx, |h, _, cx| {
            let v = h.active().view.read(cx);
            let c = v.query(SearchCaret).unwrap();
            let port = v.query(SearchViewport).unwrap();
            assert!(
                c.origin.y >= port.origin.y && c.bottom() <= port.bottom() + px(0.1),
                "caret {c:?} viewport {port:?}"
            );
        });
    }
}

#[gpui::test]
fn slash_native_input(cx: &mut TestAppContext) {
    let f = Fixture::new(cx);
    let old = f.doc(cx);
    let native = |cx: &mut TestAppContext| {
        cx.update_window(f.window, |_, _, cx| {
            let h = f.host.read(cx);
            let v = h
                .field
                .as_ref()
                .map_or(&h.active().view, |f| &f.view)
                .clone();
            v.update(cx, |v, cx| {
                v.dispatch_command(RichCommand::InsertText("/".into()), cx);
            });
        })
        .unwrap();
        f.draw(cx)
    };
    native(cx);
    assert_eq!(old, f.doc(cx));
    assert!(f.update(cx, |h, _, _| {
        h.field.as_ref().is_some_and(|f| f.palette.is_some())
    }));
    native(cx);
    assert_eq!(f.state(cx).1, ["/"]);
    f.keys(cx, "cmd-z cmd-shift-e");
    native(cx);
    assert_eq!(f.state(cx).1, ["/"]);
}

#[gpui::test]
fn editing_slash_query_preserves_selection(cx: &mut TestAppContext) {
    let f = Fixture::new(cx);
    f.input(cx, "保留");
    f.keys(cx, "cmd-d");
    let before = f.doc(cx);
    let id = before.blocks[0].id;
    f.select(
        cx,
        Selection {
            anchor: Point::new(id, 0),
            focus: Point::new(id, 2),
        },
    );
    f.keys(cx, "cmd-/");
    f.input(cx, "a/");
    f.keys(cx, "left backspace");
    assert_eq!(before, f.doc(cx));
    f.update(cx, |h, _, _| {
        assert_eq!(
            h.field.as_ref().unwrap().palette.as_ref().unwrap().query,
            "/"
        );
    });
    f.keys(cx, "escape");
    assert_eq!(before, f.doc(cx));
}

#[gpui::test]
fn slash_paging_and_literal_contexts(cx: &mut TestAppContext) {
    let f = Fixture::new(cx);
    f.keys(cx, "/");
    let index = |cx: &mut TestAppContext| {
        f.update(cx, |h, _, _| {
            let m = h.field.as_ref().unwrap().palette.as_ref().unwrap();
            (m.index, m.entries().len())
        })
    };
    let (first, n) = index(cx);
    assert_eq!(first, 0);
    for i in (7..n).step_by(7) {
        f.op(cx, Op::CommandPage(true));
        assert_eq!(index(cx).0, i);
    }
    f.op(cx, Op::CommandPage(true));
    assert_eq!(index(cx).0, 0);
    f.op(cx, Op::CommandPage(false));
    assert_eq!(index(cx).0, (n - 1) / 7 * 7);
    f.input(cx, "／");
    assert_eq!(f.state(cx).1, ["／"]);
    f.keys(cx, "cmd-z cmd-e");
    f.input(cx, "cat etc");
    f.keys(cx, "home right right right right");
    assert!(!f.update(cx, |h, _, _| h.can_slash()));
    f.keys(cx, "/");
    assert_eq!(f.state(cx).1, ["cat /etc"]);
}

#[gpui::test]
fn pasting_slash_into_palette_never_overwrites_text(cx: &mut TestAppContext) {
    let f = Fixture::new(cx);
    f.input(cx, "原文");
    let before = f.doc(cx);
    for key in ["cmd-/", "/"] {
        for slash in ["/", "／"] {
            f.keys(cx, "cmd-a");
            f.keys(cx, key);
            cx.update(|cx| cx.write_to_clipboard(ClipboardItem::new_string(slash.into())));
            f.keys(cx, "cmd-v");
            assert_eq!(before, f.doc(cx));
            f.update(cx, |h, _, _| {
                assert_eq!(
                    h.field.as_ref().unwrap().palette.as_ref().unwrap().query,
                    slash
                )
            });
            f.keys(cx, "escape");
        }
    }
}

#[cfg(unix)]
#[gpui::test]
fn disk_reconnect_after_full_disk(cx: &mut TestAppContext) {
    use libraline_service::NoteService as Store;
    use std::sync::{
        Arc,
        atomic::{AtomicI32, Ordering},
    };
    let dir = tempfile::tempdir().unwrap();
    drop(Store::create(dir.path()).unwrap());
    let fault = Arc::new(AtomicI32::new(0));
    let store = Store::open_with_fault(dir.path(), fault.clone()).unwrap();
    let f = Fixture::new(cx);
    f.update(cx, |h, w, cx| {
        h.attach(dir.path().to_owned(), store, w, cx).unwrap()
    });
    f.input(cx, "原文");
    f.keys(cx, "cmd-s");
    f.settle(cx);
    f.keys(cx, "cmd-d end");
    f.input(cx, "新增");
    fault.store(28, Ordering::SeqCst);
    f.keys(cx, "cmd-s");
    f.settle(cx);
    assert!(f.dirty(cx));
    assert!(f.update(cx, |h, _, _| h.disk.store.as_ref().unwrap().stopped()));
    f.keys(cx, "cmd-j end");
    f.input(cx, "继续");
    assert!(
        gpui::VisualTestContext::from_window(f.window, cx)
            .debug_bounds("Save failed · Retry")
            .is_some()
    );
    let expected = f.doc(cx);
    assert_eq!(f.state(cx).1, ["原文新增继续"]);
    fault.store(0, Ordering::SeqCst);
    f.keys(cx, "cmd-s");
    f.settle(cx);
    assert!(!f.dirty(cx));
    assert_eq!(f.doc(cx), expected);
    f.input(cx, "再编辑");
    let mut vt = gpui::VisualTestContext::from_window(f.window, cx);
    assert!(vt.debug_bounds("Unsaved").is_none());
    assert!(vt.debug_bounds("Save failed · Retry").is_none());
    f.keys(cx, "cmd-z");
    f.update(cx, |h, _, _| drop(h.disk.store.take()));
    f.attach(cx, &dir, false);
    assert_eq!(f.doc(cx), expected);
}

#[gpui::test]
fn export_hidden_links_e2e(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let f = Fixture::new(cx);
    f.attach(cx, &dir, true);
    f.input(cx, "x``y");
    f.keys(cx, "cmd-left cmd-k");
    f.input(
        cx,
        "[说明](https://example.invalid/api) | https://example.invalid/hidden",
    );
    f.keys(cx, "enter");
    for code in [true, false] {
        f.keys(cx, "cmd-a cmd-e cmd-s");
        f.settle(cx);
        assert!(!f.dirty(cx));
        let saved = f.doc(cx);
        let dest = tempfile::tempdir().unwrap();
        f.keys(cx, "cmd-shift-m");
        cx.simulate_path_prompt_response(|_| Some(vec![dest.path().to_owned()]));
        cx.run_until_parked();
        let md =
            std::fs::read_to_string(dest.path().join(format!("LibraLine-{}/note.md", saved.id)))
                .unwrap();

        if code {
            assert!(md.contains("``` [说明](https://example.invalid/api)x``y ```"));
            assert!(!md.contains("hidden"));
        } else {
            assert!(md.contains("https://example.invalid/hidden"));
        }
    }
}

#[gpui::test]
fn upgrade_keeps_the_open_draft(cx: &mut TestAppContext) {
    let source = tempfile::tempdir().unwrap();
    drop(libraline_store::Store::create(source.path()).unwrap());
    let target = tempfile::tempdir().unwrap();
    let f = Fixture::new(cx);
    f.input(cx, "Unsaved");
    let draft = f.doc(cx);
    for cancel in [true, false] {
        f.op(cx, Op::Upgrade);
        cx.simulate_path_prompt_response(|opt| {
            assert!(opt.directories && !opt.files);
            Some(vec![source.path().to_owned()])
        });
        cx.run_until_parked();
        cx.simulate_path_prompt_response(|_| (!cancel).then(|| vec![target.path().to_owned()]));
        cx.run_until_parked();
        assert_eq!(f.doc(cx), draft);
        assert!(f.dirty(cx));
        assert_eq!(target.path().join(libraline_store::FILE).exists(), !cancel);
    }
}

#[gpui::test]
fn delegate_conversion_preview_copy_and_lock(cx: &mut TestAppContext) {
    use delegation::Choice::*;
    let dir = tempfile::tempdir().unwrap();
    let f = Fixture::new(cx);
    f.attach(cx, &dir, true);
    f.input(cx, "交付检查");
    let before = f.doc(cx);
    for choice in [Start, Cancel] {
        f.op(cx, Op::Delegate(choice))
    }
    assert_eq!(before, f.doc(cx));
    for choice in [Start, Convert, Start] {
        f.op(cx, Op::Delegate(choice))
    }
    assert!(f.update(cx, |h, _, _| h.delegation.is_none()));
    let task = f.doc(cx).blocks[0].clone();
    assert_eq!(task.id, before.blocks[0].id);
    assert_eq!(task.content.body, before.blocks[0].content.body);
    assert_eq!(task.content.kind, Kind::Task { done: false });
    f.keys(cx, "cmd-s");
    f.settle(cx);
    for choice in [Start, Write, Duration(600), Approve] {
        f.op(cx, Op::Delegate(choice))
    }
    let service = f.update(cx, |h, _, _| h.disk.store.clone().unwrap());
    let h = service.history(None).unwrap();
    let g = h.access.grants.values().next().unwrap();
    assert!(g.write);
    assert_eq!(g.expires - g.issued, 600);
    assert_eq!(g.clips[0].text, "交付检查");
    f.keys(cx, "cmd-shift-c cmd-v cmd-s");
    f.settle(cx);
    let d = f.doc(cx);
    assert_eq!(d.blocks.len(), 2);
    assert_ne!(d.blocks[0].id, d.blocks[1].id);
    let after = service.history(None).unwrap();
    assert_eq!(after.access.grants, h.access.grants);
    f.op(cx, Op::Delegate(Lock));
    f.op(cx, Op::Delegate(End(g.id)));
    assert!(service.history(None).unwrap().access.ended.contains(&g.id));
}

#[gpui::test]
fn private_endpoint_cancel_and_offline_edit(cx: &mut TestAppContext) {
    use delegation::Choice::*;
    let dir = tempfile::tempdir().unwrap();
    let f = Fixture::new(cx);
    f.attach(cx, &dir, true);
    f.input(cx, "Task");
    f.op(cx, Op::Task);
    f.keys(cx, "cmd-s");
    f.settle(cx);
    let before = f.doc(cx);
    f.op(cx, Op::Delegate(Connect));
    let endpoint = f.update(cx, |h, _, _| match &h.delegation {
        Some(delegation::Panel::Pending(pair, ..)) => pair.path().to_owned(),
        _ => panic!("missing private endpoint"),
    });
    assert!(endpoint.join("desk").exists());
    f.op(cx, Op::Delegate(Cancel));
    assert!(!endpoint.exists());
    assert_eq!(f.doc(cx), before);
    f.input(cx, "离线");
    f.keys(cx, "cmd-s");
    f.settle(cx);
    assert!(!f.dirty(cx));
}

#[gpui::test]
fn close_or_quit_removes_waiting_endpoints(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let f = Fixture::new(cx);
    f.attach(cx, &dir, true);
    f.input(cx, "待配对");
    f.op(cx, Op::Task);
    f.keys(cx, "cmd-s");
    f.settle(cx);
    for keyboard in [false, true] {
        f.op(cx, Op::Delegate(delegation::Choice::Connect));
        let path = f.update(cx, |h, _, _| match &h.delegation {
            Some(delegation::Panel::Pending(pair, ..)) => pair.path().to_owned(),
            _ => panic!(),
        });
        assert!(path.join("desk").exists());
        if keyboard {
            f.keys(cx, "cmd-q");
        } else {
            assert!(f.update(cx, |h, w, cx| h.request_exit(w, cx)));
        }
        assert!(!path.exists());
    }
}

#[gpui::test]
fn task_review_respects_split_drafts_and_ime(cx: &mut TestAppContext) {
    use libraline_core::{
        collaboration::{Propose, Submission},
        review::Action,
    };
    let dir = tempfile::tempdir().unwrap();
    let f = Fixture::new(cx);
    f.attach(cx, &dir, true);
    f.input(cx, "Task");
    f.keys(cx, "cmd-enter cmd-s");
    f.settle(cx);
    f.keys(cx, "cmd-d cmd-j");
    let d = f.doc(cx);
    let task = d.blocks[0].id;
    let owner = f.update(cx, |h, _, _| h.disk.store.clone().unwrap());
    let p = owner.register_peer().unwrap();
    let mut preview = owner.preview(&p, d.id, task).unwrap();
    preview.toggle_write();
    let vector = preview.grant().vector();
    let grant = owner.approve(preview).unwrap();
    let submit = |suffix: &str| {
        owner
            .contribute(
                &p,
                Submission::Propose(Propose {
                    evidence_handle: None,
                    block_id: task,
                    expected_rev: vector[0].1,
                    suggestion: "决定文字".into(),
                    next_step: "再检查".into(),
                    read_set: vector.clone(),
                    dependency_vector: vector.clone(),
                    op_id: format!("{grant}.{suffix}"),
                }),
            )
            .unwrap()
    };
    let state = |h: &mut Desktop, _: &mut Window, _: &mut Context<Desktop>| {
        let s = h.workspace.session(h.active().id).unwrap();
        (
            h.side,
            s.history(),
            h.tabs[h.tab]
                .iter()
                .map(|p| (s.view(p.id).unwrap().selection, p.y))
                .collect::<Vec<_>>(),
        )
    };
    let before = f.update(cx, state);
    f.op(cx, Op::Collaborate);
    let id = submit("one");
    cx.run_until_parked();
    f.update(cx, |h, _, _| {
        assert_eq!(h.board.cards(d.id, task).len(), 1);
        assert_eq!(h.board.task, Some((d.id, task)));
    });
    assert_eq!(before, f.update(cx, state));
    // GPUI builds the selector map only with debug assertions.
    #[cfg(debug_assertions)]
    {
        f.draw(cx);
        let mut visual = gpui::VisualTestContext::from_window(f.window, cx);
        let bounds = visual.debug_bounds("Accept").expect("task overlay");
        visual.simulate_click(bounds.center(), gpui::Modifiers::default());
        f.draw(cx);
    }
    #[cfg(not(debug_assertions))]
    f.op(cx, Op::Review(id, 0, Action::Accept));
    f.keys(cx, "enter");
    assert_eq!(f.doc(cx), d);
    assert_eq!(owner.history(None).unwrap().access.reviews[&id].len(), 1);
    assert_eq!(before, f.update(cx, state));
    f.op(cx, Op::Review(id, 0, Action::Accept));
    assert!(f.update(cx, |h, _, _| h.field.is_none()));
    f.update(cx, |h, w, cx| {
        h.active().view.update(cx, |v, cx| {
            v.replace_and_mark_text_in_range(None, "nihao", Some(5..5), w, cx)
        })
    });
    let second = submit("two");
    cx.run_until_parked();
    f.update(cx, |h, w, cx| {
        assert!(h.active().marked);
        assert!(h.start_review(second, 0, Action::Accept, cx).is_err());
        assert_eq!(h.board.cards(d.id, task).len(), 1);
        h.active().view.update(cx, |v, cx| {
            assert!(v.marked_text_range(w, cx).is_some());
            v.replace_text_in_range(None, "你好", w, cx);
        });
    });
    cx.run_until_parked();
    f.update(cx, |h, _, cx| {
        assert_eq!(h.board.cards(d.id, task).len(), 2);
        assert_eq!(
            h.start_review(second, 0, Action::Accept, cx),
            Err(Error::Dirty)
        );
    });
    assert_eq!(owner.history(None).unwrap().access.reviews.len(), 1);

    f.keys(cx, "cmd-s");
    f.settle(cx);
    let third = submit("three");
    cx.run_until_parked();
    // Edits make the proposal stale. Test the same focus boundary on a rejection.
    f.op(cx, Op::Review(third, 0, Action::Reject));
    f.input(cx, "调整范围");
    f.update(cx, |h, w, cx| {
        assert!(h.field.as_ref().unwrap().review.is_some());
        w.focus(
            &h.tabs[h.tab][1 - h.side].view.read(cx).focus_handle(cx),
            cx,
        );
    });
    f.draw(cx);
    f.keys(cx, "enter");
    assert!(f.update(cx, |h, _, _| h.field.is_none()));
    assert_eq!(owner.history(None).unwrap().access.reviews.len(), 1);
}

#[gpui::test]
fn task_completion_reloads_both_panes_and_stops_undo(cx: &mut TestAppContext) {
    use libraline_core::{
        collaboration::{Append, Report, Submission},
        review::Action,
    };
    let dir = tempfile::tempdir().unwrap();
    let f = Fixture::new(cx);
    f.attach(cx, &dir, true);
    f.input(cx, "任务一");
    f.keys(cx, "cmd-enter cmd-s");
    f.settle(cx);
    f.keys(cx, "cmd-d cmd-j");
    let d = f.doc(cx);
    let task = d.blocks[0].id;
    let owner = f.update(cx, |h, _, _| h.disk.store.clone().unwrap());
    let peer = owner.register_peer().unwrap();
    let mut preview = owner.preview(&peer, d.id, task).unwrap();
    preview.toggle_write();
    let g = preview.grant().clone();
    owner.approve(preview).unwrap();
    let question = owner
        .contribute(
            &peer,
            Submission::Append(Append {
                parent_block_id: task,
                expected_rev: 1,
                kind: Report::Question,
                text: "哪天？".into(),
                op_id: format!("{}.question", g.id),
                dependency_vector: g.vector(),
            }),
        )
        .unwrap();
    f.draw(cx);
    f.op(cx, Op::Collaborate);
    f.op(cx, Op::Review(question, 0, Action::Reply));
    f.input(cx, "今天");
    f.keys(cx, "enter");
    assert_eq!(owner.history(None).unwrap().access.replies.len(), 1);
    f.op(cx, Op::Toggle);
    f.input(cx, "Complete");
    f.keys(cx, "enter");
    assert_eq!(f.doc(cx), d);
    f.op(cx, Op::Review(question, 1, Action::Resolve));
    f.input(cx, "已处理");
    f.keys(cx, "enter");
    owner.revoke(g.id).unwrap();
    cx.run_until_parked();
    let views = |h: &mut Desktop, _: &mut Window, _: &mut Context<Desktop>| {
        let s = h.workspace.session(h.active().id).unwrap();
        h.tabs[h.tab]
            .iter()
            .map(|p| (s.view(p.id).unwrap().selection, p.y))
            .collect::<Vec<_>>()
    };
    let before = f.update(cx, views);
    for (key, done) in [(Op::Task, true), (Op::Toggle, false)] {
        f.op(cx, key);
        f.input(cx, "核对");
        f.keys(cx, "enter");
        f.state(cx);
        let after = f.doc(cx);
        assert_eq!(after.block(task).unwrap().content.kind, Kind::Task { done });
        assert_eq!(after, owner.history(None).unwrap().snapshot.docs[&d.id]);
        assert_eq!(before, f.update(cx, views));
        f.keys(cx, "cmd-z");
        assert_eq!(after, f.doc(cx));
    }
}

#[gpui::test]
fn summary_requires_preview_of_exact_bytes(cx: &mut TestAppContext) {
    use libraline_core::{
        collaboration::{Propose, Submission},
        review::Action,
    };
    let dir = tempfile::tempdir().unwrap();
    let f = Fixture::new(cx);
    f.attach(cx, &dir, true);
    f.input(cx, "接收任务");
    f.keys(cx, "cmd-enter enter");
    f.input(cx, "来源任务");
    f.op(cx, Op::Task);
    if !matches!(f.doc(cx).blocks[1].content.kind, Kind::Task { done: false }) {
        f.op(cx, Op::Task);
        f.op(cx, Op::Task);
    }
    f.keys(cx, "cmd-s");
    f.settle(cx);
    let d = f.doc(cx);
    let (a, b) = (d.blocks[1].id, d.blocks[0].id);
    let owner = f.update(cx, |h, _, _| h.disk.store.clone().unwrap());
    let p = owner.register_peer().unwrap();
    let mut preview = owner.preview(&p, d.id, a).unwrap();
    preview.toggle_write();
    let g = preview.grant().clone();
    owner.approve(preview).unwrap();
    let id = owner
        .contribute(
            &p,
            Submission::Propose(Propose {
                evidence_handle: None,
                block_id: a,
                expected_rev: 1,
                suggestion: "内部信息".into(),
                next_step: "检查".into(),
                op_id: format!("{}.draft", g.id),
                read_set: g.vector(),
                dependency_vector: g.vector(),
            }),
        )
        .unwrap();
    f.op(cx, Op::Collaborate);
    f.op(cx, Op::Review(id, 0, Action::Accept));
    f.keys(cx, "enter");
    f.op(cx, Op::Share(id, 1, b, 1));
    f.input(cx, "绿色");
    f.keys(cx, "enter");
    f.input(cx, "方案");
    f.keys(cx, "enter");
    assert!(owner.history(None).unwrap().access.shares.is_empty());
    f.keys(cx, "enter");
    let h = owner.history(None).unwrap();
    let share = h.access.shares.values().next().unwrap();
    assert_eq!(share.summary, "绿色方案");
    f.op(cx, Op::Unshare(share.id));
    assert!(
        owner
            .history(None)
            .unwrap()
            .access
            .withdrawn
            .contains(&share.id)
    );
}

#[gpui::test]
fn memory_is_a_saved_projection_not_an_edit(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let f = Fixture::new(cx);
    f.attach(cx, &dir, true);
    f.input(cx, "核对报价。后一句");
    f.keys(cx, "cmd-enter cmd-s");
    f.settle(cx);
    let d = f.doc(cx);
    f.keys(cx, "cmd-/");
    f.input(cx, "Memory");
    f.keys(cx, "enter");
    let rows = |h: &mut Desktop, _: &mut Window, _: &mut Context<Desktop>| {
        assert_eq!(h.board.memory, Some(d.id));
        let h = h.board.current.as_ref().unwrap();
        h.access
            .candidates(d.id, &h.versions[&d.id])
            .into_iter()
            .cloned()
            .collect::<Vec<_>>()
    };
    let old = f.update(cx, rows);
    assert_eq!(old[0].text, "核对报价");
    f.keys(cx, "home");
    f.input(cx, "新增");
    assert_eq!(old, f.update(cx, rows));
    f.keys(cx, "cmd-s");
    f.settle(cx);
    let new = f.update(cx, rows);
    assert_ne!(old[0].identity.revision, new[0].identity.revision);
    let saved = f.doc(cx);
    f.op(cx, Op::Suppress(old[0].identity));
    assert_eq!(new, f.update(cx, rows));
    f.op(cx, Op::Suppress(new[0].identity));
    assert!(f.update(cx, rows).is_empty());
    assert_eq!(saved, f.doc(cx));
}

#[gpui::test]
fn manual_handoff_exports_frozen_preview_only(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let out = tempfile::tempdir().unwrap();
    let f = Fixture::new(cx);
    f.attach(cx, &dir, true);
    f.input(cx, "接手任务");
    f.keys(cx, "cmd-enter cmd-s");
    f.settle(cx);
    f.keys(cx, "cmd-/");
    f.input(cx, "Handoff");
    f.keys(cx, "enter");
    let draft = f.update(cx, |h, _, _| match &h.delegation {
        Some(delegation::Panel::Handoff(draft, None, false)) => draft.markdown(),
        _ => panic!("{}", h.status),
    });
    f.op(cx, Op::Delegate(delegation::Choice::ExportHandoff));
    cx.simulate_path_prompt_response(|_| Some(vec![out.path().to_owned()]));
    f.settle(cx);
    let path = out
        .path()
        .read_dir()
        .unwrap()
        .next()
        .unwrap()
        .unwrap()
        .path();
    assert_eq!(std::fs::read_to_string(path).unwrap(), draft);
    f.input(cx, "Unsaved");
    f.op(cx, Op::Delegate(delegation::Choice::Handoff));
    assert!(!cx.did_prompt_for_paths());
}

#[gpui::test]
fn calendar_launch_jump_and_switch(cx: &mut TestAppContext) {
    use chrono::{FixedOffset, Utc};
    let f = Fixture::new(cx);
    f.update(cx, |h, w, cx| h.start_calendar(w, cx));
    f.update(cx, |h, w, _| {
        assert!(h.calendar.visible && h.calendar.focus.is_focused(w));
        assert!(h.agenda().iter().all(Vec::is_empty));
    });
    let dir = tempfile::tempdir().unwrap();
    let other = tempfile::tempdir().unwrap();
    f.attach(cx, &dir, true);
    f.keys(cx, "cmd-n");
    f.input(cx, "写报告");
    f.keys(cx, "cmd-enter cmd-s");
    f.settle(cx);
    let d = f.doc(cx);
    let task = d.blocks[0].id;
    f.op(cx, Op::Schedule);
    f.input(cx, "2027-02-29");
    f.keys(cx, "enter");
    assert!(f.update(cx, |h, _, _| h.field.is_some()));
    f.keys(cx, "escape");
    f.op(cx, Op::Schedule);
    f.input(cx, "2028-02-29");
    f.keys(cx, "enter");
    f.op(cx, Op::Schedule);
    f.input(cx, "2028-03-01");
    f.keys(cx, "enter cmd-d");
    f.input(cx, "草稿");
    let before = f.doc(cx);
    let peer = f.update(cx, |h, _, _| {
        let id = h.tabs[0][0].id;
        h.workspace.session(id).unwrap().view(id).unwrap().clone()
    });
    f.keys(cx, "cmd-/");
    f.input(cx, "today");
    f.keys(cx, "enter");
    let visit = f.update(cx, |h, w, _| {
        assert!(h.calendar.visible && h.calendar.focus.is_focused(w));
        let midnight = "2028-03-01T00:00:00Z".parse().unwrap();
        h.calendar.refresh(midnight, &Utc);
        assert_eq!(h.agenda().each_ref().map(Vec::len), [1, 0, 0]);
        assert!(
            h.calendar
                .refresh(midnight, &FixedOffset::west_opt(3600).unwrap())
        );
        assert_eq!(h.agenda().each_ref().map(Vec::len), [0, 1, 0]);
        assert!(
            h.calendar
                .refresh("2028-03-05T01:00:00Z".parse().unwrap(), &Utc)
        );
        h.agenda()[1][0].op
    });
    f.keys(cx, "cmd-o");
    assert!(f.update(cx, |h, _, _| h.disk.confirm.is_some()));
    f.keys(cx, "escape");
    f.op(cx, visit);
    assert_eq!(before, f.doc(cx));
    f.update(cx, |h, w, cx| {
        assert_eq!(h.side, 1);
        let s = h.workspace.session(h.active().id).unwrap();
        assert_eq!(
            s.view(h.active().id).unwrap().selection.unwrap().focus,
            Point::new(task, 0)
        );
        assert_eq!(s.view(h.tabs[0][0].id).unwrap(), &peer);
        h.calendar.refresh(Utc::now(), &Utc);
        assert!(h.active().view.read(cx).focus_handle(cx).is_focused(w));
    });
    f.op(cx, Op::Delete);
    f.op(cx, Op::Daily);
    assert!(f.update(cx, |h, _, _| h.agenda().iter().all(Vec::is_empty)));
    f.attach(cx, &other, true);
    f.op(cx, visit);
    assert!(f.update(cx, |h, _, _| h.calendar.visible
        && h.agenda().iter().all(Vec::is_empty)));
}

#[gpui::test]
fn calendar_observes_body_commits_without_an_open_board(cx: &mut TestAppContext) {
    use libraline_core::collaboration::{Propose, Submission};
    let f = Fixture::new(cx);
    let dir = tempfile::tempdir().unwrap();
    f.attach(cx, &dir, true);
    f.input(cx, "今日任务");
    f.keys(cx, "cmd-enter cmd-s");
    f.settle(cx);
    f.op(cx, Op::Schedule);
    f.keys(cx, "enter");
    f.op(cx, Op::Paragraph);
    f.keys(cx, "cmd-s");
    f.settle(cx);
    f.keys(cx, "cmd-z");
    f.op(cx, Op::Daily);
    let groups = |h: &mut Desktop, _: &mut Window, _: &mut Context<Desktop>| {
        h.agenda().each_ref().map(Vec::len)
    };
    assert_eq!(f.update(cx, groups), [0, 1, 0]);
    f.keys(cx, "escape cmd-s");
    f.settle(cx);
    let d = f.doc(cx);
    let task = d.blocks[0].id;
    let owner = f.update(cx, |h, _, _| h.disk.store.clone().unwrap());
    let p = owner.register_peer().unwrap();
    let mut preview = owner.preview(&p, d.id, task).unwrap();
    preview.toggle_write();
    let vector = preview.grant().vector();
    let grant = owner.approve(preview).unwrap();
    owner
        .contribute(
            &p,
            Submission::Propose(Propose {
                evidence_handle: None,
                block_id: task,
                expected_rev: vector[0].1,
                suggestion: "复核".into(),
                next_step: "检查".into(),
                read_set: vector.clone(),
                dependency_vector: vector,
                op_id: format!("{grant}.date"),
            }),
        )
        .unwrap();
    f.op(cx, Op::Daily);
    assert_eq!(f.update(cx, groups), [0, 0, 1]);
    f.keys(cx, "escape");
    f.input(cx, "新要求");
    f.update(cx, |h, w, cx| {
        h.act(Op::Save, w, cx);
        h.act(Op::Daily, w, cx);
    });
    f.settle(cx);
    assert_eq!(f.update(cx, groups), [0, 1, 0]);
}

#[cfg(target_os = "macos")]
#[gpui::test]
fn stale_replay_during_marked_input(cx: &mut TestAppContext) {
    let f = Fixture::new(cx);
    let dir = f.update(cx, |h, w, cx| {
        h.measure(std::time::Instant::now(), cx);
        h.prepare_replay("--ll22-ime", w, cx).unwrap();
        h.disk.path.clone()
    });
    f.draw(cx);
    let original = f.state(cx);
    assert_eq!(original.1.len(), 1000);
    assert_eq!(original.1[0], "记录 0001 • 摘要新");
    f.update(cx, |h, w, cx| {
        h.active().view.update(cx, |v, cx| {
            v.replace_and_mark_text_in_range(None, "nihao", Some(5..5), w, cx)
        })
    });
    cx.run_until_parked();
    f.update(cx, |h, w, cx| {
        assert_eq!(h.side, 0);
        assert!(h.active().marked);
        let queued = &h.board.queued.as_ref().unwrap().access.children;
        assert_eq!(queued.len(), 1);
        assert!(queued.values().all(|c| c.stale_at_commit));
        h.active().view.update(cx, |v, cx| {
            assert!(v.focus_handle(cx).is_focused(w));
            assert!(v.marked_text_range(w, cx).is_some());
            v.replace_text_in_range(None, "你好", w, cx);
        })
    });
    f.draw(cx);
    let mut committed = original.1.clone();
    committed[0].push_str("你好");
    assert_eq!(f.state(cx).1, committed);
    f.keys(cx, "cmd-j cmd-z");
    assert_eq!(f.state(cx), (1, original.1));
    f.keys(cx, "cmd-shift-z");
    assert_eq!(f.state(cx), (1, committed));
    assert!(
        dir.file_name()
            .unwrap()
            .to_string_lossy()
            .starts_with("ll22-fixture-")
    );
    std::fs::remove_dir_all(dir).unwrap();
}

#[gpui::test]
fn memory_keyboard_owner_cycle(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let f = Fixture::new(cx);
    f.attach(cx, &dir, true);
    f.input(cx, "展示范围");
    f.op(cx, Op::Decision);
    f.keys(cx, "cmd-s");
    f.settle(cx);
    f.keys(cx, "cmd-d home right");
    let doc = f.doc(cx);
    let selection = |h: &mut Desktop, _: &mut Window, _: &mut Context<Desktop>| {
        let id = h.active().id;
        h.workspace.session(id).unwrap().view(id).unwrap().selection
    };
    let before = f.update(cx, selection);
    f.keys(cx, "cmd-/");
    f.input(cx, "Memory");
    f.keys(cx, "enter cmd-f tab cmd-enter");
    f.update(cx, |h, _, _| {
        assert!(
            h.field
                .as_ref()
                .and_then(|f| f.memory.as_ref())
                .is_some_and(|b| b.action.is_some()),
            "{}",
            h.status
        )
    });
    f.input(cx, "桌面 | 摘要");
    f.keys(cx, "enter");
    let check = |h: &mut Desktop, _: &mut Window, _: &mut Context<Desktop>| {
        let history = h.disk.store.as_ref().unwrap().history(None).unwrap();
        let chain = history
            .access
            .decisions
            .values()
            .next()
            .unwrap_or_else(|| panic!("{}", h.status));
        (
            chain.len(),
            chain.last().unwrap().summary.clone(),
            chain.last().unwrap().withdrawn,
        )
    };
    assert_eq!(f.update(cx, check), (1, "摘要".into(), false));
    assert_eq!(before, f.update(cx, selection));
    f.keys(cx, "cmd-f");
    f.input(cx, "摘要");
    f.keys(cx, "enter cmd-enter");
    f.input(cx, "桌面 | 计数");
    f.keys(cx, "enter");
    assert_eq!(f.update(cx, check), (2, "计数".into(), false));
    f.keys(cx, "cmd-f cmd-backspace");
    f.input(cx, "Withdraw");
    f.keys(cx, "enter");
    assert_eq!(f.update(cx, check), (3, "计数".into(), true));
    f.keys(cx, "cmd-f tab tab cmd-backspace");
    f.input(cx, "Hide");
    f.keys(cx, "enter");
    f.update(cx, |h, _, _| {
        assert!(
            !h.disk
                .store
                .as_ref()
                .unwrap()
                .owner_memory("")
                .unwrap()
                .iter()
                .any(|r| r.candidate.is_some())
        )
    });
    f.keys(cx, "cmd-f tab cmd-l cmd-,");
    assert_eq!(before, f.update(cx, selection));
    assert_eq!(doc, f.doc(cx));
    f.op(cx, Op::Browse);
    f.keys(cx, "tab cmd-enter escape");
    assert_eq!(f.update(cx, check).0, 3);
    let side = f.state(cx).0;
    f.op(cx, Op::Browse);
    f.keys(cx, "cmd-j");
    assert_ne!(side, f.state(cx).0);
    assert_eq!(doc, f.doc(cx));
}

#[gpui::test]
fn memory_withdrawal_shows_original_revision(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let f = Fixture::new(cx);
    f.attach(cx, &dir, true);
    f.input(cx, "原定范围");
    f.op(cx, Op::Decision);
    f.keys(cx, "cmd-s");
    f.settle(cx);
    f.op(cx, Op::Memory);
    f.keys(cx, "cmd-f tab cmd-enter enter");
    f.update(cx, |h, _, _| {
        let history = h.board.current.as_ref().unwrap();
        let d = history
            .access
            .decisions
            .values()
            .next()
            .unwrap()
            .last()
            .unwrap();
        assert_eq!(d.proposal, None);
        assert_eq!(d.summary, "原定范围");
    });
    f.keys(cx, "home");
    f.input(cx, "修改");
    f.keys(cx, "cmd-s");
    f.settle(cx);
    f.keys(cx, "cmd-f tab tab tab cmd-backspace");
    f.input(cx, "Withdraw");
    f.keys(cx, "enter cmd-f tab tab tab");
    f.update(cx, |h, _, _| {
        let detail = &h.field.as_ref().unwrap().memory.as_ref().unwrap().detail;
        assert!(
            detail.contains("Withdrawn")
                && detail.contains("Original  原定范围")
                && detail.contains("Current  修改原定范围"),
            "{detail}"
        );
    });
}

fn cross_desk(cx: &mut TestAppContext, dir: &tempfile::TempDir) -> Fixture {
    let f = Fixture::new(cx);
    f.attach(cx, dir, true);
    f.input(cx, "不应外发的原文");
    f.op(cx, Op::Decision);
    f.keys(cx, "cmd-s");
    f.settle(cx);
    f.op(cx, Op::Browse);
    f.keys(cx, "tab cmd-enter");
    f.input(cx, "桌面 | 私有摘要");
    f.keys(cx, "enter");
    f.op(cx, Op::New);
    f.input(cx, "同名任务");
    f.op(cx, Op::Task);
    f.keys(cx, "enter");
    f.input(cx, "同名任务");
    if !matches!(f.doc(cx).blocks[1].content.kind, Kind::Task { done: false }) {
        f.op(cx, Op::Task);
    }
    f.keys(cx, "cmd-s");
    f.settle(cx);
    f.op(cx, Op::Browse);
    f.keys(cx, "cmd-g");
    f.update(cx, |h, _, _| {
        assert!(!h.experimental);
        assert!(
            h.field
                .as_ref()
                .unwrap()
                .memory
                .as_ref()
                .unwrap()
                .targets
                .is_empty()
        );
        h.experimental = true;
    });
    f.keys(cx, "escape");
    f
}

#[gpui::test]
fn cross_desktop_preview_and_stop(cx: &mut TestAppContext) {
    use delegation::Choice::*;
    let dir = tempfile::tempdir().unwrap();
    let f = cross_desk(cx, &dir);
    let service = f.update(cx, |h, _, _| h.disk.store.clone().unwrap());
    let task = f.focus_point(cx);
    let doc = f.doc(cx);
    f.op(cx, Op::Browse);
    f.keys(cx, "cmd-g down");
    f.input(cx, "桌面适用 · 绿色");
    f.keys(cx, "enter");
    let x = f.update(cx, |h, _, _| {
        let m = h.field.as_ref().unwrap().memory.as_ref().unwrap();
        assert_eq!(m.targets.len(), 2);
        assert_eq!(m.target, 1);
        let x = m
            .preview
            .as_ref()
            .unwrap_or_else(|| panic!("{}", h.status))
            .record()
            .clone();
        assert_eq!(x.task, task.block);
        assert_eq!(x.summary, "桌面适用 · 绿色");
        x
    });
    f.keys(cx, "enter");
    assert!(service.history(None).unwrap().access.cross.is_empty());
    f.input(cx, "Approve");
    f.keys(cx, "enter");
    assert_eq!(f.focus_point(cx), task);
    assert_eq!(service.history(None).unwrap().access.cross.len(), 1);
    f.op(cx, Op::Apply);
    assert_eq!(service.history(None).unwrap().access.cross.len(), 1);
    f.op(cx, Op::Delegate(Start));
    let i = f.update(cx, |h, _, _| {
        let Some(delegation::Panel::Task { preview, .. }) = &h.delegation else {
            panic!("{}", h.status)
        };
        assert_eq!(preview.grant().clips.len(), 1);
        preview
            .options()
            .iter()
            .position(|c| c.block == x.id)
            .unwrap()
    });
    f.op(cx, Op::Delegate(Toggle(i)));
    f.op(cx, Op::Delegate(Approve));
    assert_eq!(
        service
            .history(None)
            .unwrap()
            .access
            .grants
            .values()
            .next()
            .unwrap()
            .clips[1],
        x.clip()
    );
    f.op(cx, Op::Delegate(Handoff));
    f.op(cx, Op::Delegate(Toggle(i)));
    f.update(cx, |h, _, _| {
        let Some(delegation::Panel::Handoff(draft, ..)) = &h.delegation else {
            panic!("{}", h.status)
        };
        let d = tempfile::tempdir().unwrap();
        assert_eq!(
            std::fs::read_to_string(service.export_handoff(draft, d.path()).unwrap()).unwrap(),
            draft.markdown()
        );
        assert!(!draft.markdown().contains("私有摘要"));
    });
    f.op(cx, Op::Delegate(Cancel));
    assert_eq!(f.doc(cx), doc);
    f.input(cx, "Unsaved");
    assert!(f.dirty(cx));
    let before = f.doc(cx);
    f.draw(cx);
    #[cfg(debug_assertions)]
    {
        let mut visual = gpui::VisualTestContext::from_window(f.window, cx);
        let bounds = visual.debug_bounds("stop-excerpt").unwrap();
        visual.simulate_click(bounds.center(), gpui::Modifiers::default());
    }
    #[cfg(not(debug_assertions))]
    f.op(cx, Op::CrossStop(x.id));
    f.draw(cx);
    assert!(
        service
            .history(None)
            .unwrap()
            .access
            .cross_ended
            .contains_key(&x.id)
    );
    assert_eq!(f.doc(cx), before);
    f.op(cx, Op::Delegate(Log));
    assert!(f.update(
        cx,
        |h, _, _| matches!(&h.delegation,Some(delegation::Panel::Log(rows)) if !rows[0].1)
    ));
}

#[gpui::test]
fn cross_desktop_rejects_changed_targets_and_cancel(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let f = cross_desk(cx, &dir);
    let s = f.update(cx, |h, _, _| h.disk.store.clone().unwrap());
    let point = f.focus_point(cx);
    f.op(cx, Op::Browse);
    f.keys(cx, "cmd-g escape");
    assert_eq!(f.focus_point(cx), point);
    f.op(cx, Op::Browse);
    f.draw(cx);
    #[cfg(debug_assertions)]
    {
        let mut visual = gpui::VisualTestContext::from_window(f.window, cx);
        let bounds = visual.debug_bounds("Cross-page excerpt ⌘G").unwrap();
        visual.simulate_click(bounds.center(), gpui::Modifiers::default());
    }
    #[cfg(not(debug_assertions))]
    f.op(cx, Op::CrossPick);
    f.draw(cx);
    f.input(cx, "仅限该任务");
    f.keys(cx, "enter");
    let x = f.update(cx, |h, _, _| {
        h.field
            .as_ref()
            .unwrap()
            .memory
            .as_ref()
            .unwrap()
            .preview
            .as_ref()
            .unwrap()
            .record()
            .clone()
    });
    f.input(cx, "Approve");
    f.update(cx, |h, _, _| {
        h.disk.pending.insert(x.source, x.id);
    });
    f.keys(cx, "enter");
    assert!(s.history(None).unwrap().access.cross.is_empty());
    f.update(cx, |h, _, _| h.disk.pending.clear());
    s.schedule(
        x.target,
        libraline_core::access::Schedule {
            task: x.task,
            revision: x.revision,
            previous: None,
            day: Some("2028-03-01".parse().unwrap()),
        },
    )
    .unwrap();
    f.keys(cx, "enter");
    assert!(s.history(None).unwrap().access.cross.is_empty());
    assert!(f.update(cx, |h, _, _| h.field.is_none()));
    assert_eq!(f.focus_point(cx), point);
}

#[gpui::test]
fn cross_lock_preserves_marked_text_and_dirty_source_blocks_delivery(cx: &mut TestAppContext) {
    check_cross_lock(cx, false);
}

#[gpui::test]
fn cross_keyboard_lock_preserves_marked_text(cx: &mut TestAppContext) {
    check_cross_lock(cx, true);
}

fn check_cross_lock(cx: &mut TestAppContext, keyboard: bool) {
    use delegation::Choice::*;
    let dir = tempfile::tempdir().unwrap();
    let f = cross_desk(cx, &dir);
    let owner = f.update(cx, |h, _, _| h.disk.store.clone().unwrap());
    f.op(cx, Op::Browse);
    f.keys(cx, "cmd-g down");
    f.input(cx, "仅桌面 · 允许交付");
    f.keys(cx, "enter");
    f.input(cx, "Approve");
    f.keys(cx, "enter");
    let h = owner.history(None).unwrap();
    let x = h.access.cross.values().next().unwrap().1.clone();
    f.op(cx, Op::Show(0));
    f.input(cx, "未保存的来源");
    assert!(f.dirty(cx));
    f.op(cx, Op::Show(1));
    f.op(cx, Op::Delegate(Connect));
    assert!(f.update(cx, |h, _, _| h.delegation.is_none()
        && h.status.contains("source")));
    f.op(cx, Op::Delegate(Start));
    let index = f.update(cx, |h, _, _| {
        let Some(delegation::Panel::Task { preview, .. }) = &h.delegation else {
            panic!("{}", h.status)
        };
        preview
            .options()
            .iter()
            .position(|c| c.block == x.id)
            .unwrap()
    });
    f.op(cx, Op::Delegate(Toggle(index)));
    f.op(cx, Op::Delegate(Approve));
    assert!(owner.history(None).unwrap().access.grants.is_empty());
    f.op(cx, Op::Delegate(Cancel));
    f.op(cx, Op::Split);
    let before = f.doc(cx);
    f.update(cx, |h, w, cx| {
        h.active().view.update(cx, |v, cx| {
            v.replace_and_mark_text_in_range(None, "nihao", Some(5..5), w, cx)
        })
    });
    f.draw(cx);
    if keyboard {
        f.keys(cx, "ctrl-cmd-l");
    } else {
        #[cfg(debug_assertions)]
        {
            let mut visual = gpui::VisualTestContext::from_window(f.window, cx);
            let bounds = visual.debug_bounds("Lock all collaboration").unwrap();
            visual.simulate_click(bounds.center(), gpui::Modifiers::default());
            f.draw(cx);
        }
        #[cfg(not(debug_assertions))]
        f.op(cx, Op::CrossLock);
    }
    f.update(cx, |h, w, cx| {
        assert!(h.active().marked);
        h.active().view.update(cx, |v, cx| {
            assert!(v.focus_handle(cx).is_focused(w));
            assert!(v.marked_text_range(w, cx).is_some());
            v.replace_text_in_range(None, "你好", w, cx);
        });
    });
    f.draw(cx);
    assert!(
        owner
            .history(None)
            .unwrap()
            .access
            .cross_ended
            .contains_key(&x.id)
    );
    assert!(f.state(cx).1.iter().any(|text| text.contains("你好")));
    f.keys(cx, "cmd-j cmd-z");
    assert_eq!(f.doc(cx).blocks, before.blocks);
}

#[gpui::test]
fn cross_timer_defers_ime_close_and_tracks_lease_not_only_wall_time(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let f = cross_desk(cx, &dir);
    f.update(cx, |h, w, cx| h.watch_cross(w, cx));
    let tick = |cx: &mut TestAppContext| {
        cx.background_executor
            .advance_clock(std::time::Duration::from_secs(2));
        f.draw(cx);
    };
    f.op(cx, Op::Browse);
    f.keys(cx, "cmd-g down");
    f.input(cx, "仅在桌面使用");
    f.keys(cx, "enter");
    f.update(cx, |h, w, cx| {
        let field = h.field.as_ref().unwrap();
        field.view.update(cx, |v, cx| {
            v.replace_and_mark_text_in_range(None, "pizhun", Some(6..6), w, cx)
        });
        field
            .memory
            .as_ref()
            .unwrap()
            .preview
            .as_ref()
            .unwrap()
            .expire_for_test();
    });
    tick(cx);
    f.update(cx, |h, w, cx| {
        assert!(h.status.contains("expired"), "{}", h.status);
        let field = h.field.as_ref().unwrap();
        field.view.update(cx, |v, cx| {
            assert!(v.marked_text_range(w, cx).is_some() && v.focus_handle(cx).is_focused(w));
            v.replace_text_in_range(None, "Approve", w, cx);
        });
    });
    tick(cx);
    assert!(f.update(cx, |h, _, _| h.field.is_none()));
    let owner = f.update(cx, |h, _, _| h.disk.store.clone().unwrap());
    assert!(owner.history(None).unwrap().access.cross.is_empty());
    for action in [delegation::Choice::Start, delegation::Choice::Handoff] {
        f.op(cx, Op::Browse);
        f.keys(cx, "cmd-g down");
        f.input(cx, "仅在桌面使用");
        f.keys(cx, "enter");
        let p = f.update(cx, |h, _, _| {
            h.field
                .as_ref()
                .unwrap()
                .memory
                .as_ref()
                .unwrap()
                .preview
                .clone()
                .unwrap()
        });
        f.input(cx, "Approve");
        f.keys(cx, "enter");
        f.op(cx, Op::Delegate(action));
        let index = f.update(cx, |h, _, _| {
            let opts = match &h.delegation {
                Some(delegation::Panel::Handoff(d, ..)) => d.options(),
                Some(delegation::Panel::Task { preview, .. }) => preview.options(),
                _ => panic!("{}", h.status),
            };
            opts.iter().position(|c| c.block == p.record().id).unwrap()
        });
        f.op(cx, Op::Delegate(delegation::Choice::Toggle(index)));
        p.expire_for_test();
        tick(cx);
        assert!(f.update(cx, |h, _, _| h.delegation.is_none()));
        assert!(
            owner
                .history(None)
                .unwrap()
                .access
                .cross_ended
                .contains_key(&p.record().id)
        );
    }
}

#[gpui::test]
fn ll36_upgrade_and_open_without_experiment(cx: &mut TestAppContext) {
    let src = tempfile::tempdir().unwrap();
    let dst = tempfile::tempdir().unwrap();
    let backup = tempfile::tempdir().unwrap();
    let restored = tempfile::tempdir().unwrap();
    drop(libraline_service::NoteService::create(src.path()).unwrap());
    let f = Fixture::new(cx);
    f.update(cx, |h, _, _| h.repo_evidence = true);
    for cancel in [true, false] {
        f.op(cx, Op::UpgradeEvidence);
        cx.simulate_path_prompt_response(|_| Some(vec![src.path().to_owned()]));
        cx.run_until_parked();
        cx.simulate_path_prompt_response(|_| (!cancel).then(|| vec![dst.path().to_owned()]));
        f.settle(cx);
        assert_eq!(dst.path().join(libraline_store::FILE).exists(), !cancel);
    }
    f.update(cx, |h, _, _| h.repo_evidence = false);
    f.op(cx, Op::OpenWorkspace);
    cx.simulate_path_prompt_response(|_| Some(vec![dst.path().to_owned()]));
    f.settle(cx);
    assert_eq!(
        f.update(cx, |h, _, _| h.disk.store.as_ref().unwrap().schema()),
        4
    );
    f.input(cx, "四期");
    f.keys(cx, "cmd-s");
    f.settle(cx);
    let doc = f.doc(cx);
    assert!(!f.dirty(cx));
    f.op(cx, Op::Backup);
    cx.simulate_path_prompt_response(|_| Some(vec![backup.path().to_owned()]));
    f.settle(cx);
    f.op(cx, Op::Restore);
    cx.simulate_path_prompt_response(|_| Some(vec![backup.path().join("workspace.json")]));
    cx.run_until_parked();
    cx.simulate_path_prompt_response(|_| Some(vec![restored.path().to_owned()]));
    f.settle(cx);
    let copy = libraline_service::NoteService::open(restored.path()).unwrap();
    assert_eq!(copy.schema(), 4);
    assert_eq!(copy.snapshot().unwrap().docs[&doc.id], doc);
}

#[gpui::test]
fn excerpt_confirm_paused_writer_two_panes(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let src = tempfile::tempdir().unwrap();
    let path = src.path().canonicalize().unwrap().join("private.md");
    std::fs::write(&path, "selected\nSECRET").unwrap();
    let f = Fixture::new(cx);
    f.update(cx, |h, w, cx| {
        h.repo_evidence = true;
        h.attach(
            dir.path().to_owned(),
            libraline_service::NoteService::create_for(dir.path(), true).unwrap(),
            w,
            cx,
        )
        .unwrap();
    });
    f.input(cx, "task");
    f.keys(cx, "cmd-d cmd-s");
    f.settle(cx);
    for cancel in [true, false] {
        f.op(cx, Op::Excerpt);
        cx.simulate_path_prompt_response(|_| Some(vec![path.clone()]));
        f.settle(cx);
        f.op(cx, Op::Apply);
        assert!(f.update(cx, |h, _, _| {
            h.field
                .as_ref()
                .unwrap()
                .excerpt
                .as_ref()
                .unwrap()
                .comparison
                .is_some()
        }));
        if cancel {
            f.op(cx, Op::Cancel);
            continue;
        }
        let hold = f.update(cx, |h, _, _| h.disk.store.as_ref().unwrap().pause());
        f.op(cx, Op::Apply);
        assert!(f.update(cx, |h, _, _| h.disk.publishing));
        f.op(cx, Op::Enter);
        assert_eq!(f.state(cx).1, ["task"]);
        drop(hold);
        f.settle(cx);
    }
    assert_eq!(f.state(cx).1, ["task", "selected\n"]);
    f.keys(cx, "cmd-j cmd-z");
    assert_eq!(f.state(cx).1, ["task"]);
    f.keys(cx, "cmd-shift-z");
    assert_eq!(f.state(cx).1, ["task", "selected\n"]);
}

#[gpui::test]
fn ll44_panel_selection_confirmation_and_lock(cx: &mut TestAppContext) {
    use repository::Action::*;
    let dir = tempfile::tempdir().unwrap();
    let f = Fixture::new(cx);
    f.update(cx, |h, w, cx| {
        h.repo_evidence = true;
        h.attach(
            dir.path().into(),
            libraline_service::NoteService::create_for(dir.path(), true).unwrap(),
            w,
            cx,
        )
        .unwrap();
    });
    f.input(cx, "仅计数");
    f.op(cx, Op::Task);
    f.op(cx, Op::Evidence(Open));
    assert!(f.update(cx, |h, _, _| h.repository.is_none()));
    f.keys(cx, "cmd-s");
    f.settle(cx);
    f.op(cx, Op::Split);
    let before = f.doc(cx);
    let state = |cx: &mut TestAppContext| {
        f.update(cx, |h, _, _| {
            h.tabs[h.tab]
                .iter()
                .map(|p| {
                    (
                        p.id,
                        h.workspace
                            .session(p.id)
                            .unwrap()
                            .view(p.id)
                            .unwrap()
                            .selection,
                        p.y,
                    )
                })
                .collect::<Vec<_>>()
        })
    };
    let prior = state(cx);
    let store = f.update(cx, |h, _, _| h.disk.store.clone().unwrap());
    let seq = store.history(None).unwrap().seq;
    f.op(cx, Op::Commands { typed_slash: false });
    f.input(cx, "Evidence");
    f.keys(cx, "enter");
    assert!(f.update(cx, |h, _, _| h.repository.is_some()));
    f.op(cx, Op::Evidence(Manual));
    assert_eq!(store.history(None).unwrap().seq, seq);
    f.op(cx, Op::Evidence(Close));
    assert_eq!(state(cx), prior);
    assert_eq!(before, f.doc(cx));
    f.op(cx, Op::Evidence(Open));
    f.op(cx, Op::Evidence(Choose(false)));
    f.op(cx, Op::CrossLock);
    cx.simulate_path_prompt_response(|_| None);
    f.draw(cx);
    assert!(f.update(cx, |h, _, _| h.repository.is_none()));
    f.op(cx, Op::Evidence(Open));
    f.op(cx, Op::Evidence(Choose(false)));
    f.update(cx, |h, _, _| h.tabs[h.tab][h.side].marked = true);
    cx.simulate_path_prompt_response(|_| None);
    f.draw(cx);
    assert!(f.update(cx, |h, _, _| h.repository.is_none()));
    f.update(cx, |h, _, _| h.tabs[h.tab][h.side].marked = false);
    assert_eq!(store.history(None).unwrap().seq, seq);
    for (i, action) in [Manual, Detach(0)].into_iter().enumerate() {
        f.op(cx, Op::Evidence(Open));
        f.op(cx, Op::Evidence(action));
        f.op(cx, Op::Evidence(Confirm));
        f.draw(cx);
        assert_eq!(store.history(None).unwrap().seq, seq + 1 + i as u64);
        f.op(cx, Op::Evidence(Close));
    }
    assert_eq!(before, f.doc(cx));
    assert_eq!(prior, state(cx));
    f.update(cx, |h, _, _| h.repo_evidence = false);
    f.op(cx, Op::Evidence(Open));
    assert!(f.update(cx, |h, _, _| h.repository.is_none()));
    f.input(cx, "A");
    f.keys(cx, "cmd-z");
    assert_eq!(f.doc(cx).blocks, before.blocks);
    f.keys(cx, "cmd-shift-z");
    assert!(f.doc(cx).blocks[0].content.body.plain().contains('A'));
}

#[gpui::test]
#[ignore = "requires isolated pinned LL-44 builds with Git and redb fixtures"]
fn ll44_native_readers(cx: &mut TestAppContext) {
    use repository::Action::*;
    let dir = tempfile::tempdir().unwrap();
    let f = Fixture::new(cx);
    f.update(cx, |h, w, cx| {
        h.repo_evidence = true;
        h.attach(
            dir.path().into(),
            libraline_service::NoteService::create_for(dir.path(), true).unwrap(),
            w,
            cx,
        )
        .unwrap();
    });
    f.input(cx, "对照");
    f.op(cx, Op::Task);
    f.keys(cx, "cmd-s");
    f.settle(cx);
    let before = f.doc(cx);
    let owner = f.update(cx, |h, _, _| h.disk.store.clone().unwrap());
    for (libra, variable, labels) in [
        (false, "LL_GIT_FIXTURE", vec!["提交", "差异"]),
        (
            true,
            "LL_FACTS_FIXTURE",
            vec!["提交", "差异", "会话", "检查点"],
        ),
    ] {
        for label in labels {
            f.op(cx, Op::Evidence(Open));
            f.op(cx, Op::Evidence(Choose(libra)));
            cx.simulate_path_prompt_response(|_| {
                Some(vec![std::env::var_os(variable).unwrap().into()])
            });
            f.draw(cx);
            let index = |cx: &mut TestAppContext, key: &str| {
                f.update(cx, |h, _, _| {
                    let panel = h.repository.as_ref().unwrap();
                    panel
                        .titles()
                        .iter()
                        .position(|t| t.contains(key))
                        .unwrap_or_else(|| panic!("missing {key}: {}", panel.detail()))
                })
            };
            if label == "检查点" {
                let i = index(cx, "会话");
                f.op(cx, Op::Evidence(Review(i)));
                f.draw(cx);
            }
            let i = index(cx, label);
            f.op(cx, Op::Evidence(Review(i)));
            f.draw(cx);
            assert!(f.update(cx, |h, _, _| {
                h.repository
                    .as_ref()
                    .unwrap()
                    .detail()
                    .contains("Checked at")
            }));
            let seq = owner.history(None).unwrap().seq;
            f.op(cx, Op::Evidence(Confirm));
            f.draw(cx);
            assert_eq!(owner.history(None).unwrap().seq, seq + 1);
            if label == "会话" {
                f.op(cx, Op::Evidence(Choose(false)));
                cx.simulate_path_prompt_response(|_| {
                    Some(vec![std::env::var_os("LL_GIT_FIXTURE").unwrap().into()])
                });
                f.draw(cx);
                index(cx, "提交");
            }
            f.op(cx, Op::Evidence(Verify(0)));
            f.draw(cx);
            if label == "会话" {
                f.update(cx, |h, _, _| {
                    let panel = h.repository.as_mut().unwrap();
                    assert!(
                        panel
                            .titles()
                            .iter()
                            .all(|t| t.starts_with("Checkpoint") && t.contains("Session"))
                    );
                    panel.simulate_empty_session();
                    assert!(panel.titles().is_empty());
                });
            }
            f.draw(cx);
            assert!(f.update(cx, |h, _, _| {
                h.repository
                    .as_ref()
                    .unwrap()
                    .detail()
                    .contains("Checked at")
            }));
            f.op(cx, Op::Evidence(Detach(0)));
            f.op(cx, Op::Evidence(Confirm));
            f.draw(cx);
            assert_eq!(owner.history(None).unwrap().seq, seq + 2);
            f.op(cx, Op::Evidence(Close));
            assert!(f.update(cx, |h, _, _| h.has_active_excerpts()));
            assert_eq!(f.doc(cx), before);
        }
    }
    f.op(cx, Op::CrossLock);
    assert!(f.update(cx, |h, _, _| h.repository.is_none()));
}

#[gpui::test]
fn ll48_skip_diagnostics_keeps_note(cx: &mut TestAppContext) {
    use repository::Action::*;
    let dir = tempfile::tempdir().unwrap();
    let f = Fixture::new(cx);
    f.update(cx, |h, w, cx| {
        h.repo_evidence = true;
        h.attach(
            dir.path().into(),
            libraline_service::NoteService::create_for(dir.path(), true).unwrap(),
            w,
            cx,
        )
        .unwrap();
    });
    f.input(cx, "仅计数");
    f.op(cx, Op::Task);
    f.op(cx, Op::Evidence(Open));
    assert!(f.update(cx, |h, _, _| h.repository.is_none()));
    f.keys(cx, "cmd-s");
    f.settle(cx);
    let before = f.doc(cx);
    f.op(cx, Op::Evidence(Open));
    f.op(cx, Op::Evidence(Later));
    assert!(f.update(cx, |h, _, _| {
        h.repository.as_ref().unwrap().detail().contains("Skipped")
    }));
    let ticket = |cx: &mut TestAppContext| {
        f.update(cx, |h, _, _| {
            h.repository.as_ref().unwrap().diagnostic_ticket()
        })
    };
    {
        use libraline_adapter::tool::{Kind, diagnose};
        let current = diagnose(Kind::Git, None, &ticket(cx));
        let original = current.tool.clone().unwrap();
        let delayed = diagnose(Kind::Git, None, &ticket(cx));
        f.update(cx, |h, _, _| {
            let panel = h.repository.as_mut().unwrap();
            panel.finish_diagnostic(
                Kind::Git,
                Some(current),
                libraline_adapter::reader::request_deadline(),
            );
            panel.finish_diagnostic(Kind::Git, Some(delayed), std::time::Instant::now());
            assert!(panel.detail().contains("timed out"));
            let selected = h.disk.store.as_ref().unwrap().selected_git().unwrap();
            assert!(original.active() && selected.same_generation(&original));
        });
    }
    let closed = ticket(cx);
    f.op(cx, Op::Evidence(Close));
    f.op(cx, Op::Evidence(Open));
    let locked = ticket(cx);
    f.op(cx, Op::CrossLock);
    for t in [closed, locked] {
        use libraline_adapter::tool::{Kind, Status, diagnose};
        assert_eq!(diagnose(Kind::Git, None, &t).status, Status::Failed);
    }

    assert_eq!(f.doc(cx), before);
    f.input(cx, "继续编辑");
    assert!(f.dirty(cx));
}

#[gpui::test]
fn ll49_git_only(cx: &mut TestAppContext) {
    use repository::Action::*;
    let dir = tempfile::tempdir().unwrap();
    let f = Fixture::new(cx);
    f.update(cx, |h, w, cx| {
        h.repo_evidence = true;
        h.attach(
            dir.path().into(),
            libraline_service::NoteService::create_for(dir.path(), true).unwrap(),
            w,
            cx,
        )
        .unwrap();
    });
    f.input(cx, "仅计数");
    f.op(cx, Op::Task);
    f.op(cx, Op::Evidence(Open));
    assert!(f.update(cx, |h, _, _| h.repository.is_none()));
    f.keys(cx, "cmd-s");
    f.settle(cx);
    let before = f.doc(cx);
    let repo = tempfile::tempdir().unwrap();
    let root = repo.path().canonicalize().unwrap();
    let git = |args: &[&str]| {
        let o =
            std::process::Command::new("/Applications/Xcode.app/Contents/Developer/usr/bin/git")
                .env_clear()
                .env("HOME", dir.path())
                .env("GIT_CONFIG_NOSYSTEM", "1")
                .current_dir(&root)
                .args([
                    "-c",
                    "core.hooksPath=/dev/null",
                    "-c",
                    "user.email=test@example.invalid",
                    "-c",
                    "user.name=Synthetic",
                ])
                .args(args)
                .output()
                .unwrap();
        assert!(o.status.success());
        String::from_utf8(o.stdout).unwrap().trim().to_owned()
    };
    git(&["init", "-q", "-b", "main", "--template="]);
    std::fs::create_dir_all(root.join(".git/objects/info")).unwrap();
    f.op(cx, Op::Evidence(Open));
    f.op(cx, Op::Evidence(Later));
    for initial in [true, false] {
        f.op(cx, Op::Evidence(Choose(false)));
        cx.simulate_path_prompt_response(|_| Some(vec![root.clone()]));
        f.draw(cx);
        let summary = f.update(cx, |h, _, _| {
            h.repository
                .as_ref()
                .unwrap()
                .snapshot()
                .unwrap()
                .to_owned()
        });
        assert!(summary.contains("Branch main"));
        if initial {
            assert!(summary.contains("No commits yet"));
            git(&["commit", "--allow-empty", "-m", "first"]);
            git(&["commit", "--allow-empty", "-m", "second"]);
        } else {
            assert!(summary.contains(&git(&["rev-parse", "HEAD"])));
            f.op(cx, Op::Evidence(Review(0)));
            f.draw(cx);
            f.op(cx, Op::Evidence(Confirm));
            f.draw(cx);
            f.op(cx, Op::Evidence(Verify(0)));
            f.draw(cx);
            assert!(f.update(cx, |h, _, _| {
                h.repository
                    .as_ref()
                    .unwrap()
                    .detail()
                    .contains("Checked at")
            }));
        }
    }
    f.op(cx, Op::CrossLock);
    f.op(cx, Op::Evidence(Open));
    f.op(cx, Op::Evidence(Verify(0)));
    assert!(f.update(cx, |h, _, _| {
        h.repository
            .as_ref()
            .unwrap()
            .detail()
            .contains("No read permission")
    }));
    assert!(!root.join(".libra").exists());
    assert_eq!(before, f.doc(cx));
}

#[test]
fn ll49_status_paths() {
    let status = repository::git_status(b"? -x\nnew\0? \xff\0").unwrap();
    assert!(
        status.contains("-x\\nnew") && status.contains("Raw bytes") && status.contains("\\xff")
    );
    assert!(repository::git_status(b"? truncated").is_err());
    assert!(repository::git_status(b"unknown\0").is_err());
}

#[gpui::test]
fn ll55_delayed_selection_preserves_split_draft(cx: &mut TestAppContext) {
    use repository::Action::*;
    for (repo, cross) in [(false, false), (false, true), (true, false), (true, true)] {
        let dir = tempfile::tempdir().unwrap();
        let f = Fixture::new(cx);
        f.update(cx, |h, w, cx| {
            h.repo_evidence = repo;
            h.experimental = cross;
            h.attach(
                dir.path().into(),
                libraline_service::NoteService::create_for(dir.path(), repo).unwrap(),
                w,
                cx,
            )
            .unwrap();
        });
        f.input(cx, "合成任务");
        f.op(cx, Op::Task);
        f.keys(cx, "cmd-s");
        f.settle(cx);
        f.op(cx, Op::Split);
        let before = f.doc(cx);
        let owner = f.update(cx, |h, _, _| h.disk.store.clone().unwrap());
        let seq = owner.history(None).unwrap().seq;
        f.op(cx, Op::Evidence(Open));
        assert_eq!(f.update(cx, |h, _, _| h.repository.is_some()), repo);
        if repo {
            f.op(cx, Op::Evidence(Choose(false)));
        }
        f.keys(cx, "cmd-j");
        f.input(cx, "草稿");
        let draft = f.doc(cx);
        assert!(draft.blocks[0].content.body.plain().contains("草稿"));
        let state = |cx: &mut TestAppContext| {
            f.update(cx, |h, _, _| {
                let panes = &h.tabs[h.tab];
                assert_eq!(panes.len(), 2);
                (
                    h.side,
                    panes
                        .iter()
                        .map(|p| {
                            let session = h.workspace.session(p.id).unwrap();
                            assert_eq!(session.doc(), &draft);
                            (p.id, session.view(p.id).unwrap().selection)
                        })
                        .collect::<Vec<_>>(),
                )
            })
        };
        let prior = state(cx);
        if repo {
            let delayed = tempfile::tempdir().unwrap();
            cx.simulate_path_prompt_response(|_| Some(vec![delayed.path().to_owned()]));
            f.draw(cx);
        }
        f.op(cx, Op::Evidence(Open));
        assert!(f.update(cx, |h, _, _| h.repository.is_none()));
        assert!(!owner.has_registered_sources());
        assert_eq!(owner.history(None).unwrap().seq, seq);
        assert_eq!(prior, state(cx));
        f.keys(cx, "cmd-z cmd-z");
        assert_eq!(before.blocks, f.doc(cx).blocks);
        f.keys(cx, "cmd-shift-z cmd-shift-z");
        assert_eq!(draft.blocks, f.doc(cx).blocks);
    }
}

#[gpui::test]
fn reading_column(cx: &mut TestAppContext) {
    let f = Fixture::new(cx);
    let mut visual = gpui::VisualTestContext::from_window(f.window, cx);
    for (width, height) in [(1745., 987.), (1150., 760.), (680., 700.), (560., 700.)] {
        cx.simulate_window_resize(f.window, size(px(width), px(height)));
        f.draw(cx);
        let heading = visual.debug_bounds("page-title-0").unwrap();
        assert_eq!(heading.origin.y, px(81.));
        assert_eq!(heading.size.width, px(width.min(800.)));
        assert_eq!(heading.origin.x, px((width - width.min(800.)) / 2.));
        f.input(cx, "字");
        f.keys(cx, "cmd-left");
        f.update(cx, |h, _, c| {
            let caret = h.active().view.read(c).query(SearchCaret).unwrap();
            assert!(
                (caret.origin.x - heading.origin.x - px(appearance::inset(width) + 13.)).abs()
                    < px(1.)
            );
        });
        let d = f.doc(cx);
        visual.simulate_click(heading.center(), gpui::Modifiers::default());
        assert!(f.update(cx, |a, _, _| a.field.is_some()));
        f.keys(cx, "escape");
        assert_eq!(f.doc(cx), d);
        f.update(cx, |h, w, c| {
            assert!(h.active().view.read(c).focus_handle(c).is_focused(w))
        });
    }
    f.keys(cx, "cmd-a backspace");
    cx.simulate_window_resize(f.window, size(px(1150.), px(760.)));
    f.keys(cx, "cmd-d");
    let point = visual.debug_bounds("page-title-0").unwrap().center();
    visual.simulate_click(point, gpui::Modifiers::default());
    assert!(f.update(cx, |h, _, _| h.side == 0 && h.field.is_some()));
    f.keys(cx, "escape cmd-w");
    f.title(cx, &"长标题".repeat(30));
    assert!(visual.debug_bounds("page-title-0").unwrap().size.height <= px(90.));
    f.input(cx, "正文");
    assert_eq!(f.state(cx).1, ["正文"]);
}

#[gpui::test]
fn title_does_not_displace_task_overlay(cx: &mut TestAppContext) {
    let f = Fixture::new(cx);
    let dir = tempfile::tempdir().unwrap();
    f.attach(cx, &dir, true);
    let mut v = gpui::VisualTestContext::from_window(f.window, cx);
    cx.simulate_window_resize(f.window, size(px(680.), px(700.)));
    f.input(cx, "Task");
    f.keys(cx, "cmd-enter cmd-s");
    f.settle(cx);
    for name in ["短".to_string(), "长标题".repeat(30)] {
        f.title(cx, &name);
        f.keys(cx, "cmd-s");
        f.settle(cx);
        f.op(cx, Op::Collaborate);
        let d = f.doc(cx);
        let task = d.blocks[0].id;
        let expected = f.update(cx, |h, _, c| {
            let p = h.active();
            let view = p.view.read(c);
            view.query(SearchViewport).unwrap().origin.y
                + px(p.map.attachment_top(view, task).unwrap())
        });
        f.draw(cx);
        let panel = v.debug_bounds("records").unwrap();
        assert!((panel.origin.y - expected).abs() < px(1.));
        f.update(cx, |h, _, _| h.board.task = None);
    }
}

#[gpui::test]
fn navigation_focus_and_drafts(cx: &mut TestAppContext) {
    let f = Fixture::new(cx);
    f.input(cx, "甲");
    f.keys(cx, "cmd-n");
    f.input(cx, "乙");
    for width in [680., 1150.] {
        cx.simulate_window_resize(f.window, size(px(width), px(700.)));
        f.keys(cx, "cmd-shift-b up");
        f.update(cx, |h, w, _| {
            assert_eq!(h.nav, Some(1));
            assert!(h.nav_focus.is_focused(w))
        });
        f.keys(cx, "escape");
        f.update(cx, |h, w, c| {
            assert!(h.active().view.read(c).focus_handle(c).is_focused(w))
        });
        f.keys(cx, "cmd-shift-b up enter");
        assert_eq!(f.state(cx).1, ["甲"]);
        f.keys(cx, "cmd-shift-b down enter");
        assert_eq!(f.state(cx).1, ["乙"]);
    }
    f.keys(cx, "cmd-shift-b down enter");
    assert!(f.update(cx, |h, _, _| h.calendar.visible));
    f.keys(cx, "cmd-shift-b down enter");
    assert_eq!(f.state(cx).1, ["甲"]);
}

#[gpui::test]
fn navigation_shields_title(cx: &mut TestAppContext) {
    let f = Fixture::new(cx);
    let mut v = gpui::VisualTestContext::from_window(f.window, cx);
    cx.simulate_window_resize(f.window, size(px(680.), px(700.)));
    f.keys(cx, "cmd-shift-b");
    let pos = v.debug_bounds("page-title-0").unwrap().center();
    v.simulate_click(pos, gpui::Modifiers::default());
    f.draw(cx);
    assert!(f.update(cx, |h, _, _| h.nav.is_none() && h.field.is_none()));
}

use gpui_rich::gpui::view::{BlockBounds as RowBounds, HitTestPoint};
#[gpui::test]
fn outline_geometry(cx: &mut TestAppContext) {
    let f = Fixture::new(cx);
    cx.simulate_window_resize(f.window, size(px(1150.), px(760.)));
    for i in 0..10 {
        if i != 0 {
            f.keys(cx, "enter");
        }
        f.input(cx, "中文 Ab😀");
    }
    for level in 0..4 {
        if level > 0 {
            f.keys(cx, "cmd-right enter tab");
            f.input(cx, "中文");
        }
        f.keys(cx, "cmd-left");
        f.update(cx, |h, _, c| {
            let view = h.active().view.read(c);
            let blocks = view.document().blocks();
            let caret = view.query(SearchCaret).unwrap();
            let row = |i: usize| view.query(RowBounds(blocks[i].id())).unwrap();
            assert!((row(0).origin.y - px(158.)).abs() < px(1.));
            assert!((row(9).origin.y - row(0).origin.y - px(252.)).abs() < px(3.));
            assert!(
                (caret.origin.x - px(230. + 27. * level as f32)).abs() < px(1.),
                "{caret:?}"
            );
            let hit = view
                .query(HitTestPoint(caret.center()))
                .unwrap()
                .pos
                .unwrap();
            assert_eq!(hit, DocPos::top_level(blocks[9 + level].id(), 0));
            assert_eq!(hit.offset, 0);
        });
    }
    assert!(appearance::indent(60) * 4. / 3. < 180.);
}

#[gpui::test]
fn outline_deep_zoom_hit(cx: &mut TestAppContext) {
    let f = Fixture::new(cx);
    let lines = (0..=60)
        .map(|n| format!("{}甲A😀", "    ".repeat(n)))
        .collect::<Vec<_>>()
        .join("\n");
    cx.update(|cx| cx.write_to_clipboard(ClipboardItem::new_string(lines)));
    f.keys(cx, "cmd-v");
    let doc = f.doc(cx);
    assert_eq!(doc.blocks.last().unwrap().depth, 60);
    for index in [0, 60, 0] {
        let block = doc.blocks[index].id;
        for zoom in [1., 1.25] {
            f.select(cx, Selection::caret(Point::new(block, 0)));
            f.update(cx, |h, _, c| {
                h.active()
                    .view
                    .update(c, |v, c| v.dispatch_command(RichCommand::SetZoom(zoom), c))
            });
            f.draw(cx);
            f.update(cx, |h, _, c| {
                h.active().view.update(c, |v, c| {
                    projection::scroll_to(v, if index == 0 { 0. } else { 100000. }, c)
                })
            });
            f.draw(cx);
            for offset in 0..=3 {
                f.select(cx, Selection::caret(Point::new(block, offset)));
                f.update(cx, |h, _, c| {
                    let v = h.active().view.read(c);
                    let pos = v
                        .query(HitTestPoint(v.query(SearchCaret).unwrap().center()))
                        .unwrap()
                        .pos
                        .unwrap();
                    assert_eq!(
                        pos,
                        DocPos::top_level(
                            h.active().map.target(block).unwrap(),
                            [0, 3, 4, 8][offset]
                        )
                    );
                });
            }
        }
    }
    f.select(cx, Selection::caret(Point::new(doc.blocks[0].id, 0)));
    for expected in [1, 61] {
        f.keys(cx, "cmd-up");
        f.draw(cx);
        f.update(cx, |h, _, c| {
            let v = h.active().view.read(c);
            assert_eq!(v.document().blocks().len(), expected);
            let caret = v.query(SearchCaret).unwrap();
            assert_eq!(
                v.query(HitTestPoint(caret.center())).unwrap().pos.unwrap(),
                DocPos::top_level(v.document().blocks()[0].id(), 0)
            );
        });
    }
    assert_eq!(doc, f.doc(cx));
}

#[gpui::test]
fn wrapped_outline_keeps_all_lines(cx: &mut TestAppContext) {
    let f = Fixture::new(cx);
    cx.simulate_window_resize(f.window, size(px(560.), px(700.)));
    f.input(cx, &"中文 long text ".repeat(15));
    f.keys(cx, "enter");
    f.input(cx, "末");
    f.update(cx, |h, _, c| {
        let v = h.active().view.read(c);
        let blocks = v.document().blocks();
        let first = v.query(RowBounds(blocks[0].id())).unwrap();
        let next = v.query(RowBounds(blocks[1].id())).unwrap();
        assert!(first.size.height >= px(42.) && next.origin.y >= first.bottom());
    });
}

#[gpui::test]
fn slash_in_active_pane(cx: &mut TestAppContext) {
    let f = Fixture::new(cx);
    let mut vt = gpui::VisualTestContext::from_window(f.window, cx);
    cx.simulate_window_resize(f.window, size(px(1150.), px(760.)));
    for i in 0..19 {
        if i > 0 {
            f.keys(cx, "enter");
        }
        f.input(cx, "中文");
    }
    f.keys(cx, "cmd-d");
    let doc = f.doc(cx);
    for _ in 0..2 {
        for i in [0, 18] {
            let block = doc.blocks[i].id;
            f.select(cx, Selection::caret(Point::new(block, 0)));
            f.keys(cx, "/");
            f.draw(cx);
            let menu = vt.debug_bounds("palette").unwrap();
            f.update(cx, |h, _, c| {
                let p = h.active();
                let v = p.view.read(c);
                let port = v.query(SearchViewport).unwrap();
                let line = v.query(RowBounds(p.map.target(block).unwrap())).unwrap();
                assert!(
                    menu.origin.x >= port.origin.x - px(1.)
                        && menu.right() <= port.right() + px(1.)
                );
                assert!(
                    menu.origin.y >= port.origin.y - px(1.)
                        && menu.bottom() <= port.bottom() + px(1.)
                );
                let gap = if i == 0 {
                    menu.origin.y - line.bottom()
                } else {
                    line.origin.y - menu.bottom()
                };
                assert!((gap - px(4.)).abs() < px(2.), "{line:?} {menu:?}");
            });
            f.keys(cx, "escape");
        }
        let side = f.state(cx).0;
        f.keys(cx, "cmd-/ cmd-j");
        assert_ne!(side, f.state(cx).0);
        assert_eq!(f.doc(cx), doc);
    }
}

#[gpui::test]
fn slash_stale_target_cancels(cx: &mut TestAppContext) {
    let f = Fixture::new(cx);
    f.input(cx, "原文");
    f.keys(cx, "cmd-d cmd-/");
    let before = f.doc(cx);
    f.update(cx, |h, _, _| h.side = 0);
    f.keys(cx, "enter");
    assert!(f.update(cx, |h, _, _| h.field.is_none()));
    assert_eq!(before, f.doc(cx));
}

#[gpui::test]
fn stale_search_does_not_follow_same_text(cx: &mut TestAppContext) {
    let f = Fixture::new(cx);
    f.input(cx, "同名正文");
    f.search(cx, "同名");
    let old = f.update(cx, |h, _, _| {
        h.field.as_ref().unwrap().search.as_ref().unwrap().hits[0].clone()
    });
    f.keys(cx, "escape cmd-shift-backspace");
    f.input(cx, "同名正文");
    let now = f.search(cx, "同名");
    assert_ne!(now[0], old.target);
    let before = f.focus_point(cx);
    f.update(cx, |h, _, _| {
        h.field.as_mut().unwrap().search.as_mut().unwrap().hits[0] = old
    });
    f.keys(cx, "enter");
    assert_eq!(before, f.focus_point(cx));
    f.update(cx, |h, _, _| {
        assert!(h.status.contains("unavailable"));
        assert_eq!(
            h.field.as_ref().unwrap().search.as_ref().unwrap().hits[0].target,
            now[0]
        );
    });
    f.keys(cx, "escape");
}

#[gpui::test]
fn responsive_split_retains_views(cx: &mut TestAppContext) {
    let f = Fixture::new(cx);
    let mut vt = gpui::VisualTestContext::from_window(f.window, cx);
    cx.simulate_window_resize(f.window, size(px(1150.), px(760.)));
    let text = (0..1000)
        .map(|i| format!("第{i}块"))
        .collect::<Vec<_>>()
        .join("\n");
    cx.update(|cx| cx.write_to_clipboard(ClipboardItem::new_string(text)));
    f.keys(cx, "cmd-v cmd-d cmd-j");
    f.update(cx, |h, _, c| {
        h.active()
            .view
            .update(c, |v, c| projection::scroll_to(v, 800., c))
    });
    f.draw(cx);
    let capture = |h: &mut Desktop, _: &mut Window, c: &mut Context<Desktop>| {
        h.tabs[h.tab]
            .iter()
            .map(|p| {
                (
                    p.id,
                    h.workspace
                        .session(p.id)
                        .unwrap()
                        .view(p.id)
                        .unwrap()
                        .selection,
                    p.map.anchor(p.view.read(c)),
                )
            })
            .collect::<Vec<_>>()
    };
    let before = f.update(cx, capture);
    cx.simulate_window_resize(f.window, size(px(680.), px(700.)));
    f.draw(cx);
    f.draw(cx);
    assert!(vt.debug_bounds("page-title-0").is_some() && vt.debug_bounds("page-title-1").is_none());
    f.keys(cx, "cmd-j");
    assert!(vt.debug_bounds("page-title-0").is_none() && vt.debug_bounds("page-title-1").is_some());
    f.keys(cx, "cmd-j");
    cx.simulate_window_resize(f.window, size(px(1150.), px(760.)));
    f.draw(cx);
    f.draw(cx);
    assert!(vt.debug_bounds("page-title-0").is_some() && vt.debug_bounds("page-title-1").is_some());
    let after = f.update(cx, capture);
    for ((a, b, start), (x, y, end)) in before.into_iter().zip(after) {
        assert_eq!((a, b), (x, y));
        let ((id, offset), (last, delta)) = (start.unwrap(), end.unwrap());
        assert_eq!(id, last);
        assert!((offset - delta).abs() <= 28.);
    }
}

#[gpui::test]
fn compact_panel_protects_editor(cx: &mut TestAppContext) {
    use repository::Action::*;
    let dir = tempfile::tempdir().unwrap();
    let f = Fixture::new(cx);
    f.update(cx, |h, w, cx| {
        h.repo_evidence = true;
        h.attach(
            dir.path().into(),
            libraline_service::NoteService::create_for(dir.path(), true).unwrap(),
            w,
            cx,
        )
        .unwrap();
    });
    f.input(cx, "仅计数");
    f.op(cx, Op::Task);
    f.op(cx, Op::Evidence(Open));
    assert!(f.update(cx, |h, _, _| h.repository.is_none()));
    f.keys(cx, "cmd-s");
    f.settle(cx);
    f.op(cx, Op::Split);
    let before = f.doc(cx);

    cx.simulate_window_resize(f.window, size(px(680.), px(700.)));
    f.op(cx, Op::Evidence(Open));
    f.draw(cx);
    assert!(f.update(cx, |h, w, _| h.repository.is_some()
        && h.panel_focus.is_focused(w)));
    f.keys(cx, "tab enter cmd-z escape");
    assert!(f.update(cx, |h, _, _| h.repository.is_none()));
    assert!(before == f.doc(cx));
}

#[gpui::test]
fn zoom_deleted_top_returns_to_successor(cx: &mut TestAppContext) {
    let f = Fixture::new(cx);
    let lines = (1..=120)
        .map(|i| format!("Row {i:03}"))
        .collect::<Vec<_>>()
        .join("\n");
    cx.update(|cx| cx.write_to_clipboard(ClipboardItem::new_string(lines)));
    f.keys(cx, "cmd-v");
    assert_eq!(f.state(cx).1.len(), 120);
    f.keys(cx, "cmd-d cmd-j");
    f.update(cx, |h, _, cx| {
        let id = h.active().id;
        let d = h.workspace.session(id).unwrap().doc();
        h.workspace
            .update_view(
                id,
                d.revision,
                Some(Selection::caret(Point::new(d.blocks[72].id, 7))),
                None,
                Default::default(),
            )
            .unwrap();
        h.sync(cx);
    });

    f.draw(cx);
    f.update(cx, |h, _, c| {
        h.active()
            .view
            .update(c, |v, c| projection::scroll_to(v, 1260., c))
    });
    f.draw(cx);
    let top = |h: &mut Desktop, _: &mut Window, c: &mut Context<Desktop>| {
        h.active().map.anchor(h.active().view.read(c)).unwrap().0
    };
    let old = f.update(cx, top);
    let doc = f.doc(cx);
    let i = doc.blocks.iter().position(|b| b.id == old).unwrap();
    assert!(i > 1 && i < 72, "{i}");
    f.keys(cx, "cmd-. cmd-j");
    f.select(cx, Selection::caret(Point::new(old, 0)));
    f.op(cx, Op::Delete);
    assert!(f.doc(cx).block(old).is_err());
    f.select(cx, Selection::caret(Point::new(doc.blocks[0].id, 0)));
    for _ in 0..12 {
        f.keys(cx, "enter");
    }
    f.keys(cx, "cmd-j");
    f.keys(cx, "cmd-,");
    f.draw(cx);
    f.draw(cx);
    let got = f.update(cx, top);
    assert_eq!(got, doc.blocks[i + 1].id);
}

#[gpui::test]
fn today_and_navigation_retain_emergency_lock(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let f = cross_desk(cx, &dir);
    let mut vt = gpui::VisualTestContext::from_window(f.window, cx);
    cx.simulate_window_resize(f.window, size(px(680.), px(700.)));
    f.op(cx, Op::Browse);
    f.keys(cx, "cmd-g down");
    f.input(cx, "合成样本");
    f.keys(cx, "enter");
    f.input(cx, "Approve");
    f.keys(cx, "enter");
    f.op(cx, Op::Daily);
    assert!(f.update(cx, |h, _, _| h.calendar.visible));
    assert!(vt.debug_bounds("Lock all collaboration").is_some());
    f.keys(cx, "cmd-shift-b");
    assert!(vt.debug_bounds("Lock all collaboration ⌃⌘L").is_some());
    f.keys(cx, "ctrl-cmd-l");
    f.draw(cx);
    assert!(f.update(cx, |h, _, _| h.nav.is_none() && !h.has_active_excerpts()));
}

#[gpui::test]
fn ordinary_grant_lock_during_preedit(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let f = Fixture::new(cx);
    f.attach(cx, &dir, true);
    f.input(cx, "Task");
    f.keys(cx, "cmd-enter cmd-s");
    f.settle(cx);
    let d = f.doc(cx);
    let owner = f.update(cx, |h, _, _| {
        assert!(!h.experimental && !h.repo_evidence);
        h.disk.store.clone().unwrap()
    });
    let peer = owner.register_peer().unwrap();
    owner
        .approve(owner.preview(&peer, d.id, d.blocks[0].id).unwrap())
        .unwrap();
    assert!(owner.deliver(&peer, |_, _| ()).is_some());
    f.update(cx, |h, w, cx| {
        h.refresh_agenda().unwrap();
        assert!(h.has_active_excerpts());
        h.active().view.update(cx, |v, cx| {
            v.replace_and_mark_text_in_range(None, "nihao", Some(5..5), w, cx)
        });
    });
    f.draw(cx);
    f.keys(cx, "ctrl-cmd-l");
    assert!(owner.deliver(&peer, |_, _| ()).is_none());
    assert_eq!(f.doc(cx), d);
    f.update(cx, |h, w, cx| {
        assert!(h.active().marked);
        h.active().view.update(cx, |v, cx| {
            assert!(v.focus_handle(cx).is_focused(w));
            assert!(v.marked_text_range(w, cx).is_some());
        })
    });
}

#[test]
fn daily_identity_calendar() {
    for iso in ["0001-01-01", "9999-12-31", "2000-02-29"] {
        let name = format!("Daily · {iso}");
        assert_eq!(daily::title(daily::parse(&name).unwrap()), name);
    }
    for name in [
        "Daily · 0000-01-01",
        "Daily · 10000-01-01",
        "Daily · 1900-02-29",
        "Daily · 2028-2-9",
        "Daily · 2028-02-29 ",
        "2028-02-29",
        "daily · 2028-02-29",
    ] {
        assert_eq!(daily::parse(name), None);
    }
}

#[gpui::test]
fn daily_identity_workspace(cx: &mut TestAppContext) {
    use daily::Page::*;
    let f = Fixture::new(cx);
    let title = "Daily · 2028-02-29";
    let day = daily::parse(title).unwrap();
    let mut previous = None;
    for evidence in [false, true] {
        let dir = tempfile::tempdir().unwrap();
        f.update(cx, |h, w, c| {
            h.daily.enabled = false;
            h.repo_evidence = evidence;
            h.attach(
                dir.path().into(),
                libraline_service::NoteService::create_for(dir.path(), evidence).unwrap(),
                w,
                c,
            )
            .unwrap();
        });
        f.title(cx, title);
        f.input(cx, "保留正文");
        f.keys(cx, "cmd-s");
        f.settle(cx);
        let doc = f.doc(cx);
        let other = tempfile::tempdir().unwrap();
        f.attach(cx, &other, true);
        previous=Some(f.update(cx,|h,w,c|{
            h.daily.enabled=true;
            h.attach(dir.path().into(),libraline_service::NoteService::open_for(dir.path(),evidence).unwrap(),w,c).unwrap();
            let key=h.daily.key(day);
            if let Some(old)=previous {assert_eq!(h.resolve_day(old),Err(Error::Stale));}
            assert_eq!(h.resolve_day(h.daily.key(day.succ_opt().unwrap())),Ok(Empty));
            for _ in 0..2 {assert_eq!(h.resolve_day(key),Ok(One(doc.id)));}
            h.disk.pending.insert(doc.id,doc.id);
            assert_eq!(h.resolve_day(key),Ok(Conflict(vec![doc.id])));
            assert!(h.check_day_link(doc.id).is_err());
            h.disk.pending.clear();
            h.disk.uncertain.insert(doc.id);
            assert!(h.check_day_link(doc.id).is_err());
            h.disk.uncertain.clear();
            h.check_day_link(doc.id).unwrap();
            assert_eq!(h.workspace.documents().count(),1);
            assert_eq!(h.workspace.documents().next().unwrap(),&doc);
            assert!(!h.workspace.session(h.active().id).unwrap().dirty());
            let second=h.workspace.create(format!(" {title} ")).unwrap();
            assert!(matches!(h.resolve_day(key),Ok(Conflict(ids)) if ids.len()==2 && ids.contains(&second)));
            let third=h.workspace.create(" Daily · 2028-03-01").unwrap();
            assert_eq!(h.resolve_day(h.daily.key(day.succ_opt().unwrap())),Ok(Conflict(vec![third])));
            key
        }));
    }
}

#[gpui::test]
fn daily_identity_guard(cx: &mut TestAppContext) {
    let f = Fixture::new(cx);
    let title = "Daily · 2028-02-29";
    f.update(cx, |h, _, _| h.daily.enabled = true);
    f.title(cx, title);
    assert_ne!(f.doc(cx).title, title);
    f.keys(cx, "escape");
    f.title(cx, "2028-02-29");
    assert_eq!(f.doc(cx).title, "2028-02-29");
    f.update(cx, |h, _, _| h.daily.enabled = false);
    f.title(cx, title);
    f.update(cx, |h, _, _| h.daily.enabled = true);
    f.keys(cx, "cmd-r cmd-z");
    assert!(f.update(cx, |h, _, _| h.field.is_none()));
    assert_eq!(f.doc(cx).title, title);
    f.update(cx, |h, _, _| h.daily.enabled = false);
    f.keys(cx, "cmd-z");
    f.update(cx, |h, _, _| h.daily.enabled = true);
    f.keys(cx, "cmd-shift-z");
    assert_eq!(f.doc(cx).title, "2028-02-29");
}

#[gpui::test]
fn daily_identity_restore_and_preview(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let out = tempfile::tempdir().unwrap();
    let restored = tempfile::tempdir().unwrap();
    let f = Fixture::new(cx);
    f.attach(cx, &dir, true);
    let title = "Daily · 2028-02-29";
    f.title(cx, title);
    f.input(cx, "原文");
    f.keys(cx, "cmd-s");
    f.settle(cx);
    let doc = f.doc(cx);
    let day = daily::parse(title).unwrap();
    let (store, key) = f.update(cx, |h, _, _| {
        h.daily.enabled = true;
        (h.disk.store.clone().unwrap(), h.daily.key(day))
    });
    let archive = store.backup(out.path()).unwrap();
    libraline_service::NoteService::restore_backup(&archive, restored.path()).unwrap();
    f.attach(cx, &restored, false);
    f.update(cx, |h, _, _| {
        assert_eq!(h.resolve_day(key), Err(Error::Stale));
        assert_eq!(
            h.resolve_day(h.daily.key(day)),
            Ok(daily::Page::One(doc.id))
        );
    });
    f.op(cx, Op::New);
    let from = f.doc(cx);
    f.search(cx, title);
    f.keys(cx, "enter");
    assert_eq!(f.doc(cx), doc);
    f.op(cx, Op::Back);
    assert_eq!(f.doc(cx), from);
    f.input(cx, "[[Daily · 2028-02-29");
    let original = f.doc(cx);
    f.update(cx, |h, _, _| {
        h.disk.uncertain.insert(doc.id);
    });
    f.op(cx, Op::Choose(0));
    assert_eq!(f.doc(cx), original);
    assert_eq!(
        store.snapshot().unwrap(),
        f.update(cx, |h, _, _| h
            .disk
            .store
            .as_ref()
            .unwrap()
            .snapshot()
            .unwrap())
    );
}

#[gpui::test]
fn daily_title_only_publishes_changes(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let f = Fixture::new(cx);
    f.update(cx, |h, w, c| {
        assert!(h.last_title.ends_with(" — LibraLine"));
        h.daily.enabled = true;
        h.start_calendar(w, c);
        h.sync_title(|title| assert_eq!(title, "Today — LibraLine"));
        assert_eq!(h.last_title, "Today — LibraLine");
    });
    f.attach(cx, &dir, true);
    f.draw(cx);
    f.update(cx, |h, _, _| {
        let daily = format!("Daily Notes · {} — LibraLine", h.daily.current.unwrap().1);
        assert_eq!(h.last_title, daily);
        for _ in 0..400 {
            h.sync_title(|_| panic!("unchanged title"));
        }
        h.daily.composing = true;
        h.sync_title(|_| panic!("composition should not update the window title"));
        assert_eq!(h.last_title, daily);
        h.daily.composing = false;
        h.sync_title(|title| assert_eq!(title, daily));
        assert_eq!(h.last_title, daily);
    });
}

#[gpui::test]
fn daily_home_empty_and_navigation(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let f = Fixture::new(cx);
    f.update(cx, |h, w, c| {
        h.daily.enabled = true;
        h.start_calendar(w, c);
        assert!(!h.diary_available() && h.calendar.visible && h.daily.current.is_none());
    });
    f.attach(cx, &dir, true);
    let initial = f.doc(cx);
    let history = f.update(cx, |h, w, c| {
        assert!(
            h.daily
                .blank
                .as_ref()
                .unwrap()
                .read(c)
                .focus_handle(c)
                .is_focused(w)
        );
        assert!(!h.calendar.visible);
        assert_eq!(
            h.resolve_day(h.daily.current.unwrap()),
            Ok(daily::Page::Empty)
        );
        h.workspace.session(h.active().id).unwrap().history()
    });

    f.keys(cx, "cmd-o");
    cx.simulate_path_prompt_response(|_| None);
    f.settle(cx);
    for _ in 0..3 {
        assert!(f.update(cx, |h, _, _| h.daily.current.is_some()));
        f.keys(cx, "cmd-shift-b up enter");
        assert!(f.update(cx, |h, _, _| h.calendar.visible
            && h.daily.current.is_none()));
        f.keys(cx, "cmd-shift-b down enter");
        assert!(f.update(cx, |h, _, _| h.daily.current.is_some()));
        f.keys(cx, "escape /");
        f.input(cx, "daily");
        f.keys(cx, "enter");
    }
    f.update(cx, |h, _, _| {
        assert!(h.daily.current.is_some() && h.pristine());
        assert_eq!(h.workspace.documents().count(), 1);
        assert_eq!(
            h.workspace.session(h.active().id).unwrap().history(),
            history
        );
        assert_eq!(h.disk.store.as_ref().unwrap().targets().unwrap().len(), 0);
        assert!(h.disk.confirm.is_none());
    });
    assert_eq!(f.doc(cx), initial);
}

#[gpui::test]
fn daily_home_existing_and_switch(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let other = tempfile::tempdir().unwrap();
    let f = Fixture::new(cx);
    f.attach(cx, &dir, true);
    f.input(cx, "普通页");
    f.keys(cx, "cmd-s");
    f.settle(cx);
    f.update(cx, |h, _, _| h.daily.enabled = true);
    f.attach(cx, &other, true);
    f.attach(cx, &dir, false);
    f.update(cx, |h, _, _| {
        assert_eq!(
            h.resolve_day(h.daily.current.unwrap()),
            Ok(daily::Page::Empty)
        )
    });
    f.keys(cx, "escape cmd-n");
    f.update(cx, |h, _, _| h.daily.enabled = false);
    f.title(cx, &daily::title(chrono::Local::now().date_naive()));
    f.input(cx, "旧日记");
    f.keys(cx, "cmd-s");
    f.settle(cx);
    let doc = f.doc(cx);
    f.attach(cx, &other, false);
    f.update(cx, |h, _, _| h.daily.enabled = true);
    f.attach(cx, &dir, false);
    f.update(cx, |h, _, _| {
        assert_eq!(
            h.resolve_day(h.daily.current.unwrap()),
            Ok(daily::Page::One(doc.id))
        );
        assert_eq!(
            h.workspace.documents().find(|d| d.id == doc.id).unwrap(),
            &doc
        );
    });
    f.keys(cx, "escape cmd-d");
    let before = f.update(cx, |h, _, _| h.active().id);
    f.op(cx, Op::Diary);
    f.keys(cx, "cmd-o");
    cx.simulate_path_prompt_response(|_| None);
    f.settle(cx);
    f.keys(cx, "escape");
    assert_eq!(before, f.update(cx, |h, _, _| h.active().id));
    f.update(cx, |h, _, _| h.daily.enabled = false);
    f.attach(cx, &other, false);
    assert!(f.update(cx, |h, _, _| h.daily.current.is_none()
        && !h.diary_available()));
}

impl Fixture {
    fn daily_open(&self, cx: &mut TestAppContext, day: chrono::NaiveDate) {
        self.update(cx, |h, w, c| {
            h.open_day(h.daily.key(day), w, c).unwrap();
            h.sync(c);
            h.focus(w, c);
        });
    }
    fn diary(cx: &mut TestAppContext) -> (Self, tempfile::TempDir) {
        let dir = tempfile::tempdir().unwrap();
        let f = Self::new(cx);
        f.update(cx, |h, _, _| h.daily.enabled = true);
        f.attach(cx, &dir, true);
        (f, dir)
    }
}

#[gpui::test]
fn daily_draft_composition(cx: &mut TestAppContext) {
    let (f, _dir) = Fixture::diary(cx);
    let before = f.doc(cx);
    for commit in ["", "你好"] {
        let blank = f.update(cx, |h, _, _| h.daily.blank.clone().unwrap());
        f.update(cx, |_, w, c| {
            blank.update(c, |v, c| {
                v.replace_and_mark_text_in_range(None, "nihao", Some(5..5), w, c)
            })
        });
        assert!(f.update(cx, |h, _, _| h.daily.composing));
        f.op(cx, Op::Daily);
        assert_eq!(f.doc(cx), before);
        f.update(cx, |_, w, c| {
            blank.update(c, |v, c| v.replace_text_in_range(None, commit, w, c))
        });
        if commit.is_empty() {
            assert!(f.update(cx, |h, _, _| h.pristine()
                && h.daily.blank.is_some()
                && !h.daily.composing));
            f.input(cx, "/");
            f.keys(cx, "escape");
            assert_eq!(f.doc(cx), before);
        }
    }
    assert_eq!(f.state(cx).1, ["你好"]);
    let id = f.doc(cx).id;
    assert!(f.update(cx, |h, _, _| h.tabs.len() == 1
        && h.daily.bound == Some(id)
        && !h.pristine()));
    f.keys(cx, "cmd-d end");
    f.input(cx, "！");
    f.keys(cx, "cmd-j cmd-z");
    assert_eq!(f.state(cx).1, ["你好"]);
    f.op(cx, Op::Diary);
    assert_eq!(f.doc(cx).id, id);
    f.keys(cx, "cmd-shift-z");
    assert_eq!(f.state(cx).1, ["你好！"]);
}

#[gpui::test]
fn daily_draft_first_actions(cx: &mut TestAppContext) {
    for op in [
        "paste", "slash", "save", "enter", "literal", "proposal", "decision", "task",
    ] {
        let (f, _dir) = Fixture::diary(cx);
        match op {
            "proposal" | "decision" | "task" => {
                f.keys(cx, "/");
                f.input(cx, op);
                f.keys(cx, "enter");
                let kind = match op {
                    "proposal" => Kind::Proposal,
                    "decision" => Kind::Decision,
                    _ => Kind::Task { done: false },
                };
                let d = f.doc(cx);
                assert_eq!(d.blocks[0].content.kind, kind);
                assert_eq!(d.revision, 2);
            }
            "paste" => {
                cx.update(|c| c.write_to_clipboard(ClipboardItem::new_string("甲\n乙".into())));
                f.keys(cx, "cmd-v");
                assert_eq!(f.state(cx).1, ["甲", "乙"]);
            }
            "slash" => {
                f.keys(cx, "/");
                f.input(cx, "h2");
                f.keys(cx, "enter");
                assert_eq!(f.doc(cx).blocks[0].content.style, libraline_core::Style::H2);
            }
            "save" => {
                f.keys(cx, "cmd-s cmd-s");
                f.settle(cx);
                assert!(!f.dirty(cx));
                assert_eq!(f.state(cx).1, [""]);
            }
            "enter" => {
                f.keys(cx, "enter");
                assert_eq!(f.state(cx).1, ["", ""]);
            }
            _ => {
                f.keys(cx, "/ /");
                assert_eq!(f.state(cx).1, ["/"]);
            }
        }
        let d = f.doc(cx);
        assert_eq!(d.title, daily::title(chrono::Local::now().date_naive()));
        assert!(f.update(cx, |h, _, _| h.workspace.documents().count() == 1
            && h.daily.bound == Some(d.id)));
    }
}

#[gpui::test]
fn daily_draft_independent_save(cx: &mut TestAppContext) {
    let (f, dir) = Fixture::diary(cx);
    let day = f.update(cx, |h, _, _| h.daily.current.unwrap().1);
    f.input(cx, "今天");
    let today = f.doc(cx);
    f.daily_open(cx, day.pred_opt().unwrap());
    f.input(cx, "昨天");
    let yesterday = f.doc(cx);
    f.keys(cx, "cmd-s");
    f.input(cx, "另改");
    f.settle(cx);
    assert!(f.dirty(cx));
    f.keys(cx, "cmd-o");
    assert!(f.update(cx, |h, _, _| h.disk.confirm.is_some()));
    f.keys(cx, "escape");
    assert_eq!(f.state(cx).1, ["昨天另改"]);
    f.daily_open(cx, day);
    assert_eq!(f.doc(cx), today);
    assert!(f.dirty(cx));
    f.update(cx, |h, _, _| {
        let snapshot = h
            .disk
            .store
            .as_ref()
            .unwrap()
            .snapshot()
            .unwrap()
            .hydrate()
            .unwrap();
        assert_eq!(snapshot.documents().collect::<Vec<_>>(), [&yesterday]);
    });
    f.keys(cx, "cmd-s");
    f.settle(cx);
    f.daily_open(cx, day.pred_opt().unwrap());
    f.keys(cx, "cmd-shift-backspace cmd-s");
    f.settle(cx);
    assert_eq!(f.doc(cx).id, yesterday.id);
    let other = tempfile::tempdir().unwrap();
    f.update(cx, |h, _, _| h.daily.enabled = false);
    f.attach(cx, &other, true);
    f.attach(cx, &dir, false);
    f.update(cx, |h, _, _| {
        assert!(h.daily.current.is_none());
        assert!(h.workspace.documents().any(|d| *d == today));
        assert!(
            h.workspace
                .documents()
                .any(|d| d.id == yesterday.id && d.blocks.is_empty())
        );
    });
}

#[gpui::test]
fn daily_draft_preserves_cleared_source(cx: &mut TestAppContext) {
    let (f, _dir) = Fixture::diary(cx);
    f.keys(cx, "escape");
    f.input(cx, "原");
    f.keys(cx, "backspace");
    let old = f.doc(cx);
    assert!(old.blocks[0].content.body.is_empty());
    f.op(cx, Op::Diary);
    f.input(cx, "首笔");
    assert!(f.update(cx, |h, _, _| h.tabs.len() == 2
        && h.workspace.documents().any(|d| d == &old)));
    f.keys(cx, "cmd-s");
    f.settle(cx);
    f.keys(cx, "cmd-o");
    assert!(f.update(cx, |h, _, _| h.disk.confirm.is_some()));
    f.keys(cx, "escape escape");
    assert_eq!(f.doc(cx), old);
}

#[gpui::test]
fn daily_draft_deferred_forms(cx: &mut TestAppContext) {
    for op in [Op::Link, Op::Source, Op::Formula] {
        let (f, _dir) = Fixture::diary(cx);
        let before = f.doc(cx);
        if matches!(op, Op::Link) {
            f.keys(cx, "cmd-k enter");
        } else {
            f.op(cx, op)
        }
        assert!(f.update(cx, |h, _, _| h.daily.form.is_some()));
        f.keys(cx, "escape");
        assert_eq!(f.doc(cx), before);
        assert!(f.update(cx, |h, _, _| h.pristine()
            && h.daily.blank.is_some()
            && h.field.is_none()));
        f.op(cx, op);
        f.input(
            cx,
            match op {
                Op::Link => "网址 | https://example.org",
                Op::Source => "网页 | 来源 | 位置",
                _ => "x^2",
            },
        );
        f.keys(cx, "enter");
        let d = f.doc(cx);
        assert_ne!(d.id, before.id);
        assert_eq!(d.revision, 1);
        assert!(f.update(cx, |h, _, _| h.daily.bound == Some(d.id)
            && h.field.is_none()));
    }
}

#[gpui::test]
fn daily_draft_conflict_blocks_hidden_commands(cx: &mut TestAppContext) {
    let (f, _dir) = Fixture::diary(cx);
    f.input(cx, "原件");
    let original = f.doc(cx);
    f.keys(cx, "cmd-n");
    f.input(cx, "后台");
    let hidden = f.doc(cx);
    f.update(cx, |h, _, _| {
        h.disk.uncertain.insert(original.id);
    });
    f.op(cx, Op::Diary);
    assert!(f.update(cx, |h, _, _| h.daily.unbound()
        && h.daily.blank.is_none()
        && !h.can_slash()));
    f.keys(cx, "/ / cmd-/ /");
    f.op(cx, Op::Commands { typed_slash: true });
    assert!(f.update(cx, |h, _, _| h.field.is_none()));
    f.op(cx, Op::InsertTrigger("/"));
    assert_eq!(f.doc(cx), hidden);
    assert!(f.update(cx, |h, _, _| {
        h.workspace.documents().any(|d| d == &original)
    }));
}

impl Fixture {
    fn tick(&self, cx: &mut TestAppContext, instant: &str, west: i32) {
        self.update(cx, |h, w, c| {
            h.tick_day(
                instant.parse().unwrap(),
                &chrono::FixedOffset::west_opt(west * 3600).unwrap(),
                w,
                c,
            )
        });
    }
}
#[gpui::test]
fn daily_rollover_calendar(cx: &mut TestAppContext) {
    let (f, _dir) = Fixture::diary(cx);
    // US Eastern offsets at the 2028 spring and autumn civil-day boundaries.
    for (utc, west, expected) in [
        ("2027-12-31T23:59:59Z", 0, "2027-12-31"),
        ("2028-01-01T00:00:00Z", 0, "2028-01-01"),
        ("2028-02-28T23:59:59Z", 0, "2028-02-28"),
        ("2028-02-29T00:00:00Z", 0, "2028-02-29"),
        ("2028-03-03T00:00:00Z", 0, "2028-03-03"),
        ("2028-03-03T00:00:00Z", 5, "2028-03-02"),
        ("2028-03-12T05:00:00Z", 5, "2028-03-12"),
        ("2028-03-13T03:59:59Z", 4, "2028-03-12"),
        ("2028-03-13T04:00:00Z", 4, "2028-03-13"),
        ("2028-11-05T04:00:00Z", 4, "2028-11-05"),
        ("2028-11-06T04:59:59Z", 5, "2028-11-05"),
        ("2028-11-06T05:00:00Z", 5, "2028-11-06"),
    ] {
        f.tick(cx, utc, west);
        let view = f.update(cx, |h, _, _| {
            assert_eq!(h.calendar.today.to_string(), expected);
            assert_eq!(h.daily.current, Some(h.daily.key(h.calendar.today)));
            assert!(h.pristine());
            h.daily.blank.clone()
        });
        f.tick(cx, utc, west);
        assert!(f.update(cx, |h, _, _| h.daily.blank == view));
    }
}

#[gpui::test]
fn daily_rollover_target(cx: &mut TestAppContext) {
    let (f, _dir) = Fixture::diary(cx);
    f.tick(cx, "2028-02-29T23:59:59Z", 0);
    let view = f.update(cx, |h, _, _| h.daily.blank.clone().unwrap());
    f.update(cx, |_, w, c| {
        view.update(c, |v, c| {
            v.replace_and_mark_text_in_range(None, "ni", Some(2..2), w, c)
        })
    });
    f.tick(cx, "2028-03-01T00:00:01Z", 0);
    assert!(f.update(cx, |h, _, _| h.daily.composing
        && h.daily.blank.as_ref() == Some(&view)));
    f.update(cx, |_, w, c| {
        view.update(c, |v, c| v.replace_text_in_range(None, "你", w, c))
    });
    let original = f.doc(cx);
    assert_eq!(original.title, "Daily · 2028-02-29");
    f.keys(cx, "cmd-s");
    f.tick(cx, "2028-03-04T00:00:00Z", 0);
    f.settle(cx);
    assert_eq!(f.doc(cx), original);
    let day = f.update(cx, |h, _, _| h.calendar.today);
    f.daily_open(cx, day);
    f.keys(cx, "/");
    f.tick(cx, "2028-03-05T00:00:00Z", 0);
    f.input(cx, "task");
    f.keys(cx, "enter");
    assert_eq!(f.doc(cx).title, "Daily · 2028-03-04");
    f.tick(cx, "2028-03-05T00:00:00Z", 5);
    assert_eq!(f.doc(cx).title, "Daily · 2028-03-04");
    f.daily_open(cx, day.succ_opt().unwrap());
    f.update(cx, |h, _, _| h.daily.engaged = true);
    f.tick(cx, "2028-03-06T00:00:00Z", 0);
    cx.update(|c| c.write_to_clipboard(ClipboardItem::new_string("贴入".into())));
    f.keys(cx, "cmd-v");
    assert_eq!(f.doc(cx).title, "Daily · 2028-03-05");
    assert_eq!(f.state(cx).1, ["贴入"]);
    f.op(cx, Op::Diary);
    assert!(f.update(cx, |h, _, _| h.daily.current.unwrap().1
        == chrono::Local::now().date_naive()));
}

#[gpui::test]
fn daily_rollover_timer_and_workspaces(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let second = tempfile::tempdir().unwrap();
    let f = Fixture::new(cx);
    f.update(cx, |h, w, c| {
        h.daily.enabled = true;
        h.start_calendar(w, c);
    });
    f.attach(cx, &dir, true);
    f.tick(cx, "2001-12-31T23:59:59Z", 0);
    cx.background_executor
        .advance_clock(std::time::Duration::from_secs(5));
    cx.run_until_parked();
    let key = f.update(cx, |h, _, _| {
        let key = h.daily.current.unwrap();
        assert_eq!(key.1, chrono::Local::now().date_naive());
        key
    });
    f.input(cx, "工作区甲");
    f.keys(cx, "cmd-enter cmd-s");
    f.settle(cx);
    f.op(cx, Op::Schedule);
    f.input(cx, "2028-02-29");
    f.keys(cx, "enter");
    let first = f.doc(cx);
    let dates = f.update(cx, |h, _, _| {
        h.disk
            .store
            .as_ref()
            .unwrap()
            .history(None)
            .unwrap()
            .access
            .dates
            .clone()
    });
    assert_eq!(dates.len(), 1);
    f.tick(cx, "2028-02-29T23:59:59Z", 0);
    f.tick(cx, "2028-03-01T00:00:00Z", 0);
    assert_eq!(f.doc(cx), first);
    assert_eq!(
        dates,
        f.update(cx, |h, _, _| h
            .disk
            .store
            .as_ref()
            .unwrap()
            .history(None)
            .unwrap()
            .access
            .dates
            .clone())
    );
    f.attach(cx, &second, true);
    assert!(f.update(cx, |h, _, _| h.resolve_day(key) == Err(Error::Stale)));
    f.input(cx, "工作区乙");
    let next = f.doc(cx);
    assert_ne!(next.id, first.id);
    assert_eq!(next.title, first.title);
    f.keys(cx, "cmd-s");
    f.settle(cx);
    f.attach(cx, &dir, false);
    assert_eq!(f.doc(cx), first);
}

#[gpui::test]
fn daily_rollover_keeps_panels(cx: &mut TestAppContext) {
    let (f, _dir) = Fixture::diary(cx);
    for panel in 0..3 {
        f.update(cx, |h, w, c| {
            let d = h.workspace.session(h.active().id).unwrap().doc();
            let (doc, block) = (d.id, d.blocks[0].id);
            let key = h.daily.current.unwrap();
            match panel {
                0 => h.board.task = Some((doc, block)),
                1 => h.board.memory = Some(doc),
                _ => h.calendar.visible = true,
            }
            let next = h
                .calendar
                .today
                .succ_opt()
                .unwrap()
                .and_hms_opt(0, 0, 1)
                .unwrap()
                .and_utc();
            h.tick_day(next, &chrono::Utc, w, c);
            assert_eq!(h.daily.current, Some(key));
            match panel {
                0 => assert_eq!(h.board.task.take(), Some((doc, block))),
                1 => assert_eq!(h.board.memory.take(), Some(doc)),
                _ => assert!(std::mem::take(&mut h.calendar.visible)),
            }
            h.open_day(h.daily.key(h.calendar.today), w, c).unwrap();
            h.focus(w, c);
        });
    }
}

impl Fixture {
    fn stream_sample(
        cx: &mut TestAppContext,
        n: usize,
        stride: i64,
        long: bool,
    ) -> (Self, tempfile::TempDir, chrono::NaiveDate) {
        let (f, dir) = Self::diary(cx);
        cx.simulate_window_resize(f.window, size(px(1150.), px(760.)));
        f.input(cx, "today");
        let day = f.update(cx, |h, w, c| {
            let day = h.calendar.today;
            for i in 1..n {
                let d = day - chrono::Duration::days(i as i64 * stride);
                let doc = h.workspace.create(daily::title(d)).unwrap();
                let id = h.workspace.open(doc).unwrap();
                let count = if long && i == 2 {
                    1000
                } else if n > 100 {
                    10
                } else {
                    1
                };
                h.workspace
                    .edit(
                        id,
                        0,
                        (0..count)
                            .map(|index| {
                                Edit::Insert(
                                    Slot {
                                        parent: None,
                                        index,
                                    },
                                    Content::from(format!("block{index} 日记{i} 🙂").as_str()),
                                )
                            })
                            .collect(),
                    )
                    .unwrap();
                let p = h.pane(doc, w, c).unwrap();
                h.workspace
                    .close(id, libraline_core::Close::IfClean)
                    .unwrap();
                h.tabs.push(vec![p]);
            }
            day
        });
        for _ in 0..3 {
            f.draw(cx);
        }
        (f, dir, day)
    }
}
#[gpui::test]
fn daily_stream_click_scroll_and_save(cx: &mut TestAppContext) {
    let (f, _dir, day) = Fixture::stream_sample(cx, 30, 37, false);
    let mut v = gpui::VisualTestContext::from_window(f.window, cx);
    let older = day - chrono::Duration::days(37);
    let second = &*format!("daily-{older}").leak();
    let b = v.debug_bounds(second).unwrap();
    let before = f.doc(cx);
    v.simulate_click(b.origin + gpui::point(px(43.), px(10.)), Default::default());
    f.draw(cx);
    assert_eq!(f.doc(cx).title, daily::title(older));
    f.input(cx, "X");
    let saved = f.doc(cx);
    assert!(
        saved.blocks[0].content.body.plain().starts_with("blX"),
        "{:?}",
        f.state(cx)
    );
    let port = v.debug_bounds("daily-stream").unwrap();
    v.simulate_event(gpui::ScrollEvent {
        position: b.center(),
        delta: gpui::ScrollDelta::Pixels(gpui::point(px(0.), px(-70.))),
        ..Default::default()
    });
    f.draw(cx);
    let next = v.debug_bounds(second).unwrap();
    assert!(
        (f32::from(b.origin.y - next.origin.y) - 70.).abs() <= 2.,
        "{b:?} {next:?}"
    );
    v.simulate_event(gpui::ScrollEvent {
        position: port.center(),
        delta: gpui::ScrollDelta::Lines(gpui::point(0., -80.)),
        ..Default::default()
    });
    f.draw(cx);
    assert!(f.update(cx, |h, w, _| h.daily.flow.borrow().hidden
        && h.calendar.focus.is_focused(w)));
    assert!(v.debug_bounds("Return to cursor").is_some());
    f.keys(cx, "a cmd-v cmd-z cmd-s");
    f.settle(cx);
    assert_eq!(f.doc(cx), saved);
    assert!(!f.dirty(cx));
    f.update(cx, |h, _, _| {
        assert!(h.workspace.documents().any(|d| *d == before))
    });
    let resume = v.debug_bounds("Return to cursor").unwrap().center();
    v.simulate_click(resume, Default::default());
    f.draw(cx);
    assert!(v.debug_bounds("Return to cursor").is_none());
    assert!(!f.update(cx, |h, _, _| h.daily.flow.borrow().hidden));
    f.keys(cx, "cmd-z");
    assert!(f.state(cx).1[0].starts_with("block0"));
}

#[gpui::test]
fn daily_stream_long(cx: &mut TestAppContext) {
    let (f, _dir, day) = Fixture::stream_sample(cx, 6, 1, true);
    let mut v = gpui::VisualTestContext::from_window(f.window, cx);
    let port = v.debug_bounds("daily-stream").unwrap();
    let long = format!("daily-{}", day - chrono::Duration::days(2));
    let after = format!("daily-{}", day - chrono::Duration::days(3));
    for _ in 0..12 {
        v.simulate_event(gpui::ScrollEvent {
            position: port.center(),
            delta: gpui::ScrollDelta::Pixels(gpui::point(px(0.), px(-450.))),
            ..Default::default()
        });
        f.draw(cx);
    }
    assert!(
        v.debug_bounds(long.leak())
            .unwrap()
            .contains(&port.center())
    );
    v.simulate_click(port.center(), Default::default());
    f.draw(cx);
    assert_eq!(f.doc(cx).blocks.len(), 1000);
    f.input(cx, "目标");
    let n = f
        .state(cx)
        .1
        .iter()
        .position(|s| s.contains("目标"))
        .unwrap();
    assert!((140..230).contains(&n), "{n}");
    for _ in 0..55 {
        f.keys(cx, "pagedown");
    }
    assert!(v.debug_bounds(after.leak()).is_some());
    assert_eq!(f.doc(cx).blocks.len(), 1000);
    for _ in 0..60 {
        f.keys(cx, "pageup");
    }
    assert!(v.debug_bounds(format!("daily-{day}").leak()).is_some());
}

#[gpui::test]
fn daily_stream_ime_and_boundaries(cx: &mut TestAppContext) {
    let (f, _dir, day) = Fixture::stream_sample(cx, 30, 1, false);
    let others = |h: &mut Desktop, _: &mut Window, _: &mut Context<Desktop>| {
        h.workspace
            .documents()
            .filter(|d| d.title != daily::title(day))
            .cloned()
            .collect::<Vec<_>>()
    };
    let before = f.update(cx, others);
    f.keys(cx, "home backspace cmd-a");
    f.input(cx, "替");
    f.keys(cx, "cmd-z");
    assert_eq!(f.state(cx).1, ["today"]);
    f.keys(cx, "end");
    let view = f.update(cx, |h, w, c| {
        let v = h.active().view.clone();
        v.update(c, |v, c| {
            v.replace_and_mark_text_in_range(None, "ni", Some(2..2), w, c)
        });
        v
    });
    f.update(cx, |h, _, c| h.scroll_days(3500., c));
    f.update(cx, |h, w, c| {
        assert!(h.active().marked && h.daily.flow.borrow().hidden);
        assert!(view.read(c).focus_handle(c).is_focused(w));
        view.update(c, |v, c| v.replace_text_in_range(None, "你", w, c));
    });
    assert_eq!(f.state(cx).1, ["today你"]);
    assert_eq!(f.update(cx, others), before);
}

#[gpui::test]
fn daily_stream_density(cx: &mut TestAppContext) {
    let (f, _dir, day) = Fixture::stream_sample(cx, 365, 1, false);
    for (width, height) in [(680., 700.), (1150., 760.), (1745., 987.)] {
        cx.simulate_window_resize(f.window, size(px(width), px(height)));
        f.draw(cx);
        let mut counts = vec![];
        for i in 0..10 {
            for delta in [1e6, -1e6] {
                f.update(cx, |h, _, c| h.scroll_days(delta, c));
                f.draw(cx);
                let (top, mounted, offset) = f.update(cx, |h, _, _| {
                    let a = h.daily.flow.borrow();
                    assert_eq!(h.tabs.iter().flatten().count(), 365);
                    assert!(a.mounted <= 20);
                    (a.top.unwrap(), a.mounted, a.offset)
                });
                assert_eq!(
                    top,
                    if delta > 0. {
                        day - chrono::Duration::days(364)
                    } else {
                        day
                    }
                );
                if delta < 0. {
                    assert!(offset.abs() <= 2.);
                    if i == 1 || i == 9 {
                        counts.push(mounted)
                    }
                }
            }
        }
        assert_eq!(counts[0], counts[1]);
        eprintln!("daily stream {width} mounts {counts:?}");
    }
}

#[gpui::test]
fn daily_stream_anchor_and_drag(cx: &mut TestAppContext) {
    use gpui::MouseButton::Left;
    let (f, _dir, day) = Fixture::stream_sample(cx, 6, 1, true);
    let mut v = gpui::VisualTestContext::from_window(f.window, cx);
    let pos = v
        .debug_bounds(format!("daily-{day}").leak())
        .unwrap()
        .origin
        + gpui::point(px(32.), px(10.));
    let below = pos + gpui::point(px(10.), px(168.));
    let neighbour = f.update(cx, |h, _, _| {
        h.workspace.session(h.tabs[1][0].id).unwrap().doc().clone()
    });
    v.simulate_mouse_down(pos, Left, Default::default());
    v.simulate_mouse_move(below, Left, Default::default());
    v.simulate_mouse_up(below, Left, Default::default());
    f.draw(cx);
    f.input(cx, "A");
    assert_eq!(f.doc(cx).title, daily::title(day));
    assert_eq!(
        neighbour,
        f.update(cx, |h, _, _| h
            .workspace
            .session(h.tabs[1][0].id)
            .unwrap()
            .doc()
            .clone())
    );
    f.daily_open(cx, day - chrono::Duration::days(2));
    f.update(cx, |h, _, c| h.scroll_days(650., c));
    f.draw(cx);
    let block = f.doc(cx).blocks[22].id;
    let capture = |h: &mut Desktop, _: &mut Window, c: &mut Context<Desktop>| {
        let p = h.active();
        p.view
            .read(c)
            .query(RowBounds(p.map.target(block).unwrap()))
            .unwrap()
            .origin
            .y
    };
    let before = f.update(cx, capture);
    f.update(cx, |h, _, c| {
        let v = h.active().id;
        let d = h.workspace.session(v).unwrap().doc();
        h.workspace
            .edit(
                v,
                d.revision,
                vec![Edit::Insert(
                    Slot::default(),
                    Content::from("插入高行".repeat(180).as_str()),
                )],
            )
            .unwrap();
        h.sync(c);
    });
    for _ in 0..5 {
        f.draw(cx);
    }
    let after = f.update(cx, capture);
    assert!(
        f32::from(after - before).abs() <= 28.,
        "{before:?} {after:?}"
    );
}

#[gpui::test]
fn daily_stream_keyboard_follow(cx: &mut TestAppContext) {
    let (f, _dir, day) = Fixture::stream_sample(cx, 6, 1, true);
    f.daily_open(cx, day - chrono::Duration::days(2));
    let mut v = gpui::VisualTestContext::from_window(f.window, cx);
    let port = v.debug_bounds("daily-stream").unwrap();
    f.keys(cx, "home");
    for _ in 0..46 {
        f.keys(cx, "enter");
    }
    for _ in 0..3 {
        f.draw(cx);
    }
    let position = |h: &mut Desktop, _: &mut Window, c: &mut Context<Desktop>| {
        h.active().view.read(c).query(NativeCaret).unwrap().center()
    };
    let pos = f.update(cx, position);
    assert!(port.contains(&pos), "{pos:?} outside {port:?}");
    f.input(cx, "屏");
    f.keys(cx, "pageup pageup");
    f.op(cx, Op::JumpFocus);
    for _ in 0..3 {
        f.draw(cx);
    }
    assert!(port.contains(&f.update(cx, position)));
    f.input(cx, "内");
    assert!(f.state(cx).1.iter().any(|s| s.contains("屏内")));
}

#[gpui::test]
fn daily_stream_conflict_neighbours(cx: &mut TestAppContext) {
    let (f, _dir, today) = Fixture::stream_sample(cx, 8, 1, false);
    let original = f.doc(cx);
    let older = today - chrono::Duration::days(2);
    let conflict = f.update(cx, |h, w, c| {
        h.disk.uncertain.insert(original.id);
        let id = h
            .workspace
            .create(format!(" {} ", daily::title(older)))
            .unwrap();
        let pane = h.pane(id, w, c).unwrap();
        h.tabs.push(vec![pane]);
        h.open_diary(w, c).unwrap();
        h.focus(w, c);
        id
    });
    let mut v = gpui::VisualTestContext::from_window(f.window, cx);
    let yesterday = today.pred_opt().unwrap();
    let b = v.debug_bounds(format!("daily-{yesterday}").leak()).unwrap();
    v.simulate_click(b.origin + gpui::point(px(42.), px(10.)), Default::default());
    f.draw(cx);
    assert_eq!(f.doc(cx).title, daily::title(yesterday));
    f.input(cx, "旧");
    assert!(f.state(cx).1[0].contains("旧"));
    let key = f.update(cx, |h, _, _| h.daily.key(older));
    f.update(cx, |h, _, c| h.scroll_days(3000., c));
    assert!(f.update(cx, |h, _, _| h.daily.flow.borrow().hidden));
    f.op(cx, Op::Delegate(delegation::Choice::Lock));
    assert!(f.update(cx, |h, _, _| h.status.contains("Disabled")
        || h.status.contains("Frozen")));
    f.op(cx, Op::Original(key, conflict));
    assert_eq!(f.doc(cx).id, conflict);
    assert!(f.update(cx, |h, _, _| {
        h.workspace.documents().any(|d| d == &original)
    }));
}
use gpui_rich::gpui::view::CaretBounds as NativeCaret;

#[gpui::test]
fn daily_stream_offscreen_navigation(cx: &mut TestAppContext) {
    let (f, _dir, day) = Fixture::stream_sample(cx, 30, 1, false);
    let today = f.doc(cx);
    for op in [Op::Daily, Op::Show(0)] {
        f.daily_open(cx, day);
        f.update(cx, |h, _, c| h.scroll_days(3500., c));
        assert!(f.update(cx, |h, _, _| h.daily.flow.borrow().hidden));
        f.op(cx, op);
        assert!(f.update(cx, |h, _, _| h.daily.current.is_none()
            && h.calendar.visible == matches!(op, Op::Daily)));
        assert_eq!(f.doc(cx), today);
    }
}

#[gpui::test]
fn daily_navigation_picker(cx: &mut TestAppContext) {
    let (f, _dir) = Fixture::diary(cx);
    let initial = f.doc(cx);
    f.keys(cx, "/");
    f.input(cx, "Go to date");
    f.keys(cx, "enter");
    assert!(f.update(cx, |h, _, _| h.daily.picker.is_some()));
    f.input(cx, "2027-02-29");
    f.keys(cx, "enter");
    assert!(f.update(cx, |h, _, c| h.status.contains("valid date")
        && text(&h.field.as_ref().unwrap().view.read(c).document().blocks()[0])
            == "2027-02-29"));
    f.keys(cx, "escape");
    assert_eq!(initial, f.doc(cx));
    f.op(cx, Op::PickDay);
    f.input(cx, "2028-02-29");
    f.keys(cx, "enter");
    let leap = daily::parse("Daily · 2028-02-29").unwrap();
    let key = f.update(cx, |h, _, _| h.daily.key(leap));
    assert_eq!(f.update(cx, |h, _, _| h.daily.current), Some(key));
    f.op(cx, Op::PickDay);
    f.keys(cx, "down enter");
    assert_eq!(
        f.update(cx, |h, _, _| h.daily.current.unwrap().1),
        leap.succ_opt().unwrap()
    );
    f.keys(cx, "cmd-d escape");
    assert!(f.update(cx, |h, _, _| h.pristine()
        && h.daily.confirm.is_none()
        && h.daily.blank.is_some()));
    f.keys(cx, "cmd-d enter");
    assert_eq!(f.doc(cx).title, "Daily · 2028-03-01");
    assert_eq!(f.state(cx).0, 1);
    f.input(cx, "未来");
    f.keys(cx, "cmd-,");
    assert_eq!(f.state(cx).1, ["未来"]);
    assert!(f.update(cx, |h, _, _| h.daily.current.is_some()));
    f.op(cx, Op::Diary);
    assert!(f.update(cx, |h, _, _| h.daily.blank.is_some()
        && h.workspace.documents().count() == 1));
}

#[gpui::test]
fn daily_navigation_single_and_split(cx: &mut TestAppContext) {
    let (f, _dir, day) = Fixture::stream_sample(cx, 30, 37, false);
    let mut v = gpui::VisualTestContext::from_window(f.window, cx);
    f.update(cx, |h, _, c| h.scroll_days(45., c));
    let selector = &*format!("daily-{day}").leak();
    let pos = v.debug_bounds(selector).unwrap().origin;
    v.simulate_click(pos + gpui::point(px(70.), px(-44.)), Default::default());
    f.draw(cx);
    assert!(f.update(cx, |h, w, c| {
        h.active().view.read(c).focus_handle(c).is_focused(w)
    }));
    assert!(f.update(cx, |h, _, _| h.daily.current.is_none()));
    f.keys(cx, "cmd-d end");
    f.input(cx, "!");
    f.keys(cx, "cmd-j cmd-shift-b escape");
    cx.simulate_window_resize(f.window, size(px(680.), px(700.)));
    f.draw(cx);
    f.keys(cx, "cmd-j cmd-w cmd-.");
    assert!(f.update(cx, |h, _, _| h.active().root.is_some()));
    f.keys(cx, "cmd-, cmd-,");
    cx.simulate_window_resize(f.window, size(px(1150.), px(760.)));
    f.draw(cx);
    assert!(f.update(cx, |h, _, _| h.daily.current.is_some()));
    let returned = v.debug_bounds(selector).unwrap().origin;
    assert!(f32::from(pos.y - returned.y).abs() <= 28.);
    assert_eq!(f.state(cx).1, ["today!"]);
    f.keys(cx, "cmd-z");
    assert_eq!(f.state(cx).1, ["today"]);
}

#[gpui::test]
fn daily_navigation_disabled_and_stale(cx: &mut TestAppContext) {
    let (f, _dir) = Fixture::diary(cx);
    let key = f.update(cx, |h, _, _| h.daily.current.unwrap());
    let other = tempfile::tempdir().unwrap();
    f.attach(cx, &other, true);
    let now = f.update(cx, |h, _, _| h.daily.current.unwrap());
    f.op(cx, Op::PickDay);
    f.op(cx, Op::DateGo(key, key));
    assert_eq!(f.update(cx, |h, _, _| h.daily.picker), Some(now));
    f.keys(cx, "escape escape");
    f.update(cx, |h, _, _| h.daily.enabled = false);
    f.op(cx, Op::PickDay);
    assert!(f.update(cx, |h, _, _| h.field.is_none()));
    f.keys(cx, "/");
    f.input(cx, "Go to date");
    assert!(f.update(cx, |h, _, _| {
        h.field
            .as_ref()
            .unwrap()
            .palette
            .as_ref()
            .unwrap()
            .entries()
            .is_empty()
    }));
}

#[gpui::test]
fn daily_navigation_bidirectional(cx: &mut TestAppContext) {
    let (f, _dir, day) = Fixture::stream_sample(cx, 50, 3, false);
    let gap = day - chrono::Duration::days(70);
    f.daily_open(cx, gap);
    for (delta, expected) in [
        (-1e6, day),
        (1e6, day - chrono::Duration::days(147)),
        (-1e6, day),
    ] {
        f.update(cx, |h, _, c| h.scroll_days(delta, c));
        assert_eq!(
            f.update(cx, |h, _, _| h.daily.flow.borrow().top),
            Some(expected)
        );
    }
    f.op(cx, Op::Diary);
    assert!(f.update(cx, |h, _, _| h.workspace.documents().count() == 50
        && h.daily.current.unwrap().1 == day));
}

#[gpui::test]
fn daily_navigation_origin(cx: &mut TestAppContext) {
    let (f, _dir, day) = Fixture::stream_sample(cx, 30, 3, false);
    let gap = day - chrono::Duration::days(70);
    f.daily_open(cx, gap);
    let neighbor = gap - chrono::Duration::days(2);
    let op = f.update(cx, |h, _, _| {
        let key = h.daily.key(neighbor);
        let daily::Page::One(id) = h.resolve_day(key).unwrap() else {
            panic!()
        };
        Op::SingleDay(key, Some(id))
    });
    f.op(cx, op);
    f.keys(cx, "cmd-,");
    assert!(f.update(cx, |h, _, _| h.daily.blank.is_some()
        && h.daily.flow.borrow().top == Some(gap)));
    f.daily_open(cx, day);
    let op = f.update(cx, |h, _, _| Op::SingleDay(h.daily.key(day), h.daily.bound));
    f.op(cx, op);
    f.keys(cx, "cmd-. cmd-d");
    assert!(f.update(cx, |h, _, _| h.side == 1 && h.tabs[h.tab][0].root.is_some()));
    f.keys(cx, "cmd-,");
    assert!(f.update(cx, |h, _, _| h.daily.current.is_some()
        && h.side == 0
        && h.active().root.is_none()));

    f.op(cx, op);
    assert!(f.update(cx, |h, _, _| h.tabs[h.tab].len() == 1));
    f.keys(cx, "cmd-.");
    let other = f.update(cx, |h, _, _| (h.tab + 1) % h.tabs.len());
    f.op(cx, Op::Show(other));
    f.keys(cx, "cmd-d");
    assert!(f.update(cx, |h, _, _| h.side == 1));
    f.daily_open(cx, day);
    assert!(f.update(cx, |h, _, _| h.side == 0 && h.active().root.is_none()));
    f.keys(cx, "cmd-d cmd-, cmd-d");
    assert!(f.update(cx, |h, _, _| h.side == 1 && h.tabs[h.tab].len() == 2));
}

#[gpui::test]
fn daily_links_create_and_return(cx: &mut TestAppContext) {
    use libraline_core::graph::Target;
    let (f, _dir) = Fixture::diary(cx);
    f.op(cx, Op::New);
    f.title(cx, "2028-02-29");
    f.input(cx, "ordinary");
    f.keys(cx, "cmd-s");
    f.settle(cx);
    let normal = f.doc(cx);
    f.op(cx, Op::Diary);
    f.input(cx, "正文 [[2028-02-29");
    let day = f.update(cx, |h, _, _| {
        let menu = h.menu.as_ref().unwrap();
        assert_eq!(menu.len(), 2);
        assert_eq!(menu.items[0].0, Target::page(normal.id));
        h.daily.current.unwrap()
    });
    let before = f.doc(cx);
    f.keys(cx, "enter escape");
    assert_eq!(before, f.doc(cx));
    assert!(f.search(cx, "Daily · 2028-02-29").is_empty());
    f.keys(cx, "escape");
    f.update(cx, |h, _, _| h.complete().unwrap());
    f.keys(cx, "enter enter");
    f.settle(cx);
    f.draw(cx);
    let after = f.doc(cx);
    let target = Target::of(after.blocks[0].content.body.0.last().unwrap()).unwrap();
    assert_ne!(target.document, normal.id);
    let point = f.focus_point(cx);
    assert!(f.update(cx, |h, _, _| {
        h.daily.current == Some(day)
            && !h
                .disk
                .store
                .as_ref()
                .unwrap()
                .snapshot()
                .unwrap()
                .docs
                .contains_key(&before.id)
    }));
    f.keys(cx, "cmd-l");
    assert_eq!(f.doc(cx).id, target.document);
    f.keys(cx, "cmd-,");
    assert_eq!(f.focus_point(cx), point);
    assert!(f.update(cx, |h, _, _| h.daily.current == Some(day)));
    assert!(f.search(cx, "2028-02-29").contains(&target));
    f.op(cx, Op::Found(target));
    f.keys(cx, "cmd-,");
    assert_eq!(f.doc(cx), after);
    assert!(f.update(cx, |h, _, _| h.daily.current == Some(day)));
    f.daily_open(cx, target_date());
    f.op(cx, Op::Backlinks(true));
    f.choose(cx, Target::row(after.id, point.block));
    assert_eq!(f.doc(cx), after);
    f.keys(cx, "cmd-,");
    assert!(f.update(cx, |h, _, _| h.daily.bound == Some(target.document)));
}

fn target_date() -> chrono::NaiveDate {
    chrono::NaiveDate::from_ymd_opt(2028, 2, 29).unwrap()
}

#[gpui::test]
fn daily_links_cancel_inflight(cx: &mut TestAppContext) {
    let (f, _dir) = Fixture::diary(cx);
    f.daily_open(cx, target_date());
    f.input(cx, "关联草稿");
    let d = f.doc(cx);
    f.op(cx, Op::Diary);
    f.input(cx, "[[2028-02-29");
    let src = f.doc(cx);
    let owner = f.update(cx, |h, _, _| h.disk.store.clone().unwrap());
    let pause = owner.pause();
    f.keys(cx, "enter enter");
    assert!(f.update(cx, |h, _, _| h.disk.pending.contains_key(&d.id)));
    f.keys(cx, "escape");
    drop(pause);
    f.settle(cx);
    assert_eq!(owner.snapshot().unwrap().docs[&d.id], d);
    assert_eq!(src, f.doc(cx));
    f.update(cx, |h, _, _| h.complete().unwrap());
    f.keys(cx, "enter");
    assert_eq!(f.chip(cx), daily::parse(&d.title).unwrap().to_string());
    f.keys(cx, "end");
    f.input(cx, "((关联草稿");
    f.choose(cx, libraline_core::graph::Target::row(d.id, d.blocks[0].id));
    f.keys(cx, "cmd-l");
    assert_eq!(f.focus_point(cx).block, d.blocks[0].id);
    f.keys(cx, "cmd-,");
    assert!(f.update(cx, |h, _, _| h.daily.bound == Some(src.id)));
}

#[gpui::test]
fn daily_links_save_source_changed(cx: &mut TestAppContext) {
    let (f, _dir) = Fixture::diary(cx);
    f.input(cx, "[[2028-02-29");
    let owner = f.update(cx, |h, _, _| h.disk.store.clone().unwrap());
    let pause = owner.pause();
    f.keys(cx, "enter enter left");
    let src = f.doc(cx);
    drop(pause);
    f.settle(cx);
    assert_eq!(src, f.doc(cx));
    assert_eq!(owner.snapshot().unwrap().docs.len(), 1);
}

#[gpui::test]
fn daily_links_disk_failure(cx: &mut TestAppContext) {
    use libraline_service::NoteService as Store;
    use std::sync::{
        Arc,
        atomic::{AtomicI32, Ordering},
    };
    let dir = tempfile::tempdir().unwrap();
    drop(Store::create(dir.path()).unwrap());
    let fault = Arc::new(AtomicI32::new(0));
    let store = Store::open_with_fault(dir.path(), fault.clone()).unwrap();
    let f = Fixture::new(cx);
    f.update(cx, |h, w, c| {
        h.daily.enabled = true;
        h.attach(dir.path().into(), store, w, c).unwrap()
    });
    f.input(cx, "[[2028-02-29");
    let src = f.doc(cx);
    fault.store(28, Ordering::SeqCst);
    f.keys(cx, "enter enter");
    f.settle(cx);
    assert_eq!(src, f.doc(cx));
    assert!(f.update(cx, |h, _, _| h.disk.failed.len() == 1 && h.menu.is_none()));
}

#[gpui::test]
fn daily_links_authority_and_schedule(cx: &mut TestAppContext) {
    let (f, _dir, day) = Fixture::stream_sample(cx, 3, 1, false);
    let mut others = vec![];
    for offset in [1, 2] {
        f.daily_open(cx, day - chrono::Duration::days(offset));
        f.keys(cx, "cmd-s");
        f.settle(cx);
        others.push(f.doc(cx));
    }
    f.op(cx, Op::Diary);
    f.keys(cx, "cmd-enter cmd-s");
    f.settle(cx);
    let d = f.doc(cx);
    f.op(cx, Op::Schedule);
    f.input(cx, &day.to_string());
    f.keys(cx, "enter");
    assert_eq!(f.doc(cx), d);
    f.op(cx, Op::Daily);
    let visit = f.update(cx, |h, _, _| h.agenda()[0][0].op);
    f.op(cx, visit);
    assert_eq!(f.focus_point(cx).block, d.blocks[0].id);
    let owner = f.update(cx, |h, _, _| h.disk.store.clone().unwrap());
    let peer = owner.register_peer().unwrap();
    let grant = owner
        .approve(owner.preview(&peer, d.id, d.blocks[0].id).unwrap())
        .unwrap();
    assert_eq!(
        owner.deliver(&peer, |clips, _| clips
            .iter()
            .map(|c| c.block)
            .collect::<Vec<_>>()),
        Some(vec![d.blocks[0].id])
    );
    for hidden in others {
        assert!(owner.visible(&peer, hidden.blocks[0].id, None).is_none());
    }
    owner.revoke(grant).unwrap();
    assert!(owner.deliver(&peer, |_, _| ()).is_none());
    let out = tempfile::tempdir().unwrap();
    let single = owner.export_markdown(d.id, out.path()).unwrap();
    let text = std::fs::read_to_string(single).unwrap();
    assert!(text.contains("today") && !text.contains("日记1") && !text.contains("日记2"));
    assert_eq!(owner.snapshot().unwrap().docs.len(), 3);
    let archive = owner.backup(out.path()).unwrap();
    let restored = tempfile::tempdir().unwrap();
    libraline_service::NoteService::restore_backup(&archive, restored.path()).unwrap();
    let copy = libraline_service::NoteService::open(restored.path()).unwrap();
    assert_eq!(owner.snapshot().unwrap(), copy.snapshot().unwrap());
}

#[gpui::test]
fn daily_links_flags_lock(cx: &mut TestAppContext) {
    for bits in 0..8 {
        let dir = tempfile::tempdir().unwrap();
        let f = Fixture::new(cx);
        let store = libraline_service::NoteService::create_for(dir.path(), bits & 2 != 0).unwrap();
        f.update(cx, |h, w, c| {
            h.daily.enabled = bits & 1 != 0;
            h.repo_evidence = bits & 2 != 0;
            h.experimental = bits & 4 != 0;
            h.attach(dir.path().into(), store, w, c).unwrap();
        });
        f.input(cx, "Task");
        f.keys(cx, "cmd-enter cmd-s");
        f.settle(cx);
        let d = f.doc(cx);
        let owner = f.update(cx, |h, _, _| h.disk.store.clone().unwrap());
        let peer = owner.register_peer().unwrap();
        owner
            .approve(owner.preview(&peer, d.id, d.blocks[0].id).unwrap())
            .unwrap();
        assert!(owner.deliver(&peer, |_, _| ()).is_some());
        f.update(cx, |h, _, _| {
            h.refresh_agenda().unwrap();
            assert!(h.has_active_excerpts());
        });
        match bits {
            0 | 1 => f.update(cx, |h, w, c| {
                h.active().view.update(c, |v, c| {
                    v.replace_and_mark_text_in_range(None, "ni", Some(2..2), w, c);
                })
            }),
            2 | 3 => f.keys(cx, "cmd-/"),
            4 => f.op(cx, Op::Daily),
            5 => f.op(cx, Op::PickDay),
            _ => f.keys(cx, "cmd-shift-b"),
        }
        f.draw(cx);
        assert!(
            f.update(cx, |h, _, _| match bits {
                0 | 1 => h.active().marked,
                2 | 3 => h.field.as_ref().is_some_and(|f| f.palette.is_some()),
                4 => h.calendar.visible,
                5 => h.daily.picker.is_some(),
                _ => h.nav.is_some(),
            }),
            "flags {bits}"
        );
        f.keys(cx, "ctrl-cmd-l");
        assert!(owner.deliver(&peer, |_, _| ()).is_none(), "flags {bits}");
        assert_eq!(f.doc(cx), d);
    }
}

#[gpui::test]
fn daily_links_search_virtual_and_draft(cx: &mut TestAppContext) {
    let (f, _dir) = Fixture::diary(cx);
    f.input(cx, "未存正文");
    let d = f.doc(cx);
    f.daily_open(cx, target_date());
    assert!(f.search(cx, "2028-02-29").is_empty());
    f.keys(cx, "escape");
    let target = libraline_core::graph::Target::row(d.id, d.blocks[0].id);
    assert!(f.search(cx, "未存正文").contains(&target));
    f.op(cx, Op::Found(target));
    assert!(f.update(cx, |h, _, _| h.daily.current.is_none()));
    f.keys(cx, "cmd-,");
    assert!(f.update(cx, |h, _, _| h.daily.blank.is_some()
        && h.daily.current.unwrap().1 == target_date()
        && h.workspace.documents().count() == 1));
}

#[gpui::test]
fn daily_navigation_click_below_gap(cx: &mut TestAppContext) {
    let (f, _dir, day) = Fixture::stream_sample(cx, 30, 3, false);
    let mut v = gpui::VisualTestContext::from_window(f.window, cx);
    let gap = day - chrono::Duration::days(70);
    let target = day - chrono::Duration::days(72);
    let today = f.doc(cx);
    let selector = &*format!("daily-{target}").leak();
    f.daily_open(cx, gap);
    let before = v.debug_bounds(selector).unwrap().origin;
    v.simulate_click(before + gpui::point(px(43.), px(10.)), Default::default());
    f.draw(cx);
    f.draw(cx);
    assert!(f.update(
        cx,
        |h, w, c| h.active().view.read(c).focus_handle(c).is_focused(w)
            && !h.daily.flow.borrow().hidden
    ));
    assert!(f32::from(v.debug_bounds(selector).unwrap().origin.y - before.y).abs() <= 2.);
    f.input(cx, "X");
    let d = f.doc(cx);
    assert_eq!(d.title, daily::title(target));
    assert_eq!(d.blocks[0].content.body.plain(), "blXock0 日记24 🙂");
    f.update(cx, |h, _, _| {
        assert_eq!(h.workspace.documents().count(), 30);
        assert_eq!(h.resolve_day(h.daily.key(gap)), Ok(daily::Page::Empty));
        assert_eq!(
            h.workspace.documents().find(|d| d.id == today.id),
            Some(&today)
        );
    });
}

#[gpui::test]
fn daily_navigation_stream_controls(cx: &mut TestAppContext) {
    let (f, _dir, day) = Fixture::stream_sample(cx, 3, 3, false);
    let mut v = gpui::VisualTestContext::from_window(f.window, cx);
    f.keys(cx, "cmd-d cmd-,");
    for blank in [false, true] {
        if blank {
            f.daily_open(cx, day - chrono::Duration::days(1));
        }
        assert!(f.update(cx, |h, _, _| h.daily.current.is_some()
            && h.tabs[h.tab].len() == 2));
        f.keys(cx, "cmd-/");
        assert!(f.update(cx, |h, _, _| {
            !h.field
                .as_ref()
                .unwrap()
                .palette
                .as_ref()
                .unwrap()
                .entries()
                .iter()
                .any(|(_, _, op)| matches!(op, Op::Close | Op::Other))
        }));
        f.keys(cx, "escape");
        assert!(v.debug_bounds("Close pane").is_none() && v.debug_bounds("① → ②").is_none());
        let center = v.debug_bounds("Split view").unwrap().center();
        v.simulate_click(center, Default::default());
        f.draw(cx);
        if blank {
            assert!(
                f.update(cx, |h, _, _| matches!(h.daily.confirm, Some((_, true)))
                    && h.disk.confirm.is_none())
            );
            f.keys(cx, "escape");
        } else {
            assert!(f.update(cx, |h, _, _| h.daily.current.is_none() && h.side == 1));
            f.keys(cx, "cmd-,");
        }
    }
}

impl Fixture {
    fn activate_control(&self, cx: &mut TestAppContext, key: &'static str) {
        let mut v = gpui::VisualTestContext::from_window(self.window, cx);
        let keystroke = gpui::Keystroke::parse(key).unwrap();
        v.simulate_event(gpui::KeyDownEvent {
            keystroke: keystroke.clone(),
            is_held: false,
            prefer_character_input: false,
        });
        v.simulate_event(gpui::KeyUpEvent { keystroke });
        self.draw(cx);
    }
    fn control(&self, cx: &mut TestAppContext) -> Option<String> {
        self.update(cx, |_, w, c| {
            ui::focused_control(w, c).map(|s| s.to_string())
        })
    }
}

#[gpui::test]
fn controls_keyboard(cx: &mut TestAppContext) {
    let f = Fixture::new(cx);
    f.input(cx, "正文");
    let d = f.doc(cx);
    for width in [680., 1150., 1745.] {
        cx.simulate_window_resize(f.window, size(px(width), px(700.)));
        f.draw(cx);
        f.keys(cx, "f6");
        assert_eq!(f.control(cx).as_deref(), Some("Find a page or block"));
        f.keys(cx, "tab tab");
        assert_eq!(f.control(cx).as_deref(), Some("More actions"));
        f.activate_control(cx, "enter");
        f.keys(cx, "enter");
        assert!(f.update(cx, |h, w, c| {
            let field = h.field.as_ref().unwrap();
            field.search.as_ref().unwrap().pages.is_some()
                && field.view.read(c).focus_handle(c).is_focused(w)
        }));
        f.keys(cx, "escape cmd-shift-b");
        assert!(f.update(cx, |h, w, _| h.nav_focus.is_focused(w)));
        f.keys(cx, "escape f6");
        f.activate_control(cx, "space");
        assert!(f.update(cx, |h, _, _| h.field.as_ref().unwrap().search.is_some()));
        f.keys(cx, "escape f6 escape");
        assert!(f.update(cx, |h, w, c| {
            h.active().view.read(c).focus_handle(c).is_focused(w)
        }));
        assert_eq!(f.doc(cx), d);
    }
}

#[gpui::test]
fn controls_keyboard_agenda(cx: &mut TestAppContext) {
    let f = Fixture::new(cx);
    f.input(cx, "唯一任务");
    f.keys(cx, "cmd-enter");
    let d = f.doc(cx);
    for width in [680., 1150., 1745.] {
        cx.simulate_window_resize(f.window, size(px(width), px(700.)));
        f.op(cx, Op::Daily);
        f.keys(cx, "f6");
        for _ in 0..12 {
            if f.control(cx).is_some_and(|s| s.contains("唯一任务")) {
                break;
            }
            f.keys(cx, "tab");
        }
        assert!(f.control(cx).unwrap().contains("唯一任务"));
        f.activate_control(cx, "enter");
        assert!(f.update(cx, |h, w, c| !h.calendar.visible
            && h.active().view.read(c).focus_handle(c).is_focused(w)));
        assert_eq!(f.focus_point(cx).block, d.blocks[0].id);
        assert_eq!(f.doc(cx), d);
    }
}

#[gpui::test]
fn controls_keyboard_protects_input(cx: &mut TestAppContext) {
    let (f, _dir) = Fixture::diary(cx);
    f.input(cx, "甲");
    f.keys(cx, "enter");
    f.input(cx, "乙");
    f.keys(cx, "tab");
    assert_eq!(f.doc(cx).blocks[1].depth, 1);
    f.keys(cx, "f6 tab");
    assert_eq!(f.control(cx).as_deref(), Some("New"));
    f.keys(cx, "escape cmd-/ f6");
    assert!(f.control(cx).is_none());
    f.keys(cx, "escape");
    let d = f.doc(cx);
    f.update(cx, |h, w, c| {
        h.active().view.update(c, |v, c| {
            v.replace_and_mark_text_in_range(None, "ni", Some(2..2), w, c);
        })
    });
    f.draw(cx);
    f.keys(cx, "f6");
    assert!(f.control(cx).is_none());
    assert!(f.update(cx, |h, w, c| h.active().marked
        && h.active().view.read(c).focus_handle(c).is_focused(w)));
    assert_eq!(f.doc(cx), d);
}

#[gpui::test]
fn controls_keyboard_lock(cx: &mut TestAppContext) {
    let (f, _dir) = Fixture::diary(cx);
    f.input(cx, "Task");
    f.keys(cx, "cmd-enter cmd-s");
    f.settle(cx);
    let d = f.doc(cx);
    let owner = f.update(cx, |h, _, _| h.disk.store.clone().unwrap());
    let peer = owner.register_peer().unwrap();
    owner
        .approve(owner.preview(&peer, d.id, d.blocks[0].id).unwrap())
        .unwrap();
    f.update(cx, |h, _, _| h.refresh_agenda().unwrap());
    f.draw(cx);
    f.keys(cx, "f6");
    for _ in 0..20 {
        if f.control(cx).as_deref() == Some("Lock all collaboration") {
            break;
        }
        f.keys(cx, "tab");
    }
    assert_eq!(f.control(cx).as_deref(), Some("Lock all collaboration"));
    assert!(owner.deliver(&peer, |_, _| ()).is_some());
    f.keys(cx, "ctrl-cmd-l");
    assert!(owner.deliver(&peer, |_, _| ()).is_none());
    assert_eq!(f.doc(cx), d);
    assert!(f.update(cx, |h, w, c| {
        h.active().view.read(c).focus_handle(c).is_focused(w)
    }));
}

#[gpui::test]
fn controls_keyboard_layout(cx: &mut TestAppContext) {
    let f = Fixture::new(cx);
    let mut v = gpui::VisualTestContext::from_window(f.window, cx);
    f.input(cx, "中 ABC 😀");
    let d = f.doc(cx);
    for (width, height) in [(680., 700.), (1150., 760.), (1745., 987.)] {
        cx.simulate_window_resize(f.window, size(px(width), px(height)));
        f.draw(cx);
        let title = v.debug_bounds("page-title-0").unwrap();
        let pos = f.focus_point(cx);
        for _ in 0..3 {
            f.keys(cx, "f6 tab tab tab");
            assert_eq!(f.control(cx).as_deref(), Some("Split view"));
            assert_eq!(v.debug_bounds("page-title-0").unwrap(), title);
            f.activate_control(cx, "enter");
            assert!(f.update(cx, |h, _, _| h.tabs[h.tab].len() == 2 && h.side == 1));
            f.keys(cx, "cmd-w");
            let split = v.debug_bounds("Split view").unwrap().center();
            v.simulate_click(split, Default::default());
            f.draw(cx);
            let close = v.debug_bounds("Close pane").unwrap().center();
            v.simulate_click(close, Default::default());
            f.draw(cx);
            v.simulate_click(title.center(), Default::default());
            f.draw(cx);
            assert!(f.update(cx, |h, _, _| h.field.is_some()));
            f.keys(cx, "escape");
            assert_eq!(f.focus_point(cx), pos);
            assert_eq!(f.doc(cx), d);
        }
    }
}

#[test]
fn writing_font_only_shortcuts_installed_body_faces() {
    use appearance::WritingFont;
    let fallback = WritingFont::select(&[]);
    assert_eq!(fallback.family, "PingFang SC");
    assert!(fallback.resolve("PingFang SC", 400, false).is_none());
    let local = WritingFont::select(&["PingFang SC".into()]);
    assert_eq!(local.family, "PingFang SC");
    let preferred = WritingFont::select(&["PingFang SC".into(), "Inter".into()]);
    assert_eq!(preferred.family, "Inter");
    for selected in [local, preferred] {
        for other in ["Menlo", "monospace", ".SystemUIFont", ""] {
            assert!(selected.resolve(other, 400, false).is_none());
        }
        for (weight, italic) in [(400, false), (700, true)] {
            let font = selected.resolve(selected.family, weight, italic).unwrap();
            assert_eq!(font.family.as_ref(), selected.family);
            assert_eq!(font.weight.0, f32::from(weight));
            assert_eq!(font.style == gpui_kit::FontStyle::Italic, italic);
            assert!(font.fallbacks.is_some());
        }
    }
}

#[gpui::test]
fn daily_draft_keeps_body_style_on_first_input(cx: &mut TestAppContext) {
    let (f, _dir) = Fixture::diary(cx);
    let style = |h: &mut Desktop, _: &mut Window, c: &mut Context<Desktop>| {
        let view = h.daily.blank.as_ref().unwrap_or(&h.active().view);
        let sheet = view.read(c).effective_stylesheet();
        let normal = &sheet.styles[&gpui_rich::model::style::StyleId::NORMAL].text;
        assert_eq!(normal.font_family.as_deref(), Some(h.font.family));
        assert_eq!(normal.font_size_pt, Some(10.5));
        normal.clone()
    };
    let before = f.update(cx, style);
    f.input(cx, "今日 A 😀");
    assert!(f.update(cx, |h, _, _| h.daily.bound.is_some()));
    assert_eq!(before, f.update(cx, style));
}

#[gpui::test]
fn daily_default_and_opt_out(cx: &mut TestAppContext) {
    for (args, expected) in [
        (vec![], true),
        (vec!["--daily-notes"], true),
        (vec!["--no-daily-notes"], false),
        (vec!["--daily-notes", "--no-daily-notes"], false),
        (vec!["--no-daily-notes", "--daily-notes"], false),
        (vec!["--cross-memory", "--repo-evidence"], true),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let f = Fixture::with_daily(cx, daily_enabled(args));
        f.update(cx, |h, w, c| h.start_calendar(w, c));
        f.attach(cx, &dir, true);
        f.update(cx, |h, _, _| {
            assert_eq!(h.daily.current.is_some(), expected);
            assert_eq!(h.calendar.visible, !expected);
            assert!(
                h.disk
                    .store
                    .as_ref()
                    .unwrap()
                    .snapshot()
                    .unwrap()
                    .docs
                    .is_empty()
            );
        });
    }
}

#[gpui::test]
fn workspace_settings_and_named_search(cx: &mut TestAppContext) {
    let (f, dir) = Fixture::diary(cx);
    let before = f.doc(cx);
    f.op(cx, Op::Settings);
    f.input(cx, "写作测试");
    f.keys(cx, "enter");
    assert_eq!(home::Preferences::load(dir.path()).name, "写作测试");
    assert_eq!(f.doc(cx), before);
    f.op(cx, Op::Settings);
    f.input(cx, "   ");
    f.keys(cx, "enter");
    assert!(f.update(cx, |h, _, _| {
        h.field.as_ref().is_some_and(|f| f.settings)
    }));
    f.keys(cx, "escape");
    assert_eq!(home::Preferences::load(dir.path()).name, "写作测试");
    f.keys(cx, "cmd-f");
    f.input(cx, "A new page");
    f.keys(cx, "cmd-enter");
    let doc = f.doc(cx);
    assert_eq!(doc.title, "A new page");
    f.op(cx, Op::Star);
    assert_eq!(
        home::Preferences::load(dir.path()).stars,
        [doc.id.to_string()]
    );
    f.op(cx, Op::Star);
    assert!(home::Preferences::load(dir.path()).stars.is_empty());
}

#[gpui::test]
fn workspace_header_alignment(cx: &mut TestAppContext) {
    let (f, _dir) = Fixture::diary(cx);
    let mut v = gpui::VisualTestContext::from_window(f.window, cx);
    for (width, name) in [
        (1150., "LibraLine"),
        (1745., "写作笔记"),
        (865., "很长的工作区名称".repeat(8).as_str()),
    ] {
        cx.simulate_window_resize(f.window, size(px(width), px(760.)));
        f.update(cx, |h, _, c| {
            h.prefs.name = name.into();
            c.notify()
        });
        f.draw(cx);
        let [icon, title, arrow] = ["workspace-icon", "workspace-name", "workspace-arrow"]
            .map(|key| v.debug_bounds(key).unwrap());
        assert_eq!(icon.center().y, title.center().y);
        assert_eq!(arrow.center().y, title.center().y);
        assert!(icon.right() <= title.left() && title.right() <= arrow.left());
        assert!(arrow.right() < px(appearance::RAIL - 24.));
        v.simulate_click(arrow.center(), Default::default());
        f.draw(cx);
        assert!(f.update(cx, |h, _, _| {
            h.field.as_ref().is_some_and(|f| f.switcher.is_some())
        }));
        f.keys(cx, "escape");
    }
}

#[gpui::test]
fn workspace_switch_search_and_dirty_cancel(cx: &mut TestAppContext) {
    let (f, a) = Fixture::diary(cx);
    let b = tempfile::tempdir().unwrap();
    drop(libraline_service::NoteService::create(b.path()).unwrap());
    f.update(cx, |h, _, _| {
        h.recents.remember(b.path(), "Other");
        h.recents.remember(a.path(), "Home");
    });
    f.op(cx, Op::Workspaces);
    f.input(cx, "absent");
    f.keys(cx, "enter");
    assert!(f.update(cx, |h, _, _| h.field.is_some()));
    f.op(cx, Op::ClearWorkspace);
    f.input(cx, "OTH");
    f.keys(cx, "enter");
    f.settle(cx);
    assert!(f.update(cx, |h, _, _| h.disk.path == b.path()));
    f.input(cx, "草稿");
    let before = f.doc(cx);
    f.op(cx, Op::Workspaces);
    f.keys(cx, "down enter");
    assert!(f.update(cx, |h, _, _| h.disk.confirm == Some(Intent::Recent(1))));
    f.keys(cx, "escape");
    assert_eq!(f.doc(cx), before);
    f.op(cx, Op::Workspaces);
    let mut visual = gpui::VisualTestContext::from_window(f.window, cx);
    let settings = visual.debug_bounds("⚙︎  Graphs and Settings").unwrap();
    visual.simulate_click(settings.center(), Default::default());
    f.draw(cx);
    assert!(f.update(cx, |h, _, _| {
        h.field.as_ref().is_some_and(|f| f.settings)
    }));
}

#[test]
fn workspace_recents_reload() {
    let dir = tempfile::tempdir().unwrap();
    let mut recents = home::Recents::load(dir.path());
    for i in 0..14 {
        recents.remember(&dir.path().join(i.to_string()), "笔记");
    }
    let renamed = dir.path().join("10");
    recents.remember(&renamed, "写作");
    let saved = home::Recents::load(dir.path());
    assert_eq!(saved.entries.len(), 12);
    assert_eq!(saved.entries[0].0, renamed);
    assert_eq!(saved.matching(" 写作 "), [0]);
    assert_eq!(saved.matching("笔记").len(), 11);
}

#[gpui::test]
fn graph_exit_respects_name_and_document_edits(cx: &mut TestAppContext) {
    let (f, _dir) = Fixture::diary(cx);
    f.op(cx, Op::Settings);
    f.input(cx, "改名中");
    assert!(!f.update(cx, |h, w, c| h.request_exit(w, c)));
    assert!(f.update(cx, |h, _, _| h.field.is_some() && h.status.contains("Esc")));
    f.keys(cx, "escape");
    f.op(cx, Op::Settings);
    assert!(f.update(cx, |h, w, c| h.request_exit(w, c)));
    let (g, _other) = Fixture::diary(cx);
    g.input(cx, "正文");
    let before = g.doc(cx);
    g.op(cx, Op::Workspaces);
    g.input(cx, "Search");
    g.keys(cx, "cmd-q");
    assert!(g.update(cx, |h, _, _| h.field.is_none()
        && h.disk.confirm == Some(Intent::Quit)));
    g.keys(cx, "escape");
    assert_eq!(before, g.doc(cx));
}

#[gpui::test]
fn overview_links_search_and_jump(cx: &mut TestAppContext) {
    use libraline_core::graph::Target;
    use ui::overview::Action;
    let dir = tempfile::tempdir().unwrap();
    let f = Fixture::new(cx);
    f.attach(cx, &dir, true);
    f.title(cx, "核心页面");
    f.input(cx, "引用目标");
    f.keys(cx, "cmd-s");
    f.settle(cx);
    let a = f.doc(cx);
    f.keys(cx, "cmd-n");
    f.title(cx, "孤立页");
    f.keys(cx, "cmd-n");
    f.title(cx, "页面 B");
    f.input(cx, "[[核心");
    f.choose(cx, Target::page(a.id));
    f.input(cx, "((引用");
    f.choose(cx, Target::row(a.id, a.blocks[0].id));
    let before = f.doc(cx);
    f.op(cx, Op::Overview);
    assert_eq!(
        f.update(cx, |h, _, _| h
            .field
            .as_ref()
            .unwrap()
            .overview
            .as_ref()
            .unwrap()
            .counts()),
        (3, 1)
    );
    f.op(cx, Op::Graph(Action::Linked));
    assert_eq!(
        f.update(cx, |h, _, _| h
            .field
            .as_ref()
            .unwrap()
            .overview
            .as_ref()
            .unwrap()
            .counts()),
        (2, 1)
    );
    f.input(cx, "孤立");
    f.keys(cx, "enter");
    assert!(f.update(cx, |h, _, _| h.field.is_some()));
    f.keys(cx, "escape");
    assert_eq!(before, f.doc(cx));
    f.op(cx, Op::Overview);
    f.input(cx, "页面");
    f.keys(cx, "down up enter");
    assert_eq!(a.id, f.doc(cx).id);
    f.op(cx, Op::Overview);
    let mut v = gpui::VisualTestContext::from_window(f.window, cx);
    let node = v.debug_bounds("graph-node-2").unwrap();
    v.simulate_click(node.center(), Default::default());
    f.draw(cx);
    assert_eq!(before, f.doc(cx));
    assert!(f.dirty(cx));
}

#[gpui::test]
fn overview_virtual_day_stays_empty(cx: &mut TestAppContext) {
    let (f, _dir) = Fixture::diary(cx);
    let before = f.doc(cx);
    f.op(cx, Op::Overview);
    assert_eq!(
        f.update(cx, |h, _, _| h
            .field
            .as_ref()
            .unwrap()
            .overview
            .as_ref()
            .unwrap()
            .counts()),
        (0, 0)
    );
    f.keys(cx, "escape");
    assert_eq!(before, f.doc(cx));
    assert!(f.update(cx, |h, _, _| h.daily.unbound() && h.pristine()));
}

#[gpui::test]
fn overview_keyboard_from_daily(cx: &mut TestAppContext) {
    let (f, _dir) = Fixture::diary(cx);
    f.input(cx, "今天的草稿");
    let before = f.doc(cx);
    let day = f.update(cx, |h, _, _| h.daily.current);
    assert!(day.is_some());
    f.op(cx, Op::Overview);
    f.keys(cx, "enter");
    assert!(f.update(cx, |h, _, _| {
        h.field.as_ref().is_some_and(|f| f.overview.is_some())
    }));
    f.keys(cx, "escape");
    assert_eq!(day, f.update(cx, |h, _, _| h.daily.current));
    assert_eq!(before, f.doc(cx));
    f.op(cx, Op::Overview);
    f.keys(cx, "down enter");
    assert!(f.update(cx, |h, _, _| h.field.is_none() && h.daily.current.is_none()));
    assert_eq!(before, f.doc(cx));
    assert!(f.dirty(cx));
}

#[gpui::test]
fn daily_more_overlay_keeps_page_in_place(cx: &mut TestAppContext) {
    let (f, _dir) = Fixture::diary(cx);
    let mut v = gpui::VisualTestContext::from_window(f.window, cx);
    let today = f.update(cx, |h, _, _| h.daily.current.unwrap().1);
    let page: &'static str = format!("daily-{today}").leak();
    for width in [1150., 740.] {
        cx.simulate_window_resize(f.window, size(px(width), px(740.)));
        f.draw(cx);
        let before = v.debug_bounds(page).unwrap();
        let more = v.debug_bounds("More actions").unwrap().center();
        v.simulate_click(more, Default::default());
        f.draw(cx);
        assert_eq!(v.debug_bounds(page).unwrap(), before);
        assert!(v.debug_bounds("Previous day").is_some());
        assert!(v.debug_bounds("Back to editor").is_none());
        assert!(v.debug_bounds("New Graph").is_none());
        f.keys(cx, "escape");
        assert!(f.update(cx, |h, _, _| h.daily.more.is_none() && h.daily.unbound()));
        v.simulate_click(more, Default::default());
        f.draw(cx);
        v.simulate_click(before.center(), Default::default());
        f.draw(cx);
        assert!(f.update(cx, |h, _, _| h.daily.more.is_none() && h.pristine()));
    }
    f.op(cx, Op::Tools);
    f.keys(cx, "down enter");
    assert_eq!(
        f.update(cx, |h, _, _| h.daily.current.unwrap().1),
        today.pred_opt().unwrap()
    );
    f.input(cx, "保留草稿");
    let before = f.doc(cx);
    f.op(cx, Op::Tools);
    let pin = v.debug_bounds("Add shortcut").unwrap();
    v.simulate_click(pin.center(), Default::default());
    f.draw(cx);
    assert!(f.update(cx, |h, _, _| h.daily.more.is_none()
        && h.prefs.stars.contains(&before.id.to_string())));
    assert_eq!(before, f.doc(cx));
    cx.simulate_window_resize(f.window, size(px(1150.), px(740.)));
    f.draw(cx);
    assert!(v.debug_bounds("Today · Tasks").is_none());
    let notes = v.debug_bounds("Daily Notes").unwrap();
    let graph = v.debug_bounds("Graph Overview").unwrap();
    assert_eq!(notes.bottom(), graph.top());
    f.op(cx, Op::Daily);
    assert!(f.update(cx, |h, _, _| h.calendar.visible));
    assert_eq!(before, f.doc(cx));
}

#[gpui::test]
fn daily_more_dismissed_before_exit_confirmation(cx: &mut TestAppContext) {
    let (f, _dir) = Fixture::diary(cx);
    f.input(cx, "草稿");
    let before = f.doc(cx);
    f.op(cx, Op::Tools);
    assert!(!f.update(cx, |h, w, c| h.request_exit(w, c)));
    assert!(f.update(cx, |h, _, _| h.daily.more.is_none()
        && h.disk.confirm == Some(Intent::Quit)));
    f.keys(cx, "escape");
    assert!(f.update(cx, |h, _, _| h.disk.confirm.is_none()));
    assert_eq!(before, f.doc(cx));
}

#[gpui::test]
fn daily_slash_menu_shows_rows_at_the_editor(cx: &mut TestAppContext) {
    let (f, _dir) = Fixture::diary(cx);
    cx.simulate_window_resize(f.window, size(px(1150.), px(760.)));
    f.draw(cx);
    let mut v = gpui::VisualTestContext::from_window(f.window, cx);
    f.keys(cx, "/");
    f.draw(cx);
    let menu = v.debug_bounds("palette").unwrap();
    assert!(menu.size.height >= px(290.));
    let row = v.debug_bounds("slash-row-1").unwrap();
    f.update(cx, |h, _, c| {
        let port = h
            .daily
            .blank
            .as_ref()
            .unwrap()
            .read(c)
            .query(SearchViewport)
            .unwrap();
        assert!(
            (menu.origin.x - port.origin.x).abs() < px(24.),
            "{menu:?} {port:?}"
        );
    });
    v.simulate_click(row.center(), Default::default());
    f.draw(cx);
    assert_eq!(f.state(cx).1, ["[["]);
}

#[gpui::test]
fn english_settings_ignore_legacy_preference(cx: &mut TestAppContext) {
    let home = tempfile::tempdir().unwrap();
    let dir = home.path().join(".libraline");
    std::fs::create_dir(&dir).unwrap();
    let file = dir.join("language.txt");
    std::fs::write(&file, "zh-Hans").unwrap();
    let f = Fixture::new(cx);
    f.update(cx, |h, w, c| {
        h.daily.enabled = true;
        h.open_home(Some(home.path()), w, c)
    });
    f.draw(cx);
    assert!(f.update(cx, |h, _, _| h.last_title.starts_with("Daily Notes")));
    let mut v = gpui::VisualTestContext::from_window(f.window, cx);
    for key in ["escape", "enter"] {
        f.op(cx, Op::Settings);
        assert!(v.debug_bounds("settings-dialog").is_some());
        assert!(v.debug_bounds("Follow system").is_none());
        assert!(v.debug_bounds("简体中文").is_none());
        assert!(v.debug_bounds("跟随系统").is_none());
        f.input(cx, "我的笔记");
        f.keys(cx, key);
        assert_eq!(
            f.update(cx, |h, _, _| h.prefs.name.clone()),
            if key == "escape" {
                "LibraLine"
            } else {
                "我的笔记"
            }
        );
    }
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "zh-Hans");
}

impl Fixture {
    fn autosave_wait(&self, cx: &mut TestAppContext) {
        for _ in 0..4 {
            cx.background_executor
                .advance_clock(std::time::Duration::from_millis(310));
            self.draw(cx);
            self.settle(cx);
        }
    }
}

#[gpui::test]
fn autosave_inline_title_and_background_pages(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let f = Fixture::new(cx);
    f.attach(cx, &dir, true);
    f.update(cx, |h, w, c| h.start_autosave(w, c));
    cx.simulate_window_resize(f.window, size(px(1150.), px(760.)));
    f.autosave_wait(cx);
    assert!(f.update(cx, |h, _, _| {
        h.disk
            .store
            .as_ref()
            .unwrap()
            .snapshot()
            .unwrap()
            .hydrate()
            .unwrap()
            .documents()
            .next()
            .is_none()
    }));
    f.input(cx, "One");
    let mut v = gpui::VisualTestContext::from_window(f.window, cx);
    let heading = v.debug_bounds("page-title-0").unwrap();
    v.simulate_click(heading.center(), Default::default());
    f.draw(cx);
    assert_eq!(heading, v.debug_bounds("page-title-0").unwrap());
    f.input(cx, "我的标题");
    let body = f.update(cx, |h, _, c| {
        let port = h
            .field
            .as_ref()
            .unwrap()
            .view
            .read(c)
            .query(SearchViewport)
            .unwrap();
        assert!(heading.contains(&port.center()));
        h.active().view.read(c).query(SearchViewport).unwrap()
    });
    v.simulate_click(body.center(), Default::default());
    f.draw(cx);
    assert_eq!(f.doc(cx).title, "我的标题");
    f.keys(cx, "cmd-d end");
    f.input(cx, " Two");
    let first = f.doc(cx);
    f.keys(cx, "cmd-n");
    f.input(cx, "Another page");
    let second = f.doc(cx);
    f.autosave_wait(cx);
    assert!(!f.dirty(cx));
    f.update(cx, |h, _, _| drop(h.disk.store.take()));
    f.attach(cx, &dir, false);
    f.update(cx, |h, _, _| {
        for doc in [first, second] {
            assert!(h.workspace.documents().any(|d| d == &doc));
        }
    });
}

#[gpui::test]
fn autosave_daily_new_revision_after_submission(cx: &mut TestAppContext) {
    let (f, dir) = Fixture::diary(cx);
    f.update(cx, |h, w, c| h.start_autosave(w, c));
    f.input(cx, "今天");
    f.update(cx, |h, w, c| {
        h.autosave_tick(true, w, c);
        assert_eq!(h.disk.automatic, h.daily.bound);
        assert!(!h.disk.pending.is_empty());
    });
    f.input(cx, "继续");
    let expected = f.doc(cx);
    assert_eq!(f.state(cx).1, ["今天继续"]);
    f.autosave_wait(cx);
    assert!(!f.dirty(cx));
    f.update(cx, |h, _, _| drop(h.disk.store.take()));
    f.attach(cx, &dir, false);
    assert_eq!(f.doc(cx), expected);
}

#[gpui::test]
fn autosave_switch_waits_for_all_pages(cx: &mut TestAppContext) {
    let (f, dir) = Fixture::diary(cx);
    let other = tempfile::tempdir().unwrap();
    drop(libraline_service::NoteService::create(other.path()).unwrap());
    f.update(cx, |h, w, c| {
        h.start_autosave(w, c);
        h.recents.remember(other.path(), "Other");
    });
    f.input(cx, "From Daily Notes");
    let first = f.doc(cx);
    f.keys(cx, "cmd-n");
    f.input(cx, "Last edit");
    let second = f.doc(cx);
    f.update(cx, |h, w, c| h.intent(Intent::Recent(0), false, w, c));
    f.autosave_wait(cx);
    assert!(f.update(cx, |h, _, _| h.disk.path == other.path()));
    f.attach(cx, &dir, false);
    f.update(cx, |h, _, _| {
        for doc in [first, second] {
            assert!(h.workspace.documents().any(|d| d == &doc));
        }
    });
}

#[gpui::test]
fn autosave_first_directory_is_not_consent_for_other_drafts(cx: &mut TestAppContext) {
    let f = Fixture::new(cx);
    let dir = tempfile::tempdir().unwrap();
    f.update(cx, |h, w, c| h.start_autosave(w, c));
    f.input(cx, "private");
    let held = f.doc(cx);
    f.keys(cx, "cmd-n");
    f.input(cx, "selected");
    let selected = f.doc(cx);
    f.keys(cx, "cmd-s");
    cx.simulate_path_prompt_response(|_| Some(vec![dir.path().to_owned()]));
    f.settle(cx);
    f.autosave_wait(cx);
    f.update(cx, |h, w, c| {
        let saved = h.disk.store.as_ref().unwrap().snapshot().unwrap().docs;
        assert_eq!(saved.len(), 1);
        assert_eq!(saved[&selected.id], selected);
        h.tab = 0;
        h.focus(w, c);
    });
    f.autosave_wait(cx);
    assert!(f.dirty(cx));
    f.keys(cx, "cmd-s");
    f.settle(cx);
    f.update(cx, |h, _, _| {
        assert_eq!(
            h.disk.store.as_ref().unwrap().snapshot().unwrap().docs[&held.id],
            held
        )
    });
}

#[gpui::test]
fn autosave_cancel_repeated_quit_and_rename_chain(cx: &mut TestAppContext) {
    let f = Fixture::new(cx);
    let dir = tempfile::tempdir().unwrap();
    f.attach(cx, &dir, true);
    f.title(cx, "A");
    f.keys(cx, "cmd-s");
    f.settle(cx);
    f.keys(cx, "cmd-n");
    f.title(cx, "B");
    f.keys(cx, "cmd-s");
    f.settle(cx);
    f.title(cx, "C");
    let second = f.doc(cx);
    f.update(cx, |h, w, c| {
        h.tab = 0;
        h.focus(w, c)
    });
    f.title(cx, "B");
    let first = f.doc(cx);
    f.update(cx, |h, w, c| {
        h.start_autosave(w, c);
        h.disk.failed.insert(second.id);
        for _ in 0..2 {
            h.intent(Intent::Quit, false, w, c);
            assert!(h.disk.confirm == Some(Intent::Quit));
        }
    });
    f.keys(cx, "escape");
    f.update(cx, |h, w, c| {
        h.autosave_tick(true, w, c);
        assert!(h.disk.confirm.is_none());
        h.disk.failed.clear();
    });
    f.autosave_wait(cx);
    f.update(cx, |h, _, _| {
        let saved = h.disk.store.as_ref().unwrap().snapshot().unwrap().docs;
        assert_eq!(saved[&first.id], first);
        assert_eq!(saved[&second.id], second);
        assert!(h.disk.failed.is_empty());
    });
}

#[gpui::test]
fn legacy_preference_survives_default_store_failure(cx: &mut TestAppContext) {
    let root = tempfile::tempdir().unwrap();
    let path = root.path().join(".libraline");
    std::fs::create_dir(&path).unwrap();
    std::fs::write(path.join("language.txt"), "zh-Hans").unwrap();
    std::fs::write(path.join(libraline_store::FILE), "invalid").unwrap();
    let f = Fixture::new(cx);
    f.update(cx, |h, w, c| {
        h.open_home(Some(root.path()), w, c);
        assert!(h.disk.store.is_none());
    });
    let other = tempfile::tempdir().unwrap();
    f.attach(cx, &other, true);
    assert_eq!(
        std::fs::read_to_string(path.join("language.txt")).unwrap(),
        "zh-Hans"
    );
}

#[gpui::test]
fn autosave_prevents_rename_cycle_and_preserves_verbatim_title(cx: &mut TestAppContext) {
    let f = Fixture::new(cx);
    let dir = tempfile::tempdir().unwrap();
    f.attach(cx, &dir, true);
    f.update(cx, |h, _, c| {
        let v = h.active().id;
        let rev = h.workspace.session(v).unwrap().doc().revision;
        h.workspace
            .edit(v, rev, vec![Edit::Rename(" A ".into())])
            .unwrap();
        h.sync(c);
    });
    f.keys(cx, "cmd-s");
    f.settle(cx);
    let original = f.doc(cx);
    f.keys(cx, "cmd-r");
    f.update(cx, |h, w, c| h.finish_title(w, c));
    assert_eq!(f.doc(cx), original);
    f.keys(cx, "cmd-n");
    f.title(cx, "B");
    f.keys(cx, "cmd-s");
    f.settle(cx);
    f.update(cx, |h, w, c| {
        h.tab = 0;
        h.focus(w, c)
    });
    f.title(cx, "Temp");
    f.update(cx, |h, w, c| {
        h.tab = 1;
        h.focus(w, c)
    });
    f.title(cx, "A");
    f.keys(cx, "cmd-s");
    assert!(f.update(cx, |h, _, _| h.status.contains("using this title")));
    f.update(cx, |h, w, c| {
        h.tab = 0;
        h.focus(w, c)
    });
    f.title(cx, "B");
    assert_eq!(f.doc(cx).title, "Temp");
    assert!(f.update(cx, |h, _, _| h.field.is_some()));
    f.keys(cx, "escape");
    f.update(cx, |h, w, c| h.start_autosave(w, c));
    f.autosave_wait(cx);
    assert!(!f.dirty(cx));
    f.title(cx, "B");
    f.autosave_wait(cx);
    assert_eq!(f.doc(cx).title, "B");
    assert!(!f.dirty(cx));
}

#[gpui::test]
fn autosave_title_ime_body_click_and_quit(cx: &mut TestAppContext) {
    let f = Fixture::new(cx);
    let dir = tempfile::tempdir().unwrap();
    f.attach(cx, &dir, true);
    f.input(cx, "Body");
    f.keys(cx, "cmd-s");
    f.settle(cx);
    f.update(cx, |h, w, c| h.start_autosave(w, c));
    let original = f.doc(cx);
    f.keys(cx, "cmd-r");
    f.draw(cx);
    let body = f.update(cx, |h, w, c| {
        h.field.as_ref().unwrap().view.update(c, |v, c| {
            v.replace_and_mark_text_in_range(None, "nihao", Some(5..5), w, c)
        });
        h.active().view.read(c).query(SearchViewport).unwrap()
    });
    f.draw(cx);
    let mut v = gpui::VisualTestContext::from_window(f.window, cx);
    v.simulate_click(body.center(), Default::default());
    f.draw(cx);
    f.update(cx, |h, w, c| {
        assert!(!h.request_exit(w, c));
        let view = h.field.as_ref().unwrap().view.clone();
        assert!(view.read(c).focus_handle(c).is_focused(w));
        view.update(c, |v, c| {
            assert!(v.marked_text_range(w, c).is_some());
            v.replace_text_in_range(None, "你好", w, c);
        });
    });
    assert_eq!(f.doc(cx), original);
    f.keys(cx, "enter");
    f.autosave_wait(cx);
    assert_eq!(f.doc(cx).title, "你好");
    assert_eq!(f.doc(cx).blocks, original.blocks);
}

#[gpui::test]
fn graph_opens_after_directory_repair(cx: &mut TestAppContext) {
    let root = tempfile::tempdir().unwrap();
    let dir = root.path().join(".libraline");
    std::fs::write(&dir, "not a directory").unwrap();
    let f = Fixture::new(cx);
    f.update(cx, |h, w, c| {
        h.open_home(Some(root.path()), w, c);
        std::fs::remove_file(&dir).unwrap();
        std::fs::create_dir(&dir).unwrap();
    });
    let reopened = Fixture::new(cx);
    reopened.update(cx, |h, w, c| {
        h.open_home(Some(root.path()), w, c);
        assert!(h.disk.store.is_some());
    });
}

#[gpui::test]
fn autosave_manual_waits_for_submitted_name(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let f = Fixture::new(cx);
    f.attach(cx, &dir, true);
    f.title(cx, "A");
    f.keys(cx, "cmd-s");
    f.settle(cx);
    f.keys(cx, "cmd-n");
    f.title(cx, "B");
    f.keys(cx, "cmd-s");
    f.settle(cx);
    f.update(cx, |h, w, c| {
        let a = h.tabs[0][0].id;
        let b = h.tabs[1][0].id;
        let rename = |h: &mut Desktop, v, title: &str| {
            let rev = h.workspace.session(v).unwrap().doc().revision;
            h.workspace
                .edit(v, rev, vec![Edit::Rename(title.into())])
                .unwrap();
        };
        h.tab = 0;
        rename(h, a, "C");
        h.save_active(w, c).unwrap();
        rename(h, a, "D");
        h.tab = 1;
        rename(h, b, "C");
        assert!(h.save_active(w, c).is_err());
        assert_eq!(h.disk.pending.len(), 1);
        h.sync(c);
        h.start_autosave(w, c);
    });
    f.settle(cx);
    f.autosave_wait(cx);
    assert!(!f.dirty(cx));
    f.update(cx, |h, _, _| assert!(h.disk.failed.is_empty()));
}

#[gpui::test]
fn shortcuts_available_without_graph(cx: &mut TestAppContext) {
    let f = Fixture::new(cx);
    f.update(cx, |h, w, c| h.open_home(None, w, c));
    f.keys(cx, "cmd-shift-,");
    assert!(f.update(cx, |h, _, _| h.field.as_ref().is_some_and(|f| f.settings)));
    f.keys(cx, "escape");
    assert!(f.update(cx, |h, _, _| h.field.is_none()));
}

#[gpui::test]
fn autosave_overdue_ack_dismisses_its_hint(cx: &mut TestAppContext) {
    check_overdue_hint(cx, "", true);
}

#[gpui::test]
fn autosave_overdue_preserves_validation(cx: &mut TestAppContext) {
    check_overdue_hint(cx, "工作区名称不能为空", true);
}

#[gpui::test]
fn manual_overdue_preserves_validation(cx: &mut TestAppContext) {
    check_overdue_hint(cx, "工作区名称不能为空", false);
}

fn check_overdue_hint(cx: &mut TestAppContext, message: &str, automatic: bool) {
    let dir = tempfile::tempdir().unwrap();
    let f = Fixture::new(cx);
    f.attach(cx, &dir, true);
    f.input(cx, "sample");
    let hold = f.update(cx, |h, w, c| {
        let hold = h.disk.store.as_ref().unwrap().pause();
        if automatic {
            h.autosave_tick(true, w, c);
        } else {
            h.save_active(w, c).unwrap();
        }
        h.status = message.into();
        hold
    });
    let start = std::time::Instant::now();
    while !f.update(cx, |h, _, _| !h.disk.uncertain.is_empty()) {
        assert!(start.elapsed().as_secs() < 6);
        cx.background_executor
            .advance_clock(std::time::Duration::from_millis(30));
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    let status = f.update(cx, |h, _, _| h.status.clone());
    if message.is_empty() {
        assert!(status.starts_with("Pending confirmation"));
    } else {
        assert_eq!(status, message);
    }
    drop(hold);
    f.settle(cx);
    assert!(!f.dirty(cx));
    assert!(f.update(cx, |h, _, _| h.disk.uncertain.is_empty()
        && h.status == message));
}

#[gpui::test]
fn autosave_receipt_never_labels_a_newer_title_saved(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let f = Fixture::new(cx);
    f.attach(cx, &dir, true);
    f.title(cx, "A");
    let hold = f.update(cx, |h, _, _| h.disk.store.as_ref().unwrap().pause());
    f.keys(cx, "cmd-s");
    f.title(cx, "B");
    f.keys(cx, "cmd-s");
    drop(hold);
    f.settle(cx);
    let current = f.doc(cx);
    assert_eq!(current.title, "B");
    assert!(f.dirty(cx));
    f.update(cx, |h, w, c| {
        assert_eq!(
            h.disk.store.as_ref().unwrap().snapshot().unwrap().docs[&current.id].title,
            "A"
        );
        assert!(!h.status.contains("Saved"));
        h.autosave_tick(true, w, c);
    });
    f.settle(cx);
    assert!(!f.dirty(cx));
    f.update(cx, |h, _, _| {
        assert_eq!(
            h.disk.store.as_ref().unwrap().snapshot().unwrap().docs[&current.id],
            current
        );
        assert!(!h.status.contains("Saved r"));
    });
}

#[gpui::test]
fn shared_writing_toolbar(cx: &mut TestAppContext) {
    let (f, _dir) = Fixture::diary(cx);
    let mut vt = gpui::VisualTestContext::from_window(f.window, cx);
    let before = f.doc(cx);
    for width in [680., 727., 728., 1150., 1745.] {
        cx.simulate_window_resize(f.window, size(px(width), px(700.)));
        for _ in 0..3 {
            f.op(cx, Op::Diary);
            f.draw(cx);
            let search = vt.debug_bounds("writing-search").unwrap();
            assert_eq!(search.size, size(px(200.), px(30.)));
            f.op(cx, Op::Resume);
            f.draw(cx);
            assert_eq!(vt.debug_bounds("writing-search"), Some(search));
            let mut right = search.right();
            for label in ["New", "More actions", "Split view", "Commands"] {
                let bounds = vt.debug_bounds(label).unwrap();
                assert_eq!(bounds.size, size(px(28.), px(28.)));
                assert!(bounds.left() >= right && bounds.right() <= px(width));
                right = bounds.right();
            }
            f.op(cx, Op::Tools);
            assert!(vt.debug_bounds("Go to date").is_some());
            f.keys(cx, "escape");
            if width >= 1150. {
                f.op(cx, Op::Sidebar);
                assert!(vt.debug_bounds("Show sidebar").is_some());
                f.op(cx, Op::Sidebar);
            }
        }
    }
    assert_eq!(before, f.doc(cx));
}

#[gpui::test]
fn save_warning_belongs_to_its_page(cx: &mut TestAppContext) {
    let (f, _dir) = Fixture::diary(cx);
    f.input(cx, "day");
    f.op(cx, Op::Save);
    f.settle(cx);
    let first = f.doc(cx).id;
    f.op(cx, Op::New);
    let other = f.doc(cx).id;
    assert_ne!(first, other);
    f.update(cx, |h, _, _| {
        // Model a second pane whose draft is independent of the first.
        assert_eq!(h.tabs.len(), 2);
        let dirty = h.tabs.iter().position(|tab| h.unsaved(tab[0].id)).unwrap();
        let pane = h.tabs.remove(dirty);
        assert!(!h.unsaved(h.tabs[0][0].id));
        h.tabs[0].extend(pane);
        assert_eq!(h.write_state(), "Unsaved");
        let pane = h.tabs[0].split_off(1);
        h.tabs.insert(dirty, pane);
        let original = h.save_warning(other);
        h.disk.failed.insert(first);
        assert_eq!(h.save_warning(first), Some("Save failed · Retry with ⌘S"));
        assert_eq!(h.save_warning(other), original);
        h.disk.failed.insert(other);
        assert_eq!(h.failed_pages().len(), 2);
        assert_eq!(h.save_warning(other), Some("Save failed · Retry with ⌘S"));
        h.disk.failed.remove(&other);
        assert_eq!(h.failed_pages().len(), 1);
        h.disk.uncertain.insert(first);
        assert_eq!(h.save_warning(first), Some("Waiting for save confirmation"));
        assert_eq!(h.save_warning(other), original);
    });
}

#[gpui::test]
fn write_status_tracks_closed_pane_and_duplicate_receipts(cx: &mut TestAppContext) {
    let f = Fixture::new(cx);
    let state = |cx: &mut TestAppContext| f.update(cx, |h, _, _| h.write_state());
    assert_eq!(state(cx), "Unsaved");
    let dir = tempfile::tempdir().unwrap();
    f.attach(cx, &dir, true);
    f.input(cx, "first");
    f.keys(cx, "cmd-d");
    let mut v = gpui::VisualTestContext::from_window(f.window, cx);
    cx.simulate_window_resize(f.window, size(px(1150.), px(710.)));
    f.draw(cx);
    assert!(v.debug_bounds("write-label").is_none());
    cx.simulate_window_resize(f.window, size(px(512.), px(710.)));
    f.draw(cx);
    assert!(v.debug_bounds("write-label").is_none());
    assert!(v.debug_bounds("Unsaved").is_none());
    cx.simulate_window_resize(f.window, size(px(1150.), px(710.)));
    f.draw(cx);
    let original = f.doc(cx);
    let hold = f.update(cx, |h, _, _| h.disk.store.as_ref().unwrap().pause());
    f.keys(cx, "cmd-s");
    let request = f.update(cx, |h, _, _| h.disk.pending[&original.id]);
    assert_eq!(state(cx), "Saving");
    f.keys(cx, "cmd-w end");
    assert_eq!(f.update(cx, |h, _, _| h.tabs[h.tab].len()), 1);
    f.input(cx, " second");
    let latest = f.doc(cx);
    assert!(latest.revision > original.revision);
    drop(hold);
    f.settle(cx);
    assert_eq!(state(cx), "Unsaved");
    let receipt = f.update(cx, |h, _, _| {
        h.disk
            .store
            .as_ref()
            .unwrap()
            .receipt(request)
            .unwrap()
            .unwrap()
    });
    let hold = f.update(cx, |h, _, _| h.disk.store.as_ref().unwrap().pause());
    f.keys(cx, "cmd-s");
    let replay = |cx: &mut TestAppContext| {
        f.update(cx, |h, _, _| {
            h.finished(
                original.id,
                request,
                None,
                original.revision,
                Ok(receipt.clone()),
            )
        })
    };
    replay(cx);
    assert_eq!(state(cx), "Saving");
    drop(hold);
    f.settle(cx);
    replay(cx);
    assert_eq!(state(cx), "Saved");
    assert_eq!(latest, f.doc(cx));
    f.draw(cx);
    assert!(v.debug_bounds("write-label").is_none());
    f.update(cx, |h, _, _| {
        let id = h.active().id;
        assert_eq!(
            h.workspace.session(id).unwrap().saved_revision(),
            Some(latest.revision)
        );
        h.tabs[h.tab][h.side].marked = true;
        assert_eq!(h.write_state(), "Unsaved");
        h.tabs[h.tab][h.side].marked = false;
    });
    f.op(cx, Op::Rename);
    assert_eq!(state(cx), "Unsaved");
    f.keys(cx, "escape");
    assert_eq!(state(cx), "Saved");
    assert_eq!(latest, f.doc(cx));
}

#[gpui::test]
fn search_popover_keeps_editor_in_place(cx: &mut TestAppContext) {
    for mode in 0..4 {
        let (f, _dir) = Fixture::diary(cx);
        cx.simulate_window_resize(f.window, size(px(1150.), px(760.)));
        if mode != 0 {
            f.input(cx, "needle 👩‍🔬");
            if mode >= 2 {
                f.op(cx, Op::Split);
                if mode == 3 {
                    f.op(cx, Op::Other);
                }
            }
        }
        f.draw(cx);
        let origin = |cx: &mut TestAppContext| {
            f.update(cx, |h, _, c| {
                let view = h.daily.blank.as_ref().unwrap_or(&h.active().view);
                let view = view.read(c);
                let row = view.document().blocks()[0].id();
                view.query(RowBounds(row)).unwrap().origin
            })
        };
        let before = origin(cx);
        let draft = f.doc(cx);
        let point = f.focus_point(cx);
        let mut v = gpui::VisualTestContext::from_window(f.window, cx);
        for i in 0..3 {
            if i == 1 {
                let bounds = v.debug_bounds("writing-search").unwrap();
                v.simulate_click(bounds.center(), Default::default());
                f.draw(cx);
            } else {
                f.keys(cx, "cmd-f");
            }
            f.input(cx, "needle");
            let panel = v.debug_bounds("search-popover").unwrap();
            if mode >= 2 {
                let left = f.update(cx, |h, _, _| h.side == 0);
                let center = (px(1150.) + px(appearance::RAIL)) / 2.;
                assert!(if left {
                    panel.right() <= center
                } else {
                    panel.left() >= center
                });
            }
            for action in ["down up", "escape"] {
                f.keys(cx, action);
                let after = origin(cx);
                assert!(
                    (after.x - before.x).abs() <= px(2.) && (after.y - before.y).abs() <= px(2.),
                    "{mode} {before:?} {after:?}"
                );
            }
            assert_eq!(draft, f.doc(cx));
            assert_eq!(point, f.focus_point(cx));
            assert!(v.debug_bounds("search-popover").is_none());
        }
    }
}

#[gpui::test]
fn search_popover_paging_and_guarded_creation(cx: &mut TestAppContext) {
    let f = Fixture::new(cx);
    let lines = (0..20)
        .map(|i| format!("研发 👩‍🔬 {i}"))
        .collect::<Vec<_>>()
        .join("\n");
    cx.update(|c| c.write_to_clipboard(ClipboardItem::new_string(lines)));
    f.keys(cx, "cmd-v");
    let old = f.doc(cx);
    assert_eq!(f.search(cx, "研发").len(), 20);
    let create = |cx: &mut TestAppContext| {
        f.update(cx, |h, _, _| {
            let field = h.field.as_ref().unwrap();
            Op::CreateFound(
                field.view.entity_id(),
                field.search.as_ref().unwrap().generation,
            )
        })
    };
    let stale = create(cx);
    f.keys(cx, "pagedown pagedown down enter");
    assert_eq!(f.focus_point(cx).block, old.blocks[17].id);
    f.keys(cx, "cmd-f");
    f.input(cx, "中文 new");
    let stale_query = create(cx);
    f.input(cx, " page 👩‍🔬");
    f.op(cx, stale);
    f.op(cx, stale_query);
    assert_eq!(old, f.doc(cx));
    let fresh = create(cx);
    let mut v = gpui::VisualTestContext::from_window(f.window, cx);
    let row = v.debug_bounds("create-result").unwrap();
    v.simulate_click(row.center(), Default::default());
    f.draw(cx);
    assert_eq!(f.doc(cx).title, "中文 new page 👩‍🔬");
    f.op(cx, fresh);
    for q in ["  ", "中文 new page 👩‍🔬"] {
        f.search(cx, q);
        assert!(v.debug_bounds("create-result").is_none());
        f.keys(cx, "cmd-enter escape");
    }
    assert_eq!(f.update(cx, |h, _, _| h.tabs.len()), 2);
}

#[test]
fn search_snippet_preserves_graphemes() {
    let search = search::Search {
        query: "needle".into(),
        ..Default::default()
    };
    let prefix = "👩‍🔬".repeat(21);
    let suffix = "e\u{301}".repeat(80);
    let hit = libraline_core::graph::Hit {
        title: "Title".into(),
        path: vec![],
        preview: format!("{prefix}needle{suffix}"),
        target: libraline_core::graph::Target::row(Id::encode([1; 12]), Id::encode([2; 12])),
    };
    assert_eq!(
        search.snippet(&hit),
        format!("…{}needle{}…", "👩‍🔬".repeat(16), "e\u{301}".repeat(46))
    );
}

#[gpui::test]
fn slash_modes_and_stale_mouse_rows(cx: &mut TestAppContext) {
    let f = Fixture::new(cx);
    f.input(cx, "body");
    f.keys(cx, "home /");
    let old = f.doc(cx);
    let contains_backup = |cx: &mut TestAppContext| {
        f.update(cx, |h, _, _| {
            h.field
                .as_ref()
                .unwrap()
                .palette
                .as_ref()
                .unwrap()
                .entries()
                .iter()
                .any(|(_, _, op)| matches!(op, Op::Backup))
        })
    };
    assert!(!contains_backup(cx));
    let stale = f.update(cx, |h, _, _| {
        let field = h.field.as_ref().unwrap();
        Op::Execute(
            0,
            field.view.entity_id(),
            field.palette.as_ref().unwrap().generation,
        )
    });
    f.input(cx, "backup");
    assert!(contains_backup(cx));
    f.keys(cx, "escape cmd-/");
    assert!(contains_backup(cx));
    f.keys(cx, "escape /");
    f.op(cx, stale);
    assert_eq!(old, f.doc(cx));
    assert!(!contains_backup(cx));
    f.input(cx, "search view");
    assert_eq!(commands::command_row("Find", Op::Search).0, "Find");
    f.keys(cx, "enter");
    assert!(f.update(cx, |h, _, _| h.field.as_ref().unwrap().search.is_some()));
    f.keys(cx, "escape");
    assert_eq!(old, f.doc(cx));
}

#[gpui::test]
fn slash_click_visible_rows_and_keyboard(cx: &mut TestAppContext) {
    for i in [0usize, 4, 8] {
        let (f, _dir) = Fixture::diary(cx);
        cx.simulate_window_resize(f.window, size(px(1150.), px(760.)));
        let mut v = gpui::VisualTestContext::from_window(f.window, cx);
        f.input(cx, "test");
        let original = f.doc(cx);
        f.keys(cx, "home /");
        f.draw(cx);
        let menu = v.debug_bounds("palette").unwrap();
        assert!((menu.size.height - px(298.)).abs() <= px(2.));
        assert!((menu.size.width - px(400.)).abs() <= px(2.));
        let row = v.debug_bounds(format!("slash-row-{i}").leak()).unwrap();
        assert!((row.size.height - px(32.)).abs() <= px(1.));
        assert!(row.top() >= menu.top() && row.bottom() <= menu.bottom());
        v.simulate_click(row.center(), Default::default());
        f.draw(cx);
        let clicked = f.doc(cx);
        assert_ne!(clicked.blocks, original.blocks);
        f.keys(cx, "cmd-z");
        assert_eq!(original.blocks, f.doc(cx).blocks);
        f.keys(cx, "home /");
        for _ in 0..=i {
            f.keys(cx, "down");
        }
        f.keys(cx, "up enter");
        assert_eq!(clicked.blocks, f.doc(cx).blocks);
    }
}

impl Fixture {
    fn bullet_point(&self, cx: &mut TestAppContext, index: usize) -> gpui::Point<gpui::Pixels> {
        self.update(cx, |h, _, c| {
            let view = h.active().view.read(c);
            let row = &view.document().blocks()[index];
            let rect = view.query(RowBounds(row.id())).unwrap();
            rect.origin + gpui::point(px(row.style().indent_start_pt * 4. / 3. - 13.), px(10.5))
        })
    }
    fn right_click(&self, cx: &mut TestAppContext, pos: gpui::Point<gpui::Pixels>) {
        let mut v = gpui::VisualTestContext::from_window(self.window, cx);
        v.simulate_mouse_down(pos, gpui::MouseButton::Right, Default::default());
        v.simulate_mouse_up(pos, gpui::MouseButton::Right, Default::default());
        self.draw(cx);
    }
}
#[gpui::test]
fn bullet_hit_and_keyboard(cx: &mut TestAppContext) {
    let f = Fixture::new(cx);
    cx.update(|c| {
        c.write_to_clipboard(ClipboardItem::new_string(
            "first\nsecond\n    child\nlast".into(),
        ))
    });
    f.keys(cx, "cmd-v");
    let doc = f.doc(cx);
    let old = f.focus_point(cx);
    let pos = f.bullet_point(cx, 1);
    let opened = |cx: &mut TestAppContext| f.update(cx, |h, _, _| h.bullet_menu.is_some());
    for (x, y) in [(0., 0.), (5., 0.), (-5., 0.), (0., -5.), (0., 5.)] {
        f.right_click(cx, pos + gpui::point(px(x), px(y)));
        assert!(opened(cx), "{pos:?} {x} {y}");
        f.keys(cx, "escape");
        assert!(!opened(cx));
        assert_eq!(f.focus_point(cx), old);
    }
    f.right_click(cx, pos + gpui::point(px(14.), px(0.)));
    assert!(!opened(cx));
    let first = f.bullet_point(cx, 0);
    f.right_click(cx, first);
    f.right_click(cx, pos);
    let behind = f.bullet_point(cx, 2);
    let mut popup = gpui::VisualTestContext::from_window(f.window, cx);
    assert!(
        popup
            .debug_bounds("bullet-popup")
            .unwrap()
            .contains(&behind)
    );
    f.right_click(cx, behind);
    f.keys(cx, "down enter");
    assert_eq!(doc, f.doc(cx));
    assert_eq!(f.focus_point(cx).block, doc.blocks[1].id);
    assert!(f.update(cx, |h, _, _| {
        !h.active().map.rows.contains(&doc.blocks[2].id)
    }));
    f.keys(cx, "shift-f10 down enter");
    assert!(f.update(cx, |h, _, _| {
        h.active().map.rows.contains(&doc.blocks[2].id)
    }));
    f.right_click(cx, pos);
    let mut v = gpui::VisualTestContext::from_window(f.window, cx);
    let click = v.debug_bounds("bullet-action-6").unwrap().center();
    v.simulate_click(click, Default::default());
    f.draw(cx);
    assert_eq!(f.doc(cx).blocks[1].content.style, libraline_core::Style::H2);
    f.keys(cx, "cmd-z");
    assert_eq!(f.doc(cx).blocks, doc.blocks);
}

#[gpui::test]
fn bullet_scrolled_right_and_stale(cx: &mut TestAppContext) {
    let f = Fixture::new(cx);
    cx.simulate_window_resize(f.window, size(px(1150.), px(760.)));
    let lines = (0..=60)
        .map(|n| format!("{}line {n}", "    ".repeat(n)))
        .collect::<Vec<_>>()
        .join("\n");
    cx.update(|c| c.write_to_clipboard(ClipboardItem::new_string(lines)));
    f.keys(cx, "cmd-v cmd-d");
    if f.state(cx).0 == 0 {
        f.keys(cx, "cmd-j");
    }
    let doc = f.doc(cx);
    assert_eq!(doc.blocks[60].depth, 60);
    f.select(cx, Selection::caret(Point::new(doc.blocks[60].id, 0)));
    f.update(cx, |h, _, c| {
        h.active()
            .view
            .update(c, |v, c| projection::scroll_to(v, 100000., c))
    });
    f.draw(cx);
    let pos = f.bullet_point(cx, 60);
    f.right_click(cx, pos);
    assert!(f.update(cx, |h, _, _| h.bullet_menu.is_some()));
    f.keys(cx, "down down enter");
    assert_eq!(f.focus_point(cx).block, doc.blocks[60].id);
    assert_ne!(f.doc(cx).blocks[60], doc.blocks[60]);
    f.keys(cx, "cmd-z");
    assert_eq!(f.doc(cx).blocks, doc.blocks);
    let pos = f.bullet_point(cx, 60);
    f.right_click(cx, pos);
    f.update(cx, |h, _, c| {
        assert!(h.bullet_menu.is_some());
        h.workspace
            .edit(
                h.active().id,
                h.active().map.revision,
                vec![Edit::Delete(doc.blocks[60].id)],
            )
            .unwrap();
        h.sync(c)
    });
    let truncated = f.doc(cx);
    f.draw(cx);
    let mut v = gpui::VisualTestContext::from_window(f.window, cx);
    assert!(v.debug_bounds("stale-block-menu").is_some());
    assert!(v.debug_bounds("bullet-action-3").is_none());
    f.keys(cx, "down down enter");
    assert_eq!(truncated, f.doc(cx));
}
#[gpui::test]
fn bullet_mounted_day(cx: &mut TestAppContext) {
    let (f, _dir, day) = Fixture::stream_sample(cx, 10, 1, false);
    let older = day - chrono::Duration::days(1);
    let mut v = gpui::VisualTestContext::from_window(f.window, cx);
    let before = f.doc(cx);
    let b = v.debug_bounds(format!("daily-{older}").leak()).unwrap();
    f.right_click(cx, b.origin + gpui::point(px(13.5), px(10.5)));
    assert!(f.update(cx, |h, _, _| h.bullet_menu.is_some()), "{b:?}");
    f.keys(cx, "down down enter");
    assert_eq!(daily::title(older), f.doc(cx).title);
    assert_ne!(f.doc(cx).id, before.id);
    assert_eq!(
        f.update(cx, |h, _, _| h
            .workspace
            .documents()
            .find(|d| d.id == before.id)
            .unwrap()
            .clone()),
        before
    );
}

#[gpui::test]
fn bullet_ime_and_copy(cx: &mut TestAppContext) {
    let f = Fixture::new(cx);
    f.input(cx, "source");
    f.keys(cx, "enter");
    f.input(cx, "original");
    let selection = f.focus_point(cx);
    let d = f.doc(cx);
    let point = f.bullet_point(cx, 0);
    f.right_click(cx, point);
    f.keys(cx, "down enter");
    assert_eq!(f.doc(cx), d);
    assert_eq!(f.focus_point(cx), selection);
    assert_eq!(selection.block, d.blocks[1].id);
    f.update(cx, |h, _, c| {
        let item = c.read_from_clipboard().unwrap();
        let expected = format!("libraline/ref/{}/{}", d.id, d.blocks[0].id);
        assert_eq!(item.metadata(), Some(&expected));
        assert_eq!(h.clipboard.as_ref().unwrap().0, expected);
        assert_eq!(item.text().unwrap(), h.clipboard.as_ref().unwrap().1.text());
    });
    assert!(f.update(cx, |h, _, _| h.status.contains(&d.blocks[0].id.to_string())));
    f.update(cx, |h, w, c| {
        h.active().view.update(c, |v, c| {
            v.replace_and_mark_text_in_range(None, "nihao", Some(5..5), w, c);
        })
    });
    f.draw(cx);
    f.right_click(cx, point);
    f.update(cx, |h, w, c| {
        assert!(h.bullet_menu.is_none());
        h.active().view.update(c, |v, c| {
            assert!(v.marked_text_range(w, c).is_some());
            v.replace_text_in_range(None, "你好", w, c);
        });
    });
    f.draw(cx);
    assert_eq!(f.state(cx).1, ["source", "original你好"]);
}

#[gpui::test]
fn hotkeys_filter_keeps_graph_name_separate(cx: &mut TestAppContext) {
    let (f, _dir) = Fixture::diary(cx);
    let before = f.doc(cx);
    let mut v = gpui::VisualTestContext::from_window(f.window, cx);
    for width in [680., 1150.] {
        cx.simulate_window_resize(f.window, size(px(width), px(760.)));
        let original = f.update(cx, |h, _, _| h.prefs.name.clone());
        f.op(cx, Op::Settings);
        f.input(cx, "Draft name");
        let tab = v.debug_bounds("Hotkeys").unwrap();
        v.simulate_click(tab.center(), Default::default());
        f.draw(cx);
        f.input(cx, "复制子树");
        assert!(v.debug_bounds("hotkey-Copy subtree").is_some());
        assert!(v.debug_bounds("hotkey-Commands").is_none());
        f.keys(cx, "enter");
        assert_eq!(f.update(cx, |h, _, _| h.prefs.name.clone()), original);
        f.keys(cx, "cmd-a");
        f.input(cx, "Commands");
        assert!(v.debug_bounds("hotkey-Commands").is_some());
        for (query, row) in [
            ("⌘F", "hotkey-Search hotkeys"),
            ("Tab", "hotkey-Switch settings section"),
            ("⇧Tab", "hotkey-Switch settings section"),
            ("⌥⌘2", "hotkey-Headings 1–3"),
            ("⌥⌘3", "hotkey-Headings 1–3"),
        ] {
            f.keys(cx, "cmd-a");
            f.input(cx, query);
            assert!(v.debug_bounds(row).is_some());
        }
        f.keys(cx, "escape");
        assert!(f.update(cx, |h, _, _| h.field.is_none() && h.prefs.name == original));
        f.op(cx, Op::Settings);
        f.keys(cx, "tab");
        assert!(v.debug_bounds("hotkey-Commands").is_some());
        f.keys(cx, "shift-tab");
        f.input(cx, "Working");
        f.keys(cx, "cmd-f");
        f.input(cx, "bold");
        assert!(v.debug_bounds("hotkey-Bold").is_some());
        let tab = v.debug_bounds("Preferences").unwrap();
        v.simulate_click(tab.center(), Default::default());
        f.draw(cx);
        f.keys(cx, "enter");
        assert_eq!(f.update(cx, |h, _, _| h.prefs.name.clone()), "Working");
        assert_eq!(before, f.doc(cx));
    }
}

#[gpui::test]
fn hotkeys_without_graph(cx: &mut TestAppContext) {
    let f = Fixture::new(cx);
    f.op(cx, Op::Settings);
    f.keys(cx, "cmd-f");
    f.input(cx, "find");
    let mut v = gpui::VisualTestContext::from_window(f.window, cx);
    assert!(v.debug_bounds("hotkey-Find a page or block").is_some());
    f.keys(cx, "escape");
    assert!(f.update(cx, |h, _, _| h.field.is_none()));
}

#[gpui::test]
fn bullet_small_window_keyboard_scroll(cx: &mut TestAppContext) {
    let f = Fixture::new(cx);
    f.input(cx, "line");
    cx.simulate_window_resize(f.window, size(px(680.), px(180.)));
    f.draw(cx);
    f.keys(cx, "shift-f10 up");
    f.draw(cx);
    let mut v = gpui::VisualTestContext::from_window(f.window, cx);
    let menu = v.debug_bounds("bullet-popup").unwrap();
    let row = v.debug_bounds("bullet-action-7").unwrap();
    assert!(
        row.top() >= menu.top() && row.bottom() <= menu.bottom(),
        "{menu:?} {row:?}"
    );
    f.keys(cx, "enter");
    assert_eq!(f.doc(cx).blocks[0].content.style, libraline_core::Style::H3);
}

#[gpui::test]
fn all_pages_v3_table(cx: &mut TestAppContext) {
    use libraline_core::graph::Target;
    let dir = tempfile::tempdir().unwrap();
    let f = Fixture::new(cx);
    f.attach(cx, &dir, true);
    let snapshot = |cx: &mut TestAppContext| {
        f.update(cx, |h, _, _| {
            h.field
                .as_ref()
                .unwrap()
                .search
                .as_ref()
                .unwrap()
                .pages
                .as_ref()
                .unwrap()
                .snapshot()
        })
    };
    f.op(cx, Op::Pages);
    assert!(snapshot(cx).is_empty());
    f.keys(cx, "escape");
    f.title(cx, "潮汐站 71");
    f.input(cx, &format!("{}风速 3 m/s", " ".repeat(105)));
    f.keys(cx, "cmd-s");
    f.settle(cx);
    let target = f.doc(cx);
    f.keys(cx, "cmd-n");
    f.title(cx, "手册");
    for label in ["a ", " ", "b "] {
        if label == "b " {
            f.keys(cx, "enter");
        }
        f.input(cx, label);
        f.input(cx, "[[潮汐");
        f.choose(cx, Target::page(target.id));
    }
    f.keys(cx, "enter");
    f.input(cx, "另一个提法：潮汐站 71 在北岸");
    f.keys(cx, "cmd-s");
    f.settle(cx);
    let guide = f.doc(cx);
    assert_eq!(guide.blocks.len(), 3);
    let mut v = gpui::VisualTestContext::from_window(f.window, cx);
    for width in [1150., 680.] {
        cx.simulate_window_resize(f.window, size(px(width), px(760.)));
        f.draw(cx);
        let open = if width > 700. {
            v.debug_bounds("pages-sidebar").unwrap()
        } else {
            let p = v.debug_bounds("More actions").unwrap().center();
            v.simulate_click(p, Default::default());
            f.draw(cx);
            v.debug_bounds("All Pages").unwrap()
        };
        v.simulate_click(open.center(), Default::default());
        f.draw(cx);
        let data = snapshot(cx);
        assert_eq!(data.len(), 2);
        assert_eq!(data[0].0, guide.id);
        assert_eq!(
            data[1],
            (target.id, "风速 3 m/s".to_owned(), 1, 2, target.revision)
        );
        assert_ne!(target.revision, guide.revision);
        for (header, ascending) in [
            ("order-Blocks", [target.id, guide.id]),
            ("order-Backlinks", [guide.id, target.id]),
            ("order-Title", [guide.id, target.id]),
            (
                "order-Revision",
                if target.revision < guide.revision {
                    [target.id, guide.id]
                } else {
                    [guide.id, target.id]
                },
            ),
        ] {
            for ids in [ascending, [ascending[1], ascending[0]]] {
                let p = v.debug_bounds(header).unwrap().center();
                v.simulate_click(p, Default::default());
                f.draw(cx);
                assert_eq!(
                    snapshot(cx).iter().map(|row| row.0).collect::<Vec<_>>(),
                    ids,
                    "{header}"
                );
            }
        }
        f.input(cx, "not-found");
        assert!(snapshot(cx).is_empty());
        f.keys(cx, "enter escape");
        assert_eq!(f.doc(cx), guide);
        f.keys(cx, "cmd-shift-b");
        assert!(f.update(cx, |h, _, _| h.nav.is_some()));
        f.keys(cx, "escape");
        f.op(cx, Op::Pages);
        f.input(cx, "风速");
        assert_eq!(snapshot(cx).len(), 1);
        if width > 700. {
            f.keys(cx, "enter");
        } else {
            let p = v.debug_bounds("page-0").unwrap().center();
            v.simulate_click(p, Default::default());
            f.draw(cx);
        }
        assert_eq!(f.doc(cx), target);
        f.keys(cx, "cmd-,");
        assert_eq!(f.doc(cx), guide);
    }
    f.keys(cx, "enter");
    f.input(cx, "unsaved");
    let changed = f.doc(cx);
    f.op(cx, Op::Pages);
    let rows = snapshot(cx);
    assert_eq!(rows[0].2, 4);
    assert_eq!(rows[0].4, changed.revision);
    f.keys(cx, "escape");
    assert_eq!(f.doc(cx), changed);
}

impl Fixture {
    fn shift_link(&self, cx: &mut TestAppContext, index: usize) {
        let p = self.bullet_point(cx, index) + gpui::point(px(21.), px(0.));
        let mut v = gpui::VisualTestContext::from_window(self.window, cx);
        v.simulate_click(
            p,
            gpui::Modifiers {
                shift: true,
                ..Default::default()
            },
        );
        self.draw(cx);
    }
}
#[gpui::test]
fn paired_reference_returns(cx: &mut TestAppContext) {
    use libraline_core::graph::Target;
    let dir = tempfile::tempdir().unwrap();
    let f = Fixture::new(cx);
    f.attach(cx, &dir, true);
    cx.simulate_window_resize(f.window, size(px(1160.), px(780.)));
    f.title(cx, "Station");
    f.input(cx, "wind 3 m/s");
    f.keys(cx, "cmd-s");
    f.settle(cx);
    let station = f.doc(cx);
    f.keys(cx, "cmd-n");
    f.title(cx, "Guide");
    f.input(cx, "((wind");
    f.choose(cx, Target::row(station.id, station.blocks[0].id));
    f.keys(cx, "cmd-s");
    f.settle(cx);
    let guide = f.doc(cx);
    f.keys(cx, "cmd-n");
    f.title(cx, "Source");
    f.input(cx, "[[Gui");
    f.choose(cx, Target::page(guide.id));
    f.keys(cx, "cmd-s");
    f.settle(cx);
    let source = f.doc(cx);
    f.keys(cx, "cmd-d cmd-j");
    let sides = |cx: &mut TestAppContext| {
        f.update(cx, |h, _, _| {
            h.columns()
                .into_iter()
                .map(|(t, i)| h.tabs[t][i].id)
                .collect::<Vec<_>>()
        })
    };
    let old = sides(cx);
    assert_eq!(old.len(), 2);
    let anchor = f.focus_point(cx);
    f.keys(cx, "cmd-shift-b");
    assert!(f.update(cx, |h, w, _| h.nav_docked(w.viewport_size().width.into())));
    f.shift_link(cx, 0);
    assert!(f.update(cx, |h, _, _| h.nav.is_none()));
    assert_eq!(f.doc(cx).id, guide.id);
    let ab = sides(cx);
    assert_eq!(ab[0], old[0]);
    assert_ne!(ab[1], old[1]);
    let mut v = gpui::VisualTestContext::from_window(f.window, cx);
    for width in [727., 728., 1160.] {
        cx.simulate_window_resize(f.window, size(px(width), px(780.)));
        f.draw(cx);
        assert_eq!(v.debug_bounds("page-title-0").is_some(), width >= 728.);
        assert!(v.debug_bounds("page-title-1").is_some());
        assert_eq!(sides(cx), ab);
    }
    f.shift_link(cx, 0);
    assert_eq!(f.doc(cx).id, station.id);
    assert_eq!(f.focus_point(cx).block, station.blocks[0].id);
    f.input(cx, "北岸 ");
    f.update(cx, |h, _, c| {
        let (t, i) = h.columns()[1];
        let view = h.tabs[t][i].view.read(c);
        let object = &view.document().blocks()[0]
            .kind()
            .inline_content()
            .unwrap()
            .objects[0]
            .object;
        assert!(
            object
                .read_data::<inline_link::Reference>()
                .unwrap()
                .0
                .contains("北岸 wind 3 m/s"),
            "{object:?}"
        );
    });
    let edited = f.doc(cx);
    assert_eq!(edited.blocks[0].content.body.plain(), "北岸 wind 3 m/s");
    f.keys(cx, "cmd-,");
    assert_eq!(sides(cx), ab);
    assert_eq!(f.doc(cx), guide);
    f.keys(cx, "cmd-,");
    assert_eq!(sides(cx), old);
    assert_eq!(f.doc(cx), source);
    assert_eq!(f.focus_point(cx), anchor);
    f.keys(cx, "cmd-.");
    assert_eq!(
        f.update(cx, |h, _, _| h.active().root),
        Some(source.blocks[0].id)
    );
    f.shift_link(cx, 0);
    assert_eq!(f.doc(cx), guide);
    f.keys(cx, "cmd-j cmd-,");
    assert_eq!(sides(cx), old);
    assert_eq!(
        f.update(cx, |h, _, _| h.active().root),
        Some(source.blocks[0].id)
    );
    f.keys(cx, "cmd-,");
    assert_eq!(f.update(cx, |h, _, _| h.active().root), None);
    f.shift_link(cx, 0);
    assert_eq!(f.doc(cx), guide);
    f.keys(cx, "cmd-j cmd-.");
    assert_eq!(
        f.update(cx, |h, _, _| h.active().root),
        Some(source.blocks[0].id)
    );
    f.keys(cx, "cmd-,");
    assert_eq!(sides(cx), ab);
    assert_eq!(f.update(cx, |h, _, _| h.active().root), None);
    f.keys(cx, "cmd-,");
    assert_eq!(sides(cx), old);
    // Revisit A through the opposite pane, zoom and restore its older focus.
    f.keys(cx, "cmd-.");
    f.shift_link(cx, 0);
    assert_eq!(f.doc(cx), guide);
    f.update(cx, |h, w, c| {
        let p = h.active();
        assert!(h.click_link(
            p.view.entity_id(),
            p.map.revision,
            inline_link::Destination::Reference(Target::row(source.id, source.blocks[0].id)),
            true,
            w,
            c
        ));
    });
    f.draw(cx);
    assert_eq!(f.doc(cx), source);
    f.keys(cx, "cmd-. cmd-, cmd-,");
    assert_eq!(f.doc(cx), guide);
    f.keys(cx, "cmd-j cmd-,");
    assert_eq!(sides(cx), old);
    assert_eq!(
        f.update(cx, |h, _, _| h.active().root),
        Some(source.blocks[0].id)
    );
    f.keys(cx, "cmd-,");
    f.update(cx, |h, w, c| h.start_autosave(w, c));
    f.shift_link(cx, 0);
    f.keys(cx, "cmd-j");
    f.input(cx, "mark");
    let new_source = f.doc(cx);
    f.keys(cx, "cmd-j");
    f.input(cx, "heading");
    let new_guide = f.doc(cx);
    assert_eq!(new_source.id, source.id);
    assert_eq!(new_guide.id, guide.id);
    let mut expected_source = source.blocks[0].content.body.clone();
    expected_source.0.push(libraline_core::Span::Text(
        "mark".into(),
        Default::default(),
    ));
    let mut expected_guide = guide.blocks[0].content.body.clone();
    expected_guide.0.insert(
        0,
        libraline_core::Span::Text("heading".into(), Default::default()),
    );
    assert_eq!(new_source.blocks.len(), 1);
    assert_eq!(new_guide.blocks.len(), 1);
    assert_eq!(new_source.blocks[0].content.body, expected_source);
    assert_eq!(new_guide.blocks[0].content.body, expected_guide);
    f.keys(cx, "cmd-j cmd-w");
    assert_eq!(sides(cx), old);
    assert_eq!(f.doc(cx), new_source);
    f.autosave_wait(cx);
    f.update(cx, |h, _, _| drop(h.disk.store.take()));
    let db = libraline_service::NoteService::open(dir.path()).unwrap();
    let after = db.snapshot().unwrap();
    for d in [edited, new_source, new_guide] {
        assert_eq!(after.docs[&d.id], d);
    }
}

#[gpui::test]
fn paired_reference_same_document(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let f = Fixture::new(cx);
    f.attach(cx, &dir, true);
    cx.simulate_window_resize(f.window, size(px(1160.), px(780.)));
    f.title(cx, "Station");
    f.input(cx, "wind 3 m/s");
    f.keys(cx, "cmd-s");
    f.settle(cx);
    let d = f.doc(cx);
    f.keys(cx, "enter");
    f.input(cx, "((wind");
    f.choose(cx, libraline_core::graph::Target::row(d.id, d.blocks[0].id));
    let before = f.doc(cx);
    let caret = f.focus_point(cx);
    f.shift_link(cx, 1);
    assert_eq!(f.focus_point(cx).block, d.blocks[0].id);
    assert!(f.update(cx, |h, _, _| h.current_pair().is_some() && h.side == 1));
    f.input(cx, "风");
    assert_ne!(f.doc(cx).blocks, before.blocks);
    f.keys(cx, "cmd-j cmd-z");
    assert_eq!(f.doc(cx).blocks, before.blocks);
    f.keys(cx, "cmd-w");
    assert!(f.update(cx, |h, _, _| h.current_pair().is_none()
        && h.tabs[h.tab].len() == 1));
    assert_eq!(f.focus_point(cx), caret);
    f.select(cx, Selection::caret(Point::new(d.blocks[0].id, 0)));
    f.op(cx, Op::Delete);
    let missing = f.doc(cx);
    let consumed = f.update(cx, |h, w, c| {
        let p = h.active();
        h.click_link(
            p.view.entity_id(),
            p.map.revision,
            inline_link::Destination::Reference(libraline_core::graph::Target::row(
                d.id,
                d.blocks[0].id,
            )),
            true,
            w,
            c,
        )
    });
    assert!(!consumed);
    f.shift_link(cx, 0);
    assert_eq!(missing, f.doc(cx));
    assert!(f.update(cx, |h, _, _| h.current_pair().is_none()));
}

#[gpui::test]
fn paired_reference_daily(cx: &mut TestAppContext) {
    let (f, _dir) = Fixture::diary(cx);
    cx.simulate_window_resize(f.window, size(px(1150.), px(760.)));
    f.op(cx, Op::New);
    f.title(cx, "Station");
    f.input(cx, "wind 3 m/s");
    f.keys(cx, "cmd-s");
    f.settle(cx);
    let d = f.doc(cx);
    f.op(cx, Op::Diary);
    f.input(cx, "[[Station");
    f.choose(cx, libraline_core::graph::Target::page(d.id));
    let before = f.doc(cx);
    let state = |cx: &mut TestAppContext| {
        f.update(cx, |h, _, _| {
            let flow = h.daily.flow.borrow();
            (h.daily.current, flow.top, flow.offset)
        })
    };
    let old = state(cx);
    let caret = f.focus_point(cx);
    assert!(old.0.is_some());
    let pos = f.bullet_point(cx, 0) + gpui::point(px(24.), px(0.));
    let mut v = gpui::VisualTestContext::from_window(f.window, cx);
    v.simulate_mouse_move(pos, None, Default::default());
    f.draw(cx);
    v.simulate_click(pos, Default::default());
    f.draw(cx);
    assert_eq!(f.doc(cx).id, d.id);
    assert!(f.update(cx, |h, _, _| h.current_pair().is_none()));
    f.keys(cx, "cmd-,");
    assert_eq!(f.doc(cx), before);
    assert_eq!(state(cx), old);
    f.keys(cx, "end");
    f.shift_link(cx, 0);
    assert_eq!(f.doc(cx).id, d.id);
    assert!(state(cx).0.is_none());
    assert!(f.update(cx, |h, _, _| h.current_pair().is_some()));
    f.keys(cx, "cmd-,");
    assert_eq!(f.doc(cx), before);
    assert_eq!(state(cx), old);
    assert_eq!(f.focus_point(cx), caret);
    f.shift_link(cx, 0);
    assert!(f.update(cx, |h, _, _| h.current_pair().is_some()));
    f.op(cx, Op::Diary);
    assert!(f.update(cx, |h, _, _| h.pair.is_none() && h.daily.current == old.0));
    f.op(cx, Op::SingleDay(old.0.unwrap(), Some(before.id)));
    assert!(f.update(cx, |h, _, _| h.current_pair().is_none()
        && h.daily.current.is_none()));

    f.keys(cx, "cmd-s");
    f.settle(cx);
    f.keys(cx, "enter");
    let day = f.doc(cx);
    let id = day.blocks[1].id;
    f.update(cx, |h, _, c| {
        h.workspace
            .edit(
                h.active().id,
                day.revision,
                vec![Edit::Replace(
                    id,
                    0..0,
                    libraline_core::Body(vec![
                        libraline_core::graph::Target::row(day.id, day.blocks[0].id)
                            .span(String::new()),
                    ]),
                )],
            )
            .unwrap();
        h.sync(c);
    });
    f.draw(cx);
    f.shift_link(cx, 1);
    assert!(f.update(cx, |h, _, _| h.current_pair().is_some()
        && h.tabs[h.tab].len() == 2));
    f.op(cx, Op::Diary);
    assert!(f.update(cx, |h, _, _| h.daily.current == old.0
        && h.tabs[h.tab].len() == 1));
    f.op(cx, Op::SingleDay(old.0.unwrap(), Some(before.id)));
    assert!(f.update(cx, |h, _, _| h.daily.current.is_none()
        && !h.paired()
        && h.columns().len() == 1));
}

#[gpui::test]
fn linked_sources_v3(cx: &mut TestAppContext) {
    use libraline_core::graph::Target;
    let dir = tempfile::tempdir().unwrap();
    let f = Fixture::new(cx);
    f.attach(cx, &dir, true);
    f.title(cx, "潮汐站 71");
    f.input(cx, "风速 3 m/s");
    f.keys(cx, "cmd-s");
    f.settle(cx);
    let d = f.doc(cx);
    let t = Target::page(d.id);
    let block = Target::row(d.id, d.blocks[0].id);
    f.keys(cx, "cmd-n");
    f.title(cx, "手册");
    f.input(cx, "a ");
    f.keys(cx, "enter");
    f.input(cx, "b ");
    f.keys(cx, "tab enter shift-tab");
    f.input(cx, "另一个提法：潮汐站 71 在北岸");
    let manual = f.doc(cx);
    let [a, b, _] = manual.blocks.as_slice() else {
        panic!()
    };
    assert_eq!(b.depth, 1);
    f.update(cx, |h, _, c| {
        h.workspace
            .edit(
                h.active().id,
                manual.revision,
                vec![
                    Edit::Replace(
                        a.id,
                        2..2,
                        libraline_core::Body(vec![t.span(String::new()), t.span("Alias".into())]),
                    ),
                    Edit::Replace(
                        b.id,
                        2..2,
                        libraline_core::Body(vec![
                            t.span(String::new()),
                            block.span(String::new()),
                        ]),
                    ),
                ],
            )
            .unwrap();
        h.sync(c)
    });
    f.keys(cx, "cmd-s");
    f.settle(cx);
    let source = f.doc(cx);
    f.update(cx, |h, w, c| {
        h.jump(t, c).unwrap();
        h.focus(w, c);
    });
    f.draw(cx);
    let click = |cx: &mut TestAppContext, name: &'static str| {
        let mut v = gpui::VisualTestContext::from_window(f.window, cx);
        let p = v.debug_bounds(name).unwrap().center();
        v.simulate_click(p, Default::default());
        f.draw(cx);
    };
    click(cx, "toggle-links");
    let rows = |cx: &mut TestAppContext, target| f.update(cx, |h, _, _| h.incoming(target));
    let old = rows(cx, t);
    assert_eq!(
        old.iter().map(|r| r.1.target).collect::<Vec<_>>(),
        [Target::row(source.id, a.id), Target::row(source.id, b.id)]
    );
    assert_eq!(old[1].1.path, vec![old[0].1.preview.clone()]);
    assert_eq!(rows(cx, block).len(), 1);
    click(cx, "source-1");
    assert_eq!(f.doc(cx), source);
    assert_eq!(f.focus_point(cx).block, b.id);
    f.keys(cx, "cmd-,");
    assert_eq!(f.doc(cx), d);
    f.title(cx, "New Station");
    assert!(f.update(cx, |h, _, c| h.follow_source(old[0].0.clone(), c).is_err()));
    assert_eq!(rows(cx, t)[0].1.preview, "a New StationAlias");
    assert_eq!(
        f.update(cx, |h, _, _| h
            .workspace
            .documents()
            .find(|doc| doc.id == source.id)
            .unwrap()
            .clone()),
        source
    );
    let stale = rows(cx, block)[0].0.clone();
    f.op(cx, Op::Delete);
    assert!(rows(cx, block).is_empty());
    assert!(f.update(cx, |h, _, c| h.follow_source(stale.clone(), c).is_err()));
    f.keys(cx, "cmd-z");
    assert_eq!(rows(cx, block)[0].1.target, Target::row(source.id, b.id));
    assert!(f.update(cx, |h, _, c| h.follow_source(stale.clone(), c).is_err()));
    click(cx, "toggle-links");
    assert!(f.update(cx, |h, _, _| h.references.is_none()));
}

#[gpui::test]
fn linked_sources_single_day_self(cx: &mut TestAppContext) {
    use libraline_core::graph::Target;
    let (f, _dir) = Fixture::diary(cx);
    f.input(cx, "day");
    f.keys(cx, "cmd-s");
    f.settle(cx);
    let d = f.doc(cx);
    let page = Target::page(d.id);
    let key = f.update(cx, |h, _, c| {
        h.workspace
            .edit(
                h.active().id,
                d.revision,
                vec![Edit::Replace(
                    d.blocks[0].id,
                    3..3,
                    libraline_core::Body(vec![page.span(String::new()), page.span("self".into())]),
                )],
            )
            .unwrap();
        h.sync(c);
        h.daily.current.unwrap()
    });
    f.draw(cx);
    let before = f.doc(cx);
    let mut v = gpui::VisualTestContext::from_window(f.window, cx);
    assert!(v.debug_bounds("toggle-links").is_none());
    f.op(cx, Op::SingleDay(key, Some(d.id)));
    let click = v.debug_bounds("toggle-links").unwrap().center();
    v.simulate_click(click, Default::default());
    f.draw(cx);
    let hits = f.update(cx, |h, _, _| h.incoming(page));
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].1.target, Target::row(d.id, d.blocks[0].id));
    assert_eq!(hits[0].1.preview, format!("day{}self", d.title));
    let item = v.debug_bounds("source-0").unwrap().center();
    v.simulate_click(item, Default::default());
    f.draw(cx);
    f.keys(cx, "cmd-,");
    assert_eq!(f.doc(cx), before);
    f.op(cx, Op::Diary);
    assert!(v.debug_bounds("toggle-links").is_none());
}
#[gpui::test]
fn mention_one_at_a_time(cx: &mut TestAppContext) {
    use libraline_core::{Span, graph::Target};
    let dir = tempfile::tempdir().unwrap();
    let f = Fixture::new(cx);
    f.attach(cx, &dir, true);
    f.title(cx, "潮汐站 71");
    f.input(cx, "风速 3 m/s");
    f.keys(cx, "cmd-s");
    f.settle(cx);
    let d = f.doc(cx);
    let t = Target::page(d.id);
    f.keys(cx, "cmd-n");
    f.title(cx, "手册");
    for line in ["a ", "b "] {
        f.input(cx, line);
        f.input(cx, "[[潮汐");
        f.choose(cx, t);
        f.keys(cx, "enter");
    }
    f.keys(cx, "tab");
    f.input(cx, "另一个提法：潮汐站 71 在北岸");
    f.keys(cx, "cmd-s");
    f.settle(cx);
    let src = f.doc(cx);
    let row = src.blocks[2].id;
    assert_eq!(src.blocks[2].depth, 1);
    f.update(cx, |h, w, c| {
        h.jump(t, c).unwrap();
        h.focus(w, c);
    });
    f.draw(cx);
    let click = |cx: &mut TestAppContext, name: &'static str| {
        let mut v = gpui::VisualTestContext::from_window(f.window, cx);
        let p = v.debug_bounds(name).unwrap().center();
        v.simulate_click(p, Default::default());
        f.draw(cx);
    };
    click(cx, "toggle-links");
    let counts = |cx: &mut TestAppContext| {
        f.update(cx, |h, _, _| {
            (
                h.incoming(t)
                    .into_iter()
                    .map(|(_, hit)| hit.target.block.unwrap())
                    .collect::<Vec<_>>(),
                h.mentions(d.id).len(),
            )
        })
    };
    let before = (vec![src.blocks[0].id, src.blocks[1].id], 1);
    assert_eq!(counts(cx), before);
    f.update(cx, |h, _, _| h.mention_offset = 50);
    assert_eq!(counts(cx), before);
    f.update(cx, |h, _, _| h.mention_offset = 0);
    let choose = |cx: &mut TestAppContext| {
        f.update(cx, |h, _, _| {
            let m = h.mentions(d.id).remove(0).0;
            h.mention = Some(m.clone());
            m
        })
    };
    let m = choose(cx);
    f.update(cx, |h, _, c| {
        h.disk.failed.insert(src.id);
        assert!(h.apply_mention(&m, c).is_err());
        h.disk.failed.remove(&src.id);
        h.mention = None;
    });
    f.draw(cx);
    assert_eq!(counts(cx), before);
    click(cx, "mention-0");
    assert_eq!(counts(cx), before);
    click(cx, "mention-0");
    let changed = f.doc(cx);
    assert_eq!(changed.id, src.id);
    assert_eq!(
        changed.blocks[2].content.body.0,
        [
            Span::Text("另一个提法：".into(), Default::default()),
            t.span(String::new()),
            Span::Text(" 在北岸".into(), Default::default())
        ]
    );
    assert_eq!(
        counts(cx),
        (vec![src.blocks[0].id, src.blocks[1].id, row], 0)
    );
    f.keys(cx, "cmd-z");
    assert_eq!(f.doc(cx).blocks, src.blocks);
    assert_eq!(counts(cx), before);
    f.keys(cx, "cmd-,");
    let pending = choose(cx);
    f.update(cx, |h, _, c| assert!(h.apply_mention(&pending, c).is_err()));
    f.update(cx, |h, w, c| h.start_autosave(w, c));
    f.autosave_wait(cx);
    let stale = choose(cx);
    f.title(cx, "New Station");
    f.update(cx, |h, _, c| assert!(h.apply_mention(&stale, c).is_err()));
    f.title(cx, "潮汐站 71");
    f.autosave_wait(cx);
    let retry = choose(cx);
    f.update(cx, |h, _, c| h.apply_mention(&retry, c).unwrap());
    f.autosave_wait(cx);
    f.update(cx, |h, _, _| drop(h.disk.store.take()));
    let db = libraline_service::NoteService::open(dir.path()).unwrap();
    assert_eq!(db.snapshot().unwrap().docs[&src.id].blocks, changed.blocks);
}

#[gpui::test]
fn insert_date_picker(cx: &mut TestAppContext) {
    use libraline_core::graph::Target;
    let (f, _dir) = Fixture::diary(cx);
    let fixed = chrono::NaiveDate::from_ymd_opt(2028, 2, 28).unwrap();
    f.update(cx, |h, _, _| h.calendar.fixed_local_date = Some(fixed));
    f.daily_open(cx, fixed);
    f.op(cx, Op::New);
    f.title(cx, "2028-02-29");
    f.input(cx, "ordinary");
    f.keys(cx, "cmd-s");
    f.settle(cx);
    let normal = f.doc(cx);
    f.op(cx, Op::Diary);
    f.keys(cx, "/");
    f.input(cx, "Insert date");
    f.keys(cx, "enter");
    assert!(f.update(cx, |h, _, _| h.daily.insertion.is_some()));
    f.input(cx, "2028-02-29");
    f.keys(cx, "escape");
    assert!(f.update(cx, |h, _, _| h.daily.blank.is_some()
        && h.daily.insertion.is_none()));
    f.op(cx, Op::InsertDay(None));
    f.input(cx, "2028-02-29");
    f.keys(cx, "enter");
    assert!(f.update(cx, |h, _, _| h.menu.is_some() && h.daily.blank.is_some()));
    f.keys(cx, "escape");
    assert!(f.search(cx, "Daily · 2028-02-29").is_empty());
    f.keys(cx, "escape");
    f.op(cx, Op::InsertDay(None));
    f.input(cx, "2028-02-29");
    f.keys(cx, "enter enter");
    f.settle(cx);
    let src = f.doc(cx);
    let target = Target::of(&src.blocks[0].content.body.0[0]).unwrap();
    assert_ne!(target.document, normal.id);
    assert!(f.search(cx, "Daily · 2028-02-29").contains(&target));
    f.keys(cx, "escape");
    f.keys(cx, "end");
    f.input(cx, "AB");
    f.keys(cx, "left");
    f.op(cx, Op::InsertDay(None));
    f.input(cx, "2028-02-29");
    f.keys(cx, "enter");
    let doc = f.doc(cx);
    let body = &doc.blocks[0].content.body;
    assert_eq!(body.len(), 4);
    assert_eq!(Target::of(&body.0[2]), Some(target));
    assert_eq!(body.0[1].label(), "A");
    assert_eq!(body.0[3].label(), "B");
}
#[gpui::test]
fn insert_date_cancel_saved_target(cx: &mut TestAppContext) {
    {
        let (f, _dir) = Fixture::diary(cx);
        let day = chrono::NaiveDate::from_ymd_opt(2028, 2, 28).unwrap();
        f.update(cx, |h, _, _| h.calendar.fixed_local_date = Some(day));
        f.daily_open(cx, day);
        let store = f.update(cx, |h, _, _| h.disk.store.clone().unwrap());
        let pause = store.pause();
        f.op(cx, Op::InsertDay(Some(1)));
        f.keys(cx, "enter escape");
        drop(pause);
        f.settle(cx);
        assert!(f.update(cx, |h, _, _| h.daily.blank.is_some()
            && h.resolve_day(h.daily.key(day)) == Ok(daily::Page::Empty)));
        assert_eq!(store.snapshot().unwrap().docs.len(), 1);
    }

    let (f, _dir) = Fixture::diary(cx);
    let fixed = chrono::NaiveDate::from_ymd_opt(2028, 2, 28).unwrap();
    f.update(cx, |h, _, _| h.calendar.fixed_local_date = Some(fixed));
    f.daily_open(cx, fixed);
    f.input(cx, "AB");
    let src = f.doc(cx);
    let store = f.update(cx, |h, _, _| h.disk.store.clone().unwrap());
    let pause = store.pause();
    f.op(cx, Op::InsertDay(Some(1)));
    f.keys(cx, "enter escape");
    drop(pause);
    f.settle(cx);
    assert_eq!(src, f.doc(cx));
    assert_eq!(store.snapshot().unwrap().docs.len(), 1);
    f.op(cx, Op::InsertDay(Some(-1)));
    f.keys(cx, "left");
    f.op(cx, Op::Choose(0));
    f.settle(cx);
    assert_eq!(src, f.doc(cx));
    assert_eq!(store.snapshot().unwrap().docs.len(), 1);
    f.op(cx, Op::InsertDay(Some(1)));
    assert_eq!(f.doc(cx).blocks[0].content.body.len(), 3);
}

#[gpui::test]
fn focus_writing_daily(cx: &mut TestAppContext) {
    let (f, _dir) = Fixture::diary(cx);
    let mut v = gpui::VisualTestContext::from_window(f.window, cx);
    cx.simulate_window_resize(f.window, size(px(1150.), px(700.)));
    let day = f.update(cx, |h, _, _| {
        assert!(h.sidebar_visible(1150.));
        h.daily.current
    });
    f.keys(cx, "cmd-/");
    f.input(cx, "Focus mode");
    f.keys(cx, "enter");
    f.draw(cx);
    assert!(v.debug_bounds("writing-search").is_none());
    assert!(f.update(cx, |h, _, _| h.focus_writing && !h.sidebar_visible(1150.)));
    f.input(cx, "Hello 世界");
    let before = f.doc(cx);
    let caret = f.focus_point(cx);
    f.keys(cx, "cmd-f escape");
    assert!(f.update(cx, |h, _, _| h.focus_writing && h.field.is_none()));
    f.keys(cx, "escape");
    assert!(f.update(cx, |h, w, c| !h.focus_writing
        && h.daily.current == day
        && h.sidebar_visible(1150.)
        && h.active().view.read(c).focus_handle(c).is_focused(w)));
    assert_eq!(f.focus_point(cx), caret);
    f.op(cx, Op::Sidebar);
    f.keys(cx, "cmd-/");
    f.input(cx, "专注");
    f.keys(cx, "enter");
    cx.simulate_window_resize(f.window, size(px(680.), px(700.)));
    f.update(cx, |h, _, _| {
        h.disk.failed.insert(before.id);
    });
    f.draw(cx);
    assert!(v.debug_bounds("focus-warning").is_some());
    f.keys(cx, "cmd-s");
    f.settle(cx);
    f.draw(cx);
    assert!(v.debug_bounds("focus-warning").is_none());
    assert!(f.update(cx, |h, _, _| h.focus_writing
        && h.disk.store.as_ref().unwrap().snapshot().unwrap().docs[&before.id]
            == before));
    let exit = v.debug_bounds("Exit focus · Esc").unwrap();
    assert!(exit.right() <= px(680.));
    v.simulate_click(exit.center(), Default::default());
    assert!(f.update(cx, |h, _, _| !h.focus_writing
        && h.prefs.collapsed
        && !h.disk.failed.contains(&before.id)));
    assert_eq!(before, f.doc(cx));
}
#[gpui::test]
fn focus_writing_lock_and_preedit(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let f = cross_desk(cx, &dir);
    let mut v = gpui::VisualTestContext::from_window(f.window, cx);
    f.op(cx, Op::Browse);
    f.keys(cx, "cmd-g down");
    f.input(cx, "合成样本");
    f.keys(cx, "enter");
    f.input(cx, "Approve");
    f.keys(cx, "enter");
    f.op(cx, Op::FocusWriting);
    f.draw(cx);
    assert!(f.update(cx, |h, _, _| h.focus_writing));
    assert!(v.debug_bounds("Lock all collaboration").is_some());
    f.keys(cx, "ctrl-cmd-l");
    assert!(f.update(cx, |h, _, _| !h.has_active_excerpts() && h.focus_writing));
    f.update(cx, |h, w, cx| {
        h.active().view.update(cx, |v, cx| {
            v.replace_and_mark_text_in_range(None, "nihao", Some(5..5), w, cx)
        })
    });
    assert!(f.update(cx, |h, _, _| h.active().marked));
    f.keys(cx, "escape");
    assert!(f.update(cx, |h, _, _| h.focus_writing));
    f.update(cx, |h, w, cx| {
        h.active()
            .view
            .update(cx, |v, cx| v.replace_text_in_range(None, "", w, cx))
    });
    f.op(cx, Op::FocusWriting);
    assert!(f.update(cx, |h, _, _| !h.focus_writing));
}

#[gpui::test]
fn focus_writing_scroll(cx: &mut TestAppContext) {
    let f = Fixture::new(cx);
    let text = (0..140)
        .map(|i| format!("line {i:03}"))
        .collect::<Vec<_>>()
        .join("\n");
    cx.update(|cx| cx.write_to_clipboard(ClipboardItem::new_string(text)));
    f.keys(cx, "cmd-v");
    let d = f.doc(cx);
    let caret = Point::new(d.blocks[72].id, 3);
    f.select(cx, Selection::caret(caret));
    f.draw(cx);
    let start = f.update(cx, |h, _, _| h.active().y);
    assert!(start > 0.);
    for expected in [true, false] {
        f.keys(cx, "cmd-/");
        f.input(cx, "Focus mode");
        f.keys(cx, "enter");
        f.draw(cx);
        assert_eq!(f.update(cx, |h, _, _| h.focus_writing), expected);
        assert_eq!(f.focus_point(cx), caret);
        assert_eq!(f.doc(cx), d);
    }
    let end = f.update(cx, |h, _, _| h.active().y);
    assert!((start - end).abs() < 2., "{start} -> {end}");
}

fn link_sample(cx: &mut TestAppContext) -> (Fixture, tempfile::TempDir, [Id; 3]) {
    use libraline_core::graph::Target;
    let dir = tempfile::tempdir().unwrap();
    let f = Fixture::new(cx);
    f.attach(cx, &dir, true);
    let ids = ["Station", "Shore", "Equipment"].map(|name| {
        f.title(cx, name);
        f.input(cx, "notes");
        f.keys(cx, "cmd-s");
        f.settle(cx);
        let id = f.doc(cx).id;
        f.keys(cx, "cmd-n");
        id
    });
    f.title(cx, "Manual");
    for (i, refs) in [vec![0, 1], vec![0], vec![1], vec![2], vec![]]
        .into_iter()
        .enumerate()
    {
        if i > 0 {
            f.keys(cx, "enter");
        }
        if i == 2 {
            f.keys(cx, "tab");
        }
        if i == 3 {
            f.keys(cx, "shift-tab");
        }
        f.input(cx, &format!("row {i} #Station "));
        for k in refs {
            f.input(cx, "[[");
            f.choose(cx, Target::page(ids[k]));
            f.input(cx, " ");
        }
    }
    f.keys(cx, "cmd-s");
    f.settle(cx);
    (f, dir, ids)
}

#[gpui::test]
fn filter_page_click_v3(cx: &mut TestAppContext) {
    let (f, _dir, [p, q, r]) = link_sample(cx);
    let before = f.doc(cx);
    let state = |h: &mut Desktop, _: &mut Window, _: &mut Context<Desktop>| {
        let s = h.workspace.session(h.active().id).unwrap();
        (
            s.view(h.active().id).unwrap().clone(),
            s.history(),
            s.saved_revision(),
        )
    };
    let start = f.update(cx, state);
    let mut v = gpui::VisualTestContext::from_window(f.window, cx);
    cx.simulate_window_resize(f.window, size(px(439.), px(700.)));
    f.draw(cx);
    let point = v.debug_bounds("Filter page").unwrap().center();
    v.simulate_click(point, Default::default());
    let choose = |v: &mut gpui::VisualTestContext, id, shift| {
        let p = v
            .debug_bounds(format!("filter-{id}").leak())
            .unwrap()
            .center();
        v.simulate_click(
            p,
            gpui::Modifiers {
                shift,
                ..Default::default()
            },
        );
    };
    let rows = |v: &mut gpui::VisualTestContext, hit| {
        (0..5)
            .filter(|i| {
                v.debug_bounds(format!("filtered-{i}-{hit}").leak())
                    .is_some()
            })
            .collect::<Vec<_>>()
    };
    assert_eq!(rows(&mut v, true), [0, 1, 2, 3, 4]);
    choose(&mut v, p, false);
    choose(&mut v, q, false);
    assert_eq!(rows(&mut v, true), [0, 2]);
    assert_eq!(rows(&mut v, false), [1]);
    choose(&mut v, q, false);
    choose(&mut v, r, false);
    assert!(rows(&mut v, true).is_empty());
    choose(&mut v, r, false);
    choose(&mut v, p, true);
    assert_eq!(rows(&mut v, true), [3, 4]);
    f.keys(cx, "escape");
    assert!(f.update(cx, |h, w, c| h.page_filter.is_none()
        && h.active().view.read(c).focus_handle(c).is_focused(w)));
    assert_eq!(f.doc(cx), before);
    assert_eq!(f.update(cx, state), start);
}

#[gpui::test]
fn query_pages_temporary(cx: &mut TestAppContext) {
    let (f, _dir, [p, q, r]) = link_sample(cx);
    let d = f.doc(cx);
    let at = f.focus_point(cx);
    let mut v = gpui::VisualTestContext::from_window(f.window, cx);
    f.keys(cx, "cmd-/");
    f.input(cx, "Query pages");
    f.keys(cx, "enter");
    let old = f.update(cx, |h, _, _| h.query_epoch);
    let mut click = |name: &'static str| {
        let point = v
            .debug_bounds(name)
            .unwrap_or_else(|| panic!("missing {name}"))
            .center();
        v.simulate_click(point, Default::default());
    };
    click(format!("query-{p}").leak());
    click("AND (OR)");
    click(format!("query-{q}").leak());
    click(format!("query-{r}").leak());
    click("query-result-1");
    assert_eq!(f.focus_point(cx).block, d.blocks[2].id);
    assert!(f.update(cx, |h, _, _| h.query.is_none()));
    f.keys(cx, "cmd-,");
    assert_eq!(f.focus_point(cx), at);
    assert_eq!(f.doc(cx), d);
    f.input(cx, "changed");
    f.op(cx, Op::QueryPages);
    click(format!("query-{p}").leak());
    f.update(cx, |h, _, c| {
        assert_eq!(
            h.query_result(
                h.active().view.entity_id(),
                1,
                old,
                libraline_core::graph::Target::row(d.id, d.blocks[0].id),
                c
            ),
            Err(Error::Stale)
        );
        assert!(h.query.is_some());
    });
    f.keys(cx, "escape");
    assert!(f.update(cx, |h, _, _| h.query.is_none()));
}

#[gpui::test]
fn local_graph_navigation(cx: &mut TestAppContext) {
    use ui::overview::Action;
    let (f, _dir, [p, _, _]) = link_sample(cx);
    let before = f.doc(cx);
    let caret = f.focus_point(cx);
    f.op(cx, Op::Overview);
    f.op(cx, Op::Graph(Action::Local));
    let counts = |h: &mut Desktop, _: &mut Window, _: &mut Context<Desktop>| {
        h.field
            .as_ref()
            .unwrap()
            .overview
            .as_ref()
            .unwrap()
            .counts()
    };
    assert_eq!(f.update(cx, counts), (4, 3));
    for _ in 0..5 {
        f.op(cx, Op::Graph(Action::Depth(false)));
    }
    assert_eq!(f.update(cx, counts), (1, 0));
    f.input(cx, "Station");
    f.op(cx, Op::Graph(Action::Pin));
    assert_eq!(f.update(cx, counts), (2, 1));
    f.op(cx, Op::Graph(Action::All));
    assert_eq!(f.update(cx, counts), (4, 3));
    f.op(cx, Op::Graph(Action::Local));
    f.keys(cx, "enter");
    assert_eq!(f.doc(cx).id, p);
    f.keys(cx, "cmd-,");
    assert_eq!(f.doc(cx), before);
    assert_eq!(f.focus_point(cx), caret);
}

#[gpui::test]
fn preview_block_v3(cx: &mut TestAppContext) {
    use libraline_core::{Body, graph::Target};
    let dir = tempfile::tempdir().unwrap();
    let f = Fixture::new(cx);
    f.attach(cx, &dir, true);
    f.title(cx, "Astronomy");
    f.input(cx, "观察计划");
    f.keys(cx, "enter tab");
    f.input(cx, "设备清单");
    f.keys(cx, "enter tab");
    f.input(cx, "望远镜");
    f.keys(cx, "cmd-s");
    f.settle(cx);
    let d = f.doc(cx);
    let owner = f.update(cx, |h, _, _| h.active().id);
    let target = Target::row(d.id, d.blocks[1].id);
    f.update(cx, |h, _, c| {
        h.workspace
            .edit(
                owner,
                d.revision,
                vec![Edit::Replace(
                    d.blocks[0].id,
                    0..0,
                    Body(vec![target.span("Equipment · ".into())]),
                )],
            )
            .unwrap();
        h.sync(c);
    });
    f.keys(cx, "cmd-s");
    f.settle(cx);
    let d = f.doc(cx);
    f.keys(cx, "cmd-n");
    f.title(cx, "Notes");
    f.input(cx, "((设备");
    f.choose(cx, target);
    f.op(cx, Op::Alias);
    f.input(cx, "Kit");
    f.keys(cx, "enter cmd-s");
    f.settle(cx);
    let source = f.doc(cx);
    let point = f.focus_point(cx);
    f.op(cx, Op::PreviewReference);
    let rows = |cx: &mut TestAppContext| {
        f.update(cx, |h, _, _| {
            h.preview_snapshot(h.preview.as_ref().unwrap())
                .unwrap()
                .rows
                .iter()
                .map(|(_, text)| text.text.clone())
                .collect::<Vec<_>>()
        })
    };
    let action = |cx: &mut TestAppContext, name| {
        f.update(cx, |h, w, c| {
            h.preview_action(&h.preview.clone().unwrap(), name, w, c)
        })
    };
    assert_eq!(rows(cx), ["设备清单", "望远镜"]);
    action(cx, "With path");
    assert_eq!(rows(cx), ["Equipment · 观察计划", "设备清单", "望远镜"]);
    action(cx, "Children");
    assert_eq!(rows(cx), ["望远镜"]);
    f.update(cx, |h, _, c| {
        h.workspace
            .edit(
                owner,
                d.revision,
                vec![Edit::Replace(
                    d.blocks[2].id,
                    0..0,
                    Body(vec![target.span(String::new())]),
                )],
            )
            .unwrap();
        h.sync(c);
    });
    assert_eq!(rows(cx), ["[Circular reference]望远镜"]);
    f.keys(cx, "escape");
    assert_eq!(f.doc(cx), source);
    assert_eq!(f.focus_point(cx), point);
    f.op(cx, Op::PreviewReference);
    action(cx, "Open original");
    assert_eq!(f.focus_point(cx).block, d.blocks[1].id);
    f.keys(cx, "cmd-z");
    assert_eq!(f.doc(cx).blocks, d.blocks);
    f.keys(cx, "cmd-,");
    assert_eq!(f.doc(cx), source);
}

#[gpui::test]
fn preview_block_limit(cx: &mut TestAppContext) {
    use libraline_core::graph::Target;
    let dir = tempfile::tempdir().unwrap();
    let f = Fixture::new(cx);
    f.attach(cx, &dir, true);
    f.title(cx, "Scope");
    f.input(cx, "Parent");
    f.keys(cx, "cmd-s");
    f.settle(cx);
    let d = f.doc(cx);
    let root = d.blocks[0].id;
    let owner = f.update(cx, |h, _, _| h.active().id);
    f.keys(cx, "cmd-n");
    f.input(cx, "((Parent");
    f.choose(cx, Target::row(d.id, root));
    f.op(cx, Op::PreviewReference);
    f.update(cx, |h, w, c| {
        let token = h.preview.clone().unwrap();
        let id = h.active().id;
        let session = h.workspace.session(id).unwrap();
        let saved = session.view(id).unwrap().clone();
        let rev = session.doc().revision;
        h.workspace
            .update_view(id, rev, None, saved.scroll, saved.folded.clone())
            .unwrap();
        h.preview_action(&token, "Children", w, c);
        assert!(Rc::ptr_eq(h.preview.as_ref().unwrap(), &token));
        h.workspace
            .update_view(id, rev, saved.selection, saved.scroll, saved.folded)
            .unwrap();
        h.preview_action(&token, "Children", w, c);
        h.preview_action(&token, "Close", w, c);
        let current = h.preview.clone().unwrap();
        assert!(h.preview_snapshot(&current).unwrap().rows.is_empty());
        h.workspace
            .edit(
                owner,
                d.revision,
                vec![Edit::Paste(
                    Slot {
                        parent: Some(root),
                        index: 0,
                    },
                    None,
                    (0..201)
                        .map(|_| (None, 0, Content::from("child")))
                        .collect(),
                )],
            )
            .unwrap();
        let data = h.preview_snapshot(&current).unwrap();
        assert!(Rc::ptr_eq(&data, &h.preview_snapshot(&current).unwrap()));
        assert_eq!(data.rows.len(), 200);
        assert!(data.truncated);
        let doc = h.workspace.session(owner).unwrap().doc();
        let [b, cid] = [doc.blocks[1].id, doc.blocks[2].id];
        h.workspace
            .edit(
                owner,
                doc.revision,
                vec![
                    Edit::Replace(
                        b,
                        0..0,
                        Body(vec![Target::row(doc.id, cid).span("C".into())]),
                    ),
                    Edit::Replace(
                        cid,
                        0..0,
                        Body(vec![Target::row(doc.id, b).span("B".into())]),
                    ),
                ],
            )
            .unwrap();
        let rows = &h.preview_snapshot(&current).unwrap().rows;
        assert!(
            rows[..2]
                .iter()
                .all(|(_, s)| s.text == "[Circular reference]child")
        );
        // A grandchild can close a cycle through a parent which has
        // no outgoing reference of its own.
        let doc = h.workspace.session(owner).unwrap().doc();
        let parent = doc.blocks[3].id;
        let leaf = Content {
            body: Body(vec![Target::row(doc.id, parent).span("Back".into())]),
            ..Default::default()
        };
        h.workspace
            .edit(
                owner,
                doc.revision,
                vec![Edit::Paste(
                    Slot {
                        parent: Some(parent),
                        index: 0,
                    },
                    None,
                    vec![(None, 0, leaf)],
                )],
            )
            .unwrap();
        let rows = &h.preview_snapshot(&current).unwrap().rows;
        assert_eq!(rows[3].1.text, "[Circular reference]");
        let rev = h.workspace.session(owner).unwrap().doc().revision;
        h.workspace
            .edit(owner, rev, vec![Edit::Delete(root)])
            .unwrap();
        assert!(matches!(h.preview_snapshot(&current), Err(Error::Missing)));
        h.preview_action(&current, "Open original", w, c);
        assert!(h.preview.is_some());
        h.sync(c);
    });
    f.keys(cx, "escape");
    assert!(f.update(cx, |h, _, _| h.preview.is_none()));
}

#[gpui::test]
fn template_session_v3(cx: &mut TestAppContext) {
    use libraline_core::{Span, graph::Target};
    let dir = tempfile::tempdir().unwrap();
    let f = Fixture::new(cx);
    f.attach(cx, &dir, true);
    f.title(cx, "Expedition");
    f.input(cx, "ΚΟΣΜΟΣ Checklist");
    f.keys(cx, "enter tab");
    f.input(cx, "记录浪高");
    f.keys(cx, "enter");
    f.input(cx, "检查电量");
    f.keys(cx, "enter shift-tab");
    f.input(cx, "Station");
    let d = f.doc(cx);
    let [root, u, v, w] = std::array::from_fn(|i| d.blocks[i].id);
    f.update(cx, |h, _, c| {
        h.workspace
            .edit(
                h.active().id,
                d.revision,
                vec![Edit::Replace(
                    v,
                    4..4,
                    Body(vec![
                        Target::row(d.id, u).span("Height".into()),
                        Target::row(d.id, w).span(String::new()),
                        Span::Text(
                            "!".into(),
                            Marks {
                                bold: true,
                                ..Default::default()
                            },
                        ),
                    ]),
                )],
            )
            .unwrap();
        h.sync(c);
    });
    let source = f.doc(cx);
    let at = |cx: &mut TestAppContext, b| f.select(cx, Selection::caret(Point::new(b, 0)));
    at(cx, root);
    f.keys(cx, "cmd-/");
    f.input(cx, "mark as template");
    f.keys(cx, "enter");
    assert_eq!(f.update(cx, |h, _, _| h.templates.len()), 1);
    at(cx, u);
    f.op(cx, Op::UseTemplate(root));
    assert_eq!(f.doc(cx), source);
    at(cx, w);
    f.keys(cx, "cmd-/");
    f.input(cx, "insert template");
    f.keys(cx, "enter");
    f.update(cx, |h, _, _| {
        let menu = h.field.as_mut().unwrap().palette.as_mut().unwrap();
        assert!(menu.entries()[0].0.ends_with(&root.to_string()));
        menu.query = "ΚΟΣ".into();
        assert_eq!(menu.entries().len(), 1);
        menu.query = "cHeCk".into();
        assert_eq!(menu.entries().len(), 1);
        menu.query = root.to_string();
        assert!(
            menu.entries().is_empty(),
            "search the name, never the displayed id"
        );
        menu.query.clear();
    });
    f.input(cx, "cklis");
    f.keys(cx, "enter");
    let first = f.doc(cx);
    assert_eq!(first.blocks.len(), 6);
    assert_eq!(first.revision, source.revision + 1);
    f.op(cx, Op::InsertTemplate);
    f.keys(cx, "enter");
    let both = f.doc(cx);
    assert_eq!(both.blocks.len(), 8);
    let mut ids = std::collections::BTreeSet::new();
    assert!(both.blocks.iter().all(|b| ids.insert(b.id)));
    for i in [4, 6] {
        assert_eq!(both.blocks[i].depth, 0);
        let body = &both.blocks[i + 1].content.body.0;
        assert_eq!(
            body[1],
            Target::row(d.id, both.blocks[i].id).span("Height".into())
        );
        assert_eq!(&body[2..], &source.blocks[2].content.body.0[2..]);
    }
    f.keys(cx, "cmd-z");
    assert_eq!(f.doc(cx).blocks, first.blocks);
    f.keys(cx, "cmd-shift-z");
    assert_eq!(f.doc(cx).blocks, both.blocks);
    at(cx, both.blocks[4].id);
    f.input(cx, "Only first ");
    let edited = f.doc(cx);
    assert_ne!(edited.blocks[4], both.blocks[4]);
    assert_eq!(&edited.blocks[0..4], &source.blocks[..]);
    assert_eq!(&edited.blocks[6..], &both.blocks[6..]);
    at(cx, u);
    f.input(cx, "New ");
    at(cx, w);
    let latest = f.doc(cx);
    f.op(cx, Op::UseTemplate(root));
    assert_eq!(f.doc(cx), latest);
    f.keys(cx, "cmd-s");
    f.settle(cx);
    f.update(cx, |h, _, _| drop(h.disk.store.take()));
    let db = libraline_service::NoteService::open(dir.path()).unwrap();
    assert_eq!(db.snapshot().unwrap().docs[&d.id].blocks, latest.blocks);
}

#[gpui::test]
fn paired_reference_bullet_bounds(cx: &mut TestAppContext) {
    use libraline_core::graph::Target;
    let dir = tempfile::tempdir().unwrap();
    let f = Fixture::new(cx);
    f.attach(cx, &dir, true);
    cx.simulate_window_resize(f.window, size(px(728.), px(700.)));
    f.title(cx, "Guide");
    f.input(cx, "Station");
    f.keys(cx, "cmd-s");
    f.settle(cx);
    let guide = f.doc(cx);
    f.keys(cx, "cmd-n");
    f.title(cx, "Source");
    f.input(cx, "[[Gui");
    f.choose(cx, Target::page(guide.id));
    for _ in 0..9 {
        f.keys(cx, "enter tab");
        f.input(cx, "item");
    }
    f.keys(cx, "cmd-s");
    f.settle(cx);
    let source = f.doc(cx);
    assert_eq!(source.blocks[9].depth, 9);
    f.keys(cx, "cmd-d cmd-j");
    let left = f.bullet_point(cx, 9);
    f.shift_link(cx, 0);
    assert_eq!(f.doc(cx).id, guide.id);
    let right = f.bullet_point(cx, 0);
    let mut v = gpui::VisualTestContext::from_window(f.window, cx);
    for _ in 0..2 {
        for (pos, min, max) in [(left, 0., 360.), (right, 368., 728.)] {
            f.right_click(cx, pos);
            let menu = v.debug_bounds("bullet-popup").unwrap();
            assert!(
                menu.left() >= px(min) && menu.right() <= px(max),
                "{pos:?} {menu:?}"
            );
            f.keys(cx, "escape");
        }
        f.keys(cx, "cmd-j");
    }
    assert_eq!(f.doc(cx), guide);
    for target in [&source, &guide] {
        f.op(cx, Op::Browse);
        assert!(f.update(cx, |h, _, _| h.field.as_ref().unwrap().memory.is_some()));
        f.keys(cx, "cmd-j");
        assert!(f.update(cx, |h, _, _| h.field.is_none()));
        assert_eq!(f.doc(cx).id, target.id);
    }
    for (hidden, visible) in [(left, &guide), (right, &source)] {
        f.right_click(cx, hidden);
        assert!(f.update(cx, |h, _, _| h.bullet_menu.is_some()));
        f.keys(cx, "down down");
        cx.simulate_window_resize(f.window, size(px(727.), px(700.)));
        f.draw(cx);
        assert!(f.update(cx, |h, _, _| h.bullet_menu.is_none()));
        assert_eq!(&f.doc(cx), visible);
        cx.simulate_window_resize(f.window, size(px(728.), px(700.)));
        f.draw(cx);
        f.keys(cx, "cmd-j");
    }
    let store = f.update(cx, |h, _, _| h.disk.store.clone().unwrap());
    let snapshot = store.snapshot().unwrap();
    assert_eq!(snapshot.docs[&source.id], source);
    assert_eq!(snapshot.docs[&guide.id], guide);
    f.keys(cx, "cmd-,");
    assert_eq!(f.doc(cx), source);
}

#[gpui::test]
fn blank_day_cannot_preview_background_reference(cx: &mut TestAppContext) {
    let (f, _dir) = Fixture::diary(cx);
    f.keys(cx, "cmd-n");
    f.title(cx, "Station");
    f.input(cx, "wind info");
    f.keys(cx, "cmd-s");
    f.settle(cx);
    let d = f.doc(cx);
    let target = libraline_core::graph::Target::row(d.id, d.blocks[0].id);
    f.keys(cx, "cmd-n");
    f.title(cx, "Source");
    f.input(cx, "((wind");
    f.choose(cx, target);
    f.keys(cx, "cmd-s");
    f.settle(cx);
    let preview = |cx: &mut TestAppContext| {
        f.keys(cx, "cmd-/");
        f.input(cx, "Preview reference");
        f.keys(cx, "enter");
        f.update(cx, |h, _, _| h.preview.is_some())
    };
    assert!(preview(cx));
    f.keys(cx, "escape");
    f.daily_open(cx, target_date());
    assert!(f.update(cx, |h, _, _| h.daily.unbound()));
    assert!(!preview(cx));
}

#[gpui::test]
fn lock_drops_transient_results_but_keeps_drafts(cx: &mut TestAppContext) {
    let f = Fixture::new(cx);
    let dir = tempfile::tempdir().unwrap();
    f.attach(cx, &dir, true);
    f.input(cx, "Unsaved project");
    let draft = f.doc(cx);
    let hit = f.search(cx, "project")[0];
    let close = |cx: &mut TestAppContext| {
        assert!(f.update(cx, |h, _, _| h.field.is_some()));
        f.op(cx, Op::CrossLock);
        f.draw(cx);
        assert!(f.update(cx, |h, _, _| h.field.is_none()));
        assert_eq!(f.doc(cx), draft);
    };
    close(cx);
    f.op(cx, Op::Found(hit));
    assert_eq!(f.doc(cx), draft);
    for op in [Op::Pages, Op::Overview, Op::Browse, Op::Workspaces] {
        f.op(cx, op);
        close(cx);
    }
    f.keys(cx, "cmd-/");
    close(cx);
    f.keys(cx, "cmd-r");
    let field = f.update(cx, |h, _, _| h.field.as_ref().unwrap().view.clone());
    f.input(cx, "New title");
    f.op(cx, Op::CrossLock);
    assert!(f.update(cx, |h, _, _| h.field.as_ref().unwrap().view == field));
    f.keys(cx, "enter");
    assert_eq!(f.doc(cx).title, "New title");
}

#[gpui::test]
fn lock_detaches_marked_query_before_late_commit(cx: &mut TestAppContext) {
    let f = Fixture::new(cx);
    f.input(cx, "Unchanged");
    let body = f.doc(cx);
    f.search(cx, "");
    let query = f.update(cx, |h, w, c| {
        let view = h.field.as_ref().unwrap().view.clone();
        view.update(c, |v, c| {
            v.replace_and_mark_text_in_range(None, "nihao", Some(5..5), w, c)
        });
        view
    });
    f.draw(cx);
    f.op(cx, Op::CrossLock);
    f.draw(cx);
    f.update(cx, |h, w, c| {
        assert!(h.nav_focus.is_focused(w));
        assert!(h.field.is_none());
        query.update(c, |v, c| v.replace_text_in_range(None, "你好", w, c));
    });
    f.draw(cx);
    assert!(f.update(cx, |h, _, _| h.field.is_none()));
    assert_eq!(f.doc(cx), body);
}

#[gpui::test]
fn delegate_completed_task_reports_english(cx: &mut TestAppContext) {
    let f = Fixture::new(cx);
    let dir = tempfile::tempdir().unwrap();
    f.attach(cx, &dir, true);
    f.input(cx, "中文正文");
    f.keys(cx, "cmd-enter");
    f.op(cx, Op::Toggle);
    f.keys(cx, "cmd-s");
    f.settle(cx);
    let saved = f.doc(cx);
    assert_eq!(saved.blocks[0].content.kind, Kind::Task { done: true });
    f.keys(cx, "cmd-/");
    f.input(cx, "Delegate");
    f.keys(cx, "enter");
    f.update(cx, |h, _, _| {
        assert_eq!(h.status, "Select an unfinished task");
        assert!(h.delegation.is_none());
    });
    assert_eq!(f.doc(cx), saved);
}

#[gpui::test]
fn evidence_keeps_search_in_actual_editor(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let f = Fixture::new(cx);
    f.update(cx, |h, w, cx| {
        h.repo_evidence = true;
        h.attach(
            dir.path().into(),
            libraline_service::NoteService::create_for(dir.path(), true).unwrap(),
            w,
            cx,
        )
        .unwrap();
    });
    f.input(cx, "Review task");
    f.keys(cx, "cmd-enter cmd-s");
    f.settle(cx);
    let before = f.doc(cx);
    for split in [true, false] {
        if split {
            f.keys(cx, "cmd-d");
            assert_eq!(f.update(cx, |h, _, _| h.column()), 1);
        } else {
            f.keys(cx, "cmd-w");
            assert!(!f.update(cx, |h, _, _| h.paired()));
        }
        f.op(cx, Op::Evidence(repository::Action::Open));
        f.search(cx, "Review");
        for width in [728., 727., 1150., 728.] {
            cx.simulate_window_resize(f.window, size(px(width), px(700.)));
            f.draw(cx);
            assert!(f.update(cx, |h, _, _| h.repository.is_some()));
            let mut v = gpui::VisualTestContext::from_window(f.window, cx);
            let popup = v.debug_bounds("search-popover").unwrap();
            let pane = v
                .debug_bounds(if split {
                    "page-title-1"
                } else {
                    "page-title-0"
                })
                .unwrap();
            let rail = f.update(cx, |h, _, _| {
                if h.sidebar_visible(width) {
                    appearance::RAIL
                } else {
                    0.
                }
            });
            let max = if width == 727. {
                width
            } else {
                rail + (width - rail - 8.) / 2.
            };
            assert!(
                popup.left() >= px(rail) && popup.right() <= px(max),
                "{width} {popup:?} {pane:?}"
            );
            assert!((pane.right() - px(max)).abs() <= px(1.), "{pane:?} {max}");
        }
        f.op(cx, Op::CrossLock);
        assert_eq!(f.doc(cx), before);
    }
}

#[gpui::test]
fn graph_creation_diagnostic_is_english(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    drop(libraline_service::NoteService::create(dir.path()).unwrap());
    let f = Fixture::new(cx);
    f.op(cx, Op::CreateWorkspace);
    cx.simulate_path_prompt_response(|_| Some(vec![dir.path().to_owned()]));
    cx.run_until_parked();
    let message = f.update(cx, |h, _, _| h.status.clone());
    assert!(message.contains("Open Graph"), "{message}");
    assert!(libraline_service::NoteService::open(dir.path()).is_ok());
}

#[gpui::test]
fn invalid_excerpt_diagnostic_is_english(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let f = cross_desk(cx, &dir);
    let doc = f.doc(cx);
    f.op(cx, Op::Browse);
    f.keys(cx, "cmd-g down");
    f.input(cx, "invalid/path");
    f.keys(cx, "enter");
    let message = f.update(cx, |h, _, _| h.status.clone());
    assert!(message.contains("source and target"), "{message}");
    assert_eq!(f.doc(cx), doc);
}

#[gpui::test]
fn daily_bullet_closes_on_resize(cx: &mut TestAppContext) {
    let (f, dir) = Fixture::diary(cx);
    let day = f.update(cx, |h, _, _| h.calendar.today);
    let older = day - chrono::Duration::days(1);
    for (key, text) in [(older, "yesterday"), (day, "today")] {
        f.daily_open(cx, key);
        f.input(cx, text);
        f.keys(cx, "cmd-s");
        f.settle(cx);
    }
    let docs = |cx: &mut TestAppContext| {
        f.update(cx, |h, _, _| {
            h.workspace.documents().cloned().collect::<Vec<_>>()
        })
    };
    let before = docs(cx);
    let mut v = gpui::VisualTestContext::from_window(f.window, cx);
    let label = &*format!("daily-{older}").leak();
    for immediate in [false, true] {
        cx.simulate_window_resize(f.window, size(px(1150.), px(760.)));
        f.draw(cx);
        let b = v.debug_bounds(label).unwrap();
        f.right_click(cx, b.origin + gpui::point(px(13.5), px(10.5)));
        f.keys(cx, "down down");
        assert!(f.update(cx, |h, _, _| h.bullet_menu.is_some()));
        cx.simulate_window_resize(f.window, size(px(1150.), px(300.)));
        if immediate {
            f.update(cx, |h, w, c| h.bullet_key("enter", w, c));
        }
        f.draw(cx);
        assert!(f.update(cx, |h, _, _| h.bullet_menu.is_none()));
        assert!(v.debug_bounds("bullet-action-3").is_none());
        assert_eq!(before, docs(cx));
        assert_eq!(f.doc(cx).title, daily::title(day));
    }
    f.update(cx, |h, _, _| drop(h.disk.store.take()));
    let saved = libraline_service::NoteService::open(dir.path())
        .unwrap()
        .snapshot()
        .unwrap();
    for d in before {
        assert_eq!(saved.docs[&d.id], d);
    }
}

#[gpui::test]
fn copied_reference_keeps_editor_in_place(cx: &mut TestAppContext) {
    for width in [680., 1150.] {
        let f = Fixture::new(cx);
        let dir = tempfile::tempdir().unwrap();
        f.attach(cx, &dir, true);
        cx.simulate_window_resize(f.window, size(px(width), px(760.)));
        f.title(cx, "Sample");
        f.input(cx, "source");
        f.keys(cx, "enter tab");
        f.input(cx, "first item");
        f.keys(cx, "up cmd-s");
        f.settle(cx);
        let mut v = gpui::VisualTestContext::from_window(f.window, cx);
        let doc = f.doc(cx);
        let title = v.debug_bounds("page-title-0").unwrap().origin;
        let body = f.bullet_point(cx, 0);
        let search = v.debug_bounds("writing-search").unwrap();
        for key in ["cmd-f", "cmd-/"] {
            for op in [Op::CopyRef, Op::SaveTemplate] {
                f.op(cx, op);
                f.draw(cx);
                assert!(
                    v.debug_bounds("toolbar-notice").is_none(),
                    "{}",
                    f.update(cx, |h, _, _| h.status.clone())
                );
                for action in [None, Some(key), Some("escape")] {
                    if let Some(k) = action {
                        f.keys(cx, k);
                    }
                    assert_eq!(v.debug_bounds("page-title-0").unwrap().origin, title);
                    assert_eq!(f.bullet_point(cx, 0), body);
                    assert_eq!(v.debug_bounds("writing-search").unwrap(), search);
                    assert_eq!(f.doc(cx), doc);
                }
            }
        }
        f.update(cx, |h, _, _| {
            h.status = "Draft retained · Retry".into();
        });
        f.draw(cx);
        assert!(v.debug_bounds("toolbar-notice").is_some());
    }
}

#[gpui::test]
fn bullet_toggle_preserves_schedule_after_undo(cx: &mut TestAppContext) {
    let f = Fixture::new(cx);
    let dir = tempfile::tempdir().unwrap();
    f.attach(cx, &dir, true);
    f.title(cx, "Task toggle");
    f.input(cx, "source");
    let menu = |cx: &mut TestAppContext| {
        f.keys(cx, "shift-f10 down down enter cmd-s");
        f.settle(cx);
    };
    menu(cx);
    let initial = f.doc(cx);
    let key = (initial.id, initial.blocks[0].id);
    let day = "2028-02-29".parse::<chrono::NaiveDate>().unwrap();
    assert_eq!(initial.blocks[0].content.kind, Kind::Task { done: false });
    f.op(cx, Op::Schedule);
    f.input(cx, &day.to_string());
    f.keys(cx, "enter");
    menu(cx);
    let done = f.doc(cx);
    assert_eq!(done.blocks[0].content.kind, Kind::Task { done: true });
    let date = |cx: &mut TestAppContext| {
        f.update(cx, |h, _, _| {
            h.disk
                .store
                .as_ref()
                .unwrap()
                .history(None)
                .unwrap()
                .access
                .dates
                .get(&key)
                .copied()
        })
    };
    assert_eq!(date(cx), Some(day));
    menu(cx);
    let toggled = f.doc(cx);
    let after = date(cx);
    f.keys(cx, "cmd-z cmd-s");
    f.settle(cx);
    assert_eq!(f.doc(cx).blocks, done.blocks);
    f.update(cx, |h, _, _| drop(h.disk.store.take()));
    let store = libraline_service::NoteService::open(dir.path()).unwrap();
    assert_eq!(
        store.snapshot().unwrap().docs[&initial.id].blocks,
        done.blocks
    );
    assert_eq!(
        store.history(None).unwrap().access.dates.get(&key),
        Some(&day)
    );
    assert_eq!(after, Some(day));
    assert_eq!(toggled.blocks, initial.blocks);
}

#[gpui::test]
fn bullet_visible_day_replaces_hidden_caret(cx: &mut TestAppContext) {
    let (f, _dir, day) = Fixture::stream_sample(cx, 10, 1, false);
    let older = day - chrono::Duration::days(1);
    let before = f.doc(cx);
    let mut v = gpui::VisualTestContext::from_window(f.window, cx);
    f.update(cx, |h, _, c| h.scroll_days(340., c));
    f.draw(cx);
    assert!(f.update(cx, |h, _, _| h.daily.flow.borrow().hidden));
    let b = v.debug_bounds(format!("daily-{older}").leak()).unwrap();
    f.right_click(cx, b.origin + gpui::point(px(13.5), px(10.5)));
    assert!(f.update(cx, |h, _, _| h.bullet_menu.is_some()));
    f.keys(cx, "down down enter");
    assert_eq!(f.doc(cx).title, daily::title(older));
    assert_eq!(
        f.doc(cx).blocks[0].content.kind,
        Kind::Task { done: false },
        "{}",
        f.update(cx, |h, _, _| h.status.clone())
    );
    assert_eq!(
        before,
        f.update(cx, |h, _, _| h
            .workspace
            .documents()
            .find(|d| d.id == before.id)
            .unwrap()
            .clone())
    );
}

#[gpui::test]
fn schedule_keeps_editor_in_place(cx: &mut TestAppContext) {
    for width in [680., 1150., 1745.] {
        let f = Fixture::new(cx);
        let dir = tempfile::tempdir().unwrap();
        f.attach(cx, &dir, true);
        cx.simulate_window_resize(f.window, size(px(width), px(760.)));
        f.title(cx, "Schedule");
        f.input(cx, "source");
        f.keys(cx, "cmd-enter cmd-s");
        f.settle(cx);
        let doc = f.doc(cx);
        let mut v = gpui::VisualTestContext::from_window(f.window, cx);
        let title = v.debug_bounds("page-title-0").unwrap().origin;
        let body = f.bullet_point(cx, 0);
        for (key, day) in [("cmd-f", "2028-02-29"), ("cmd-/", "2028-03-01")] {
            f.keys(cx, "cmd-/");
            f.input(cx, "schedule");
            f.keys(cx, "enter");
            assert!(f.update(cx, |h, _, _| h.field.as_ref().unwrap().date.is_some()));
            f.input(cx, day);
            f.keys(cx, "enter");
            assert_eq!(
                f.update(cx, |h, _, _| h.status.clone()),
                "Task date updated"
            );
            assert!(v.debug_bounds("toolbar-notice").is_none());
            for action in [None, Some(key), Some("escape")] {
                if let Some(k) = action {
                    f.keys(cx, k);
                }
                f.update(cx, |h, _, _| match action {
                    Some("cmd-f") => assert!(h.field.as_ref().unwrap().search.is_some()),
                    Some("cmd-/") => assert!(h.field.as_ref().unwrap().palette.is_some()),
                    _ => assert!(h.field.is_none()),
                });
                assert_eq!(v.debug_bounds("page-title-0").unwrap().origin, title);
                assert_eq!(f.bullet_point(cx, 0), body);
                assert_eq!(doc, f.doc(cx));
            }
        }
    }
}

#[gpui::test]
fn memory_keeps_editor_in_place_under_search_and_commands(cx: &mut TestAppContext) {
    for width in [1150., 680., 1745.] {
        let f = Fixture::new(cx);
        let dir = tempfile::tempdir().unwrap();
        f.attach(cx, &dir, true);
        cx.simulate_window_resize(f.window, size(px(width), px(760.)));
        f.title(cx, "Planning");
        f.input(cx, "source");
        f.keys(cx, "cmd-enter cmd-s");
        f.settle(cx);
        f.keys(cx, "cmd-/");
        f.input(cx, "Memory");
        f.keys(cx, "enter");
        let doc = f.doc(cx);
        let mut v = gpui::VisualTestContext::from_window(f.window, cx);
        let title = v.debug_bounds("page-title-0").unwrap().origin;
        let body = f.bullet_point(cx, 0);
        let point = f.focus_point(cx);
        let hide = v.debug_bounds("Hide memory").unwrap().center();
        for search in [true, false] {
            if search {
                let bounds = v.debug_bounds("writing-search").unwrap();
                v.simulate_click(bounds.center(), Default::default());
                f.draw(cx);
            } else {
                f.keys(cx, "cmd-/");
            }
            for action in ["open", "type", "escape"] {
                match action {
                    "type" => f.input(cx, "source"),
                    "escape" => f.keys(cx, "escape"),
                    _ => {}
                }
                f.update(cx, |h, _, _| {
                    assert_eq!(h.board.memory, Some(doc.id));
                    match action {
                        "escape" => assert!(h.field.is_none()),
                        _ if search => assert!(h.field.as_ref().unwrap().search.is_some()),
                        _ => assert!(h.field.as_ref().unwrap().palette.is_some()),
                    }
                });
                assert_eq!(
                    v.debug_bounds("page-title-0").unwrap().origin,
                    title,
                    "{width} {search} {action}"
                );
                assert_eq!(f.bullet_point(cx, 0), body);
                assert_eq!(doc, f.doc(cx));
                assert_eq!(point, f.focus_point(cx));
            }
        }
        if width == 1745. {
            f.keys(cx, "cmd-/");
            v.simulate_click(hide, Default::default());
            f.draw(cx);
            assert!(f.update(cx, |h, _, _| h.field.is_none()
                && h.board.memory == Some(doc.id)));
            v.simulate_click(hide, Default::default());
            f.draw(cx);
            assert!(f.update(cx, |h, _, _| h.board.memory.is_none()));
        }
    }
}

#[gpui::test]
fn emergency_lock_restores_navigation_focus(cx: &mut TestAppContext) {
    for panel in ["query", "filter", "bullet", "daily", "preview"] {
        let (f, _dir) = Fixture::diary(cx);
        f.input(cx, "Task");
        f.keys(cx, "cmd-enter cmd-s");
        f.settle(cx);
        let d = f.doc(cx);
        let owner = f.update(cx, |h, _, _| h.disk.store.clone().unwrap());
        let peer = owner.register_peer().unwrap();
        owner
            .approve(owner.preview(&peer, d.id, d.blocks[0].id).unwrap())
            .unwrap();
        f.update(cx, |h, _, _| h.refresh_agenda().unwrap());
        if panel != "daily" {
            f.keys(cx, "cmd-n");
            f.title(cx, "Notes");
            f.input(cx, "((Task");
            f.choose(cx, libraline_core::graph::Target::row(d.id, d.blocks[0].id));
            f.keys(cx, "cmd-s");
            f.settle(cx);
        }
        let before = f.doc(cx);
        match panel {
            "query" => f.op(cx, Op::QueryPages),
            "filter" => f.op(cx, Op::FilterPage),
            "bullet" => f.keys(cx, "shift-f10"),
            "daily" => f.op(cx, Op::Tools),
            _ => f.op(cx, Op::PreviewReference),
        }
        f.draw(cx);
        assert!(
            f.update(cx, |h, w, _| h.nav_focus.is_focused(w)),
            "open {panel}"
        );
        f.keys(cx, "ctrl-cmd-l");
        f.draw(cx);
        assert!(owner.deliver(&peer, |_, _| ()).is_none());
        assert_eq!(before, f.doc(cx));
        assert!(
            f.update(cx, |h, w, c| h
                .active()
                .view
                .read(c)
                .focus_handle(c)
                .is_focused(w)),
            "restore {panel}"
        );
        f.input(cx, "x");
        assert_ne!(before, f.doc(cx));
    }
}

#[gpui::test]
fn command_lock_closes_expanded_references(cx: &mut TestAppContext) {
    let (f, _dir, _) = link_sample(cx);
    f.update(cx, |h, _, _| {
        h.references = Some(h.active().view.entity_id())
    });
    f.keys(cx, "cmd-/");
    f.input(cx, "Lock collaboration");
    f.keys(cx, "enter");
    assert!(f.update(cx, |h, _, _| matches!(
        h.delegation,
        Some(delegation::Panel::Locked(_))
    ) && h.references.is_none()));
}

#[gpui::test]
fn browsing_preserves_pending_panels_and_feedback(cx: &mut TestAppContext) {
    use delegation::{Choice, Panel};
    for case in ["convert", "converted", "memory", "candidates", "preview"] {
        let dir = tempfile::tempdir().unwrap();
        let f = Fixture::new(cx);
        f.attach(cx, &dir, true);
        cx.simulate_window_resize(f.window, size(px(1150.), px(900.)));
        f.title(cx, "Example");
        f.input(cx, "Task");
        if case == "memory" {
            f.op(cx, Op::Decision);
        }
        if case == "preview" {
            f.keys(cx, "cmd-enter");
        }
        f.keys(cx, "cmd-s");
        f.settle(cx);
        match case {
            "memory" => {
                f.op(cx, Op::Memory);
                f.keys(cx, "cmd-f tab cmd-enter");
                f.input(cx, "Scope | Summary");
                f.keys(cx, "enter");
            }
            "candidates" => f.input(cx, " [[Example"),
            _ => {
                f.keys(cx, "cmd-/");
                f.input(cx, "Delegate");
                f.keys(cx, "enter");
                if case == "converted" {
                    f.op(cx, Op::Delegate(Choice::Convert));
                }
            }
        }
        let doc = f.doc(cx);
        let mut v = gpui::VisualTestContext::from_window(f.window, cx);
        let title = v.debug_bounds("page-title-0").unwrap().origin;
        let body = f.bullet_point(cx, 0);
        let selection = |h: &mut Desktop, _: &mut Window, _: &mut Context<Desktop>| {
            let id = h.active().id;
            h.workspace.session(id).unwrap().view(id).unwrap().selection
        };
        let original = f.update(cx, selection);
        for search in [true, false] {
            for stage in ["initial", "open", "no-match", "type", "repeat", "escape"] {
                match stage {
                    "open" if search => {
                        let find = v.debug_bounds("writing-search").unwrap().center();
                        v.simulate_click(find, Default::default());
                        f.draw(cx);
                    }
                    "open" => f.keys(cx, "cmd-/"),
                    "type" => f.input(cx, "task"),
                    "no-match" => {
                        if !search {
                            f.input(cx, "xyzzy unavailable command");
                        }
                        f.keys(cx, "enter");
                    }
                    "repeat" => {
                        let input =
                            f.update(cx, |h, _, _| h.field.as_ref().unwrap().view.entity_id());
                        for chord in ["cmd-f", "cmd-/", "cmd-f", "cmd-/"] {
                            f.keys(cx, chord);
                            assert_eq!(
                                input,
                                f.update(cx, |h, _, _| h.field.as_ref().unwrap().view.entity_id())
                            );
                            assert_eq!(v.debug_bounds("page-title-0").unwrap().origin, title);
                            assert_eq!(f.bullet_point(cx, 0), body);
                        }
                    }
                    "escape" => f.keys(cx, "escape"),
                    _ => {}
                }
                f.update(cx, |h, w, c| {
                    if matches!(stage, "open" | "type" | "repeat" | "no-match") {
                        let field = h.field.as_ref().unwrap();
                        assert_eq!(field.search.is_some(), search);
                        assert_eq!(field.palette.is_some(), !search);
                    } else {
                        assert!(h.field.is_none());
                        assert!(h.active().view.read(c).focus_handle(c).is_focused(w));
                    }
                    assert!(
                        match case {
                            "convert" => matches!(h.delegation, Some(Panel::Convert(..))),
                            "converted" => h.status.starts_with("Converted"),
                            "preview" => matches!(h.delegation, Some(Panel::Task { .. })),
                            "memory" => h.status.starts_with("Recorded."),
                            _ => h.menu.is_some(),
                        },
                        "{case} {stage} {}",
                        h.status
                    );
                });
                assert_eq!(
                    v.debug_bounds("page-title-0").unwrap().origin,
                    title,
                    "{case} {stage}"
                );
                assert_eq!(f.bullet_point(cx, 0), body);
                assert_eq!(f.doc(cx), doc);
                assert_eq!(f.update(cx, selection), original);
            }
        }
        f.keys(cx, "cmd-/");
        f.input(cx, "Lock collaboration");
        f.keys(cx, "enter");
        assert!(
            f.update(cx, |h, _, _| matches!(h.delegation, Some(Panel::Locked(_)))
                && h.menu.is_none())
        );
    }
}

#[gpui::test]
fn pending_exit_precedes_browsing(cx: &mut TestAppContext) {
    let f = Fixture::new(cx);
    f.input(cx, "draft");
    f.update(cx, |h, w, c| h.intent(Intent::Quit, false, w, c));
    f.keys(cx, "cmd-f cmd-/");
    assert!(f.update(cx, |h, _, _| h.field.is_none()
        && h.disk.confirm == Some(Intent::Quit)));
    f.keys(cx, "escape cmd-f");
    assert!(f.update(
        cx,
        |h, _, _| h.field.as_ref().is_some_and(|f| f.search.is_some()) && h.disk.confirm.is_none()
    ));
}

#[gpui::test]
fn adjusted_preview_survives_browsing(cx: &mut TestAppContext) {
    use delegation::{Choice::*, Panel};
    let dir = tempfile::tempdir().unwrap();
    let f = Fixture::new(cx);
    f.attach(cx, &dir, true);
    f.input(cx, "Optional context");
    f.keys(cx, "enter");
    f.input(cx, "Task");
    f.keys(cx, "cmd-enter cmd-s");
    f.settle(cx);
    let doc = f.doc(cx);
    f.keys(cx, "cmd-/");
    f.input(cx, "Memory");
    f.keys(cx, "enter");
    assert!(f.update(cx, |h, _, _| h.board.memory == Some(doc.id)));
    f.keys(cx, "cmd-/");
    f.input(cx, "Delegate");
    f.keys(cx, "enter");
    let (index, selected) = f.update(cx, |h, _, _| {
        let Some(Panel::Task { preview, .. }) = &h.delegation else {
            panic!("{}", h.status)
        };
        let i = preview
            .options()
            .iter()
            .position(|c| c.block == doc.blocks[0].id)
            .unwrap();
        (
            i,
            preview
                .grant()
                .clips
                .iter()
                .any(|c| c.block == doc.blocks[0].id),
        )
    });
    for change in [Toggle(index), Write, Duration(600)] {
        f.op(cx, Op::Delegate(change));
    }
    let snapshot = |h: &mut Desktop, _: &mut Window, _: &mut Context<Desktop>| {
        let Some(Panel::Task { preview, .. }) = &h.delegation else {
            panic!("{}", h.status)
        };
        preview.grant().clone()
    };
    let before = f.update(cx, snapshot);
    assert_eq!(
        before.clips.iter().any(|c| c.block == doc.blocks[0].id),
        !selected
    );
    assert!(before.write);
    assert_eq!(before.expires - before.issued, 600);
    let mut v = gpui::VisualTestContext::from_window(f.window, cx);
    let title = v.debug_bounds("page-title-0").unwrap().origin;
    let body = f.bullet_point(cx, 0);
    for chord in ["more", "cmd-/", "cmd-f"] {
        if chord == "more" {
            let more = v.debug_bounds("More actions").unwrap().center();
            v.simulate_click(more, Default::default());
            f.draw(cx);
            assert!(f.update(cx, |h, _, _| h.daily.more.is_some()));
        } else {
            f.keys(cx, chord);
            if chord == "cmd-/" {
                f.input(cx, "xyzzy unavailable command");
            }
            f.keys(cx, "enter");
            assert!(f.update(cx, |h, _, _| h.field.is_some()));
        }
        assert_eq!(title, v.debug_bounds("page-title-0").unwrap().origin);
        assert_eq!(body, f.bullet_point(cx, 0));
        assert!(before == f.update(cx, snapshot));
        f.keys(cx, "escape");
        assert!(f.update(cx, |h, _, _| h.field.is_none() && h.daily.more.is_none()));
        assert_eq!(title, v.debug_bounds("page-title-0").unwrap().origin);
        assert_eq!(body, f.bullet_point(cx, 0));
        assert!(before == f.update(cx, snapshot));
    }
    for chord in ["cmd-/", "cmd-f", "find"] {
        if chord == "find" {
            let find = v.debug_bounds("writing-search").unwrap().center();
            v.simulate_click(find, Default::default());
            f.draw(cx);
        } else {
            f.keys(cx, chord);
        }
        assert!(
            f.update(cx, |h, _, _| h.field.as_ref().is_some_and(|f| {
                if chord == "cmd-/" {
                    f.palette.is_some()
                } else {
                    f.search.is_some()
                }
            })),
            "{chord}"
        );
        f.input(cx, "task");
        assert!(f.update(cx, |h, _, _| h.field.is_some()));
        assert!(before == f.update(cx, snapshot));
        f.keys(cx, "escape");
        assert!(f.update(cx, |h, _, _| h.field.is_none()));
        assert!(before == f.update(cx, snapshot));
        assert!(f.update(cx, |h, _, _| {
            h.disk
                .store
                .as_ref()
                .unwrap()
                .history(None)
                .unwrap()
                .access
                .grants
                .is_empty()
        }));
        assert_eq!(f.doc(cx), doc);
    }
    f.op(cx, Op::Tools);
    f.op(cx, Op::Pages);
    f.draw(cx);
    assert!(before == f.update(cx, snapshot));
    assert!(f.update(cx, |h, w, c| h.daily.more.is_none()
        && h.field.is_none()
        && h.active().view.read(c).focus_handle(c).is_focused(w)));
    f.keys(cx, "escape");
    f.keys(cx, "cmd-f");
    assert!(f.update(cx, |h, _, _| {
        h.field.as_ref().is_some_and(|f| f.memory.is_some())
    }));
}

#[gpui::test]
fn title_error_then_find_keeps_body_in_place(cx: &mut TestAppContext) {
    let f = Fixture::new(cx);
    let dir = tempfile::tempdir().unwrap();
    f.attach(cx, &dir, true);
    f.title(cx, "Example");
    f.input(cx, "task");
    f.keys(cx, "cmd-s");
    f.settle(cx);
    f.keys(cx, "cmd-n");
    f.title(cx, "Second");
    f.input(cx, "draft");
    f.keys(cx, "cmd-s");
    f.settle(cx);
    let mut v = gpui::VisualTestContext::from_window(f.window, cx);
    let before = v.debug_bounds("page-title-0").unwrap().origin;
    let body = f.bullet_point(cx, 0);
    f.keys(cx, "cmd-r");
    f.input(cx, "Example");
    f.keys(cx, "enter");
    assert!(f.update(cx, |h, _, _| !h.status.is_empty()
        && h.field.as_ref().unwrap().title));
    assert!(
        v.debug_bounds("toolbar-notice")
            .is_some_and(|b| b.size.width > px(0.))
    );
    for chord in ["cmd-f", "cmd-/"] {
        f.keys(cx, chord);
        assert!(f.update(cx, |h, _, _| h.field.as_ref().unwrap().title));
        assert_eq!(before, v.debug_bounds("page-title-0").unwrap().origin);
        assert_eq!(body, f.bullet_point(cx, 0));
    }
    f.input(cx, " corrected");
    let point = v.debug_bounds("writing-search").unwrap().center();
    v.simulate_click(point, Default::default());
    f.draw(cx);
    assert!(f.update(cx, |h, _, _| {
        h.field.as_ref().is_some_and(|f| f.search.is_some())
    }));
    assert_eq!(f.doc(cx).title, "Example corrected");
    assert_eq!(before, v.debug_bounds("page-title-0").unwrap().origin);
    assert_eq!(body, f.bullet_point(cx, 0));
    f.keys(cx, "escape");
    assert_eq!(body, f.bullet_point(cx, 0));
}

#[gpui::test]
fn quiet_delete_history_task_and_empty_sibling(cx: &mut TestAppContext) {
    let (f, dir) = Fixture::diary(cx);
    let today = f.update(cx, |h, _, _| h.daily.current.unwrap().1);
    f.update(cx, |h, w, c| h.start_autosave(w, c));
    f.input(cx, "today");
    f.autosave_wait(cx);
    let untouched = f.doc(cx);
    let yesterday = today - chrono::Duration::days(1);
    f.daily_open(cx, yesterday);
    f.input(cx, "a");
    f.keys(cx, "backspace cmd-enter enter");
    let task = f.doc(cx);
    assert_eq!(task.blocks.len(), 2);
    assert!(matches!(task.blocks[0].content.kind, Kind::Task { .. }));
    f.autosave_wait(cx);
    f.daily_open(cx, today);
    for _ in 0..3 {
        f.draw(cx);
    }
    let mut v = gpui::VisualTestContext::from_window(f.window, cx);
    let row = v.debug_bounds(format!("daily-{yesterday}").leak()).unwrap();
    v.simulate_click(
        row.origin + gpui::point(px(42.), px(36.)),
        Default::default(),
    );
    f.draw(cx);
    assert_eq!(f.doc(cx).id, task.id);
    f.keys(cx, "backspace");
    assert_eq!(f.doc(cx).blocks.len(), 1);
    assert_eq!(f.doc(cx).blocks[0].id, task.blocks[0].id);
    f.keys(cx, "backspace");
    assert!(f.doc(cx).blocks.is_empty());
    f.keys(cx, "cmd-z cmd-z");
    assert_eq!(f.doc(cx).blocks, task.blocks);
    f.keys(cx, "cmd-shift-z cmd-shift-z");
    f.autosave_wait(cx);
    assert!(!f.dirty(cx));
    assert!(f.doc(cx).blocks.is_empty());
    f.update(cx, |h, _, _| drop(h.disk.store.take()));
    let saved = libraline_service::NoteService::open(dir.path())
        .unwrap()
        .snapshot()
        .unwrap();
    assert!(saved.docs[&task.id].blocks.is_empty());
    assert_eq!(saved.docs[&untouched.id], untouched);
}

#[gpui::test]
fn quiet_delete_task_prefix_and_forward(cx: &mut TestAppContext) {
    let f = Fixture::new(cx);
    f.input(cx, "one");
    f.keys(cx, "cmd-enter home backspace");
    assert_eq!(f.doc(cx).blocks[0].content.kind, Kind::Paragraph);
    assert_eq!(f.state(cx).1, ["one"]);
    f.keys(cx, "end enter");
    f.input(cx, "two");
    f.keys(cx, "up end delete");
    assert_eq!(f.state(cx).1, ["onetwo"]);
    f.keys(cx, "cmd-z cmd-a backspace");
    assert!(f.doc(cx).blocks.is_empty());
}

#[gpui::test]
fn quiet_forms_keep_daily_content_in_place(cx: &mut TestAppContext) {
    let (f, _dir) = Fixture::diary(cx);
    f.input(cx, "note");
    f.draw(cx);
    let mut v = gpui::VisualTestContext::from_window(f.window, cx);
    let before = v.debug_bounds("daily-stream").unwrap();
    for (op, selector) in [
        (Op::Source, "inline-prompt"),
        (Op::Formula, "inline-prompt"),
        (Op::PickDay, "date-picker"),
    ] {
        f.op(cx, op);
        f.draw(cx);
        assert_eq!(v.debug_bounds("daily-stream").unwrap(), before);
        assert!(v.debug_bounds(selector).unwrap().size.height > px(35.));
        if matches!(op, Op::PickDay) {
            let month = f.update(cx, |h, _, _| h.daily.picker.unwrap());
            let next = v.debug_bounds("Next month").unwrap().center();
            v.simulate_click(next, Default::default());
            f.draw(cx);
            assert_ne!(month, f.update(cx, |h, _, _| h.daily.picker.unwrap()));
        }
        f.keys(cx, "escape");
        assert_eq!(f.state(cx).1, ["note"]);
    }
    f.op(cx, Op::Source);
    f.input(cx, "Web | Example | https://example.org");
    let apply = v.debug_bounds("Apply").unwrap().center();
    assert!(v.debug_bounds("inline-prompt").unwrap().contains(&apply));
    v.simulate_click(apply, Default::default());
    f.draw(cx);
    assert!(matches!(
        f.doc(cx).blocks[0].content.kind,
        Kind::Source { .. }
    ));
}

#[gpui::test]
fn quiet_reverse_selection_and_task_children(cx: &mut TestAppContext) {
    let f = Fixture::new(cx);
    f.input(cx, "first");
    f.keys(cx, "enter");
    f.input(cx, "second");
    f.keys(cx, "enter");
    f.input(cx, "third");
    let original = f.doc(cx);
    f.select(
        cx,
        Selection {
            anchor: Point::new(original.blocks[2].id, 2),
            focus: Point::new(original.blocks[0].id, 3),
        },
    );
    f.keys(cx, "delete");
    assert_eq!(f.state(cx).1, ["firird"]);
    f.keys(cx, "cmd-z");
    assert_eq!(f.doc(cx).blocks, original.blocks);
    f.select(cx, Selection::caret(Point::new(original.blocks[1].id, 0)));
    f.keys(cx, "tab up home cmd-enter");
    let task = f.doc(cx);
    assert_eq!(task.blocks[1].depth, 1);
    assert!(matches!(task.blocks[0].content.kind, Kind::Task { .. }));
    f.keys(cx, "shift-end backspace backspace");
    assert_eq!(f.state(cx).1, ["", "second", "third"]);
    assert_eq!(f.doc(cx).blocks[0].content.kind, Kind::Paragraph);
    assert_eq!(f.doc(cx).blocks[1], task.blocks[1]);
}

#[gpui::test]
fn quiet_empty_block_menu_and_split(cx: &mut TestAppContext) {
    let f = Fixture::new(cx);
    f.input(cx, "text");
    f.keys(cx, "enter cmd-enter cmd-d");
    let bullet = f.bullet_point(cx, 1);
    f.right_click(cx, bullet);
    let mut v = gpui::VisualTestContext::from_window(f.window, cx);
    let row = v.debug_bounds("bullet-action-8").unwrap();
    v.simulate_click(row.center(), Default::default());
    f.draw(cx);
    assert_eq!(f.state(cx).1, ["text"]);
    f.keys(cx, "cmd-j cmd-z");
    assert_eq!(f.state(cx).1, ["text", ""]);
    f.keys(cx, "cmd-alt-down alt-backspace");
    assert_eq!(f.state(cx).1, ["text"]);
}

#[gpui::test]
fn quiet_preserve_hidden_and_partial_trees(cx: &mut TestAppContext) {
    let f = Fixture::new(cx);
    f.input(cx, "A");
    f.keys(cx, "enter tab");
    f.input(cx, "B");
    f.keys(cx, "enter shift-tab");
    f.input(cx, "C");
    let original = f.doc(cx);
    f.keys(cx, "cmd-alt-up cmd-up");
    assert!(!f.update(cx, |h, _, _| {
        h.active().map.rows.contains(&original.blocks[1].id)
    }));
    f.keys(cx, "cmd-a backspace");
    assert_eq!(f.doc(cx).blocks, original.blocks);
    f.keys(cx, "cmd-alt-up cmd-down");
    f.select(
        cx,
        Selection {
            anchor: Point::new(original.blocks[1].id, 0),
            focus: Point::new(original.blocks[2].id, 1),
        },
    );
    f.keys(cx, "delete");
    assert_eq!(f.state(cx).1, ["A"]);
    f.keys(cx, "cmd-z");
    f.select(
        cx,
        Selection {
            anchor: Point::new(original.blocks[0].id, 0),
            focus: Point::new(original.blocks[1].id, 0),
        },
    );
    f.keys(cx, "backspace");
    assert_eq!(f.state(cx).1, ["", "B", "C"]);
    assert_eq!(f.doc(cx).blocks[1], original.blocks[1]);
}

#[gpui::test]
fn quiet_reference_popup_stays_over_page(cx: &mut TestAppContext) {
    let f = Fixture::new(cx);
    let dir = tempfile::tempdir().unwrap();
    f.attach(cx, &dir, true);
    f.title(cx, "Example");
    f.input(cx, "word");
    let mut v = gpui::VisualTestContext::from_window(f.window, cx);
    let before = v.debug_bounds("page-title-0").unwrap();
    f.input(cx, " [[Exam");
    assert_eq!(before, v.debug_bounds("page-title-0").unwrap());
    let menu = v.debug_bounds("reference-menu").unwrap();
    let hit = v.debug_bounds("reference-hit-1").unwrap().center();
    assert!(menu.contains(&hit));
    v.simulate_click(hit, Default::default());
    f.draw(cx);
    assert!(f.update(cx, |h, _, _| h.menu.is_none()));
    assert_eq!(f.chip(cx), "Example");
}

#[gpui::test]
fn quiet_excluded_empty_task_and_folded_parent(cx: &mut TestAppContext) {
    let f = Fixture::new(cx);
    f.input(cx, "first");
    f.keys(cx, "enter tab cmd-enter");
    let original = f.doc(cx);
    f.select(
        cx,
        Selection {
            anchor: Point::new(original.blocks[0].id, 0),
            focus: Point::new(original.blocks[1].id, 0),
        },
    );
    f.keys(cx, "delete");
    assert_eq!(f.state(cx).1, ["", ""]);
    assert_eq!(f.doc(cx).blocks[1], original.blocks[1]);
    f.keys(cx, "cmd-z");
    f.select(cx, Selection::caret(Point::new(original.blocks[1].id, 0)));
    f.keys(cx, "shift-tab cmd-enter cmd-enter");
    f.input(cx, "second");
    f.keys(cx, "enter tab");
    f.input(cx, "child");
    f.keys(cx, "up cmd-up");
    let tree = f.doc(cx);
    assert!(!f.update(cx, |h, _, _| {
        h.active().map.rows.contains(&tree.blocks[2].id)
    }));
    f.select(cx, Selection::caret(Point::new(tree.blocks[0].id, 5)));
    f.keys(cx, "delete alt-delete");
    assert_eq!(f.doc(cx).blocks, tree.blocks);
    f.select(cx, Selection::caret(Point::new(tree.blocks[1].id, 0)));
    f.keys(cx, "backspace alt-backspace");
    assert_eq!(f.doc(cx).blocks, tree.blocks);
    f.select(
        cx,
        Selection {
            anchor: Point::new(tree.blocks[0].id, 1),
            focus: Point::new(tree.blocks[1].id, 1),
        },
    );
    f.keys(cx, "backspace");
    let edited = f.doc(cx);
    assert_eq!(edited.blocks[0].content.body.plain(), "f");
    assert_eq!(edited.blocks[1].content.body.plain(), "econd");
    assert_eq!(edited.blocks[1].id, tree.blocks[1].id);
    assert_eq!(edited.blocks[2], tree.blocks[2]);
    f.keys(cx, "cmd-z");
    assert_eq!(f.doc(cx).blocks, tree.blocks);
}

#[gpui::test]
fn quiet_join_keeps_left_identity_and_neighbor_tasks(cx: &mut TestAppContext) {
    let f = Fixture::new(cx);
    f.input(cx, "body");
    f.keys(cx, "home enter down end enter tab");
    f.input(cx, "child");
    let tree = f.doc(cx);
    assert_eq!(f.state(cx).1, ["", "body", "child"]);
    f.select(cx, Selection::caret(Point::new(tree.blocks[1].id, 0)));
    f.keys(cx, "backspace");
    assert_eq!(f.state(cx).1, ["body", "child"]);
    let joined = f.doc(cx);
    assert_eq!(joined.blocks[0].id, tree.blocks[0].id);
    assert_eq!(joined.blocks[1], tree.blocks[2]);
    f.keys(cx, "cmd-z");
    assert_eq!(f.doc(cx).blocks, tree.blocks);
    f.select(cx, Selection::caret(Point::new(tree.blocks[1].id, 0)));
    f.keys(cx, "cmd-alt-1 home");
    let heading = f.doc(cx);
    assert_eq!(heading.blocks[1].content.style, libraline_core::Style::H1);
    f.keys(cx, "backspace");
    assert_eq!(f.doc(cx).blocks, heading.blocks);
    f.keys(cx, "cmd-z");
    assert_eq!(f.doc(cx).blocks, tree.blocks);
    f.select(cx, Selection::caret(Point::new(tree.blocks[0].id, 0)));
    f.keys(cx, "cmd-enter");
    let tasks = f.doc(cx);
    f.select(cx, Selection::caret(Point::new(tree.blocks[1].id, 0)));
    f.keys(cx, "backspace");
    assert_eq!(f.doc(cx).blocks, tasks.blocks);
}

#[gpui::test]
fn daily_blank_caret_matches_hint(cx: &mut TestAppContext) {
    let (f, _dir) = Fixture::diary(cx);
    f.draw(cx);
    let before = f.update(cx, |h, _, c| {
        h.daily
            .blank
            .as_ref()
            .unwrap()
            .read(c)
            .query(NativeCaret)
            .unwrap()
    });
    assert!(
        (14.0..=17.0).contains(&f32::from(before.size.height)),
        "{before:?}"
    );
}

impl Fixture {
    fn chat_settle(&self, cx: &mut TestAppContext) {
        let start = std::time::Instant::now();
        while self.update(cx, |h, _, _| h.chat.running()) {
            assert!(start.elapsed().as_secs() < 4);
            cx.background_executor
                .advance_clock(std::time::Duration::from_millis(60));
            self.draw(cx);
            std::thread::yield_now();
        }
        self.draw(cx);
    }
}

#[gpui::test]
fn chatgpt_stream_in_first_child_and_undo(cx: &mut TestAppContext) {
    use chatgpt::TestEvent as Event;
    let f = Fixture::new(cx);
    f.input(cx, "Original");
    f.keys(cx, "cmd-enter enter tab");
    f.input(cx, "Existing child");
    let original = f.doc(cx);
    f.keys(cx, "up home /");
    f.input(cx, "chatgpt");
    f.keys(cx, "enter");
    assert!(f.update(cx, |h, _, _| h.field.is_none()
        && h.chat.armed()
        && !h.chat.showing()
        && !h.has_active_excerpts()));
    assert_eq!(f.state(cx).1, ["#chatgpt Original", "Existing child"]);
    f.input(cx, " question");
    let question = f.doc(cx);
    assert_eq!(
        question.blocks[0].content.body.plain(),
        "#chatgpt Original question"
    );
    assert_eq!(
        question.blocks[0].content.kind,
        original.blocks[0].content.kind
    );
    f.keys(cx, "enter");
    let tx = f.update(cx, |h, _, _| h.chat.test_stream());
    let preview = |cx: &mut TestAppContext| {
        f.update(cx, |h, _, c| {
            let rows = h.active().view.read(c).document().blocks();
            assert_eq!(rows.len(), 3);
            assert_eq!(rows[1].kind().list_item_data().unwrap().indent_level, 1);
            text(&rows[1]).to_owned()
        })
    };
    assert_eq!(preview(cx), "Thinking…");
    for (delta, expected) in [("Hello", "Hello"), (" world", "Hello world")] {
        tx.send(Event::Delta(delta.into())).unwrap();
        cx.background_executor
            .advance_clock(std::time::Duration::from_millis(60));
        f.draw(cx);
        assert_eq!(preview(cx), expected);
        assert_eq!(f.doc(cx), question);
    }
    tx.send(Event::Done(Ok("Hello world".into()))).unwrap();
    f.chat_settle(cx);
    let d = f.doc(cx);
    assert_eq!(
        f.state(cx).1,
        [
            "#chatgpt Original question",
            "Hello world",
            "Existing child"
        ]
    );
    assert_eq!(d.blocks[1].depth, 1);
    assert_eq!(d.blocks[2], original.blocks[1]);
    f.keys(cx, "cmd-z");
    assert_eq!(f.doc(cx).blocks, question.blocks);
    f.keys(cx, "cmd-shift-z");
    assert_eq!(f.doc(cx).blocks, d.blocks);
}

#[gpui::test]
fn chatgpt_blank_day_cancel_failure_and_autosave(cx: &mut TestAppContext) {
    let (f, dir) = Fixture::diary(cx);
    f.update(cx, |h, w, c| h.start_autosave(w, c));
    f.keys(cx, "/");
    f.input(cx, "chatgpt");
    f.keys(cx, "enter enter");
    assert_eq!(f.state(cx).1, ["#chatgpt "]);
    assert!(f.update(cx, |h, _, _| !h.chat.showing()));
    f.input(cx, "Cancel");
    f.keys(cx, "enter escape");
    f.chat_settle(cx);
    assert_eq!(f.state(cx).1, ["#chatgpt Cancel"]);
    f.op(cx, Op::ChatGPT);
    f.input(cx, " test-fail");
    f.keys(cx, "enter");
    f.chat_settle(cx);
    assert!(f.update(cx, |h, _, _| h.chat.showing() && !h.chat.running()));
    assert_eq!(f.doc(cx).blocks.len(), 1);
    f.keys(cx, "escape cmd-a");
    f.input(cx, "Write a story");
    f.op(cx, Op::ChatGPT);
    f.keys(cx, "enter");
    f.chat_settle(cx);
    let saved = f.doc(cx);
    assert_eq!(saved.blocks.len(), 2);
    assert_eq!(
        saved.blocks[0].content.body.plain(),
        "#chatgpt Write a story"
    );
    assert_eq!(saved.blocks[1].depth, 1);
    f.autosave_wait(cx);
    assert!(!f.dirty(cx));
    f.update(cx, |h, _, _| drop(h.disk.store.take()));
    let disk = libraline_service::NoteService::open(dir.path())
        .unwrap()
        .snapshot()
        .unwrap();
    assert_eq!(disk.docs[&saved.id], saved);
}

#[gpui::test]
fn chatgpt_context_menu_and_stale_revision(cx: &mut TestAppContext) {
    let f = Fixture::new(cx);
    f.input(cx, "one");
    f.keys(cx, "enter");
    f.input(cx, "two");
    f.keys(cx, "cmd-d");
    let bullet = f.bullet_point(cx, 0);
    f.right_click(cx, bullet);
    let mut v = gpui::VisualTestContext::from_window(f.window, cx);
    let ask = v.debug_bounds("bullet-action-4").unwrap().center();
    v.simulate_click(ask, Default::default());
    f.draw(cx);
    assert!(f.update(cx, |h, _, _| h.chat.armed() && h.field.is_none()));
    f.input(cx, "help");
    f.keys(cx, "enter");
    assert!(f.update(cx, |h, _, _| h.chat.running()));
    f.update(cx, |h, _, c| {
        let view = h.active().id;
        let d = h.workspace.session(view).unwrap().doc();
        h.workspace
            .edit(
                view,
                d.revision,
                vec![Edit::Replace(d.blocks[0].id, 0..0, Body::from("New "))],
            )
            .unwrap();
        h.sync(c);
    });
    f.chat_settle(cx);
    assert_eq!(f.state(cx).1, ["New #chatgpt onehelp", "two"]);
    f.keys(cx, "escape");
    f.op(cx, Op::ChatGPT);
    f.input(cx, "help");
    f.keys(cx, "enter");
    let question = f.doc(cx);
    f.op(cx, Op::CrossLock);
    f.chat_settle(cx);
    assert_eq!(f.doc(cx), question);
}

#[gpui::test]
fn compact_page_search_preview_and_count(cx: &mut TestAppContext) {
    let (f, _dir, [id, ..]) = link_sample(cx);
    f.keys(cx, "enter");
    f.input(cx, "[[");
    let mut v = gpui::VisualTestContext::from_window(f.window, cx);
    assert!(v.debug_bounds("reference-empty").is_some());
    assert!(v.debug_bounds("reference-hit-1").is_none());
    f.keys(cx, "enter");
    assert!(f.update(cx, |h, _, _| h.menu.as_ref().unwrap().prompting()));
    f.input(cx, "Sta");
    assert!(v.debug_bounds("reference-empty").is_none());
    assert_eq!(
        v.debug_bounds("reference-hit-1").unwrap().size.height,
        px(33.)
    );
    f.update(cx, |h, _, _| {
        let menu = h.menu.as_ref().unwrap();
        assert_eq!(menu.items[0].0.document, id);
        assert_eq!(menu.page.as_ref().unwrap().counts[&id], 2);
    });
    f.keys(cx, "ctrl-o");
    assert!(v.debug_bounds("reference-preview").is_some());
    f.keys(cx, "escape");
    assert!(v.debug_bounds("reference-preview").is_none());
    f.keys(cx, "enter");
    assert_eq!(f.chip(cx), "Station");
    f.keys(cx, "cmd-z");
    assert_eq!(f.state(cx).1.last().unwrap(), "[[Sta");
}

#[gpui::test]
fn reference_presentation_roundtrip(cx: &mut TestAppContext) {
    use libraline_core::graph::Target;
    let dir = tempfile::tempdir().unwrap();
    let f = Fixture::new(cx);
    f.attach(cx, &dir, true);
    f.title(cx, "Mega2");
    f.input(cx, "A synthetic page for link layout");
    f.keys(cx, "cmd-s");
    f.settle(cx);
    let target = Target::page(f.doc(cx).id);
    f.keys(cx, "cmd-n");
    f.title(cx, &daily::title(chrono::Local::now().date_naive()));
    f.input(cx, "[[Me");
    f.keys(cx, "enter");
    f.input(cx, " | Collaboration and tools");
    f.keys(cx, "enter tab cmd-k");
    f.input(cx, "Project documentation | https://example.invalid/");
    f.keys(cx, "enter");
    f.keys(cx, "enter");
    f.input(cx, "See ");
    f.input(cx, "[[Me");
    f.keys(cx, "enter");
    let doc = f.doc(cx);
    assert_eq!(doc.blocks.len(), 3);
    assert_eq!(doc.blocks[0].content.body.0[0], target.span(String::new()));
    f.update(cx, |h, _, c| {
        let rows = h.active().view.read(c).document().blocks();
        let page = &rows[0].kind().inline_content().unwrap().objects[0].object;
        assert_eq!(
            *page.read_data::<inline_link::Reference>().unwrap(),
            ("Mega2".to_owned(), true)
        );
        let link = rows[1].kind().inline_content().unwrap();
        let style = link.style_at(0);
        assert_eq!(
            style.color,
            Some(gpui_rich::model::style::RgbaColor::rgb(51, 122, 183))
        );
        assert!(matches!(style.underline,Some(gpui_rich::model::style::UnderlineKind::Wavy(color)) if color.a==0));
        assert_eq!(style.link.unwrap().href,"https://example.invalid/");
        assert_eq!(link.text.as_str(), "Project documentation");
    });
    f.keys(cx, "backspace");
    assert_eq!(f.doc(cx).blocks[2].content.body.plain(), "See ");
    f.keys(cx, "cmd-z");
    assert_eq!(f.doc(cx).blocks, doc.blocks);
    f.keys(cx, "cmd-s");
    f.settle(cx);
    f.update(cx, |h, _, _| drop(h.disk.store.take()));
    f.attach(cx, &dir, false);
    f.update(cx, |h, _, c| h.jump(Target::page(doc.id), c).unwrap());
    assert_eq!(f.chip(cx), "Mega2");
    f.draw(cx);
    let page = f.bullet_point(cx, 0) + gpui::point(px(26.), px(0.));
    let web = f.bullet_point(cx, 1) + gpui::point(px(26.), px(0.));
    let mut v = gpui::VisualTestContext::from_window(f.window, cx);
    v.simulate_click(web + gpui::point(px(230.), px(0.)), Default::default());
    v.simulate_mouse_move(web, None, Default::default());
    v.simulate_mouse_down(web, gpui::MouseButton::Left, Default::default());
    v.simulate_mouse_move(
        web + gpui::point(px(28.), px(0.)),
        Some(gpui::MouseButton::Left),
        Default::default(),
    );
    v.simulate_mouse_up(web, gpui::MouseButton::Left, Default::default());
    f.draw(cx);
    assert!(cx.opened_url().is_none());
    v.simulate_click(web, Default::default());
    f.draw(cx);
    assert_eq!(cx.opened_url().as_deref(), Some("https://example.invalid/"));
    v.simulate_click(page, Default::default());
    f.draw(cx);
    assert_eq!(f.doc(cx).id, target.document);
    f.keys(cx, "cmd-,");
    assert_eq!(f.doc(cx).blocks, doc.blocks);
}

#[test]
fn daily_page_labels_preserve_aliases_and_block_text() {
    use libraline_core::{Body, Id, graph::Target};
    let id = Id::encode([1; 12]);
    let page = Target::page(id);
    let block = Target::row(id, Id::encode([2; 12]));
    let canonical = daily::title(target_date());
    let excerpt = |target: Target, alias: &str| {
        inline_link::Excerpt::new(&Body(vec![target.span(alias.into())]), |_, _| {
            canonical.clone()
        })
        .text
    };
    assert_eq!(excerpt(page, ""), "[[2028-02-29]]");
    assert_eq!(excerpt(page, &canonical), "[[Daily · 2028-02-29]]");
    assert_eq!(excerpt(block, ""), canonical);
    for title in ["Daily · Notes", "Daily · 2027-02-29", "2028-02-29"] {
        assert_eq!(inline_link::page_label(title), title);
    }
}

#[gpui::test]
fn chatgpt_command_required_and_tag_removal_cancels(cx: &mut TestAppContext) {
    let f = Fixture::new(cx);
    f.input(cx, "#chatgpt ordinary note");
    f.keys(cx, "enter");
    assert_eq!(f.state(cx).1, ["#chatgpt ordinary note", ""]);
    f.op(cx, Op::ChatGPT);
    f.keys(cx, "cmd-shift-left");
    f.input(cx, "ordinary note");
    f.keys(cx, "enter");
    assert!(!f.update(cx, |h, _, _| h.chat.showing() || h.chat.armed()));
    assert_eq!(
        f.state(cx).1,
        ["#chatgpt ordinary note", "ordinary note", ""]
    );
}

#[gpui::test]
fn chatgpt_empty_document_split_and_stream_cancel(cx: &mut TestAppContext) {
    let f = Fixture::new(cx);
    f.keys(cx, "cmd-d cmd-shift-backspace");
    assert!(f.doc(cx).blocks.is_empty());
    f.keys(cx, "/");
    f.input(cx, "chatgpt");
    f.keys(cx, "enter");
    assert_eq!(f.state(cx).1, ["#chatgpt "]);
    assert!(f.update(cx, |h, _, _| h.chat.armed()));
    f.input(cx, "请说明");
    f.keys(cx, "shift-enter");
    f.input(cx, "第二段");
    let d = f.doc(cx);
    assert_eq!(d.blocks[0].content.body.plain(), "#chatgpt 请说明\n第二段");
    f.keys(cx, "enter");
    let tx = f.update(cx, |h, _, _| h.chat.test_stream());
    let answer = vec!["Line of text"; 70].join("\n");
    tx.send(chatgpt::TestEvent::Delta(answer.clone())).unwrap();
    cx.background_executor
        .advance_clock(std::time::Duration::from_millis(60));
    f.draw(cx);
    f.update(cx, |h, _, c| {
        for pane in &h.tabs[h.tab] {
            let view = pane.view.read(c);
            assert_eq!(
                view.active_theme(c).scrollbar.visibility,
                ScrollbarVisibility::Hidden
            );
            assert_eq!(text(&view.document().blocks()[1]), answer);
        }
        let p = h.active();
        assert!(p.map.reply_caret.is_some());
        assert_eq!(
            p.view
                .read(c)
                .query(gpui_rich::model::query::SelectionState)
                .selection,
            p.map.reply_caret
        );
    });
    assert_eq!(f.doc(cx), d);
    f.keys(cx, "escape");
    assert!(
        tx.send(chatgpt::TestEvent::Done(Ok("Late".into())))
            .is_err()
    );
    assert_eq!(f.state(cx).1, ["#chatgpt 请说明\n第二段"]);
    f.input(cx, "!");
    assert_eq!(f.state(cx).1, ["#chatgpt 请说明\n第二段!"]);
}

#[gpui::test]
#[ignore = "requires explicit approval for a single synthetic ChatGPT request"]
fn chatgpt_live_one_block(cx: &mut TestAppContext) {
    const QUESTION: &str = "Write exactly eight short lines about the imaginary island of Juniper-17. Start the first line with Juniper-17.";
    let f = Fixture::new(cx);
    f.keys(cx, "/");
    f.input(cx, "chatgpt");
    f.keys(cx, "enter");
    f.input(cx, QUESTION);
    f.update(cx, |h, _, _| h.chat.live_sample = Some(QUESTION));
    f.keys(cx, "enter");
    let question = f.doc(cx);
    assert_eq!(question.blocks.len(), 1);
    let mut frames = 0;
    let mut previous = String::new();
    let start = std::time::Instant::now();
    while f.update(cx, |h, _, _| h.chat.running()) {
        assert!(start.elapsed().as_secs() < 350);
        assert_eq!(f.doc(cx), question);
        let (s, status) = f.update(cx, |h, _, c| {
            let rows = h.active().view.read(c).document().blocks();
            assert_eq!(rows[1].kind().list_item_data().unwrap().indent_level, 1);
            (
                rows[1..].iter().map(text).collect::<String>(),
                h.chat.preview(&question).unwrap().status,
            )
        });
        if !status && s != previous {
            assert!(!s.starts_with("Thinking…"));
            previous = s;
            frames += 1;
        }
        std::thread::sleep(std::time::Duration::from_millis(42));
        cx.background_executor
            .advance_clock(std::time::Duration::from_millis(45));
        f.draw(cx);
    }
    let d = f.doc(cx);
    assert!(d.blocks.len() >= 2);
    assert_eq!(d.blocks[1].depth, 1);
    let answer = d.blocks[1..]
        .iter()
        .map(|b| b.content.body.plain())
        .collect::<String>();
    assert!(answer.contains("Juniper-17") && !answer.starts_with("Thinking…"));
    eprintln!("Completed one question. Observed {frames} distinct partial frames.");
    assert!(frames > 0);
}

#[gpui::test]
fn chatgpt_markdown_stream_persists_as_editable_tree(cx: &mut TestAppContext) {
    use chatgpt::TestEvent as Event;
    let (f, dir) = Fixture::diary(cx);
    f.update(cx, |h, w, c| h.start_autosave(w, c));
    f.keys(cx, "/");
    f.input(cx, "chatgpt");
    f.keys(cx, "enter");
    f.input(cx, "Draft a plan");
    let before = f.doc(cx);
    f.keys(cx, "enter");
    let tx = f.update(cx, |h, _, _| h.chat.test_stream());
    let parts = [
        "## Plan\n\n- **Start",
        " here**\n  - [ ] Check `data`\n- [Read](https://example.org)\n\n```txt\na\nb\n```",
    ];
    for delta in parts {
        tx.send(Event::Delta(delta.into())).unwrap();
        cx.background_executor
            .advance_clock(std::time::Duration::from_millis(60));
        f.draw(cx);
        assert_eq!(f.doc(cx), before);
    }
    let view = |cx: &mut TestAppContext| {
        f.update(cx, |h, _, c| {
            h.active().view.read(c).document().blocks()[1..]
                .iter()
                .map(|b| {
                    (
                        b.kind().list_item_data().unwrap().indent_level,
                        text(b).to_owned(),
                        b.style().clone(),
                    )
                })
                .collect::<Vec<_>>()
        })
    };
    let preview = view(cx);
    assert_eq!(
        preview
            .iter()
            .map(|(d, s, _)| (*d, s.as_str()))
            .collect::<Vec<_>>(),
        [
            (1, "Plan"),
            (2, "Start here"),
            (3, "Check data"),
            (2, "Read"),
            (2, "a\nb")
        ]
    );
    tx.send(Event::Done(Ok(parts.concat()))).unwrap();
    f.chat_settle(cx);
    assert_eq!(view(cx), preview);
    let saved = f.doc(cx);
    assert_eq!(saved.blocks.len(), 6);
    assert!(
        matches!(&saved.blocks[2].content.body.0[0],libraline_core::Span::Text(s,m) if m.bold && s=="Start here")
    );
    assert_eq!(saved.blocks[3].content.kind, Kind::Task { done: false });
    assert_eq!(
        saved.blocks[5].content.style,
        libraline_core::Style::Code {
            language: "txt".into()
        }
    );
    assert_eq!(f.focus_point(cx).block, saved.blocks[5].id);
    f.keys(cx, "cmd-z");
    assert_eq!(f.doc(cx).blocks, before.blocks);
    f.keys(cx, "cmd-shift-z");
    assert_eq!(f.doc(cx).blocks, saved.blocks);
    f.input(cx, "!");
    assert_eq!(f.doc(cx).blocks[5].content.body.plain(), "a\nb!");
    f.autosave_wait(cx);
    let edited = f.doc(cx);
    f.update(cx, |h, _, _| drop(h.disk.store.take()));
    let disk = libraline_service::NoteService::open(dir.path())
        .unwrap()
        .snapshot()
        .unwrap();
    assert_eq!(disk.docs[&edited.id], edited);
}
