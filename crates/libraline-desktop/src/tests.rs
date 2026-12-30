use super::*;
use gpui::{AnyWindowHandle, TestAppContext};

struct Fixture {
    window: AnyWindowHandle,
    host: Entity<Desktop>,
}
impl Fixture {
    fn new(cx: &mut TestAppContext) -> Self {
        let (window, host) = cx.update(|cx| {
            gpui_kit::init(cx);
            ui::register(cx);
            gpui_kit::open_window(WindowOptions::default(), cx, |w, cx| {
                cx.new(|cx| Desktop::new(w, cx))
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
                    assert_eq!(text(row), b.content.body.plain());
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
    f.input(cx, "ABC");
    f.keys(cx, "enter tab");
    f.input(cx, "DEF");
    f.keys(cx, "cmd-a cmd-c right cmd-v");
    assert_eq!(f.state(cx).1, ["ABC", "DEF", "ABC", "DEF"]);
    f.keys(cx, "cmd-z");
    assert_eq!(f.state(cx).1, ["ABC", "DEF"]);
    f.keys(cx, "cmd-shift-z");
    assert_eq!(f.doc(cx).blocks[3].depth, 2);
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
