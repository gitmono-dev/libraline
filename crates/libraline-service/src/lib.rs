//! Local owner entry point. The MCP bridge must never hold a Store.
pub mod episode;
pub mod ipc;
pub mod policy;
mod query;
pub mod repository;
use anyhow::Result;
use libraline_core::Session;
use libraline_store::{Identity, Receipt, Request, Store, Ticket, journal::History};
use std::{collections::BTreeMap, path::Path};

pub struct NoteService {
    evidence_enabled: bool,
    requests: repository::Requests,
    store: Store,
    notifications: std::sync::Mutex<Option<async_channel::Sender<()>>>,
    live: std::sync::Mutex<policy::Live>,
}

impl NoteService {
    pub fn create(dir: &Path) -> Result<Self> {
        Self::create_for(dir, false)
    }
    pub fn schema(&self) -> u32 {
        self.store.schema()
    }
    pub fn create_for(dir: &Path, evidence: bool) -> Result<Self> {
        Ok(Self {
            evidence_enabled: evidence,
            requests: Default::default(),
            notifications: Default::default(),
            live: Default::default(),
            store: if evidence {
                Store::create_v4(dir)?
            } else {
                Store::create_v3(dir)?
            },
        })
    }
    pub fn open(dir: &Path) -> Result<Self> {
        Self::open_for(dir, false)
    }
    pub fn open_for(dir: &Path, evidence: bool) -> Result<Self> {
        let store = Store::open_current(dir)?;
        let mut live = policy::Live::default();
        let history = store.history(None)?;
        live.previous.extend(history.snapshot.owners.keys());
        for (&id, (_, x)) in &history.access.cross {
            if !history.access.cross_ended.contains_key(&id) {
                live.pending.insert(id, x.source);
            }
        }
        let service = Self {
            evidence_enabled: evidence,
            requests: Default::default(),
            notifications: Default::default(),
            live: std::sync::Mutex::new(live),
            store,
        };
        let _ = service.flush_expired();
        Ok(service)
    }
    pub fn listen(&self) -> async_channel::Receiver<()> {
        let (tx, rx) = async_channel::bounded(1);
        *self.notifications.lock().unwrap() = Some(tx);
        rx
    }
    fn changed(&self) {
        if let Some(tx) = self.notifications.lock().unwrap().as_ref() {
            let _ = tx.try_send(());
        }
    }
    pub fn identity(&self) -> Identity {
        self.store.identity()
    }
    pub fn history(&self, as_of: Option<u64>) -> Result<History> {
        let _ = self.flush_expired();
        let live = self.live.lock().unwrap();
        let mut h = self.store.history(as_of)?;
        live.freeze(&mut h);
        self.requests.freeze(&mut h);
        Ok(h)
    }
    /// Local owner search only. Intentionally absent from peer and MCP APIs.
    pub fn owner_memory(&self, query: &str) -> Result<Vec<libraline_core::memory::MemoryRow>> {
        let _ = self.flush_expired();
        self.store.guarded_memory(
            || self.live.lock().unwrap(),
            |live, history| {
                // Legacy owner views mark every pre-restart source as old.
                // This query uses the durable generation cut for candidates.
                let inherited = history.access.candidates.frozen.clone();
                live.freeze(history);
                self.requests.freeze(history);
                history.access.candidates.frozen = inherited;
            },
            query,
        )
    }
    pub fn suppress(
        &self,
        doc: libraline_core::Id,
        source: libraline_core::candidate::Suppression,
    ) -> Result<()> {
        let _ = self.flush_expired();
        self.store
            .record(doc, libraline_core::access::Event::Suppress(source))?;
        self.changed();
        Ok(())
    }
    pub fn prepare(&self, session: &Session, images: BTreeMap<String, Vec<u8>>) -> Result<Request> {
        let mut req = Request::from_session(self.identity(), session)?;
        req.images = images;
        Ok(req)
    }
    pub fn submit(&self, request: Request) -> Result<Ticket> {
        let _ = self.flush_expired();
        self.store.submit(request)
    }
    pub fn confirm(&self, request: &Request) -> Result<Option<Receipt>> {
        let _ = self.flush_expired();
        self.store.confirm(request)
    }
    pub fn recover(&mut self) -> Result<Option<(Option<u64>, Receipt)>> {
        self.lock_access();
        self.live.lock().unwrap().reset_shares();
        self.store.recover()
    }
}

impl NoteService {
    pub fn receipt(&self, id: libraline_core::Id) -> Result<Option<Receipt>> {
        let _ = self.flush_expired();
        self.store.receipt(id)
    }
    pub fn snapshot(&self) -> Result<libraline_store::Snapshot> {
        let _ = self.flush_expired();
        self.store.snapshot()
    }
    pub fn targets(&self) -> Result<std::collections::BTreeSet<libraline_core::graph::Target>> {
        let _ = self.flush_expired();
        self.store.targets()
    }
    pub fn poll(&self, ticket: &Ticket) -> Option<Result<Receipt>> {
        ticket.poll(&self.store)
    }
    pub fn stopped(&self) -> bool {
        self.store.stopped()
    }
    pub fn backup(&self, dir: &Path) -> Result<std::path::PathBuf> {
        let _ = self.flush_expired();
        self.store.backup(dir)
    }
    pub fn export_markdown(
        &self,
        id: libraline_core::Id,
        dir: &Path,
    ) -> Result<std::path::PathBuf> {
        let _ = self.flush_expired();
        self.store.export_markdown(id, dir)
    }
    pub fn restore_backup(file: &Path, dir: &Path) -> Result<std::path::PathBuf> {
        Store::restore_current(file, dir)
    }
    pub fn upgrade_evidence(source: &Path, dir: &Path) -> Result<std::path::PathBuf> {
        Store::upgrade_v4(source, dir)
    }
    pub fn upgrade(source: &Path, dir: &Path) -> Result<std::path::PathBuf> {
        Store::upgrade_v3(source, dir)
    }
    #[cfg(feature = "test-support")]
    pub fn pause(&self) -> impl Drop + use<> {
        self.store.pause()
    }
    #[cfg(all(unix, feature = "test-support"))]
    pub fn open_with_fault(
        dir: &Path,
        fault: std::sync::Arc<std::sync::atomic::AtomicI32>,
    ) -> Result<Self> {
        Ok(Self {
            requests: Default::default(),
            notifications: Default::default(),
            live: Default::default(),
            evidence_enabled: false,
            store: Store::open_with_fault(dir, fault)?,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use libraline_core::{Content, Edit, Workspace};

    #[test]
    fn owner_freezes_only_the_current_draft() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let service = NoteService::create(tmp.path())?;
        let mut w = Workspace::default();
        let id = w.create("draft")?;
        let v = w.open(id)?;
        w.edit(
            v,
            0,
            vec![Edit::Insert(Default::default(), Content::from("first"))],
        )?;
        let first = service.prepare(w.session(v)?, Default::default())?;
        let ticket = service.submit(first.clone())?;
        w.edit(v, 1, vec![Edit::Rename("later".into())])?;
        let r = ticket.recv_blocking()??;
        w.acknowledge(id, None, r.revision)?;
        assert!(w.session(v)?.dirty());
        assert_eq!(service.confirm(&first)?, Some(r));
        drop(service);
        let service = NoteService::open(tmp.path())?;
        let prior = service.history(Some(1))?;
        assert_eq!(prior.snapshot.docs[&id].title, "draft");
        let second = service.prepare(w.session(v)?, Default::default())?;
        service.submit(second)?.recv_blocking()??;
        assert_eq!(service.history(None)?.snapshot.docs[&id].title, "later");
        assert_eq!(service.history(Some(1))?.snapshot, prior.snapshot);
        Ok(())
    }
}
