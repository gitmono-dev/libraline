//! A Peer is a process-local capability. Neither its pointer nor a resume
//! token is serialized. Historical actor IDs alone never authorize a read.
use super::*;
pub mod handoff;
use anyhow::{Context, ensure};
pub use handoff::Handoff;
use libraline_core::{
    Entropy, Id, System,
    access::{Clip, Event, Grant},
};
use std::{
    sync::Arc,
    time::{Instant, SystemTime, UNIX_EPOCH},
};
fn fresh() -> Result<Id> {
    Ok(Id::encode(System.bytes()?))
}
fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

#[derive(Clone)]
pub struct Peer(Arc<Id>);
impl Peer {
    pub fn actor(&self) -> Id {
        *self.0
    }
}
fn socket_live(link: Option<&std::os::unix::net::UnixStream>) -> bool {
    let Some(socket) = link else { return true };
    // A closed Unix stream is readable on macOS even if poll
    // reports no HUP. A write requires a quiet, live stream.
    use rustix::net::{RecvFlags, recv};
    matches!(
        recv(socket, &mut [0u8; 1], RecvFlags::PEEK | RecvFlags::DONTWAIT),
        Err(rustix::io::Errno::AGAIN)
    )
}
struct Binding {
    peer: Peer,
    since: Instant,
    issued: u64,
    until: u64,
    grant: Option<Id>,
    lifetime: Arc<()>,
    approving: Option<Id>,
    leases: Vec<Lease>,
    link: Option<Arc<std::os::unix::net::UnixStream>>,
}
#[derive(Default)]
pub(crate) struct Live {
    scope: Arc<()>,
    pub(crate) previous: std::collections::BTreeSet<Id>,
    checked: Option<u64>,
    shares: std::collections::BTreeSet<Id>,
    cross: BTreeMap<Id, (Id, Lease)>,
    starting: BTreeMap<Id, Lease>,
    pub(crate) pending: BTreeMap<Id, Id>,
    lease_clock: LeaseClock,
    #[cfg(test)]
    fail_end: bool,
    peers: BTreeMap<Id, Binding>,
    last: u64,
    #[cfg(test)]
    clock: Option<u64>,
}
impl Live {
    pub(crate) fn freeze(&self, h: &mut History) {
        h.access.candidates.frozen.extend(&self.previous);
        h.access.frozen.extend(
            h.access
                .cross
                .keys()
                .copied()
                .filter(|id| self.cross.get(id).is_none_or(|(_, l)| !l.valid()) || !h.cross_ready),
        );
        h.access.frozen.extend(
            h.access
                .shares
                .keys()
                .copied()
                .filter(|id| !self.shares.contains(id) || h.recall.is_none()),
        );
    }
    pub(crate) fn reset_shares(&mut self) {
        self.shares.clear()
    }
    fn time(&self) -> u64 {
        #[cfg(test)]
        if let Some(t) = self.clock {
            return t;
        }
        now()
    }
    fn tick(&mut self) -> u64 {
        self.expire();
        let t = self.time();
        if t < self.last {
            self.peers.clear()
        }
        self.last = t;
        self.peers.retain(|_, b| {
            b.leases.iter().all(Lease::valid)
                && t < b.until
                && b.since.elapsed().as_secs() < b.until - b.issued
        });
        t
    }
    fn find(&self, p: &Peer) -> Option<&Binding> {
        self.peers
            .get(&p.actor())
            .filter(|b| Arc::ptr_eq(&b.peer.0, &p.0))
    }
}

#[derive(Clone)]
pub struct Preview {
    evidence_seq: u64,
    limits: BTreeMap<Id, Lease>,
    requested: u64,
    seal: Option<Box<(Arc<()>, String)>>,
    peer: Peer,
    grant: Grant,
    options: Vec<Clip>,
}
impl Preview {
    pub fn expired(&self) -> bool {
        !(self.grant.issued..self.grant.expires).contains(&now())
            || self.limits.values().any(|l| !l.valid())
    }
    pub fn expires_for(&self, id: Id) -> Option<u64> {
        self.limits.get(&id).map(|l| l.expires)
    }
    pub fn grant(&self) -> &Grant {
        &self.grant
    }
    pub fn options(&self) -> &[Clip] {
        &self.options
    }
    pub fn toggle(&mut self, index: usize) -> Result<()> {
        let c = self.options.get(index).context("版本不存在")?;
        if let Some(i) = self.grant.clips.iter().position(|x| x == c) {
            ensure!(i != 0, "任务不可移除");
            self.grant.clips.remove(i);
        } else {
            ensure!(self.grant.clips.len() < 64, "最多 64 项");
            self.grant.clips.push(c.clone());
        }
        self.clamp();
        Ok(())
    }
    fn clamp(&mut self) {
        self.grant.expires = self
            .grant
            .clips
            .iter()
            .filter_map(|c| self.limits.get(&c.block))
            .fold(self.requested, |n, x| n.min(x.expires));
    }
    pub fn toggle_write(&mut self) {
        self.grant.write = !self.grant.write;
    }
    pub fn lifetime(&mut self, seconds: u64) -> Result<()> {
        ensure!((1..=28800).contains(&seconds), "有效期超限");
        self.requested = self.grant.issued.checked_add(seconds).context("时间越界")?;
        self.clamp();
        Ok(())
    }
}
impl NoteService {
    pub(crate) fn connected(&self, p: &Peer) -> bool {
        let _ = self.flush_expired();
        let mut live = self.live.lock().unwrap();
        live.tick();
        if self.stopped() || live.find(p).is_none() {
            return false;
        }
        let Ok(seq) = self.store.committed_sequence() else {
            return false;
        };
        if live.checked != Some(seq) {
            let Ok(h) = self.store.history(None) else {
                return false;
            };
            let Live { shares, peers, .. } = &mut *live;
            peers.retain(|_, b| {
                b.grant.is_none_or(|id| {
                    let Some(g) = h.access.grants.get(&id) else {
                        return false;
                    };
                    !h.access.ended.contains(&id)
                        && h.access
                            .restrictions(&h.versions[&g.document], &g.clips)
                            .iter()
                            .all(|id| shares.contains(id) || h.access.cross.contains_key(id))
                })
            });
            live.checked = Some(h.seq);
        }
        live.find(p).is_some_and(|b| b.grant.is_some())
    }
    pub(crate) fn freeze_revoked_sources(&self) {
        let mut live = self.live.lock().unwrap();
        let Ok(mut h) = self.store.history(None) else {
            drop(live);
            self.lock_access();
            return;
        };
        self.requests.freeze(&mut h);
        live.peers.retain(|_, p| {
            p.grant
                .into_iter()
                .chain(p.approving)
                .all(|g| !h.access.ended.contains(&g))
        });
        for &id in h.access.cross_ended.keys() {
            live.stop_cross(id);
        }
        live.shares.retain(|id| !h.access.withdrawn.contains(id));
        drop(live);
        let _ = self.flush_expired();
        self.changed();
    }
    pub fn lock_access(&self) {
        self.requests.cancel();
        let mut live = self.live.lock().unwrap();
        live.peers.clear();
        if let Ok(mut h) = self.store.history(None) {
            self.requests.freeze(&mut h);
            live.shares.retain(|id| !h.access.withdrawn.contains(id));
        } else {
            live.reset_shares();
        }
        for l in live.starting.values() {
            l.stop();
        }
        live.scope = Arc::new(());
        for id in live.cross.keys().copied().collect::<Vec<_>>() {
            live.stop_cross(id)
        }
        drop(live);
        let _ = self.flush_expired();
    }
    pub fn register_peer(&self) -> Result<Peer> {
        let mut live = self.live.lock().unwrap();
        let issued = live.tick();
        let peer = Peer(Arc::new(fresh()?));
        ensure!(!live.peers.contains_key(&peer.actor()), "主体重复");
        live.peers.insert(
            peer.actor(),
            Binding {
                peer: peer.clone(),
                issued,
                since: Instant::now(),
                until: issued.checked_add(28800).context("时间越界")?,
                grant: None,
                lifetime: Arc::new(()),
                approving: None,
                leases: vec![],
                link: None,
            },
        );
        Ok(peer)
    }
    pub(crate) fn transport_peer(&self, socket: &std::os::unix::net::UnixStream) -> Result<Peer> {
        let link = Arc::new(socket.try_clone()?);
        let peer = self.register_peer()?;
        self.live
            .lock()
            .unwrap()
            .peers
            .get_mut(&peer.actor())
            .context("closed")?
            .link = Some(link);
        Ok(peer)
    }
    pub fn disconnect(&self, p: &Peer) {
        let mut live = self.live.lock().unwrap();
        if live.find(p).is_some() {
            live.peers.remove(&p.actor());
        }
    }
    pub fn preview(&self, p: &Peer, doc: Id, task: Id) -> Result<Preview> {
        let _ = self.flush_expired();
        let mut h = self.store.history(None)?;
        self.requests.freeze(&mut h);
        let d = h.snapshot.docs.get(&doc).context("请先保存")?;
        let v = &h.versions[&doc];
        let mut options = h.access.choices(d, task, v);
        let target = options
            .iter()
            .find(|c| c.block == task && c.task && Some(c.revision) == v.block(task))
            .context("请选择有可分享正文的未完成任务")?
            .clone();
        let mut live = self.live.lock().unwrap();
        let issued = live.tick();
        if let Some(rows) = &h.recall {
            options.extend(
                rows.values()
                    .filter(|c| h.access.shares[&c.block].target == task)
                    .cloned(),
            );
        }
        options.retain(|c| {
            h.access
                .restrictions(v, std::slice::from_ref(c))
                .iter()
                .all(|id| {
                    live.shares.contains(id)
                        && !h.access.withdrawn.contains(id)
                        && h.recall.as_ref().is_some_and(|r| r.contains_key(id))
                })
        });
        let mut limits = BTreeMap::new();
        if h.cross_ready {
            for (&id, (_, lease)) in &live.cross {
                if let Some(x) = h.cross_current(id, self.identity().generation)
                    && x.target == doc
                    && x.task == task
                    && lease.valid()
                {
                    limits.insert(id, lease.clone());
                    options.push(x.clip());
                }
            }
        }
        let binding = live.find(p).context("连接失效")?;
        ensure!(
            binding.grant.is_none() && binding.approving.is_none(),
            "连接已绑定"
        );
        let grant = Grant {
            id: fresh()?,
            generation: self.identity().generation,
            actor: p.actor(),
            document: doc,
            task,
            issued,
            expires: (issued + 1800).min(binding.until),
            write: false,
            handoff: false,
            clips: vec![target],
        };
        Ok(Preview {
            evidence_seq: h.seq,
            limits,
            requested: grant.expires,
            seal: None,
            peer: p.clone(),
            grant,
            options,
        })
    }
    #[cfg(feature = "test-support")]
    pub fn approval_pending(&self, id: Id) -> bool {
        self.live
            .lock()
            .unwrap()
            .peers
            .values()
            .any(|b| b.approving == Some(id))
    }
    pub fn approve(&self, preview: Preview) -> Result<Id> {
        self.bind_approval(preview, || {})
    }
    fn bind_approval(&self, preview: Preview, after_commit: impl FnOnce()) -> Result<Id> {
        let _ = self.flush_expired();
        let mut live = self.live.lock().unwrap();
        let t = live.tick();
        let g = preview.grant;
        let binding = live.find(&preview.peer).context("连接失效")?;
        ensure!(
            g.actor == preview.peer.actor()
                && binding.grant.is_none()
                && binding.approving.is_none()
                && t < g.expires
                && g.expires <= binding.until,
            "预览已失效"
        );
        let h = self.store.history(None)?;
        let basis = h.required(g.document, &Event::Approve(g.clone()))?;
        ensure!(
            basis.is_empty() || preview.evidence_seq == h.seq,
            "请重新核对证据"
        );
        live.authorize(&h, &g)?;
        let leases = live.permits(&h, &g.clips)?;
        if g.handoff {
            let (scope, text) = preview.seal.as_deref().context("缺失交接预览")?;
            live.check_handoff(&h, &g, scope, text)?;
            let projected = crate::query::View {
                allowed: &|| true,
                handoff: true,
                memory: vec![],
                unavailable: false,
                evidence: basis.iter().any(|b| b.has_sources()),
                namespace: g.id,
                own: vec![],
                clips: &g.clips,
                write: g.write,
                stamp: g.clips.iter().map(|c| Some(c.revision)).collect(),
            };
            let response = crate::query::Queries::default().call(
                &projected,
                "ll_task_context",
                serde_json::json!({"task_block_id":g.task}),
            );
            ensure!(response["isError"] == false, "交接过长，请缩小范围");
        }
        {
            // Reserve the peer, but do not expose the grant until commit.
            // Only the binding owns a strong reference to this permission.
            let link = binding.link.clone();
            let connected = Arc::downgrade(&binding.lifetime);
            let checks = leases.clone();
            let permit = libraline_store::Permit {
                deadline: binding.since
                    + std::time::Duration::from_secs(g.expires - binding.issued),
                connected: Box::new(move || {
                    connected.strong_count() > 0
                        && socket_live(link.as_deref())
                        && checks.iter().all(Lease::valid)
                        && (checks.is_empty() || now() < g.expires)
                }),
            };
            live.peers.get_mut(&g.actor).unwrap().approving = Some(g.id);
            drop(live);
            let result = self.verified_at(
                g.document,
                Event::Approve(g.clone()),
                Some(permit),
                Some(preview.evidence_seq),
            );
            if result.is_ok() {
                after_commit();
            }
            live = self.live.lock().unwrap();
            live.tick();
            let usable = live.peers.get_mut(&g.actor).is_some_and(|b| {
                b.approving.take() == Some(g.id) && socket_live(b.link.as_deref())
            });
            result?;
            let available = self.store.history(None).is_ok_and(|mut h| {
                self.requests.freeze(&mut h);
                !h.access.ended.contains(&g.id)
            });
            if !usable || !available || !leases.iter().all(Lease::valid) || live.time() >= g.expires
            {
                drop(live);
                self.end_binding(g.id, false)?;
                anyhow::bail!("连接或批准已失效");
            }
        }
        let b = live.peers.get_mut(&g.actor).unwrap();
        b.leases = leases;
        b.grant = Some(g.id);
        b.until = g.expires;
        live.tick();
        self.changed();
        Ok(g.id)
    }
    pub fn revoke(&self, id: Id) -> Result<()> {
        let mut live = self.live.lock().unwrap();
        live.scope = Arc::new(());
        let pending = live.peers.values().any(|b| b.approving == Some(id));
        live.peers
            .retain(|_, b| b.grant != Some(id) && b.approving != Some(id));
        drop(live);
        let _ = self.flush_expired();
        self.end_binding(id, pending)
    }

    fn end_binding(&self, id: Id, pending: bool) -> Result<()> {
        // Wait out a writer which may already have crossed its final permit check.
        let Some((doc, ended)) = self.store.with_committed(|h| {
            h.access
                .grants
                .get(&id)
                .map(|g| (g.document, h.access.ended.contains(&id)))
        })?
        else {
            ensure!(pending, "找不到委派");
            return Ok(());
        };
        if !ended {
            if let Err(error) = self.store.record(doc, Event::End(id))
                && !self.store.history(None)?.access.ended.contains(&id)
            {
                return Err(error);
            }
            self.changed();
        }
        Ok(())
    }
    /// Keep the permission lock through delivery. Only the filtered grant is
    /// passed to the transport. No global clock, count, or document metadata.
    pub fn deliver<T>(&self, p: &Peer, send: impl FnOnce(&[Clip], bool) -> T) -> Option<T> {
        self.project(p, |view| {
            (!view.unavailable).then(|| send(view.clips, view.write))
        })
        .flatten()
    }
    pub(crate) fn project<T>(
        &self,
        p: &Peer,
        send: impl FnOnce(crate::query::View<'_>) -> T,
    ) -> Option<T> {
        let _ = self.flush_expired();
        self.store
            .with_guarded_history(
                || self.live.lock().unwrap(),
                |live, h| {
                    live.tick();
                    let id = live.find(p)?.grant?;
                    let g = h.access.grants.get(&id)?;
                    let basis = h.required(g.document, &Event::Approve(g.clone())).ok()?;
                    let sources = self.requests.permits(h, &basis)?;
                    if self.stopped()
                        || (!self.evidence_enabled && !basis.is_empty())
                        || h.access.ended.contains(&id)
                        || g.actor != p.actor()
                        || g.generation != self.identity().generation
                    {
                        return None;
                    }
                    let pins = h.access.restrictions(&h.versions[&g.document], &g.clips);
                    let b = live.find(p)?;
                    if !pins
                        .iter()
                        .all(|id| live.shares.contains(id) || h.access.cross.contains_key(id))
                        || (!b.leases.is_empty() && live.authorize(h, g).is_err())
                    {
                        return None;
                    }
                    let unavailable = !pins.is_empty() && h.recall.is_none();
                    let memory = g
                        .clips
                        .iter()
                        .filter_map(|c| {
                            if h.access.cross.contains_key(&c.block) {
                                Some(c)
                            } else {
                                h.recall.as_ref()?.get(&c.block)
                            }
                        })
                        .collect();
                    let mut stamp: Vec<_> = g
                        .clips
                        .iter()
                        .map(|c| h.versions[&g.document].block(c.block))
                        .collect();
                    if unavailable {
                        stamp.push(None)
                    }
                    let allowed = || {
                        sources.iter().all(|c| c.live())
                            && b.leases.iter().all(Lease::valid)
                            && (g.issued..g.expires).contains(&live.time())
                            && b.since.elapsed().as_secs() < b.until - b.issued
                    };
                    if !allowed() {
                        return None;
                    }
                    Some(send(crate::query::View {
                        allowed: &allowed,
                        handoff: g.handoff,
                        memory,
                        unavailable,
                        evidence: basis.iter().any(|b| b.has_sources()),
                        namespace: g.id,
                        own: h
                            .access
                            .order
                            .iter()
                            .map(|id| &h.access.children[id])
                            .filter(|c| c.grant == g.id)
                            .collect(),
                        clips: &g.clips,
                        write: g.write && !unavailable,
                        stamp,
                    }))
                },
            )
            .ok()
            .flatten()
    }
    pub fn visible(&self, p: &Peer, id: Id, revision: Option<u64>) -> Option<Clip> {
        self.deliver(p, |clips, _| {
            clips
                .iter()
                .filter(|c| c.block == id && revision.is_none_or(|r| r == c.revision))
                .max_by_key(|c| c.revision)
                .cloned()
        })
        .flatten()
    }
}

impl NoteService {
    /// Return the local immutable receipt ID only to an authenticated peer.
    pub fn contribute(
        &self,
        p: &Peer,
        submission: libraline_core::collaboration::Submission,
    ) -> Result<Id> {
        let _ = self.flush_expired();
        use libraline_core::collaboration::Child;
        let mut live = self.live.lock().unwrap();
        let at = live.tick();
        let b = live.find(p).context("NOT_FOUND_OR_FORBIDDEN")?;
        let grant = b.grant.context("NOT_FOUND_OR_FORBIDDEN")?;
        ensure!(submission.valid_namespace(grant), "NOT_FOUND_OR_FORBIDDEN");
        let deadline = b.since + std::time::Duration::from_secs(b.until - b.issued);
        let link = b.link.clone();
        let connected = Arc::downgrade(&b.lifetime);
        let checks = b.leases.clone();
        let epoch = self.requests.epoch();
        let mut h = self.store.history(None)?;
        self.requests.freeze(&mut h);
        let grant_record = h
            .access
            .grants
            .get(&grant)
            .context("NOT_FOUND_OR_FORBIDDEN")?;
        let sources = self
            .requests
            .permits(
                &h,
                &h.required(grant_record.document, &Event::Approve(grant_record.clone()))?,
            )
            .context("NOT_FOUND_OR_FORBIDDEN")?;
        let protected = !sources.is_empty();
        let deadline = libraline_store::Permit {
            deadline,
            connected: Box::new(move || {
                if (protected && epoch.strong_count() == 0)
                    || sources.iter().any(|s| !s.live())
                    || connected.strong_count() == 0
                    || !checks.iter().all(Lease::valid)
                {
                    return false;
                }
                socket_live(link.as_deref())
            }),
        };
        let g = grant_record;
        ensure!(
            g.actor == p.actor()
                && g.write
                && g.generation == self.identity().generation
                && !h.access.ended.contains(&g.id),
            "NOT_FOUND_OR_FORBIDDEN"
        );
        if !b.leases.is_empty() {
            live.authorize(&h, g)?;
        }
        let op = submission.op().to_owned();
        let child = Child {
            id: fresh()?,
            revision: 1,
            grant,
            actor: g.actor,
            task: g.task,
            at,
            submission,
            hash: String::new(),
            stale_at_commit: false,
        };
        drop(live);
        self.store
            .record_until(g.document, Event::Submit(Box::new(child)), Some(deadline))?;
        self.changed();
        let receipt = self
            .lookup_receipt(g.generation, g.actor, &op)?
            .context("STORE_UNAVAILABLE")?;
        let mut live = self.live.lock().unwrap();
        live.tick();
        ensure!(live.find(p).is_some(), "NOT_FOUND_OR_FORBIDDEN");
        Ok(receipt.id)
    }
    /// Owner-only lookup after a lost response. Never remints an agent lease.
    pub fn audit(
        &self,
        generation: Id,
        actor: Id,
        op: &str,
    ) -> Result<Option<libraline_core::collaboration::Child>> {
        let _ = self.flush_expired();
        self.lookup_receipt(generation, actor, op)
    }
    fn lookup_receipt(
        &self,
        generation: Id,
        actor: Id,
        op: &str,
    ) -> Result<Option<libraline_core::collaboration::Child>> {
        let h = self.store.history(None)?;
        Ok(h.access
            .operations
            .get(&(generation, actor, op.to_owned()))
            .map(|id| h.access.children[id].clone()))
    }
}

impl NoteService {
    /// Owner-only CAS on the immutable proposal and current body.
    pub fn share(
        &self,
        doc: Id,
        card: &libraline_core::review::Card,
        target: Id,
        target_rev: u64,
        summary: String,
    ) -> Result<Id> {
        self.share_at(doc, card, target, target_rev, summary, None)
    }
    pub fn share_at(
        &self,
        doc: Id,
        card: &libraline_core::review::Card,
        target: Id,
        target_rev: u64,
        summary: String,
        expected: Option<u64>,
    ) -> Result<Id> {
        let _ = self.flush_expired();
        let live = self.live.lock().unwrap();
        let id = fresh()?;
        let s = libraline_core::memory::Share {
            id,
            document: doc,
            proposal: card.child.id,
            decision: card.decision().and_then(|r| r.decision).context("未确认")?,
            version: card.reviews.len() as u64,
            target,
            target_rev,
            summary,
            at: now(),
        };
        let mut h = self.store.history(None)?;
        live.freeze(&mut h);
        self.requests.freeze(&mut h);
        let current = h
            .access
            .card(card.child.id, h.versions.get(&doc).context("文档失效")?)
            .context("记录缺失")?;
        ensure!(!current.stale && &current == card, "请先复核来源分享");
        let epoch = self.requests.epoch();
        let scope = live.scope.clone();
        drop(live);
        self.verified_at(doc, Event::Share(s), None, expected)?;
        let mut live = self.live.lock().unwrap();
        let mut h = self.store.history(None)?;
        self.requests.freeze(&mut h);
        ensure!(
            Arc::ptr_eq(&live.scope, &scope)
                && epoch.strong_count() > 0
                && !h.access.withdrawn.contains(&id),
            "分享已失效"
        );
        live.shares.insert(id);
        drop(live);
        self.changed();
        Ok(id)
    }
    pub fn schedule(&self, doc: Id, change: libraline_core::access::Schedule) -> Result<()> {
        let _ = self.flush_expired();
        self.store.record(doc, Event::Schedule(change))?;
        self.changed();
        Ok(())
    }
    pub fn share_enabled(&self, id: Id) -> bool {
        self.live.lock().unwrap().shares.contains(&id)
    }
    pub fn unshare(&self, doc: Id, id: Id) -> Result<()> {
        let _ = self.flush_expired();
        let mut live = self.live.lock().unwrap();
        live.shares.remove(&id);
        live.checked = None;
        drop(live);
        self.store.record(doc, Event::Unshare(id))?;
        self.changed();
        Ok(())
    }
    pub fn rebuild_recall(&self) -> Result<()> {
        let _ = self.flush_expired();
        self.store.rebuild_recall()?;
        self.changed();
        Ok(())
    }
    pub fn transition(
        &self,
        doc: Id,
        task: Id,
        expected: u64,
        change: libraline_core::workflow::Change,
        reason: String,
    ) -> Result<libraline_store::journal::History> {
        let _ = self.flush_expired();
        let seq = self.verified_record(
            doc,
            Event::Transition(libraline_core::workflow::Transition {
                task,
                expected,
                change,
                reason,
                at: now(),
            }),
            None,
        )?;
        self.changed();
        let mut live = self.live.lock().unwrap();
        let mut h = self.store.history(None)?;
        if h.seq != seq {
            h = self.store.history(Some(seq))?;
        }
        live.freeze(&mut h);
        self.requests.freeze(&mut h);
        live.peers
            .retain(|_, b| b.grant.is_none_or(|g| !h.access.ended.contains(&g)));
        Ok(h)
    }
    pub fn review(
        &self,
        doc: Id,
        card: &libraline_core::review::Card,
        body: u64,
        action: libraline_core::review::Action,
        text: String,
    ) -> Result<u64> {
        let _ = self.flush_expired();
        use libraline_core::review::{Action, Review};
        ensure!(card.allowed(action), "当前状态不允许此操作");
        let live = self.live.lock().unwrap();
        if matches!(
            action,
            Action::Accept | Action::Replace | Action::Reply | Action::Changes
        ) {
            let mut h = self.store.history(None)?;
            live.freeze(&mut h);
            self.requests.freeze(&mut h);
            let current = h
                .access
                .card(card.child.id, h.versions.get(&doc).context("文档失效")?)
                .context("记录缺失")?;
            ensure!(current.allowed(action), "请复核授权与索引");
        }
        let decision = if action == Action::Accept {
            Some(fresh()?)
        } else {
            card.decision().and_then(|r| r.decision)
        };
        let r = Review {
            proposal: card.child.id,
            task: card.child.task,
            body,
            expected: card.reviews.len() as u64,
            action,
            reply: if matches!(action, Action::Reply | Action::Changes) {
                Some(fresh()?)
            } else {
                None
            },
            decision,
            text,
            at: now(),
        };
        let permit = if matches!(
            action,
            Action::Accept | Action::Replace | Action::Reply | Action::Changes
        ) {
            let h = self.store.history(None)?;
            let grant = &h.access.grants[&h.access.children[&r.proposal].grant];
            let leases = live.permits(&h, &grant.clips)?;
            (!leases.is_empty()).then(|| libraline_store::Permit {
                deadline: Instant::now() + std::time::Duration::from_secs(1800),
                connected: Box::new(move || leases.iter().all(Lease::valid)),
            })
        } else {
            None
        };
        drop(live);
        let seq = self.verified_record(doc, Event::Review(r), permit)?;
        self.changed();
        Ok(seq)
    }
}

impl NoteService {
    /// Owner UI only. No peer operation accepts an owner event.
    pub fn decide(&self, doc: Id, command: libraline_core::memory::OwnerDecision) -> Result<u64> {
        self.decide_at(doc, command, None)
    }
    pub fn decide_at(
        &self,
        doc: Id,
        command: libraline_core::memory::OwnerDecision,
        expected: Option<u64>,
    ) -> Result<u64> {
        let _ = self.flush_expired();
        let live = self.live.lock().unwrap();
        if matches!(
            command.change,
            libraline_core::memory::DecisionChange::Reaffirm
        ) {
            let mut h = self.store.history(None)?;
            live.freeze(&mut h);
            self.requests.freeze(&mut h);
            let old = h
                .access
                .decisions
                .get(&command.id)
                .and_then(|c| c.last())
                .context("决定不存在")?;
            if let Some(proposal) = old.proposal {
                ensure!(
                    h.access
                        .card(proposal, h.versions.get(&doc).context("文档不存在")?)
                        .is_some_and(|c| !c.stale),
                    "请先复核来源分享"
                );
            }
        }
        drop(live);
        let seq = self.verified_at(doc, Event::Decide(Box::new(command)), None, expected)?;
        self.changed();
        Ok(seq)
    }
}

#[cfg(test)]
mod tests;

impl CrossPreview {
    #[cfg(feature = "test-support")]
    pub fn expire_for_test(&self) {
        self.lease.stop();
    }
    pub fn expired(&self) -> bool {
        !self.lease.valid()
    }
    pub fn record(&self) -> &libraline_core::memory::Cross {
        &self.record
    }
}
#[derive(Clone)]
pub struct CrossPreview {
    sealed: Vec<u8>,
    record: libraline_core::memory::Cross,
    scope: Arc<()>,
    start: Instant,
    lease: Lease,
}

impl NoteService {
    pub fn preview_cross(
        &self,
        decision: Id,
        target: Id,
        task: Id,
        summary: String,
        previous: Option<Id>,
    ) -> Result<CrossPreview> {
        let _ = self.flush_expired();
        let live = self.live.lock().unwrap();
        let mut h = self.store.history(None)?;
        self.requests.freeze(&mut h);
        let generation = self.identity().generation;
        let d = h
            .access
            .decisions
            .get(&decision)
            .and_then(|chain| chain.last())
            .context("决定不存在")?;
        let (issued, start, epoch) = live.lease_clock.read().context("时钟不可用")?;
        let record = libraline_core::memory::Cross {
            id: fresh()?,
            generation,
            source: d.document,
            source_seq: h.note_revisions[&d.document],
            decision,
            version: d.version,
            dependencies: d.dependencies.clone(),
            target,
            target_seq: *h.note_revisions.get(&target).context("目标不存在")?,
            task,
            revision: h.versions[&target].block(task).context("任务不存在")?,
            summary,
            issued,
            expires: issued.checked_add(1800).context("期限错误")?,
            previous,
        };
        ensure!(h.can_cross(&record, generation), "请核对来源和目标任务");
        Ok(CrossPreview {
            lease: Lease {
                clock: live.lease_clock.clone(),
                epoch,
                start,
                expires: record.expires,
                stopped: Default::default(),
            },
            sealed: serde_json::to_vec(&record)?,
            record,
            scope: live.scope.clone(),
            start: Instant::now(),
        })
    }
    pub fn approve_cross(&self, p: &CrossPreview) -> Result<u64> {
        self.activate_cross(p, || {})
    }
    fn activate_cross(&self, p: &CrossPreview, after_commit: impl FnOnce()) -> Result<u64> {
        let _ = self.flush_expired();
        let mut live = self.live.lock().unwrap();
        ensure!(
            Arc::ptr_eq(&live.scope, &p.scope) && p.sealed == serde_json::to_vec(&p.record)?,
            "预览已关闭或内容改变"
        );
        let x = &p.record;
        let existing = self.store.history(None)?.access.cross.contains_key(&x.id);
        let prior = x
            .previous
            .map(|id| live.cross.get(&id).map(|(_, l)| l.clone()));
        let lease = p.lease.clone();
        if !existing {
            ensure!(!live.starting.contains_key(&x.id), "批准处理中");
            live.starting.insert(x.id, lease.clone());
        }
        drop(live);
        let result = self.verified_record(
            x.source,
            Event::Cross(Box::new(x.clone())),
            Some(libraline_store::Permit {
                deadline: p.start + std::time::Duration::from_secs(1800),
                connected: Box::new(move || {
                    lease.valid()
                        && prior
                            .as_ref()
                            .is_none_or(|previous| previous.as_ref().is_some_and(Lease::valid))
                }),
            }),
        );
        if existing {
            return result;
        }
        after_commit();
        let mut live = self.live.lock().unwrap();
        live.starting.remove(&x.id);
        let seq = result?;
        // Cancellation may race the last permit check inside the transaction.
        // Re-read only after taking Live so revocation cannot miss this lease.
        let current = self.store.history(None).is_ok_and(|mut h| {
            self.requests.freeze(&mut h);
            h.cross_current(x.id, self.identity().generation).is_some()
        });
        if !current || !p.lease.valid() || !Arc::ptr_eq(&live.scope, &p.scope) {
            p.lease.stop();
            live.pending.insert(x.id, x.source);
            drop(live);
            self.flush_expired()?;
            anyhow::bail!("批准已失效");
        }
        if let Some(old) = x.previous
            && let Some((_, lease)) = live.cross.remove(&old)
        {
            lease.stop()
        }
        live.cross.insert(x.id, (x.source, p.lease.clone()));
        self.changed();
        Ok(seq)
    }

    #[cfg(test)]
    fn selectable_cross(&self, target: Id, task: Id) -> Result<Vec<Clip>> {
        let _ = self.flush_expired();
        let live = self.live.lock().unwrap();
        let h = self.store.history(None)?;
        if !h.cross_ready {
            return Ok(Vec::new());
        }
        Ok(live
            .cross
            .iter()
            .filter_map(|(id, (_, lease))| {
                let x = h.cross_current(*id, self.identity().generation)?;
                (x.target == target
                    && x.task == task
                    && (x.issued..x.expires).contains(&now())
                    && lease.valid())
                .then(|| x.clip())
            })
            .collect())
    }
}

// mach_continuous_time includes sleep. Never replace it with a wall-clock
// fallback on unsupported systems.
#[cfg(target_os = "macos")]
fn continuous() -> Option<u64> {
    #[repr(C)]
    struct Timebase {
        numer: u32,
        denom: u32,
    }
    unsafe extern "C" {
        fn mach_timebase_info(info: *mut Timebase) -> i32;
        fn mach_continuous_time() -> u64;
    }
    let mut info = Timebase { numer: 0, denom: 0 };
    // SAFETY: writable repr(C) mach_timebase_info_data_t, no retained pointer.
    if unsafe { mach_timebase_info(&mut info) } != 0 || info.numer == 0 || info.denom == 0 {
        return None;
    }
    // SAFETY: reads Darwin's continuous counter without arguments.
    let ticks = unsafe { mach_continuous_time() };
    u64::try_from(u128::from(ticks) * u128::from(info.numer) / u128::from(info.denom)).ok()
}
#[cfg(not(target_os = "macos"))]
fn continuous() -> Option<u64> {
    None
}

#[derive(Default)]
struct ClockState {
    last: Option<(u64, u64)>,
    epoch: u64,
    #[cfg(test)]
    sample: Option<Option<(u64, u64)>>,
}
#[derive(Default, Clone)]
struct LeaseClock(Arc<std::sync::Mutex<ClockState>>);
impl LeaseClock {
    fn read(&self) -> Option<(u64, u64, u64)> {
        let mut state = self.0.lock().ok()?;
        let system = || {
            Some((
                u64::try_from(
                    SystemTime::now()
                        .duration_since(UNIX_EPOCH)
                        .ok()?
                        .as_nanos(),
                )
                .ok()?,
                continuous()?,
            ))
        };
        #[cfg(test)]
        let value = state.sample.unwrap_or_else(system);
        #[cfg(not(test))]
        let value = system();
        let bad = match (state.last, value) {
            (_, None) => true,
            (Some((a, b)), Some((utc, ticks))) => utc < a || ticks < b,
            _ => false,
        };
        // Retain each independent high-water mark across outages and rollbacks.
        if let Some((utc, ticks)) = value {
            let (a, b) = state.last.unwrap_or_default();
            state.last = Some((a.max(utc), b.max(ticks)));
        }
        if bad {
            state.epoch = state.epoch.saturating_add(1);
            return None;
        }
        let (utc, ticks) = value?;
        Some((utc / 1_000_000_000, ticks, state.epoch))
    }
}
#[derive(Clone)]
struct Lease {
    clock: LeaseClock,
    epoch: u64,
    start: u64,
    expires: u64,
    stopped: Arc<std::sync::atomic::AtomicBool>,
}
impl Lease {
    fn stop(&self) {
        self.stopped
            .store(true, std::sync::atomic::Ordering::Release)
    }
    fn valid(&self) -> bool {
        if !self.clock.read().is_some_and(|(utc, ticks, epoch)| {
            epoch == self.epoch
                && utc < self.expires
                && ticks
                    .checked_sub(self.start)
                    .is_some_and(|elapsed| elapsed < 1_800_000_000_000)
        }) {
            self.stop()
        }
        !self.stopped.load(std::sync::atomic::Ordering::Acquire)
    }
}
impl Live {
    fn stop_cross(&mut self, id: Id) {
        if let Some(lease) = self.starting.get(&id) {
            lease.stop();
        }
        if let Some((source, lease)) = self.cross.remove(&id) {
            lease.stop();
            self.pending.insert(id, source);
        }
    }
    fn expire(&mut self) {
        // A preview can outlive a period with no approved edges.
        let _ = self.lease_clock.read();
        let ids = self
            .cross
            .iter()
            .filter_map(|(id, (_, l))| (!l.valid()).then_some(*id))
            .collect::<Vec<_>>();
        for id in ids {
            self.stop_cross(id)
        }
    }
    fn authorize(&self, h: &History, g: &Grant) -> Result<()> {
        let v = h.versions.get(&g.document).context("任务不存在")?;
        for id in h.access.restrictions(v, &g.clips) {
            if h.access.cross.contains_key(&id) {
                let x = h.cross_current(id, g.generation).context("批准已失效")?;
                ensure!(
                    h.cross_ready
                        && x.target == g.document
                        && x.task == g.task
                        && g.clips.contains(&x.clip())
                        && g.expires <= x.expires
                        && self.cross.get(&id).is_some_and(|(_, l)| l.valid()),
                    "跨文档批准失效"
                );
            } else {
                ensure!(
                    self.shares.contains(&id)
                        && !h.access.withdrawn.contains(&id)
                        && h.recall.as_ref().is_some_and(|r| r.contains_key(&id)),
                    "分享失效或索引未就绪"
                );
            }
        }
        Ok(())
    }
    fn permits(&self, h: &History, clips: &[Clip]) -> Result<Vec<Lease>> {
        clips
            .iter()
            .filter_map(|c| {
                let (_, x) = h.access.cross.get(&c.block)?;
                Some(
                    self.cross
                        .get(&x.id)
                        .filter(|(_, l)| {
                            h.cross_ready
                                && l.valid()
                                && h.cross_current(x.id, x.generation).is_some()
                        })
                        .map(|(_, l)| l.clone())
                        .context("跨文档批准失效"),
                )
            })
            .collect()
    }
}
impl NoteService {
    /// Never wait on the writer under the permission lock during termination.
    pub fn flush_expired(&self) -> Result<()> {
        let pending = {
            let mut live = self.live.lock().unwrap();
            live.expire();
            live.pending.clone()
        };
        let mut failed = false;
        for (id, source) in pending {
            #[cfg(test)]
            if self.live.lock().unwrap().fail_end {
                failed = true;
                continue;
            }
            if self.store.record(source, Event::EndCross(id)).is_err() {
                failed = true;
                continue;
            }
            self.live.lock().unwrap().pending.remove(&id);
            self.changed();
        }
        ensure!(!failed, "已冻结，请重试写入终止记录");
        Ok(())
    }
    pub fn stop_cross(&self, id: Id) -> Result<()> {
        self.live.lock().unwrap().stop_cross(id);
        let _ = self.flush_expired();
        ensure!(
            !self.live.lock().unwrap().pending.contains_key(&id),
            "已冻结，请重试写入终止记录"
        );
        Ok(())
    }
}
