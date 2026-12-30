use gpui_rich::model::{
    block::{BlockId, BlockKind, BlockNode, ContainerTarget, Document},
    inline::InlineContent,
    selection::{Affinity, DocPos, DocumentSelection, PathSegment},
    transaction::{Step, Transaction},
};
use libraline_editor_spike::{Editor, Reject, byte_gap, encode_id, generate_id, valid_id};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::HashMap;

const IDS: &str = include_str!("../../../tests/fixtures/work-note/block-id.json");
const TRACE: &str = include_str!("../../../tests/fixtures/work-note/trace.json");
const A: &str = include_str!("../../../tests/fixtures/work-note/A.md");
const B: &str = include_str!("../../../tests/fixtures/work-note/B.md");

#[test]
fn megaui_vectors() {
    let v: Value = serde_json::from_str(IDS).unwrap();
    assert_eq!(
        encode_id(serde_json::from_value(v["inputBytes"].clone()).unwrap()),
        v["expected"]
    );
    for (key, ok) in [("accept", true), ("reject", false)] {
        for item in v[key].as_array().unwrap() {
            assert_eq!(item.as_str().is_some_and(valid_id), ok, "{item}");
        }
    }
    assert!(valid_id(&generate_id().unwrap()));
}

// Only the outline/identity slice. No renderer IDs or selection in the disk representation.
#[derive(Serialize, Deserialize, Debug, PartialEq)]
struct Row {
    uid: String,
    text: String,
    children: Vec<Row>,
}
#[derive(Serialize, Deserialize, Debug, PartialEq)]
struct Snapshot {
    title: String,
    revision: u64,
    rows: Vec<Row>,
    target: String,
}

fn load_outline(ids: &HashMap<String, String>) -> Snapshot {
    let mut lines = A.lines();
    let title = lines.next().unwrap().trim_start_matches("# ").to_owned();
    let mut rows: Vec<Row> = vec![];
    for line in lines.filter(|l| !l.is_empty()) {
        let body = line.trim_start().strip_prefix("- ").unwrap();
        let (alias, text) = if let Some(link) = body.strip_prefix("<a id=\"") {
            link.split_once("\"></a>").unwrap()
        } else {
            let (text, comment) = body.split_once(" <!-- ").unwrap();
            (comment.strip_suffix(" -->").unwrap(), text)
        };
        let row = Row {
            uid: ids[alias].clone(),
            text: text.to_owned(),
            children: vec![],
        };
        if line.starts_with("    ") {
            rows.last_mut().unwrap().children.push(row)
        } else {
            rows.push(row)
        }
    }
    let link = B.split_once("A.md#").unwrap().1.split_once(')').unwrap().0;
    Snapshot {
        title,
        rows,
        revision: 1,
        target: ids[link].clone(),
    }
}

// For this two-level probe each parent is a container whose first child holds its own text.
struct View {
    editor: Editor,
    mapping: HashMap<String, BlockId>,
    target: String,
}
fn text(n: &BlockNode) -> &str {
    &n.kind().inline_content().unwrap().text
}

impl View {
    fn project(s: Snapshot, skip: usize) -> Self {
        let mut doc = Document::new();
        for _ in 0..skip {
            doc.alloc_block_id();
        }
        doc.add_heading(1, InlineContent::plain(&s.title));
        let mut mapping = HashMap::new();
        for row in s.rows {
            let id = if row.children.is_empty() {
                doc.add_paragraph(InlineContent::plain(&row.text), Default::default())
            } else {
                let mut children = vec![];
                for (uid, body) in std::iter::once((None, row.text))
                    .chain(row.children.into_iter().map(|r| (Some(r.uid), r.text)))
                {
                    let id = doc.alloc_block_id();
                    if let Some(uid) = uid {
                        assert!(mapping.insert(uid, id).is_none());
                    }
                    children.push(BlockNode::new(
                        id,
                        BlockKind::paragraph(InlineContent::plain(&body)),
                        Default::default(),
                    ));
                }
                doc.add_blockquote(children)
            };
            assert!(mapping.insert(row.uid, id).is_none());
        }
        Self {
            editor: Editor::new(doc, s.revision, None),
            mapping,
            target: s.target,
        }
    }

    fn uid(&self, n: &BlockNode) -> String {
        self.mapping
            .iter()
            .find(|(_, id)| **id == n.id())
            .unwrap()
            .0
            .clone()
    }

    fn snapshot(&self) -> Snapshot {
        let blocks = self.editor.document.blocks();
        let rows = blocks[1..]
            .iter()
            .map(|n| {
                let (body, children) = match n.kind().children() {
                    None => (n, &[][..]),
                    Some(kids) => (&kids[0], &kids[1..]),
                };
                Row {
                    uid: self.uid(n),
                    text: text(body).to_owned(),
                    children: children
                        .iter()
                        .map(|c| Row {
                            uid: self.uid(c),
                            text: text(c).to_owned(),
                            children: vec![],
                        })
                        .collect(),
                }
            })
            .collect();
        Snapshot {
            title: text(&blocks[0]).to_owned(),
            revision: self.editor.revision,
            rows,
            target: self.target.clone(),
        }
    }

    fn caret(&self, parent: &str, uid: &str, gap: usize) -> DocumentSelection {
        let id = self.mapping[uid];
        let n = self.editor.document.find_block(id).unwrap();
        let leaf = n.kind().children().map_or(n, |kids| &kids[0]);
        let offset = byte_gap(text(leaf), gap).unwrap();
        let mut pos = DocPos::top_level(self.mapping[parent], offset);
        if leaf.id() != self.mapping[parent] {
            pos.path.push(PathSegment::Block(leaf.id()));
        }
        DocumentSelection::caret(pos, Affinity::Downstream)
    }
}

#[test]
fn two_notes_survive_reparent_delete_history_and_remount() {
    let trace: Value = serde_json::from_str(TRACE).unwrap();
    let ids: HashMap<String, String> =
        serde_json::from_value(serde_json::from_str::<Value>(IDS).unwrap()["aliases"].clone())
            .unwrap();
    let alias = |uid: &str| ids.iter().find(|(_, id)| *id == uid).unwrap().0.clone();
    let mut view = View::project(load_outline(&ids), 0);
    let q = &ids["Q"];
    let u = &ids["U"];
    let t = &ids["T"];
    view.editor.selection = Some(view.caret(u, q, 2));
    for expected in trace["steps"].as_array().unwrap() {
        let before = view.editor.selection.clone();
        let rev = view.editor.revision;
        let to = |uid: &str| ContainerTarget::Container(view.mapping[uid]);
        let qid = view.mapping[q];
        let op = expected["op"].as_str().unwrap();
        match op {
            "open" => {}
            "rename" => {
                let id = view.editor.document.blocks()[0].id();
                let kind = BlockKind::heading(1, false, InlineContent::plain("接口调整 v2"));
                view.editor
                    .edit(rev, |_| {
                        Transaction::new(vec![Step::SetBlockKind { block_id: id, kind }])
                            .with_selections(before.clone(), before)
                    })
                    .unwrap();
            }
            "move" => {
                let block = view.editor.document.find_block(qid).unwrap().clone();
                let steps = vec![
                    Step::RemoveBlockIn {
                        target: to(u),
                        index: 1,
                    },
                    Step::InsertBlockIn {
                        target: to(t),
                        index: 2,
                        block,
                    },
                ];
                let after = view.caret(t, q, 2);
                view.editor
                    .edit(rev, |_| {
                        Transaction::new(steps).with_selections(before, Some(after))
                    })
                    .unwrap();
            }
            "stale" => {
                let stale = trace["stale"]["expectedRevision"].as_u64().unwrap();
                let old = view.snapshot();
                assert_eq!(
                    view.editor
                        .edit(stale, |_| panic!("stale batch reached editor")),
                    Err(Reject::Stale)
                );
                assert_eq!(view.snapshot(), old);
                assert_eq!(view.editor.selection, before);
            }
            "delete" => {
                let after = view.caret(u, u, 0);
                let step = Step::RemoveBlockIn {
                    target: to(t),
                    index: 2,
                };
                view.editor
                    .edit(rev, |_| {
                        Transaction::new(vec![step]).with_selections(before, Some(after))
                    })
                    .unwrap();
            }
            "redo" | "undo" => view.editor.history_step(op == "redo").unwrap(),
            "reopen" => {
                let saved = view.snapshot();
                let bytes = serde_json::to_vec(&saved).unwrap();
                view = View::project(serde_json::from_slice(&bytes).unwrap(), 37);
                assert_ne!(view.mapping[q], qid);
                assert_eq!(view.snapshot(), saved);
            }
            _ => panic!("unexpected {op}"),
        }
        let s = view.snapshot();
        let tree = s
            .rows
            .iter()
            .map(|r| {
                let name = alias(&r.uid);
                if r.children.is_empty() {
                    name
                } else {
                    format!(
                        "{}({})",
                        name,
                        r.children
                            .iter()
                            .map(|c| alias(&c.uid))
                            .collect::<Vec<_>>()
                            .join(",")
                    )
                }
            })
            .collect::<Vec<_>>()
            .join(",");
        assert_eq!(tree, expected["tree"], "{op}");
        assert_eq!(s.title, expected["title"]);
        assert_eq!(s.revision, expected["rev"]);
        assert_eq!(s.target, *q);
        let dest = view
            .editor
            .document
            .find_block(view.mapping[&s.target])
            .map(|n| alias(&view.uid(n)));
        assert_eq!(json!(dest), expected["jump"]);
        assert_ne!(json!(dest), trace["negative"]["jump"]);
        let hits = s
            .rows
            .iter()
            .flat_map(|r| r.children.iter())
            .filter(|r| r.text == trace["query"])
            .map(|r| alias(&r.uid))
            .collect::<Vec<_>>();
        assert_eq!(json!(hits), expected["hits"]);
        let want = expected["caret"].as_array().map(|pair| {
            let uid = &ids[pair[0].as_str().unwrap()];
            let parent = if uid == q && s.revision > 2 { t } else { u };
            view.caret(parent, uid, pair[1].as_u64().unwrap() as usize)
        });
        assert_eq!(view.editor.selection, want, "{op}");
    }
}
