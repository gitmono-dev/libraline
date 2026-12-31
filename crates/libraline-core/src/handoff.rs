//! Explicit same-task history. No lookups of linked text or external metadata.
use crate::{
    Id,
    access::{Access, Clip, safe_text},
    collaboration::{Report, Submission},
    review::Action,
    revision::Versions,
};
impl Access {
    pub fn handoff_items(&self, task: Id, v: &Versions) -> Vec<Clip> {
        self.items_before_delivery(task, v, &[])
    }
    fn items_before_delivery(&self, task: Id, v: &Versions, delivering: &[Clip]) -> Vec<Clip> {
        let mut out = vec![];
        for id in &self.order {
            let child = &self.children[id];
            if self.stale_evidence.contains(&child.grant)
                || self.cross_derived(v, &self.grants[&child.grant].clips)
                || child.task != task
                || !self.ended.contains(&child.grant)
            {
                continue;
            }
            let card = self.card(*id, v).unwrap();
            let baseline = card.basis[0].revision;
            let state = if card.stale {
                "过期，仅供历史参考"
            } else {
                "当前"
            };
            if !card.stale
                && let Some(r) = card.decision()
                && let Some(text) = safe_text(&r.text)
            {
                out.push(Clip {
                    block: r.decision.unwrap(),
                    revision: r.expected + 1,
                    text: format!("本人确认的决定　{text}"),
                    task: false,
                });
            }
            if self.candidates.suppressed.contains(id) {
                continue;
            }
            let text = match &child.submission {
                Submission::Propose(p)
                    if card.reviews.iter().all(|r| r.action == Action::Reply) =>
                {
                    let (Some(s), Some(n)) = (safe_text(&p.suggestion), safe_text(&p.next_step))
                    else {
                        continue;
                    };
                    format!(
                        "提案（依据任务 r{baseline} · {}）　{s}\n下一步　{n}",
                        if card.stale {
                            state
                        } else {
                            "待审，可复核"
                        }
                    )
                }
                Submission::Append(a) => {
                    let label = match a.kind {
                        Report::Question
                            if card.reviews.iter().any(|r| {
                                r.action == Action::Resolve
                                    || r.reply.is_some_and(|x| {
                                        self.delivered.contains(&x)
                                            && !delivering.iter().any(|c| c.block == x)
                                    })
                            }) =>
                        {
                            continue;
                        }
                        Report::Question => "交接前未决问题",
                        Report::Progress => "进展",
                        Report::Rationale => "理由",
                        Report::Result => "结果",
                    };
                    let Some(text) = safe_text(&a.text) else {
                        continue;
                    };
                    format!("{label}（依据任务 r{baseline} · {state}）　{text}")
                }
                _ => continue,
            };
            out.push(Clip {
                block: *id,
                revision: child.revision,
                text,
                task: false,
            });
        }
        out
    }
    pub fn close_changed_handoffs(&mut self, doc: Id, v: &Versions) {
        let mut expired = vec![];
        for g in self
            .grants
            .values()
            .filter(|g| g.document == doc && g.handoff && !self.ended.contains(&g.id))
        {
            let items = self.items_before_delivery(g.task, v, &g.clips);
            if g.clips
                .iter()
                .any(|c| self.is_history(c.block) && !items.contains(c))
            {
                expired.push(g.id)
            }
        }
        self.ended.extend(expired);
    }
    pub fn is_history(&self, id: Id) -> bool {
        self.children.contains_key(&id)
            || self
                .reviews
                .values()
                .any(|rs| rs.iter().any(|r| r.decision == Some(id)))
    }
}
