//! Transient owner selection. No peer receives access to this interface.
use libraline_adapter::{
    Failure, Result,
    binding::{Cancel, Scope, Selection},
};
use libraline_core::evidence::Anchor;
use std::{path::Path, sync::Mutex};

#[derive(Default)]
pub(crate) struct Requests(Mutex<Option<(Scope, Cancel)>>, Mutex<Registry>);
use libraline_adapter::{binding::Bound, tool::Verified};
use libraline_core::{Id, access::Event};
use std::{sync::Arc, time::Instant};
#[derive(Default)]
struct Registry {
    sources: std::collections::BTreeMap<Id, (Arc<Bound>, Cancel)>,
    epoch: Arc<()>,
    git: Option<Verified>,
    #[cfg(test)]
    pause: Option<(std::sync::mpsc::Sender<()>, std::sync::mpsc::Receiver<()>)>,
}
impl Requests {
    pub(crate) fn permits(
        &self,
        h: &libraline_store::journal::History,
        basis: &[libraline_store::journal::evidence::Basis],
    ) -> Option<Vec<Cancel>> {
        let r = self.1.lock().unwrap();
        let mut checks = vec![];
        for b in basis {
            for (_, item) in h.evidence.active(b.document, b.task) {
                if item.anchor().revision.get() != b.revision {
                    return None;
                }
                checks.push(r.sources.get(&item.binding()?.id)?.1.clone());
            }
        }
        Some(checks)
    }
    pub(crate) fn epoch(&self) -> std::sync::Weak<()> {
        Arc::downgrade(&self.1.lock().unwrap().epoch)
    }
    pub(crate) fn freeze(&self, h: &mut libraline_store::journal::History) {
        let r = self.1.lock().unwrap();
        h.freeze_sources(|id| r.sources.get(&id).is_some_and(|(_, c)| c.live()));
    }
    pub fn cancel(&self) {
        let mut pending = self.0.lock().unwrap();
        if let Some((_, handle)) = pending.take() {
            handle.revoke()
        }
        let mut r = self.1.lock().unwrap();
        for (_, (_, c)) in std::mem::take(&mut r.sources) {
            c.revoke();
        }
        if let Some(t) = r.git.take() {
            t.revoke()
        }
        r.epoch = Arc::new(());
    }
    fn choose(
        &self,
        service: &crate::NoteService,
        path: &Path,
        libra: bool,
        task: Anchor,
        request: u64,
    ) -> Result<Selection> {
        self.choose_with(service, path, libra, task, request, None)
    }
    fn choose_with(
        &self,
        service: &crate::NoteService,
        path: &Path,
        libra: bool,
        task: Anchor,
        request: u64,
        git: Option<Verified>,
    ) -> Result<Selection> {
        let mut current = self.0.lock().unwrap();
        if let Some(tool) = &git {
            let registry = self.1.lock().unwrap();
            if !registry
                .git
                .as_ref()
                .is_some_and(|t| t.same_generation(tool))
            {
                return Err(Failure::Denied);
            }
            tool.check()?;
        }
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
        let (selection, cancel) = if let Some(tool) = git {
            Selection::choose_git(path, scope, tool)?
        } else {
            Selection::choose(path, libra, scope)?
        };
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
    pub fn selected_git(&self) -> Option<Verified> {
        self.requests.1.lock().unwrap().git.clone()
    }
    /// The service retains the selected capability only until lock or replacement.
    pub fn replace_git(&self, next: Option<Verified>) -> Result<()> {
        self.replace_git_until(next, libraline_adapter::reader::request_deadline())
    }
    pub fn replace_git_until(&self, next: Option<Verified>, end: Instant) -> Result<()> {
        if !self.evidence_enabled || self.schema() != 4 || self.stopped() {
            return Err(Failure::Denied);
        }
        if let Some(t) = &next {
            t.check()?;
        }
        let stale = {
            let mut pending = self.requests.0.lock().unwrap();
            let mut registry = self.requests.1.lock().unwrap();
            if Instant::now() >= end {
                return Err(Failure::Expired);
            }
            if let Some(previous) = registry.git.take() {
                if next.as_ref().is_some_and(|t| t.same_generation(&previous)) {
                    registry.git = Some(previous);
                    return Ok(());
                }
                previous.revoke();
            }
            if pending.as_ref().is_some_and(|(_, c)| !c.live()) {
                pending.take();
            }
            registry.git = next;
            registry
                .sources
                .iter()
                .filter_map(|(id, (_, c))| (!c.live()).then_some(*id))
                .collect::<Vec<_>>()
        };
        for id in stale {
            self.invalidate_repository(id);
        }
        Ok(())
    }
    pub fn choose_git(
        &self,
        path: &Path,
        task: Anchor,
        request: u64,
        tool: Verified,
    ) -> Result<Selection> {
        if !self.evidence_enabled || self.schema() != 4 || self.stopped() {
            return Err(Failure::Denied);
        }
        self.requests
            .choose_with(self, path, false, task, request, Some(tool))
            .inspect_err(|_| self.check_selected_git())
    }
    pub fn check_selected_git(&self) {
        if let Some(t) = self.selected_git()
            && t.check().is_err()
        {
            let ids = self
                .requests
                .1
                .lock()
                .unwrap()
                .sources
                .iter()
                .filter_map(|(id, (_, c))| (!c.live()).then_some(*id))
                .collect::<Vec<_>>();
            for id in ids {
                self.invalidate_repository(id);
            }
        }
    }
    pub fn choose_repository(
        &self,
        path: &Path,
        libra: bool,
        task: Anchor,
        request: u64,
    ) -> Result<Selection> {
        if !self.evidence_enabled || self.schema() != 4 {
            return Err(Failure::Denied);
        }
        self.requests.choose(self, path, libra, task, request)
    }
    /// Final identity check before showing a background observation to the owner.
    /// A known change must also stop existing deliveries based on this binding.
    pub fn recheck_repository(&self, source: &Bound) -> Result<()> {
        source.selection().check().inspect_err(|_| {
            self.check_selected_git();
            self.invalidate_repository(source.binding().id)
        })
    }
    pub fn publish_in_time(&self, source: &Bound, end: Instant) -> bool {
        if self.recheck_repository(source).is_err() {
            return false;
        }
        if Instant::now() >= end {
            self.invalidate_repository(source.binding().id);
            return false;
        }
        true
    }
    pub fn invalidate_repository(&self, id: Id) {
        {
            let mut registry = self.requests.1.lock().unwrap();
            if let Some((_, c)) = registry.sources.remove(&id) {
                c.revoke();
            } else {
                return;
            }
        }
        self.freeze_revoked_sources()
    }
    pub fn cancel_repository(&self) {
        self.requests.cancel();
        self.freeze_revoked_sources();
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

impl crate::NoteService {
    pub(crate) fn resolve_sources(
        &self,
        h: &libraline_store::journal::History,
        basis: &[libraline_store::journal::evidence::Basis],
        end: Instant,
    ) -> anyhow::Result<Vec<libraline_adapter::binding::Observation>> {
        use anyhow::Context;
        anyhow::ensure!(self.evidence_enabled || basis.is_empty(), "证据功能未启用");
        let mut proofs = vec![];
        for b in basis {
            for (_, reference) in h.evidence.active(b.document, b.task) {
                anyhow::ensure!(Instant::now() < end, "核验已过期");
                anyhow::ensure!(
                    reference.anchor().revision.get() == b.revision,
                    "证据属于旧任务修订，请重新关联"
                );
                let binding = reference.binding().context("手填引用无法核验")?;
                let source = self
                    .requests
                    .1
                    .lock()
                    .unwrap()
                    .sources
                    .get(&binding.id)
                    .context("请重新关联来源")?
                    .0
                    .clone();
                #[cfg(test)]
                let started = Instant::now();
                proofs.push(
                    source
                        .for_request(end)
                        .observe(reference)
                        .inspect_err(|_| {
                            self.check_selected_git();
                            self.invalidate_repository(binding.id)
                        })?,
                );
                #[cfg(test)]
                profile::observed(started.elapsed());
            }
        }
        anyhow::ensure!(Instant::now() < end, "核验已过期");
        Ok(proofs)
    }
    pub fn register_repository(&self, source: Bound) -> Result<Arc<Bound>> {
        let source = Arc::new(source);
        let registered = self
            .store
            .with_guarded_history(
                || self.requests.0.lock().unwrap(),
                |current, h| {
                    let (scope, c) = current.as_ref().ok_or(Failure::Denied)?;
                    if *scope != source.selection().scope() || !c.owns(source.selection()) {
                        return Err(Failure::Changed);
                    }
                    check(self, *scope, h)?;
                    source.selection().check()?;
                    let mut registry = self.requests.1.lock().unwrap();
                    if Instant::now() >= source.registration_deadline() {
                        return Err(Failure::Expired);
                    }
                    registry
                        .sources
                        .insert(source.binding().id, (source.clone(), c.clone()));
                    current.take();
                    Ok(source)
                },
            )
            .map_err(|_| Failure::Unavailable)?;
        registered.inspect_err(|_| self.check_selected_git())
    }
    pub fn edit_evidence(&self, edit: libraline_core::access::EvidenceEdit) -> anyhow::Result<u64> {
        let owner = libraline_adapter::tool::Probe::default();
        self.confirm_evidence(edit, owner.ticket())
    }
    /// Re-read the displayed object before recording an association. All
    /// repository I/O precedes the store call. The writer only checks liveness.
    pub fn confirm_evidence(
        &self,
        edit: libraline_core::access::EvidenceEdit,
        ticket: libraline_adapter::tool::Ticket,
    ) -> anyhow::Result<u64> {
        self.confirm_evidence_until(edit, ticket, libraline_adapter::reader::request_deadline())
    }
    pub fn confirm_evidence_until(
        &self,
        edit: libraline_core::access::EvidenceEdit,
        ticket: libraline_adapter::tool::Ticket,
        end: Instant,
    ) -> anyhow::Result<u64> {
        use libraline_core::{access::EvidenceChange, evidence::Target};
        anyhow::ensure!(
            self.evidence_enabled
                && edit.generation == self.identity().generation
                && !self.stopped(),
            "证据功能未启用或工作区已切换"
        );
        ticket.check()?;
        let doc = edit.anchor.document;
        let deadline = end.min(libraline_adapter::reader::request_deadline());
        let mut grant = None;
        if let EvidenceChange::Attach { reference, .. } = &edit.change
            && let Some(binding) = reference.binding()
        {
            let source = self.registered_source(binding.id).ok_or(Failure::Denied)?;
            anyhow::ensure!(
                source.selection().scope().task == edit.anchor && reference.anchor() == edit.anchor,
                "任务已变化"
            );
            let review = source.for_request(deadline).for_review(ticket.clone());
            let target = reference.resolve_in(source.binding())?;
            let result = match target {
                Target::Session(_) | Target::Checkpoint { .. } => {
                    review.capture_resolve(reference).map(|_| ())
                }
                _ => review.observe(reference).map(|_| ()),
            };
            if let Err(error) = result {
                self.check_selected_git();
                if error != Failure::Cancelled {
                    self.invalidate_repository(binding.id)
                }
                return Err(error.into());
            }
            #[cfg(test)]
            self.verification_barrier()?;
            self.recheck_repository(&source)?;
            grant = Some(source.selection().cancellation());
        }
        let epoch = self.requests.epoch();
        let permit = libraline_store::Permit {
            deadline,
            connected: Box::new(move || {
                epoch.strong_count() > 0
                    && ticket.check().is_ok()
                    && grant.as_ref().is_none_or(Cancel::live)
            }),
        };
        let seq = self
            .store
            .record_until(doc, Event::Evidence(Box::new(edit)), Some(permit))?;
        self.changed();
        Ok(seq)
    }
    #[cfg(test)]
    pub(crate) fn verification_barrier(&self) -> anyhow::Result<()> {
        let pause = self.requests.1.lock().unwrap().pause.take();
        if let Some(p) = pause {
            p.0.send(())?;
            p.1.recv_timeout(std::time::Duration::from_secs(12))?;
        }
        Ok(())
    }
    pub(crate) fn recheck_basis(
        &self,
        h: &libraline_store::journal::History,
        basis: &[libraline_store::journal::evidence::Basis],
    ) -> anyhow::Result<()> {
        let mut checked = std::collections::BTreeSet::new();
        for b in basis {
            for (_, r) in h.evidence.active(b.document, b.task) {
                let id = r.binding().ok_or(Failure::Unverified)?.id;
                if checked.insert(id) {
                    let source = self.registered_source(id).ok_or(Failure::Denied)?;
                    self.recheck_repository(&source)?;
                }
            }
        }
        Ok(())
    }
    pub(crate) fn verified_record(
        &self,
        doc: Id,
        event: Event,
        previous: Option<libraline_store::Permit>,
    ) -> anyhow::Result<u64> {
        self.verified_at(doc, event, previous, None)
    }
    pub(crate) fn verified_at(
        &self,
        doc: Id,
        event: Event,
        previous: Option<libraline_store::Permit>,
        expected: Option<u64>,
    ) -> anyhow::Result<u64> {
        let end = libraline_adapter::reader::request_deadline();
        let h = self.store.history(None)?;
        let basis = h.required(doc, &event)?;
        if matches!(event, Event::Approve(_) | Event::Share(_)) && !basis.is_empty() {
            anyhow::ensure!(expected == Some(h.seq), "请重新核对委派依据");
        }
        if matches!(event, Event::Decide(_)) {
            anyhow::ensure!(
                expected.map_or(basis.is_empty(), |seq| seq == h.seq),
                "决定依据已变化，请重新预览"
            );
        }
        if basis.is_empty() {
            return self
                .store
                .record_observed(doc, event, previous, basis, expected, vec![]);
        }

        let epoch = Arc::downgrade(&self.requests.1.lock().unwrap().epoch);
        let proofs = self.resolve_sources(&h, &basis, end)?;
        #[cfg(test)]
        self.verification_barrier()?;
        self.recheck_basis(&h, &basis)?;
        let permit = libraline_store::Permit {
            deadline: end,
            connected: Box::new(move || {
                epoch.strong_count() > 0
                    && previous
                        .as_ref()
                        .is_none_or(|p| Instant::now() < p.deadline && (p.connected)())
            }),
        };
        #[cfg(test)]
        let started = Instant::now();
        let result = self
            .store
            .record_observed(doc, event, Some(permit), basis, expected, proofs);
        #[cfg(test)]
        profile::recorded(started.elapsed());
        result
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
    let tool = libraline_adapter::tool::diagnose(
        libraline_adapter::tool::Kind::Git,
        None,
        &libraline_adapter::tool::Probe::default().ticket(),
    )
    .tool
    .unwrap();
    s.replace_git(Some(tool.clone()))?;
    std::fs::create_dir(root.join(".git/refs"))?;
    std::fs::write(root.join(".git/HEAD"), "ref: refs/heads/main\n")?;
    let late = s.register_repository(s.choose_git(&root, anchor, 2, tool.clone())?.bind()?)?;
    assert!(!s.publish_in_time(&late, Instant::now()));
    assert!(s.registered_source(late.binding().id).is_none());
    assert!(tool.active());
    let pending = s.choose_git(&root, anchor, 3, tool.clone())?;
    s.lock_access();
    assert!(pending.check().is_err());
    assert!(!tool.active() && s.selected_git().is_none());
    assert!(requests.publish(&s, &pending, || panic!()).is_err());
    Ok(())
}

#[cfg(test)]
impl crate::NoteService {
    pub(crate) fn interrupt_verification(&self, f: impl FnOnce() -> anyhow::Result<u64> + Send) {
        self.interrupt_source(f, || self.lock_access())
    }
    pub(crate) fn interrupt_source<T: Send>(
        &self,
        f: impl FnOnce() -> anyhow::Result<T> + Send,
        interrupt: impl FnOnce(),
    ) {
        let (signal, waiting) = std::sync::mpsc::channel();
        let (resume, paused) = std::sync::mpsc::channel();
        self.requests.1.lock().unwrap().pause = Some((signal, paused));
        std::thread::scope(|scope| {
            let job = scope.spawn(f);
            waiting
                .recv_timeout(std::time::Duration::from_secs(10))
                .expect("verification barrier");
            interrupt();
            resume.send(()).unwrap();
            assert!(job.join().unwrap().is_err());
        });
    }
}

#[cfg(test)]
impl crate::NoteService {
    pub(crate) fn race_shares(&self, f: impl Fn() -> anyhow::Result<Id> + Sync) {
        let (signal, waiting) = std::sync::mpsc::channel();
        let (resume, paused) = std::sync::mpsc::channel();
        self.requests.1.lock().unwrap().pause = Some((signal, paused));
        std::thread::scope(|scope| {
            let job = scope.spawn(&f);
            waiting
                .recv_timeout(std::time::Duration::from_secs(10))
                .unwrap();
            f().unwrap();
            resume.send(()).unwrap();
            assert!(job.join().unwrap().is_err());
        });
    }
}

impl crate::NoteService {
    pub fn has_registered_sources(&self) -> bool {
        !self.requests.1.lock().unwrap().sources.is_empty()
    }
    pub fn registered_source(&self, id: Id) -> Option<Arc<Bound>> {
        self.requests
            .1
            .lock()
            .unwrap()
            .sources
            .get(&id)
            .map(|(b, _)| b.clone())
    }
}

// Only synchronous service boundaries are timed. Worker time inside a store
// call belongs to that call, never to a second, overlapping interval.
#[cfg(test)]
pub(crate) mod profile {
    use std::{
        cell::Cell,
        time::{Duration, Instant},
    };

    #[derive(Default, Clone, Copy)]
    struct Costs {
        reads: usize,
        observe: Duration,
        records: usize,
        record: Duration,
    }
    thread_local! {
        static COSTS: Cell<Option<Costs>> = const { Cell::new(None) };
    }
    pub(super) fn observed(elapsed: Duration) {
        if let Some(mut c) = COSTS.get() {
            c.reads += 1;
            c.observe += elapsed;
            COSTS.set(Some(c));
        }
    }
    pub(super) fn recorded(elapsed: Duration) {
        if let Some(mut c) = COSTS.get() {
            c.records += 1;
            c.record += elapsed;
            COSTS.set(Some(c));
        }
    }
    pub(crate) fn measure<T>(
        sample: usize,
        phase: &str,
        records: usize,
        action: impl FnOnce() -> anyhow::Result<T>,
    ) -> anyhow::Result<T> {
        assert!(COSTS.replace(Some(Costs::default())).is_none());
        let start = Instant::now();
        let result = action();
        let total = start.elapsed();
        let c = COSTS.take().unwrap();
        let value = result?;
        assert_eq!(c.reads, 1, "{phase} must revalidate its one fixed diff");
        assert_eq!(c.records, records);
        let other = total
            .checked_sub(c.observe + c.record)
            .expect("overlapping intervals");
        eprintln!(
            "LL54 service={sample} phase={phase} total_ns={} reads={} observe_ns={} records={} record_ns={} other_ns={}",
            total.as_nanos(),
            c.reads,
            c.observe.as_nanos(),
            c.records,
            c.record.as_nanos(),
            other.as_nanos()
        );
        Ok(value)
    }
}
