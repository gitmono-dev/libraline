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
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Review {
    pub proposal: Id,
    pub task: Id,
    pub body: u64,
    pub expected: u64,
    pub action: Action,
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
        matches!(self.child.submission, Submission::Propose(_))
            && match (self.reviews.last().map(|r| r.action), action) {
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
            stale: c.stale(g, v),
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
        self.reviews.entry(r.proposal).or_default().push(r);
        true
    }
}
