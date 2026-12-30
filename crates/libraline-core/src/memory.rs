//! A release has its own ID. The recipient never needs a handle into the source.
use crate::{
    Document, Id, Kind,
    access::{Access, Clip, safe_text},
    revision::Versions,
};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Share {
    pub id: Id,
    pub document: Id,
    pub proposal: Id,
    pub decision: Id,
    pub version: u64,
    pub target: Id,
    pub target_rev: u64,
    pub summary: String,
    pub at: u64,
}
impl Share {
    pub fn clip(&self) -> Clip {
        Clip {
            block: self.id,
            revision: 1,
            task: false,
            text: self.summary.clone(),
        }
    }
}
impl Access {
    pub fn active_share(&self, id: Id, v: &Versions) -> Option<&Share> {
        self.shares
            .get(&id)
            .filter(|_| v.block(id) == Some(1) && !self.withdrawn.contains(&id))
    }
    pub(crate) fn publish(&mut self, s: Share, d: &Document, v: &Versions) -> bool {
        let Some(card) = self.card(s.proposal, v) else {
            return false;
        };
        if card.stale
            || self.grants[&card.child.grant].document != d.id
            || card.child.task == s.target
            || d.id != s.document
            || self.shares.contains_key(&s.id)
            || !d
                .block(s.target)
                .is_ok_and(|b| b.content.kind == (Kind::Task { done: false }))
            || v.block(s.target) != Some(s.target_rev)
            || card.reviews.len() as u64 != s.version
            || card.decision().and_then(|r| r.decision) != Some(s.decision)
            || safe_text(&s.summary).as_ref() != Some(&s.summary)
            || s.summary.chars().any(|c| c.is_control() && c != '\n')
        {
            return false;
        }
        self.shares.insert(s.id, s);
        true
    }
}

impl Access {
    pub fn restrictions(&self, v: &Versions, items: &[Clip]) -> std::collections::BTreeSet<Id> {
        v.ancestors(items)
            .into_iter()
            .filter(|id| self.shares.contains_key(id))
            .collect()
    }
    pub fn close_revoked(&mut self, doc: Id, v: &Versions) {
        if self.shares.is_empty() {
            return;
        }
        let invalid = self
            .grants
            .values()
            .filter(|g| {
                g.document == doc
                    && !self.ended.contains(&g.id)
                    && self
                        .restrictions(v, &g.clips)
                        .iter()
                        .any(|id| self.active_share(*id, v).is_none())
            })
            .map(|g| g.id)
            .collect::<Vec<_>>();
        self.ended.extend(invalid);
    }
}
