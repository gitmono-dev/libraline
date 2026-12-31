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
        if self.cross_derived(v, &card.basis)
            || card.stale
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
    pub fn cross_derived(&self, v: &Versions, clips: &[Clip]) -> bool {
        !self.cross.is_empty()
            && v.ancestors(clips)
                .iter()
                .any(|id| self.cross.contains_key(id))
    }
    pub fn restrictions(&self, v: &Versions, items: &[Clip]) -> std::collections::BTreeSet<Id> {
        v.ancestors(items)
            .into_iter()
            .filter(|id| self.shares.contains_key(id) || self.cross.contains_key(id))
            .collect()
    }
    pub fn close_revoked(&mut self, doc: Id, v: &Versions) {
        if self.shares.is_empty() && self.cross.is_empty() {
            return;
        }
        let invalid = self
            .grants
            .values()
            .filter(|g| {
                g.document == doc
                    && !self.ended.contains(&g.id)
                    && self.restrictions(v, &g.clips).iter().any(|id| {
                        if self.cross.contains_key(id) {
                            self.cross_ended.contains_key(id) || v.block(*id) != Some(1)
                        } else {
                            self.active_share(*id, v).is_none()
                        }
                    })
            })
            .map(|g| g.id)
            .collect::<Vec<_>>();
        self.ended.extend(invalid);
    }
}

/// Owner commands bind the exact saved source. Source text stays in Note history.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OwnerDecision {
    pub id: Id,
    pub generation: Id,
    pub previous: Option<u64>,
    pub change: DecisionChange,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub enum DecisionChange {
    Confirm {
        source: Id,
        revision: u64,
        dependencies: std::collections::BTreeMap<Id, u64>,
        summary: String,
        scope: String,
    },
    Reaffirm,
    Withdraw,
}

/// Version = journal sequence. The sole author is the local owner, enforced by
/// journal actor validation. Proposal review numbers remain a separate axis.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Decision {
    pub id: Id,
    pub version: u64,
    pub previous: Option<u64>,
    pub generation: Id,
    pub document: Id,
    pub source: Id,
    pub revision: u64,
    pub proposal: Option<Id>,
    pub dependencies: std::collections::BTreeMap<Id, u64>,
    pub summary: String,
    pub scope: String,
    pub withdrawn: bool,
}
impl Decision {
    fn matches_source(&self, v: &Versions) -> bool {
        v.block(self.source) == Some(self.revision)
            && self
                .dependencies
                .iter()
                .all(|(id, rev)| v.block(*id) == Some(*rev))
    }
}
impl Access {
    pub fn current_decision(&self, id: Id, generation: Id, v: &Versions) -> Option<&Decision> {
        let d = self.decisions.get(&id)?.last()?;
        (!self.stale_evidence.contains(&id)
            && d.generation == generation
            && !d.withdrawn
            && d.matches_source(v)
            && d.proposal.is_none_or(|p| {
                self.card(p, v)
                    .is_some_and(|c| !c.stale && c.decision().and_then(|r| r.decision) == Some(id))
            }))
        .then_some(d)
    }

    pub fn decide(
        &mut self,
        cmd: OwnerDecision,
        doc: &Document,
        v: &Versions,
        generation: Id,
        seq: u64,
    ) -> bool {
        let prior = self.decisions.get(&cmd.id).and_then(|chain| chain.last());
        if cmd.generation != generation
            || cmd.previous != prior.map(|d| d.version)
            || prior.is_some_and(|d| d.document != doc.id || d.withdrawn || d.version >= seq)
        {
            return false;
        }
        let next = match cmd.change {
            DecisionChange::Confirm {
                source,
                revision,
                dependencies,
                summary,
                scope,
            } => {
                let Ok(block) = doc.block(source) else {
                    return false;
                };
                let clean = |s: &str| {
                    safe_text(s).as_deref() == Some(s)
                        && !s.chars().any(|c| c.is_control() && c != '\n')
                };
                if block.content.kind != Kind::Decision
                    || crate::access::excerpt(block).is_none()
                    || !block.content.body.0.iter().all(|s| {
                        matches!(s, crate::Span::Break)
                            || matches!(s,crate::Span::Text(_,m) if m.href.is_none() && !m.code)
                    })
                    || v.block(source) != Some(revision)
                    || !clean(&summary)
                    || !clean(&scope)
                    || dependencies.iter().any(|(id, r)| {
                        *id == source || doc.block(*id).is_err() || v.block(*id) != Some(*r)
                    })
                    || prior.is_some_and(|d| {
                        d.proposal.is_some()
                            || d.source != source
                            || (d.generation == generation
                                && d.revision == revision
                                && d.dependencies == dependencies
                                && d.summary == summary
                                && d.scope == scope)
                    })
                    || self.decisions.iter().any(|(id, chain)| {
                        *id != cmd.id
                            && chain
                                .last()
                                .is_some_and(|d| d.source == source && !d.withdrawn)
                    })
                {
                    return false;
                }
                Decision {
                    id: cmd.id,
                    version: seq,
                    previous: cmd.previous,
                    generation,
                    document: doc.id,
                    source,
                    revision,
                    proposal: None,
                    dependencies,
                    summary,
                    scope,
                    withdrawn: false,
                }
            }
            DecisionChange::Reaffirm | DecisionChange::Withdraw => {
                let Some(old) = prior else { return false };
                let withdrawn = cmd.change == DecisionChange::Withdraw;
                if withdrawn {
                    if old.proposal.is_some() {
                        return false;
                    }
                } else if old.generation == generation
                    || !old.matches_source(v)
                    || old.proposal.is_some_and(|p| {
                        self.card(p, v).is_none_or(|c| {
                            c.stale || c.decision().and_then(|r| r.decision) != Some(cmd.id)
                        })
                    })
                {
                    return false;
                }
                Decision {
                    generation,
                    version: seq,
                    previous: cmd.previous,
                    withdrawn,
                    ..old.clone()
                }
            }
        };
        self.decisions.entry(cmd.id).or_default().push(next);
        true
    }
}

/// Local index payload. No client protocol serializes these rows.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq, PartialOrd, Ord)]
pub enum MemoryKind {
    Current,
    Candidate,
    Original,
    History,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct MemoryRow {
    pub kind: MemoryKind,
    pub document: Id,
    pub source: Id,
    pub revision: u64,
    pub decision: Option<Id>,
    pub version: u64,
    pub candidate: Option<crate::candidate::Suppression>,
    pub text: String,
    pub scope: String,
}

impl MemoryRow {
    pub fn order(&self) -> (MemoryKind, std::cmp::Reverse<u64>, Id, Id, Option<Id>) {
        (
            self.kind,
            std::cmp::Reverse(if self.decision.is_some() {
                self.version
            } else {
                0
            }),
            self.document,
            self.source,
            self.decision,
        )
    }

    /// Boolean is true for a substring match (sorts after exact matches).
    pub fn match_reason(&self, title: &str, query: &str) -> Option<(bool, &'static str)> {
        let query = query.trim().to_lowercase();
        if query.is_empty() {
            return Some((false, "全部"));
        }
        let mut partial = None;
        for (value, exact, part) in [
            (self.text.as_str(), "内容相同", "内容包含"),
            (self.scope.as_str(), "范围相同", "范围包含"),
            (title, "标题相同", "标题包含"),
        ] {
            let value = value.to_lowercase();
            if value == query {
                return Some((false, exact));
            }
            if partial.is_none() && value.contains(&query) {
                partial = Some((true, part));
            }
        }
        partial
    }
}

/// The opaque approval ID is also the single-use request key. No field other
/// than its local clip travels to the recipient.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Cross {
    pub id: Id,
    pub generation: Id,
    pub source: Id,
    pub source_seq: u64,
    pub decision: Id,
    pub version: u64,
    pub dependencies: std::collections::BTreeMap<Id, u64>,
    pub target: Id,
    pub target_seq: u64,
    pub task: Id,
    pub revision: u64,
    pub summary: String,
    pub issued: u64,
    pub expires: u64,
    pub previous: Option<Id>,
}

impl Cross {
    pub fn clip(&self) -> Clip {
        Clip {
            block: self.id,
            revision: 1,
            text: self.summary.clone(),
            task: false,
        }
    }
    pub fn matches(
        &self,
        access: &Access,
        generation: Id,
        from: &Versions,
        to: &Document,
        v: &Versions,
    ) -> bool {
        self.source != self.target
            && self.generation == generation
            && to.id == self.target
            && !access.stopped(self.task)
            && v.block(self.task) == Some(self.revision)
            && to.block(self.task).is_ok_and(|b| {
                matches!(b.content.kind, Kind::Task { done: false })
                    && crate::access::excerpt(b).is_some()
            })
            && access
                .current_decision(self.decision, generation, from)
                .is_some_and(|d| {
                    d.document == self.source
                        && d.version == self.version
                        && d.dependencies == self.dependencies
                        && d.proposal.is_none_or(|p| {
                            let clips = &access.grants[&access.children[&p].grant].clips;
                            access.restrictions(from, clips).is_empty()
                                && from
                                    .ancestors(clips)
                                    .iter()
                                    .all(|x| !access.cross.contains_key(x))
                        })
                })
    }
    pub fn valid_text_and_term(&self) -> bool {
        self.expires
            .checked_sub(self.issued)
            .is_some_and(|n| (1..=1800).contains(&n))
            && safe_text(&self.summary).as_ref() == Some(&self.summary)
            && !self.summary.chars().any(|c| c.is_control() && c != '\n')
    }
}
