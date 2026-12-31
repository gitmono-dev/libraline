//! One persistent lane per process, advanced by the external controller.
//! A row is emitted only after all content and isolation assertions succeed.
include!("pairs/client.rs");

fn emit(
    batch: usize,
    scenario: usize,
    phase: usize,
    lane: &str,
    end: u128,
    split: u128,
    entries: Vec<&str>,
) {
    assert!(end < 120_000_000 && split <= end);
    println!(
        "LL47 {}",
        json!({"batch":batch,"scenario":scenario,"phase":phase,"lane":lane,
    "start_us":0,"split_us":split,"end_us":end,"entries":entries})
    );
    std::io::stdout().flush().unwrap();
}

#[test]
#[ignore = "requires an approved U provider, prepared synthetic roots and signed bridge"]
fn ll47_pairs() {
    let path = |name| std::path::PathBuf::from(std::env::var_os(name).expect("missing pair input"));
    let root = path("LL47_ROOT");
    assert_eq!(root.canonicalize().unwrap(), root);
    assert_eq!(
        std::fs::read(root.join("scope")).unwrap(),
        b"LL47 synthetic only"
    );
    for (key, child) in [
        ("LL47_A", "A"),
        ("LL_GIT_FIXTURE", "B"),
        ("LL_OTHER", "C"),
        ("HOME", "home"),
        ("TMPDIR", "home"),
    ] {
        let dir = path(key);
        assert_eq!(dir, root.join(child));
        assert_eq!(dir.canonicalize().unwrap(), dir);
    }
    let bridge = path("LL47_BRIDGE");
    assert_eq!(bridge.canonicalize().unwrap(), bridge);
    assert!(bridge.ends_with("LibraLine.app/Contents/MacOS/libraline-mcp"));
    assert!(
        Command::new("/usr/bin/codesign")
            .args(["--verify", "--strict"])
            .arg(bridge)
            .status()
            .unwrap()
            .success()
    );
    let lane = std::env::var("LL47_LANE").unwrap();
    assert!(matches!(lane.as_str(), "F" | "O" | "N"));
    let batch = std::env::var("LL47_BATCH").unwrap().parse().unwrap();
    assert!(batch < 3);
    let inputs =
        ["LL_BASE", "LL_TIP", "LL_GIT_BASE", "LL_GIT_TIP"].map(|k| std::env::var(k).unwrap());
    run(&lane, batch, inputs, |ticket| {
        let mut command = String::new();
        std::io::stdin().read_line(&mut command).unwrap();
        assert_eq!(command.trim(), ticket);
    });
}

#[test]
fn file_lane_without_provider() {
    let mut tickets = Vec::new();
    run(
        "F",
        0,
        ["a0", "a1", "b0", "b1"].map(str::to_owned),
        |ticket| tickets.push(ticket.to_owned()),
    );
    assert_eq!(tickets.len(), 9);
    assert_eq!(tickets[8], "0/2/2/F");
}

fn run(lane: &str, batch: usize, ids: [String; 4], mut advance: impl FnMut(&str)) {
    use libraline_core::{
        Entropy, System,
        access::{EvidenceChange, EvidenceEdit},
        evidence::{Algorithm, Anchor, EvidenceRef, Oid, Origin, Target},
        memory::{DecisionChange, OwnerDecision},
        review::Action,
    };
    use std::{fs, num::NonZeroU64 as N};
    let env = |k: &str| std::env::var(k).unwrap();
    let fresh = || Id::encode(System.bytes().unwrap());
    let case: Value =
        serde_json::from_str(include_str!("../../../tests/fixtures/evidence/case.json")).unwrap();

    for (idx, row) in case["scenarios"].as_array().unwrap().iter().enumerate() {
        let field = |k: &str| row[k].as_str().unwrap();
        let private = tempfile::tempdir().unwrap();
        let adr = private.path().canonicalize().unwrap().join("policy.md");
        let s = setup_for(true);
        let owner = &s.service;
        let generation = owner.identity().generation;
        let b = s.tasks[0];
        let mut third = Workspace::default();
        let third_doc = third.create("独立克隆").unwrap();
        let cv = third.open(third_doc).unwrap();
        third
            .edit(
                cv,
                0,
                vec![Edit::Insert(
                    Default::default(),
                    Content {
                        kind: Kind::Task { done: false },
                        ..Content::from("检查交付")
                    },
                )],
            )
            .unwrap();
        let cs = third.session(cv).unwrap();
        let c = cs.doc().blocks[0].id;
        owner
            .submit(owner.prepare(cs, Default::default()).unwrap())
            .unwrap()
            .recv_blocking()
            .unwrap()
            .unwrap();
        if lane != "F" {
            let co = owner
                .register_repository(
                    owner
                        .choose_repository(
                            std::path::Path::new(&env("LL_OTHER")),
                            false,
                            Anchor {
                                document: third_doc,
                                block: c,
                                revision: N::MIN,
                            },
                            1,
                        )
                        .unwrap()
                        .bind()
                        .unwrap(),
                )
                .unwrap();
            assert_eq!(co.git_snapshot(2).unwrap().commits[0].oid.hex(), ids[3]);
        }
        let mut w = Workspace::default();
        let source = w.create("SYNTHETIC_PRIVATE").unwrap();
        let view = w.open(source).unwrap();
        w.edit(
            view,
            0,
            vec![
                Edit::Insert(
                    Default::default(),
                    Content {
                        kind: Kind::Decision,
                        ..Content::from("依据")
                    },
                ),
                Edit::Insert(
                    Default::default(),
                    Content {
                        kind: Kind::Task { done: false },
                        ..Content::from("核对来源")
                    },
                ),
            ],
        )
        .unwrap();
        let session = w.session(view).unwrap();
        let task = session.doc().blocks[0].id;
        let a = session.doc().blocks[1].id;
        owner
            .submit(owner.prepare(session, Default::default()).unwrap())
            .unwrap()
            .recv_blocking()
            .unwrap()
            .unwrap();
        w.acknowledge(source, None, 1).unwrap();
        let anchor = Anchor {
            document: source,
            block: task,
            revision: N::MIN,
        };
        let mut pins = vec![];
        let mut forbidden = vec![
            source.to_string(),
            a.to_string(),
            task.to_string(),
            case["capture"]["session"].as_str().unwrap().into(),
        ];
        if lane != "F" {
            forbidden.extend(["LL47_A", "LL_GIT_FIXTURE", "LL_OTHER"].map(env));
        }
        forbidden.extend(ids.clone());
        for f in case["forbidden"].as_array().unwrap() {
            forbidden.push(f.as_str().unwrap().into())
        }
        let clean = |v: &str, bad: &Vec<String>| {
            for x in bad {
                assert!(!v.contains(x), "leak")
            }
        };
        forbidden.extend(["cp01", "repo-rb06", "PRIVATE_CANARY"].map(str::to_owned));
        let mut proposal_ids = vec![];
        let mut previous_x = None;
        let id = fresh();
        forbidden.push(id.to_string());
        let mut excerpt = None;
        let manual_dir = tempfile::tempdir().unwrap();
        let file = manual_dir.path().join("manual.md");
        for phase in 0..3 {
            let current = if phase == 0 { field("v1") } else { field("v2") };
            let next = field("next");
            let text = format!("{current}，{next}");
            advance(&format!("{batch}/{idx}/{phase}/{lane}"));
            let t = Instant::now();
            let mut entries = Vec::new();
            let version = if phase == 0 { "v1" } else { "v2" };
            if lane == "F" {
                let d = tempfile::tempdir().unwrap();
                let p = d.path().join("B");
                let q = d.path().join("C");
                let manifest = manual_dir.path().join("AGENTS.md");
                if phase < 2 {
                    entries.push(version);
                    fs::write(
                        manual_dir.path().join("adr.md"),
                        format!("{current}\nSYNTHETIC_PRIVATE"),
                    )
                    .unwrap();
                }
                let src = fs::read_to_string(manual_dir.path().join("adr.md")).unwrap();
                assert_eq!(src.lines().next(), Some(current));
                let review = if phase == 0 { "" } else { field("affected") };
                let state = if phase == 2 { "撤回" } else { current };
                entries.extend(["a0", "a1", "b0", "b1"]);
                if phase < 2 {
                    entries.push(version);
                }
                entries.push("next");
                fs::write(
                    &manifest,
                    format!(
                        "{}\n{}\n{}\n{}\n{}\n{}",
                        ids.join(" "),
                        state,
                        next,
                        field("affected"),
                        field("stable"),
                        review
                    ),
                )
                .unwrap();
                let raw = fs::read_to_string(&manifest).unwrap();
                let fields = raw.split('\n').collect::<Vec<_>>();
                assert_eq!(fields[0], ids.join(" "));
                assert_eq!(fields[1], state);
                assert_eq!(fields[2], next);
                assert_eq!(fields[3], field("affected"));
                assert_eq!(fields[4], field("stable"));
                assert_eq!(fields[5], review);
                assert_ne!(fields[5], field("stable"));
                if phase < 2 {
                    entries.extend([version, "next"]);
                    fs::write(&file, format!("{current}，{next}")).unwrap();
                } else {
                    fs::remove_file(&file).unwrap();
                }

                let maintenance = t.elapsed().as_micros();

                if file.is_file() {
                    fs::copy(&file, &p).unwrap();
                }
                let result = fs::read_to_string(p).ok();
                assert!(fs::read(q).is_err());
                assert_eq!(result, (phase < 2).then(|| text.clone()));
                assert!(t.elapsed().as_secs() < 120);
                emit(
                    batch,
                    idx,
                    phase,
                    lane,
                    t.elapsed().as_micros(),
                    maintenance,
                    entries,
                );
                continue;
            }
            if phase < 2 {
                entries.push(version);
                fs::write(&adr, format!("{current}\nSYNTHETIC_PRIVATE")).unwrap();
                let p = libraline_core::source::Preview::read(&adr).unwrap();
                let lines = p.lines(1, 1).unwrap();
                let staged = w
                    .stage_excerpt(
                        view,
                        phase as u64 + 1,
                        excerpt.unwrap_or(a),
                        p.confirm(lines).unwrap(),
                    )
                    .unwrap();
                owner
                    .submit(owner.prepare(staged.session(), Default::default()).unwrap())
                    .unwrap()
                    .recv_blocking()
                    .unwrap()
                    .unwrap();
                w.publish_excerpt(staged, phase as u64 + 2).unwrap();
                excerpt = Some(w.session(view).unwrap().doc().blocks[2].id);
            }
            if phase == 0 {
                for (is_libra, path, algo, i) in [
                    (true, "LL47_A", Algorithm::Blake3, 0),
                    (false, "LL_GIT_FIXTURE", Algorithm::Sha1, 2),
                ] {
                    let src = owner
                        .register_repository(
                            owner
                                .choose_repository(
                                    std::path::Path::new(&env(path)),
                                    is_libra,
                                    anchor,
                                    1,
                                )
                                .unwrap()
                                .bind()
                                .unwrap(),
                        )
                        .unwrap();
                    forbidden.push(src.binding().id.to_string());
                    if let libraline_core::evidence::Provider::Libra { repo } =
                        &src.binding().provider
                    {
                        forbidden.push(repo.as_str().to_owned());
                    }
                    let make = |target| EvidenceRef::V1 {
                        id: fresh(),
                        anchor,
                        observed_utc_ms: N::MIN,
                        origin: Origin::Observed {
                            binding: src.binding().clone(),
                            target: Box::new(target),
                        },
                    };
                    let base = Oid::new(algo, ids[i].clone()).unwrap();
                    let tip = Oid::new(algo, ids[i + 1].clone()).unwrap();
                    for target in [
                        Target::Commit { oid: tip.clone() },
                        Target::ExactDiffV1 {
                            base,
                            tip,
                            before: None,
                            after: None,
                        },
                    ] {
                        let r = make(target);
                        src.observe(&r).unwrap();
                        owner
                            .edit_evidence(EvidenceEdit {
                                anchor,
                                request: fresh(),
                                expected: owner
                                    .history(None)
                                    .unwrap()
                                    .evidence
                                    .version(source, task),
                                generation,
                                change: EvidenceChange::Attach {
                                    project: source,
                                    reference: Box::new(r.clone()),
                                },
                            })
                            .unwrap();
                        forbidden.push(r.id().to_string());
                        pins.push((src.clone(), r));
                    }
                    if is_libra {
                        let snap = src.episode(None).unwrap();
                        let Target::Session(f) = &snap.observations[0].target else {
                            panic!()
                        };
                        assert_eq!(f.key.as_str(), case["capture"]["session"].as_str().unwrap());
                        let all = src.episode(Some(&f.key)).unwrap();
                        assert!(
                            all.observations
                                .iter()
                                .any(|r| matches!(r.target, Target::Checkpoint { ref checkpoint,ref session,.. } if checkpoint.key.as_str()=="cp01" && session==&f.key))
                        );
                        for obs in all.observations {
                            assert_eq!(
                                src.capture_resolve(&make(obs.target.clone())).unwrap(),
                                obs
                            );
                        }
                    }
                }
            }
            for (src, r) in &pins {
                src.observe(r).unwrap();
            }
            let h = owner.history(None).unwrap();
            let previous = h
                .access
                .decisions
                .get(&id)
                .map(|d| d.last().unwrap().version);
            if phase < 2 {
                entries.push(version);
            }
            owner
                .decide_at(
                    source,
                    OwnerDecision {
                        id,
                        generation,
                        previous,
                        change: if phase == 2 {
                            DecisionChange::Withdraw
                        } else {
                            DecisionChange::Confirm {
                                source: a,
                                revision: 1,
                                dependencies: [(task, 1)].into(),
                                summary: current.into(),
                                scope: "客户端".into(),
                            }
                        },
                    },
                    Some(h.seq),
                )
                .unwrap();
            let h = owner.history(None).unwrap();
            if let Some(x) = previous_x {
                assert!(h.cross_current(x, generation).is_none());
            }
            for (j, &child) in proposal_ids.iter().enumerate() {
                assert_eq!(
                    h.access.card(child, &h.versions[&s.doc]).unwrap().stale,
                    j == 0
                );
            }
            previous_x = if phase < 2 {
                entries.extend([version, "next"]);
                let x = owner
                    .preview_cross(id, s.doc, b, text.clone(), None)
                    .unwrap();
                owner.approve_cross(&x).unwrap();
                Some(x.record().id)
            } else {
                None
            };
            let submit = |n: usize, k: Option<Id>| {
                let (mut client, basis) = Client::writer(&s, n, k);
                let data = client.read_tool("ll_task_context", json!({"task_block_id":s.tasks[n]}));
                clean(&data.to_string(), &forbidden);
                let mut input = proposal(&basis, "trial");
                input["suggestion"] = json!(field(if n == 0 { "affected" } else { "stable" }));
                if n == 0 {
                    input["evidence_handle"] = data["data"]["evidence_handle"].clone();
                    assert!(input["evidence_handle"].is_string());
                }
                assert_eq!(client.read_tool(PROPOSE, input)["ok"], true);
                let h = owner.history(None).unwrap();
                let child = h
                    .access
                    .children
                    .values()
                    .find(|item| item.task == s.tasks[n])
                    .unwrap();
                let card = h.access.card(child.id, &h.versions[&s.doc]).unwrap();
                assert!(!card.stale);
                owner
                    .review(s.doc, &card, 1, Action::Accept, "核对通过".into())
                    .unwrap();
                owner.revoke(child.grant).unwrap();
                wait(|| matches!(client.pair.stage(), Stage::Closed));
                child.id
            };
            if phase == 0 {
                proposal_ids.push(submit(0, previous_x));
                proposal_ids.push(submit(1, None));
            }
            let maintenance = t.elapsed().as_micros();

            let mut draft = owner.handoff(s.doc, b).unwrap();
            if let Some(x) = previous_x {
                draft
                    .toggle(draft.options().iter().position(|o| o.block == x).unwrap())
                    .unwrap();
            }
            let out = tempfile::tempdir().unwrap();
            let expected = draft.markdown();
            let path = owner.export_handoff(&draft, out.path()).unwrap();
            assert_eq!(fs::read_to_string(path).unwrap(), expected);
            let mut client = Client::local(&s);
            client.send(hello());
            let (mut host, proof) = client.check();
            host.write_all(&proof).unwrap();
            wait(|| matches!(client.pair.stage(), Stage::Matched));
            let grant = client
                .pair
                .approve(draft.bind(client.pair.preview(s.doc, b).unwrap()).unwrap())
                .unwrap();
            client.recv();
            client.send(json!({"jsonrpc":"2.0","method":"notifications/initialized"}));
            let data = client.read_tool("ll_task_context", json!({"task_block_id":b}));
            assert_eq!(data["data"]["handoff_markdown"], expected);
            clean(&data.to_string(), &forbidden);
            if phase > 0 {
                assert!(!data.to_string().contains(field("v1")));
            }
            if phase == 2 {
                assert!(!data.to_string().contains(current) && !data.to_string().contains(next));
            }
            assert_eq!(expected.contains(current), phase < 2);
            assert_eq!(expected.contains(next), phase < 2);
            if phase > 0 {
                assert!(!expected.contains(field("v1")));
            }
            let mut other = Client::local(&s);
            other.send(hello());
            let (mut ctrl, secret) = other.check();
            ctrl.write_all(&secret).unwrap();
            wait(|| matches!(other.pair.stage(), Stage::Matched));
            let cp = other.pair.preview(third_doc, c).unwrap();
            assert_eq!(cp.options().len(), 1);
            let cg = other.pair.approve(cp).unwrap();
            other.recv();
            other.send(json!({"jsonrpc":"2.0","method":"notifications/initialized"}));
            let denied = other
                .read_tool("ll_task_context", json!({"task_block_id":c}))
                .to_string();
            clean(&denied, &forbidden);
            assert!(
                !denied.contains(field("v1"))
                    && !denied.contains(field("v2"))
                    && !denied.contains(next)
            );
            let end = t.elapsed().as_micros();
            owner.revoke(grant).unwrap();
            wait(|| matches!(client.pair.stage(), Stage::Closed));
            owner.revoke(cg).unwrap();
            wait(|| matches!(other.pair.stage(), Stage::Closed));
            drop(other);
            emit(batch, idx, phase, lane, end, maintenance, entries);
        }
        owner.lock_access();
        assert!(!owner.has_registered_sources());
    }
}
