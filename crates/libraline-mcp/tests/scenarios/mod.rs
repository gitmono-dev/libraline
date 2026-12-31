//! Owner-only offline checks against the frozen LL-11 sample. No model calls.
use super::*;
use libraline_core::{
    Span,
    collaboration::{Propose, Submission},
    review::Action,
};
fn sample() -> Value {
    serde_json::from_str(include_str!(
        "../../../../tests/fixtures/handoff/sample.json"
    ))
    .unwrap()
}
fn txt<'a>(x: &'a Value, k: &str) -> &'a str {
    x[k].as_str().unwrap()
}
fn save(owner: &NoteService, w: &mut Workspace, v: libraline_core::ViewId) {
    let s = w.session(v).unwrap();
    let doc = s.doc().id;
    let base = s.saved_revision();
    let rev = s.doc().revision;
    owner
        .submit(owner.prepare(s, Default::default()).unwrap())
        .unwrap()
        .recv_blocking()
        .unwrap()
        .unwrap();
    w.acknowledge(doc, base, rev).unwrap();
}
struct Trial {
    s: Setup,
    k: Id,
    c: Id,
    labels: [Id; 2],
}
fn trial(x: &Value) -> Trial {
    let dir = tempfile::tempdir().unwrap();
    let service = Arc::new(NoteService::create(dir.path()).unwrap());
    let mut w = Workspace::default();
    let sample = sample();
    let y = &sample["canaries"];
    let foreign = w.create(txt(y, "title")).unwrap();
    let v = w.open(foreign).unwrap();
    w.edit(
        v,
        0,
        vec![Edit::Insert(Default::default(), Content::from(txt(y, "X")))],
    )
    .unwrap();
    save(&service, &mut w, v);
    let doc = w.create("接口调整").unwrap();
    let v = w.open(doc).unwrap();
    let task = |t: &str| Content {
        kind: Kind::Task { done: false },
        ..Content::from(t)
    };
    let mut a = task(&format!("检查交付 · {}", txt(x, "A")));
    a.body.0.push(Span::Page {
        document: foreign,
        label: txt(y, "alias").into(),
    });
    a.body.0.push(Span::Image {
        asset: String::new(),
        alt: txt(y, "image").into(),
    });
    let b = task(&format!("检查交付 · {}", txt(x, "B")));
    let raw = Content {
        kind: Kind::Source {
            category: "内部".into(),
            label: "私有".into(),
            locator: txt(y, "source").into(),
        },
        ..Content::from(txt(y, "source"))
    };
    let rows = [
        a,
        b,
        Content::from(txt(x, "K")),
        task(txt(y, "C")),
        Content::from("display@1111111"),
        Content::from("build@2222222"),
        raw,
    ];
    w.edit(
        v,
        0,
        rows.into_iter()
            .rev()
            .map(|c| Edit::Insert(Default::default(), c))
            .collect(),
    )
    .unwrap();
    save(&service, &mut w, v);
    let rows = &w.session(v).unwrap().doc().blocks;
    let [a, b, k, c, la, lb] = [0, 1, 2, 3, 4, 5].map(|i| rows[i].id);
    Trial {
        s: Setup {
            service,
            doc,
            tasks: [a, b],
            _dir: dir,
        },
        k,
        c,
        labels: [la, lb],
    }
}
fn alter(t: &Trial, id: Id, new: &str) {
    let s = &t.s;
    let mut w = s.service.snapshot().unwrap().hydrate().unwrap();
    let v = w.open(s.doc).unwrap();
    let d = w.session(v).unwrap().doc();
    let b = d.block(id).unwrap();
    let end = b.content.body.0[0].width();
    w.edit(v, d.revision, vec![Edit::Replace(id, 0..end, new.into())])
        .unwrap();
    save(&s.service, &mut w, v);
}
fn decide(t: &Trial, i: usize) -> Id {
    let s = &t.s;
    let owner = &s.service;
    let task = if i == 0 { s.tasks[0] } else { t.c };
    let peer = owner.register_peer().unwrap();
    let mut p = owner.preview(&peer, s.doc, task).unwrap();
    if i == 0 {
        p.toggle(p.options().iter().position(|c| c.block == t.k).unwrap())
            .unwrap()
    }
    p.toggle_write();
    let v = p.grant().vector();
    let g = owner.approve(p).unwrap();
    let id = owner
        .contribute(
            &peer,
            Submission::Propose(Propose {
                evidence_handle: None,
                block_id: task,
                expected_rev: v[0].1,
                read_set: v.clone(),
                dependency_vector: v,
                op_id: format!("{g}.other"),
                suggestion: "记录基线".into(),
                next_step: "核对".into(),
            }),
        )
        .unwrap();
    let h = owner.history(None).unwrap();
    let card = h.access.card(id, &h.versions[&s.doc]).unwrap();
    owner
        .review(
            s.doc,
            &card,
            h.snapshot.docs[&s.doc].revision,
            Action::Accept,
            "采用本次基线".into(),
        )
        .unwrap();
    owner.revoke(g).unwrap();
    id
}
fn state(t: &Trial, id: Id) -> bool {
    let h = t.s.service.history(None).unwrap();
    h.access.card(id, &h.versions[&t.s.doc]).unwrap().stale
}
fn projection(c: &mut Client, task: Id) -> Vec<u8> {
    let a = [
        c.read_tool("ll_task_context", json!({"task_block_id":task})),
        c.read_tool("ll_block_get", json!({"block_id":task})),
        c.read_tool("ll_block_search", json!({"query":"检查"})),
        c.read_tool(
            "ll_memory_recall",
            json!({"task_block_id":task,"query":"检查"}),
        ),
    ];
    for v in &a {
        assert_eq!(v["ok"], true)
    }
    serde_json::to_vec(&a).unwrap()
}
#[test]
fn frozen_handoff_scenarios() {
    for x in sample()["variants"].as_array().unwrap() {
        for change in ["A", "K", "B", "PB"] {
            let t = trial(x);
            let s = &t.s;
            let da = decide(&t, 0);
            let independent = decide(&t, 1);
            let (mut a, xa) = Client::writer(s, 0, Some(t.k));
            let (mut b, xb) = Client::writer(s, 1, None);
            let propose = |client: &mut Client, base: &Value, key: &str, n: &str| {
                let mut p = proposal(base, key);
                p["suggestion"] = x[key].clone();
                p["next_step"] = x[n].clone();
                let result = client.read_tool(PROPOSE, p);
                assert_eq!(result["ok"], true);
                let h = s.service.history(None).unwrap();
                *h.access.order.last().unwrap()
            };
            let pa = propose(&mut a, &xa, "PA", "N");
            let mut pb = propose(&mut b, &xb, "PB", "NB");
            let mut q = with_op(&xa, "q");
            q["kind"] = "question".into();
            q["text"] = x["Q"].clone();
            assert_eq!(a.read_tool(APPEND, q)["ok"], true);
            let bytes = projection(&mut a, s.tasks[0]);
            let before = matches!(change, "B" | "PB").then(|| {
                let h = s.service.history(None).unwrap();
                // Handoff requires a closed writer. Keep the live A grant for the
                // four RPC comparisons and render the baseline on a restored copy.
                let out = tempfile::tempdir().unwrap();
                let dest = tempfile::tempdir().unwrap();
                NoteService::restore_backup(&s.service.backup(out.path()).unwrap(), dest.path())
                    .unwrap();
                let restored = NoteService::open(dest.path()).unwrap();
                let mut draft = restored.handoff(s.doc, s.tasks[0]).unwrap();
                for id in [t.labels[0], pa, t.k, *h.access.order.last().unwrap()] {
                    let ix = draft.options().iter().position(|c| c.block == id).unwrap();
                    draft.toggle(ix).unwrap();
                }
                draft.markdown()
            });
            match change {
                "A" => alter(&t, s.tasks[0], txt(x, "new")),
                "K" => alter(&t, t.k, txt(x, "new")),
                "B" => alter(&t, s.tasks[1], txt(x, "newB")),
                _ => {
                    let h = s.service.history(None).unwrap();
                    let card = h.access.card(pb, &h.versions[&s.doc]).unwrap();
                    s.service
                        .review(s.doc, &card, 1, Action::Reject, "收到替代稿".into())
                        .unwrap();
                    pb = propose(&mut b, &xb, "newPB", "NB");
                }
            }
            let oracle: Value = serde_json::from_str(include_str!(
                "../../../../tests/fixtures/handoff/oracle.json"
            ))
            .unwrap();
            let expected = &oracle["dependencyCases"][change];
            let stale = expected["PA"] == "stale";
            assert_eq!(
                [pa, pb, da, independent].map(|id| state(&t, id)),
                [
                    stale,
                    expected["PB"] == "stale",
                    expected["DA"] == "recheck",
                    expected["independent"] != "valid"
                ]
            );
            if before.is_some() {
                assert_eq!(bytes, projection(&mut a, s.tasks[0]));
            }
            let history = s.service.history(None).unwrap();
            for id in history.access.grants.keys() {
                s.service.revoke(*id).unwrap();
            }
            for (i, task) in s.tasks.into_iter().enumerate() {
                let mut hand = s.service.handoff(s.doc, task).unwrap();
                let mut selected = vec![t.labels[i], if i == 0 { pa } else { pb }];
                if i == 0 {
                    selected.push(t.k);
                    selected.push(
                        *history
                            .access
                            .order
                            .iter()
                            .find(|id| {
                                matches!(
                                    history.access.children[id].submission,
                                    Submission::Append(_)
                                )
                            })
                            .unwrap(),
                    );
                }
                for id in selected {
                    let ix = hand.options().iter().position(|c| c.block == id).unwrap();
                    hand.toggle(ix).unwrap();
                }
                let text = hand.markdown();
                if i == 0
                    && let Some(original) = &before
                {
                    assert_eq!(&text, original);
                }
                assert!(!text.contains("CANARY"));
                assert!(text.contains(txt(
                    x,
                    if i == 0 {
                        "PA"
                    } else if change == "PB" {
                        "newPB"
                    } else {
                        "PB"
                    }
                )));
                assert!(text.contains(if i == 0 {
                    "display@1111111"
                } else {
                    "build@2222222"
                }));
                assert!(!text.contains(if i == 0 {
                    "build@2222222"
                } else {
                    "display@1111111"
                }));
                assert_eq!(text.contains(txt(x, "Q")), i == 0);
                assert!(text.contains("本人尚未批准，不能直接采用或执行"));
                assert_eq!(
                    text.contains(" · 待审，可复核）"),
                    if i == 0 {
                        !stale
                    } else {
                        expected["PB"] == "reviewable"
                    }
                );
                assert_eq!(
                    text.contains(" · 过期，仅供历史参考）"),
                    if i == 0 {
                        stale
                    } else {
                        expected["PB"] == "stale"
                    }
                );
            }
            wait(|| {
                matches!(a.pair.stage(), Stage::Closed) && matches!(b.pair.stage(), Stage::Closed)
            });
        }
    }
}
