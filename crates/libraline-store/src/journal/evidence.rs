//! Replayed from the same journal as document edits. No machine paths,
//! read permits or provider output are needed for historical reconstruction.
use super::*;
use libraline_core::{
    access::{EvidenceChange, EvidenceEdit},
    evidence::{Binding, EvidenceRef},
};

#[derive(Default)]
pub struct Ledger {
    excerpts: Map<(Id, Id), Map<Id, u64>>,
    excerpt_versions: Map<(Id, Id), u64>,
    versions: Map<(Id, Id), u64>,
    requests: Map<Id, (u64, EvidenceEdit)>,
    bindings: Map<Id, (Id, Binding)>,
    unbound: Set<Id>,
    references: Map<Id, (Id, EvidenceRef)>,
    retired: Set<Id>,
}

impl Ledger {
    pub fn has_history(&self) -> bool {
        !self.references.is_empty()
    }

    pub fn binding(&self, id: Id) -> Option<&(Id, Binding)> {
        self.bindings
            .get(&id)
            .filter(|_| !self.unbound.contains(&id))
    }

    pub fn version(&self, doc: Id, block: Id) -> u64 {
        self.versions
            .get(&(doc, block))
            .copied()
            .unwrap_or_default()
    }
    pub fn active(&self, doc: Id, block: Id) -> impl Iterator<Item = &(Id, EvidenceRef)> {
        self.references.values().filter(move |(_, r)| {
            r.anchor().document == doc
                && r.anchor().block == block
                && !self.retired.contains(&r.id())
        })
    }
    pub(super) fn retry(&self, edit: &EvidenceEdit) -> Result<Option<u64>> {
        if let Some((seq, prior)) = self.requests.get(&edit.request) {
            ensure!(edit == prior, "证据请求号冲突");
            return Ok(Some(*seq));
        }
        Ok(None)
    }
    pub(super) fn apply(&mut self, seq: u64, edit: EvidenceEdit) -> Result<()> {
        let key = (edit.anchor.document, edit.anchor.block);
        ensure!(
            self.retry(&edit)?.is_none() && edit.expected == self.version(key.0, key.1),
            "证据集合已变化"
        );
        match &edit.change {
            EvidenceChange::Attach { project, reference } => {
                ensure!(
                    edit.anchor == reference.anchor()
                        && !self.references.contains_key(&reference.id()),
                    "证据标识或修订冲突"
                );
                reference.validate()?;
                if let Some(binding) = reference.binding() {
                    ensure!(
                        !self.unbound.contains(&binding.id)
                            && self
                                .bindings
                                .entry(binding.id)
                                .or_insert_with(|| (*project, binding.clone()))
                                == &(*project, binding.clone()),
                        "绑定冲突，请重新关联"
                    );
                }
                self.references
                    .insert(reference.id(), (*project, *reference.clone()));
            }
            EvidenceChange::Detach(id) => {
                ensure!(
                    self.active(key.0, key.1).any(|(_, r)| r.id() == *id),
                    "引用不存在"
                );
                self.retired.insert(*id);
                if let Some(b) = self.references[id].1.binding()
                    && !self
                        .references
                        .values()
                        .any(|(_, r)| !self.retired.contains(&r.id()) && r.binding() == Some(b))
                {
                    self.unbound.insert(b.id);
                }
            }
        }
        self.versions
            .insert(key, edit.expected.checked_add(1).context("证据版本溢出")?);
        self.requests.insert(edit.request, (seq, edit));
        Ok(())
    }
}
// A journal-local dependency vector. Never serialized through the peer API.
// An excerpt belongs to its nearest task, so editing a sibling is unrelated.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Basis {
    pub document: Id,
    pub task: Id,
    pub revision: u64,
    pub version: u64,
    pub refs: Vec<Id>,
    pub excerpts: Map<Id, u64>,
    pub excerpt_version: u64,
}
impl History {
    // Retain the last revision even for an empty set. An insert followed by
    // undo cannot turn a previous request into an ordinary, unpinned one.
    pub(super) fn update_excerpts(&mut self) {
        use libraline_core::Kind;
        let mut next = Map::<(Id, Id), Map<Id, u64>>::new();
        for (&doc, d) in &self.snapshot.docs {
            let mut stack = vec![];
            for row in &d.blocks {
                stack.truncate(row.depth);
                stack.push((row.id, matches!(row.content.kind, Kind::Task { .. })));
                if matches!(row.content.kind, Kind::ExcerptV1(_)) {
                    let rev = self.versions[&doc].block(row.id).unwrap_or_default();
                    for &(id, boundary) in stack.iter().rev() {
                        next.entry((doc, id)).or_default().insert(row.id, rev);
                        if boundary {
                            break;
                        }
                    }
                }
            }
        }
        let e = &mut self.evidence;
        for &key in e.excerpts.keys().chain(next.keys()) {
            if e.excerpts.get(&key) != next.get(&key) {
                e.excerpt_versions.insert(key, self.seq);
            }
        }
        e.excerpts = next;
    }
    pub fn basis(&self, document: Id, task: Id) -> Result<Option<Basis>> {
        let v = self.versions.get(&document).context("版本缺失")?;
        let version = self.evidence.version(document, task);
        let excerpt_version = self
            .evidence
            .excerpt_versions
            .get(&(document, task))
            .copied()
            .unwrap_or_default();
        if version == 0 && excerpt_version == 0 {
            return Ok(None);
        }
        let excerpts = self
            .evidence
            .excerpts
            .get(&(document, task))
            .cloned()
            .unwrap_or_default();
        let refs = self
            .evidence
            .active(document, task)
            .map(|(_, r)| r.id())
            .collect();
        Ok(Some(Basis {
            document,
            task,
            revision: v.block(task).context("任务缺失")?,
            version,
            refs,
            excerpts,
            excerpt_version,
        }))
    }
    pub fn required(&self, doc: Id, event: &Event) -> Result<Vec<Basis>> {
        use libraline_core::memory::DecisionChange;
        if !self.evidence.has_history() && self.evidence.excerpt_versions.is_empty() {
            return Ok(vec![]);
        }
        let mut keys = Set::new();
        let mut decisions = Vec::new();
        match event {
            Event::Approve(g) => {
                keys.insert((doc, g.task));
                for c in &g.clips {
                    keys.insert((doc, c.block));
                    if let Some((_, x)) = self.access.cross.get(&c.block) {
                        decisions.push(x.decision)
                    }
                    if let Some(s) = self.access.shares.get(&c.block) {
                        decisions.push(s.decision)
                    }
                    if self.access.decisions.contains_key(&c.block) {
                        decisions.push(c.block)
                    }
                }
            }
            Event::Submit(c) => {
                let grant = self.access.grants.get(&c.grant).context("委派失效")?;
                return self.required(doc, &Event::Approve(grant.clone()));
            }
            Event::Transition(t) => {
                keys.insert((doc, t.task));
            }
            Event::Review(r)
                if matches!(
                    r.action,
                    Action::Accept | Action::Replace | Action::Reply | Action::Changes
                ) =>
            {
                keys.insert((doc, r.task));
                let child = self
                    .access
                    .children
                    .get(&r.proposal)
                    .context("提案不存在")?;
                let grant = self.access.grants.get(&child.grant).context("委派失效")?;
                return self.required(doc, &Event::Approve(grant.clone()));
            }
            Event::Decide(cmd) => match &cmd.change {
                DecisionChange::Confirm {
                    source,
                    dependencies,
                    ..
                } => {
                    keys.insert((doc, *source));
                    keys.extend(dependencies.keys().map(|id| (doc, *id)));
                }
                DecisionChange::Reaffirm => decisions.push(cmd.id),
                DecisionChange::Withdraw => {}
            },
            Event::Cross(x) => {
                decisions.push(x.decision);
                keys.insert((x.target, x.task));
            }
            Event::Share(s) => {
                decisions.push(s.decision);
                keys.insert((doc, s.target));
            }
            _ => {}
        }
        for id in decisions {
            let d = self
                .access
                .decisions
                .get(&id)
                .and_then(|v| v.last())
                .context("决定不存在")?;
            keys.insert((d.document, id));
            keys.insert((d.document, d.source));
            keys.extend(d.dependencies.keys().map(|k| (d.document, *k)));
        }
        // Follow immutable collaboration links transitively. A shared summary or
        // owner reply may depend on an earlier grant in another task.
        let mut pending = keys.iter().copied().collect::<Vec<_>>();
        while let Some((doc, id)) = pending.pop() {
            let mut extend = |d: Id, k: Id| {
                if keys.insert((d, k)) {
                    pending.push((d, k));
                }
            };
            if let Some((_, x)) = self.access.cross.get(&id) {
                extend(x.source, x.decision);
                extend(x.target, x.task);
            }
            if let Some(s) = self.access.shares.get(&id) {
                extend(s.document, s.decision);
                extend(s.document, s.target);
                extend(s.document, s.proposal);
            }
            if let Some(d) = self.access.decisions.get(&id).and_then(|v| v.last()) {
                extend(d.document, d.source);
                for k in d.dependencies.keys() {
                    extend(d.document, *k);
                }
                if let Some(p) = d.proposal {
                    extend(d.document, p);
                }
            }
            if let Some(r) = self.access.replies.get(&id) {
                extend(doc, r.proposal);
            }
            if let Some(c) = self.access.children.get(&id) {
                let g = self.access.grants.get(&c.grant).context("缺少授权")?;
                extend(g.document, g.task);
                for clip in &g.clips {
                    extend(g.document, clip.block);
                }
            }
        }
        let mut result = vec![];
        for (document, task) in keys {
            if let Some(b) = self.basis(document, task)? {
                result.push(b)
            }
        }
        Ok(result)
    }
}

impl History {
    pub(super) fn track(&mut self, doc: Id, event: &Event) -> Result<()> {
        let id = match event {
            Event::Approve(g) => g.id,
            Event::Decide(c) => {
                if matches!(c.change, libraline_core::memory::DecisionChange::Reaffirm) {
                    ensure!(
                        !self.access.stale_evidence.contains(&c.id),
                        "来源已变，请重新决定"
                    );
                }
                self.access.stale_evidence.remove(&c.id);
                c.id
            }
            Event::Share(s) => s.id,
            Event::Cross(x) => x.id,
            _ => return Ok(()),
        };
        self.pins
            .insert(id, (doc, event.clone(), self.required(doc, event)?));
        Ok(())
    }
    pub(super) fn expire_pins(&mut self) {
        let changed = self
            .pins
            .iter()
            .filter_map(|(id, (d, e, p))| {
                (self.required(*d, e).as_ref().ok() != Some(p)).then_some(*id)
            })
            .collect::<Vec<_>>();
        for id in changed {
            let Some((doc, event, _)) = self.pins.remove(&id) else {
                continue;
            };
            self.note_revisions.insert(doc, self.seq);
            self.access.stale_evidence.insert(id);
            match event {
                Event::Approve(_) => {
                    self.access.ended.insert(id);
                }
                Event::Share(_) => {
                    self.access.withdrawn.insert(id);
                    if let Some(v) = self.versions.get_mut(&doc) {
                        v.record_revision(id, 2);
                        self.access.close_revoked(doc, v);
                        self.access.close_changed_handoffs(doc, v);
                    }
                }
                Event::Cross(_) if !self.access.cross_ended.contains_key(&id) => self.end_cross(id),
                _ => {}
            }
        }
    }
}

impl History {
    /// Session-only overlay. Lost permissions cannot be reconstructed from a journal.
    pub fn freeze_sources(&mut self, available: impl Fn(Id) -> bool) {
        for (&id, (_, event, basis)) in &self.pins {
            if basis.iter().any(|b| {
                self.evidence
                    .active(b.document, b.task)
                    .any(|(_, r)| r.binding().is_none_or(|x| !available(x.id)))
            }) {
                self.access.stale_evidence.insert(id);
                self.access.frozen.insert(id);
                match event {
                    Event::Approve(_) => {
                        self.access.ended.insert(id);
                    }
                    Event::Share(_) => {
                        self.access.withdrawn.insert(id);
                    }
                    Event::Cross(_) => {
                        self.access.cross_ended.entry(id).or_insert(self.seq);
                    }
                    _ => {}
                }
            }
        }
    }
}

impl Basis {
    pub fn has_sources(&self) -> bool {
        !self.refs.is_empty() || !self.excerpts.is_empty()
    }
}
