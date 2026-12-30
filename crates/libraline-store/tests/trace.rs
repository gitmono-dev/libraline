#[path = "../../libraline-core/tests/support/mod.rs"]
mod support;
use libraline_store::{Request, Store};

#[test]
fn ll01_trace_redb_search() {
    let dir = tempfile::tempdir().unwrap();
    let (a, b) = support::fixture();
    let store = Store::create(dir.path()).unwrap();
    for d in [a, b] {
        store
            .submit(Request::new(store.identity(), None, d).unwrap())
            .unwrap()
            .recv_blocking()
            .unwrap()
            .unwrap();
    }
    drop(store);
    support::trace(|docs| {
        let s = Store::open(dir.path()).unwrap();
        for d in &docs {
            if d.revision > 1 {
                s.submit(Request::new(s.identity(), Some(1), d.clone()).unwrap())
                    .unwrap()
                    .recv_blocking()
                    .unwrap()
                    .unwrap();
            }
        }
        drop(s);
        let s = Store::open(dir.path()).unwrap();
        let snap = s.snapshot().unwrap();
        assert_eq!(snap.docs.values().cloned().collect::<Vec<_>>(), docs);
        let out = tempfile::tempdir().unwrap();
        let dest = tempfile::tempdir().unwrap();
        Store::restore_backup(&s.backup(out.path()).unwrap(), dest.path()).unwrap();
        let copy = Store::open(dest.path()).unwrap().snapshot().unwrap();
        assert_eq!(snap, copy);
        copy.hydrate().unwrap()
    });
}

#[test]
fn deleted_copy_and_missing_edge() -> anyhow::Result<()> {
    use libraline_core::graph::{Graph, Target};
    use std::fs;
    let fixture: serde_json::Value = serde_json::from_str(include_str!(
        "../../../tests/fixtures/work-note/deleted.json"
    ))?;
    let dir = tempfile::tempdir()?;
    let out = tempfile::tempdir()?;
    let dest = tempfile::tempdir()?;
    let store = Store::create(dir.path())?;
    let (mut a, b) = support::fixture();
    let q = a.blocks[6].id;
    let p = a.blocks[4].id;
    let target = Target::row(a.id, q);
    let link = Target::row(b.id, b.blocks[0].id);
    for d in [&a, &b] {
        store
            .submit(Request::new(store.identity(), None, d.clone())?)?
            .recv_blocking()??;
    }
    a.blocks.remove(6);
    a.revision = 4;
    a.title.push_str(" v2");
    store
        .submit(Request::new(store.identity(), Some(1), a.clone())?)?
        .recv_blocking()??;
    let file = store.export_markdown(b.id, out.path())?;
    let md = fs::read_to_string(&file)?;
    for (key, expected) in [("markdownMustContain", true), ("markdownMustOmit", false)] {
        for v in fixture[key].as_array().unwrap() {
            assert_eq!(md.contains(v.as_str().unwrap()), expected, "{md}");
        }
    }
    fs::write(&file, "keep")?;
    assert!(store.export_markdown(b.id, out.path()).is_err());
    assert_eq!(fs::read_to_string(&file)?, "keep");
    assert_eq!(fs::read_dir(out.path())?.count(), 1);
    Store::restore_backup(&store.backup(out.path())?, dest.path())?;
    let copy = Store::open(dest.path())?;
    let snap = copy.snapshot()?;
    assert_eq!(snap, store.snapshot()?);
    assert_eq!(snap.owners[&q], a.id);
    let g = Graph::new(snap.docs.values());
    assert!(!g.exists(target));
    assert_eq!(g.backlinks(target), [link].into());
    assert!(g.backlinks(Target::row(a.id, p)).is_empty());
    assert_eq!(
        g.search("只显示摘要")
            .iter()
            .map(|h| h.target)
            .collect::<Vec<_>>(),
        [Target::row(a.id, p)]
    );
    assert_eq!(
        fs::read_to_string(copy.export_markdown(b.id, dir.path())?)?,
        md
    );
    Ok(())
}

#[test]
fn rich_copy_with_unlabelled_link() -> anyhow::Result<()> {
    use base64::{Engine, engine::general_purpose::STANDARD};
    use libraline_core::{Body, Marks, Span, Style};
    use std::{fs, sync::Arc};
    let sample: serde_json::Value =
        serde_json::from_str(include_str!("../../../tests/fixtures/work-note/rich.json"))?;
    let key = sample["pixel"]["sha256"].as_str().unwrap();
    let pixel = STANDARD.decode(sample["pixel"]["png"].as_str().unwrap())?;
    let dir = tempfile::tempdir()?;
    let out = tempfile::tempdir()?;
    let dest = tempfile::tempdir()?;
    let s = Store::create(dir.path())?;
    let (a, mut b) = support::fixture();
    s.submit(Request::new(s.identity(), None, a.clone())?)?
        .recv_blocking()??;
    let c = &mut Arc::make_mut(&mut b.blocks[0]).content;
    c.style = Style::H2;
    c.body = Body(vec![
        Span::Text(
            "中文🧭格式".into(),
            Marks {
                bold: true,
                italic: true,
                highlight: true,
                strike: true,
                ..Default::default()
            },
        ),
        Span::Break,
        Span::Text("é👨‍👩‍👧‍👦".into(), Marks::default()),
        Span::Text(
            "**raw**".into(),
            Marks {
                code: true,
                ..Default::default()
            },
        ),
        Span::Text(
            "说明".into(),
            Marks {
                href: Some("https://example.invalid/api".into()),
                ..Default::default()
            },
        ),
        Span::Formula("x^2".into()),
        Span::Image {
            asset: key.into(),
            alt: "蓝点".into(),
        },
        Span::Reference {
            document: a.id,
            block: a.blocks[6].id,
            label: String::new(),
        },
        Span::Page {
            document: a.id,
            label: String::new(),
        },
        Span::Image {
            asset: String::new(),
            alt: "离线".into(),
        },
    ]);
    let mut req = Request::new(s.identity(), None, b.clone())?;
    req.images.insert(key.into(), pixel.clone());
    s.submit(req)?.recv_blocking()??;
    Store::restore_backup(&s.backup(out.path())?, dest.path())?;
    let copy = Store::open(dest.path())?;
    assert_eq!(s.snapshot()?, copy.snapshot()?);
    let file = copy.export_markdown(b.id, out.path())?;
    let md = fs::read_to_string(&file)?;
    for expected in [
        "- ## 【高亮：~~***中文🧭格式***~~】",
        "é👨‍👩‍👧‍👦",
        "**raw**",
        "[说明](<https://example.invalid/api>)",
        "x^2",
        "![蓝点](images/",
        "图片缺失",
        "Q00000000001",
        "A00000000001",
    ] {
        assert!(md.contains(expected), "{md}");
    }
    for omitted in ["只显示摘要", "接口调整", "失效"] {
        assert!(!md.contains(omitted), "{md}");
    }
    assert_eq!(
        fs::read(file.parent().unwrap().join(format!("images/{key}.png")))?,
        pixel
    );
    Ok(())
}
