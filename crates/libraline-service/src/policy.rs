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
struct Binding {
    peer: Peer,
    since: Instant,
    issued: u64,
    until: u64,
    grant: Option<Id>,
    link: Option<Arc<std::os::unix::net::UnixStream>>,
}
#[derive(Default)]
pub(crate) struct Live {
    scope: Arc<()>,
    pub(crate) previous: std::collections::BTreeSet<Id>,
    checked: Option<u64>,
    shares: std::collections::BTreeSet<Id>,
    #[cfg(test)]
    cross: BTreeMap<Id, Instant>,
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
        let t = self.time();
        if t < self.last {
            self.peers.clear()
        }
        self.last = t;
        self.peers
            .retain(|_, b| t < b.until && b.since.elapsed().as_secs() < b.until - b.issued);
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
    seal: Option<(Arc<()>, String)>,
    peer: Peer,
    grant: Grant,
    options: Vec<Clip>,
}
impl Preview {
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
        Ok(())
    }
    pub fn toggle_write(&mut self) {
        self.grant.write = !self.grant.write;
    }
    pub fn lifetime(&mut self, seconds: u64) -> Result<()> {
        ensure!((1..=28800).contains(&seconds), "有效期超限");
        self.grant.expires = self.grant.issued.checked_add(seconds).context("时间越界")?;
        Ok(())
    }
}
impl NoteService {
    pub(crate) fn connected(&self, p: &Peer) -> bool {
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
                            .is_subset(shares)
                })
            });
            live.checked = Some(h.seq);
        }
        live.find(p).is_some_and(|b| b.grant.is_some())
    }
    pub fn lock_access(&self) {
        let mut live = self.live.lock().unwrap();
        live.peers.clear();
        live.scope = Arc::new(());
        #[cfg(test)]
        live.cross.clear();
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
        let h = self.store.history(None)?;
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
                        && h.recall.as_ref().is_some_and(|r| r.contains_key(id))
                })
        });
        let binding = live.find(p).context("连接失效")?;
        ensure!(binding.grant.is_none(), "连接已绑定");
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
            seal: None,
            peer: p.clone(),
            grant,
            options,
        })
    }
    pub fn approve(&self, preview: Preview) -> Result<Id> {
        let mut live = self.live.lock().unwrap();
        let t = live.tick();
        let g = preview.grant;
        let binding = live.find(&preview.peer).context("连接失效")?;
        ensure!(
            g.actor == preview.peer.actor()
                && binding.grant.is_none()
                && t < g.expires
                && g.expires <= binding.until,
            "预览已失效"
        );
        let h = self.store.history(None)?;
        ensure!(
            h.access
                .restrictions(&h.versions[&g.document], &g.clips)
                .iter()
                .all(|id| live.shares.contains(id)
                    && h.recall.as_ref().is_some_and(|r| r.contains_key(id))),
            "分享失效或索引未就绪"
        );
        if g.handoff {
            let (scope, text) = preview.seal.as_ref().context("缺失交接预览")?;
            live.check_handoff(&h, &g, scope, text)?;
            let projected = crate::query::View {
                handoff: true,
                memory: vec![],
                unavailable: false,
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
        self.store.record(g.document, Event::Approve(g.clone()))?;
        let b = live.peers.get_mut(&g.actor).unwrap();
        b.grant = Some(g.id);
        b.until = g.expires;
        live.tick();
        self.changed();
        Ok(g.id)
    }
    pub fn revoke(&self, id: Id) -> Result<()> {
        let mut live = self.live.lock().unwrap();
        live.scope = Arc::new(());
        #[cfg(test)]
        live.cross.clear();
        live.peers.retain(|_, b| b.grant != Some(id));
        let h = self.store.history(None)?;
        let g = h.access.grants.get(&id).context("找不到委派")?;
        if !h.access.ended.contains(&id) {
            self.store.record(g.document, Event::End(id))?;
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
        let mut live = self.live.lock().ok()?;
        self.store
            .with_committed(|h| {
                live.tick();
                let id = live.find(p)?.grant?;
                let g = h.access.grants.get(&id)?;
                if self.stopped()
                    || h.access.ended.contains(&id)
                    || g.actor != p.actor()
                    || g.generation != self.identity().generation
                {
                    return None;
                }
                let pins = h.access.restrictions(&h.versions[&g.document], &g.clips);
                if !pins.is_subset(&live.shares) {
                    return None;
                }
                let unavailable = !pins.is_empty() && h.recall.is_none();
                let memory = g
                    .clips
                    .iter()
                    .filter_map(|c| h.recall.as_ref()?.get(&c.block))
                    .collect();
                let mut stamp: Vec<_> = g
                    .clips
                    .iter()
                    .map(|c| h.versions[&g.document].block(c.block))
                    .collect();
                if unavailable {
                    stamp.push(None)
                }
                Some(send(crate::query::View {
                    handoff: g.handoff,
                    memory,
                    unavailable,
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
            })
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
        use libraline_core::collaboration::Child;
        let mut live = self.live.lock().unwrap();
        let at = live.tick();
        let b = live.find(p).context("NOT_FOUND_OR_FORBIDDEN")?;
        let grant = b.grant.context("NOT_FOUND_OR_FORBIDDEN")?;
        ensure!(submission.valid_namespace(grant), "NOT_FOUND_OR_FORBIDDEN");
        let deadline = b.since + std::time::Duration::from_secs(b.until - b.issued);
        let link = b.link.clone();
        let deadline = libraline_store::Permit {
            deadline,
            connected: Box::new(move || {
                let Some(socket) = &link else { return true };
                // A closed Unix stream is readable on macOS even if poll
                // reports no HUP. A write requires a quiet, live stream.
                use rustix::net::{RecvFlags, recv};
                matches!(
                    recv(socket, &mut [0u8; 1], RecvFlags::PEEK | RecvFlags::DONTWAIT),
                    Err(rustix::io::Errno::AGAIN)
                )
            }),
        };
        let h = self.store.history(None)?;
        let g = h
            .access
            .grants
            .get(&grant)
            .context("NOT_FOUND_OR_FORBIDDEN")?;
        ensure!(
            g.actor == p.actor()
                && g.write
                && g.generation == self.identity().generation
                && !h.access.ended.contains(&g.id),
            "NOT_FOUND_OR_FORBIDDEN"
        );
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
        self.store
            .record_until(g.document, Event::Submit(Box::new(child)), Some(deadline))?;
        self.changed();
        let receipt = self
            .audit(g.generation, g.actor, &op)?
            .context("STORE_UNAVAILABLE")?;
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
        let mut live = self.live.lock().unwrap();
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
        let current = h
            .access
            .card(card.child.id, h.versions.get(&doc).context("文档失效")?)
            .context("记录缺失")?;
        ensure!(!current.stale && &current == card, "请先复核来源分享");
        self.store.record(doc, Event::Share(s))?;
        live.shares.insert(id);
        self.changed();
        Ok(id)
    }
    pub fn schedule(&self, doc: Id, change: libraline_core::access::Schedule) -> Result<()> {
        self.store.record(doc, Event::Schedule(change))?;
        self.changed();
        Ok(())
    }
    pub fn share_enabled(&self, id: Id) -> bool {
        self.live.lock().unwrap().shares.contains(&id)
    }
    pub fn unshare(&self, doc: Id, id: Id) -> Result<()> {
        let mut live = self.live.lock().unwrap();
        live.shares.remove(&id);
        live.checked = None;
        self.store.record(doc, Event::Unshare(id))?;
        self.changed();
        Ok(())
    }
    pub fn rebuild_recall(&self) -> Result<()> {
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
        let mut live = self.live.lock().unwrap();
        let seq = self.store.record(
            doc,
            Event::Transition(libraline_core::workflow::Transition {
                task,
                expected,
                change,
                reason,
                at: now(),
            }),
        )?;
        self.changed();
        let h = self.store.history(Some(seq))?;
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
        use libraline_core::review::{Action, Review};
        ensure!(card.allowed(action), "当前状态不允许此操作");
        let live = self.live.lock().unwrap();
        if matches!(
            action,
            Action::Accept | Action::Replace | Action::Reply | Action::Changes
        ) {
            let mut h = self.store.history(None)?;
            live.freeze(&mut h);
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
        let seq = self.store.record(doc, Event::Review(r))?;
        self.changed();
        Ok(seq)
    }
}

impl NoteService {
    /// Owner UI only. No peer operation accepts an owner event.
    pub fn decide(&self, doc: Id, command: libraline_core::memory::OwnerDecision) -> Result<u64> {
        let live = self.live.lock().unwrap();
        if matches!(
            command.change,
            libraline_core::memory::DecisionChange::Reaffirm
        ) {
            let mut h = self.store.history(None)?;
            live.freeze(&mut h);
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
        let seq = self.store.record(doc, Event::Decide(Box::new(command)))?;
        self.changed();
        Ok(seq)
    }
}

#[cfg(test)]
mod tests;

// No production caller until the delivery/lifetime gates are connected.
#[cfg(test)]
#[derive(Clone)]
struct CrossPreview {
    sealed: Vec<u8>,
    record: libraline_core::memory::Cross,
    scope: Arc<()>,
    start: Instant,
}

#[cfg(test)]
impl NoteService {
    fn preview_cross(
        &self,
        decision: Id,
        target: Id,
        task: Id,
        summary: String,
        previous: Option<Id>,
    ) -> Result<CrossPreview> {
        let live = self.live.lock().unwrap();
        let h = self.store.history(None)?;
        let generation = self.identity().generation;
        let d = h
            .access
            .decisions
            .get(&decision)
            .and_then(|chain| chain.last())
            .context("决定不存在")?;
        let issued = now();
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
            sealed: serde_json::to_vec(&record)?,
            record,
            scope: live.scope.clone(),
            start: Instant::now(),
        })
    }
    fn approve_cross(&self, p: &CrossPreview) -> Result<u64> {
        let mut live = self.live.lock().unwrap();
        ensure!(
            Arc::ptr_eq(&live.scope, &p.scope) && p.sealed == serde_json::to_vec(&p.record)?,
            "预览已关闭或内容改变"
        );
        let x = &p.record;
        let issued = x.issued;
        let expires = x.expires;
        let seq = self.store.record_until(
            x.source,
            Event::Cross(Box::new(x.clone())),
            Some(libraline_store::Permit {
                deadline: p.start + std::time::Duration::from_secs(1800),
                connected: Box::new(move || (issued..expires).contains(&now())),
            }),
        )?;
        if let Some(old) = x.previous {
            live.cross.remove(&old);
        }
        live.cross.entry(x.id).or_insert(p.start);
        self.changed();
        Ok(seq)
    }

    fn selectable_cross(&self, target: Id, task: Id) -> Result<Vec<Clip>> {
        let live = self.live.lock().unwrap();
        let h = self.store.history(None)?;
        Ok(live
            .cross
            .iter()
            .filter_map(|(id, start)| {
                let x = h.cross_current(*id, self.identity().generation)?;
                (x.target == target
                    && x.task == task
                    && (x.issued..x.expires).contains(&now())
                    && start.elapsed().as_secs() < 1800)
                    .then(|| x.clip())
            })
            .collect())
    }
}
