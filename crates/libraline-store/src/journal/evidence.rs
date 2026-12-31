//! Replayed from the same journal as document edits. No machine paths,
//! read permits or provider output are needed for historical reconstruction.
use super::*;
use libraline_core::{
    access::{EvidenceChange, EvidenceEdit},
    evidence::{Binding, EvidenceRef},
};

#[derive(Default)]
pub struct Ledger {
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
    // Fail closed while evidence-aware authorization is not connected.
    pub(super) fn guard(&self, event: &Event) -> Result<()> {
        ensure!(
            self.references.is_empty()
                || matches!(
                    event,
                    Event::End(_)
                        | Event::EndCross(_)
                        | Event::Unshare(_)
                        | Event::Schedule(_)
                        | Event::Suppress(_)
                ),
            "证据工作区暂不能交付"
        );
        Ok(())
    }
}
