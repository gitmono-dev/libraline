use libraline_core::*;
use serde_json::Value;
mod support;
#[test]
fn ll01_trace_matches_both_panes() {
    support::trace(|docs| {
        let bytes = serde_json::to_vec(&docs).unwrap();
        Workspace::restore(
            System,
            serde_json::from_slice(&bytes).unwrap(),
            Default::default(),
        )
        .unwrap()
    });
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
