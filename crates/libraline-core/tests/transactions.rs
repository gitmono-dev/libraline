use libraline_core::*;
use serde_json::{Value, json};
use std::{
    collections::{BTreeSet, VecDeque},
    sync::Arc,
};
fn root(index: usize) -> Slot {
    Slot {
        parent: None,
        index,
    }
}
fn child(id: Id, index: usize) -> Slot {
    Slot {
        parent: Some(id),
        index,
    }
}
fn setup() -> (Workspace, ViewId, ViewId, Id, Id) {
    let mut w = Workspace::default();
    let id = w.create("A").unwrap();
    let a = w.open(id).unwrap();
    w.edit(
        a,
        0,
        vec![
            Edit::Insert(root(0), "中文🧭格式".into()),
            Edit::Insert(root(1), "B".into()),
        ],
    )
    .unwrap();
    let b = w.open(id).unwrap();
    let d = w.session(a).unwrap().doc();
    let (x, y) = (d.blocks[0].id, d.blocks[1].id);
    (w, a, b, x, y)
}
fn doc(w: &Workspace, v: ViewId) -> &Document {
    w.session(v).unwrap().doc()
}
fn focus(w: &Workspace, v: ViewId) -> Point {
    w.session(v)
        .unwrap()
        .view(v)
        .unwrap()
        .selection
        .unwrap()
        .focus
}
fn select(w: &mut Workspace, v: ViewId, p: Point) {
    w.update_view(
        v,
        doc(w, v).revision,
        Some(Selection::caret(p)),
        Some(p.block),
        BTreeSet::new(),
    )
    .unwrap();
}
#[test]
fn same_session_split_merge_direction_and_lifecycle() {
    let (mut w, a, b, x, y) = setup();
    assert!(std::ptr::eq(w.session(a).unwrap(), w.session(b).unwrap()));
    let d = w.create("other").unwrap();
    let other = w.open(d).unwrap();
    let range = Selection {
        anchor: Point::new(x, 5),
        focus: Point::new(x, 1),
    };
    w.update_view(b, 1, Some(range), Some(y), [y].into())
        .unwrap();
    select(&mut w, a, Point::new(x, 2));
    w.edit(a, 1, vec![Edit::Split(Point::new(x, 2))]).unwrap();
    let right = focus(&w, a).block;
    assert_eq!(
        doc(&w, b).block(right).unwrap().content.body.plain(),
        "🧭格式"
    );
    let peer = w.session(b).unwrap().view(b).unwrap();
    assert_eq!(
        peer.selection.unwrap(),
        Selection {
            anchor: Point::new(right, 3),
            focus: Point::new(x, 1)
        }
    );
    assert_eq!(peer.scroll, Some(y));
    assert!(peer.folded.contains(&y));
    assert_eq!(w.session(a).unwrap().history(), (2, 0));
    w.history_step(b, 2, true).unwrap();
    assert_eq!(
        w.session(b).unwrap().view(b).unwrap().selection,
        Some(range)
    );
    assert_eq!(focus(&w, a), Point::new(x, 2));
    w.history_step(a, 3, false).unwrap();
    w.edit(b, 4, vec![Edit::Merge(right)]).unwrap();
    assert_eq!(doc(&w, a).blocks[0].content.body.plain(), "中文🧭格式");
    assert_eq!(focus(&w, b), Point::new(x, 2));
    assert_eq!(doc(&w, other).revision, 0);
    assert!(w.close(a, Close::Discard).unwrap());
    assert_eq!(w.session(b).unwrap().view_count(), 1);
    assert!(w.session(b).unwrap().dirty());
    assert_eq!(w.close(b, Close::IfClean), Err(Error::Dirty));
    assert!(!w.close(b, Close::Cancel).unwrap());
    assert_eq!(doc(&w, b).revision, 5);
    assert!(w.close(b, Close::Discard).unwrap());
    assert!(w.session(b).is_err());
    assert!(w.session(other).is_ok());
}
#[test]
fn composition_is_local_and_conflicts_are_atomic() {
    let (mut w, a, b, x, y) = setup();
    select(&mut w, a, Point::new(x, 1));
    w.begin_ime(a, 1).unwrap();
    assert_eq!(w.session(b).unwrap().view(b).unwrap().composition(), None);
    let before = doc(&w, b).clone();
    let issued = w.issued().clone();
    for op in [
        Edit::Replace(x, 0..1, "bad".into()),
        Edit::Delete(x),
        Edit::Split(Point::new(x, 2)),
    ] {
        assert_eq!(
            w.edit(b, 1, vec![Edit::Rename("changed".into()), op]),
            Err(Error::Composing)
        );
        assert_eq!(doc(&w, b), &before);
        assert_eq!(w.issued(), &issued);
    }
    assert_eq!(w.history_step(b, 1, true), Err(Error::Composing));
    assert_eq!(w.close(a, Close::Discard), Err(Error::Composing));
    w.edit(b, 1, vec![Edit::Replace(y, 0..1, "旁栏".into())])
        .unwrap();
    assert_eq!(w.commit_ime(a, 1, "旧".into()), Err(Error::Stale));
    assert_eq!(focus(&w, a), Point::new(x, 1));
    w.commit_ime(a, 2, "你好".into()).unwrap();
    assert_eq!(w.commit_ime(a, 3, "你好".into()), Err(Error::Composing));
    assert_eq!(
        doc(&w, b).block(x).unwrap().content.body.plain(),
        "中你好文🧭格式"
    );
    w.history_step(b, 3, true).unwrap();
    assert_eq!(
        doc(&w, b).block(x).unwrap().content.body.plain(),
        "中文🧭格式"
    );
    assert_eq!(doc(&w, b).block(y).unwrap().content.body.plain(), "旁栏");
    w.begin_ime(a, 4).unwrap();
    w.cancel_ime(a).unwrap();
    assert_eq!(w.session(a).unwrap().history(), (2, 1));
    w.edit(
        b,
        4,
        vec![
            Edit::SetKind(x, Kind::Task { done: false }),
            Edit::Toggle(x),
        ],
    )
    .unwrap();
    assert_eq!(w.history_step(a, 5, false), Err(Error::EmptyHistory));
    assert_eq!(
        doc(&w, b).block(x).unwrap().content.kind,
        Kind::Task { done: true }
    );
}
#[test]
fn indent_outdent_move_and_copy_subtrees() {
    let (mut w, a, b, x, y) = setup();
    let id = doc(&w, a).id;
    assert_eq!(w.edit(a, 1, vec![Edit::Indent(x)]), Err(Error::Structure));
    w.edit(
        a,
        1,
        vec![
            Edit::Indent(y),
            Edit::Insert(child(y, 0), "grandchild".into()),
        ],
    )
    .unwrap();
    let z = focus(&w, a).block;
    assert_eq!(doc(&w, a).parent(z).unwrap(), Some(y));
    let original = doc(&w, b).clone();
    assert!(w.edit(a, 2, vec![Edit::Move(x, child(z, 0))]).is_err());
    assert_eq!(&original, doc(&w, b));
    w.edit(a, 2, vec![Edit::Outdent(y), Edit::Move(y, root(0))])
        .unwrap();
    assert_eq!(doc(&w, b).subtree(y).unwrap(), 0..2);
    let link = |block| Span::Reference {
        document: id,
        block,
        label: "same".into(),
    };
    let content = Body(vec![
        link(z),
        link(x),
        Span::Page {
            document: id,
            label: "A".into(),
        },
    ]);
    w.edit(
        b,
        3,
        vec![Edit::Replace(y, 0..1, content), Edit::Copy(y, root(2))],
    )
    .unwrap();
    let d = doc(&w, a);
    let (copy, kid) = (d.blocks[3].id, d.blocks[4].id);
    assert_eq!(d.parent(kid).unwrap(), Some(copy));
    assert_ne!(kid, z);
    assert_ne!(copy, y);
    assert_eq!(
        &d.block(copy).unwrap().content.body.0[..2],
        &[link(kid), link(x)]
    );
    assert_eq!(d.block(y).unwrap().content.body.0[0], link(z));
    select(&mut w, b, Point::new(z, 1));
    w.edit(a, 4, vec![Edit::Delete(y)]).unwrap();
    assert_eq!(focus(&w, b), Point::new(x, 0));
    assert!(w.issued().contains(&z));
    w.history_step(b, 5, true).unwrap();
    assert_eq!(doc(&w, a).parent(z).unwrap(), Some(y));
    assert_eq!(w.edit(a, 6, vec![Edit::Merge(z)]), Err(Error::Structure));
}
#[test]
fn boundary_enter_keeps_children_and_join_preserves_both_sets() {
    let (mut w, a, _, x, y) = setup();
    w.edit(
        a,
        1,
        vec![
            Edit::Insert(child(x, 0), "X".into()),
            Edit::Insert(child(y, 0), "Y".into()),
        ],
    )
    .unwrap();
    let children = [doc(&w, a).blocks[1].id, doc(&w, a).blocks[3].id];
    for (gap, index) in [(0, 0), (5, 2)] {
        let rev = doc(&w, a).revision;
        w.edit(a, rev, vec![Edit::Split(Point::new(x, gap))])
            .unwrap();
        assert_eq!(doc(&w, a).blocks[index].id, focus(&w, a).block);
        assert_eq!(
            doc(&w, a).block(x).unwrap().content.body.plain(),
            "中文🧭格式"
        );
        assert_eq!(doc(&w, a).parent(children[0]).unwrap(), Some(x));
        w.history_step(a, rev + 1, true).unwrap();
    }
    w.edit(a, 6, vec![Edit::Merge(y)]).unwrap();
    assert_eq!(
        doc(&w, a).blocks.iter().map(|b| b.id).collect::<Vec<_>>(),
        [x, children[0], children[1]]
    );
    assert_eq!(
        doc(&w, a).block(x).unwrap().content.body.plain(),
        "中文🧭格式B"
    );
    w.history_step(a, 7, true).unwrap();
    w.edit(a, 8, vec![Edit::SetKind(y, Kind::Decision)])
        .unwrap();
    assert_eq!(w.edit(a, 9, vec![Edit::Merge(y)]), Err(Error::Structure));
}
struct Sequence(VecDeque<u8>);
impl Entropy for Sequence {
    fn bytes(&mut self) -> Result<[u8; 12]> {
        self.0.pop_front().map(|i| [i; 12]).ok_or(Error::Entropy)
    }
}
#[test]
fn ids_vectors_tombstones_collision_exhaustion_and_entropy_failure() {
    let fixture: Value = serde_json::from_str(include_str!(
        "../../../tests/fixtures/work-note/block-id.json"
    ))
    .unwrap();
    assert_eq!(
        json!(Id::encode(
            serde_json::from_value(fixture["inputBytes"].clone()).unwrap()
        )),
        fixture["expected"]
    );
    for key in ["accept", "reject"] {
        for item in fixture[key].as_array().unwrap() {
            assert_eq!(
                serde_json::from_value::<Id>(item.clone()).is_ok(),
                key == "accept"
            );
        }
    }
    let mut q = VecDeque::from([0, 0, 1, 1, 2, 1, 2, 3]);
    q.extend([1; 32]);
    q.push_back(4);
    let mut w = Workspace::new(Sequence(q));
    let id = w.create("A").unwrap();
    let a = w.open(id).unwrap();
    let add = || Edit::Insert(root(0), Content::default());
    w.edit(a, 0, vec![add(), add()]).unwrap();
    w.edit(a, 1, vec![Edit::Delete(Id::encode([1; 12]))])
        .unwrap();
    w.edit(a, 2, vec![add()]).unwrap();
    assert_eq!(
        w.session(a).unwrap().doc().blocks[0].id,
        Id::encode([3; 12])
    );
    let before = w.session(a).unwrap().doc().clone();
    assert_eq!(w.edit(a, 3, vec![add()]), Err(Error::Exhausted));
    assert_eq!(w.edit(a, 3, vec![add(), add()]), Err(Error::Entropy));
    assert_eq!(w.session(a).unwrap().doc(), &before);
    assert_eq!(w.issued().len(), 4);
    assert_eq!(w.session(a).unwrap().history(), (3, 0));
}
#[test]
fn duplicate_or_orphan_import_refused() {
    let (w, a, _, x, _) = setup();
    let mut d = doc(&w, a).clone();
    assert!(matches!(
        Workspace::restore(System, vec![d.clone()], [x].into()),
        Err(Error::Duplicate)
    ));
    d.blocks.push(d.blocks[0].clone());
    assert_eq!(d.validate(), Err(Error::Duplicate));
    d.blocks.pop();
    Arc::make_mut(&mut d.blocks[0]).depth = 1;
    assert_eq!(d.validate(), Err(Error::Structure));
}

#[test]
fn erased_peer_caret_and_live_insertions() {
    let (mut w, a, b, x, y) = setup();
    select(&mut w, b, Point::new(x, 3));
    w.edit(a, 1, vec![Edit::Replace(x, 1..1, "新".into())])
        .unwrap();
    assert_eq!(focus(&w, b), Point::new(x, 4));
    w.edit(a, 2, vec![Edit::Delete(x)]).unwrap();
    assert_eq!(focus(&w, b), Point::new(y, 0));
    w.history_step(b, 3, true).unwrap();
    assert_eq!(focus(&w, b), Point::new(x, 4));
    select(&mut w, b, Point::new(y, 1));
    w.history_step(a, 4, false).unwrap();
    assert_eq!(focus(&w, b), Point::new(y, 1));
    w.edit(a, 5, vec![Edit::Delete(y)]).unwrap();
    assert_eq!(w.session(b).unwrap().view(b).unwrap().selection, None);
    w.history_step(b, 6, true).unwrap();
    assert_eq!(focus(&w, b), Point::new(y, 1));
}

#[test]
fn malformed_tail_rolls_back_everything() {
    let (mut w, a, b, x, _) = setup();
    let before = doc(&w, b).clone();
    let issued = w.issued().clone();
    let peer = w.session(b).unwrap().view(b).unwrap().clone();
    assert_eq!(
        w.edit(
            a,
            1,
            vec![
                Edit::Split(Point::new(x, 1)),
                Edit::Replace(x, 0..99, "bad".into())
            ]
        ),
        Err(Error::Range)
    );
    assert_eq!(doc(&w, b), &before);
    assert_eq!(w.issued(), &issued);
    assert_eq!(w.session(b).unwrap().view(b).unwrap(), &peer);
    assert_eq!(w.session(b).unwrap().history(), (1, 0));
}

#[test]
fn undo_from_peer_does_not_steal_authors_new_caret() {
    let (mut w, a, b, x, y) = setup();
    w.edit(a, 1, vec![Edit::Replace(x, 0..0, "new".into())])
        .unwrap();
    select(&mut w, a, Point::new(y, 1));
    w.history_step(b, 2, true).unwrap();
    assert_eq!(focus(&w, a), Point::new(y, 1));
    w.history_step(b, 3, false).unwrap();
    assert_eq!(focus(&w, a), Point::new(y, 1));
}
#[test]
fn anchors_survive_resegmentation_and_inverse_maps() {
    let (mut w, a, b, x, y) = setup();
    w.edit(a, 1, vec![Edit::Replace(x, 0..5, "👩💻xy".into())])
        .unwrap();
    select(&mut w, b, Point::new(x, 3));
    w.edit(a, 2, vec![Edit::Replace(x, 1..1, "\u{200d}".into())])
        .unwrap();
    assert_eq!(focus(&w, b), Point::new(x, 2));
    select(&mut w, b, Point::new(x, 3));
    w.history_step(a, 3, true).unwrap();
    assert_eq!(focus(&w, b), Point::new(x, 4));
    w.history_step(a, 4, false).unwrap();
    assert_eq!(focus(&w, b), Point::new(x, 3));
    w.edit(
        a,
        5,
        vec![
            Edit::Replace(x, 0..3, "👩\u{200d}".into()),
            Edit::Replace(y, 0..1, "💻xy".into()),
        ],
    )
    .unwrap();
    select(&mut w, b, Point::new(y, 2));
    w.edit(a, 6, vec![Edit::Merge(y)]).unwrap();
    assert_eq!(focus(&w, b), Point::new(x, 2));
    select(&mut w, b, Point::new(x, 3));
    w.history_step(a, 7, true).unwrap();
    assert_eq!(focus(&w, b), Point::new(y, 3));
    w.history_step(a, 8, false).unwrap();
    assert_eq!(focus(&w, b), Point::new(x, 3));
}

#[test]
fn middle_split_keeps_children_and_fallback_skips_hidden_rows() {
    let (mut w, a, b, x, y) = setup();
    w.edit(a, 1, vec![Edit::Insert(child(x, 0), "hidden".into())])
        .unwrap();
    let original_child = focus(&w, a).block;
    w.edit(a, 2, vec![Edit::Split(Point::new(x, 2))]).unwrap();
    assert_eq!(doc(&w, a).parent(original_child).unwrap(), Some(x));
    assert_eq!(doc(&w, a).blocks[2].id, focus(&w, a).block);
    w.history_step(a, 3, true).unwrap();
    w.update_view(
        b,
        4,
        Some(Selection::caret(Point::new(y, 0))),
        Some(y),
        [x].into(),
    )
    .unwrap();
    w.edit(a, 4, vec![Edit::Delete(y)]).unwrap();
    assert_eq!(focus(&w, b), Point::new(x, 5));
    assert_eq!(w.session(b).unwrap().view(b).unwrap().scroll, Some(x));
    assert!(w.session(b).unwrap().view(b).unwrap().folded.contains(&x));
}
#[test]
fn redo_fallback_uses_in_batch_order_and_scroll_tracks_merge() {
    let (mut w, a, b, x, y) = setup();
    w.edit(a, 1, vec![Edit::Insert(root(2), "C".into())])
        .unwrap();
    select(&mut w, b, Point::new(y, 0));
    w.edit(a, 2, vec![Edit::Move(y, root(0)), Edit::Delete(y)])
        .unwrap();
    assert_eq!(focus(&w, b), Point::new(x, 0));
    w.history_step(a, 3, true).unwrap();
    select(&mut w, b, Point::new(y, 1));
    w.history_step(a, 4, false).unwrap();
    assert_eq!(focus(&w, b), Point::new(x, 0));
    w.history_step(a, 5, true).unwrap();
    select(&mut w, b, Point::new(y, 1));
    w.edit(a, 6, vec![Edit::Merge(y)]).unwrap();
    assert_eq!(focus(&w, b), Point::new(x, 6));
    assert_eq!(w.session(b).unwrap().view(b).unwrap().scroll, Some(x));
    w.history_step(a, 7, true).unwrap();
    assert_eq!(w.session(b).unwrap().view(b).unwrap().scroll, Some(y));
    w.history_step(a, 8, false).unwrap();
    assert_eq!(w.session(b).unwrap().view(b).unwrap().scroll, Some(x));
}

#[test]
fn composition_protects_caret_while_scroll_tracks_unrelated_merge() {
    let (mut w, a, b, x, y) = setup();
    w.edit(a, 1, vec![Edit::Insert(root(2), "Z".into())])
        .unwrap();
    let z = focus(&w, a).block;
    w.update_view(
        b,
        2,
        Some(Selection::caret(Point::new(z, 0))),
        Some(y),
        Default::default(),
    )
    .unwrap();
    w.edit(a, 2, vec![Edit::Merge(y)]).unwrap();
    w.history_step(a, 3, true).unwrap();
    w.begin_ime(b, 4).unwrap();
    for (rev, undo, scroll) in [(4, false, x), (5, true, y)] {
        w.history_step(a, rev, undo).unwrap();
        let state = w.session(b).unwrap().view(b).unwrap();
        assert_eq!(state.scroll, Some(scroll));
        assert_eq!(state.composition(), Some(z));
        assert_eq!(focus(&w, b), Point::new(z, 0));
    }
}
#[test]
fn revived_folds_are_per_view_and_survive_navigation() {
    let (mut w, a, b, x, y) = setup();
    w.edit(
        a,
        1,
        vec![Edit::Indent(y), Edit::Insert(root(1), "Z".into())],
    )
    .unwrap();
    let z = focus(&w, a).block;
    w.update_view(
        b,
        2,
        Some(Selection::caret(Point::new(x, 0))),
        Some(x),
        [x].into(),
    )
    .unwrap();
    w.edit(a, 2, vec![Edit::Delete(x)]).unwrap();
    w.update_view(
        b,
        3,
        Some(Selection::caret(Point::new(z, 1))),
        Some(z),
        [z].into(),
    )
    .unwrap();
    w.history_step(a, 3, true).unwrap();
    assert_eq!(w.session(b).unwrap().view(b).unwrap().folded, [x, z].into());
    assert_eq!(focus(&w, b), Point::new(z, 1));
    assert!(w.session(a).unwrap().view(a).unwrap().folded.is_empty());
    select(&mut w, b, Point::new(z, 0));
    w.history_step(a, 4, false).unwrap();
    w.history_step(a, 5, true).unwrap();
    assert!(w.session(b).unwrap().view(b).unwrap().folded.is_empty());
}

#[test]
fn unrelated_fold_does_not_invalidate_selection_or_scroll_history() {
    let (mut w, a, b, x, y) = setup();
    w.edit(a, 1, vec![Edit::Insert(root(2), "Z".into())])
        .unwrap();
    let z = focus(&w, a).block;
    w.edit(a, 2, vec![Edit::Insert(child(z, 0), "leaf".into())])
        .unwrap();
    select(&mut w, b, Point::new(x, 3));
    w.edit(a, 3, vec![Edit::Delete(x)]).unwrap();
    assert_eq!(focus(&w, b), Point::new(y, 0));
    w.update_view(
        b,
        4,
        Some(Selection::caret(Point::new(y, 0))),
        Some(y),
        [z].into(),
    )
    .unwrap();
    for (rev, undo, point) in [
        (4, true, Point::new(x, 3)),
        (5, false, Point::new(y, 0)),
        (6, true, Point::new(x, 3)),
    ] {
        w.history_step(a, rev, undo).unwrap();
        assert_eq!(focus(&w, b), point);
        let state = w.session(b).unwrap().view(b).unwrap();
        assert_eq!(state.scroll, Some(point.block));
        assert_eq!(state.folded, [z].into());
    }
}
#[test]
fn moved_into_collapsed_branch_never_reveals_or_hides_caret() {
    let (mut w, a, b, x, y) = setup();
    w.update_view(
        b,
        1,
        Some(Selection::caret(Point::new(y, 1))),
        Some(y),
        [x].into(),
    )
    .unwrap();
    w.begin_ime(b, 1).unwrap();
    assert_eq!(w.edit(a, 1, vec![Edit::Indent(y)]), Err(Error::Composing));
    w.cancel_ime(b).unwrap();
    w.edit(a, 1, vec![Edit::Indent(y)]).unwrap();
    assert_eq!(focus(&w, b), Point::new(x, 5));
    assert_eq!(w.session(b).unwrap().view(b).unwrap().scroll, Some(x));
    w.history_step(a, 2, true).unwrap();
    assert_eq!(focus(&w, b), Point::new(y, 1));
}

#[test]
fn replay_deletion_recomputes_fallback_for_current_visibility() {
    for folded_before in [true, false] {
        let (mut w, a, b, x, y) = setup();
        w.edit(a, 1, vec![Edit::Insert(child(x, 0), "leaf".into())])
            .unwrap();
        let leaf = focus(&w, a).block;
        let folds = |fold| if fold { [x].into() } else { BTreeSet::new() };
        let pos = Some(Selection::caret(Point::new(y, 0)));
        w.update_view(b, 2, pos, Some(y), folds(folded_before))
            .unwrap();
        w.edit(a, 2, vec![Edit::Delete(y)]).unwrap();
        w.history_step(a, 3, true).unwrap();
        w.update_view(b, 4, pos, Some(y), folds(!folded_before))
            .unwrap();
        w.history_step(a, 4, false).unwrap();
        let expected = if folded_before {
            Point::new(leaf, 4)
        } else {
            Point::new(x, 5)
        };
        assert_eq!(focus(&w, b), expected);
        assert_eq!(
            w.session(b).unwrap().view(b).unwrap().scroll,
            Some(expected.block)
        );
        w.history_step(a, 5, true).unwrap();
        assert_eq!(focus(&w, b), Point::new(y, 0));
    }
}
#[test]
fn explicit_caret_after_deletion_survives_replay_from_either_pane() {
    let mut w = Workspace::default();
    let id = w.create("A").unwrap();
    let a = w.open(id).unwrap();
    w.edit(a, 0, vec![Edit::Insert(root(0), "old".into())])
        .unwrap();
    let b = w.open(id).unwrap();
    let old = focus(&w, a);
    w.edit(
        a,
        1,
        vec![Edit::Delete(old.block), Edit::Insert(root(0), "new".into())],
    )
    .unwrap();
    let new = focus(&w, a);
    assert_ne!(old, new);
    for (rev, pane) in [(2, a), (4, b)] {
        w.history_step(b, rev, true).unwrap();
        assert_eq!(focus(&w, a), old);
        w.history_step(pane, rev + 1, false).unwrap();
        assert_eq!(focus(&w, a), new);
        assert_eq!(focus(&w, b), new);
    }
}

#[test]
fn cross_block_deletion_never_reselects_unrelated_rows_on_replay() {
    let (mut w, a, b, x, y) = setup();
    w.edit(
        a,
        1,
        vec![
            Edit::Replace(y, 0..1, "yy".into()),
            Edit::Insert(root(2), "Z".into()),
        ],
    )
    .unwrap();
    let z = focus(&w, a).block;
    for reverse in [false, true] {
        let (start, end) = (Point::new(x, 1), Point::new(y, 2));
        let (anchor, focus) = if reverse { (end, start) } else { (start, end) };
        let full = Some(Selection { anchor, focus });
        let rev = doc(&w, a).revision;
        for v in [a, b] {
            w.update_view(v, rev, full, Some(y), Default::default())
                .unwrap();
        }
        w.edit(a, rev, vec![Edit::Delete(y)]).unwrap();
        let expected = Some(Selection::caret(if reverse {
            start
        } else {
            Point::new(z, 0)
        }));
        for step in 0..4 {
            for v in [a, b] {
                let actual = w.session(v).unwrap().view(v).unwrap().selection;
                assert_eq!(actual, if step % 2 == 0 { expected } else { full });
            }
            w.history_step(b, rev + 1 + step, step % 2 == 0).unwrap();
        }
        w.history_step(b, rev + 5, true).unwrap();
    }
}

#[test]
fn replay_grid_matches_forward_for_every_endpoint_pair() {
    for peer in [false, true] {
        for anchor in 0..6 {
            for focus in 0..6 {
                for variant in 0..8 {
                    let (mut w, a, b, x, y) = setup();
                    w.edit(a, 1, vec![Edit::Insert(root(2), "Z".into())])
                        .unwrap();
                    let z = doc(&w, a).blocks[2].id;
                    let pos = |n: usize| Point::new([x, y, z][n / 2], n % 2);
                    let sel = Some(Selection {
                        anchor: pos(anchor),
                        focus: pos(focus),
                    });
                    for v in [a, b] {
                        w.update_view(v, 2, sel, Some(pos(focus).block), Default::default())
                            .unwrap()
                    }
                    let ops = match variant {
                        0 => vec![Edit::Delete(y)],
                        1 => vec![Edit::Move(y, root(0)), Edit::Delete(y)],
                        2 => vec![Edit::Delete(x), Edit::Insert(root(0), "new".into())],
                        3 => vec![Edit::Split(Point::new(x, 2)), Edit::Delete(y)],
                        4 => vec![Edit::Merge(y)],
                        5 => vec![Edit::Indent(y), Edit::Delete(x)],
                        6 => vec![Edit::Replace(x, 0..5, Body::default()), Edit::Merge(y)],
                        _ => vec![
                            Edit::Delete(x),
                            Edit::Delete(y),
                            Edit::Delete(z),
                            Edit::Insert(root(0), "new".into()),
                        ],
                    };
                    let snapshot = |w: &Workspace| {
                        [a, b].map(|v| {
                            let state = w.session(v).unwrap().view(v).unwrap();
                            (state.selection, state.scroll)
                        })
                    };
                    let before = snapshot(&w);
                    w.edit(a, 2, ops).unwrap();
                    let after = snapshot(&w);
                    let v = if peer { b } else { a };
                    w.history_step(v, 3, true).unwrap();
                    assert_eq!(snapshot(&w), before, "undo {variant}/{anchor}/{focus}");
                    w.history_step(v, 4, false).unwrap();
                    assert_eq!(snapshot(&w), after, "redo {variant}/{anchor}/{focus}");
                }
            }
        }
    }
}
