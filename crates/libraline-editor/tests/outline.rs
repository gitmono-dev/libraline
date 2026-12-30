use libraline_core::*;
use libraline_editor::*;
fn setup() -> (Workspace, ViewId, ViewId) {
    let mut w = Workspace::default();
    let d = w.create("接口调整").unwrap();
    let a = w.open(d).unwrap();
    let b = w.open(d).unwrap();
    w.edit(
        a,
        0,
        vec![Edit::Paste(
            Slot::default(),
            None,
            Forest::plain("甲\r\n    乙\n        丙\n丁").rows,
        )],
    )
    .unwrap();
    (w, a, b)
}
#[test]
fn cross_view_tree_and_paste() {
    let (mut w, a, b) = setup();
    let d = w.session(a).unwrap().doc();
    let [p, q, r, t] = [0, 1, 2, 3].map(|i| d.blocks[i].id);
    assert_eq!(visible(d, &[q].into(), None), [p, q, t]);
    assert_eq!(visible(d, &Default::default(), Some(q)), [q, r]);
    let mv = move_by(d, p, true).unwrap();
    w.edit(b, 1, vec![mv]).unwrap();
    assert_eq!(
        visible(w.session(a).unwrap().doc(), &Default::default(), None),
        [t, p, q, r]
    );
    w.history_step(a, 2, true).unwrap();
    let d = w.session(a).unwrap().doc();
    let f = Forest::copy(
        d,
        Selection {
            anchor: Point::new(r, 1),
            focus: Point::new(p, 0),
        },
    )
    .unwrap();
    assert_eq!(f.text(), "甲\n    乙\n        丙");
    let paste = f.paste(d, Selection::caret(Point::new(t, 1))).unwrap();
    w.edit(b, 3, paste).unwrap();
    let d = w.session(a).unwrap().doc();
    let new = d.blocks[4..].to_vec();
    assert!(new.iter().all(|row| ![p, q, r, t].contains(&row.id)));
    assert_eq!(new.iter().map(|b| b.depth).collect::<Vec<_>>(), [0, 1, 2]);
    w.history_step(a, 4, true).unwrap();
    assert_eq!(w.session(b).unwrap().doc().blocks.len(), 4);
    w.history_step(b, 5, false).unwrap();
    assert_eq!(w.session(a).unwrap().doc().blocks[4..], new);
}
#[test]
fn paste_remaps_only_internal_targets() {
    let (mut w, a, _) = setup();
    let d = w.session(a).unwrap().doc();
    let [p, q, r] = [0, 1, 2].map(|i| d.blocks[i].id);
    let mut f = Forest::copy(
        d,
        Selection {
            anchor: Point::new(p, 0),
            focus: Point::new(q, 1),
        },
    )
    .unwrap();
    let source = d.id;
    f.rows[0].2.body = Body(
        [q, r]
            .map(|block| Span::Reference {
                document: source,
                block,
                label: "目标".into(),
            })
            .to_vec(),
    );
    let dest = w.create("客户端").unwrap();
    let b = w.open(dest).unwrap();
    w.edit(b, 0, vec![Edit::Paste(Slot::default(), f.source, f.rows)])
        .unwrap();
    let out = &w.session(b).unwrap().doc().blocks;
    assert_eq!(
        out[0].content.body,
        Body(
            [(dest, out[1].id), (source, r)]
                .map(|(document, block)| Span::Reference {
                    document,
                    block,
                    label: "目标".into()
                })
                .to_vec()
        )
    );
}
#[test]
fn selection_on_repeating_and_combining_input() {
    let id = Id::encode([0; 12]);
    for (before, after, gap, range, insert) in [
        ("人人人", "人人人人", 1, 1..1, "人"),
        ("人人人", "人人", 1, 0..1, ""),
        ("👨‍👩‍👧‍👦e", "👨‍👩‍👧‍👦e\u{301}", 2, 1..2, "e\u{301}"),
        ("左右", "左\n右", 1, 1..1, "\n"),
    ] {
        let Edit::Replace(_, r, body) = change(
            id,
            before,
            after,
            Some(Selection::caret(Point::new(id, gap))),
        ) else {
            panic!()
        };
        assert_eq!(r, range);
        assert_eq!(body, text_body(insert));
    }
}
#[test]
fn forest_replacement_preserves_boundaries_and_rolls_back_invalid_ranges() {
    let (mut w, a, b) = setup();
    let d = w.session(a).unwrap().doc();
    let [p, q, r, t] = [0, 1, 2, 3].map(|i| d.blocks[i].id);
    let original = d.clone();
    for (start, end) in [(p, q), (q, t), (r, q)] {
        let before = w.session(a).unwrap().history();
        assert_eq!(
            w.edit(
                a,
                1,
                vec![Edit::Rename("bad".into()), Edit::DeleteForest(start, end)]
            ),
            Err(Error::Structure)
        );
        assert_eq!(w.session(b).unwrap().doc(), &original);
        assert_eq!(w.session(a).unwrap().history(), before);
    }
    let range = Selection {
        anchor: Point::new(t, 0),
        focus: Point::new(p, 1),
    };
    let ops = Forest::plain("新\n    子").paste(&original, range).unwrap();
    w.edit(a, 1, ops).unwrap();
    let d = w.session(b).unwrap().doc();
    assert_eq!(d.blocks[0].id, p);
    assert_eq!(d.blocks[3].id, t);
    assert_eq!(
        d.blocks
            .iter()
            .map(|b| b.content.body.plain())
            .collect::<Vec<_>>(),
        ["甲", "新", "子", "丁"]
    );
    w.history_step(b, 2, true).unwrap();
    assert_eq!(w.session(a).unwrap().doc().blocks, original.blocks);
}
