use libraline_core::*;
use serde_json::{Value, json};
use std::sync::Arc;
fn id(c: char) -> Id {
    format!("{c}00000000001").parse().unwrap()
}
fn row(c: char, depth: usize, kind: Kind, body: Body) -> Arc<Block> {
    Arc::new(Block {
        id: id(c),
        depth,
        content: Content {
            kind,
            body,
            style: if c == 'H' { Style::H2 } else { Style::Body },
        },
    })
}
#[test]
fn ll01_trace_matches_both_panes() {
    use Kind::*;
    let a = Document {
        id: id('A'),
        title: "接口调整".into(),
        revision: 1,
        blocks: vec![
            row('H', 0, Paragraph, "展示约束".into()),
            row('R', 1, Paragraph, "仅返回脱敏摘要".into()),
            row('C', 1, Paragraph, "调用接口说明".into()),
            row('T', 0, Task { done: false }, "核查 API".into()),
            row('P', 1, Proposal, "只显示摘要".into()),
            row('U', 0, Paragraph, "客户端".into()),
            row('Q', 1, Proposal, "只显示摘要".into()),
            row('D', 0, Decision, "遵循当前展示约束".into()),
            row(
                'S',
                0,
                Source {
                    category: "ADR".into(),
                    label: "17".into(),
                    locator: "§2".into(),
                },
                Body::default(),
            ),
        ],
    };
    let b = Document {
        id: id('B'),
        title: "客户端改动".into(),
        revision: 1,
        blocks: vec![
            row(
                'L',
                0,
                Paragraph,
                Body(vec![Span::Reference {
                    document: a.id,
                    block: id('Q'),
                    label: "提案".into(),
                }]),
            ),
            row(
                'M',
                0,
                Paragraph,
                Body(vec![Span::Page {
                    document: a.id,
                    label: "接口调整".into(),
                }]),
            ),
        ],
    };
    let trace: Value =
        serde_json::from_str(include_str!("../../../tests/fixtures/work-note/trace.json")).unwrap();
    let mut w = Workspace::restore(System, vec![a, b], Default::default()).unwrap();
    let mut left = w.open(id('A')).unwrap();
    let mut right = w.open(id('A')).unwrap();
    let q = id('Q');
    let p = id('P');
    w.update_view(
        left,
        1,
        Some(Selection::caret(Point::new(q, 2))),
        Some(q),
        Default::default(),
    )
    .unwrap();
    for step in trace["steps"].as_array().unwrap() {
        let rev = w.session(left).unwrap().doc().revision;
        match step["op"].as_str().unwrap() {
            "open" => {}
            "rename" => {
                w.edit(left, rev, vec![Edit::Rename("接口调整 v2".into())])
                    .unwrap();
            }
            "move" => {
                w.edit(
                    left,
                    rev,
                    vec![Edit::Move(
                        q,
                        Slot {
                            parent: Some(id('T')),
                            index: 1,
                        },
                    )],
                )
                .unwrap();
            }
            "stale" => assert_eq!(
                w.edit(
                    left,
                    2,
                    vec![Edit::Replace(q, 0..5, "旧摘要".into()), Edit::Delete(p)]
                ),
                Err(Error::Stale)
            ),
            "delete" => {
                w.edit(left, rev, vec![Edit::Delete(q)]).unwrap();
            }
            "undo" | "redo" => {
                w.history_step(right, rev, step["op"] == "undo").unwrap();
            }
            "reopen" => {
                let bytes = serde_json::to_vec(&w.documents().collect::<Vec<_>>()).unwrap();
                w = Workspace::restore(
                    System,
                    serde_json::from_slice(&bytes).unwrap(),
                    Default::default(),
                )
                .unwrap();
                left = w.open(id('A')).unwrap();
                right = w.open(id('A')).unwrap();
                assert_eq!(w.session(left).unwrap().history(), (0, 0));
                assert!(!w.session(left).unwrap().dirty());
            }
            _ => panic!("unexpected fixture step"),
        }
        let s = w.session(left).unwrap();
        let doc = s.doc();
        assert_eq!(doc, w.session(right).unwrap().doc());
        assert_eq!(doc.revision, step["rev"]);
        assert_eq!(doc.title, step["title"]);
        let name = |i: Id| i.as_str()[..1].to_owned();
        let tree = doc
            .blocks
            .iter()
            .filter(|b| b.depth == 0)
            .map(|b| {
                let children = doc.blocks[doc.subtree(b.id).unwrap()]
                    .iter()
                    .skip(1)
                    .map(|k| name(k.id))
                    .collect::<Vec<_>>();
                if children.is_empty() {
                    name(b.id)
                } else {
                    format!(
                        "{}({})",
                        b.id.as_str().get(..1).unwrap(),
                        children.join(",")
                    )
                }
            })
            .collect::<Vec<_>>()
            .join(",");
        assert_eq!(tree, step["tree"]);
        if !step["caret"].is_null() {
            let pos = s.view(left).unwrap().selection.unwrap().focus;
            assert_eq!(json!([name(pos.block), pos.gap]), step["caret"]);
        }
        let source = w.documents().find(|d| d.id == id('B')).unwrap();
        let Span::Reference {
            document, block, ..
        } = source.blocks[0].content.body.0[0]
        else {
            panic!()
        };
        assert_eq!(document, doc.id);
        assert_ne!(block, p);
        assert_eq!(
            json!(doc.block(block).ok().map(|r| name(r.id))),
            step["jump"]
        );
        let hits = doc
            .blocks
            .iter()
            .filter(|b| b.content.body.plain() == "只显示摘要")
            .map(|b| name(b.id))
            .collect::<Vec<_>>();
        assert_eq!(json!(hits), step["hits"]);
    }
}
#[test]
fn rich_payloads_split_join_and_full_undo_redo() {
    let fixture: Value =
        serde_json::from_str(include_str!("../../../tests/fixtures/work-note/rich.json")).unwrap();
    let mut w = Workspace::default();
    let d = w.create("A").unwrap();
    let v = w.open(d).unwrap();
    let mark = Marks {
        bold: true,
        italic: true,
        highlight: true,
        strike: true,
        ..Default::default()
    };
    let body = Body(vec![
        Span::Text("中文🧭格式".into(), mark.clone()),
        Span::Break,
        Span::Text("e".into(), Default::default()),
        Span::Text("\u{301}👨‍👩‍👧‍👦".into(), Default::default()),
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
            asset: fixture["pixel"]["sha256"].as_str().unwrap().into(),
            alt: "蓝点".into(),
        },
        Span::Page {
            document: d,
            label: "A".into(),
        },
    ]);
    let code = Content {
        style: Style::Code {
            language: "text".into(),
        },
        body: fixture["codeBlock"].as_str().unwrap().into(),
        ..Default::default()
    };
    w.edit(
        v,
        0,
        vec![
            Edit::Insert(
                Slot::default(),
                Content {
                    body,
                    style: Style::H2,
                    ..Default::default()
                },
            ),
            Edit::Insert(
                Slot {
                    parent: None,
                    index: 1,
                },
                code,
            ),
        ],
    )
    .unwrap();
    let first = w.session(v).unwrap().doc().blocks[0].clone();
    assert_eq!(first.content.body.len(), 20);
    assert_eq!(first.content.body.slice(6..8).unwrap().plain(), "é👨‍👩‍👧‍👦");
    w.edit(v, 1, vec![Edit::Split(Point::new(first.id, 2))])
        .unwrap();
    let right = &w.session(v).unwrap().doc().blocks[1];
    let id = right.id;
    assert_eq!(right.content.style, Style::H2);
    assert_eq!(right.content.body.0[0], Span::Text("🧭格式".into(), mark));
    w.edit(v, 2, vec![Edit::Merge(id)]).unwrap();
    let result = w.session(v).unwrap().doc().blocks.clone();
    assert_eq!(result[0], first);
    assert_eq!(result[1].content.body.plain(), fixture["codeBlock"]);
    for rev in 3..6 {
        w.history_step(v, rev, true).unwrap();
    }
    assert!(w.session(v).unwrap().doc().blocks.is_empty());
    for rev in 6..9 {
        w.history_step(v, rev, false).unwrap();
    }
    assert_eq!(w.session(v).unwrap().doc().blocks, result);
    assert!(w.issued().contains(&id));
}
