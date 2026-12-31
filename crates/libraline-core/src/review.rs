//! Owner-only disposition of a proposal. Revision zero means still pending.
use crate::{
    Document, Id, Kind,
    access::{Access, Clip},
    collaboration::{Child, Submission},
    revision::Versions,
};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Action {
    Accept,
    Reject,
    Withdraw,
    Replace,
    Reply,
    Changes,
    Resolve,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Review {
    pub proposal: Id,
    pub task: Id,
    pub body: u64,
    pub expected: u64,
    pub action: Action,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reply: Option<Id>,
    pub decision: Option<Id>,
    pub text: String,
    pub at: u64,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Card {
    pub child: Child,
    pub basis: Vec<Clip>,
    pub reviews: Vec<Review>,
    pub stale: bool,
}
impl Card {
    pub fn allowed(&self, action: Action) -> bool {
        use Action::*;
        let prior = self
            .reviews
            .iter()
            .rev()
            .find(|r| r.action != Reply)
            .map(|r| r.action);
        if prior.is_none() && action == Reply {
            return !self.stale;
        }
        if matches!(self.child.submission, Submission::Append(_)) {
            return prior.is_none() && action == Resolve;
        }
        match (prior, action) {
            (None, Changes) => !self.stale,
            (None, Accept) | (Some(Accept | Replace), Replace) => !self.stale,
            (None, Reject | Withdraw) | (Some(Accept | Replace), Withdraw) => true,
            _ => false,
        }
    }
    pub fn decision(&self) -> Option<&Review> {
        self.reviews
            .last()
            .filter(|r| matches!(r.action, Action::Accept | Action::Replace))
    }
}
impl Access {
    pub fn card(&self, id: Id, v: &Versions) -> Option<Card> {
        let c = self.children.get(&id)?;
        let g = self.grants.get(&c.grant)?;
        Some(Card {
            child: c.clone(),
            basis: g.clips.clone(),
            reviews: self.reviews.get(&id).cloned().unwrap_or_default(),
            stale: self.stale_evidence.contains(&g.id)
                || c.stale(g, v)
                || (!self.frozen.is_empty()
                    && !self.restrictions(v, &g.clips).is_disjoint(&self.frozen)),
        })
    }
    pub(crate) fn review(&mut self, r: Review, d: &Document, v: &Versions) -> bool {
        let Some(card) = self.card(r.proposal, v) else {
            return false;
        };
        if r.task != card.child.task
            || self.grants[&card.child.grant].document != d.id
            || d.revision != r.body
            || !d
                .block(r.task)
                .is_ok_and(|b| matches!(b.content.kind, Kind::Task { done: false }))
            || !card.allowed(r.action)
            || card.reviews.len() as u64 != r.expected
            || (r.action == Action::Changes
                && crate::workflow::reply_text(r.action, &r.text).is_none())
            || r.text.trim().is_empty()
            || r.text.len() > 8192
            || r.text.contains('\0')
        {
            return false;
        }
        match r.action {
            Action::Accept if r.decision.is_none() => return false,
            Action::Replace if card.decision().is_some_and(|prev| prev.text == r.text) => {
                return false;
            }
            Action::Accept => {}
            _ if r.decision != card.decision().and_then(|p| p.decision) => return false,
            _ => {}
        }
        if matches!(r.action, Action::Reply | Action::Changes) != r.reply.is_some() {
            return false;
        }
        if let Some(id) = r.reply {
            if self.stopped(r.task) || self.replies.contains_key(&id) {
                return false;
            }
            self.replies.insert(id, r.clone());
        }
        self.reviews.entry(r.proposal).or_default().push(r);
        true
    }
}

impl Access {
    /// Rebuilt only after validating the original review. Keep the full
    /// historical grant vector on the grant, and pin its latest revisions.
    pub fn index_review(&mut self, r: &Review, document: Id, generation: Id, seq: u64) {
        let Some(id) = r.decision else { return };
        let grant = &self.grants[&self.children[&r.proposal].grant];
        let mut dependencies = std::collections::BTreeMap::<Id, u64>::new();
        for clip in &grant.clips {
            let rev = dependencies.entry(clip.block).or_default();
            *rev = (*rev).max(clip.revision);
        }
        let chain = self.decisions.entry(id).or_default();
        chain.push(crate::memory::Decision {
            id,
            version: seq,
            previous: chain.last().map(|p| p.version),
            generation,
            document,
            source: r.task,
            revision: dependencies[&r.task],
            proposal: Some(r.proposal),
            dependencies,
            summary: r.text.clone(),
            scope: "本次提案所依赖的任务版本".into(),
            withdrawn: r.action == Action::Withdraw,
        });
    }
}
