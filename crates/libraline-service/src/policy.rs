//! A Peer is a process-local capability. Neither its pointer nor a resume
//! token is serialized. Historical actor IDs alone never authorize a read.
use super::*;
use anyhow::{Context, ensure};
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
    peers: BTreeMap<Id, Binding>,
    last: u64,
    #[cfg(test)]
    clock: Option<u64>,
}
impl Live {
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

pub struct Preview {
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
        !self.stopped() && live.find(p).is_some_and(|b| b.grant.is_some())
    }
    pub fn lock_access(&self) {
        self.live.lock().unwrap().peers.clear();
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
        let h = self.history(None)?;
        let d = h.snapshot.docs.get(&doc).context("请先保存")?;
        let v = &h.versions[&doc];
        let options = h.access.choices(d, task, v);
        let target = options
            .iter()
            .find(|c| c.block == task && c.task && Some(c.revision) == v.block(task))
            .context("请选择有可分享正文的未完成任务")?
            .clone();
        let mut live = self.live.lock().unwrap();
        let issued = live.tick();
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
            clips: vec![target],
        };
        Ok(Preview {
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
        live.peers.retain(|_, b| b.grant != Some(id));
        let h = self.history(None)?;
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
        self.project(p, |view| send(view.clips, view.write))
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
                let stamp = g
                    .clips
                    .iter()
                    .map(|c| h.versions[&g.document].block(c.block))
                    .collect();
                Some(send(crate::query::View {
                    namespace: g.id,
                    own: h
                        .access
                        .order
                        .iter()
                        .map(|id| &h.access.children[id])
                        .filter(|c| c.grant == g.id)
                        .collect(),
                    clips: &g.clips,
                    write: g.write,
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
        let h = self.history(None)?;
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
        let h = self.history(None)?;
        Ok(h.access
            .operations
            .get(&(generation, actor, op.to_owned()))
            .map(|id| h.access.children[id].clone()))
    }
}

impl NoteService {
    /// Owner-only CAS on the immutable proposal and current body.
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
        let h = self.history(Some(seq))?;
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

#[cfg(test)]
mod tests;
