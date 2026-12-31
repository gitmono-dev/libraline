//! Durable owner decisions. Possessing a historical grant never opens a session.
use crate::collaboration::{Child, Submission};
use crate::{Block, Document, Id, Kind, Span, Style, revision::Versions};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap as Map, BTreeSet as Set};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Clip {
    pub block: Id,
    pub revision: u64,
    pub text: String,
    pub task: bool,
}
pub fn excerpt(b: &Block) -> Option<String> {
    if matches!(b.content.kind, Kind::Source { .. } | Kind::ExcerptV1(_))
        || matches!(b.content.style, Style::Code { .. })
    {
        return None;
    }
    let mut out = String::new();
    for span in &b.content.body.0 {
        match span {
            Span::Text(t, m) if m.href.is_none() && !m.code => out.push_str(t),
            Span::Break => out.push('\n'),
            _ if !out.ends_with(char::is_whitespace) => out.push(' '),
            _ => {}
        }
    }
    safe_text(&out)
}
pub fn safe_text(out: &str) -> Option<String> {
    let text = out.trim();
    // Plain pasted locators may never become a route around attachment filtering.
    if text.is_empty()
        || text.len() > 8192
        || text.contains(['/', '\\'])
        || [
            "file:",
            "data:",
            "mailto:",
            "libraline:",
            "roam:",
            "asset:",
            "resource:",
        ]
        .iter()
        .any(|scheme| text.to_ascii_lowercase().contains(scheme))
        || text.contains("://")
    {
        return None;
    }
    Some(text.to_owned())
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Grant {
    pub id: Id,
    pub generation: Id,
    pub actor: Id,
    pub document: Id,
    pub task: Id,
    pub issued: u64,
    pub expires: u64,
    pub write: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub handoff: bool,
    pub clips: Vec<Clip>,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Schedule {
    pub task: Id,
    pub revision: u64,
    pub previous: Option<chrono::NaiveDate>,
    pub day: Option<chrono::NaiveDate>,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Event {
    Evidence(Box<EvidenceEdit>),
    Cross(Box<crate::memory::Cross>),
    EndCross(Id),
    Decide(Box<crate::memory::OwnerDecision>),
    Schedule(Schedule),
    Approve(Grant),
    Share(crate::memory::Share),
    Unshare(Id),
    Suppress(crate::candidate::Suppression),
    End(Id),
    Review(crate::review::Review),
    Transition(crate::workflow::Transition),
    Submit(Box<Child>),
}
/// Owner operation scoped to exactly one stored block and evidence version.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EvidenceEdit {
    pub request: Id,
    pub generation: Id,
    pub anchor: crate::evidence::Anchor,
    pub expected: u64,
    pub change: EvidenceChange,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub enum EvidenceChange {
    Attach {
        project: Id,
        reference: Box<crate::evidence::EvidenceRef>,
    },
    Detach(Id),
}

#[derive(Default)]
pub struct Access {
    pub stale_evidence: Set<Id>,
    pub cross: Map<Id, (u64, crate::memory::Cross)>,
    pub cross_ended: Map<Id, u64>,
    pub decisions: Map<Id, Vec<crate::memory::Decision>>,
    pub dates: Map<(Id, Id), chrono::NaiveDate>,
    pub candidates: crate::candidate::Candidates,
    /// A read-only overlay for owner views. Never replayed as a withdrawal.
    pub frozen: Set<Id>,
    pub shares: Map<Id, crate::memory::Share>,
    pub withdrawn: Set<Id>,
    pub transitions: Map<Id, Vec<crate::workflow::Transition>>,
    pub replies: Map<Id, crate::review::Review>,
    pub delivered: Set<Id>,
    pub supersedes: Map<Id, Id>,
    pub reviews: Map<Id, Vec<crate::review::Review>>,
    pub children: Map<Id, Child>,
    pub order: Vec<Id>,
    pub operations: Map<(Id, Id, String), Id>,
    pub grants: Map<Id, Grant>,
    pub ended: Set<Id>,
    pub catalog: Map<(Id, u64), Clip>,
}
impl Access {
    pub fn observe(&mut self, d: &Document, v: &Versions) {
        self.candidates.observe(d, v);
        self.dates.retain(|(doc, task), _| {
            *doc != d.id
                || d.block(*task)
                    .is_ok_and(|b| matches!(b.content.kind, Kind::Task { .. }))
        });
        for b in &d.blocks {
            if let (Some(text), Some(revision)) = (excerpt(b), v.block(b.id)) {
                self.catalog
                    .entry((b.id, revision))
                    .or_insert_with(|| Clip {
                        block: b.id,
                        revision,
                        text,
                        task: matches!(b.content.kind, Kind::Task { done: false }),
                    });
            }
        }
        for g in self.grants.values().filter(|g| g.document == d.id) {
            if !d
                .block(g.task)
                .is_ok_and(|b| matches!(b.content.kind, Kind::Task { done: false }))
            {
                self.ended.insert(g.id);
            }
        }
    }
    pub fn choices(&self, d: &Document, task: Id, v: &Versions) -> Vec<Clip> {
        self.catalog
            .values()
            .filter(|c| d.block(c.block).is_ok())
            .cloned()
            .chain(
                self.replies
                    .keys()
                    .filter_map(|id| self.reply_clip(task, *id, v)),
            )
            .collect()
    }
    pub fn valid(&self, g: &Grant, d: &Document, v: &Versions) -> bool {
        let mut pins = Set::new();
        let items = if g.handoff {
            self.handoff_items(g.task, v)
        } else {
            Vec::new()
        };
        g.document == d.id
            && g.expires > g.issued
            && g.expires - g.issued <= 28800
            && g.clips.len() <= 64
            && g.clips
                .first()
                .is_some_and(|c| c.task && c.block == g.task && Some(c.revision) == v.block(g.task))
            && g.clips.iter().all(|c| {
                pins.insert((c.block, c.revision))
                    && (self.cross.contains_key(&c.block)
                        || !self.cross_derived(v, std::slice::from_ref(c)))
                    && (!g.handoff
                        || d.block(c.block).is_err()
                        || v.block(c.block) == Some(c.revision))
                    && ((d.block(c.block).is_ok()
                        && self.catalog.get(&(c.block, c.revision)) == Some(c))
                        || self.cross.get(&c.block).is_some_and(|(_, x)| {
                            x.generation == g.generation
                                && x.target == d.id
                                && x.task == g.task
                                && !self.cross_ended.contains_key(&x.id)
                                && v.block(x.id) == Some(1)
                                && g.issued >= x.issued
                                && g.expires <= x.expires
                                && x.clip() == *c
                        })
                        || items.contains(c)
                        || self.reply_clip(g.task, c.block, v).as_ref() == Some(c)
                        || self
                            .active_share(c.block, v)
                            .is_some_and(|s| s.target == g.task && s.clip() == *c))
            })
    }
    pub fn apply(&mut self, event: Event, d: &Document, v: &Versions, generation: Id) -> bool {
        match event {
            Event::Evidence(_) | Event::EndCross(_) | Event::Cross(_) | Event::Decide(_) => false, // Requires the authoritative journal sequence.
            Event::Schedule(s) => {
                let key = (d.id, s.task);
                if v.block(s.task) != Some(s.revision)
                    || !d
                        .block(s.task)
                        .is_ok_and(|b| matches!(b.content.kind, Kind::Task { .. }))
                    || self.dates.get(&key).copied() != s.previous
                    || s.previous == s.day
                {
                    return false;
                }
                if let Some(day) = s.day {
                    if !(1..=9999).contains(&chrono::Datelike::year(&day)) {
                        return false;
                    }
                    self.dates.insert(key, day);
                } else {
                    self.dates.remove(&key);
                }
                true
            }
            Event::Suppress(s) => self.candidates.suppress(d.id, s),
            Event::Share(s) => self.publish(s, d, v),
            Event::Unshare(id) => {
                self.shares.get(&id).is_some_and(|s| s.document == d.id)
                    && self.withdrawn.insert(id)
            }
            Event::Approve(g) => {
                if self.stopped(g.task)
                    || g.generation != generation
                    || self.grants.contains_key(&g.id)
                    || self.grants.values().any(|prior| {
                        prior.actor == g.actor
                            || (prior.generation == generation
                                && prior.write
                                && g.write
                                && prior.task == g.task
                                && !self.ended.contains(&prior.id))
                    })
                    || !self.valid(&g, d, v)
                {
                    return false;
                }
                let replies = g.clips.iter().filter_map(|c| self.replies.get(&c.block));
                if replies
                    .clone()
                    .filter(|r| r.action == crate::review::Action::Changes)
                    .count()
                    > 1
                {
                    return false;
                }
                self.delivered.extend(replies.filter_map(|r| r.reply));
                self.grants.insert(g.id, g);
                true
            }
            Event::Submit(c) => {
                let Some(g) = self.grants.get(&c.grant) else {
                    return false;
                };
                if g.actor != c.actor
                    || g.generation != generation
                    || g.document != d.id
                    || g.task != c.task
                    || self.ended.contains(&g.id)
                    || c.revision != 1
                    || c.at < g.issued
                    || c.at >= g.expires
                    || self.children.contains_key(&c.id)
                    || c.submission.validate(g).is_err()
                    || c.stale_at_commit != g.stale(v)
                    || (c.stale_at_commit && !matches!(c.submission, Submission::Propose(_)))
                {
                    return false;
                }
                let key = (generation, c.actor, c.submission.op().to_owned());
                if self.operations.contains_key(&key) {
                    return false;
                }
                if matches!(c.submission, Submission::Propose(_))
                    && !c.stale_at_commit
                    && let Some(old) = g
                        .clips
                        .iter()
                        .filter_map(|clip| self.replies.get(&clip.block))
                        .find(|r| r.action == crate::review::Action::Changes)
                    && !self.supersedes.values().any(|id| *id == old.proposal)
                {
                    self.supersedes.insert(c.id, old.proposal);
                }
                self.candidates.child(d.id, &c, v.ancestors(&g.clips));
                self.operations.insert(key, c.id);
                self.order.push(c.id);
                self.children.insert(c.id, *c);
                true
            }
            Event::Transition(t) => self.transition(t, d, v, false),
            Event::Review(review) => self.review(review, d, v),
            Event::End(id) => {
                // Prior versions recorded an explicit End when an owner audited
                // an inherited grant. Keep those historical entries replayable.
                self.grants.get(&id).is_some_and(|g| {
                    g.document == d.id && (self.ended.insert(id) || g.generation != generation)
                })
            }
        }
    }
}
