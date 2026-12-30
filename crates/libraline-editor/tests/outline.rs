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
        ("👨‍👩‍👧‍👦e", "👨‍👩‍👧‍👦e\u{301}", 2, 2..2, "\u{301}"),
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

#[test]
fn html_ingress() {
    let (f,lost)=html::read(r#"<h2>标题</h2><ul><li><input type="checkbox" checked><b>甲</b><ul><li><i>乙</i></li></ul></li><li>丙</li></ul><pre><code>  a
	b  </code></pre><p><code>  raw  </code><a href="https://example.invalid">标签</a></p>"#).unwrap();
    assert!(!lost);
    assert_eq!(
        f.rows
            .iter()
            .map(|(_, d, c)| (*d, c.body.plain()))
            .collect::<Vec<_>>(),
        [
            (0, "标题"),
            (0, "甲"),
            (1, "乙"),
            (0, "丙"),
            (0, "  a\n\tb  "),
            (0, "  raw  标签")
        ]
        .map(|(i, t)| (i, t.to_string()))
    );
    assert_eq!(f.rows[0].2.style, Style::H2);
    assert_eq!(f.rows[1].2.kind, Kind::Task { done: true });
    assert!(f.rows[1].2.body.marks_at(0).bold);
    assert!(f.rows[2].2.body.marks_at(0).italic);
    assert!(f.rows[5].2.body.marks_at(0).code);
    assert_eq!(
        f.rows[5].2.body.marks_at(8).href.as_deref(),
        Some("https://example.invalid/")
    );
}
#[test]
fn inert_html() {
    let (f,lost)=html::read(r#"<script>ignored</script><p onmouseover="ignore()"><a href="file:///tmp/abc">本地</a><iframe src="https://example.invalid">frame</iframe><img src="https://example.invalid/a.png" alt="未下载"><style>a{}</style><foo>保留</foo></p>"#).unwrap();
    assert!(lost);
    assert_eq!(f.text(), "本地未下载保留");
    assert!(f.rows[0].2.body.marks_at(0).href.is_none());
    assert!(matches!(&f.rows[0].2.body.0[1],Span::Image{asset,..} if asset.is_empty()));
    for url in [
        "file:///x",
        "javascript:void(0)",
        "data:text/plain,x",
        "ftp://example.org",
        "//host/x",
        "mailto:a@b",
    ] {
        assert_eq!(html::web_url(url), None)
    }
    assert!(html::read("<script>ignored</script>").is_err());
}

#[test]
fn inline_code_ingress() {
    let (forest,_)=html::read("<p><strong><code style='font-style:italic'><b>x</b><i>y</i><a href='https://example.invalid'>z</a>\n\t  b<br> </code></strong></p><code>   </code>").unwrap();
    let bodies = forest.rows.iter().map(|r| &r.2.body);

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
}

#[test]
fn html_spaces() {
    let (forest,_)=html::read("<p><b>Hello</b>\n<i>world</i></p><ul><li data-checked='true'> <p>甲</p><ul><li>乙</li></ul></li></ul>").unwrap();
    let rows = forest.rows.iter().map(|r| (r.1, &r.2)).collect::<Vec<_>>();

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
}
