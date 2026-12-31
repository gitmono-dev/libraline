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

#[test]
fn ll36_evidence_cas_replay_and_restore() -> Result<()> {
    use libraline_core::{
        access::{EvidenceChange, EvidenceEdit},
        evidence::*,
    };
    use std::num::NonZeroU64 as N;
    let src = tempdir()?;
    let dst = tempdir()?;
    let out = tempdir()?;
    let restored = tempdir()?;
    let s = Store::create_v3(src.path())?;
    let (_, _, q) = new_doc(s.identity(), "Evidence")?;
    let doc = q.doc.id;
    let block = q.doc.blocks[0].id;
    s.submit(q)?.recv_blocking()??;
    let snap = s.snapshot()?;
    drop(s);
    let original = digest(&fs::read(src.path().join(FILE))?);
    Store::upgrade_v4(src.path(), dst.path())?;
    assert_eq!(digest(&fs::read(src.path().join(FILE))?), original);
    assert!(Store::open_v3(dst.path()).is_err());
    let s = Store::open_current(dst.path())?;
    assert_eq!(s.schema(), 4);
    let id = |n| Id::encode([n; 12]);
    let anchor = Anchor {
        document: doc,
        block,
        revision: N::MIN,
    };
    let generation = s.identity().generation;
    let attach = |n: u8, expected| EvidenceEdit {
        request: id(n + 3),
        generation,
        anchor,
        expected,
        change: EvidenceChange::Attach {
            project: id(0),
            reference: Box::new(EvidenceRef::V1 {
                id: id(n),
                anchor,
                observed_utc_ms: N::MIN,
                origin: Origin::Observed {
                    binding: Binding {
                        id: id(n + 10),
                        generation: N::MIN,
                        provider: Provider::Git,
                        worktree: None,
                        algorithm: Algorithm::Sha1,
                    },
                    target: Box::new(Target::Commit {
                        oid: Oid::new(Algorithm::Sha1, "a".repeat(40)).unwrap(),
                    }),
                },
            }),
        },
    };
    let put = |e| s.record(doc, Event::Evidence(Box::new(e)));
    assert_eq!(put(attach(1, 0))?, 2);
    assert!(put(attach(1, 1)).is_err());
    assert!(put(attach(2, 0)).is_err());
    assert_eq!(put(attach(2, 1))?, 3);
    let mut stale = attach(3, 2);
    stale.anchor.revision = N::new(2).unwrap();
    assert!(put(stale).is_err());
    assert_eq!(
        put(EvidenceEdit {
            request: id(7),
            generation,
            anchor,
            expected: 2,
            change: EvidenceChange::Detach(id(1))
        })?,
        4
    );
    assert_eq!(put(attach(1, 0))?, 2);
    assert_eq!(s.history(Some(3))?.evidence.active(doc, block).count(), 2);
    assert!(s.history(Some(3))?.evidence.binding(id(11)).is_some());
    assert!(s.history(None)?.evidence.binding(id(11)).is_none());
    let mut reuse = attach(3, 3);
    if let EvidenceChange::Attach { reference, .. } = &mut reuse.change
        && let EvidenceRef::V1 {
            origin: Origin::Observed { binding, .. },
            ..
        } = reference.as_mut()
    {
        binding.id = id(11);
    }
    assert!(put(reuse).is_err());
    assert_eq!(s.snapshot()?, snap);
    assert_eq!(s.history(None)?.seq, 4);
    let backup = s.backup(out.path())?;
    drop(s);
    let s = Store::open_current(dst.path())?;
    assert_eq!(s.history(None)?.evidence.version(doc, block), 3);
    assert!(Store::restore_v3(&backup, restored.path()).is_err());
    Store::restore_current(&backup, restored.path())?;
    let t = Store::open_current(restored.path())?;
    assert_ne!(t.identity().generation, generation);
    assert_eq!(t.snapshot()?, snap);
    let h = t.history(None)?;
    assert_eq!(
        h.evidence
            .active(doc, block)
            .map(|(_, r)| r.id())
            .collect::<Vec<_>>(),
        vec![id(2)]
    );
    assert!(
        t.record(doc, Event::Evidence(Box::new(attach(1, 0))))
            .is_err()
    );
    assert_eq!(t.history(None)?.seq, 4);
    Ok(())
}

fn ll36_event(s: &Store) -> Result<(Id, Event)> {
    use libraline_core::{
        access::{EvidenceChange, EvidenceEdit},
        evidence::*,
    };
    let one = std::num::NonZeroU64::MIN;
    let snap = s.snapshot()?;
    let d = snap.docs.values().next().unwrap();
    let anchor = Anchor {
        document: d.id,
        block: d.blocks[0].id,
        revision: one,
    };
    Ok((
        d.id,
        Event::Evidence(Box::new(EvidenceEdit {
            request: Id::encode([10; 12]),
            generation: s.identity().generation,
            anchor,
            expected: 0,
            change: EvidenceChange::Attach {
                project: Id::encode([20; 12]),
                reference: Box::new(EvidenceRef::V1 {
                    id: Id::encode([30; 12]),
                    anchor,
                    observed_utc_ms: one,
                    origin: Origin::Manual,
                }),
            },
        })),
    ))
}

#[test]
fn ll36_interrupted_child() -> Result<()> {
    let Some(base) = std::env::var_os("LL36_DIR") else {
        return Ok(());
    };
    let root = Path::new(&base);
    if std::env::var("LL36_STOP").as_deref() == Ok("publish") {
        Store::upgrade_v4(&root.join("src"), &root.join("dst"))?;
    } else {
        let s = Store::open_current(&root.join("dst"))?;
        let (d, e) = ll36_event(&s)?;
        s.record(d, e)?;
    }
    anyhow::bail!("未触发中断")
}

#[test]
fn ll36_publication_and_commit_boundaries() -> Result<()> {
    for (at, code) in [("publish", 43), ("pre", 41), ("post", 42)] {
        let base = tempdir()?;
        let src = base.path().join("src");
        let dst = base.path().join("dst");
        fs::create_dir(&src)?;
        fs::create_dir(&dst)?;
        let s = Store::create_v3(&src)?;
        let (_, _, q) = new_doc(s.identity(), "crash")?;
        s.submit(q)?.recv_blocking()??;
        drop(s);
        let saved = digest(&fs::read(src.join(FILE))?);
        if at != "publish" {
            Store::upgrade_v4(&src, &dst)?;
        }
        let status = std::process::Command::new(std::env::current_exe()?)
            .args(["--exact", "journal::tests::ll36_interrupted_child"])
            .env("LL36_DIR", base.path())
            .env("LL36_STOP", at)
            .status()?;
        assert_eq!(status.code(), Some(code));
        assert_eq!(digest(&fs::read(src.join(FILE))?), saved);
        if at == "publish" {
            assert!(!dst.join(FILE).exists());
            continue;
        }
        let s = Store::open_current(&dst)?;
        assert_eq!(s.history(None)?.seq, if at == "pre" { 1 } else { 2 });
        let (d, e) = ll36_event(&s)?;
        assert_eq!(s.record(d, e)?, 2);
        assert_eq!(s.history(None)?.seq, 2);
    }
    Ok(())
}

#[test]
fn ll36_disk_full_and_bad_archives() -> Result<()> {
    let base = tempdir()?;
    let s = Store::create_v4(base.path())?;
    let (_, _, q) = new_doc(s.identity(), "no space")?;
    s.submit(q)?.recv_blocking()??;
    let (d, event) = ll36_event(&s)?;
    let out = tempdir()?;
    let archive = s.backup(out.path())?;
    drop(s);
    let file = File::options()
        .read(true)
        .write(true)
        .open(base.path().join(FILE))?;
    let fault = Arc::new(std::sync::atomic::AtomicI32::new(0));
    let db = Database::builder().create_with_backend(Fault(file, fault.clone()))?;
    let s = Store::start(db, exclusive(base.path())?)?;
    fault.store(28, Ordering::SeqCst);
    assert!(s.record(d, event).is_err());
    fault.store(0, Ordering::SeqCst);
    drop(s);
    assert_eq!(Store::open_current(base.path())?.history(None)?.seq, 1);
    let original: serde_json::Value = serde_json::from_slice(&fs::read(&archive)?)?;
    for key in ["format", "schema", "payload"] {
        let mut bad = original.clone();
        if key == "payload" {
            bad[key]["entries"][0]["previous"] = "bad".into();
        } else {
            bad[key] = 5.into();
        }
        fs::write(&archive, serde_json::to_vec(&bad)?)?;
        let dst = tempdir()?;
        assert!(Store::restore_current(&archive, dst.path()).is_err());
        assert!(!dst.path().join(FILE).exists());
    }
    Ok(())
}

#[test]
fn ll36_inherited_only_envelope_cannot_switch_formats() -> Result<()> {
    let original = tempdir()?;
    let s = Store::create_v3(original.path())?;
    let (_, _, q) = new_doc(s.identity(), "legacy")?;
    s.submit(q)?.recv_blocking()??;
    let tmp = tempdir()?;
    let backup = s.backup(tmp.path())?;
    drop(s);
    let inherited = tempdir()?;
    Store::restore_current(&backup, inherited.path())?;
    let upgraded = tempdir()?;
    Store::upgrade_v4(inherited.path(), upgraded.path())?;
    for (dir, wrong) in [(&inherited, 4), (&upgraded, 3)] {
        let out = tempdir()?;
        let file = Store::open_current(dir.path())?.backup(out.path())?;
        let mut envelope: serde_json::Value = serde_json::from_slice(&fs::read(&file)?)?;
        envelope["format"] = wrong.into();
        envelope["schema"] = wrong.into();
        fs::write(&file, serde_json::to_vec(&envelope)?)?;
        let dst = tempdir()?;
        assert!(Store::restore_current(&file, dst.path()).is_err());
        assert!(fs::read_dir(dst.path())?.next().is_none());
    }
    Ok(())
}
