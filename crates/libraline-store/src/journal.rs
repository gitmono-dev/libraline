//! Schemas 2 through 4. Immutable body transactions are authoritative; document,
//! version, order, reference, ownership and receipt tables are caches.
use super::*;
use libraline_core::access::{Access, Event};
use libraline_core::collaboration::{Child, Submission};
use libraline_core::{memory::Cross, revision::Versions};
use libraline_core::{review::Action, workflow::Change};
use redb::ReadTransaction;

pub(crate) mod archive;
pub mod evidence;
mod recall;
const LOG: Table = TableDefinition::new("ll_journal");
const HEADS: Table = TableDefinition::new("ll_heads");
const TAIL: &str = "journal_tail";

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
struct Tail {
    seq: u64,
    hash: String,
}

#[derive(Clone, Serialize, Deserialize)]
struct Head {
    doc: Document,
    versions: Versions,
    seq: u64,
}

#[derive(Clone, Serialize, Deserialize)]
struct BodySave {
    receipt: Receipt,
    doc: Document,
    issued: Set<Id>,
    images: Set<String>,
    prefix: Prefix,
}

#[derive(Clone, Serialize, Deserialize)]
struct Entry {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    basis: Vec<evidence::Basis>,
    schema: u32,
    seq: u64,
    previous: String,
    millis: u64,
    actor: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    save: Option<BodySave>,
    #[serde(skip_serializing_if = "Option::is_none")]
    action: Option<(Identity, Id, Event)>,
}

#[derive(Default)]
pub struct History {
    pub evidence: evidence::Ledger,
    pins: Map<Id, (Id, Event, Vec<evidence::Basis>)>,
    pub cross_ready: bool,
    pub recall: Option<Map<Id, libraline_core::access::Clip>>,
    pub access: Access,
    pub seq: u64,
    pub snapshot: Snapshot,
    pub versions: Map<Id, Versions>,
    pub note_revisions: Map<Id, u64>,
    receipts: Map<Id, Receipt>,
}

pub(super) fn metadata(db: &Database) -> Result<Meta> {
    let tx = db.begin_read()?;
    let m: Meta = decode(
        tx.open_table(META)?
            .get("workspace")?
            .context("元信息缺失")?
            .value(),
    )?;
    m.clone().check()?;
    Ok(m)
}

pub(super) fn init(tx: &redb::WriteTransaction, snap: &Snapshot) -> Result<()> {
    History::default().project(tx)?;
    let origin = archive::Origin::new(snap);
    put(tx, META, "origin", &origin)?;
    put(tx, META, "inherited", &Vec::<(u64, Id)>::new())?;
    for doc in snap.docs.values() {
        put(
            tx,
            HEADS,
            doc.id.as_str(),
            &Head {
                doc: doc.clone(),
                versions: Versions::baseline(doc)?,
                seq: 0,
            },
        )?;
    }
    tx.open_table(LOG)?;
    tx.open_table(HEADS)?;
    put(
        tx,
        META,
        TAIL,
        &Tail {
            seq: 0,
            hash: digest(&encode(&origin)?),
        },
    )
}

pub(super) fn append(
    db: &Database,
    tx: &redb::WriteTransaction,
    q: &Request,
    r: &mut Receipt,
) -> Result<()> {
    let id = q.doc.id;
    let prefix = q.prefix.as_ref().context("缺少结构前缀")?;
    let old = get::<Head>(tx, HEADS, id.as_str())?;
    // Even IDs allocated then deleted before a save must not alias an event.
    let issued = db.begin_read()?;
    let owners = issued.open_table(IDS)?;
    let blocks = issued.open_table(BLOCKS)?;
    for key in &q.issued {
        if owners.get(key.as_str())?.is_some() && blocks.get(key.as_str())?.is_none() {
            let h = History::replay(&issued, None)?;
            ensure!(
                q.issued
                    .iter()
                    .all(|id| !h.access.decisions.contains_key(id)
                        && !h.access.cross.contains_key(id)),
                "决定身份冲突"
            );
            break;
        }
    }
    ensure!(
        old.as_ref().map(|v| v.doc.revision) == q.base,
        "版本头不一致"
    );
    // Ordinary typing cannot change completion. Replay the guarded states only
    // when a checkbox is introduced, removed or changed (including paste/undo).
    let tasks = |doc: &Document| {
        doc.blocks
            .iter()
            .filter_map(|b| match b.content.kind {
                libraline_core::Kind::Task { done } => Some((b.id, done)),
                _ => None,
            })
            .collect::<Map<_, _>>()
    };
    if old.as_ref().is_some_and(|h| tasks(&h.doc) != tasks(&q.doc)) {
        ensure!(
            History::replay(&db.begin_read()?, None)?
                .access
                .body_allowed(&q.doc),
            "协作任务请通过确认完成或重开"
        );
    }
    let current = old
        .as_ref()
        .map(|v| v.versions.clone())
        .unwrap_or_else(|| Versions::empty(id));
    let versions = current.next(old.as_ref().map(|h| &h.doc), &q.doc, prefix)?;
    let prior = get::<Tail>(tx, META, TAIL)?.context("缺少日志尾")?;
    let seq = prior.seq.checked_add(1).context("事务序号溢出")?;
    r.tx_seq = Some(seq);
    let entry = Entry {
        schema: get::<Meta>(tx, META, "workspace")?
            .context("缺少工作区")?
            .schema,
        seq,
        previous: prior.hash,
        millis: std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)?
            .as_millis()
            .try_into()?,
        actor: "local-owner".into(),
        action: None,
        basis: vec![],
        save: Some(BodySave {
            receipt: r.clone(),
            doc: q.doc.clone(),
            issued: q.issued.clone(),
            images: q.images.keys().cloned().collect(),
            prefix: prefix.clone(),
        }),
    };
    write_entry(tx, &entry)?;
    // Workspaces without live cross-document edges keep the typing fast path.
    if get::<bool>(tx, META, "tracking_cross")? == Some(true) {
        let mut h = History::replay(&issued, None)?;
        let ready = h.check_index(&issued, r.identity.generation).is_ok();
        h.versions.insert(id, versions);
        h.access.observe(&q.doc, &h.versions[&id]);
        h.access.close_revoked(id, &h.versions[&id]);
        h.access.close_changed_handoffs(id, &h.versions[&id]);
        h.snapshot.docs.insert(id, q.doc.clone());
        h.note_revisions.insert(id, seq);
        h.seq = seq;
        h.reconcile(r.identity.generation);
        h.persist_heads(tx)?;
        if ready {
            h.project(tx)?;
        }
        return Ok(());
    }
    recall::advance(tx, seq, &versions)?;
    put(
        tx,
        HEADS,
        id.as_str(),
        &Head {
            doc: q.doc.clone(),
            versions,
            seq,
        },
    )
}

fn write_entry(tx: &redb::WriteTransaction, entry: &Entry) -> Result<()> {
    let seq = entry.seq;
    let key = format!("{seq:020}");
    let data = encode(entry)?;
    ensure!(
        tx.open_table(LOG)?
            .insert(key.as_str(), data.as_slice())?
            .is_none(),
        "事务已存在"
    );
    put(
        tx,
        META,
        TAIL,
        &Tail {
            seq,
            hash: digest(&data),
        },
    )
}

fn fingerprint(identity: Identity, c: &Child) -> Result<String> {
    Ok(digest(&encode(&(
        identity,
        c.actor,
        c.grant,
        c.task,
        &c.submission,
    ))?))
}
fn created(event: &Event) -> Result<Option<Id>> {
    match event {
        Event::Decide(c) if c.previous.is_none() => Ok(Some(c.id)),
        Event::Cross(x) => Ok(Some(x.id)),
        Event::Share(s) => Ok(Some(s.id)),
        Event::Review(r) if r.action == Action::Accept => {
            Ok(Some(r.decision.context("缺少决定身份")?))
        }
        Event::Review(r) => Ok(r.reply),
        _ => Ok(None),
    }
}
fn author(event: &Event) -> String {
    if let Event::Submit(c) = event {
        c.actor.to_string()
    } else {
        "local-owner".into()
    }
}
pub(super) fn record(
    db: &Database,
    identity: Identity,
    doc: Id,
    mut event: Event,
    deadline: Option<Permit>,
    basis: Vec<evidence::Basis>,
    expected: Option<u64>,
) -> Result<u64> {
    let tx = db.begin_write()?;
    let m = get::<Meta>(&tx, META, "workspace")?.context("缺少工作区")?;
    ensure!(
        matches!(m.schema, 2..=4) && m.identity == identity,
        "世代错误"
    );
    let prior = get::<Tail>(&tx, META, TAIL)?.context("日志缺失")?;
    let snapshot = db.begin_read()?;
    let mut h = History::replay(&snapshot, None)?;
    if !basis.is_empty()
        && matches!(
            &event,
            Event::Share(_) | Event::Approve(_) | Event::Decide(_)
        )
    {
        ensure!(expected == Some(h.seq), "预览已过期，请重新核对");
    }
    if matches!(&event, Event::Share(_) | Event::Decide(_)) {
        ensure!(expected.is_none_or(|seq| seq == h.seq), "请求版本已过期");
    }
    if let Event::Evidence(edit) = &event {
        ensure!(
            m.schema == 4 && edit.generation == identity.generation && edit.anchor.document == doc,
            "证据世代不符"
        );
        if let Some(seq) = h.evidence.retry(edit)? {
            return Ok(seq);
        }
    }
    if let Event::EndCross(id) = &event {
        let (_, x) = h.access.cross.get(id).context("授权不存在")?;
        ensure!(x.source == doc && m.schema >= 3, "终止来源不符");
        if let Some(seq) = h.access.cross_ended.get(id) {
            return Ok(*seq);
        }
    }
    let ready = m.schema < 3 || h.check_index(&snapshot, identity.generation).is_ok();
    if let Event::Cross(x) = &event {
        ensure!(
            m.schema >= 3 && x.source == doc && x.generation == identity.generation,
            "授权世代不符"
        );
        if let Some((seq, old)) = h.access.cross.get(&x.id) {
            ensure!(old == x.as_ref(), "授权请求冲突");
            return Ok(*seq);
        }
        ensure!(ready, "INDEX_STALE");
        ensure!(deadline.as_ref().is_some_and(Permit::valid), "批准期限已过");
    }
    let guarded = h.cross_inputs(&event).next().is_some();
    if guarded {
        ensure!(ready, "INDEX_STALE");
        ensure!(deadline.as_ref().is_some_and(Permit::valid), "授权失效")
    }
    if let Event::Submit(c) = &mut event {
        let g = h
            .access
            .grants
            .get(&c.grant)
            .context("NOT_FOUND_OR_FORBIDDEN")?;
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)?
            .as_secs();
        ensure!(
            deadline.as_ref().is_some_and(Permit::valid)
                && now >= c.at
                && now >= g.issued
                && now < g.expires
                && g.write
                && !h.access.ended.contains(&g.id)
                && g.document == doc
                && g.actor == c.actor
                && g.generation == identity.generation
                && c.submission.valid_namespace(g.id),
            "NOT_FOUND_OR_FORBIDDEN"
        );
        c.at = now;
        c.hash = fingerprint(identity, c)?;
        if let Some(id) =
            h.access
                .operations
                .get(&(identity.generation, c.actor, c.submission.op().to_owned()))
        {
            ensure!(h.access.children[id].hash == c.hash, "OP_ID_CONFLICT");
            return Ok(h.seq);
        }
        c.submission.validate(g).map_err(anyhow::Error::msg)?;
        if let Submission::Propose(p) = &c.submission
            && p.evidence_handle.is_some()
        {
            ensure!(
                h.pins
                    .get(&g.id)
                    .is_some_and(|(_, _, b)| b.iter().any(evidence::Basis::has_sources)),
                "NOT_FOUND_OR_FORBIDDEN"
            );
        }
        c.stale_at_commit = g.stale(&h.versions[&doc]);
        ensure!(
            !c.stale_at_commit || matches!(c.submission, Submission::Propose(_)),
            "STALE_DEPENDENCY"
        );
        put(&tx, IDS, c.id.as_str(), &doc)?;
    }
    if let Some(id) = created(&event)? {
        put(&tx, IDS, id.as_str(), &doc)?;
    }
    // Submissions inherit the grant. The peer must never trigger external reads.
    let basis = if let Event::Submit(c) = &event {
        h.pins
            .get(&c.grant)
            .map(|(_, _, b)| b.clone())
            .unwrap_or_default()
    } else {
        basis
    };
    ensure!(basis == h.required(doc, &event)?, "证据已变化或未核验");
    if !basis.is_empty() {
        ensure!(deadline.as_ref().is_some_and(Permit::valid), "核验已过期");
    }
    h.action(identity, doc, event.clone(), false, m.schema)?;
    if matches!(&event,Event::Transition(t) if matches!(t.change,Change::Complete|Change::Reopen)) {
        write_doc(&tx, &h.snapshot.docs[&doc])?;
    }
    if ready {
        h.project(&tx)?;
    }
    h.persist_heads(&tx)?;
    let entry = Entry {
        schema: m.schema,
        seq: h.seq,
        previous: prior.hash,
        millis: std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)?
            .as_millis()
            .try_into()?,
        actor: author(&event),
        save: None,
        action: Some((identity, doc, event)),
        basis,
    };
    if let Some((_, _, e)) = &entry.action {
        ensure!(
            h.cross_inputs(e)
                .all(|x| (x.issued..x.expires).contains(&(entry.millis / 1000))),
            "授权过期"
        );
    }
    write_entry(&tx, &entry)?;
    if !entry.basis.is_empty()
        || guarded
        || matches!(
            entry.action,
            Some((_, _, Event::Approve(_) | Event::Evidence(_)))
        ) && deadline.is_some()
    {
        ensure!(deadline.as_ref().is_some_and(Permit::valid), "授权失效")
    }
    if let Some((_, _, Event::Cross(x))) = &entry.action {
        ensure!(
            deadline.as_ref().is_some_and(Permit::valid)
                && (x.issued..x.expires).contains(&(entry.millis / 1000)),
            "批准期限已过"
        );
    }
    if let Some((_, _, Event::Submit(c))) = &entry.action {
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)?
            .as_secs();
        ensure!(
            deadline.as_ref().is_some_and(Permit::valid)
                && now >= c.at
                && now < h.access.grants[&c.grant].expires,
            "NOT_FOUND_OR_FORBIDDEN"
        );
    }
    #[cfg(test)]
    if matches!(entry.action, Some((_, _, Event::Evidence(_))))
        && std::env::var("LL36_STOP").as_deref() == Ok("pre")
    {
        std::process::exit(41);
    }
    tx.commit()?;
    #[cfg(test)]
    if matches!(entry.action, Some((_, _, Event::Evidence(_))))
        && std::env::var("LL36_STOP").as_deref() == Ok("post")
    {
        std::process::exit(42);
    }
    Ok(h.seq)
}

impl History {
    fn cross_inputs<'a>(&'a self, e: &'a Event) -> impl Iterator<Item = &'a Cross> {
        let g = match e {
            Event::Approve(g) => Some(g),
            Event::Submit(c) => self.access.grants.get(&c.grant),
            Event::Review(r)
                if matches!(
                    r.action,
                    Action::Accept | Action::Replace | Action::Reply | Action::Changes
                ) =>
            {
                self.access
                    .children
                    .get(&r.proposal)
                    .and_then(|c| self.access.grants.get(&c.grant))
            }
            _ => None,
        };
        g.into_iter()
            .flat_map(|g| g.clips.iter())
            .filter_map(|c| self.access.cross.get(&c.block).map(|(_, x)| x))
    }
    fn persist_heads(&self, tx: &redb::WriteTransaction) -> Result<()> {
        put(
            tx,
            META,
            "tracking_cross",
            &((!self.pins.is_empty()
                && get::<Meta>(tx, META, "workspace")?.is_some_and(|m| m.schema == 4))
                || self.access.cross.len() != self.access.cross_ended.len()),
        )?;
        for (&id, &seq) in &self.note_revisions {
            if seq == self.seq {
                put(
                    tx,
                    HEADS,
                    id.as_str(),
                    &Head {
                        doc: self.snapshot.docs[&id].clone(),
                        versions: self.versions[&id].clone(),
                        seq,
                    },
                )?;
            }
        }
        Ok(())
    }
    fn end_cross(&mut self, id: Id) {
        let (_, x) = &self.access.cross[&id];
        let (source, target) = (x.source, x.target);
        self.access.cross_ended.insert(id, self.seq);
        let v = self.versions.get_mut(&target).unwrap();
        v.record_revision(id, 2);
        self.access.close_revoked(target, v);
        self.access.close_changed_handoffs(target, v);
        self.note_revisions.insert(source, self.seq);
        self.note_revisions.insert(target, self.seq);
    }
    fn reconcile(&mut self, generation: Id) {
        self.update_excerpts();
        self.expire_pins();
        let invalid = self
            .access
            .cross
            .keys()
            .copied()
            .filter(|id| {
                !self.access.cross_ended.contains_key(id)
                    && self.cross_current(*id, generation).is_none()
            })
            .collect::<Vec<_>>();
        for id in invalid {
            self.end_cross(id)
        }
    }
    pub fn cross_current(&self, id: Id, generation: Id) -> Option<&Cross> {
        let (_, x) = self.access.cross.get(&id)?;
        let target = self.versions.get(&x.target)?;
        (!self.access.cross_ended.contains_key(&id)
            && target.block(id) == Some(1)
            && x.matches(
                &self.access,
                generation,
                self.versions.get(&x.source)?,
                self.snapshot.docs.get(&x.target)?,
                target,
            ))
        .then_some(x)
    }

    pub fn can_cross(&self, x: &Cross, generation: Id) -> bool {
        let (Some(from), Some(to), Some(d)) = (
            self.versions.get(&x.source),
            self.versions.get(&x.target),
            self.snapshot.docs.get(&x.target),
        ) else {
            return false;
        };
        if !x.valid_text_and_term()
            || self.access.cross.contains_key(&x.id)
            || !x.matches(&self.access, generation, from, d, to)
            || self.note_revisions.get(&x.source) != Some(&x.source_seq)
            || self.note_revisions.get(&x.target) != Some(&x.target_seq)
        {
            return false;
        }
        let prior = self.access.cross.values().map(|(_, old)| old).find(|old| {
            old.decision == x.decision
                && old.task == x.task
                && self.cross_current(old.id, generation).is_some()
        });
        prior.map(|p| p.id) == x.previous && prior.is_none_or(|p| p.summary != x.summary)
    }
    fn action(
        &mut self,
        identity: Identity,
        doc: Id,
        event: Event,
        replay: bool,
        schema: u32,
    ) -> Result<()> {
        let seq = self.seq.checked_add(1).context("事务溢出")?;
        ensure!(
            self.cross_inputs(&event)
                .all(|x| self.cross_current(x.id, identity.generation).is_some()),
            "授权失效"
        );
        if let Event::Evidence(edit) = event {
            ensure!(
                schema == 4
                    && edit.anchor.document == doc
                    && edit.generation == identity.generation,
                "非法证据事件"
            );
            self.versions.get(&doc).context("缺少文档")?.check_anchor(
                self.snapshot.docs.get(&doc).context("文档不存在")?,
                edit.anchor,
            )?;
            self.evidence.apply(seq, *edit)?;
            self.seq = seq;
            self.note_revisions.insert(doc, seq);
            self.reconcile(identity.generation);
            return Ok(());
        }
        // Include pre-upgrade grants when replaying a v4 workspace.
        self.track(doc, &event)?;
        if schema >= 3 {
            let check = |id| {
                self.versions
                    .get(&doc)
                    .and_then(|v| self.access.current_decision(id, identity.generation, v))
                    .is_some()
            };
            match &event {
                Event::Approve(g)
                    if g.clips
                        .iter()
                        .any(|c| self.access.cross.contains_key(&c.block)) =>
                {
                    ensure!(
                        g.clips
                            .iter()
                            .all(|c| (!self.access.cross.contains_key(&c.block)
                                || self.cross_current(c.block, identity.generation).is_some())
                                && (!self.access.decisions.contains_key(&c.block)
                                    || check(c.block))),
                        "跨文档交付失效"
                    );
                }
                Event::Share(s) => ensure!(check(s.decision), "请重新确认来源决定"),
                Event::Approve(g) => ensure!(
                    g.clips
                        .iter()
                        .all(|c| !self.access.decisions.contains_key(&c.block) || check(c.block)),
                    "请重新确认交接决定"
                ),
                _ => {}
            }
        }
        let review = if let Event::Review(r) = &event {
            Some(r.clone())
        } else {
            None
        };
        let d = self.snapshot.docs.get(&doc).context("文档不存在")?;
        if let Some(id) = created(&event)? {
            ensure!(
                self.snapshot.owners.insert(id, doc).is_none(),
                "记录身份冲突"
            );
        }
        if let Event::EndCross(id) = event {
            ensure!(
                schema >= 3
                    && self
                        .access
                        .cross
                        .get(&id)
                        .is_some_and(|(_, x)| x.source == doc)
                    && !self.access.cross_ended.contains_key(&id),
                "终止事件无效"
            );
            self.seq = seq;
            self.end_cross(id);
            return Ok(());
        }
        if let Event::Cross(x) = event {
            ensure!(
                schema >= 3 && doc == x.source && self.can_cross(&x, identity.generation),
                "预览已过期，请重新核对两端"
            );
            self.seq = seq;
            if let Some(old) = x.previous {
                self.end_cross(old);
            }
            self.versions
                .get_mut(&x.target)
                .context("目标不存在")?
                .register_cross(&x);
            self.note_revisions.insert(x.source, seq);
            self.note_revisions.insert(x.target, seq);
            self.access.cross.insert(x.id, (seq, *x));
            self.seq = seq;
            return Ok(());
        }
        let mut toggle = None;
        if let Event::Transition(t) = &event {
            ensure!(
                self.note_revisions.get(&doc).copied().unwrap_or_default() == t.expected,
                "任务已变更，请重新确认"
            );
            if matches!(t.change, Change::Complete | Change::Reopen) {
                toggle = Some((t.task, t.change == Change::Complete))
            }
        }
        let context = match &event {
            Event::Submit(c) => Some((c.id, 1, c.grant)),
            Event::Review(r) if r.action == Action::Accept => Some((
                r.decision.context("缺失决定身份")?,
                r.expected + 1,
                self.access
                    .children
                    .get(&r.proposal)
                    .context("缺失提案")?
                    .grant,
            )),
            _ => None,
        };
        let changed = match &event {
            Event::Review(r) => r.decision.map(|id| (id, r.expected + 1)),
            Event::Unshare(id) => Some((*id, 2)),
            _ => None,
        };
        let share = if let Event::Share(s) = &event {
            Some(s.id)
        } else {
            None
        };
        let reply = if let Event::Review(r) = &event {
            r.reply
        } else {
            None
        };
        if let Event::Submit(c) = &event {
            ensure!(
                fingerprint(identity, c)? == c.hash
                    && self.snapshot.owners.insert(c.id, doc).is_none(),
                "协作身份或摘要冲突"
            );
        }
        ensure!(
            match event {
                Event::Decide(c) =>
                    schema >= 3
                        && self
                            .access
                            .decide(*c, d, &self.versions[&doc], identity.generation, seq),
                Event::Transition(t) if replay && schema == 2 =>
                    self.access.replay_transition(t, d, &self.versions[&doc]),
                event => self
                    .access
                    .apply(event, d, &self.versions[&doc], identity.generation),
            },
            "权限事件与当前版本冲突"
        );
        if let Some(r) = review {
            self.access.index_review(&r, doc, identity.generation, seq);
        }
        let versions = self.versions.get_mut(&doc).context("缺少版本")?;
        if let Some((id, rev, grant)) = context {
            let basis = &self.access.grants[&grant];
            if self.access.children.contains_key(&id) {
                let pins = self.access.restrictions(versions, &basis.clips);
                versions.register_context(id, rev, pins);
            } else {
                // An accepted decision is current guidance, not an old draft.
                versions.register_reply(id, basis);
            }
        }
        if let Some((id, version)) = changed {
            versions.record_revision(id, version)
        }
        if let Some(id) = share {
            let s = &self.access.shares[&id];
            versions.register_share(
                s,
                &self.access.grants[&self.access.children[&s.proposal].grant],
            );
        }
        if let Some(id) = reply {
            let source = self.access.replies[&id].proposal;
            versions.register_reply(
                id,
                &self.access.grants[&self.access.children[&source].grant],
            );
        }
        if let Some((task, done)) = toggle {
            let next = versions.checkbox(d, task, done)?;
            self.access.observe(&next, versions);
            self.snapshot.docs.insert(doc, next);
        }
        self.access.close_revoked(doc, versions);
        self.access.close_changed_handoffs(doc, versions);
        self.seq = self.seq.checked_add(1).context("事务溢出")?;
        self.note_revisions.insert(doc, self.seq);
        self.reconcile(identity.generation);
        Ok(())
    }

    fn apply(&mut self, info: BodySave, identity: Identity, tx: &ReadTransaction) -> Result<()> {
        let BodySave {
            receipt,
            doc,
            issued,
            images,
            prefix,
        } = info;
        let id = doc.id;
        let seq = self.seq.checked_add(1).context("序号溢出")?;
        ensure!(
            receipt.identity == identity
                && receipt.tx_seq == Some(seq)
                && receipt.doc == id
                && receipt.revision == doc.revision,
            "回执与日志不一致"
        );
        let old = self.snapshot.docs.get(&id);
        let versions = self
            .versions
            .entry(id)
            .or_insert_with(|| Versions::empty(id));
        *versions = versions.next(old, &doc, &prefix)?;
        validate_body(&doc)?;
        ensure!(self.access.body_allowed(&doc), "协作任务勾选与历史不符");
        ensure!(
            issued
                .iter()
                .all(|id| !self.access.children.contains_key(id)
                    && !self.access.replies.contains_key(id)
                    && !self.access.shares.contains_key(id)
                    && !self.access.decisions.contains_key(id)
                    && !self.access.cross.contains_key(id)
                    && !self
                        .access
                        .reviews
                        .values()
                        .any(|items| items.iter().any(|r| r.decision == Some(*id)))),
            "协作身份冲突"
        );
        ensure!(
            !doc.title.trim().is_empty()
                && self
                    .snapshot
                    .docs
                    .values()
                    .all(|v| v.id == id || v.title.trim() != doc.title.trim()),
            "标题冲突"
        );
        ensure!(
            !issued.contains(&id) && doc.blocks.iter().all(|b| issued.contains(&b.id)),
            "块归属无效"
        );
        for key in issued.iter().copied().chain([id]) {
            if let Some(owner) = self.snapshot.owners.insert(key, id) {
                ensure!(owner == id, "ID 归属冲突");
            }
        }
        for (_, target, block) in edges(&doc) {
            ensure!(
                (target == id || self.snapshot.docs.contains_key(&target))
                    && block.is_none_or(
                        |b| b != target && self.snapshot.owners.get(&b) == Some(&target)
                    ),
                "历史引用缺少目标或墓碑"
            );
        }
        let mut q = Request {
            identity,
            base: old.map(|v| v.revision),
            doc: doc.clone(),
            id: receipt.id,
            issued,
            prefix: Some(prefix),
            lineage: None,
            images: Map::new(),
        };
        for key in images {
            let bytes = tx
                .open_table(IMAGES)?
                .get(key.as_str())?
                .context("历史图片缺失")?
                .value()
                .to_vec();
            ensure!(
                digest(&bytes) == key && assets(&doc).any(|a| a == &key),
                "历史图片摘要错误"
            );
            self.snapshot
                .images
                .entry(key.clone())
                .or_insert_with(|| bytes.clone());
            q.images.insert(key, bytes);
        }
        ensure!(
            assets(&doc).all(|key| self.snapshot.images.contains_key(key)),
            "图片晚于正文"
        );
        ensure!(digest(&encode(&q)?) == receipt.hash, "保存内容与回执不一致");
        ensure!(
            self.receipts.insert(receipt.id, receipt).is_none(),
            "重复保存回执"
        );
        self.access.observe(&doc, versions);
        self.access.close_revoked(id, versions);
        self.access.close_changed_handoffs(id, versions);
        self.snapshot.docs.insert(id, doc);
        self.note_revisions.insert(id, seq);
        self.seq = seq;
        self.reconcile(identity.generation);
        Ok(())
    }

    fn replay(tx: &ReadTransaction, at: Option<u64>) -> Result<Self> {
        let meta = tx.open_table(META)?;
        let m: Meta = decode(meta.get("workspace")?.context("缺元信息")?.value())?;
        ensure!(matches!(m.schema, 2..=4), "需要 v2 至 v4");
        let tail: Tail = decode(meta.get(TAIL)?.context("缺日志尾")?.value())?;
        let limit = at.unwrap_or(tail.seq);
        ensure!(limit <= tail.seq, "尚无此事务");
        let origin = meta.get("origin")?.context("缺基线")?;
        let mut hash = digest(origin.value());
        let mut state = decode::<archive::Origin>(origin.value())?.load(tx)?;
        for d in state.snapshot.docs.values() {
            state.access.observe(d, &state.versions[&d.id]);
        }
        // Nonempty baselines come from legacy snapshot imports, never
        // from a new Note. Future extraction rules must also respect the cut.
        state
            .access
            .candidates
            .frozen
            .extend(state.snapshot.owners.keys());
        let inherited: Vec<(u64, Id)> = decode(meta.get("inherited")?.context("缺世代")?.value())?;
        let mut seen = Set::from([m.identity.generation]);
        let mut end = 0;
        for &(last, generation) in &inherited {
            ensure!(
                last > end && last <= tail.seq && seen.insert(generation),
                "世代顺序错误"
            );
            end = last;
        }
        let mut new_generation = true;
        let mut previous_schema = 2;
        let mut ranges = inherited.into_iter().peekable();
        let log = tx.open_table(LOG)?;
        ensure!(
            redb::ReadableTableMetadata::len(&log)? == tail.seq,
            "日志长度不符"
        );
        for seq in 1..=limit {
            let bytes = log
                .get(format!("{seq:020}").as_str())?
                .context("日志中断")?;
            let entry: Entry = decode(bytes.value())?;
            ensure!(
                (previous_schema..=m.schema).contains(&entry.schema)
                    && (entry.schema == m.schema || ranges.peek().is_some())
                    && entry.seq == seq
                    && entry.previous == hash
                    && entry.actor
                        == entry
                            .action
                            .as_ref()
                            .map(|(_, _, event)| author(event))
                            .unwrap_or_else(|| "local-owner".into()),
                "日志顺序不符"
            );
            if entry.schema != previous_schema && seq > 1 {
                ensure!(new_generation, "同一世代不可切换格式");
            }
            previous_schema = entry.schema;
            new_generation = false;
            hash = digest(bytes.value());
            let mut identity = m.identity;
            if let Some(&(_, generation)) = ranges.peek() {
                identity.generation = generation;
            }
            match (entry.save, entry.action) {
                (Some(save), None) => {
                    ensure!(
                        entry.schema == 4
                            || !save.doc.blocks.iter().any(|b| matches!(
                                b.content.kind,
                                libraline_core::Kind::ExcerptV1(_)
                            )),
                        "资料选段格式错误"
                    );
                    ensure!(entry.basis.is_empty(), "非法来源");
                    state.apply(save, identity, tx)?
                }
                (None, Some((binding, doc, event))) if binding == identity => {
                    if let Event::Cross(x) = &event {
                        ensure!(
                            (x.issued..x.expires).contains(&(entry.millis / 1000)),
                            "批准期限错误"
                        );
                    }
                    ensure!(
                        state
                            .cross_inputs(&event)
                            .all(|x| (x.issued..x.expires).contains(&(entry.millis / 1000))),
                        "授权时间不符"
                    );
                    ensure!(
                        entry.basis == state.required(doc, &event)?,
                        "审核记录不一致"
                    );
                    state.action(identity, doc, event, true, entry.schema)?
                }
                _ => bail!("事务类型或世代无效"),
            }
            if ranges.next_if(|(last, _)| *last == seq).is_some() {
                new_generation = true;
                // Restoration preserves history, never an active delegation.
                state
                    .access
                    .ended
                    .extend(state.access.grants.keys().copied());
                state.access.candidates.freeze();
                state
                    .access
                    .candidates
                    .frozen
                    .extend(state.snapshot.owners.keys());
                state.receipts.clear();
            }
        }
        if limit == tail.seq {
            ensure!(hash == tail.hash, "日志尾不符");
            ensure!(
                redb::ReadableTableMetadata::len(&tx.open_table(IMAGES)?)?
                    == state.snapshot.images.len() as u64,
                "历史资源集合不一致"
            );
        }
        state.snapshot.hydrate()?;
        Ok(state)
    }
}

pub(super) fn rebuild(db: &Database) -> Result<()> {
    let state = History::replay(&db.begin_read()?, None)?;
    let mut tx = db.begin_write()?;
    tx.set_durability(Durability::Immediate)?;
    for table in [DOCS, BLOCKS, CHILDREN, EDGES, IDS, HEADS, RECEIPTS] {
        tx.delete_table(table)?;
        tx.open_table(table)?;
    }
    state.project(&tx)?;
    put(
        &tx,
        META,
        "tracking_cross",
        &(!state.pins.is_empty() || state.access.cross.len() != state.access.cross_ended.len()),
    )?;
    for (id, owner) in &state.snapshot.owners {
        put(&tx, IDS, id.as_str(), owner)?;
    }
    for (id, doc) in state.snapshot.docs {
        write_doc(&tx, &doc)?;
        put(
            &tx,
            HEADS,
            id.as_str(),
            &Head {
                doc,
                versions: state.versions[&id].clone(),
                seq: state.note_revisions[&id],
            },
        )?;
    }
    for (id, r) in state.receipts {
        put(&tx, RECEIPTS, id.as_str(), &r)?;
    }
    tx.commit()?;
    Ok(())
}

impl Store {
    #[cfg(any(test, feature = "test-support"))]
    pub fn assert_direct_heads(&self, expected: &History) -> Result<()> {
        let tx = self.database()?.begin_read()?;
        let table = tx.open_table(HEADS)?;
        ensure!(
            redb::ReadableTableMetadata::len(&table)? == expected.note_revisions.len() as u64,
            "头数量不符"
        );
        for (id, seq) in &expected.note_revisions {
            let direct: Head = decode(table.get(id.as_str())?.context("缺失版本头")?.value())?;
            ensure!(
                direct.seq == *seq
                    && direct.versions == expected.versions[id]
                    && direct.doc == expected.snapshot.docs[id],
                "直接读取版本头不符"
            );
        }
        Ok(())
    }
    pub fn committed_sequence(&self) -> Result<u64> {
        let tx = self.database()?.begin_read()?;
        Ok(decode::<Tail>(
            tx.open_table(META)?
                .get(TAIL)?
                .context("缺少日志尾")?
                .value(),
        )?
        .seq)
    }
    /// Owner-only. A single redb read transaction pins history and blobs.
    pub fn history(&self, seq: Option<u64>) -> Result<History> {
        let tx = self.database()?.begin_read()?;
        let mut h = History::replay(&tx, seq)?;
        if seq.is_none() {
            if h.access.cross.is_empty() {
                h.load_projection(&tx)
            } else {
                h.cross_ready = h.check_index(&tx, self.identity().generation).is_ok();
            }
        } else {
            // Preserve old source records but apply current withdrawals in
            // the same read transaction, even when inspecting an earlier Note.
            h.access
                .candidates
                .overlay(&History::replay(&tx, None)?.access.candidates);
            h.access.candidates.freeze();
        }
        Ok(h)
    }
}

#[cfg(test)]
mod tests;

#[test]
fn decision_id_cannot_be_issued_as_a_deleted_block() -> Result<()> {
    use libraline_core::{
        Content, Edit, Kind, Workspace,
        memory::{DecisionChange, OwnerDecision},
    };
    let dir = tempfile::tempdir()?;
    let store = Store::create_v3(dir.path())?;
    let mut w = Workspace::default();
    let doc = w.create("记录")?;
    let view = w.open(doc)?;
    w.edit(
        view,
        0,
        vec![Edit::Insert(
            Default::default(),
            Content {
                kind: Kind::Decision,
                ..Content::from("正文")
            },
        )],
    )?;
    let source = w.session(view)?.doc().blocks[0].id;
    store
        .submit(Request::from_session(store.identity(), w.session(view)?)?)?
        .recv_blocking()??;
    w.acknowledge(doc, None, 1)?;
    let id = fresh()?;
    store.record(
        doc,
        Event::Decide(Box::new(OwnerDecision {
            id,
            previous: None,
            generation: store.identity().generation,
            change: DecisionChange::Confirm {
                source,
                revision: 1,
                dependencies: Map::new(),
                summary: "摘要".into(),
                scope: "全部".into(),
            },
        })),
    )?;
    w.edit(view, 1, vec![Edit::Rename("新记录".into())])?;
    let mut q = Request::from_session(store.identity(), w.session(view)?)?;
    q.issued.insert(id);
    assert!(store.submit(q)?.recv_blocking()?.is_err());
    assert_eq!(store.history(None)?.seq, 2);
    Ok(())
}
