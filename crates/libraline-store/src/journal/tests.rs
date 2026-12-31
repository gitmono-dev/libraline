use super::*;
use libraline_core::{Content, Edit, ViewId};
use tempfile::tempdir;

fn new_doc(identity: Identity, title: &str) -> Result<(Workspace, ViewId, Request)> {
    let mut w = Workspace::default();
    let d = w.create(title)?;
    let v = w.open(d)?;
    w.edit(
        v,
        0,
        vec![Edit::Insert(Default::default(), Content::from("同名"))],
    )?;
    let q = Request::from_session(identity, w.session(v)?)?;
    Ok((w, v, q))
}

#[test]
fn concurrent_documents_tombstones_and_complete_rebuild() -> Result<()> {
    let dir = tempdir()?;
    let s = Store::create_v2(dir.path())?;
    let identity = s.identity();
    let (mut w, v, a) = new_doc(identity, "A")?;
    let (_, _, b) = new_doc(identity, "B")?;
    let ka = a.doc.id;
    let kb = b.doc.id;
    let block = a.doc.blocks[0].id;
    let one = s.submit(a.clone())?;
    let two = s.submit(b.clone())?;
    let r = one.recv_blocking()??;
    assert_eq!(r.tx_seq, Some(1));
    assert_eq!(two.recv_blocking()??.tx_seq, Some(2));
    assert_eq!(s.submit(a.clone())?.recv_blocking()??, r);
    let mut bad = b.clone();
    bad.id = a.id;
    assert!(s.submit(bad)?.recv_blocking()?.is_err());
    let hist = s.history(Some(1))?;
    assert_eq!(hist.snapshot.docs.len(), 1);
    assert_eq!(hist.versions[&ka].block(block), Some(1));
    w.acknowledge(ka, None, 1)?;
    let mut link = Content::default();
    link.body.0.push(Span::Page {
        document: kb,
        label: "B".into(),
    });
    w.edit(
        v,
        1,
        vec![Edit::Delete(block), Edit::Insert(Default::default(), link)],
    )?;
    let change = Request::from_session(identity, w.session(v)?)?;
    s.submit(change.clone())?.recv_blocking()??;
    let full = s.history(None)?;
    assert_eq!(full.seq, 3);
    assert_eq!(full.note_revisions[&kb], 2);
    assert_eq!(full.versions[&ka].block(block), Some(2));
    assert_eq!(edges(&full.snapshot.docs[&ka]).len(), 1);
    assert!(s.history(Some(4)).is_err());
    assert_eq!(s.history(Some(0))?.snapshot, Snapshot::default());
    assert_eq!(s.snapshot()?, full.snapshot);
    let tx = s.database()?.begin_write()?;
    for t in [DOCS, BLOCKS, CHILDREN, EDGES, IDS, HEADS, RECEIPTS] {
        assert!(tx.delete_table(t)?);
    }
    tx.commit()?;
    drop(s);
    assert!(Store::open(dir.path()).is_err());
    let s = Store::open_v2(dir.path())?;
    assert_eq!(s.snapshot()?, full.snapshot);
    assert_eq!(s.history(None)?.versions, full.versions);
    assert_eq!(s.history(Some(1))?.snapshot, hist.snapshot);
    assert_eq!(s.confirm(&a)?, Some(r));
    assert_eq!(s.submit(change)?.recv_blocking()??.tx_seq, Some(3));
    assert_eq!(s.history(None)?.seq, 3);
    Ok(())
}

#[test]
fn missing_proof_or_corrupt_history_fails_closed() -> Result<()> {
    let dir = tempdir()?;
    let s = Store::create_v2(dir.path())?;
    let (_, _, q) = new_doc(s.identity(), "N")?;
    let untracked = Request::new(s.identity(), None, q.doc.clone())?;
    assert!(s.submit(untracked)?.recv_blocking()?.is_err());
    assert_eq!(s.history(None)?.seq, 0);
    assert!(s.snapshot()?.docs.is_empty());
    s.submit(q)?.recv_blocking()??;
    let tx = s.database()?.begin_write()?;
    tx.open_table(LOG)?.remove("00000000000000000001")?;
    tx.commit()?;
    drop(s);
    let bytes = fs::read(dir.path().join(FILE))?;
    assert!(Store::open_v2(dir.path()).is_err());
    assert_eq!(bytes, fs::read(dir.path().join(FILE))?);
    Ok(())
}

#[test]
fn crash_child() -> Result<()> {
    let Some(dir) = std::env::var_os("LL13_CRASH_DIR") else {
        return Ok(());
    };
    let s = Store::open_v2(Path::new(&dir))?;
    // Recreate the request from the persisted draft so parent and child
    // have the same IDs, base and deterministic operation key.
    let mut w = s.snapshot()?.hydrate()?;
    let doc = w.documents().next().unwrap().id;
    let v = w.open(doc)?;
    w.edit(v, 1, vec![Edit::Rename("changed".into())])?;
    let mut q = Request::from_session(s.identity(), w.session(v)?)?;
    q.id = Id::encode([60; 12]);
    save(s.database()?, &q, &mut WriterState::default(), || {
        if std::env::var("LL13_CRASH_AT").unwrap() == "pre" {
            std::process::exit(41);
        }
        Ok(())
    })?;
    std::process::exit(42)
}

#[test]
fn crash_before_and_after_commit() -> Result<()> {
    for (at, code) in [("pre", 41), ("post", 42)] {
        let dir = tempdir()?;
        let s = Store::create_v2(dir.path())?;
        let (_, _, initial) = new_doc(s.identity(), "D")?;
        let id = initial.doc.id;
        s.submit(initial)?.recv_blocking()??;
        let mut w = s.snapshot()?.hydrate()?;
        let v = w.open(id)?;
        w.edit(v, 1, vec![Edit::Rename("changed".into())])?;
        let mut request = Request::from_session(s.identity(), w.session(v)?)?;
        request.id = Id::encode([60; 12]);
        drop(s);
        let exit = std::process::Command::new(std::env::current_exe()?)
            .args(["--exact", "journal::tests::crash_child"])
            .env("LL13_CRASH_DIR", dir.path())
            .env("LL13_CRASH_AT", at)
            .status()?;
        assert_eq!(exit.code(), Some(code));
        let s = Store::open_v2(dir.path())?;
        let committed = at == "post";
        assert_eq!(s.confirm(&request)?.is_some(), committed);
        assert_eq!(s.history(None)?.seq, if committed { 2 } else { 1 });
        let r = s.submit(request.clone())?.recv_blocking()??;
        assert_eq!(r.tx_seq, Some(2));
        assert_eq!(s.confirm(&request)?, Some(r));
        assert_eq!(s.history(None)?.seq, 2);
        assert_eq!(s.snapshot()?.docs[&id], request.doc);
    }
    Ok(())
}

#[test]
fn full_queue_and_disk_preserve_history() -> Result<()> {
    let dir = tempdir()?;
    drop(Store::create_v2(dir.path())?);
    let file = File::options()
        .read(true)
        .write(true)
        .open(dir.path().join(FILE))?;
    let fault = Arc::new(std::sync::atomic::AtomicI32::new(0));
    let db = Database::builder().create_with_backend(Fault(file, fault.clone()))?;
    let mut s = Store::start(db, exclusive(dir.path())?)?;
    let (_, _, q) = new_doc(s.identity(), "D")?;
    let hold = s.database()?.begin_write()?;
    let first = s.submit(q.clone())?;
    let start = Instant::now();
    while !first.started() {
        assert!(start.elapsed() < Duration::from_secs(3));
        thread::yield_now();
    }
    let queued = (0..64)
        .map(|_| s.submit(q.clone()))
        .collect::<Result<Vec<_>>>()?;
    assert!(s.submit(q.clone()).is_err());
    fault.store(28, Ordering::SeqCst);
    drop(hold);
    assert!(first.recv_blocking()?.is_err());
    for t in queued {
        assert!(t.recv_blocking()?.is_err());
    }
    fault.store(0, Ordering::SeqCst);
    assert_eq!(s.recover()?, None);
    assert_eq!(s.history(None)?.seq, 0);
    assert_eq!(s.submit(q)?.recv_blocking()??.tx_seq, Some(1));
    Ok(())
}

#[test]
fn image_bytes_are_visible_from_first_reference_and_survive_removal() -> Result<()> {
    let dir = tempdir()?;
    let s = Store::create_v2(dir.path())?;
    let (mut w, v, first) = new_doc(s.identity(), "Image")?;
    let id = first.doc.id;
    let row = first.doc.blocks[0].id;
    s.submit(first)?.recv_blocking()??;
    w.acknowledge(id, None, 1)?;
    let mut data = std::io::Cursor::new(vec![]);
    image::DynamicImage::new_rgb8(4, 4).write_to(&mut data, image::ImageFormat::Png)?;
    let bytes = data.into_inner();
    let key = digest(&bytes);
    let body = libraline_core::Body(vec![Span::Image {
        asset: key.clone(),
        alt: "pic".into(),
    }]);
    w.edit(v, 1, vec![Edit::Replace(row, 0..2, body)])?;
    let mut q = Request::from_session(s.identity(), w.session(v)?)?;
    q.images.insert(key.clone(), bytes.clone());
    s.submit(q)?.recv_blocking()??;
    w.acknowledge(id, Some(1), 2)?;
    w.history_step(v, 2, true)?;
    s.submit(Request::from_session(s.identity(), w.session(v)?)?)?
        .recv_blocking()??;
    drop(s);
    let s = Store::open_v2(dir.path())?;
    assert!(s.history(Some(1))?.snapshot.images.is_empty());
    let second = s.history(Some(2))?;
    assert_eq!(second.snapshot.images[&key], bytes);
    assert_eq!(assets(&second.snapshot.docs[&id]).next(), Some(&key));
    let current = s.history(None)?;
    assert_eq!(current.snapshot.images[&key], bytes);
    assert_eq!(assets(&current.snapshot.docs[&id]).next(), None);
    Ok(())
}

#[test]
fn legacy_suppression_replays_under_new_extractor_and_after_restore() -> Result<()> {
    let dir = tempdir()?;
    let store = Store::create_v2(dir.path())?;
    let mut w = Workspace::default();
    let doc = w.create("规则重放")?;
    let v = w.open(doc)?;
    w.edit(
        v,
        0,
        ["旧摘要…补充", "旧摘要", "银行卡 PIN：1234"]
            .map(|s| {
                Edit::Insert(
                    Default::default(),
                    Content {
                        kind: libraline_core::Kind::Decision,
                        ..Content::from(s)
                    },
                )
            })
            .to_vec(),
    )?;
    let source = w.session(v)?.doc().blocks[2].id;
    store
        .submit(Request::from_session(store.identity(), w.session(v)?)?)?
        .recv_blocking()??;
    let h = store.history(None)?;
    let candidates = h.access.candidates(doc, &h.versions[&doc]);
    assert_eq!(candidates.len(), 1);
    assert_eq!(candidates[0].text, "旧摘要");
    let old = h.access.candidates.legacy_key(source).unwrap();
    assert_eq!(old.rule, 1);
    assert_ne!(old.key, candidates[0].identity.key);
    let mut forged = old;
    forged.key = [0; 32];
    assert!(store.record(doc, Event::Suppress(forged)).is_err());
    store.record(doc, Event::Suppress(old))?;
    let earlier = store.history(Some(1))?;
    assert!(
        earlier
            .access
            .candidates(doc, &earlier.versions[&doc])
            .is_empty()
    );
    let out = tempdir()?;
    let copy = tempdir()?;
    Store::restore_v2(&store.backup(out.path())?, copy.path())?;
    drop(store);
    for path in [dir.path(), copy.path()] {
        let restored = Store::open_v2(path)?;
        restored.rebuild_recall()?;
        let latest = restored.history(None)?;
        assert_eq!(latest.snapshot, h.snapshot);
        assert!(
            latest
                .access
                .candidates(doc, &latest.versions[&doc])
                .is_empty()
        );
    }
    Ok(())
}

#[test]
fn task_date_survives_restore_and_clears_on_kind_change() -> Result<()> {
    use libraline_core::{Kind, access::Schedule};
    let dir = tempdir()?;
    let store = Store::create_v2(dir.path())?;
    let (mut w, v, q) = new_doc(store.identity(), "本地日期")?;
    let doc = q.doc.id;
    let task = q.doc.blocks[0].id;
    w.edit(v, 1, vec![Edit::SetKind(task, Kind::Task { done: false })])?;
    store
        .submit(Request::from_session(store.identity(), w.session(v)?)?)?
        .recv_blocking()??;
    w.acknowledge(doc, None, 2)?;
    let day = "2028-02-29".parse()?;
    store.record(
        doc,
        Event::Schedule(Schedule {
            task,
            revision: store.history(None)?.versions[&doc].block(task).unwrap(),
            previous: None,
            day: Some(day),
        }),
    )?;
    let out = tempdir()?;
    let copy = tempdir()?;
    Store::restore_v2(&store.backup(out.path())?, copy.path())?;
    let restored = Store::open_v2(copy.path())?;
    assert_eq!(restored.history(None)?.access.dates[&(doc, task)], day);
    w.edit(v, 2, vec![Edit::SetKind(task, Kind::Paragraph)])?;
    store
        .submit(Request::from_session(store.identity(), w.session(v)?)?)?
        .recv_blocking()??;
    assert!(store.history(None)?.access.dates.is_empty());
    Ok(())
}

#[test]
fn ll32_rebuild_and_save_share_one_commit_barrier() -> Result<()> {
    use libraline_core::Kind;
    let dir = tempdir()?;
    let s = Store::create_v3(dir.path())?;
    let id = s.identity();
    let mut w = Workspace::default();
    let doc = w.create("千块")?;
    let a = w.open(doc)?;
    let b = w.open(doc)?;
    let edits = (0..1000)
        .map(|n| {
            Edit::Insert(
                Default::default(),
                Content {
                    kind: if n == 0 {
                        Kind::Decision
                    } else {
                        Kind::Paragraph
                    },
                    ..Content::from(format!("记录 {n:04}").as_str())
                },
            )
        })
        .collect();
    w.edit(a, 0, edits)?;
    s.submit(Request::from_session(id, w.session(a)?)?)?
        .recv_blocking()??;
    w.acknowledge(doc, None, 1)?;
    assert_eq!(w.session(b)?.doc().blocks.len(), 1000);
    let source = w
        .session(b)?
        .doc()
        .blocks
        .iter()
        .find(|r| r.content.kind == Kind::Decision)
        .unwrap()
        .id;
    let old = s.owner_memory(|_| {}, "记录 0000")?;
    assert!(!old.is_empty());
    s.clear_recall()?;
    assert!(s.rebuild_checked(|| anyhow::bail!("模拟中断")).is_err());
    assert!(s.owner_memory(|_| {}, "记录 0000").is_err());
    assert_eq!(s.committed_sequence()?, 1);
    w.edit(b, 1, vec![Edit::Replace(source, 0..0, "最新".into())])?;
    let q = Request::from_session(id, w.session(a)?)?;
    let start = Instant::now();
    let mut ticket = None;
    s.rebuild_checked(|| {
        let t = s.submit(q.clone())?;
        assert!(!t.started());
        assert_eq!(s.committed_sequence()?, 1);
        ticket = Some(t);
        Ok(())
    })?;
    let elapsed = start.elapsed();
    let receipt = ticket.unwrap().recv_blocking()??;
    assert_eq!(receipt.tx_seq, Some(2));
    assert_eq!(s.confirm(&q)?, Some(receipt));
    assert_eq!(s.snapshot()?.docs[&doc], q.doc);
    let expected = s.owner_memory(|_| {}, "最新")?;
    assert!(!expected.is_empty());
    assert!(
        expected
            .iter()
            .all(|r| r.source == source && r.revision == 2)
    );
    s.rebuild_recall()?;
    assert_eq!(s.owner_memory(|_| {}, "最新")?, expected);
    assert_eq!(s.committed_sequence()?, 2);
    drop(s);
    let reopened = Store::open_v3(dir.path())?;
    assert_eq!(id, reopened.identity());
    let h = reopened.history(None)?;
    reopened.assert_direct_heads(&h)?;
    assert_eq!(h.snapshot.docs[&doc], q.doc);
    assert_eq!(reopened.owner_memory(|_| {}, "最新")?, expected);
    eprintln!(
        "LL32 rebuild={elapsed:?} blocks=1000 seq={} generation_unchanged=true",
        h.seq
    );
    Ok(())
}

#[test]
fn ll32_truncated_workspace_never_overwrites_the_source() -> Result<()> {
    let source = tempdir()?;
    let s = Store::create_v3(source.path())?;
    let (_, _, q) = new_doc(s.identity(), "保留")?;
    s.submit(q.clone())?.recv_blocking()??;
    drop(s);
    let path = source.path().join(FILE);
    let bytes = fs::read(&path)?;
    for n in [0, 16, bytes.len() / 4] {
        let damaged = tempdir()?;
        let file = damaged.path().join(FILE);
        fs::write(&file, &bytes[..n])?;
        assert!(Store::open_v3(damaged.path()).is_err());
        assert_eq!(fs::read(&file)?, bytes[..n]);
    }
    assert_eq!(bytes, fs::read(path)?);
    let reopened = Store::open_v3(source.path())?;
    assert_eq!(reopened.snapshot()?.docs[&q.doc.id], q.doc);
    Ok(())
}
