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
            while service.live.try_lock().is_ok() {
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
    assert_eq!(h.versions, before.versions);
    let accepted = h.access.card(first.child.id, &h.versions[&doc]).unwrap();
    let decision = accepted.decision().unwrap().decision.unwrap();
    assert_eq!(h.snapshot.owners[&decision], doc);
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
    assert_eq!(h.access.reviews[&old.child.id].len(), 1);
    let out = tempdir()?;
    let dir2 = tempdir()?;
    NoteService::restore_backup(&owner.backup(out.path())?, dir2.path())?;
    drop(owner);
    for path in [dir.path(), dir2.path()] {
        let after = NoteService::open(path)?.history(None)?;
        assert_eq!(after.access.reviews, h.access.reviews);
        assert_eq!(after.snapshot, h.snapshot);
    }
    Ok(())
}
