use super::*;
use libraline_core::{Body, Content, Kind, Marks, Style};
use tempfile::tempdir;

fn doc(n: u8) -> Document {
    let id = Id::encode([n; 12]);
    let mut block = Block {
        id: Id::encode([n + 1; 12]),
        depth: 0,
        content: Content::from("标题"),
    };
    block.content.style = Style::H2;
    block.content.kind = Kind::Task { done: true };
    let mut child = Block {
        id: Id::encode([n + 2; 12]),
        depth: 1,
        content: Content::default(),
    };
    child.content.body = Body(vec![
        Span::Text(
            "文👩🏽‍💻".into(),
            Marks {
                bold: true,
                italic: true,
                highlight: true,
                strike: true,
                href: Some("https://example.invalid/".into()),
                ..Default::default()
            },
        ),
        Span::Break,
        Span::Formula("x^2".into()),
        Span::Reference {
            document: id,
            block: block.id,
            label: "标题".into(),
        },
    ]);
    let code = Block {
        id: Id::encode([n + 3; 12]),
        depth: 0,
        content: Content {
            style: Style::Code {
                language: "rust".into(),
            },
            body: Body(vec![
                Span::Text("  a".into(), Marks::default()),
                Span::Break,
                Span::Text("\tb ".into(), Marks::default()),
            ]),
            ..Default::default()
        },
    };
    Document {
        id,
        title: format!("中文 {n}"),
        revision: 1,
        blocks: vec![Arc::new(block), Arc::new(child), Arc::new(code)],
    }
}
fn submit(s: &Store, d: &Document, base: Option<u64>) -> Result<Receipt> {
    s.submit(Request::new(s.identity(), base, d.clone())?)?
        .recv_blocking()?
}
#[test]
fn cross_document() -> Result<()> {
    let dir = tempdir()?;
    let s = Store::create(dir.path())?;
    let mut a = doc(1);
    let mut b = doc(8);
    let target = a.blocks[1].id;
    Arc::make_mut(&mut b.blocks[1]).content.body.0.extend([
        Span::Page {
            document: a.id,
            label: "A".into(),
        },
        Span::Reference {
            document: a.id,
            block: target,
            label: "Q".into(),
        },
    ]);
    let first = Request::new(s.identity(), None, a.clone())?;
    assert!(
        save(
            s.database()?,
            &first,
            &mut WriterState::default(),
            || bail!("abort")
        )
        .is_err()
    );
    assert!(submit(&s, &b, None).is_err());
    drop(s);
    let s = Store::open(dir.path())?;
    assert_eq!(s.snapshot()?, Snapshot::default());
    let empty = tempdir()?;
    assert!(submit(&roundtrip(&s, empty.path())?, &b, None).is_err());
    submit(&s, &a, None)?;
    let mut w = s.snapshot()?.hydrate()?;
    let view = w.open(a.id)?;
    w.edit(view, 1, vec![libraline_core::Edit::Delete(target)])?;
    let deletion = Request::from_session(s.identity(), w.session(view)?)?;
    s.submit(deletion)?.recv_blocking()??;
    w.acknowledge(a.id, Some(1), 2)?;
    let before = s.snapshot()?;
    let rejected = Request::new(s.identity(), None, b.clone())?;
    assert!(s.submit(rejected.clone())?.recv_blocking()?.is_err());
    assert!(s.receipt(rejected.id)?.is_none());
    assert_eq!(s.snapshot()?, before);
    let pre = tempdir()?;
    assert!(submit(&roundtrip(&s, pre.path())?, &b, None).is_err());
    w.history_step(view, 2, true)?;
    a = w.session(view)?.doc().clone();
    assert!(submit(&s, &a, Some(2)).is_err());
    s.submit(Request::from_session(s.identity(), w.session(view)?)?)?
        .recv_blocking()??;
    submit(&s, &b, None)?;
    let mut fake = a.clone();
    fake.revision = 5;
    Arc::make_mut(&mut fake.blocks[1]).content = Content::from("different");
    a.blocks.remove(1);
    a.revision += 1;
    submit(&s, &a, Some(3))?;
    assert!(submit(&s, &fake, Some(4)).is_err());
    b.title = "更新".into();
    b.revision += 1;
    submit(&s, &b, Some(1))?;
    let mut bad = b.clone();
    bad.revision += 1;
    Arc::make_mut(&mut bad.blocks[0])
        .content
        .body
        .0
        .push(Span::Reference {
            document: a.id,
            block: target,
            label: "new".into(),
        });
    assert!(submit(&s, &bad, Some(2)).is_err());
    drop(s);
    let s = Store::open(dir.path())?;
    assert!(submit(&s, &fake, Some(4)).is_err());
    let snap = s.snapshot()?;
    let post = tempdir()?;
    let copy = roundtrip(&s, post.path())?;
    assert!(submit(&copy, &fake, Some(4)).is_err());
    assert_eq!(snap.docs, Map::from([(a.id, a), (b.id, b)]));
    assert!(snap.hydrate()?.issued().contains(&target));
    let mut missing = snap.clone();
    missing.owners.remove(&target);
    assert!(missing.hydrate().is_err());
    let mut wrong = snap;
    wrong.owners.insert(target, doc(8).id);
    assert!(wrong.hydrate().is_err());
    Ok(())
}
#[test]
fn child() -> Result<()> {
    let Some(dir) = std::env::var_os("LL06_CHILD_DIR") else {
        return Ok(());
    };
    let mode = std::env::var("LL06_ACTION")?;
    if mode == "busy" {
        assert!(
            Store::open(Path::new(&dir))
                .err()
                .unwrap()
                .to_string()
                .contains("占用")
        );
        return Ok(());
    }
    let s = Store::open(Path::new(&dir))?;
    if mode == "lost" {
        let mut q = Request::new(s.identity(), None, doc(1))?;
        q.id = Id::encode([56; 12]);
        let ticket = s.submit(q.clone())?;
        let start = Instant::now();
        while s.confirm(&q)?.is_none() {
            assert!(start.elapsed() < Duration::from_secs(5));
            thread::yield_now();
        }
        drop(ticket);
        std::process::exit(43)
    }
    let mut d = doc(1);
    d.revision = 2;
    d.title = "新版".into();
    d.blocks.reverse();
    d.blocks.swap(1, 2);
    Arc::make_mut(&mut d.blocks[2]).depth = 1;
    let mut q = Request::new(s.identity(), Some(1), d)?;
    q.id = Id::encode([55; 12]);
    save(s.database()?, &q, &mut WriterState::default(), || {
        if mode == "before" {
            std::process::exit(41)
        } else {
            Ok(())
        }
    })?;
    std::process::exit(42)
}
#[test]
fn process_boundaries() -> Result<()> {
    let dir = tempdir()?;
    let run = |mode: &str| {
        std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "tests::child"])
            .env("LL06_CHILD_DIR", dir.path())
            .env("LL06_ACTION", mode)
            .status()
            .unwrap()
            .code()
            .unwrap()
    };
    let s = Store::create(dir.path())?;
    let d = doc(1);
    submit(&s, &d, None)?;
    assert_eq!(run("busy"), 0);
    let old = s.snapshot()?;
    drop(s);
    assert_eq!(run("before"), 41);
    let s = Store::open(dir.path())?;
    assert_eq!(s.snapshot()?, old);
    assert!(s.receipt(Id::encode([55; 12]))?.is_none());
    drop(s);
    assert_eq!(run("after"), 42);
    let s = Store::open(dir.path())?;
    let mut expected = d;
    expected.revision = 2;
    expected.title = "新版".into();
    expected.blocks.reverse();
    expected.blocks.swap(1, 2);
    assert_eq!(s.snapshot()?.docs[&expected.id], expected);
    assert_eq!(s.receipt(Id::encode([55; 12]))?.unwrap().revision, 2);
    Ok(())
}
#[test]
fn reject_unsupported_and_corrupt() -> Result<()> {
    for (schema, rich) in [(2, 1), (1, 2), (0, 1), (1, 1)] {
        let dir = tempdir()?;
        let path = dir.path().join(FILE);
        let s = Store::create(dir.path())?;
        let tx = s.database()?.begin_write()?;
        put(
            &tx,
            META,
            "workspace",
            &Meta {
                schema,
                rich,
                identity: s.identity(),
            },
        )?;
        tx.commit()?;
        drop(s);
        if schema == 1 && rich == 1 {
            fs::write(&path, b"broken")?;
        }
        let original = digest(&fs::read(&path)?);
        assert!(Store::open(dir.path()).is_err());
        assert!(Store::create(dir.path()).is_err());
        assert_eq!(original, digest(&fs::read(&path)?));
    }
    Ok(())
}

// Inject failures at redb's actual write boundary on temporary files.
#[test]
fn denied_and_full_disk() -> Result<()> {
    for code in [13, 28] {
        let dir = tempdir()?;
        let s = Store::create(dir.path())?;
        let a = doc(1);
        submit(&s, &a, None)?;
        let old = s.snapshot()?;
        let req = Request::new(s.identity(), None, doc(10))?;
        drop(s);
        let fault = Arc::new(std::sync::atomic::AtomicI32::new(0));
        let backend = Fault(
            File::options()
                .read(true)
                .write(true)
                .open(dir.path().join(FILE))?,
            fault.clone(),
        );
        let db = Database::builder().create_with_backend(backend)?;
        fault.store(code, std::sync::atomic::Ordering::SeqCst);
        let err = save(&db, &req, &mut WriterState::default(), || Ok(())).unwrap_err();
        assert!(
            format!("{err:?}").contains(&format!("os error {code}")),
            "{err:?}"
        );
        drop(db);
        let s = Store::open(dir.path())?;
        assert_eq!(s.snapshot()?, old);
        assert!(s.receipt(req.id)?.is_none());
        s.submit(req)?.recv_blocking()??;
    }
    Ok(())
}

#[test]
fn migration_is_staged() -> Result<()> {
    let dir = tempdir()?;
    let path = dir.path().join(FILE);
    let dest = dir.path().join("next");
    let s = Store::create(dir.path())?;
    let id = s.identity();
    let tx = s.database()?.begin_write()?;
    let d = doc(3);
    for b in d.blocks.iter().map(|b| b.id).chain([d.id]) {
        put(&tx, IDS, b.as_str(), &d.id)?;
    }
    write_doc(&tx, &d)?;
    put(
        &tx,
        META,
        "workspace",
        &serde_json::json!({"schema":0,"rich":1,"workspace":id.workspace}),
    )?;
    tx.commit()?;
    drop(s);
    let hash = digest(&fs::read(&path)?);
    assert!(migrate(dir.path(), &dest, || bail!("interrupted")).is_err());
    assert!(!dest.exists());
    assert_eq!(hash, digest(&fs::read(&path)?));
    migrate_v0(dir.path(), &dest)?;
    let new = Store::open(&dest)?;
    assert_eq!(new.snapshot()?.docs[&d.id], d);
    assert_eq!(new.identity().workspace, id.workspace);
    assert_ne!(new.identity().generation, id.generation);
    assert_eq!(hash, digest(&fs::read(&path)?));
    Ok(())
}

#[test]
fn refuse_invalid_resources_before_commit() -> Result<()> {
    let dir = tempdir()?;
    let s = Store::create(dir.path())?;
    submit(&s, &doc(1), None)?;
    let old = s.snapshot()?;
    for data in [b"broken".to_vec(), vec![0; (16 << 20) + 1]] {
        let mut d = doc(6);
        let key = digest(&data);
        Arc::make_mut(&mut d.blocks[0])
            .content
            .body
            .0
            .push(Span::Image {
                asset: key.clone(),
                alt: "图".into(),
            });
        let mut q = Request::new(s.identity(), None, d)?;
        q.images.insert(key, data);
        let id = q.id;
        assert!(s.submit(q)?.recv_blocking()?.is_err());
        assert!(s.receipt(id)?.is_none());
        assert_eq!(s.snapshot()?, old);
    }
    drop(s);
    let s = Store::open(dir.path())?;
    for (n, format) in [(6, image::ImageFormat::Png), (12, image::ImageFormat::Jpeg)] {
        let mut data = std::io::Cursor::new(vec![]);
        image::DynamicImage::new_rgb8(4, 4).write_to(&mut data, format)?;
        let data = data.into_inner();
        let key = digest(&data);
        let mut d = doc(n);
        Arc::make_mut(&mut d.blocks[0])
            .content
            .body
            .0
            .push(Span::Image {
                asset: key.clone(),
                alt: "图".into(),
            });
        let mut q = Request::new(s.identity(), None, d)?;
        q.images.insert(key.clone(), data.clone());
        s.submit(q)?.recv_blocking()??;
        assert_eq!(s.snapshot()?.images[&key], data);
        let restored = tempdir()?;
        let copy = roundtrip(&s, restored.path())?;
        let output = tempdir()?;
        let file = copy.export_markdown(doc(n).id, output.path())?;
        let md = fs::read_to_string(&file)?;
        let ext = if n == 6 { "png" } else { "jpg" };
        let relative = format!("images/{key}.{ext}");
        assert!(md.contains(&format!("![图]({relative})")));
        assert_eq!(fs::read(file.parent().unwrap().join(relative))?, data);
        assert_eq!(
            fs::read_dir(file.parent().unwrap().join("images"))?.count(),
            1
        );
        for fragment in [
            "[x] ## 标题",
            "  - [【高亮：~~***文👩🏽‍💻***~~】](<https://example.invalid/>)",
            "公式 ",
            "x^2",
            "rust",
            "    a",
            "  \tb ",
        ] {
            assert!(md.contains(fragment), "{md}");
        }
    }
    let expected = s.snapshot()?;
    drop(s);
    assert_eq!(Store::open(dir.path())?.snapshot()?, expected);
    Ok(())
}
#[test]
fn deleted_before_commit_is_still_rejected_on_reopen() -> Result<()> {
    let dir = tempdir()?;
    let s = Store::create(dir.path())?;
    let mut a = doc(1);
    submit(&s, &a, None)?;
    let mut b = doc(6);
    Arc::make_mut(&mut b.blocks[0])
        .content
        .body
        .0
        .push(Span::Reference {
            document: a.id,
            block: a.blocks[1].id,
            label: "Q".into(),
        });
    let req = Request::new(s.identity(), None, b)?;
    a.blocks.remove(1);
    a.revision += 1;
    submit(&s, &a, Some(1))?;
    let old = s.snapshot()?;
    assert!(s.submit(req.clone())?.recv_blocking()?.is_err());
    drop(s);
    let s = Store::open(dir.path())?;
    assert!(s.receipt(req.id)?.is_none());
    assert_eq!(s.snapshot()?, old);
    Ok(())
}

fn count(s: &Store) -> Result<u64> {
    use redb::ReadableTableMetadata;
    Ok(s.database()?.begin_read()?.open_table(RECEIPTS)?.len()?)
}
fn version(n: u8, revision: u64, caller: u8) -> Document {
    let mut d = doc(n);
    d.revision = revision;
    d.title = format!("writer {caller}, revision {revision}");
    Arc::make_mut(&mut d.blocks[0]).content.body = Body::from(d.title.as_str());
    d
}
fn matrix(shared: bool) -> Result<()> {
    let dir = tempdir()?;
    let store = restored_empty(dir.path())?;
    let gate = std::sync::Barrier::new(8);
    let finished = AtomicBool::new(false);
    let (calls, reads) = thread::scope(|scope| {
        let s = &store;
        let observer = scope.spawn(|| -> Result<usize> {
            let mut n = 0;
            while !finished.load(Ordering::Acquire) {
                let snap = s.snapshot()?;
                for d in snap.docs.values() {
                    assert_eq!(d.blocks.len(), 3);
                    assert_eq!(d.blocks[0].content.body.plain(), d.title);
                    assert!(d.title.ends_with(&format!("revision {}", d.revision)));
                    n += 1;
                }
                thread::sleep(Duration::from_millis(1));
            }
            Ok(n)
        });
        let gate = &gate;
        let handles = (0..8u8)
            .map(|caller| {
                scope.spawn(move || {
                    let mut results = vec![];
                    for revision in 1..=50 {
                        let d = version(if shared { 1 } else { caller * 5 }, revision, caller);
                        let q =
                            Request::new(s.identity(), (revision != 1).then_some(revision - 1), d)
                                .unwrap();
                        gate.wait();
                        let result = s.submit(q.clone()).and_then(|t| t.recv_blocking()?);
                        results.push((q, result));
                    }
                    results
                })
            })
            .collect::<Vec<_>>();
        let replies = handles
            .into_iter()
            .map(|h| h.join().unwrap())
            .collect::<Vec<_>>();
        finished.store(true, Ordering::Release);
        (replies, observer.join().unwrap())
    });
    assert!(reads? > 0);
    let mut ids = Set::new();
    let mut winners = Map::new();
    for round in 0..50 {
        let mut wins = 0;
        for list in &calls {
            let (q, out) = &list[round];
            assert!(ids.insert(q.id));
            let confirmed = store.confirm(q)?;
            match out {
                Ok(r) => {
                    wins += 1;
                    assert_eq!(confirmed.as_ref(), Some(r));
                    winners.insert(q.doc.id, q.doc.clone());
                }
                Err(e) => {
                    assert!(e.to_string().contains("修订冲突"), "{e}");
                    assert_eq!(confirmed, None);
                }
            }
        }
        assert_eq!(wins, if shared { 1 } else { 8 });
    }
    assert_eq!(ids.len(), 400);
    let expected = if shared { 50 } else { 400 };
    assert_eq!(count(&store)?, expected);
    drop(store);
    let reopened = Store::open(dir.path())?;
    assert_eq!(reopened.snapshot()?.docs, winners);
    assert_eq!(count(&reopened)?, expected);
    Ok(())
}
#[test]
fn matrix_h_independent() -> Result<()> {
    matrix(false)
}
#[test]
fn matrix_h_shared() -> Result<()> {
    matrix(true)
}
fn wait_started(t: &Ticket) {
    let clock = Instant::now();
    while !t.started() {
        assert!(clock.elapsed() < Duration::from_secs(3));
        thread::yield_now();
    }
}
#[test]
fn queue_limits_and_pending_confirmation() -> Result<()> {
    let dir = tempdir()?;
    let s = restored_empty(dir.path())?;
    let barrier = s.database()?.begin_write()?;
    let q = Request::new(s.identity(), None, doc(1))?;
    let first = s.submit(q.clone())?;
    wait_started(&first);
    let mut queued = vec![];
    for _ in 0..64 {
        let req = Request::new(s.identity(), None, doc(6))?;
        queued.push((req.id, s.submit(req)?));
    }
    let start = Instant::now();
    let rejected = Request::new(s.identity(), None, doc(20))?;
    assert!(
        s.submit(rejected.clone())
            .err()
            .unwrap()
            .to_string()
            .contains("队列忙")
    );
    assert!(start.elapsed() < Duration::from_millis(200));
    thread::sleep(LIMIT + Duration::from_millis(50));
    assert!(first.overdue());
    assert!(first.poll(&s).is_none());
    assert_eq!(s.confirm(&q)?, None);
    assert!(s.snapshot()?.docs.is_empty());
    drop(barrier);
    let r = first.recv_blocking()??;
    assert_eq!(s.confirm(&q)?, Some(r.clone()));
    for (id, ticket) in queued {
        assert!(
            ticket
                .recv_blocking()?
                .unwrap_err()
                .to_string()
                .contains("排队超时")
        );
        assert!(!ticket.started());
        assert_eq!(s.receipt(id)?, None);
    }
    assert_eq!(s.receipt(rejected.id)?, None);
    assert_eq!(s.submit(q)?.recv_blocking()??, r);
    assert_eq!(count(&s)?, 1);
    assert_eq!(s.snapshot()?.docs, Map::from([(r.doc, doc(1))]));
    Ok(())
}
#[test]
fn disconnected_replay() -> Result<()> {
    let dir = tempdir()?;
    let s = restored_empty(dir.path())?;
    let req = Request::new(s.identity(), None, doc(1))?;
    let barrier = s.database()?.begin_write()?;
    let t = s.submit(req.clone())?;
    wait_started(&t);
    drop(t);
    drop(barrier);
    // Joining the worker must drain accepted work even after the listener disappears.
    drop(s);
    let s = Store::open(dir.path())?;
    let r = s.confirm(&req)?.unwrap();
    assert_eq!(count(&s)?, 1);
    let two = version(1, 2, 0);
    submit(&s, &two, Some(1))?;
    assert_eq!(s.submit(req.clone())?.recv_blocking()??, r);
    let mut change = req.clone();
    change.doc.title.push('!');
    assert!(s.confirm(&change).is_err());
    assert!(s.submit(change)?.recv_blocking()?.is_err());
    let mut stale = req;
    stale.identity.generation = fresh()?;
    assert!(s.confirm(&stale).is_err());
    assert!(s.submit(stale)?.recv_blocking()?.is_err());
    assert_eq!(count(&s)?, 2);
    assert_eq!(s.snapshot()?.docs[&two.id], two);
    Ok(())
}
#[test]
fn fatal_io_stops_admission() -> Result<()> {
    let dir = tempdir()?;
    drop(Store::create(dir.path())?);
    let fault = Arc::new(std::sync::atomic::AtomicI32::new(0));
    let db = Database::builder().create_with_backend(Fault(
        File::options()
            .read(true)
            .write(true)
            .open(dir.path().join(FILE))?,
        fault.clone(),
    ))?;
    let mut s = Store::start(db, exclusive(dir.path())?)?;
    let barrier = s.database()?.begin_write()?;
    let q = Request::new(s.identity(), None, doc(1))?;
    let first = s.submit(q.clone())?;
    wait_started(&first);
    let second = s.submit(Request::new(s.identity(), None, doc(6))?)?;
    fault.store(28, Ordering::SeqCst);
    drop(barrier);
    assert!(first.recv_blocking()?.is_err());
    assert!(second.recv_blocking()?.is_err());
    assert!(!second.started());
    assert!(s.submit(q.clone()).is_err());
    assert!(s.stopped());
    fault.store(0, Ordering::SeqCst);
    assert_eq!(s.recover()?, None);
    assert!(!s.stopped());
    assert!(Store::open(dir.path()).is_err());
    assert!(s.snapshot()?.docs.is_empty());
    assert_eq!(s.confirm(&q)?, None);
    s.submit(q)?.recv_blocking()??;
    Ok(())
}
#[test]
fn process_lost_response() -> Result<()> {
    let dir = tempdir()?;
    let s = Store::create(dir.path())?;
    let mut q = Request::new(s.identity(), None, doc(1))?;
    q.id = Id::encode([56; 12]);
    drop(s);
    let code = std::process::Command::new(std::env::current_exe()?)
        .args(["--exact", "tests::child"])
        .env("LL06_CHILD_DIR", dir.path())
        .env("LL06_ACTION", "lost")
        .status()?
        .code();
    assert_eq!(code, Some(43));
    let s = Store::open(dir.path())?;
    let receipt = s.confirm(&q)?.unwrap();
    assert_eq!(s.submit(q)?.recv_blocking()??, receipt);
    assert_eq!(count(&s)?, 1);
    assert_eq!(s.snapshot()?.docs[&receipt.doc], doc(1));
    Ok(())
}

fn roundtrip(s: &Store, dest: &Path) -> Result<Store> {
    let files = tempdir()?;
    let backup = s.backup(files.path())?;
    let before = fs::read(&backup)?;
    Store::restore_backup(&backup, dest)?;
    assert_eq!(before, fs::read(&backup)?);
    let copy = Store::open(dest)?;
    assert_eq!(copy.snapshot()?, s.snapshot()?);
    assert_eq!(copy.identity().workspace, s.identity().workspace);
    assert_ne!(copy.identity().generation, s.identity().generation);
    assert_eq!(count(&copy)?, 0);
    let old = Request::new(s.identity(), None, doc(51))?;
    assert!(
        copy.submit(old)?
            .recv_blocking()?
            .unwrap_err()
            .to_string()
            .contains("世代")
    );
    assert_eq!(copy.snapshot()?, s.snapshot()?);
    Ok(copy)
}
fn restored_empty(dir: &Path) -> Result<Store> {
    let source = tempdir()?;
    roundtrip(&Store::create(source.path())?, dir)
}

#[test]
fn reject_partial_and_bad_archives() -> Result<()> {
    let dir = tempdir()?;
    let output = tempdir()?;
    let dest = tempdir()?;
    let s = Store::create(dir.path())?;
    submit(&s, &doc(1), None)?;
    let path = s.backup(output.path())?;
    let bytes = fs::read(&path)?;
    assert!(s.backup(output.path()).is_err());
    assert_eq!(fs::read(&path)?, bytes);
    assert_eq!(fs::read_dir(output.path())?.count(), 1);
    let keep = dest.path().join("keep");
    fs::write(&keep, "unchanged")?;
    assert!(Store::restore_backup(&path, dest.path()).is_err());
    assert_eq!(fs::read_to_string(&keep)?, "unchanged");
    let empty = tempdir()?;
    for n in 0..11 {
        let mut v: serde_json::Value = decode(&bytes)?;
        match n {
            0 => v["format"] = 2.into(),
            1 => v["schema"] = 2.into(),
            2 => v["rich"] = 2.into(),
            3 => {
                let d = v["documents"][0].clone();
                v["documents"].as_array_mut().unwrap().push(d)
            }
            4 => v["issued"][1] = v["issued"][0].clone(),
            5 => {
                v["documents"][0]["blocks"][1]["id"] = v["documents"][0]["blocks"][0]["id"].clone()
            }
            6 => v["documents"][0]["blocks"][1]["depth"] = 3.into(),
            7 => v["images"] = serde_json::json!([["invalid", "AAAA"]]),
            8 => v["issued"][0][1] = fresh()?.to_string().into(),
            9 => v["documents"][0]["title"] = " ".into(),
            _ => v = serde_json::Value::Null,
        }
        fs::write(&path, encode(&v)?)?;
        assert!(Store::restore_backup(&path, empty.path()).is_err(), "{n}");
        assert_eq!(fs::read_dir(empty.path())?.count(), 0);
    }
    Ok(())
}

#[test]
fn backup_preserves_full_revision_domain() -> Result<()> {
    let dir = tempdir()?;
    let s = Store::create(dir.path())?;
    for (n, revision) in [(1, 0), (8, u64::MAX)] {
        let mut d = doc(n);
        d.revision = revision;
        submit(&s, &d, None)?;
    }
    let target = tempdir()?;
    let copy = roundtrip(&s, target.path())?;
    let mut w = copy.snapshot()?.hydrate()?;
    let fresh = w.open(doc(1).id)?;
    w.edit(
        fresh,
        0,
        vec![libraline_core::Edit::Rename("新标题".into())],
    )?;
    let max = w.open(doc(8).id)?;
    assert_eq!(
        w.edit(
            max,
            u64::MAX,
            vec![libraline_core::Edit::Rename("不可溢出".into())]
        ),
        Err(libraline_core::Error::Overflow)
    );
    assert_eq!(w.session(max)?.doc().revision, u64::MAX);
    Ok(())
}

#[cfg(unix)]
#[test]
fn reopen_while_duplicate_lock_descriptor_survives() -> Result<()> {
    let dir = tempdir()?;
    let store = Store::create(dir.path())?;
    // Model a duplicate descriptor held between fork and exec.
    let inherited = store._lock.0.try_clone()?;
    assert!(Store::open(dir.path()).is_err());
    drop(store);
    let reopened = Store::open(dir.path())?;
    drop(inherited);
    assert!(Store::open(dir.path()).is_err());
    drop(reopened);
    Store::open(dir.path())?;
    Ok(())
}

#[test]
fn recover_checks_generation_and_late_commit_before_restart() -> Result<()> {
    let dir = tempdir()?;
    let mut s = Store::create(dir.path())?;
    let q = Request::new(s.identity(), None, doc(1))?;
    let r = s.submit(q.clone())?.recv_blocking()??;
    // Reconstruct the ambiguous boundary: redb persisted the transaction
    // but the worker has not observed commit success.
    s.stopped.store(true, Ordering::Release);
    s.sender.take();
    s.recovery = s.worker.take().unwrap().join().unwrap();
    s.recovery.committing = Some(Commit {
        expected: r.clone(),
        base: None,
        live: Default::default(),
        retired: Default::default(),
        origin: None,
    });
    let original = s.identity;
    s.identity.generation = fresh()?;
    assert!(s.recover().unwrap_err().to_string().contains("世代"));
    assert!(s.stopped() && s.database().is_err());
    assert!(Store::open(dir.path()).is_err());
    s.identity = original;
    s.recovery
        .committing
        .as_mut()
        .unwrap()
        .expected
        .hash
        .clear();
    assert!(s.recover().unwrap_err().to_string().contains("回执"));
    assert!(s.stopped() && s.submit(q.clone()).is_err());
    s.recovery.committing.as_mut().unwrap().expected = r.clone();
    assert_eq!(s.recover()?, Some((None, r.clone())));
    assert_eq!(s.submit(q)?.recv_blocking()??, r);
    assert_eq!(count(&s)?, 1);
    Ok(())
}

#[test]
fn upgrade_copies_and_restore_generations() -> Result<()> {
    let source = tempdir()?;
    let legacy = Store::create(source.path())?;
    let mut a = doc(1);
    let dead = a.blocks.pop().unwrap().id;
    a.revision = 45;
    let mut bytes = std::io::Cursor::new(vec![]);
    image::DynamicImage::new_rgb8(3, 3).write_to(&mut bytes, image::ImageFormat::Png)?;
    let bytes = bytes.into_inner();
    let key = digest(&bytes);
    Arc::make_mut(&mut a.blocks[1])
        .content
        .body
        .0
        .push(Span::Image {
            asset: key.clone(),
            alt: "图".into(),
        });
    let mut q = Request::new(legacy.identity(), None, a.clone())?;
    q.images.insert(key, bytes);
    q.issued.insert(dead);
    let old = legacy.submit(q)?.recv_blocking()??;
    let expected = legacy.snapshot()?;
    let out = tempdir()?;
    let json = legacy.backup(out.path())?;
    let target = tempdir()?;
    assert!(Store::upgrade_v1(source.path(), target.path()).is_err());
    drop(legacy);
    let hash = || fs::read(source.path().join(FILE)).map(|b| digest(&b));
    let before = hash()?;
    assert!(Store::open_v2(source.path()).is_err());
    Store::upgrade_v1(source.path(), target.path())?;
    assert_eq!(before, hash()?);
    assert_eq!(Store::open(source.path())?.snapshot()?, expected);
    verify_v3_copy(source.path(), &json, a.id, 1)?;
    let from_file = tempdir()?;
    Store::restore_v2(&json, from_file.path())?;
    for dir in [target.path(), from_file.path()] {
        let path = dir.join(FILE);
        let bytes = fs::read(&path)?;
        assert!(Store::open(dir).is_err());
        assert!(Store::upgrade_v1(source.path(), dir).is_err());
        assert_eq!(bytes, fs::read(&path)?);
        let s = Store::open_v2(dir)?;
        assert_eq!(s.identity().workspace, old.identity.workspace);
        assert_ne!(s.identity(), old.identity);
        assert_eq!(s.receipt(old.id)?, None);
        assert_eq!(s.history(Some(0))?.snapshot, expected);
        let mut w = s.snapshot()?.hydrate()?;
        let v = w.open(a.id)?;
        w.edit(v, 45, vec![libraline_core::Edit::Delete(a.blocks[1].id)])?;
        let r = s
            .submit(Request::from_session(s.identity(), w.session(v)?)?)?
            .recv_blocking()??;
        let output = tempdir()?;
        let file = s.backup(output.path())?;
        let d = tempdir()?;
        Store::restore_v2(&file, d.path())?;
        let restored = Store::open_v2(d.path())?;
        assert_ne!(restored.identity(), s.identity());
        assert_eq!(restored.receipt(r.id)?, None);
        assert_eq!(restored.history(Some(0))?.snapshot, expected);
        assert_eq!(restored.snapshot()?, s.snapshot()?);
        assert_eq!(restored.history(None)?.versions, s.history(None)?.versions);
        w.acknowledge(a.id, Some(45), 46)?;
        w.edit(v, 46, vec![libraline_core::Edit::Rename("新世代".into())])?;
        restored
            .submit(Request::from_session(restored.identity(), w.session(v)?)?)?
            .recv_blocking()??;
        let twice = tempdir()?;
        Store::restore_v2(&restored.backup(d.path())?, twice.path())?;
        let twice = Store::open_v2(twice.path())?;
        assert_eq!(twice.history(Some(1))?.snapshot, s.snapshot()?);
        assert_eq!(twice.history(None)?.snapshot, restored.snapshot()?);
        drop(s);
        verify_v3_copy(dir, &file, a.id, 2)?;
        let mut bad: serde_json::Value = decode(&fs::read(&file)?)?;
        bad["sha256"] = "bad".into();
        let empty = tempdir()?;
        for data in [encode(&bad)?, br#"{"format":7}"#.to_vec(), vec![123]] {
            fs::write(&file, &data)?;
            assert!(Store::restore_v2(&file, empty.path()).is_err());
            assert_eq!(fs::read(&file)?, data);
            assert!(fs::read_dir(empty.path())?.next().is_none());
        }
    }
    Ok(())
}

fn verify_v3_copy(dir: &Path, json: &Path, doc: Id, schema: u32) -> Result<()> {
    let out = tempdir()?;
    let old = if schema == 1 {
        Store::open(dir)?
    } else {
        Store::open_v2(dir)?
    };
    let expected = old.snapshot()?;
    let id = old.identity();
    let md = fs::read(old.export_markdown(doc, out.path())?)?;
    let history = if schema == 2 {
        Some(old.history(None)?)
    } else {
        None
    };
    let raw = |s: &Store| -> Result<Vec<Vec<u8>>> {
        let tx = s.database()?.begin_read()?;
        let table = tx.open_table(TableDefinition::<&str, &[u8]>::new("ll_journal"))?;
        table
            .iter()?
            .map(|item| Ok(item?.1.value().to_vec()))
            .collect()
    };
    let prefix = if schema == 2 { raw(&old)? } else { vec![] };
    let upgraded = tempdir()?;
    assert!(Store::upgrade_v3(dir, upgraded.path()).is_err());
    drop(old);
    let before = fs::read(dir.join(FILE))?;
    Store::upgrade_v3(dir, upgraded.path())?;
    assert_eq!(before, fs::read(dir.join(FILE))?);
    let restored = tempdir()?;
    Store::restore_v3(json, restored.path())?;
    for target in [upgraded.path(), restored.path()] {
        assert!(Store::open_v2(target).is_err());
        assert!(Store::open(target).is_err());
        assert!(Store::upgrade_v3(dir, target).is_err());
        let s = Store::open_v3(target)?;
        assert_eq!(s.identity().workspace, id.workspace);
        assert_ne!(s.identity().generation, id.generation);
        assert_eq!(s.snapshot()?, expected);
        assert_eq!(raw(&s)?, prefix);
        if let Some(h) = &history {
            assert_eq!(s.history(None)?.versions, h.versions);
        }
        assert_eq!(fs::read(s.export_markdown(doc, tempdir()?.path())?)?, md);
        let mut w = s.snapshot()?.hydrate()?;
        let v = w.open(doc)?;
        w.edit(
            v,
            expected.docs[&doc].revision,
            vec![libraline_core::Edit::Rename("第三代".into())],
        )?;
        s.submit(Request::from_session(s.identity(), w.session(v)?)?)?
            .recv_blocking()??;
        let file = s.backup(target)?;
        let dest = tempdir()?;
        assert!(Store::restore_v2(&file, dest.path()).is_err());
        Store::restore_v3(&file, dest.path())?;
        let reopened = Store::open_v3(dest.path())?;
        assert_eq!(raw(&reopened)?, raw(&s)?);
        assert_eq!(
            reopened.history(Some(prefix.len() as u64))?.snapshot,
            expected
        );
        assert_eq!(reopened.snapshot()?, s.snapshot()?);
    }
    Ok(())
}

#[test]
fn v3_empty_and_failed_imports() -> Result<()> {
    for create in [Store::create, Store::create_v2] {
        let d = tempdir()?;
        let dest = tempdir()?;
        let source = create(d.path())?;
        let f = source.backup(d.path())?;
        drop(source);
        Store::upgrade_v3(d.path(), dest.path())?;
        assert_eq!(Store::open_v3(dest.path())?.schema(), 3);
        let restored = tempdir()?;
        Store::restore_v3(&f, restored.path())?;
        assert_eq!(Store::open_v3(restored.path())?.committed_sequence()?, 0);
        let failed = tempdir()?;
        for data in [b"{".as_slice(), br#"{"format":99}"#] {
            fs::write(&f, data)?;
            assert!(Store::restore_v3(&f, failed.path()).is_err());
            assert!(fs::read_dir(failed.path())?.next().is_none());
        }
        fs::write(d.path().join(FILE), b"broken")?;
        assert!(Store::upgrade_v3(d.path(), failed.path()).is_err());
        assert_eq!(fs::read(d.path().join(FILE))?, b"broken");
        assert!(fs::read_dir(failed.path())?.next().is_none());
    }
    Ok(())
}
