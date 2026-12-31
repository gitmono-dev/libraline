use super::*;
use libraline_core::{Content, Edit, Kind, Marks, Span, ViewId, Workspace};
use tempfile::tempdir;

fn fixture(s: &NoteService) -> Result<(Workspace, ViewId, Id, Id, Id)> {
    let mut w = Workspace::default();
    let doc = w.create("CANARY-title-43")?;
    let v = w.open(doc)?;
    let task = |name: &str| Content {
        kind: Kind::Task { done: false },
        ..Content::from(name)
    };
    w.edit(
        v,
        0,
        vec![Edit::Insert(Default::default(), task("检查交付 B"))],
    )?;
    let b = w.session(v)?.doc().blocks[0].id;
    let mut first = task("检查交付 A");
    first.body.0.extend([
        Span::Reference {
            document: doc,
            block: b,
            label: "CANARY-alias-44".into(),
        },
        Span::Formula("CANARY-image-45".into()),
        Span::Text(
            "CANARY-foreign-42".into(),
            Marks {
                href: Some("https://example.org".into()),
                ..Default::default()
            },
        ),
    ]);
    w.edit(
        v,
        1,
        vec![
            Edit::Insert(Default::default(), first),
            Edit::Insert(Default::default(), Content::from("CANARY-unrelated-41")),
        ],
    )?;
    let a = w.session(v)?.doc().blocks[1].id;
    s.submit(s.prepare(w.session(v)?, Default::default())?)?
        .recv_blocking()??;
    w.acknowledge(doc, None, 2)?;
    Ok((w, v, doc, a, b))
}

#[test]
fn pinned_scopes_time_restart_and_backup() -> Result<()> {
    let dir = tempdir()?;
    let s = NoteService::create(dir.path())?;
    s.live.lock().unwrap().clock = Some(1000);
    let (mut w, v, doc, a, b) = fixture(&s)?;
    let pa = s.register_peer()?;
    let pb = s.register_peer()?;
    let mut preview = s.preview(&pa, doc, a)?;
    preview.toggle_write();
    let approved = preview.grant().clips.clone();
    let ga = s.approve(preview)?;
    let gb = s.approve(s.preview(&pb, doc, b)?)?;
    assert!(s.preview(&pa, doc, b).is_err());
    assert_eq!(
        s.deliver(&pa, |c, write| {
            assert!(write);
            c.to_vec()
        }),
        Some(approved)
    );
    assert_eq!(s.visible(&pa, a, None).unwrap().text, "检查交付 A");
    assert_eq!(s.visible(&pb, b, None).unwrap().text, "检查交付 B");
    assert_eq!(s.visible(&pa, b, None), s.visible(&pa, fresh()?, None));
    assert!(s.visible(&pb, a, None).is_none());
    assert!(s.visible(&Peer(Arc::new(pa.actor())), a, None).is_none());
    let h = s.history(None)?;
    assert_eq!(h.note_revisions[&doc], 3);
    assert_eq!(h.snapshot.docs[&doc].revision, 2);
    let mut forged = h.access.grants[&ga].clone();
    forged.actor = fresh()?;
    forged.id = fresh()?;
    forged.write = false;
    let mut other = forged.clone();
    other.generation = fresh()?;
    assert!(s.store.record(doc, Event::Approve(other)).is_err());
    forged.clips[0].text = "CANARY-raw-46".into();
    assert!(s.store.record(doc, Event::Approve(forged)).is_err());
    let unchanged = s.history(None)?;
    assert_eq!(h.seq, unchanged.seq);
    assert_eq!(h.access.grants, unchanged.access.grants);
    assert_eq!(h.snapshot, unchanged.snapshot);
    w.edit(v, 2, vec![Edit::Replace(a, 0..0, "新".into())])?;
    assert_eq!(s.visible(&pa, a, None).unwrap().text, "检查交付 A");
    s.submit(s.prepare(w.session(v)?, Default::default())?)?
        .recv_blocking()??;
    assert!(s.visible(&pa, a, Some(2)).is_none());
    assert_eq!(s.visible(&pa, a, Some(1)).unwrap().text, "检查交付 A");
    let pc = s.register_peer()?;
    let mut next = s.preview(&pc, doc, a)?;
    let idx = next
        .options()
        .iter()
        .position(|c| c.block == a && c.revision == 1)
        .unwrap();
    next.toggle(idx)?;
    next.lifetime(10)?;
    s.approve(next)?;
    assert_eq!(s.visible(&pc, a, Some(1)).unwrap().text, "检查交付 A");
    s.live.lock().unwrap().clock = Some(1010);
    assert!(s.visible(&pc, a, None).is_none());
    s.revoke(ga)?;
    assert!(s.visible(&pa, a, None).is_none());
    assert!(s.visible(&pb, b, None).is_some());
    s.live.lock().unwrap().clock = Some(1009);
    assert!(s.visible(&pb, b, None).is_none());
    let out = tempdir()?;
    let archive = s.backup(out.path())?;
    let copy = tempdir()?;
    NoteService::restore_backup(&archive, copy.path())?;
    let restored = NoteService::open(copy.path())?;
    assert!(restored.visible(&pb, b, None).is_none());
    assert!(restored.history(None)?.access.ended.contains(&ga));
    assert!(restored.history(None)?.access.grants.contains_key(&gb));
    assert!(restored.preview(&pb, doc, b).is_err());
    drop(s);
    let s = NoteService::open(dir.path())?;
    assert!(s.history(None)?.access.ended.contains(&ga));
    assert!(s.visible(&pb, b, None).is_none());
    Ok(())
}

#[test]
fn losing_task_kind_ends_grant_even_when_undone() -> Result<()> {
    let dir = tempdir()?;
    let s = NoteService::create(dir.path())?;
    let (mut w, v, doc, a, _) = fixture(&s)?;
    let p = s.register_peer()?;
    let grant = s.approve(s.preview(&p, doc, a)?)?;
    for (revision, kind) in [(2, Kind::Paragraph), (3, Kind::Task { done: false })] {
        w.edit(v, revision, vec![Edit::SetKind(a, kind)])?;
        s.submit(s.prepare(w.session(v)?, Default::default())?)?
            .recv_blocking()??;
        w.acknowledge(doc, Some(revision), revision + 1)?;
        assert!(s.visible(&p, a, None).is_none());
        assert!(s.history(None)?.access.ended.contains(&grant));
    }
    Ok(())
}

#[cfg(unix)]
#[test]
fn crash_during_revoke() -> Result<()> {
    use std::sync::atomic::{AtomicI32, Ordering};
    if let Some(path) = std::env::var_os("LL15_CHILD") {
        let fault = Arc::new(AtomicI32::new(0));
        let s = NoteService {
            evidence_enabled: false,
            requests: Default::default(),
            notifications: Default::default(),
            store: Store::open_with_fault(Path::new(&path), fault.clone())?,
            live: Default::default(),
        };
        let (_, _, doc, a, _) = fixture(&s)?;
        let p = s.register_peer()?;
        let id = s.approve(s.preview(&p, doc, a)?)?;
        assert!(s.visible(&p, a, None).is_some());
        fault.store(28, Ordering::SeqCst);
        assert!(s.revoke(id).is_err());
        assert!(s.live.lock().unwrap().find(&p).is_none());
        assert!(s.visible(&p, a, None).is_none());
        std::process::exit(53);
    }
    let dir = tempdir()?;
    drop(NoteService::create(dir.path())?);
    let result = std::process::Command::new(std::env::current_exe()?)
        .args(["--exact", "policy::tests::crash_during_revoke"])
        .env("LL15_CHILD", dir.path())
        .status()?;
    assert_eq!(result.code(), Some(53));
    let s = NoteService::open(dir.path())?;
    let h = s.history(None)?;
    let g = h.access.grants.values().next().unwrap();
    let p = s.register_peer()?;
    assert!(s.visible(&p, g.task, None).is_none());
    let fake = Peer(Arc::new(g.actor));
    assert!(s.preview(&fake, g.document, g.task).is_err());
    s.revoke(g.id)?;
    assert!(s.history(None)?.access.ended.contains(&g.id));
    Ok(())
}

#[test]
fn hidden_run_has_no_count_or_alias() -> Result<()> {
    let dir = tempdir()?;
    let s = NoteService::create(dir.path())?;
    let mut w = Workspace::default();
    let doc = w.create("Private")?;
    let view = w.open(doc)?;
    for count in [1, 2, 7] {
        let mut c = Content {
            kind: Kind::Task { done: false },
            ..Content::from("甲")
        };
        c.body
            .0
            .extend((0..count).map(|_| Span::Formula("CANARY-image-45".into())));
        c.body.0.push(Span::Text("乙".into(), Default::default()));
        let rev = w.session(view)?.doc().revision;
        w.edit(view, rev, vec![Edit::Insert(Default::default(), c)])?;
    }
    s.submit(s.prepare(w.session(view)?, Default::default())?)?
        .recv_blocking()??;
    for block in &w.session(view)?.doc().blocks {
        let p = s.register_peer()?;
        let preview = s.preview(&p, doc, block.id)?;
        assert_eq!(preview.grant().clips[0].text, "甲 乙");
        s.approve(preview)?;
        assert_eq!(s.visible(&p, block.id, None).unwrap().text, "甲 乙");
    }
    Ok(())
}

#[test]
fn disconnect_and_revoke_before_and_after_commit() -> Result<()> {
    use libraline_core::collaboration::{Append, Report, Submission};
    use std::os::unix::net::UnixStream;
    let dir = tempdir()?;
    let service = Arc::new(NoteService::create(dir.path())?);
    let (_, _, doc, task, _) = fixture(&service)?;
    let generation = service.identity().generation;
    let mut prior = None;
    for outcome in ["disconnect", "revoke", "committed"] {
        let (desk, client) = UnixStream::pair()?;
        let peer = service.transport_peer(&desk)?;
        let mut preview = service.preview(&peer, doc, task)?;
        preview.toggle_write();
        let vector = preview.grant().vector();
        let grant = service.approve(preview)?;
        let op = format!("{grant}.attempt");
        let input = Submission::Append(Append {
            parent_block_id: task,
            expected_rev: 1,
            kind: Report::Question,
            text: "核对？".into(),
            op_id: op.clone(),
            dependency_vector: vector,
        });
        let seq = service.history(None)?.seq;
        if let Some(old) = prior.take() {
            assert!(service.contribute(&peer, old).is_err());
        }
        prior = Some(input.clone());
        if outcome == "disconnect" {
            let hold = service.store.pause();
            let p = peer.clone();
            let req = input.clone();
            let s = service.clone();
            let worker = std::thread::spawn(move || s.contribute(&p, req));
            let start = Instant::now();
            while Arc::weak_count(&service.live.lock().unwrap().find(&peer).unwrap().lifetime) == 0
            {
                assert!(start.elapsed().as_secs() < 5);
                std::thread::yield_now();
            }
            client.shutdown(std::net::Shutdown::Both)?;
            drop(client);
            drop(hold);
            assert!(worker.join().unwrap().is_err());
            assert_eq!(service.history(None)?.seq, seq);
            assert!(service.audit(generation, peer.actor(), &op)?.is_none());
        } else if outcome == "revoke" {
            service.revoke(grant)?;
            assert!(service.contribute(&peer, input.clone()).is_err());
            assert_eq!(service.history(None)?.seq, seq + 1);
        } else {
            let receipt = service.contribute(&peer, input.clone())?;
            service.disconnect(&peer);
            assert_eq!(
                service.audit(generation, peer.actor(), &op)?.unwrap().id,
                receipt
            );
            assert_eq!(service.history(None)?.seq, seq + 1);
        }
        service.disconnect(&peer);
        assert!(service.contribute(&peer, input).is_err());
        service.revoke(grant)?;
    }
    drop(service);
    let service = NoteService::open(dir.path())?;
    let h = service.history(None)?;
    assert_eq!(h.access.operations.len(), 1);
    let c = &h.access.children[&h.access.order[0]];
    assert_eq!(
        &service
            .audit(generation, c.actor, c.submission.op())?
            .unwrap(),
        c
    );
    assert!(
        service
            .audit(fresh()?, c.actor, c.submission.op())?
            .is_none()
    );
    Ok(())
}

fn proposal(
    s: &NoteService,
    p: &Peer,
    doc: Id,
    task: Id,
) -> Result<BTreeMap<&'static str, libraline_core::review::Card>> {
    use libraline_core::collaboration::{Propose, Submission};
    let mut preview = s.preview(p, doc, task)?;
    preview.toggle_write();
    let vector = preview.grant().vector();
    let grant = s.approve(preview)?;
    let mut cards = BTreeMap::new();
    for suffix in ["first", "second", "third"] {
        let item = Submission::Propose(Propose {
            evidence_handle: None,
            block_id: task,
            expected_rev: vector[0].1,
            suggestion: "建议".into(),
            next_step: "核对".into(),
            op_id: format!("{grant}.{suffix}"),
            read_set: vector.clone(),
            dependency_vector: vector.clone(),
        });
        let id = s.contribute(p, item)?;
        let h = s.history(None)?;
        cards.insert(suffix, h.access.card(id, &h.versions[&doc]).unwrap());
    }
    Ok(cards)
}
#[test]
fn concurrent_owner_review_decision_versions_and_stale_proposal() -> Result<()> {
    use libraline_core::review::Action::*;
    let dir = tempdir()?;
    let owner = Arc::new(NoteService::create(dir.path())?);
    let (mut w, v, doc, task, _) = fixture(&owner)?;
    let p = owner.register_peer()?;
    let cards = proposal(&owner, &p, doc, task)?;
    let before = owner.history(None)?;
    let first = cards["first"].clone();
    let gate = Arc::new(std::sync::Barrier::new(2));
    let threads = ["决定甲", "决定乙"].map(|text| {
        let s = owner.clone();
        let card = first.clone();
        let gate = gate.clone();
        std::thread::spawn(move || {
            gate.wait();
            s.review(doc, &card, 2, Accept, text.into())
        })
    });
    assert_eq!(
        threads
            .into_iter()
            .map(|t| t.join().unwrap())
            .filter(Result::is_ok)
            .count(),
        1
    );
    let h = owner.history(None)?;
    assert_eq!(h.seq, before.seq + 1);
    assert_eq!(h.snapshot.docs, before.snapshot.docs);
    let accepted = h.access.card(first.child.id, &h.versions[&doc]).unwrap();
    let decision = accepted.decision().unwrap().decision.unwrap();
    assert_eq!(h.snapshot.owners[&decision], doc);
    assert_eq!(
        h.access
            .current_decision(decision, owner.identity().generation, &h.versions[&doc])
            .unwrap()
            .proposal,
        Some(first.child.id)
    );
    let mut expected = before.versions;
    expected
        .get_mut(&doc)
        .unwrap()
        .register_reply(decision, &h.access.grants[&first.child.grant]);
    assert_eq!(h.versions, expected);
    assert!(owner.review(doc, &first, 2, Reject, "晚到".into()).is_err());
    owner.review(doc, &accepted, 2, Replace, "决定丙".into())?;
    assert!(
        owner
            .review(doc, &accepted, 2, Withdraw, "旧版".into())
            .is_err()
    );
    let h = owner.history(None)?;
    let new = h.access.card(first.child.id, &h.versions[&doc]).unwrap();
    assert_eq!(new.decision().unwrap().decision, Some(decision));
    owner.review(doc, &new, 2, Withdraw, "停止使用".into())?;
    w.edit(v, 2, vec![Edit::Replace(task, 0..0, "修改".into())])?;
    owner
        .submit(owner.prepare(w.session(v)?, Default::default())?)?
        .recv_blocking()??;
    let old = cards["second"].clone();
    assert!(owner.review(doc, &old, 2, Accept, "过期".into()).is_err());
    assert!(owner.review(doc, &old, 3, Accept, "重试".into()).is_err());
    owner.review(doc, &old, 3, Reject, "规则已改".into())?;
    owner.revoke(first.child.grant)?;
    let updated = proposal(&owner, &owner.register_peer()?, doc, task)?;
    owner.review(doc, &updated["first"], 3, Accept, "新版本".into())?;
    let h = owner.history(None)?;
    assert!(
        h.access
            .card(cards["third"].child.id, &h.versions[&doc])
            .unwrap()
            .stale
    );
    assert_eq!(h.access.reviews[&first.child.id].len(), 3);
    assert_eq!(h.access.decisions[&decision].len(), 3);
    assert!(h.access.decisions[&decision][2].withdrawn);
    assert_eq!(h.access.reviews[&old.child.id].len(), 1);
    let out = tempdir()?;
    let dir2 = tempdir()?;
    NoteService::restore_backup(&owner.backup(out.path())?, dir2.path())?;
    drop(owner);
    for path in [dir.path(), dir2.path()] {
        let after = NoteService::open(path)?.history(None)?;
        assert_eq!(after.access.reviews, h.access.reviews);
        assert_eq!(after.access.decisions, h.access.decisions);
        assert_eq!(after.snapshot, h.snapshot);
    }
    Ok(())
}

#[test]
fn lifecycle_replays_private_replies_revisions_and_atomic_confirmation() -> Result<()> {
    use libraline_core::{
        collaboration::{Append, Propose, Report, Submission},
        review::Action::*,
        workflow::{Change::*, State::*},
    };
    let dir = tempdir()?;
    let s = NoteService::create(dir.path())?;
    let (mut w, view, doc, task, b) = fixture(&s)?;
    let state = || -> Result<_> {
        let h = s.history(None)?;
        Ok(h.access.state(task, &h.versions[&doc]))
    };
    let change = |kind| {
        s.transition(
            doc,
            task,
            s.history(None)?.note_revisions[&doc],
            kind,
            "本人核对".into(),
        )
    };
    let delegate = |clips: &[Id]| -> Result<_> {
        let peer = s.register_peer()?;
        let mut preview = s.preview(&peer, doc, task)?;
        preview.toggle_write();
        for id in clips {
            let index = preview
                .options()
                .iter()
                .position(|c| c.block == *id)
                .unwrap();
            preview.toggle(index)?;
        }
        let g = preview.grant().clone();
        s.approve(preview)?;
        Ok((peer, g))
    };
    let (p, g) = delegate(&[])?;
    assert_eq!(state()?, Pending);
    w.edit(view, 2, vec![Edit::Toggle(task)])?;
    assert!(
        s.submit(s.prepare(w.session(view)?, Default::default())?)?
            .recv_blocking()?
            .is_err()
    );
    let report = |kind| {
        Submission::Append(Append {
            parent_block_id: task,
            expected_rev: 1,
            kind,
            text: "核对".into(),
            op_id: format!("{}.{kind:?}", g.id),
            dependency_vector: g.vector(),
        })
    };
    s.contribute(&p, report(Report::Progress))?;
    assert_eq!(state()?, Running);
    let question = s.contribute(&p, report(Report::Question))?;
    let propose = |p: &Peer, g: &Grant| {
        s.contribute(
            p,
            Submission::Propose(Propose {
                evidence_handle: None,
                block_id: task,
                expected_rev: 1,
                suggestion: "准备".into(),
                next_step: "核对".into(),
                op_id: format!("{}.draft", g.id),
                read_set: g.vector(),
                dependency_vector: g.vector(),
            }),
        )
    };
    let mut draft = propose(&p, &g)?;
    assert_eq!(state()?, Question);
    let card = |id| -> Result<_> {
        let h = s.history(None)?;
        Ok(h.access.card(id, &h.versions[&doc]).unwrap())
    };
    let mut wrong = card(question)?;
    wrong.child.task = b;
    assert!(s.review(doc, &wrong, 2, Reply, "错块".into()).is_err());
    s.review(doc, &card(question)?, 2, Reply, "采用绿色".into())?;
    let reply = card(question)?.reviews[0].reply.unwrap();
    assert_eq!(state()?, Question);
    assert!(s.visible(&p, reply, None).is_none());
    assert!(
        s.preview(&s.register_peer()?, doc, b)?
            .options()
            .iter()
            .all(|c| c.block != reply)
    );
    let before = s.history(None)?.seq;
    s.revoke(g.id)?;
    assert!(change(Complete).is_err());
    assert!(
        s.transition(doc, task, before, Pause, "迟到".into())
            .is_err()
    );
    let (reader, reader_grant) = delegate(&[reply])?;
    assert!(
        s.visible(&reader, reply, None)
            .unwrap()
            .text
            .contains("绿色")
    );
    assert_eq!(state()?, Review);
    s.revoke(reader_grant.id)?;
    let before = s.history(None)?.seq;
    for bad in ["请比较 A/B 两种方案".into(), "x".repeat(8192)] {
        assert!(s.review(doc, &card(draft)?, 2, Changes, bad).is_err());
        assert!(card(draft)?.allowed(Accept));
        assert_eq!(s.history(None)?.seq, before);
    }
    for _ in 0..2 {
        s.review(doc, &card(draft)?, 2, Changes, "请修改".into())?;
        let old = card(draft)?;
        assert!(!old.allowed(Accept));
        let (p, g) = delegate(&[old.reviews[0].reply.unwrap()])?;
        let next = propose(&p, &g)?;
        assert_eq!(s.history(None)?.access.supersedes[&next], draft);
        s.revoke(g.id)?;
        draft = next;
    }
    assert_eq!(state()?, Review);
    s.review(doc, &card(draft)?, 2, Accept, "确认".into())?;
    let (last, _) = delegate(&[])?;
    assert!(change(Complete).is_err());
    change(Pause)?;
    assert_eq!(state()?, Paused);
    assert!(delegate(&[]).is_err());
    assert!(s.contribute(&last, report(Report::Result)).is_err());
    change(Resume)?;
    assert_eq!(state()?, Pending);
    let _ = delegate(&[])?;
    assert_eq!(state()?, Pending);
    change(Fail)?;
    assert_eq!(state()?, Failed);
    change(Resume)?;
    let h = change(Complete)?;
    assert_eq!(state()?, Done);
    assert_eq!(h.versions[&doc].block(task), Some(2));
    let done = &h.snapshot.docs[&doc];
    assert_eq!(done.revision, 3);
    assert_eq!(done.block(task)?.content.kind, Kind::Task { done: true });
    let mut fresh = h.snapshot.hydrate()?;
    let v = fresh.open(doc)?;
    fresh.edit(v, 3, vec![Edit::SetKind(task, Kind::Task { done: false })])?;
    assert!(
        s.submit(s.prepare(fresh.session(v)?, Default::default())?)?
            .recv_blocking()?
            .is_err()
    );
    let out = tempdir()?;
    let copy = tempdir()?;
    NoteService::restore_backup(&s.backup(out.path())?, copy.path())?;
    drop(s);
    for path in [dir.path(), copy.path()] {
        let s = NoteService::open(path)?;
        let reopened = s.history(None)?;
        assert_eq!(reopened.snapshot, h.snapshot);
        assert_eq!(reopened.access.transitions, h.access.transitions);
        assert_eq!(reopened.access.replies, h.access.replies);
        assert_eq!(reopened.access.supersedes, h.access.supersedes);
        let open = s.transition(doc, task, h.seq, Reopen, "补充".into())?;
        assert_eq!(open.versions[&doc].block(task), Some(3));
        assert_eq!(open.access.state(task, &open.versions[&doc]), Pending);
        assert_eq!(
            open.snapshot.docs[&doc].block(task)?.content.kind,
            Kind::Task { done: false }
        );
        assert!(open.access.card(draft, &open.versions[&doc]).unwrap().stale);
    }
    Ok(())
}

#[test]
fn revisions_inherit_hidden_basis_without_disclosing_it() -> Result<()> {
    use libraline_core::{
        collaboration::{Propose, Submission},
        review::Action,
    };
    let dir = tempdir()?;
    let s = NoteService::create(dir.path())?;
    let (mut w, v, doc, task, b) = fixture(&s)?;
    let grant = |clip: Id| -> Result<_> {
        let p = s.register_peer()?;
        let mut preview = s.preview(&p, doc, task)?;
        let index = preview
            .options()
            .iter()
            .position(|c| c.block == clip)
            .unwrap();
        preview.toggle(index)?;
        preview.toggle_write();
        let g = preview.grant().clone();
        s.approve(preview)?;
        Ok((p, g))
    };
    let submit = |p: &Peer, g: &Grant| {
        s.contribute(
            p,
            Submission::Propose(Propose {
                evidence_handle: None,
                block_id: task,
                expected_rev: 1,
                suggestion: "准备".into(),
                next_step: "核对".into(),
                op_id: format!("{}.draft", g.id),
                read_set: g.vector(),
                dependency_vector: g.vector(),
            }),
        )
    };
    let (p, g) = grant(b)?;
    let id = submit(&p, &g)?;
    let h = s.history(None)?;
    let card = h.access.card(id, &h.versions[&doc]).unwrap();
    s.review(doc, &card, 2, Action::Changes, "请修订".into())?;
    s.revoke(g.id)?;
    let reply = s.history(None)?.access.reviews[&id][0].reply.unwrap();
    let (p, g) = grant(reply)?;
    assert!(s.visible(&p, b, None).is_none());
    w.edit(v, 2, vec![Edit::Replace(b, 0..0, "新".into())])?;
    s.submit(s.prepare(w.session(v)?, Default::default())?)?
        .recv_blocking()??;
    let next = submit(&p, &g)?;
    let h = s.history(None)?;
    assert!(h.access.children[&next].stale_at_commit);
    assert!(!h.access.supersedes.contains_key(&next));
    assert!(
        !h.access
            .card(next, &h.versions[&doc])
            .unwrap()
            .allowed(Action::Accept)
    );
    Ok(())
}

#[test]
fn restore_ends_inherited_answer_delivery_before_reassignment() -> Result<()> {
    use libraline_core::{
        collaboration::{Append, Report, Submission},
        review::Action,
        workflow::{Change, State},
    };
    let dir = tempdir()?;
    let s = NoteService::create(dir.path())?;
    let (_, _, doc, task, _) = fixture(&s)?;
    let p = s.register_peer()?;
    let mut preview = s.preview(&p, doc, task)?;
    preview.toggle_write();
    let g = preview.grant().clone();
    s.approve(preview)?;
    let q = s.contribute(
        &p,
        Submission::Append(Append {
            parent_block_id: task,
            expected_rev: 1,
            kind: Report::Question,
            text: "确认？".into(),
            op_id: format!("{}.question", g.id),
            dependency_vector: g.vector(),
        }),
    )?;
    let h = s.history(None)?;
    s.review(
        doc,
        &h.access.card(q, &h.versions[&doc]).unwrap(),
        2,
        Action::Reply,
        "已核对".into(),
    )?;
    s.revoke(g.id)?;
    let answer = s.history(None)?.access.reviews[&q][0].reply.unwrap();
    let mut next = s.preview(&s.register_peer()?, doc, task)?;
    next.toggle_write();
    next.toggle(
        next.options()
            .iter()
            .position(|c| c.block == answer)
            .unwrap(),
    )?;
    let inherited = s.approve(next)?;
    let h = s.history(None)?;
    assert_eq!(h.access.state(task, &h.versions[&doc]), State::Running);
    let out = tempdir()?;
    let copy = tempdir()?;
    NoteService::restore_backup(&s.backup(out.path())?, copy.path())?;
    let restored = NoteService::open(copy.path())?;
    let mut fresh = restored.preview(&restored.register_peer()?, doc, task)?;
    fresh.toggle_write();
    let id = restored.approve(fresh)?;
    let h = restored.history(None)?;
    assert!(h.access.ended.contains(&inherited));
    assert_eq!(h.access.state(task, &h.versions[&doc]), State::Pending);
    restored.revoke(id)?;
    let done = restored.transition(
        doc,
        task,
        restored.history(None)?.seq,
        Change::Complete,
        "已核对".into(),
    )?;
    assert_eq!(done.access.state(task, &done.versions[&doc]), State::Done);
    Ok(())
}

#[test]
fn recall_scope_watermark_rebuild_and_revocation() -> Result<()> {
    use libraline_core::{
        collaboration::{Propose, Submission},
        review::Action::*,
    };
    use serde_json::{Value, json};
    for change in ["unshare", "replace", "edit", "restart", "withdraw"] {
        let dir = tempdir()?;
        let s = NoteService::create(dir.path())?;
        let (mut w, v, doc, a, b) = fixture(&s)?;
        w.edit(
            v,
            2,
            vec![Edit::Insert(
                Default::default(),
                Content {
                    kind: Kind::Task { done: false },
                    ..Content::from("C")
                },
            )],
        )?;
        let c = w.session(v)?.doc().blocks[0].id;
        s.submit(s.prepare(w.session(v)?, Default::default())?)?
            .recv_blocking()??;
        w.acknowledge(doc, Some(2), 3)?;
        let cards = proposal(&s, &s.register_peer()?, doc, a)?;
        let proposal = &cards["first"];
        s.review(doc, proposal, 3, Accept, "CANARY-private".into())?;
        let h = s.history(None)?;
        let accepted = h.access.card(proposal.child.id, &h.versions[&doc]).unwrap();
        assert!(s.share(doc, &accepted, b, 99, "摘要".into()).is_err());
        let id = s.share(doc, &accepted, b, 1, "采用绿色".into())?;
        let read = |peer: &Peer, task: Id| -> Option<Value> {
            s.project(peer, |v| {
                let wire = crate::query::Queries::default().call(
                    &v,
                    "ll_memory_recall",
                    json!({"task_block_id":task,"query":"绿色"}),
                );
                serde_json::from_str(wire["content"][0]["text"].as_str().unwrap()).unwrap()
            })
        };
        for task in [b, c] {
            let peer = s.register_peer()?;
            let preview = s.preview(&peer, doc, task)?;
            assert_eq!(
                preview.options().iter().any(|clip| clip.block == id),
                task == b
            );
            s.approve(preview)?;
            assert_eq!(read(&peer, task).unwrap()["data"]["hits"], json!([]));
        }
        let p = s.register_peer()?;
        let mut preview = s.preview(&p, doc, b)?;
        preview.toggle(
            preview
                .options()
                .iter()
                .position(|clip| clip.block == id)
                .unwrap(),
        )?;
        preview.toggle_write();
        let g = preview.grant().clone();
        s.approve(preview)?;
        let result = read(&p, b).unwrap();
        assert_eq!(result["data"]["hits"][0]["text"], "采用绿色");
        assert!(!result.to_string().contains("CANARY") && !result.to_string().contains(a.as_str()));
        assert_eq!(
            read(&p, a).unwrap()["error"]["code"],
            "NOT_FOUND_OR_FORBIDDEN"
        );
        let related = s.contribute(
            &p,
            Submission::Propose(Propose {
                evidence_handle: None,
                block_id: b,
                expected_rev: 1,
                suggestion: "执行".into(),
                next_step: "检查".into(),
                op_id: format!("{}.follow", g.id),
                read_set: g.vector(),
                dependency_vector: g.vector(),
            }),
        )?;
        let before = s.history(None)?;
        s.store.clear_recall()?;
        let frozen = s.history(None)?;
        assert!(
            frozen
                .access
                .card(related, &frozen.versions[&doc])
                .unwrap()
                .stale
        );
        assert!(
            s.review(
                doc,
                &before.access.card(related, &before.versions[&doc]).unwrap(),
                3,
                Accept,
                "迟到".into()
            )
            .is_err()
        );
        assert_eq!(read(&p, b).unwrap()["error"]["code"], "INDEX_STALE");
        assert!(s.visible(&p, id, None).is_none());
        s.rebuild_recall()?;
        let after = s.history(None)?;
        assert_eq!(before.seq, after.seq);
        assert_eq!(before.snapshot, after.snapshot);
        assert_eq!(before.recall, after.recall);
        assert_eq!(read(&p, b), Some(result));
        match change {
            "unshare" => s.unshare(doc, id)?,
            "replace" => {
                s.review(doc, &accepted, 3, Replace, "新决定".into())?;
            }
            "withdraw" => {
                s.review(doc, &accepted, 3, Withdraw, "终止".into())?;
            }
            "edit" => {
                w.edit(v, 3, vec![Edit::Replace(a, 0..0, "新".into())])?;
                s.submit(s.prepare(w.session(v)?, Default::default())?)?
                    .recv_blocking()??;
            }
            _ => {
                let out = tempdir()?;
                let copy = tempdir()?;
                s.review(
                    doc,
                    &after.access.card(related, &after.versions[&doc]).unwrap(),
                    3,
                    Accept,
                    "依赖分享的决定".into(),
                )?;
                let after = s.history(None)?;
                let derived = after
                    .access
                    .decisions
                    .values()
                    .filter_map(|items| items.last())
                    .find(|d| d.proposal == Some(related))
                    .unwrap();
                NoteService::restore_backup(&s.backup(out.path())?, copy.path())?;
                drop(s);
                for path in [dir.path(), copy.path()] {
                    let restored = NoteService::open(path)?;
                    assert!(restored.visible(&p, id, None).is_none());
                    assert!(
                        restored
                            .decide(
                                doc,
                                libraline_core::memory::OwnerDecision {
                                    id: derived.id,
                                    generation: restored.identity().generation,
                                    previous: Some(derived.version),
                                    change: libraline_core::memory::DecisionChange::Reaffirm
                                }
                            )
                            .is_err()
                    );
                    let preview = restored.preview(&restored.register_peer()?, doc, b)?;
                    assert!(!preview.options().iter().any(|c| c.block == id));
                    let frozen = restored.history(None)?;
                    assert!(
                        frozen
                            .access
                            .card(related, &frozen.versions[&doc])
                            .unwrap()
                            .stale
                    );
                    assert_eq!(frozen.recall, after.recall);
                }
                continue;
            }
        }
        assert!(read(&p, b).is_none());
        assert!(s.visible(&p, id, None).is_none());
        s.rebuild_recall()?;
        let h = s.history(None)?;
        assert!(!h.recall.unwrap().contains_key(&id));
        assert!(h.access.card(related, &h.versions[&doc]).unwrap().stale);
    }
    Ok(())
}

#[test]
fn owner_only_candidates_withdrawal_survives_versions_history_and_backups() -> Result<()> {
    use libraline_core::{
        collaboration::{Append, Report, Submission},
        review::Action,
    };
    let dir = tempdir()?;
    let s = NoteService::create(dir.path())?;
    let (mut w, v, doc, task, b) = fixture(&s)?;
    let p = s.register_peer()?;
    let mut preview = s.preview(&p, doc, task)?;
    preview.toggle_write();
    let g = preview.grant().clone();
    s.approve(preview)?;
    let child = s.contribute(
        &p,
        Submission::Append(Append {
            parent_block_id: task,
            expected_rev: 1,
            kind: Report::Result,
            text: "绿色方案。后半句".into(),
            op_id: format!("{}.result", g.id),
            dependency_vector: g.vector(),
        }),
    )?;
    let other = w.create("其他")?;
    let view = w.open(other)?;
    w.edit(
        view,
        0,
        vec![Edit::Insert(
            Default::default(),
            Content {
                kind: Kind::Decision,
                ..Content::from("检查交付ａ。另一句")
            },
        )],
    )?;
    s.submit(s.prepare(w.session(view)?, Default::default())?)?
        .recv_blocking()??;
    let before = s.history(None)?;
    let rows = before.access.candidates(doc, &before.versions[&doc]);
    assert_eq!(rows.len(), 3);
    assert!(
        rows.iter().any(|c| c.text == "绿色方案"
            && c.identity.source == child
            && c.agent == Some(g.actor))
    );
    assert!(!format!("{rows:?}").contains("CANARY"));
    assert_eq!(
        before
            .access
            .candidates(other, &before.versions[&other])
            .len(),
        1
    );
    let key = rows
        .iter()
        .find(|c| c.identity.source == task)
        .unwrap()
        .identity;
    let old_file = tempdir()?;
    let old = s.backup(old_file.path())?;
    assert!(s.project(&p, |v| v.memory.is_empty()).unwrap());
    assert!(s.suppress(other, key).is_err());
    let mut wrong = key;
    wrong.revision += 1;
    assert!(s.suppress(doc, wrong).is_err());
    s.suppress(doc, key)?;
    assert!(s.suppress(doc, key).is_err());
    let after = s.history(None)?;
    assert_eq!(before.seq + 1, after.seq);
    assert_eq!(before.snapshot, after.snapshot);
    assert_eq!(before.versions, after.versions);
    let check = |h: &History| {
        let visible = h.access.candidates(doc, &h.versions[&doc]);
        assert_eq!(visible.len(), 1);
        assert_eq!(visible[0].identity.source, b);
        assert!(h.access.candidates(other, &h.versions[&other]).is_empty());
        assert_eq!(
            h.access.children[&child].submission,
            before.access.children[&child].submission
        );
    };
    check(&after);
    check(&s.history(Some(before.seq))?);
    w.edit(v, 2, vec![Edit::Replace(task, 0..0, "新版".into())])?;
    s.submit(s.prepare(w.session(v)?, Default::default())?)?
        .recv_blocking()??;
    s.revoke(g.id)?;
    let cards = proposal(&s, &s.register_peer()?, doc, task)?;
    s.review(doc, &cards["first"], 3, Action::Accept, "检查交付 A".into())?;
    s.store.clear_recall()?;
    s.rebuild_recall()?;
    let rebuilt = s.history(None)?;
    check(&rebuilt);
    let card = rebuilt
        .access
        .card(cards["first"].child.id, &rebuilt.versions[&doc])
        .unwrap();
    assert_eq!(card.decision().unwrap().text, "检查交付 A");
    assert!(rebuilt.recall.unwrap().is_empty());
    let out = tempdir()?;
    let copy = tempdir()?;
    NoteService::restore_backup(&s.backup(out.path())?, copy.path())?;
    drop(s);
    for path in [dir.path(), copy.path()] {
        check(&NoteService::open(path)?.history(None)?)
    }
    let early = tempdir()?;
    NoteService::restore_backup(&old, early.path())?;
    let old = NoteService::open(early.path())?.history(None)?;
    assert!(old.access.candidates.frozen.contains(&task));
    assert!(old.access.candidates.frozen.contains(&child));
    assert!(old.recall.unwrap().is_empty());
    Ok(())
}

#[test]
fn handoff_checks_shares_cross_document_targets_and_epoch() -> Result<()> {
    use libraline_core::review::Action;
    let dir = tempdir()?;
    let s = NoteService::create(dir.path())?;
    let (mut w, _, doc, a, b) = fixture(&s)?;
    let foreign = w.create("另一个文档")?;
    let v = w.open(foreign)?;
    w.edit(
        v,
        0,
        vec![Edit::Insert(
            Default::default(),
            Content {
                kind: Kind::Task { done: false },
                ..Content::from("CANARY-X")
            },
        )],
    )?;
    let x = w.session(v)?.doc().blocks[0].id;
    s.submit(s.prepare(w.session(v)?, Default::default())?)?
        .recv_blocking()??;
    let originals = proposal(&s, &s.register_peer()?, doc, a)?;
    let first = &originals["first"];
    s.review(doc, first, 2, Action::Accept, "私人决定".into())?;
    s.revoke(first.child.grant)?;
    let h = s.history(None)?;
    let accepted = h.access.card(first.child.id, &h.versions[&doc]).unwrap();
    let id = s.share(doc, &accepted, b, 1, "公开摘要".into())?;
    let mut draft = s.handoff(doc, b)?;
    assert!(
        draft
            .options()
            .iter()
            .all(|c| c.block != x && !c.text.contains("私人") && !c.text.contains("CANARY-X"))
    );
    assert!(
        draft
            .bind(s.preview(&s.register_peer()?, foreign, x)?)
            .is_err()
    );
    draft.toggle(draft.options().iter().position(|c| c.block == id).unwrap())?;
    let out = tempdir()?;
    let path = s.export_handoff(&draft, out.path())?;
    assert!(!draft.markdown().contains("CANARY"));
    assert_eq!(std::fs::read_to_string(path)?, draft.markdown());
    let bound = draft.bind(s.preview(&s.register_peer()?, doc, b)?)?;
    s.unshare(doc, id)?;
    let other = tempdir()?;
    assert!(s.export_handoff(&draft, other.path()).is_err());
    assert!(s.approve(bound).is_err());
    let fresh = s.handoff(doc, a)?;
    assert!(fresh.options().iter().any(|c| c.text.contains("私人决定")));
    s.lock_access();
    assert!(s.export_handoff(&fresh, other.path()).is_err());
    assert_eq!(other.path().read_dir()?.count(), 0);
    Ok(())
}

#[test]
fn handoff_question_with_answer_and_transitive_decision_dependencies() -> Result<()> {
    use libraline_core::{
        collaboration::{Append, Propose, Report, Submission},
        review::Action,
    };
    let dir = tempdir()?;
    let s = NoteService::create(dir.path())?;
    let (mut w, v, doc, a, b) = fixture(&s)?;
    let x = w.session(v)?.doc().blocks[0].id;
    let p = s.register_peer()?;
    let mut preview = s.preview(&p, doc, a)?;
    preview.toggle(preview.options().iter().position(|c| c.block == x).unwrap())?;
    preview.toggle_write();
    let g = preview.grant().clone();
    s.approve(preview)?;
    let q = s.contribute(
        &p,
        Submission::Append(Append {
            parent_block_id: a,
            expected_rev: 1,
            kind: Report::Question,
            text: "何时？".into(),
            op_id: format!("{}.question", g.id),
            dependency_vector: g.vector(),
        }),
    )?;
    let card = |id| -> Result<_> {
        let h = s.history(None)?;
        Ok(h.access.card(id, &h.versions[&doc]).unwrap())
    };
    s.review(doc, &card(q)?, 2, Action::Reply, "今天".into())?;
    let answer = card(q)?.reviews[0].reply.unwrap();
    let decide = |p: &Peer, g: &Grant| -> Result<_> {
        let item = s.contribute(
            p,
            Submission::Propose(Propose {
                evidence_handle: None,
                block_id: a,
                expected_rev: 1,
                suggestion: "定稿".into(),
                next_step: "核对".into(),
                op_id: format!("{}.proposal", g.id),
                read_set: g.vector(),
                dependency_vector: g.vector(),
            }),
        )?;
        s.review(doc, &card(item)?, 2, Action::Accept, "已确认".into())?;
        Ok(item)
    };
    let first = decide(&p, &g)?;
    s.revoke(g.id)?;
    let decision = card(first)?.decision().unwrap().decision.unwrap();
    let mut transfer = s.handoff(doc, a)?;
    for id in [q, answer, decision] {
        transfer.toggle(
            transfer
                .options()
                .iter()
                .position(|c| c.block == id)
                .unwrap(),
        )?;
    }
    let next = s.register_peer()?;
    let mut preview = transfer.bind(s.preview(&next, doc, a)?)?;
    preview.toggle_write();
    let g = preview.grant().clone();
    s.approve(preview)?;
    assert_eq!(
        s.deliver(&next, |clips, _| handoff::markdown(clips)),
        Some(transfer.markdown())
    );
    assert!(s.visible(&next, x, None).is_none());
    let second = decide(&next, &g)?;
    let share = s.share(doc, &card(second)?, b, 1, "已复核".into())?;
    let reader = s.register_peer()?;
    let mut preview = s.preview(&reader, doc, b)?;
    preview.toggle(
        preview
            .options()
            .iter()
            .position(|c| c.block == share)
            .unwrap(),
    )?;
    s.approve(preview)?;
    assert!(s.visible(&reader, share, None).is_some());
    w.edit(v, 2, vec![Edit::Replace(x, 0..0, "更新".into())])?;
    s.submit(s.prepare(w.session(v)?, Default::default())?)?
        .recv_blocking()??;
    assert!(card(first)?.stale && card(second)?.stale);
    assert!(s.visible(&reader, share, None).is_none());
    assert!(s.history(None)?.recall.unwrap().is_empty());
    Ok(())
}

#[test]
fn calendar_is_owner_metadata_not_a_proposal_dependency() -> Result<()> {
    use libraline_core::access::Schedule;
    let dir = tempdir()?;
    let owner = NoteService::create(dir.path())?;
    let (_, _, doc, task, _) = fixture(&owner)?;
    let peer = owner.register_peer()?;
    let cards = proposal(&owner, &peer, doc, task)?;
    let before = owner.history(None)?;
    let change = Schedule {
        task,
        revision: before.versions[&doc].block(task).unwrap(),
        previous: None,
        day: Some("2028-02-29".parse()?),
    };
    owner.schedule(doc, change.clone())?;
    assert!(owner.schedule(doc, change.clone()).is_err());
    let h = owner.history(None)?;
    assert_eq!(before.versions, h.versions);
    assert_eq!(before.seq + 1, h.seq);
    assert_eq!(h.note_revisions[&doc], h.seq);
    assert_eq!(before.snapshot, h.snapshot);
    let card = &cards["first"];
    assert_eq!(
        h.access.card(card.child.id, &h.versions[&doc]).as_ref(),
        Some(card)
    );
    owner.schedule(
        doc,
        Schedule {
            previous: change.day,
            day: None,
            ..change
        },
    )?;
    assert!(owner.history(None)?.access.dates.is_empty());
    Ok(())
}

#[test]
fn changed_basis_keeps_questions_open_until_owner_resolution() -> Result<()> {
    use libraline_core::{
        collaboration::{Append, Report, Submission},
        review::Action,
        workflow::{Change, State},
    };
    for change_task in [true, false] {
        let dir = tempdir()?;
        let s = NoteService::create(dir.path())?;
        let (mut w, v, doc, task, dependency) = fixture(&s)?;
        let peer = s.register_peer()?;
        let mut preview = s.preview(&peer, doc, task)?;
        preview.toggle_write();
        let ix = preview
            .options()
            .iter()
            .position(|c| c.block == dependency)
            .unwrap();
        preview.toggle(ix)?;
        let g = preview.grant().clone();
        s.approve(preview)?;
        let q = s.contribute(
            &peer,
            Submission::Append(Append {
                parent_block_id: task,
                expected_rev: 1,
                kind: Report::Question,
                text: "仍需处理？".into(),
                op_id: format!("{}.q", g.id),
                dependency_vector: g.vector(),
            }),
        )?;
        s.revoke(g.id)?;
        let edited = if change_task { task } else { dependency };
        w.edit(v, 2, vec![Edit::Replace(edited, 0..0, "新".into())])?;
        s.submit(s.prepare(w.session(v)?, Default::default())?)?
            .recv_blocking()??;
        let h = s.history(None)?;
        let card = h.access.card(q, &h.versions[&doc]).unwrap();
        assert!(card.stale);
        assert!(s.handoff(doc, task)?.options().iter().any(|c| c.block == q));
        assert!(
            s.transition(doc, task, h.seq, Change::Complete, "尝试完成".into())
                .is_err()
        );
        let after = s.history(None)?;
        assert_eq!(after.seq, h.seq);
        assert_eq!(after.snapshot, h.snapshot);
        assert_eq!(
            after.access.state(task, &after.versions[&doc]),
            State::Question
        );
        let seq = s.review(doc, &card, 3, Action::Resolve, "已核对新要求".into())?;
        assert!(!s.handoff(doc, task)?.options().iter().any(|c| c.block == q));
        let done = s.transition(doc, task, seq, Change::Complete, "已确认".into())?;
        let out = tempdir()?;
        let copy = tempdir()?;
        NoteService::restore_backup(&s.backup(out.path())?, copy.path())?;
        drop(s);
        for path in [dir.path(), copy.path()] {
            let s = NoteService::open(path)?;
            let h = s.history(None)?;
            assert_eq!(h.snapshot, done.snapshot);
            assert_eq!(h.access.state(task, &h.versions[&doc]), State::Done);
            let opened = s.transition(doc, task, h.seq, Change::Reopen, "后续".into())?;
            assert_eq!(
                opened.access.state(task, &opened.versions[&doc]),
                State::Pending
            );
        }
    }
    Ok(())
}

#[test]
fn owner_decision_history_dependency_and_recovery() -> Result<()> {
    use libraline_core::memory::{DecisionChange::*, OwnerDecision};
    let dir = tempdir()?;
    let s = NoteService::create(dir.path())?;
    let (mut w, v, doc, k, _) = fixture(&s)?;
    w.edit(
        v,
        2,
        vec![Edit::Insert(
            Default::default(),
            Content {
                kind: Kind::Decision,
                ..Content::from("仅摘要")
            },
        )],
    )?;
    let block = w.session(v)?.doc().blocks[0].id;
    s.submit(s.prepare(w.session(v)?, Default::default())?)?
        .recv_blocking()??;
    w.acknowledge(doc, Some(2), 3)?;
    let base = s.history(None)?;
    assert!(base.access.decisions.is_empty());
    let generation = s.identity().generation;
    let id = fresh()?;
    let command = |summary: &str, previous, source, revision, dep| OwnerDecision {
        id,
        generation,
        previous,
        change: Confirm {
            source,
            revision,
            dependencies: [(k, dep)].into(),
            summary: summary.into(),
            scope: "桌面版".into(),
        },
    };
    let pin = base.versions[&doc].block(block).unwrap();
    let dep = base.versions[&doc].block(k).unwrap();
    let d1 = command("摘要", None, block, pin, dep);
    for bad in [
        command("", None, block, pin, dep),
        command("摘要", None, k, dep, dep),
        command("摘要", None, block, pin + 1, dep),
        OwnerDecision {
            generation: fresh()?,
            ..d1.clone()
        },
    ] {
        assert!(s.decide(doc, bad).is_err());
    }
    let first = s.decide(doc, d1.clone())?;
    assert!(s.decide(doc, d1.clone()).is_err());
    assert!(s.decide(doc, OwnerDecision { id: fresh()?, ..d1 }).is_err());
    w.edit(v, 3, vec![Edit::Replace(k, 0..0, "新".into())])?;
    s.submit(s.prepare(w.session(v)?, Default::default())?)?
        .recv_blocking()??;
    let h = s.history(None)?;
    assert!(
        h.access
            .current_decision(id, generation, &h.versions[&doc])
            .is_none()
    );
    assert!(
        s.decide(doc, command("计数", Some(first), block, pin, dep))
            .is_err()
    );
    let second = s.decide(
        doc,
        command(
            "计数",
            Some(first),
            block,
            pin,
            h.versions[&doc].block(k).unwrap(),
        ),
    )?;
    let h = s.history(Some(first))?;
    assert_eq!(
        h.access
            .current_decision(id, generation, &h.versions[&doc])
            .unwrap()
            .summary,
        "摘要"
    );
    let out = tempdir()?;
    let dest = tempdir()?;
    NoteService::restore_backup(&s.backup(out.path())?, dest.path())?;
    let recovered = NoteService::open(dest.path())?;
    let current = recovered.identity().generation;
    let h = recovered.history(None)?;
    assert!(
        h.access
            .current_decision(id, current, &h.versions[&doc])
            .is_none()
    );
    let third = recovered.decide(
        doc,
        OwnerDecision {
            id,
            generation: current,
            previous: Some(second),
            change: Reaffirm,
        },
    )?;
    let h = recovered.history(None)?;
    assert_eq!(
        h.access
            .current_decision(id, current, &h.versions[&doc])
            .unwrap()
            .summary,
        "计数"
    );
    recovered.decide(
        doc,
        OwnerDecision {
            id,
            generation: current,
            previous: Some(third),
            change: Withdraw,
        },
    )?;
    let end = recovered.history(None)?;
    assert_eq!(end.access.decisions[&id].len(), 4);
    assert_eq!(h.snapshot, end.snapshot);
    assert!(
        end.access
            .current_decision(id, current, &end.versions[&doc])
            .is_none()
    );
    Ok(())
}

#[test]
fn upgraded_acceptance_needs_new_owner_confirmation() -> Result<()> {
    use libraline_core::{
        memory::{DecisionChange, OwnerDecision},
        review::Action,
    };
    let old = tempdir()?;
    let s = NoteService {
        evidence_enabled: false,
        store: Store::create_v2(old.path())?,
        requests: Default::default(),
        notifications: Default::default(),
        live: Default::default(),
    };
    let (_, _, doc, task, target) = fixture(&s)?;
    let peer = s.register_peer()?;
    let cards = proposal(&s, &peer, doc, task)?;
    s.review(doc, &cards["first"], 2, Action::Accept, "二期规则".into())?;
    s.review(doc, &cards["second"], 2, Action::Reject, "否决".into())?;
    let h = s.history(None)?;
    assert_eq!(h.access.decisions.len(), 1);
    let d = h.access.decisions.values().next().unwrap().last().unwrap();
    drop(s);
    let dest = tempdir()?;
    NoteService::upgrade(old.path(), dest.path())?;
    let s = NoteService::open(dest.path())?;
    let generation = s.identity().generation;
    let h = s.history(None)?;
    assert!(
        h.access
            .current_decision(d.id, generation, &h.versions[&doc])
            .is_none()
    );
    assert!(s.deliver(&peer, |_, _| ()).is_none());
    let card = h
        .access
        .card(cards["first"].child.id, &h.versions[&doc])
        .unwrap();
    assert!(s.share(doc, &card, target, 1, "旧规则".into()).is_err());
    assert!(
        !s.handoff(doc, task)?
            .options()
            .iter()
            .any(|c| c.block == d.id)
    );
    let cmd = OwnerDecision {
        id: d.id,
        generation,
        previous: Some(d.version),
        change: DecisionChange::Reaffirm,
    };
    s.decide(doc, cmd.clone())?;
    assert!(s.decide(doc, cmd).is_err());
    s.share(doc, &card, target, 1, "复核通过".into())?;
    assert!(
        s.handoff(doc, task)?
            .options()
            .iter()
            .any(|c| c.block == d.id)
    );
    let h = s.history(None)?;
    assert_eq!(
        h.access
            .current_decision(d.id, generation, &h.versions[&doc])
            .unwrap()
            .summary,
        "二期规则"
    );
    assert!(s.deliver(&peer, |_, _| ()).is_none());
    Ok(())
}

#[test]
fn owner_search_retains_sources_and_observes_generation_cut() -> Result<()> {
    use libraline_core::memory::MemoryKind;
    let dir = tempdir()?;
    let s = NoteService::create(dir.path())?;
    let (mut w, _, doc, a, _) = fixture(&s)?;
    let other = w.create("另一个来源")?;
    let view = w.open(other)?;
    w.edit(
        view,
        0,
        vec![Edit::Insert(
            Default::default(),
            Content {
                kind: Kind::Decision,
                ..Content::from("检查交付 A")
            },
        )],
    )?;
    s.submit(s.prepare(w.session(view)?, Default::default())?)?
        .recv_blocking()??;
    let results = s.owner_memory("检查交付 a")?;
    let candidates = results
        .iter()
        .filter(|r| r.kind == MemoryKind::Candidate)
        .map(|r| r.document)
        .collect::<std::collections::BTreeSet<_>>();
    assert_eq!(candidates, [doc, other].into());
    assert!(results.iter().all(|r| r.kind != MemoryKind::Current));
    assert!(
        s.owner_memory("另一个来源")?
            .iter()
            .all(|r| r.document == other)
    );
    let p = s.register_peer()?;
    s.approve(s.preview(&p, doc, a)?)?;
    assert!(s.project(&p, |ctx| ctx.memory.is_empty()).unwrap());
    let out = tempdir()?;
    let restored = tempdir()?;
    NoteService::restore_backup(&s.backup(out.path())?, restored.path())?;
    drop(s);
    assert_eq!(
        NoteService::open(dir.path())?.owner_memory("检查交付 a")?,
        results
    );
    let recovered = NoteService::open(restored.path())?.owner_memory("检查交付 a")?;
    assert!(!recovered.is_empty() && recovered.iter().all(|r| r.kind == MemoryKind::Original));
    Ok(())
}

struct CrossFixture {
    w: Workspace,
    from: ViewId,
    to: ViewId,
    source: Id,
    target: Id,
    decision: Id,
    block: Id,
    k: Id,
    b: Id,
    b2: Id,
    third: Id,
    c: Id,
}
fn save_view(s: &NoteService, w: &mut Workspace, view: ViewId) -> Result<()> {
    let session = w.session(view)?;
    let receipt = s
        .submit(s.prepare(session, Default::default())?)?
        .recv_blocking()??;
    w.acknowledge(session.doc().id, session.saved_revision(), receipt.revision)?;
    Ok(())
}
fn cross_fixture(s: &NoteService) -> Result<CrossFixture> {
    use libraline_core::memory::{DecisionChange, OwnerDecision};
    let (mut w, from, source, k, _) = fixture(s)?;
    w.edit(
        from,
        2,
        vec![Edit::Insert(
            Default::default(),
            Content {
                kind: Kind::Decision,
                ..Content::from("PRIVATE 源决定")
            },
        )],
    )?;
    let block = w.session(from)?.doc().blocks[0].id;
    save_view(s, &mut w, from)?;
    let decision = fresh()?;
    s.decide(
        source,
        OwnerDecision {
            id: decision,
            generation: s.identity().generation,
            previous: None,
            change: DecisionChange::Confirm {
                source: block,
                revision: 1,
                dependencies: [(k, 1)].into(),
                summary: "私人决定".into(),
                scope: "客户端".into(),
            },
        },
    )?;
    let mut target_doc = |title: &str| -> Result<_> {
        let doc = w.create(title)?;
        let view = w.open(doc)?;
        let task = || {
            Edit::Insert(
                Default::default(),
                Content {
                    kind: Kind::Task { done: false },
                    ..Content::from("同名任务")
                },
            )
        };
        w.edit(view, 0, vec![task(), task()])?;
        save_view(s, &mut w, view)?;
        let d = w.session(view)?.doc();
        Ok((doc, view, d.blocks[0].id, d.blocks[1].id))
    };
    let (target, to, b, b2) = target_doc("客户端")?;
    let (third, _, c, _) = target_doc("无关文档")?;
    Ok(CrossFixture {
        w,
        from,
        to,
        source,
        target,
        decision,
        block,
        k,
        b,
        b2,
        third,
        c,
    })
}
impl CrossFixture {
    fn preview(&self, s: &NoteService) -> Result<CrossPreview> {
        s.preview_cross(
            self.decision,
            self.target,
            self.b,
            "客户端仅计数".into(),
            None,
        )
    }
    fn change(&mut self, s: &NoteService, view: ViewId, edit: Edit) -> Result<()> {
        self.w
            .edit(view, self.w.session(view)?.doc().revision, vec![edit])?;
        save_view(s, &mut self.w, view)
    }
}

#[test]
fn cross_approval_is_an_atomic_owner_only_request() -> Result<()> {
    let dir = tempdir()?;
    let s = Arc::new(NoteService::create(dir.path())?);
    let f = cross_fixture(&s)?;
    let expired = f.preview(&s)?;
    let counter = std::sync::atomic::AtomicU32::new(0);
    assert!(
        s.store
            .record_until(
                f.source,
                Event::Cross(Box::new(expired.record.clone())),
                Some(libraline_store::Permit {
                    deadline: Instant::now() + std::time::Duration::from_secs(60),
                    connected: Box::new(move || counter
                        .fetch_add(1, std::sync::atomic::Ordering::Relaxed)
                        == 0)
                })
            )
            .is_err()
    );
    assert!(s.history(None)?.access.cross.is_empty());
    let a = f.preview(&s)?;
    let b = f.preview(&s)?;
    let before = s.history(None)?;
    let barrier = Arc::new(std::sync::Barrier::new(2));
    let jobs = [a, b].map(|preview| {
        let s = s.clone();
        let barrier = barrier.clone();
        std::thread::spawn(move || {
            barrier.wait();
            (s.approve_cross(&preview), preview)
        })
    });
    let mut ok = jobs
        .into_iter()
        .map(|j| j.join().unwrap())
        .filter(|(result, _)| result.is_ok())
        .collect::<Vec<_>>();
    assert_eq!(ok.len(), 1);
    let (seq, p) = ok.pop().unwrap();
    let seq = seq?;
    let x = &p.record;
    assert_eq!(seq, before.seq + 1);
    assert_eq!(s.approve_cross(&p)?, seq);
    let mut altered = p.clone();
    altered.record.summary.push('改');
    assert!(s.approve_cross(&altered).is_err());
    assert!(
        s.store
            .record(f.source, Event::Cross(Box::new(altered.record)))
            .is_err()
    );
    assert_eq!(s.selectable_cross(f.target, f.b)?, [x.clip()]);
    assert!(s.selectable_cross(f.target, f.b2)?.is_empty());
    assert!(s.selectable_cross(f.third, f.c)?.is_empty());
    let h = s.history(None)?;
    assert_eq!(h.seq, seq);
    s.store.assert_direct_heads(&h)?;
    assert_eq!(before.snapshot.docs, h.snapshot.docs);
    assert_eq!(h.note_revisions[&f.source], seq);
    assert_eq!(h.note_revisions[&f.target], seq);
    assert_eq!(h.note_revisions[&f.third], before.note_revisions[&f.third]);
    assert_eq!(h.versions[&f.source], before.versions[&f.source]);
    assert_eq!(h.versions[&f.target].block(x.id), Some(1));
    assert_eq!(h.versions[&f.target].block(f.k), None);
    assert_eq!(h.versions[&f.target].block(f.block), None);
    assert_eq!(h.cross_current(x.id, x.generation), Some(x));
    assert_eq!(s.history(Some(seq))?.access.cross, h.access.cross);
    assert!(s.history(Some(seq - 1))?.access.cross.is_empty());
    for (doc, task) in [(f.target, f.b), (f.target, f.b2), (f.third, f.c)] {
        let peer = s.register_peer()?;
        let plan = s.preview(&peer, doc, task)?;
        assert!(!plan.grant().clips.contains(&x.clip()));
        s.approve(plan)?;
        assert!(s.visible(&peer, x.id, None).is_none());
    }
    let out = tempdir()?;
    let dest = tempdir()?;
    NoteService::restore_backup(&s.backup(out.path())?, dest.path())?;
    let other = NoteService::open(dest.path())?;
    assert!(other.approve_cross(&p).is_err());
    let restored = other.history(None)?;
    other.store.assert_direct_heads(&restored)?;
    assert_eq!(h.access.cross, restored.access.cross);
    assert!(
        restored
            .cross_current(x.id, other.identity().generation)
            .is_none()
    );
    assert!(f.preview(&other).is_err());
    Ok(())
}

#[test]
fn cross_preview_rechecks_both_notes_and_only_pins_relevant_blocks() -> Result<()> {
    for fault in [
        "source",
        "target",
        "complete",
        "dependency",
        "index",
        "date",
        "replace",
    ] {
        let dir = tempdir()?;
        let s = NoteService::create(dir.path())?;
        let mut f = cross_fixture(&s)?;
        let p = f.preview(&s)?;
        assert!(
            s.preview_cross(f.decision, f.third, f.b, "错误目标".into(), None)
                .is_err()
        );
        assert!(
            s.preview_cross(f.decision, f.target, f.b, "file:private".into(), None)
                .is_err()
        );
        match fault {
            "source" => f.change(&s, f.from, Edit::Replace(f.block, 0..0, "改".into()))?,
            "dependency" => f.change(&s, f.from, Edit::Replace(f.k, 0..0, "改".into()))?,
            "target" => f.change(&s, f.to, Edit::Replace(f.b, 0..0, "改".into()))?,
            "complete" => f.change(&s, f.to, Edit::SetKind(f.b, Kind::Task { done: true }))?,
            "index" => s.store.clear_recall()?,
            "date" => {
                s.approve_cross(&p)?;
                s.schedule(
                    f.target,
                    libraline_core::access::Schedule {
                        task: f.b,
                        revision: 1,
                        previous: None,
                        day: Some("2026-12-31".parse()?),
                    },
                )?;
                assert!(
                    s.history(None)?
                        .cross_current(p.record.id, s.identity().generation)
                        .is_some()
                );
                continue;
            }
            _ => {
                s.approve_cross(&p)?;
                let next = s.preview_cross(
                    f.decision,
                    f.target,
                    f.b,
                    "客户端摘要".into(),
                    Some(p.record.id),
                )?;
                let seq = s.approve_cross(&next)?;
                let h = s.history(None)?;
                assert_eq!(h.access.cross_ended[&p.record.id], seq);
                assert!(
                    h.cross_current(next.record.id, s.identity().generation)
                        .is_some()
                );
                continue;
            }
        }
        let before = s.history(None)?;
        assert!(s.approve_cross(&p).is_err());
        let after = s.history(None)?;
        assert_eq!(before.snapshot, after.snapshot);
        assert_eq!(before.seq, after.seq);
        assert_eq!(before.note_revisions, after.note_revisions);
        assert!(after.access.cross.is_empty());
    }
    Ok(())
}

#[test]
fn cross_two_interleaved_saves_do_not_publish_stale_preview() -> Result<()> {
    for reverse in [false, true] {
        let dir = tempdir()?;
        let s = NoteService::create(dir.path())?;
        let mut f = cross_fixture(&s)?;
        let preview = f.preview(&s)?;
        let base = s.history(None)?;
        let mut order = [(f.from, f.source), (f.to, f.target)];
        if reverse {
            order.reverse()
        }
        for (index, (view, id)) in order.into_iter().enumerate() {
            f.change(&s, view, Edit::Rename(format!("改名 {index}")))?;
            let h = s.history(None)?;
            assert_eq!(h.note_revisions[&id], base.seq + 1 + index as u64);
            s.store.assert_direct_heads(&h)?;
        }
        let before = s.history(None)?;
        assert!(s.approve_cross(&preview).is_err());
        s.store.assert_direct_heads(&before)?;
        assert_eq!(s.store.committed_sequence()?, base.seq + 2);
        let preview = f.preview(&s)?;
        let seq = s.approve_cross(&preview)?;
        let replay = s.history(Some(seq))?;
        s.store.assert_direct_heads(&replay)?;
        assert_eq!(replay.note_revisions[&f.source], seq);
        assert_eq!(replay.note_revisions[&f.target], seq);
        let dest = tempdir()?;
        let out = tempdir()?;
        NoteService::restore_backup(&s.backup(out.path())?, dest.path())?;
        Store::open_v3(dest.path())?.assert_direct_heads(&replay)?;
        let restored = NoteService::open(dest.path())?;
        let isolated = restored.history(None)?;
        restored.store.assert_direct_heads(&isolated)?;
        assert!(isolated.access.cross_ended.contains_key(&preview.record.id));
    }
    Ok(())
}

#[test]
fn cross_end_is_selective_and_permanent() -> Result<()> {
    use libraline_core::memory::{DecisionChange, OwnerDecision};
    for change in [
        "source", "dep", "target", "withdraw", "replace", "stop", "lock", "restart",
    ] {
        let dir = tempdir()?;
        let s = NoteService::create(dir.path())?;
        let mut f = cross_fixture(&s)?;
        let x = f.preview(&s)?;
        let first = s.approve_cross(&x)?;
        let y = s.preview_cross(f.decision, f.third, f.c, "另一条".into(), None)?;
        s.approve_cross(&y)?;
        f.change(&s, f.to, Edit::Replace(f.b2, 0..0, "无关".into()))?;
        f.change(&s, f.from, Edit::Rename("仅标题".into()))?;
        assert_eq!(s.selectable_cross(f.target, f.b)?.len(), 1);
        let previous = s.history(None)?;
        let before = previous.note_revisions[&f.third];
        let current = previous.access.decisions[&f.decision].last().unwrap();
        match change {
            "source" => {
                f.change(&s, f.from, Edit::Replace(f.block, 0..0, "改".into()))?;
                f.change(&s, f.from, Edit::Replace(f.block, 0..1, "".into()))?;
            }
            "dep" => f.change(&s, f.from, Edit::Replace(f.k, 0..0, "改".into()))?,
            "target" => f.change(&s, f.to, Edit::Replace(f.b, 0..0, "改".into()))?,
            "stop" => s.stop_cross(x.record.id)?,
            "lock" => s.lock_access(),
            "restart" => {
                drop(s);
                let reopened = NoteService::open(dir.path())?;
                assert_eq!(reopened.history(None)?.access.cross_ended.len(), 2);
                assert!(reopened.approve_cross(&x).is_err());
                continue;
            }
            _ => {
                s.decide(
                    f.source,
                    OwnerDecision {
                        id: f.decision,
                        previous: Some(current.version),
                        generation: s.identity().generation,
                        change: if change == "withdraw" {
                            DecisionChange::Withdraw
                        } else {
                            DecisionChange::Confirm {
                                source: f.block,
                                revision: 1,
                                dependencies: current.dependencies.clone(),
                                summary: "替代".into(),
                                scope: "客户端".into(),
                            }
                        },
                    },
                )?;
            }
        }
        let after = s.history(None)?;
        s.store.assert_direct_heads(&after)?;
        assert!(
            after.access.cross_ended.contains_key(&x.record.id),
            "{change}"
        );
        if change != "lock" {
            assert_eq!(s.approve_cross(&x)?, first)
        }
        assert!(s.selectable_cross(f.target, f.b)?.is_empty());
        let unaffected = matches!(change, "target" | "stop");
        assert_eq!(!s.selectable_cross(f.third, f.c)?.is_empty(), unaffected);
        if unaffected {
            assert_eq!(after.note_revisions[&f.third], before)
        }
        s.store.rebuild_recall()?;
        assert_eq!(after.seq, s.history(None)?.seq);
        assert!(s.selectable_cross(f.target, f.b)?.is_empty());
    }
    Ok(())
}

#[test]
fn cross_expiry_failure_crash_and_clock_regression() -> Result<()> {
    for mode in ["utc", "sleep", "rollback", "missing", "backwards", "crash"] {
        let dir = tempdir()?;
        let s = NoteService::create(dir.path())?;
        let f = cross_fixture(&s)?;
        let clock = LeaseClock::default();
        s.live.lock().unwrap().lease_clock = clock.clone();
        let t = now() * 1_000_000_000;
        let feed = |sample| clock.0.lock().unwrap().sample = Some(sample);
        feed(Some((t, 100)));
        let x = f.preview(&s)?;
        s.approve_cross(&x)?;
        assert_eq!(s.selectable_cross(f.target, f.b)?.len(), 1);
        feed(Some((t + 1, 110)));
        assert!(x.lease.valid());
        let duration = 1_800_000_000_000;
        feed(match mode {
            "utc" => Some((t + duration, 200)),
            "sleep" => Some((t + 2, 100 + duration)),
            "missing" => None,
            "backwards" => Some((t + 2, 105)),
            _ => Some((t, 201)),
        });
        s.live.lock().unwrap().fail_end = true;
        assert!(s.flush_expired().is_err());
        assert!(!x.lease.valid());
        assert!(s.live.lock().unwrap().cross.is_empty());
        assert!(s.store.history(None)?.access.cross_ended.is_empty());
        feed(Some((t, 100)));
        if mode == "crash" {
            drop(s);
            let reopened = NoteService::open(dir.path())?;
            assert!(
                reopened
                    .history(None)?
                    .access
                    .cross_ended
                    .contains_key(&x.record.id)
            );
            assert!(reopened.selectable_cross(f.target, f.b)?.is_empty());
        } else {
            s.live.lock().unwrap().fail_end = false;
            s.flush_expired()?;
            let seq = s.history(None)?.seq;
            s.stop_cross(x.record.id)?;
            assert_eq!(s.store.record(f.source, Event::EndCross(x.record.id))?, seq);
            assert_eq!(s.history(None)?.seq, seq);
            assert!(s.selectable_cross(f.target, f.b)?.is_empty());
        }
    }
    Ok(())
}

#[test]
fn cross_descendants_cannot_be_republished_or_close_an_open_question() -> Result<()> {
    check_descendants(false)?;
    check_descendants(true)
}

fn check_descendants(failed_stop: bool) -> Result<()> {
    use libraline_core::{
        collaboration::{Append, Propose, Report, Submission},
        review::Action,
        workflow::State,
    };
    let dir = tempdir()?;
    let s = NoteService::create(dir.path())?;
    let mut f = cross_fixture(&s)?;
    let x = f.preview(&s)?;
    s.approve_cross(&x)?;
    let peer = s.register_peer()?;
    let mut g = s.preview(&peer, f.target, f.b)?.grant;
    g.expires = x.record.expires;
    g.clips.push(x.record.clip());
    g.write = true;
    let permit = || {
        let lease = x.lease.clone();
        Some(libraline_store::Permit {
            deadline: Instant::now() + std::time::Duration::from_secs(60),
            connected: Box::new(move || lease.valid()),
        })
    };
    s.store
        .record_until(f.target, Event::Approve(g.clone()), permit())?;
    let vector = g.vector();
    let mut ids = vec![];
    for n in 0..5 {
        let op_id = format!("{}.test{n}", g.id);
        let submission = if n < 3 {
            Submission::Propose(Propose {
                evidence_handle: None,
                block_id: f.b,
                expected_rev: 1,
                suggestion: "源摘要".into(),
                next_step: "查看".into(),
                op_id,
                read_set: vector.clone(),
                dependency_vector: vector.clone(),
            })
        } else {
            Submission::Append(Append {
                parent_block_id: f.b,
                expected_rev: 1,
                kind: if n == 3 {
                    Report::Question
                } else {
                    Report::Result
                },
                text: "未决结果".into(),
                op_id,
                dependency_vector: vector.clone(),
            })
        };
        let id = fresh()?;
        s.store.record_until(
            f.target,
            Event::Submit(Box::new(libraline_core::collaboration::Child {
                id,
                revision: 1,
                actor: g.actor,
                grant: g.id,
                task: g.task,
                at: now(),
                submission,
                hash: String::new(),
                stale_at_commit: false,
            })),
            permit(),
        )?;
        ids.push(id)
    }
    let h = s.history(None)?;
    let target = f.target;
    let card = |id| h.access.card(id, &h.versions[&target]).unwrap();
    s.review(
        f.target,
        &card(ids[0]),
        1,
        Action::Accept,
        "下游决定".into(),
    )?;
    s.review(f.target, &card(ids[1]), 1, Action::Reply, "下游答复".into())?;
    let after = s.history(None)?;
    let v = &after.versions[&f.target];
    let accepted = after.access.card(ids[0], v).unwrap();
    let decision = accepted.decision().unwrap().decision.unwrap();
    use libraline_core::{memory::MemoryKind, workflow::Change};
    let kind = || -> Result<_> {
        Ok(s.owner_memory("下游决定")?
            .into_iter()
            .find(|r| r.decision == Some(decision))
            .context("缺失下游决定")?
            .kind)
    };
    assert_eq!(kind()?, MemoryKind::Current);
    let reply = after.access.reviews[&ids[1]][0].reply.unwrap();
    assert!(after.access.reply_clip(f.b, reply, v).is_none());
    assert!(
        s.share(f.target, &accepted, f.b2, 1, "再发".into())
            .is_err()
    );
    assert!(
        s.preview_cross(decision, f.third, f.c, "再发".into(), None)
            .is_err()
    );
    assert!(
        !after
            .access
            .candidates(f.target, v)
            .iter()
            .any(|c| c.identity.source == ids[4])
    );
    s.revoke(g.id)?;
    assert!(s.history(None)?.access.handoff_items(f.b, v).is_empty());
    let third = s.register_peer()?;
    s.approve(s.preview(&third, f.third, f.c)?)?;
    let pause = |change| {
        s.transition(
            f.third,
            f.c,
            s.history(None)?.note_revisions[&f.third],
            change,
            "独立任务".into(),
        )
    };
    let healthy = pause(Change::Pause)?;
    assert!(
        healthy
            .access
            .current_decision(
                decision,
                s.identity().generation,
                &healthy.versions[&target]
            )
            .is_some()
    );
    if failed_stop {
        s.live.lock().unwrap().fail_end = true;
        assert!(s.stop_cross(x.record.id).is_err());
        let pending = pause(Change::Resume)?;
        assert!(
            pending
                .access
                .current_decision(
                    decision,
                    s.identity().generation,
                    &pending.versions[&target]
                )
                .is_none()
        );
        assert!(
            pending
                .access
                .card(ids[2], &pending.versions[&target])
                .unwrap()
                .stale
        );
        assert_eq!(kind()?, MemoryKind::History);
        s.live.lock().unwrap().fail_end = false;
    }
    f.change(&s, f.from, Edit::Replace(f.k, 0..0, "改".into()))?;
    let end = s.history(None)?;
    let v = &end.versions[&f.target];
    assert!(end.access.card(ids[2], v).unwrap().stale);
    assert!(
        end.access
            .current_decision(decision, s.identity().generation, v)
            .is_none()
    );
    assert!(
        s.review(f.target, &card(ids[2]), 1, Action::Accept, "晚到".into())
            .is_err()
    );
    assert_eq!(end.access.state(f.b, v), State::Question);
    Ok(())
}

#[test]
fn cross_revocation_drops_live_before_waiting_for_delivery() -> Result<()> {
    use std::sync::{Barrier, mpsc};
    use std::time::Duration;
    let dir = tempdir()?;
    let s = Arc::new(NoteService::create(dir.path())?);
    let f = cross_fixture(&s)?;
    let x = f.preview(&s)?;
    s.approve_cross(&x)?;
    let id = x.record.id;
    let gate = Arc::new(Barrier::new(2));
    let (send, recv) = mpsc::channel();
    let locked = {
        let s = s.clone();
        let gate = gate.clone();
        std::thread::spawn(move || {
            s.store.with_committed(|h| {
                assert!(!h.access.cross_ended.contains_key(&id));
                gate.wait();
                recv.recv_timeout(Duration::from_secs(5)).unwrap();
            })
        })
    };
    gate.wait();
    let end = {
        let s = s.clone();
        std::thread::spawn(move || s.stop_cross(id))
    };
    let deadline = Instant::now() + Duration::from_secs(3);
    loop {
        if let Ok(live) = s.live.try_lock()
            && live.pending.contains_key(&id)
        {
            assert!(!live.cross.contains_key(&id));
            break;
        }
        assert!(Instant::now() < deadline);
        std::thread::yield_now()
    }
    send.send(())?;
    locked.join().unwrap()?;
    end.join().unwrap()?;
    assert!(!x.lease.valid());
    let y = f.preview(&s)?;
    s.approve_cross(&y)?;
    s.stop_cross(y.record.id)?;
    s.store
        .with_committed(|h| assert_eq!(h.access.cross_ended.len(), 2))?;
    Ok(())
}

#[test]
fn cross_expiry_observed_on_unrelated_writes() -> Result<()> {
    for (body, approved) in [(false, false), (false, true), (true, true)] {
        let dir = tempdir()?;
        let s = NoteService::create(dir.path())?;
        let mut f = cross_fixture(&s)?;
        let clock = LeaseClock::default();
        s.live.lock().unwrap().lease_clock = clock.clone();
        let t = now() * 1_000_000_000;
        let feed = |utc, ticks| clock.0.lock().unwrap().sample = Some(Some((utc, ticks)));
        feed(t, 100);
        let x = f.preview(&s)?;
        if approved {
            s.approve_cross(&x)?;
        }
        feed(t + 1_800_000_000_000, 200);
        if body {
            f.change(&s, f.to, Edit::Replace(f.b2, 0..0, "旁支".into()))?;
        } else {
            s.schedule(
                f.third,
                libraline_core::access::Schedule {
                    task: f.c,
                    revision: 1,
                    previous: None,
                    day: Some("2028-02-29".parse()?),
                },
            )?;
        }
        feed(t + 1, 300);
        if !approved {
            assert!(s.approve_cross(&x).is_err());
            assert!(s.history(None)?.access.cross.is_empty());
            continue;
        }
        assert!(s.selectable_cross(f.target, f.b)?.is_empty());
        assert!(
            s.history(None)?
                .access
                .cross_ended
                .contains_key(&x.record.id)
        );
    }
    Ok(())
}

#[test]
fn cross_failed_stop_keeps_other_target_available() -> Result<()> {
    let dir = tempdir()?;
    let s = NoteService::create(dir.path())?;
    let f = cross_fixture(&s)?;
    let x = f.preview(&s)?;
    s.approve_cross(&x)?;
    let y = s.preview_cross(f.decision, f.third, f.c, "独立".into(), None)?;
    s.approve_cross(&y)?;
    let before = s.selectable_cross(f.third, f.c)?;
    assert_eq!(before.len(), 1);
    s.live.lock().unwrap().fail_end = true;
    assert!(s.stop_cross(x.record.id).is_err());
    assert!(s.selectable_cross(f.target, f.b)?.is_empty());
    assert_eq!(s.selectable_cross(f.third, f.c)?, before);
    s.preview_cross(f.decision, f.third, f.c, "新版".into(), Some(y.record.id))?;
    s.live.lock().unwrap().fail_end = false;
    s.flush_expired()?;
    assert_eq!(s.selectable_cross(f.third, f.c)?, before);
    Ok(())
}

#[test]
fn cross_rollback_preserves_high_water_across_missing_samples() -> Result<()> {
    let dir = tempdir()?;
    let s = NoteService::create(dir.path())?;
    let f = cross_fixture(&s)?;
    let clock = LeaseClock::default();
    s.live.lock().unwrap().lease_clock = clock.clone();
    let t = now() * 1_000_000_000;
    let feed = |sample| clock.0.lock().unwrap().sample = Some(sample);
    feed(Some((t + 5, 100)));
    let x = f.preview(&s)?;
    for sample in [
        None,
        Some((t, 105)),
        Some((t, 106)),
        Some((t + 6, 101)),
        Some((t + 5, 107)),
    ] {
        feed(sample);
        assert!(f.preview(&s).is_err());
    }
    feed(Some((t + 7, 108)));
    assert!(s.approve_cross(&x).is_err());
    s.approve_cross(&f.preview(&s)?)?;
    Ok(())
}

#[test]
fn cross_index_loss_freezes_even_after_an_unrelated_save() -> Result<()> {
    let dir = tempdir()?;
    let s = NoteService::create(dir.path())?;
    let mut f = cross_fixture(&s)?;
    let x = f.preview(&s)?;
    s.approve_cross(&x)?;
    s.store.remove_projection_row()?;
    assert!(s.selectable_cross(f.target, f.b)?.is_empty());
    f.change(&s, f.to, Edit::Replace(f.b2, 0..0, "旁支".into()))?;
    s.schedule(
        f.third,
        libraline_core::access::Schedule {
            task: f.c,
            revision: 1,
            previous: None,
            day: Some("2028-02-29".parse()?),
        },
    )?;
    assert!(s.history(None)?.recall.is_none());
    assert!(s.owner_memory("").is_err());
    assert!(s.selectable_cross(f.target, f.b)?.is_empty());
    s.rebuild_recall()?;
    assert_eq!(s.selectable_cross(f.target, f.b)?.len(), 1);
    s.store.clear_recall()?;
    assert!(s.selectable_cross(f.target, f.b)?.is_empty());
    f.change(&s, f.to, Edit::Replace(f.b2, 0..0, "无关".into()))?;
    assert!(s.selectable_cross(f.target, f.b)?.is_empty());
    assert!(s.history(None)?.access.frozen.contains(&x.record.id));
    s.stop_cross(x.record.id)?;
    s.rebuild_recall()?;
    assert!(s.selectable_cross(f.target, f.b)?.is_empty());
    Ok(())
}

#[test]
fn cross_in_flight_delivery_revalidates_before_sending() -> Result<()> {
    use serde_json::json;
    for mode in ["stop", "edit", "clock", "index", "write", "replace"] {
        let dir = tempdir()?;
        let s = NoteService::create(dir.path())?;
        let mut f = cross_fixture(&s)?;
        let x = f.preview(&s)?;
        s.approve_cross(&x)?;
        let key = x.record.id;
        let p = s.register_peer()?;
        let mut preview = s.preview(&p, f.target, f.b)?;
        preview.toggle(
            preview
                .options()
                .iter()
                .position(|c| c.block == key)
                .unwrap(),
        )?;
        preview.toggle_write();
        let g = preview.grant().clone();
        s.approve(preview)?;
        let u = s.register_peer()?;
        s.approve(s.preview(&u, f.third, f.c)?)?;
        let third_task = f.c;
        let unrelated = || {
            s.project(&u, |v| {
                crate::query::Queries::default().call(
                    &v,
                    "ll_task_context",
                    json!({"task_block_id":third_task}),
                )
            })
        };
        let before = unrelated().unwrap();
        assert!(s.visible(&p, key, None).is_some());
        let op = format!("{}.test", g.id);
        let (name, args) = if mode == "write" {
            (
                "ll_block_append_child",
                json!({"parent_block_id":f.b,"expected_rev":1,"kind":"progress","text":"已看","op_id":op,"dependency_vector":g.vector()}),
            )
        } else {
            (
                "ll_memory_recall",
                json!({"task_block_id":f.b,"query":x.record.summary}),
            )
        };
        crate::ipc::assert_blocked_delivery(&s, &p, name, args, || match mode {
            "edit" => f
                .change(&s, f.from, Edit::Replace(f.k, 0..0, "改".into()))
                .unwrap(),
            "clock" => {
                x.lease.clock.0.lock().unwrap().sample =
                    Some(Some((x.record.expires * 1_000_000_000, x.lease.start + 1)))
            }
            "index" => s.store.remove_projection_row().unwrap(),
            "replace" => {
                let next = s
                    .preview_cross(f.decision, f.target, f.b, "变更".into(), Some(key))
                    .unwrap();
                s.approve_cross(&next).unwrap();
            }
            _ => {
                s.live.lock().unwrap().fail_end = true;
                assert!(s.stop_cross(key).is_err());
            }
        })?;
        assert!(s.visible(&p, key, None).is_none());
        assert_eq!(
            s.audit(g.generation, g.actor, &op)?.is_some(),
            mode == "write"
        );
        assert_eq!(unrelated().unwrap(), before);
    }
    Ok(())
}

#[test]
fn cross_cancel_queued_approval_and_write_before_commit() -> Result<()> {
    use libraline_core::collaboration::{Propose, Submission};
    use std::time::Duration;
    for approval in [true, false] {
        for mode in ["stop", "revoke", "lock", "disconnect"] {
            let dir = tempdir()?;
            let s = Arc::new(NoteService::create(dir.path())?);
            let f = cross_fixture(&s)?;
            let x = f.preview(&s)?;
            s.approve_cross(&x)?;
            let key = x.record.id;
            let p = s.register_peer()?;
            let mut preview = s.preview(&p, f.target, f.b)?;
            preview.toggle(
                preview
                    .options()
                    .iter()
                    .position(|c| c.block == key)
                    .unwrap(),
            )?;
            preview.toggle_write();
            let g = preview.grant().clone();
            if !approval {
                s.approve(preview.clone())?;
            }
            let grant = g.id;
            let hold = s.store.pause();
            let worker = {
                let s = s.clone();
                let p = p.clone();
                std::thread::spawn(move || {
                    if approval {
                        return s.approve(preview);
                    }
                    s.contribute(
                        &p,
                        Submission::Propose(Propose {
                            evidence_handle: None,
                            block_id: g.task,
                            expected_rev: 1,
                            suggestion: "排队".into(),
                            next_step: "核对".into(),
                            op_id: format!("{grant}.queued"),
                            read_set: g.vector(),
                            dependency_vector: g.vector(),
                        }),
                    )
                })
            };
            let start = Instant::now();
            loop {
                if let Ok(live) = s.live.try_lock()
                    && Arc::weak_count(&live.find(&p).unwrap().lifetime) > 0
                {
                    break;
                }
                assert!(start.elapsed() < Duration::from_secs(5), "writer held Live");
                std::thread::yield_now();
            }
            // Queue an unrelated ordinary approval and a competing read behind
            // the same stalled writer before invoking cancellation.
            let other = s.register_peer()?;
            let plain = s.preview(&other, f.target, f.b2)?;
            let background = {
                let s = s.clone();
                std::thread::spawn(move || s.approve(plain))
            };
            loop {
                if let Ok(live) = s.live.try_lock()
                    && live.find(&other).unwrap().approving.is_some()
                {
                    break;
                }
                assert!(
                    start.elapsed() < Duration::from_secs(5),
                    "ordinary approval held Live"
                );
                std::thread::yield_now();
            }
            let reader = {
                let s = s.clone();
                let p = p.clone();
                std::thread::spawn(move || s.visible(&p, key, None))
            };
            let stop = {
                let s = s.clone();
                let p = p.clone();
                std::thread::spawn(move || match mode {
                    "stop" => s.stop_cross(key),
                    "revoke" => s.revoke(grant),
                    "lock" => {
                        s.lock_access();
                        Ok(())
                    }
                    _ => {
                        s.disconnect(&p);
                        Ok(())
                    }
                })
            };
            loop {
                if let Ok(live) = s.live.try_lock()
                    && (!live.cross.contains_key(&key) || live.find(&p).is_none())
                {
                    break;
                }
                assert!(
                    start.elapsed() < Duration::from_secs(5),
                    "revocation stalled"
                );
                std::thread::yield_now();
            }
            drop(hold);
            assert!(worker.join().unwrap().is_err());
            assert!(reader.join().unwrap().is_none());
            assert_eq!(background.join().unwrap().is_ok(), mode != "lock");
            stop.join().unwrap()?;
            let h = s.history(None)?;
            assert!(h.access.children.is_empty());
            assert_eq!(h.access.grants.contains_key(&grant), !approval);
        }
    }
    Ok(())
}

#[test]
fn cross_interrupted_after_commit_releases_the_writer_slot() -> Result<()> {
    for mode in ["disconnect", "revoke", "lock", "stop"] {
        let dir = tempdir()?;
        let s = NoteService::create(dir.path())?;
        let f = cross_fixture(&s)?;
        let x = f.preview(&s)?;
        s.approve_cross(&x)?;
        let p = s.register_peer()?;
        let mut preview = s.preview(&p, f.target, f.b)?;
        preview.toggle(
            preview
                .options()
                .iter()
                .position(|c| c.block == x.record.id)
                .unwrap(),
        )?;
        preview.toggle_write();
        let grant = preview.grant().id;
        assert!(
            s.bind_approval(preview, || match mode {
                "disconnect" => s.disconnect(&p),
                "revoke" => s.revoke(grant).unwrap(),
                "lock" => s.lock_access(),
                _ => s.stop_cross(x.record.id).unwrap(),
            })
            .is_err()
        );
        let h = s.history(None)?;
        assert!(h.access.grants.contains_key(&grant));
        assert!(h.access.ended.contains(&grant));
        let mut next = s.preview(&s.register_peer()?, f.target, f.b)?;
        next.toggle_write();
        s.approve(next)?;
    }
    Ok(())
}

#[test]
fn ll32_restore_child() -> Result<()> {
    let Some(root) = std::env::var_os("LL32_RESTORE") else {
        return Ok(());
    };
    let root = Path::new(&root);
    let dest = root.join("copy");
    NoteService::restore_backup(&root.join("workspace.json"), &dest)?;
    let owner = NoteService::open(&dest)?;
    let h = owner.history(None)?;
    owner.store.assert_direct_heads(&h)?;
    assert!(
        h.access
            .cross
            .keys()
            .all(|id| h.access.cross_ended.contains_key(id))
    );
    assert!(h.access.grants.keys().all(|id| h.access.ended.contains(id)));
    assert!(owner.owner_memory("")?.iter().all(|r| matches!(
        r.kind,
        libraline_core::memory::MemoryKind::Original | libraline_core::memory::MemoryKind::History
    )));
    Ok(())
}

#[test]
fn ll32_four_recovery_points_preserve_history_without_regrant() -> Result<()> {
    use libraline_core::{
        collaboration::{Propose, Submission},
        memory::{DecisionChange, MemoryKind, OwnerDecision},
    };
    let original = tempdir()?;
    let s = NoteService::create(original.path())?;
    let f = cross_fixture(&s)?;
    let x = f.preview(&s)?;
    let id = x.record.id;
    let original_identity = s.identity();
    let capture = || -> Result<_> {
        let root = tempdir()?;
        let file = s.backup(root.path())?;
        let bytes = std::fs::read(file)?;
        Ok((root, bytes, s.history(None)?))
    };
    let before = capture()?;
    s.approve_cross(&x)?;
    let approved = capture()?;
    let p = s.register_peer()?;
    let mut preview = s.preview(&p, f.target, f.b)?;
    preview.toggle(
        preview
            .options()
            .iter()
            .position(|c| c.block == id)
            .unwrap(),
    )?;
    preview.toggle_write();
    let old = preview.grant().clone();
    s.approve(preview)?;
    let request = Submission::Propose(Propose {
        evidence_handle: None,
        block_id: f.b,
        expected_rev: 1,
        suggestion: "旧建议".into(),
        next_step: "核对".into(),
        read_set: old.vector(),
        dependency_vector: old.vector(),
        op_id: format!("{}.restore", old.id),
    });
    let child = s.contribute(&p, request.clone())?;
    let delegated = capture()?;
    s.stop_cross(id)?;
    let stopped = capture()?;
    let unchanged = stopped.1.clone();
    let mut generations = std::collections::BTreeSet::from([original_identity.generation]);
    for (root, bytes, history) in [before, approved, delegated, stopped] {
        let file = root.path().join("workspace.json");
        let dest = root.path().join("copy");
        std::fs::create_dir(&dest)?;
        let truncated = root.path().join("truncated.json");
        std::fs::write(&truncated, &bytes[..bytes.len() / 2])?;
        assert!(NoteService::restore_backup(&truncated, &dest).is_err());
        assert!(std::fs::read_dir(&dest)?.next().is_none());
        assert!(NoteService::restore_backup(&file, original.path()).is_err());
        let status = std::process::Command::new(std::env::current_exe()?)
            .args(["--exact", "policy::tests::ll32_restore_child"])
            .env("LL32_RESTORE", root.path())
            .status()?;
        assert!(status.success());
        let r = NoteService::open(&dest)?;
        assert_eq!(r.identity().workspace, original_identity.workspace);
        assert!(generations.insert(r.identity().generation));
        let h = r.history(None)?;
        assert_eq!(h.snapshot, history.snapshot);
        assert_eq!(h.access.decisions, history.access.decisions);
        assert_eq!(h.access.cross, history.access.cross);
        assert_eq!(h.access.grants, history.access.grants);
        assert_eq!(h.access.children, history.access.children);
        if h.access.children.contains_key(&child) {
            assert!(h.access.card(child, &h.versions[&f.target]).unwrap().stale);
        }
        let backup = tempdir()?;
        let archived: serde_json::Value =
            serde_json::from_slice(&std::fs::read(r.backup(backup.path())?)?)?;
        let old_bytes: serde_json::Value = serde_json::from_slice(&bytes)?;
        let inherited = old_bytes["payload"]["entries"].as_array().unwrap();
        assert_eq!(
            &archived["payload"]["entries"].as_array().unwrap()[..inherited.len()],
            inherited
        );
        assert_eq!(
            archived["payload"]["snapshot_sha256"],
            old_bytes["payload"]["snapshot_sha256"]
        );
        assert!(r.visible(&p, id, None).is_none());
        assert!(r.approve_cross(&x).is_err());
        assert!(r.contribute(&p, request.clone()).is_err());
        assert!(
            r.preview_cross(f.decision, f.target, f.b, "旧决定".into(), None)
                .is_err()
        );
        let prior = h.access.decisions[&f.decision].last().unwrap();
        r.decide(
            f.source,
            OwnerDecision {
                id: f.decision,
                previous: Some(prior.version),
                generation: r.identity().generation,
                change: DecisionChange::Confirm {
                    source: f.block,
                    revision: 1,
                    dependencies: prior.dependencies.clone(),
                    scope: "桌面".into(),
                    summary: "只用新规则".into(),
                },
            },
        )?;
        r.rebuild_recall()?;
        let current = r.owner_memory("")?;
        assert_eq!(
            current
                .iter()
                .filter(|row| row.kind == MemoryKind::Current)
                .count(),
            1
        );
        assert!(current.iter().all(|row| row.kind != MemoryKind::Candidate));
        let y = r.preview_cross(f.decision, f.target, f.b, "仅限新版".into(), None)?;
        r.approve_cross(&y)?;
        let fresh = r.register_peer()?;
        let mut selected = r.preview(&fresh, f.target, f.b)?;
        assert!(!selected.options().iter().any(|c| c.block == id));
        selected.toggle(
            selected
                .options()
                .iter()
                .position(|c| c.block == y.record.id)
                .unwrap(),
        )?;
        selected.toggle_write();
        r.approve(selected)?;
        let seq = r.history(None)?.seq;
        assert!(r.contribute(&fresh, request.clone()).is_err());
        assert_eq!(r.history(None)?.seq, seq);
        assert_eq!(
            r.project(&fresh, |v| v
                .memory
                .into_iter()
                .cloned()
                .collect::<Vec<_>>()),
            Some(vec![y.record.clip()])
        );
        assert_eq!(std::fs::read(file)?, bytes);
        drop(r);
        let reopened = NoteService::open(&dest)?;
        assert!(reopened.visible(&fresh, y.record.id, None).is_none());
        assert!(reopened.selectable_cross(f.target, f.b)?.is_empty());
        reopened
            .store
            .assert_direct_heads(&reopened.history(None)?)?;
    }
    assert_eq!(s.identity(), original_identity);
    assert_eq!(capture()?.1, unchanged);
    Ok(())
}

#[cfg(unix)]
#[test]
fn ll32_crash_writer() -> Result<()> {
    use std::sync::atomic::{AtomicI32, Ordering};
    let Some(path) = std::env::var_os("LL32_WRITE") else {
        return Ok(());
    };
    let mode = std::env::var("LL32_AT")?;
    let path = Path::new(&path);
    let fault = Arc::new(AtomicI32::new(0));
    let s = NoteService {
        evidence_enabled: false,
        requests: Default::default(),
        notifications: Default::default(),
        store: Store::open_with_fault(path, fault.clone())?,
        live: Default::default(),
    };
    let mut f = cross_fixture(&s)?;
    let x = f.preview(&s)?;
    let h = s.history(None)?;
    std::fs::write(
        path.join("before.json"),
        serde_json::to_vec(&(s.identity(), h.seq, &x.record))?,
    )?;
    if mode == "pre" {
        let checks = AtomicI32::new(0);
        s.store.record_until(
            f.source,
            Event::Cross(Box::new(x.record.clone())),
            Some(libraline_store::Permit {
                deadline: Instant::now() + std::time::Duration::from_secs(30),
                connected: Box::new(move || {
                    if checks.fetch_add(1, Ordering::SeqCst) == 1 {
                        // The journal entry, both heads and all indexes are staged.
                        std::process::exit(61)
                    }
                    true
                }),
            }),
        )?;
        panic!("missed pre-commit barrier");
    }
    if mode == "disk" {
        fault.store(28, Ordering::SeqCst);
        assert!(s.approve_cross(&x).is_err());
        assert!(s.stopped());
        std::process::exit(62)
    }
    s.approve_cross(&x)?;
    match mode.as_str() {
        "post" => std::process::exit(63),
        "stop" => {
            s.stop_cross(x.record.id)?;
            std::process::exit(64)
        }
        "end-full" => {
            fault.store(28, Ordering::SeqCst);
            assert!(s.stop_cross(x.record.id).is_err());
            assert!(!x.lease.valid());
            assert!(s.stopped());
            std::process::exit(65)
        }
        "queue" => {
            f.w.edit(f.to, 1, vec![Edit::Replace(f.b2, 0..0, "队列".into())])?;
            let q = s.prepare(f.w.session(f.to)?, Default::default())?;
            let hold = s.store.pause();
            let first = s.submit(q.clone())?;
            let start = Instant::now();
            while !first.started() {
                assert!(start.elapsed().as_secs() < 5);
                std::thread::yield_now();
            }
            let rest = (0..64)
                .map(|_| s.submit(q.clone()))
                .collect::<Result<Vec<_>>>()?;
            assert!(s.submit(q.clone()).is_err());
            assert!(s.stop_cross(x.record.id).is_err());
            assert!(!x.lease.valid());
            drop(hold);
            let receipt = first.recv_blocking()??;
            for ticket in rest {
                assert_eq!(ticket.recv_blocking()??, receipt);
            }
            assert_eq!(s.confirm(&q)?, Some(receipt));
            s.flush_expired()?;
            std::process::exit(66)
        }
        _ => unreachable!(),
    }
}

#[cfg(unix)]
#[test]
fn ll32_reopen_after_commit_exit_queue_and_disk_failure() -> Result<()> {
    for (mode, code, delta) in [
        ("pre", 61, 0),
        ("disk", 62, 0),
        ("post", 63, 1),
        ("stop", 64, 2),
        ("end-full", 65, 1),
        ("queue", 66, 3),
    ] {
        let dir = tempdir()?;
        let original = NoteService::create(dir.path())?.identity();
        let result = std::process::Command::new(std::env::current_exe()?)
            .args(["--exact", "policy::tests::ll32_crash_writer"])
            .env("LL32_WRITE", dir.path())
            .env("LL32_AT", mode)
            .status()?;
        assert_eq!(result.code(), Some(code), "{mode}");
        let (identity, seq, x): (Identity, u64, libraline_core::memory::Cross) =
            serde_json::from_slice(&std::fs::read(dir.path().join("before.json"))?)?;
        // Bypass checked_open's automatic cache rebuild for the FIRST inspection.
        let raw = Store::open_with_fault(dir.path(), Default::default())?;
        assert_eq!(original, identity);
        assert_eq!(raw.identity(), identity);
        let h = raw.history(None)?;
        raw.assert_direct_heads(&h)?;
        assert_eq!(h.seq, seq + delta, "{mode}");
        assert_eq!(h.access.cross.contains_key(&x.id), delta > 0);
        assert_eq!(h.access.cross_ended.contains_key(&x.id), delta >= 2);
        assert_eq!(h.snapshot.owners.contains_key(&x.id), delta > 0);
        assert_eq!(
            h.snapshot.docs[&x.target].revision,
            if mode == "queue" { 2 } else { 1 }
        );
        if delta > 0 {
            assert_eq!(h.access.cross[&x.id], (seq + 1, x.clone()));
            assert_eq!(h.note_revisions[&x.source], h.seq);
            assert_eq!(h.note_revisions[&x.target], h.seq);
            assert!(h.cross_ready);
        } else {
            assert_eq!(h.note_revisions[&x.source], x.source_seq);
            assert_eq!(h.note_revisions[&x.target], x.target_seq);
        }
        drop(raw);
        let reopened = NoteService::open(dir.path())?;
        assert!(reopened.selectable_cross(x.target, x.task)?.is_empty());
        let after = reopened.history(None)?;
        assert_eq!(after.seq, h.seq + u64::from(delta == 1));
        assert_eq!(after.access.cross_ended.len(), usize::from(delta > 0));
        reopened.store.assert_direct_heads(&after)?;
        reopened.rebuild_recall()?;
        assert_eq!(after.seq, reopened.history(None)?.seq);
        assert!(reopened.selectable_cross(x.target, x.task)?.is_empty());
    }
    Ok(())
}

#[test]
fn ll36_v4_cross_index_and_termination() -> Result<()> {
    let dir = tempdir()?;
    let s = NoteService::create_for(dir.path(), true)?;
    let f = cross_fixture(&s)?;
    let preview = f.preview(&s)?;
    let id = preview.record.id;
    s.approve_cross(&preview)?;
    s.owner_memory("")?;
    s.rebuild_recall()?;
    s.stop_cross(id)?;
    drop(s);
    let s = NoteService::open(dir.path())?;
    assert_eq!(s.schema(), 4);
    assert!(s.history(None)?.access.cross_ended.contains_key(&id));
    assert!(!s.owner_memory("")?.is_empty());
    Ok(())
}

fn git(path: &std::path::Path, args: &[&str]) -> String {
    let out = std::process::Command::new("/Applications/Xcode.app/Contents/Developer/usr/bin/git")
        .env_clear()
        .env("HOME", path.parent().unwrap())
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_ALLOW_PROTOCOL", "")
        .env("PATH", "/usr/bin:/bin")
        .current_dir(path)
        .args([
            "-c",
            "user.name=Test",
            "-c",
            "user.email=test@example.invalid",
            "-c",
            "core.hooksPath=/dev/null",
        ])
        .args(args)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{:?}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout).unwrap().trim().to_string()
}

#[test]
fn ll42_evidence_barriers_and_replay() -> Result<()> {
    use libraline_core::{
        access::{EvidenceChange, EvidenceEdit},
        evidence::{Algorithm, Anchor, EvidenceRef, Oid, Origin, Target},
        memory::{DecisionChange, OwnerDecision},
    };
    use std::num::NonZeroU64;
    let repo = tempdir()?;
    let root = repo.path().canonicalize()?;
    git(&root, &["init", "-q"]);
    git(&root, &["commit", "--allow-empty", "-m", "initial"]);
    let oid = Oid::new(Algorithm::Sha1, git(&root, &["rev-parse", "HEAD"]))?;
    for point in [
        "decide",
        "cross",
        "detach",
        "review",
        "revoke",
        "missing",
        "approving",
        "lock_share",
        "late_cancel",
        "outbound",
        "old_anchor",
        "late_wire",
        "late_identity",
        "late_tool",
        "confirm_identity",
        "confirm_close",
        "export_identity",
    ] {
        let dir = tempdir()?;
        let s = NoteService::create_for(dir.path(), true)?;
        let mut f = cross_fixture(&s)?;
        let anchor = Anchor {
            document: f.source,
            block: f.k,
            revision: NonZeroU64::MIN,
        };
        let generation = s.identity().generation;
        let verified_git = || {
            use libraline_adapter::tool::{Kind, Probe, diagnose};
            diagnose(Kind::Git, None, &Probe::default().ticket())
                .tool
                .expect("supported Git")
        };
        let selected = if point == "late_tool" {
            let git = verified_git();
            s.replace_git(Some(git.clone()))?;
            s.choose_git(&root, anchor, 1, git)?
        } else {
            s.choose_repository(&root, false, anchor, 1)?
        };
        let source = s.register_repository(selected.bind()?)?;
        let id = fresh()?;
        let attach = EvidenceEdit {
            request: fresh()?,
            generation,
            anchor,
            expected: 0,
            change: EvidenceChange::Attach {
                project: fresh()?,
                reference: Box::new(EvidenceRef::V1 {
                    id,
                    anchor,
                    observed_utc_ms: NonZeroU64::MIN,
                    origin: Origin::Observed {
                        binding: source.binding().clone(),
                        target: Box::new(Target::Commit { oid: oid.clone() }),
                    },
                }),
            },
        };
        let replace_root = || {
            std::fs::rename(root.join(".git"), root.join("original")).unwrap();
            git(&root, &["init", "-q"]);
        };
        let restore_root = || {
            std::fs::remove_dir_all(root.join(".git")).unwrap();
            std::fs::rename(root.join("original"), root.join(".git")).unwrap();
        };
        if point == "confirm_identity" || point == "confirm_close" {
            let before = s.history(None)?.seq;
            if point == "confirm_identity" {
                s.interrupt_source(|| s.edit_evidence(attach.clone()), replace_root);
                restore_root();
                assert!(s.registered_source(source.binding().id).is_none());
                assert!(s.edit_evidence(attach.clone()).is_err());
            } else {
                let panel = libraline_adapter::tool::Probe::default();
                let ticket = panel.ticket();
                s.interrupt_source(
                    || s.confirm_evidence(attach.clone(), ticket),
                    || drop(panel),
                );
                assert!(s.registered_source(source.binding().id).is_some());
                s.recheck_repository(&source)?;
            }
            assert_eq!(s.history(None)?.seq, before);
            continue;
        }
        s.edit_evidence(attach.clone())?;
        let h = s.history(None)?;
        assert!(
            h.access
                .current_decision(f.decision, generation, &h.versions[&f.source])
                .is_none()
        );
        let cmd = OwnerDecision {
            id: f.decision,
            generation,
            previous: Some(h.access.decisions[&f.decision].last().unwrap().version),
            change: DecisionChange::Confirm {
                source: f.block,
                revision: 1,
                dependencies: [(f.k, 1)].into(),
                summary: "核验固定版本".into(),
                scope: "客户端".into(),
            },
        };
        assert!(
            s.store
                .record(f.source, Event::Decide(Box::new(cmd.clone())))
                .is_err()
        );
        if point == "decide" {
            s.interrupt_verification(|| s.decide_at(f.source, cmd.clone(), Some(h.seq)));
            assert_eq!(h.seq, s.history(None)?.seq);
            s.edit_evidence(EvidenceEdit {
                request: fresh()?,
                generation,
                anchor,
                expected: 1,
                change: EvidenceChange::Detach(id),
            })?;
            assert!(s.decide_at(f.source, cmd.clone(), Some(h.seq)).is_err());
            assert!(s.decide(f.source, cmd).is_err());
            continue;
        }
        git(&root, &["commit", "--allow-empty", "-m", "advance"]);
        s.decide_at(f.source, cmd, Some(h.seq))?;
        let preview = f.preview(&s)?;
        let x = preview.record.id;
        if point == "cross" {
            s.interrupt_verification(|| s.approve_cross(&preview));
            assert!(!s.history(None)?.access.cross.contains_key(&x));
            continue;
        }
        if point == "late_cancel" {
            assert!(s.activate_cross(&preview, || s.requests.cancel()).is_err());
            assert!(!s.live.lock().unwrap().cross.contains_key(&x));
            assert!(s.store.history(None)?.access.cross_ended.contains_key(&x));
            assert!(!preview.lease.valid());
            continue;
        }
        s.approve_cross(&preview)?;
        if point == "old_anchor" {
            f.change(&s, f.from, Edit::Replace(f.k, 0..0, "改".into()))?;
            let draft = s.handoff(f.source, f.k)?;
            let out = tempdir()?;
            assert!(s.export_handoff(&draft, out.path()).is_err());
            assert_eq!(out.path().read_dir()?.count(), 0);
            let peer = s.register_peer()?;
            assert!(s.approve(s.preview(&peer, f.source, f.k)?).is_err());
            continue;
        }
        if matches!(
            point,
            "outbound" | "late_wire" | "late_identity" | "late_tool" | "export_identity"
        ) {
            let p = s.register_peer()?;
            let mut draft = s.handoff(f.target, f.b)?;
            draft.toggle(draft.options().iter().position(|o| o.block == x).unwrap())?;
            let out = tempdir()?;
            let path = s.export_handoff(&draft, out.path())?;
            assert_eq!(std::fs::read_to_string(&path)?, draft.markdown());
            s.approve(draft.bind(s.preview(&p, f.target, f.b)?)?)?;
            assert!(s.visible(&p, x, None).is_some());
            if matches!(point, "late_identity" | "late_tool" | "export_identity") {
                let other = tempdir()?;
                let other_root = other.path().canonicalize()?;
                git(&other_root, &["init", "-q"]);
                let independent = s.register_repository(
                    s.choose_repository(&other_root, false, anchor, 2)?.bind()?,
                )?;
                let EvidenceChange::Attach { reference, .. } = &attach.change else {
                    unreachable!()
                };
                let proof = source.observe(reference)?;
                if point == "late_tool" {
                    let panel = libraline_adapter::tool::Probe::default();
                    let review = source.for_review(panel.ticket());
                    assert!(review.selection().check().is_ok());
                    drop(panel);
                    assert!(matches!(
                        review.observe(reference),
                        Err(libraline_adapter::Failure::Cancelled)
                    ));
                    assert!(proof.live() && s.connected(&p) && s.visible(&p, x, None).is_some());
                    let old = s.selected_git().unwrap();
                    let pending = s.choose_git(&root, anchor, 3, old.clone())?;
                    let next = verified_git();
                    assert_eq!(
                        s.replace_git_until(Some(next.clone()), std::time::Instant::now()),
                        Err(libraline_adapter::Failure::Expired)
                    );
                    assert!(
                        old.active() && proof.live() && s.connected(&p) && pending.check().is_ok()
                    );
                    s.replace_git(Some(next.clone()))?;
                    assert!(!old.active() && !proof.live() && pending.check().is_err());
                    assert!(s.choose_git(&root, anchor, 4, old).is_err());
                    assert!(next.check().is_ok());
                } else {
                    if point == "export_identity" {
                        let late = tempdir()?;
                        // A new handoff uses the post-approval sequence.
                        let mut newer = s.handoff(f.target, f.b)?;
                        newer.toggle(newer.options().iter().position(|o| o.block == x).unwrap())?;
                        s.interrupt_source(|| s.export_handoff(&newer, late.path()), replace_root);
                        assert_eq!(late.path().read_dir()?.count(), 0);
                    } else {
                        replace_root();
                        assert!(s.recheck_repository(&source).is_err());
                    }
                    restore_root();
                }
                assert!(s.registered_source(source.binding().id).is_none());
                assert!(s.visible(&p, x, None).is_none());
                assert!(!s.connected(&p));
                assert!(s.registered_source(independent.binding().id).is_some());
                s.recheck_repository(&independent)?;
            } else if point == "late_wire" {
                assert_eq!(
                    s.project(&p, |view| {
                        assert!((view.allowed)());
                        s.requests.cancel();
                        (view.allowed)()
                    }),
                    Some(false)
                );
                s.live.lock().unwrap().fail_end = true;
                s.freeze_revoked_sources();
                assert!(s.visible(&p, x, None).is_none());
                assert!(!s.connected(&p));
                s.live.lock().unwrap().fail_end = false;
                s.flush_expired()?;
            } else {
                s.store.remove_projection_row()?;
                assert!(s.visible(&p, x, None).is_none());
                s.rebuild_recall()?;
                assert!(s.visible(&p, x, None).is_some());
                preview.lease.clock.0.lock().unwrap().sample = Some(Some((
                    preview.record.expires * 1_000_000_000,
                    preview.lease.start + 1,
                )));
                assert!(s.visible(&p, x, None).is_none());
                s.lock_access();
            }
            let late = tempdir()?;
            assert!(s.export_handoff(&draft, late.path()).is_err());
            assert_eq!(late.path().read_dir()?.count(), 0);
            assert_eq!(std::fs::read_to_string(path)?, draft.markdown());
            let backup = tempdir()?;
            let copy = tempdir()?;
            let saved = s.backup(backup.path())?;
            NoteService::restore_backup(&saved, copy.path())?;
            drop(s);
            for root in [dir.path(), copy.path()] {
                for enabled in [false, true] {
                    let reopened = NoteService::open_for(root, enabled)?;
                    assert!(
                        reopened
                            .handoff(f.target, f.b)?
                            .options()
                            .iter()
                            .all(|c| c.block != x)
                    );
                    let out = tempdir()?;
                    let preview = reopened.handoff(f.source, f.k)?;
                    assert!(reopened.export_handoff(&preview, out.path()).is_err());
                }
            }
            continue;
        }
        if point == "lock_share" {
            let target = s.history(None)?.snapshot.docs[&f.source]
                .blocks
                .iter()
                .find(|b| b.id != f.k && matches!(b.content.kind, Kind::Task { .. }))
                .unwrap()
                .id;
            let first = proposal(&s, &s.register_peer()?, f.source, f.k)?["first"].clone();
            s.review(
                f.source,
                &first,
                3,
                libraline_core::review::Action::Accept,
                "确认".into(),
            )?;
            let h = s.history(None)?;
            let card = h
                .access
                .card(first.child.id, &h.versions[&f.source])
                .unwrap();
            let share = s.share_at(f.source, &card, target, 1, "限定摘要".into(), Some(h.seq))?;
            assert!(s.share_enabled(share));
            assert!(
                s.handoff(f.source, target)?
                    .options()
                    .iter()
                    .any(|c| c.block == share)
            );
            s.lock_access();
            assert!(!s.share_enabled(share));
            assert!(
                s.handoff(f.source, target)?
                    .options()
                    .iter()
                    .all(|c| c.block != share)
            );
            assert!(
                s.preview(&s.register_peer()?, f.source, target)?
                    .options()
                    .iter()
                    .all(|c| c.block != share)
            );
            continue;
        }
        if point == "approving" {
            let peer = s.register_peer()?;
            let preview = s.preview(&peer, f.source, f.k)?;
            assert!(s.bind_approval(preview, || s.cancel_repository()).is_err());
            assert!(!s.connected(&peer));
            continue;
        }
        if point == "revoke" || point == "missing" {
            let peer = s.register_peer()?;
            let cards = proposal(&s, &peer, f.source, f.k)?;
            if point == "missing" {
                let backup = root.join("disabled");
                std::fs::rename(root.join(".git"), &backup)?;
                let result = s.review(
                    f.source,
                    &cards["first"],
                    3,
                    libraline_core::review::Action::Accept,
                    "核对".into(),
                );
                std::fs::rename(backup, root.join(".git"))?;
                assert!(result.is_err());
                assert!(
                    s.review(
                        f.source,
                        &cards["first"],
                        3,
                        libraline_core::review::Action::Accept,
                        "核对".into()
                    )
                    .is_err()
                );
            } else {
                s.cancel_repository();
            }
            let free = s.register_peer()?;
            proposal(&s, &free, f.target, f.b2)?;
            let rev = s.history(None)?.note_revisions[&f.target];
            let now = s.transition(
                f.target,
                f.b2,
                rev,
                libraline_core::workflow::Change::Pause,
                "暂停".into(),
            )?;
            assert!(
                now.access
                    .card(cards["first"].child.id, &now.versions[&f.source])
                    .unwrap()
                    .stale
            );
            assert!(
                s.handoff(f.source, f.k)?
                    .options()
                    .iter()
                    .all(|c| c.block != cards["first"].child.id)
            );
            assert!(now.cross_current(x, generation).is_none());
            assert!(
                now.access
                    .current_decision(f.decision, generation, &now.versions[&f.source])
                    .is_none()
            );
            assert!(
                s.contribute(&peer, cards["first"].child.submission.clone())
                    .is_err()
            );
            continue;
        }
        if point == "review" {
            let peer = s.register_peer()?;
            let cards = proposal(&s, &peer, f.source, f.k)?;
            let before = s.history(None)?.seq;
            s.interrupt_verification(|| {
                s.review(
                    f.source,
                    &cards["first"],
                    3,
                    libraline_core::review::Action::Accept,
                    "核对".into(),
                )
            });
            assert!(
                !s.history(None)?
                    .access
                    .reviews
                    .contains_key(&cards["first"].child.id)
            );
            assert!(s.history(None)?.seq >= before);
            continue;
        }
        let peer = s.register_peer()?;
        let others = proposal(&s, &peer, f.target, f.b2)?;
        let writer = s.register_peer()?;
        let cards = proposal(&s, &writer, f.source, f.k)?;
        s.review(
            f.source,
            &cards["first"],
            3,
            libraline_core::review::Action::Changes,
            "修订".into(),
        )?;
        let reply = s.history(None)?.access.reviews[&cards["first"].child.id][0]
            .reply
            .unwrap();
        let reader = s.register_peer()?;
        let mut old = s.preview(&reader, f.source, f.k)?;
        old.toggle(old.options().iter().position(|c| c.block == reply).unwrap())?;
        s.edit_evidence(EvidenceEdit {
            request: fresh()?,
            generation,
            anchor,
            expected: 1,
            change: EvidenceChange::Detach(id),
        })?;
        let h = s.history(None)?;
        assert!(s.approve(old).is_err());
        assert!(
            s.preview(&reader, f.source, f.k)?
                .options()
                .iter()
                .all(|c| c.block != reply)
        );
        assert!(h.access.cross_ended.contains_key(&x));
        assert!(
            h.access
                .current_decision(f.decision, generation, &h.versions[&f.source])
                .is_none()
        );
        s.review(
            f.target,
            &others["first"],
            1,
            libraline_core::review::Action::Accept,
            "无关".into(),
        )?;
        s.edit_evidence(attach)?;
        drop(s);
        let s = NoteService::open(dir.path())?;
        let h = s.history(None)?;
        assert!(h.access.cross_ended.contains_key(&x));
        assert!(
            h.access
                .current_decision(f.decision, generation, &h.versions[&f.source])
                .is_none()
        );
    }
    Ok(())
}

#[test]
fn ll42_excerpt_replacement_undo_never_revives_approval() -> Result<()> {
    let dir = tempdir()?;
    let s = NoteService::create_for(dir.path(), true)?;
    let (mut w, v, doc, a, b) = fixture(&s)?;
    let file = dir.path().canonicalize()?.join("adr.md");
    let mut target = a;
    let mut first = None;
    for (rev, text) in [(2, "仅计数"), (3, "禁用")] {
        std::fs::write(&file, text)?;
        let p = libraline_core::source::Preview::read(&file)?;
        let lines = p.lines(1, 1)?;
        let staged = w.stage_excerpt(v, rev, target, p.confirm(lines)?)?;
        let receipt = s
            .submit(s.prepare(staged.session(), Default::default())?)?
            .recv_blocking()??;
        w.publish_excerpt(staged, receipt.revision)?;
        let h = s.history(None)?;
        let basis = h.basis(doc, a)?.unwrap();
        target = *basis.excerpts.keys().next().unwrap();
        assert!(h.basis(doc, b)?.is_none());
        if rev == 2 {
            let peer = s.register_peer()?;
            first = Some(proposal(&s, &peer, doc, a)?["first"].clone());
        }
    }
    let old = first.unwrap();
    assert!(
        s.review(
            doc,
            &old,
            4,
            libraline_core::review::Action::Accept,
            "旧提案".into()
        )
        .is_err()
    );
    w.history_step(v, 4, true)?;
    save_view(&s, &mut w, v)?;
    drop(s);
    let s = NoteService::open(dir.path())?;
    let h = s.history(None)?;
    assert!(
        h.access
            .card(old.child.id, &h.versions[&doc])
            .unwrap()
            .stale
    );
    assert!(h.access.ended.contains(&old.child.grant));
    Ok(())
}

#[test]
fn ll42_indirect_share_depends_on_source_excerpt() -> Result<()> {
    use libraline_core::{
        collaboration::{Propose, Submission},
        review::Action,
    };
    let dir = tempdir()?;
    let s = NoteService::create_for(dir.path(), true)?;
    let (mut w, v, doc, a, b) = fixture(&s)?;
    let file = dir.path().canonicalize()?.join("adr.md");
    std::fs::write(&file, "仅计数")?;
    let p = libraline_core::source::Preview::read(&file)?;
    let lines = p.lines(1, 1)?;
    let staged = w.stage_excerpt(v, 2, a, p.confirm(lines)?)?;
    let receipt = s
        .submit(s.prepare(staged.session(), Default::default())?)?
        .recv_blocking()??;
    w.publish_excerpt(staged, receipt.revision)?;
    w.edit(
        v,
        3,
        vec![Edit::Insert(
            libraline_core::Slot {
                parent: Some(a),
                index: 0,
            },
            Content {
                kind: Kind::Task { done: false },
                ..Content::from("第三个任务")
            },
        )],
    )?;
    let third = w
        .session(v)?
        .doc()
        .blocks
        .iter()
        .find(|b| b.content.body.plain() == "第三个任务")
        .unwrap()
        .id;
    save_view(&s, &mut w, v)?;
    let writer = s.register_peer()?;
    let first = proposal(&s, &writer, doc, a)?["first"].clone();
    let h = s.history(None)?;
    assert!(h.basis(doc, third)?.is_none());
    assert_eq!(h.basis(doc, a)?.unwrap().excerpts.len(), 1);
    assert!(s.deliver(&writer, |_, _| ()).is_some());
    s.review(doc, &first, 4, Action::Accept, "计数".into())?;
    let h = s.history(None)?;
    let accepted = h.access.card(first.child.id, &h.versions[&doc]).unwrap();
    let share = s.share_at(doc, &accepted, b, 1, "仅计数".into(), Some(h.seq))?;
    let peer = s.register_peer()?;
    let mut preview = s.preview(&peer, doc, b)?;
    preview.toggle(
        preview
            .options()
            .iter()
            .position(|c| c.block == share)
            .unwrap(),
    )?;
    preview.toggle_write();
    let g = preview.grant().clone();
    s.approve(preview)?;
    let proposal = s.contribute(
        &peer,
        Submission::Propose(Propose {
            evidence_handle: None,
            block_id: b,
            expected_rev: 1,
            suggestion: "计数".into(),
            next_step: "检查".into(),
            op_id: format!("{}.indirect", g.id),
            read_set: g.vector(),
            dependency_vector: g.vector(),
        }),
    )?;
    let h = s.history(None)?;
    let card = h.access.card(proposal, &h.versions[&doc]).unwrap();
    s.review(doc, &card, 4, Action::Accept, "继续".into())?;
    let h = s.history(None)?;
    let approved = h.access.card(proposal, &h.versions[&doc]).unwrap();
    let second = s.share_at(doc, &approved, third, 1, "下游摘要".into(), Some(h.seq))?;
    let h = s.history(None)?;
    let pins = h.required(doc, &Event::Share(h.access.shares[&second].clone()))?;
    assert!(
        pins.iter()
            .any(|pin| pin.task == a && !pin.excerpts.is_empty())
    );
    let excerpt = *h.basis(doc, a)?.unwrap().excerpts.keys().next().unwrap();
    std::fs::write(&file, "撤下")?;
    let p = libraline_core::source::Preview::read(&file)?;
    let lines = p.lines(1, 1)?;
    w.edit(v, 4, vec![Edit::UpdateExcerpt(excerpt, p.confirm(lines)?)])?;
    save_view(&s, &mut w, v)?;
    let h = s.history(None)?;
    assert!(h.access.withdrawn.contains(&second));
    assert!(
        h.access
            .card(first.child.id, &h.versions[&doc])
            .unwrap()
            .stale
    );
    drop(s);
    let s = NoteService::open(dir.path())?;
    let h = s.history(None)?;
    assert!(h.access.card(proposal, &h.versions[&doc]).unwrap().stale);
    Ok(())
}

#[test]
fn ll42_last_excerpt_undo_preserves_empty_version() -> Result<()> {
    use libraline_core::memory::{DecisionChange, OwnerDecision};
    let dir = tempdir()?;
    let s = NoteService::create_for(dir.path(), true)?;
    let mut f = cross_fixture(&s)?;
    let file = dir.path().canonicalize()?.join("adr.md");
    std::fs::write(&file, "计数")?;
    let p = libraline_core::source::Preview::read(&file)?;
    let lines = p.lines(1, 1)?;
    let staged = f.w.stage_excerpt(f.from, 3, f.k, p.confirm(lines)?)?;
    let receipt = s
        .submit(s.prepare(staged.session(), Default::default())?)?
        .recv_blocking()??;
    f.w.publish_excerpt(staged, receipt.revision)?;
    let h = s.history(None)?;
    let cmd = OwnerDecision {
        id: f.decision,
        previous: Some(h.access.decisions[&f.decision][0].version),
        generation: s.identity().generation,
        change: DecisionChange::Confirm {
            source: f.block,
            revision: 1,
            dependencies: [(f.k, 1)].into(),
            summary: "新版".into(),
            scope: "客户端".into(),
        },
    };
    assert!(s.decide(f.source, cmd.clone()).is_err());
    f.w.history_step(f.from, 4, true)?;
    save_view(&s, &mut f.w, f.from)?;
    drop(s);
    let s = NoteService::open_for(dir.path(), true)?;
    let basis = s.history(None)?.basis(f.source, f.k)?.unwrap();
    assert!(basis.excerpts.is_empty() && basis.excerpt_version > h.seq);
    assert!(s.decide(f.source, cmd.clone()).is_err());
    assert!(s.decide_at(f.source, cmd.clone(), Some(h.seq)).is_err());
    s.decide_at(f.source, cmd, Some(s.history(None)?.seq))?;
    Ok(())
}

#[test]
fn ll42_upgrade_and_old_preview_do_not_rebind() -> Result<()> {
    let old = tempdir()?;
    let v4 = tempdir()?;
    let s = NoteService::create(old.path())?;
    let (mut w, v, doc, a, _) = fixture(&s)?;
    let prior = proposal(&s, &s.register_peer()?, doc, a)?["first"].clone();
    drop(s);
    NoteService::upgrade_evidence(old.path(), v4.path())?;
    let s = NoteService::open_for(v4.path(), true)?;
    let peer = s.register_peer()?;
    let preview = s.preview(&peer, doc, a)?;
    let file = old.path().canonicalize()?.join("adr.md");
    std::fs::write(&file, "仅计数")?;
    let p = libraline_core::source::Preview::read(&file)?;
    let lines = p.lines(1, 1)?;
    let staged = w.stage_excerpt(v, 2, a, p.confirm(lines)?)?;
    let receipt = s
        .submit(s.prepare(staged.session(), Default::default())?)?
        .recv_blocking()??;
    w.publish_excerpt(staged, receipt.revision)?;
    let h = s.history(None)?;
    assert!(
        h.access
            .card(prior.child.id, &h.versions[&doc])
            .unwrap()
            .stale
    );
    assert!(
        s.review(
            doc,
            &prior,
            3,
            libraline_core::review::Action::Accept,
            "旧".into()
        )
        .is_err()
    );
    w.history_step(v, 3, true)?;
    save_view(&s, &mut w, v)?;
    assert!(s.approve(preview).is_err());
    Ok(())
}

#[test]
fn ll42_share_must_pin_target_even_after_detach() -> Result<()> {
    use libraline_core::{
        access::{EvidenceChange, EvidenceEdit},
        evidence::{Anchor, EvidenceRef, Origin},
    };
    let dir = tempdir()?;
    let s = NoteService::create_for(dir.path(), true)?;
    let (_, _, doc, a, b) = fixture(&s)?;
    let first = proposal(&s, &s.register_peer()?, doc, a)?["first"].clone();
    s.review(
        doc,
        &first,
        2,
        libraline_core::review::Action::Accept,
        "确认".into(),
    )?;
    let h = s.history(None)?;
    let card = h.access.card(first.child.id, &h.versions[&doc]).unwrap();
    let one = std::num::NonZeroU64::MIN;
    let anchor = Anchor {
        document: doc,
        block: b,
        revision: one,
    };
    let id = fresh()?;
    for (expected, change) in [
        (
            0,
            EvidenceChange::Attach {
                project: doc,
                reference: Box::new(EvidenceRef::V1 {
                    id,
                    anchor,
                    observed_utc_ms: one,
                    origin: Origin::Manual,
                }),
            },
        ),
        (1, EvidenceChange::Detach(id)),
    ] {
        s.edit_evidence(EvidenceEdit {
            anchor,
            request: fresh()?,
            expected,
            generation: s.identity().generation,
            change,
        })?;
    }
    assert!(s.share(doc, &card, b, 1, "已确认".into()).is_err());
    assert!(
        s.share_at(doc, &card, b, 1, "已确认".into(), Some(h.seq))
            .is_err()
    );
    let seq = s.history(None)?.seq;
    s.race_shares(|| s.share_at(doc, &card, b, 1, "已确认".into(), Some(seq)));
    assert_eq!(s.history(None)?.seq, seq + 1);
    Ok(())
}

#[test]
fn ll54_git_service_cost() -> Result<()> {
    use crate::repository::profile::measure;
    use libraline_adapter::tool::{Kind, Probe, diagnose};
    use libraline_core::{
        access::{EvidenceChange, EvidenceEdit},
        evidence::{Anchor, EvidenceRef, Oid, Origin, Target},
        memory::{DecisionChange, OwnerDecision},
    };
    use std::num::NonZeroU64;

    let repo = tempdir()?;
    let root = repo.path().canonicalize()?;
    git(&root, &["init", "-q"]);
    let [base, tip] = ["before", "after"].map(|value| {
        std::fs::write(root.join("policy"), value).unwrap();
        git(&root, &["add", "policy"]);
        git(&root, &["commit", "-qm", value]);
        git(&root, &["rev-parse", "HEAD"])
    });
    for sample in 1..=3 {
        let dir = tempdir()?;
        let s = NoteService::create_for(dir.path(), true)?;
        let f = cross_fixture(&s)?;
        let anchor = Anchor {
            document: f.source,
            block: f.k,
            revision: NonZeroU64::MIN,
        };
        let generation = s.identity().generation;
        let tool = diagnose(Kind::Git, None, &Probe::default().ticket())
            .tool
            .expect("supported Git");
        s.replace_git(Some(tool.clone()))?;
        let source = s.register_repository(s.choose_git(&root, anchor, 1, tool)?.bind()?)?;
        let binding = source.binding().clone();
        let target = Target::ExactDiffV1 {
            base: Oid::new(binding.algorithm, base.clone())?,
            tip: Oid::new(binding.algorithm, tip.clone())?,
            before: None,
            after: None,
        };
        s.edit_evidence(EvidenceEdit {
            request: fresh()?,
            generation,
            anchor,
            expected: 0,
            change: EvidenceChange::Attach {
                project: fresh()?,
                reference: Box::new(EvidenceRef::V1 {
                    id: fresh()?,
                    anchor,
                    observed_utc_ms: NonZeroU64::MIN,
                    origin: Origin::Observed {
                        binding,
                        target: Box::new(target),
                    },
                }),
            },
        })?;
        let h = s.history(None)?;
        let cmd = OwnerDecision {
            id: f.decision,
            generation,
            previous: Some(h.access.decisions[&f.decision].last().unwrap().version),
            change: DecisionChange::Confirm {
                source: f.block,
                revision: 1,
                dependencies: [(f.k, 1)].into(),
                summary: "核验固定版本".into(),
                scope: "客户端".into(),
            },
        };
        measure(sample, "decision", 1, || {
            s.decide_at(f.source, cmd, Some(h.seq))
        })?;
        let preview = f.preview(&s)?;
        let x = preview.record.id;
        measure(sample, "cross", 1, || s.approve_cross(&preview))?;
        let mut draft = s.handoff(f.target, f.b)?;
        draft.toggle(draft.options().iter().position(|o| o.block == x).unwrap())?;
        let out = tempdir()?;
        let path = measure(sample, "export", 0, || s.export_handoff(&draft, out.path()))?;
        assert_eq!(std::fs::read_to_string(path)?, draft.markdown());
        let peer = measure(sample, "pair", 1, || {
            let p = s.register_peer()?;
            s.approve(draft.bind(s.preview(&p, f.target, f.b)?)?)?;
            Ok(p)
        })?;
        assert!(s.visible(&peer, x, None).is_some());
        s.lock_access();
        assert!(!s.connected(&peer));
        let denied = tempdir()?;
        assert!(s.export_handoff(&draft, denied.path()).is_err());
        assert_eq!(denied.path().read_dir()?.count(), 0);
    }
    Ok(())
}
