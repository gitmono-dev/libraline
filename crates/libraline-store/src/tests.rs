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
        title: "中文".into(),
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
    assert!(save(&s.db, &first, &mut Map::new(), || bail!("abort")).is_err());
    assert!(submit(&s, &b, None).is_err());
    drop(s);
    let s = Store::open(dir.path())?;
    assert_eq!(s.snapshot()?, Snapshot::default());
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
    let mut d = doc(1);
    d.revision = 2;
    d.title = "新版".into();
    d.blocks.reverse();
    d.blocks.swap(1, 2);
    Arc::make_mut(&mut d.blocks[2]).depth = 1;
    let mut q = Request::new(s.identity(), Some(1), d)?;
    q.id = Id::encode([55; 12]);
    save(&s.db, &q, &mut Map::new(), || {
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
        let tx = s.db.begin_write()?;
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
#[derive(Debug)]
struct Fault(File, Arc<std::sync::atomic::AtomicI32>);
impl redb::StorageBackend for Fault {
    fn len(&self) -> Result<u64, redb::BackendError> {
        Ok(self.0.metadata()?.len())
    }
    fn set_len(&self, n: u64) -> Result<(), redb::BackendError> {
        Ok(self.0.set_len(n)?)
    }
    fn sync_data(&self) -> Result<(), redb::BackendError> {
        Ok(self.0.sync_data()?)
    }
    fn read(&self, offset: u64, out: &mut [u8]) -> Result<(), redb::BackendError> {
        use std::os::unix::fs::FileExt;
        Ok(self.0.read_exact_at(out, offset)?)
    }
    fn write(&self, offset: u64, data: &[u8]) -> Result<(), redb::BackendError> {
        use std::os::unix::fs::FileExt;
        let code = self.1.load(std::sync::atomic::Ordering::SeqCst);
        if code != 0 {
            return Err(redb::BackendError::Io(std::io::Error::from_raw_os_error(
                code,
            )));
        }
        Ok(self.0.write_all_at(data, offset)?)
    }
}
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
        let err = save(&db, &req, &mut Map::new(), || Ok(())).unwrap_err();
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
    let tx = s.db.begin_write()?;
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
