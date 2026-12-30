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
pub fn fixture() -> (Document, Document) {
    use Kind::*;
    let a = Document {
        id: id('A'),
        title: "接口调整".into(),
        revision: 1,
        blocks: vec![
            row('H', 0, Paragraph, "展示约束".into()),
            row(
                'R',
                1,
                Paragraph,
                Body(vec![
                    Span::Text(
                        "仅返回".into(),
                        Marks {
                            bold: true,
                            ..Default::default()
                        },
                    ),
                    Span::Text(" ".into(), Marks::default()),
                    Span::Text(
                        "脱敏摘要".into(),
                        Marks {
                            highlight: true,
                            ..Default::default()
                        },
                    ),
                ]),
            ),
            row(
                'C',
                1,
                Paragraph,
                Body(vec![
                    Span::Text("调用 ".into(), Marks::default()),
                    Span::Text(
                        "接口说明".into(),
                        Marks {
                            href: Some("https://example.invalid/api".into()),
                            ..Default::default()
                        },
                    ),
                    Span::Text(" 时使用 ".into(), Marks::default()),
                    Span::Text(
                        "summary".into(),
                        Marks {
                            code: true,
                            ..Default::default()
                        },
                    ),
                    Span::Text("。".into(), Marks::default()),
                ]),
            ),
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
                    label: "批准方案".into(),
                }]),
            ),
            row('K', 0, Task { done: true }, "检查空值".into()),
        ],
    };
    (a, b)
}
pub fn trace(reopen: impl Fn(Vec<Document>) -> Workspace) {
    use graph::{Graph, Target};
    let (a, b) = fixture();
    let mut page_only = b.clone();
    page_only.blocks[0] = row(
        'M',
        0,
        Kind::Paragraph,
        Body(vec![Span::Page {
            document: a.id,
            label: "接口调整".into(),
        }]),
    );
    let page_graph = Graph::new([&a, &page_only].into_iter());
    assert_eq!(
        page_graph.backlinks(Target::page(a.id)),
        [Target::row(b.id, id('M'))].into()
    );
    assert!(page_graph.backlinks(Target::row(a.id, id('Q'))).is_empty());
    let trace: Value = serde_json::from_str(include_str!(
        "../../../../tests/fixtures/work-note/trace.json"
    ))
    .unwrap();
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
                w = reopen(w.documents().cloned().collect());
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
        let graph = Graph::new(w.documents());
        let find = |q: &str| {
            graph
                .search(q)
                .into_iter()
                .map(|h| h.target)
                .collect::<Vec<_>>()
        };
        let actual = find(trace["query"].as_str().unwrap());
        let expected = step["hits"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| Target::row(doc.id, id(v.as_str().unwrap().chars().next().unwrap())))
            .collect::<Vec<_>>();
        assert_eq!(actual, expected);
        if expected.len() == 2 {
            assert_ne!(
                actual
                    .iter()
                    .filter(|t| t.block != Some(q))
                    .copied()
                    .collect::<Vec<_>>(),
                expected
            );
        }
        assert_eq!(find("api"), [Target::row(doc.id, id('T'))]);
        assert_eq!(find("检查空值"), [Target::row(source.id, id('K'))]);
        assert_eq!(
            source.block(id('K')).unwrap().content.kind,
            Kind::Task { done: true }
        );
        assert!(graph.backlinks(Target::row(doc.id, p)).is_empty());
        assert!(graph.backlinks(Target::page(doc.id)).is_empty());
        assert_eq!(
            graph.backlinks(Target::row(doc.id, q)),
            [Target::row(source.id, id('L'))].into()
        );
        assert_eq!(
            graph.exists(Target::row(doc.id, q)),
            !step["jump"].is_null()
        );
    }
}
