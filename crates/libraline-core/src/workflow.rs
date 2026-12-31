//! Owner-controlled task lifecycle. Replay from the same stream as grants and reviews.
use crate::{
    Document, Id, Kind,
    access::{Access, Clip},
    collaboration::{Report, Submission},
    review::Action,
    revision::Versions,
};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub enum Change {
    Pause,
    Fail,
    Resume,
    Complete,
    Reopen,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Transition {
    pub task: Id,
    pub expected: u64,
    pub change: Change,
    pub reason: String,
    pub at: u64,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    Pending,
    Running,
    Question,
    Review,
    Paused,
    Failed,
    Done,
}
impl Access {
    pub fn managed(&self, task: Id) -> bool {
        self.grants.values().any(|g| g.task == task)
    }
    pub fn state(&self, task: Id, v: &Versions) -> State {
        self.task_state(task, v, false)
    }
    fn task_state(&self, task: Id, v: &Versions, legacy: bool) -> State {
        use State::*;
        match self
            .transitions
            .get(&task)
            .and_then(|ts| ts.last())
            .map(|t| t.change)
        {
            Some(Change::Pause) => return Paused,
            Some(Change::Fail) => return Failed,
            Some(Change::Complete) => return Done,
            _ => {}
        }
        let has_delivery = self.grants.values().any(|g| {
            g.task == task
                && !self.ended.contains(&g.id)
                && !g.stale(v)
                && g.clips.iter().any(|c| self.replies.contains_key(&c.block))
        });
        let mut state = if has_delivery { Running } else { Pending };
        for id in &self.order {
            let c = &self.children[id];
            if c.task != task {
                continue;
            }
            // Changing a dependency invalidates guidance, not an unanswered question.
            let stale =
                self.stale_evidence.contains(&c.grant) || c.stale(&self.grants[&c.grant], v);
            if stale
                && (legacy
                    || !matches!(&c.submission, Submission::Append(a) if a.kind == Report::Question))
            {
                continue;
            }
            let reviews = self.reviews.get(id).map_or(&[][..], |rs| rs.as_slice());
            let delivered = reviews
                .iter()
                .any(|r| r.reply.is_some_and(|rid| self.delivered.contains(&rid)));
            let closed = reviews.iter().any(|r| r.action != Action::Reply);
            match &c.submission {
                Submission::Append(a) if a.kind == Report::Question && !closed && !delivered => {
                    return Question;
                }
                Submission::Append(a) if a.kind == Report::Result && !closed => state = Review,
                Submission::Propose(_) if !closed => state = Review,
                _ if !stale && state == Pending && !self.ended.contains(&c.grant) => {
                    state = Running
                }
                _ => {}
            }
        }
        state
    }
    pub fn stopped(&self, task: Id) -> bool {
        matches!(
            self.transitions
                .get(&task)
                .and_then(|ts| ts.last())
                .map(|t| t.change),
            Some(Change::Pause | Change::Fail | Change::Complete)
        )
    }
    pub fn body_allowed(&self, d: &Document) -> bool {
        self.grants
            .values()
            .filter(|g| g.document == d.id)
            .all(|g| {
                let complete = self
                    .transitions
                    .get(&g.task)
                    .and_then(|ts| ts.last())
                    .is_some_and(|t| t.change == Change::Complete);
                match d.block(g.task).map(|b| &b.content.kind) {
                    Ok(Kind::Task { done }) => *done == complete,
                    _ => !complete,
                }
            })
    }
    /// Replaying a committed schema-2 completion must still accept the earlier
    /// rule, or a database created before the open-question fix cannot open.
    /// Newly appended transitions always enter through Access::apply.
    pub fn replay_transition(&mut self, t: Transition, d: &Document, v: &Versions) -> bool {
        self.transition(t, d, v, true)
    }
    pub(crate) fn transition(
        &mut self,
        t: Transition,
        d: &Document,
        v: &Versions,
        legacy: bool,
    ) -> bool {
        use Change::*;
        use State::*;
        if !self.managed(t.task)
            || !d.block(t.task).is_ok_and(|b| {
                b.content.kind
                    == (Kind::Task {
                        done: t.change == Reopen,
                    })
            })
            || t.reason.trim().is_empty()
            || t.reason.len() > 8192
            || t.reason.contains('\0')
        {
            return false;
        }
        let state = self.task_state(t.task, v, legacy);
        let allowed = match t.change {
            Pause | Fail => !self.stopped(t.task),
            Resume => matches!(state, Paused | Failed),
            Complete => {
                matches!(state, Pending | Running)
                    && !self
                        .grants
                        .values()
                        .any(|g| g.task == t.task && g.write && !self.ended.contains(&g.id))
            }
            Reopen => state == Done,
        };
        if !allowed {
            return false;
        }
        self.ended.extend(
            self.grants
                .values()
                .filter(|g| g.task == t.task)
                .map(|g| g.id),
        );
        self.transitions.entry(t.task).or_default().push(t);
        true
    }
    pub fn reply_clip(&self, task: Id, id: Id, v: &Versions) -> Option<Clip> {
        let r = self.replies.get(&id)?;
        let child = self.children.get(&r.proposal)?;
        if self.cross_derived(v, &self.grants[&child.grant].clips)
            || self.stale_evidence.contains(&child.grant)
            || child.stale(&self.grants[&child.grant], v)
            || self.supersedes.values().any(|old| *old == r.proposal)
            || r.task != task
            || self.reviews[&r.proposal].last()?.reply != Some(id)
        {
            return None;
        }
        let text = reply_text(r.action, &r.text)?;
        Some(Clip {
            block: id,
            revision: 1,
            text,
            task: false,
        })
    }
}

pub fn reply_text(action: Action, value: &str) -> Option<String> {
    let text = crate::access::safe_text(value)?;
    let kind = match action {
        Action::Changes => "要求修改",
        Action::Reply => "答复",
        _ => return None,
    };
    let text = format!("{kind}　{text}");
    (text.len() <= 8192).then_some(text)
}
