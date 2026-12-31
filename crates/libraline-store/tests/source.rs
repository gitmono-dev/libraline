use libraline_core::{Edit, Kind, Slot, Workspace, source::Preview};
use libraline_store::{Request, Store};
use std::{fs, os::unix::fs::symlink};

#[test]
fn staged_selection_is_one_save_and_history_is_atomic() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().canonicalize().unwrap();
    let file = root.join("sensitive-name.md");
    let db = root.join("db");
    fs::create_dir(&db).unwrap();
    let store = Store::create_v4(&db).unwrap();
    let mut w = Workspace::default();
    let id = w.create("ADR").unwrap();
    let left = w.open(id).unwrap();
    let right = w.open(id).unwrap();
    w.edit(left, 0, vec![Edit::Insert(Slot::default(), "task".into())])
        .unwrap();
    let save = |s: &libraline_core::Session| {
        store
            .submit(Request::from_session(store.identity(), s).unwrap())
            .unwrap()
            .recv_blocking()
            .unwrap()
            .unwrap()
    };
    save(w.session(left).unwrap());
    w.acknowledge(id, None, 1).unwrap();
    let mut target = w.session(left).unwrap().doc().blocks[0].id;
    for (i, text) in ["第一版", "第二版"].iter().enumerate() {
        fs::write(&file, format!("PRIVATE_CANARY\n{text}")).unwrap();
        let preview = Preview::read(&file).unwrap();
        let selected = preview.lines(2, 2).unwrap();
        let content = preview.confirm(selected).unwrap();
        let base = i as u64 + 1;
        let staged = w.stage_excerpt(left, base, target, content).unwrap();
        assert_eq!(w.session(right).unwrap().doc().revision, base);
        let receipt = save(staged.session());
        w.publish_excerpt(staged, receipt.revision).unwrap();
        let doc = w.session(right).unwrap().doc();
        target = doc.blocks[1].id;
        assert_eq!(doc.blocks[1].content.body.plain(), *text);
        assert!(matches!(doc.blocks[1].content.kind, Kind::ExcerptV1(_)));
        let json = serde_json::to_string(doc).unwrap();
        assert!(!json.contains("PRIVATE_CANARY") && !json.contains("sensitive-name"));
        assert_eq!(store.history(None).unwrap().seq, base + 1);
    }
    for (rev, undo) in [(3, true), (4, false)] {
        w.history_step(right, rev, undo).unwrap();
        let doc = w.session(left).unwrap().doc();
        assert_eq!(
            doc.blocks[1],
            store
                .history(Some(if undo { 2 } else { 3 }))
                .unwrap()
                .snapshot
                .docs[&id]
                .blocks[1]
        );
        save(w.session(left).unwrap());
        w.acknowledge(id, Some(rev), rev + 1).unwrap();
    }
    drop(store);
    let store = Store::open_current(&db).unwrap();
    assert_eq!(store.history(None).unwrap().seq, 5);
    assert_eq!(
        store.history(Some(2)).unwrap().snapshot.docs[&id].blocks[1]
            .content
            .body
            .plain(),
        "第一版"
    );
    let p = Preview::read(&file).unwrap();
    fs::write(&file, "changed").unwrap();
    assert!(p.confirm(0..1).is_err());
    symlink(&file, root.join("link")).unwrap();
    assert!(Preview::read(&root.join("link")).is_err());
    for bytes in [vec![0xff], vec![0], vec![65; 1048577]] {
        fs::write(&file, bytes).unwrap();
        assert!(Preview::read(&file).is_err());
    }
    assert_eq!(store.history(None).unwrap().seq, 5);
}
