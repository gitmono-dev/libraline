//! Transient owner selection. No peer receives access to this interface.
use libraline_adapter::{
    Failure, Result,
    binding::{Cancel, Scope, Selection},
};
use libraline_core::evidence::Anchor;
use std::{path::Path, sync::Mutex};

#[derive(Default)]
pub(crate) struct Requests(Mutex<Option<(Scope, Cancel)>>);
impl Requests {
    pub fn cancel(&self) {
        if let Some((_, handle)) = self.0.lock().unwrap().take() {
            handle.revoke()
        }
    }
    fn choose(
        &self,
        service: &crate::NoteService,
        path: &Path,
        libra: bool,
        task: Anchor,
        request: u64,
    ) -> Result<Selection> {
        let mut current = self.0.lock().unwrap();
        if let Some((_, handle)) = current.take() {
            handle.revoke()
        }
        if service.schema() != 4 {
            return Err(Failure::Unsupported);
        }
        let h = service.history(None).map_err(|_| Failure::Unavailable)?;
        let scope = Scope {
            evidence_version: h.evidence.version(task.document, task.block),
            workspace_generation: service.identity().generation,
            task,
            request,
        };
        check(service, scope, &h)?;
        let (selection, cancel) = Selection::choose(path, libra, scope)?;
        *current = Some((scope, cancel));
        Ok(selection)
    }
    fn publish<T>(
        &self,
        service: &crate::NoteService,
        selection: &Selection,
        action: impl FnOnce() -> T,
    ) -> Result<T> {
        service
            .store
            .with_guarded_history(
                || self.0.lock().unwrap(),
                |guard, h| {
                    let Some((scope, cancel)) = guard.as_ref() else {
                        return Err(Failure::Denied);
                    };
                    if *scope != selection.scope() || !cancel.owns(selection) {
                        return Err(Failure::Changed);
                    }
                    selection.check()?;
                    check(service, *scope, h)?;
                    // A result may only be published once. The callback must not
                    // enqueue a write, do I/O, or re-enter the service.
                    cancel.revoke();
                    guard.take();
                    Ok(action())
                },
            )
            .map_err(|_| Failure::Unavailable)?
    }
}
impl Drop for Requests {
    fn drop(&mut self) {
        self.cancel()
    }
}

fn check(
    service: &crate::NoteService,
    scope: Scope,
    h: &libraline_store::journal::History,
) -> Result<()> {
    if service.identity().generation != scope.workspace_generation || service.stopped() {
        return Err(Failure::Changed);
    }

    let id = scope.task.document;
    if h.evidence.version(id, scope.task.block) != scope.evidence_version {
        return Err(Failure::Changed);
    }
    let versions = h.versions.get(&id).ok_or(Failure::Changed)?;
    let doc = h.snapshot.docs.get(&id).ok_or(Failure::Changed)?;
    if !doc
        .block(scope.task.block)
        .is_ok_and(|b| matches!(b.content.kind, libraline_core::Kind::Task { done: false }))
    {
        return Err(Failure::Changed);
    }
    versions
        .check_anchor(doc, scope.task)
        .map_err(|_| Failure::Changed)
}

impl crate::NoteService {
    pub fn choose_repository(
        &self,
        path: &Path,
        libra: bool,
        task: Anchor,
        request: u64,
    ) -> Result<Selection> {
        self.requests.choose(self, path, libra, task, request)
    }
    pub fn cancel_repository(&self) {
        self.requests.cancel()
    }
    /// Only publish directly to the owner view. This closure runs under
    /// the delivery barrier and must not call back into the service.
    pub fn publish_repository<T>(
        &self,
        selection: &Selection,
        action: impl FnOnce() -> T,
    ) -> Result<T> {
        self.requests.publish(self, selection, action)
    }
}

#[test]
fn ll37_cancel_and_replay_cannot_publish() -> anyhow::Result<()> {
    use libraline_core::{Content, Edit, Kind, Workspace};
    let dir = tempfile::tempdir()?;
    let repo = tempfile::tempdir()?;
    let root = repo.path().canonicalize()?;
    std::fs::create_dir_all(root.join(".git/objects/info"))?;
    let s = crate::NoteService::create_for(dir.path(), true)?;
    let mut w = Workspace::default();
    let document = w.create("task")?;
    let view = w.open(document)?;
    w.edit(
        view,
        0,
        vec![Edit::Insert(
            Default::default(),
            Content {
                kind: Kind::Task { done: false },
                ..Content::from("test")
            },
        )],
    )?;
    let session = w.session(view)?;
    let block = session.doc().blocks[0].id;
    s.submit(s.prepare(session, Default::default())?)?
        .recv_blocking()??;
    let anchor = Anchor {
        document,
        block,
        revision: std::num::NonZeroU64::MIN,
    };
    let requests = &s.requests;
    let old = requests.choose(&s, &root, false, anchor, 1)?;
    let next = requests.choose(&s, &root, false, anchor, 1)?;
    assert!(requests.publish(&s, &old, || panic!()).is_err());
    let (substitute, _) = Selection::choose(&root, false, next.scope())?;
    assert!(requests.publish(&s, &substitute, || panic!()).is_err());
    assert_eq!(requests.publish(&s, &next, || 1)?, 1);
    assert!(requests.publish(&s, &next, || panic!()).is_err());
    let pending = requests.choose(&s, &root, false, anchor, 2)?;
    s.lock_access();
    assert!(pending.check().is_err());
    assert!(requests.publish(&s, &pending, || panic!()).is_err());
    Ok(())
}
