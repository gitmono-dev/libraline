//! Task attachments are a separate projection. No RichDocument mutation is
//! needed when a report arrives, and no selection is used as an approval ID.
use super::*;
use libraline_core::{
    collaboration::Submission,
    review::{Action, Card},
    workflow::Change,
};
use libraline_store::{Identity, journal::History};

#[derive(Default)]
pub struct Board {
    pub memory: Option<Id>,
    pub task: Option<(Id, Id)>,
    pub current: Option<History>,
    pub queued: Option<History>,
    listening: Option<Identity>,
}
pub struct Confirmation {
    pub document: Id,
    pub task: Id,
    pub intent: Intent,
}
pub enum Intent {
    Review(Box<Card>, Action),
    Transition(u64, Change),
    Share(Box<Card>, Id, (u64, u64), Option<String>),
}
impl Confirmation {
    pub fn label(&self) -> &'static str {
        let action = match self.intent {
            Intent::Share(_, _, _, None) => return "Edit the redacted summary · Enter to preview",
            Intent::Share(_, _, _, Some(_)) => return "Press Enter to approve this summary",
            Intent::Review(_, action) => action,
            Intent::Transition(_, change) => {
                return match change {
                    Change::Complete => "Complete and clear undo history · Reason",
                    Change::Reopen => "Reopen and clear undo history · Reason",
                    Change::Pause => "End delegation and pause · Reason",
                    Change::Fail => "End delegation and mark as failed · Reason",
                    Change::Resume => "Restart · Explanation",
                };
            }
        };
        match action {
            Action::Reply => "Private reply · Optional for new delegations",
            Action::Changes => "Request changes and close the original proposal",
            Action::Resolve => "Resolution",
            Action::Accept => "Confirm the decision text",
            Action::Reject => "Reason for rejection",
            Action::Withdraw => "Reason for withdrawal",
            Action::Replace => "Revised decision",
        }
    }
}
impl Board {
    pub fn cards(&self, doc: Id, task: Id) -> Vec<Card> {
        let Some(h) = &self.current else {
            return vec![];
        };
        let Some(v) = h.versions.get(&doc) else {
            return vec![];
        };
        h.access
            .order
            .iter()
            .rev()
            .filter(|id| h.access.children[id].task == task)
            .filter_map(|id| h.access.card(*id, v))
            .collect()
    }
    pub fn flush(&mut self) {
        if let Some(h) = self.queued.take()
            && self.current.as_ref().is_none_or(|old| old.seq <= h.seq)
        {
            self.current = Some(h);
        }
    }
}
impl Desktop {
    pub fn watch_collaboration(&mut self, cx: &mut Context<Self>) {
        let Some(owner) = &self.disk.store else {
            return;
        };
        let identity = owner.identity();
        let rx = owner.listen();
        self.board = Board {
            listening: Some(identity),
            current: owner.history(None).ok().filter(|h| {
                !h.access.grants.is_empty()
                    || !h.access.dates.is_empty()
                    || !h.access.cross.is_empty()
            }),
            ..Default::default()
        };
        cx.spawn(async move |weak, cx| {
            while rx.recv().await.is_ok() {
                let Ok(Some(owner)) = weak.update(cx, |h, _| {
                    h.disk.store.clone().filter(|s| s.identity() == identity)
                }) else {
                    break;
                };
                let result = cx
                    .background_executor()
                    .spawn(async move { owner.history(None) })
                    .await;
                if weak
                    .update(cx, |h, cx| {
                        if h.board.listening != Some(identity) {
                            return;
                        }
                        match result {
                            Ok(history) => h.board.queued = Some(history),
                            Err(_) => {
                                h.status =
                                    "Could not read collaboration history. Reopen to check.".into()
                            }
                        }
                        cx.notify();
                    })
                    .is_err()
                {
                    break;
                }
            }
        })
        .detach();
    }
    pub fn memory(
        &mut self,
        doc: Id,
        suppression: Option<libraline_core::candidate::Suppression>,
    ) -> Result<()> {
        let owner = self.disk.store.as_ref().ok_or(Error::Dirty)?;
        if let Some(s) = suppression {
            if self.board.memory != Some(doc) {
                return Err(Error::Stale);
            }
            owner.suppress(doc, s).map_err(|_| Error::Stale)?;
            self.status =
                "Candidate and duplicate excerpts removed. Original text and history unchanged."
                    .into();
        }
        let h = owner.history(None).map_err(|_| Error::Missing)?;
        if !h.versions.contains_key(&doc) {
            return Err(Error::Dirty);
        }
        self.board.current = Some(h);
        self.board.memory = Some(doc);
        self.board.task = None;
        Ok(())
    }
    pub fn open_board(&mut self, doc: Id, task: Id) -> Result<()> {
        let owner = self.disk.store.as_ref().ok_or(Error::Dirty)?;
        let h = owner.history(None).map_err(|_| Error::Missing)?;
        if !h
            .snapshot
            .docs
            .get(&doc)
            .and_then(|d| d.block(task).ok())
            .is_some_and(|b| matches!(b.content.kind, Kind::Task { .. }))
        {
            return Err(Error::Structure);
        }
        self.board.memory = None;
        self.board.task = Some((doc, task));
        self.board.current = Some(h);
        Ok(())
    }
    fn can_review(&self, doc: Id, task: Id) -> Result<u64> {
        let s = self.workspace.session(self.active().id)?;
        if self.tabs.iter().flatten().any(|p| p.marked) {
            return Err(Error::Composing);
        }
        if !self.disk.pending.is_empty()
            || self.disk.choosing
            || !self.disk.uncertain.is_empty()
            || s.dirty()
        {
            return Err(Error::Dirty);
        }
        if s.doc().id != doc
            || self.board.task != Some((doc, task))
            || !matches!(s.doc().block(task)?.content.kind, Kind::Task { .. })
        {
            return Err(Error::Stale);
        }
        Ok(s.doc().revision)
    }
    pub fn start_review(
        &mut self,
        proposal: Id,
        expected: usize,
        action: Action,
        cx: &mut Context<Self>,
    ) -> Result<()> {
        let (document, task) = self.board.task.ok_or(Error::Stale)?;
        self.can_review(document, task)?;
        let card = self
            .board
            .cards(document, task)
            .into_iter()
            .find(|c| c.child.id == proposal)
            .ok_or(Error::Missing)?;
        if card.reviews.len() != expected || !card.allowed(action) {
            return Err(Error::Stale);
        }
        let value = match (&card.child.submission, action) {
            (Submission::Propose(p), Action::Accept) => p.suggestion.clone(),
            (_, Action::Replace) => card.decision().ok_or(Error::Stale)?.text.clone(),
            _ => String::new(),
        };
        self.show_field(None, None, value, cx);
        self.field.as_mut().unwrap().review = Some(Confirmation {
            document,
            task,
            intent: Intent::Review(Box::new(card), action),
        });
        Ok(())
    }
    pub fn start_share(
        &mut self,
        proposal: Id,
        version: usize,
        target: Id,
        rev: u64,
        cx: &mut Context<Self>,
    ) -> Result<()> {
        let (document, task) = self.board.task.ok_or(Error::Missing)?;
        self.can_review(document, task)?;
        let card = self
            .board
            .cards(document, task)
            .into_iter()
            .find(|c| c.child.id == proposal && !c.stale && c.reviews.len() == version)
            .ok_or(Error::Stale)?;
        let seq = self.board.current.as_ref().ok_or(Error::Stale)?.seq;
        let value = card.decision().ok_or(Error::Stale)?.text.clone();
        self.show_field(None, None, value, cx);
        self.field.as_mut().unwrap().review = Some(Confirmation {
            document,
            task,
            intent: Intent::Share(Box::new(card), target, (rev, seq), None),
        });
        Ok(())
    }
    pub fn check_task(&mut self, doc: Id, task: Id, cx: &mut Context<Self>) -> Result<bool> {
        let Some(owner) = self.disk.store.as_ref() else {
            return Ok(false);
        };
        let h = owner.history(None).map_err(|_| Error::Missing)?;
        if !h.access.managed(task) {
            return Ok(false);
        }
        let done = matches!(
            h.snapshot
                .docs
                .get(&doc)
                .ok_or(Error::Missing)?
                .block(task)?
                .content
                .kind,
            Kind::Task { done: true }
        );
        self.board.memory = None;
        self.board.task = Some((doc, task));
        self.board.current = Some(h);
        self.begin_transition(
            if done {
                Change::Reopen
            } else {
                Change::Complete
            },
            cx,
        )?;
        Ok(true)
    }
    pub fn begin_transition(&mut self, change: Change, cx: &mut Context<Self>) -> Result<()> {
        let (document, task) = self.board.task.ok_or(Error::Missing)?;
        self.can_review(document, task)?;
        let h = self.board.current.as_ref().ok_or(Error::Stale)?;
        let expected = h.note_revisions[&document];
        self.show_field(None, None, String::new(), cx);
        self.field.as_mut().unwrap().review = Some(Confirmation {
            document,
            task,
            intent: Intent::Transition(expected, change),
        });
        Ok(())
    }
    pub fn finish_review(&mut self, w: &mut Window, cx: &mut Context<Self>) -> Result<()> {
        let f = self.field.as_ref().ok_or(Error::Stale)?;
        let confirmation = f.review.as_ref().ok_or(Error::Stale)?;
        let doc = confirmation.document;
        let task = confirmation.task;
        let body = self.can_review(doc, task)?;
        if f.view
            .update(cx, |v, cx| v.marked_text_range(w, cx))
            .is_some()
        {
            return Err(Error::Composing);
        }
        if body != f.revision {
            return Err(Error::Stale);
        }
        let value = f
            .view
            .read(cx)
            .document()
            .blocks()
            .iter()
            .map(text)
            .collect::<Vec<_>>()
            .join("\n");
        if value.trim().is_empty() {
            return Err(Error::Range);
        }
        let owner = self.disk.store.as_ref().ok_or(Error::Missing)?;
        if matches!(confirmation.intent, Intent::Review(_, Action::Changes))
            && libraline_core::workflow::reply_text(Action::Changes, &value).is_none()
        {
            self.status =
                "Remove slashes, paths and links. Limit the request to 8177 bytes.".into();
            return Ok(());
        }
        if let Intent::Share(_, _, _, preview) = &confirmation.intent
            && preview.as_ref() != Some(&value)
        {
            if libraline_core::access::safe_text(&value).as_ref() != Some(&value)
                || value.chars().any(|c| c.is_control() && c != '\n')
            {
                self.status =
                    "Remove paths, links and surrounding spaces. Limit the summary to 8192 bytes."
                        .into();
                return Ok(());
            }
            if let Intent::Share(_, _, _, shown) =
                &mut self.field.as_mut().unwrap().review.as_mut().unwrap().intent
            {
                *shown = Some(value);
            }
            self.status =
                "Check the recipient task and all text. Preview again after editing.".into();
            return Ok(());
        }
        self.status = match &confirmation.intent {
            Intent::Share(card, target, rev, _) => {
                match owner.share_at(doc, card, *target, rev.0, value, Some(rev.1)) {
                    Ok(_) => "Summary approved. Select it explicitly in a new delegation.".into(),
                    Err(_) => "Not shared. Please review.".into(),
                }
            }
            Intent::Review(card, action) => match owner.review(doc, card, body, *action, value) {
                Ok(_) => "Review recorded. Document unchanged.".into(),
                Err(_) => "Not confirmed. Please review.".into(),
            },
            Intent::Transition(expected, change) => {
                match owner.transition(doc, task, *expected, *change, value) {
                    Ok(h) if matches!(change, Change::Complete | Change::Reopen) => {
                        self.workspace
                            .adopt_checkbox(&h.snapshot.docs[&doc], task)?;
                        self.prune = true;
                        "Task status synced across both panes. Undo history cleared.".into()
                    }
                    Ok(_) => "Task status updated".into(),
                    Err(_) => {
                        "Resolve pending items, end write delegations and check the latest state."
                            .into()
                    }
                }
            }
        };
        self.field = None;
        self.open_board(doc, task)
    }
}

use libraline_core::{
    Entropy, System,
    memory::{DecisionChange, MemoryKind, MemoryRow, OwnerDecision},
};
#[derive(Clone)]
pub struct Browser {
    pub targets: Vec<(Id, Id, String)>,
    pub target: usize,
    pub preview: Option<libraline_service::policy::CrossPreview>,
    pub query: String,
    pub filter: Option<MemoryKind>,
    pub rows: Vec<MemoryRow>,
    pub selected: usize,
    pub detail: String,
    pub action: Option<&'static str>,
    seq: u64,
    generation: Id,
}
impl Browser {
    pub fn label(&self) -> &'static str {
        self.action.unwrap_or("Search memory · Enter to search")
    }
    fn describe(&mut self, owner: &libraline_service::NoteService, h: &History) -> Result<()> {
        let Some(row) = self.rows.get(self.selected) else {
            self.detail = "No matches · Tab to change category".into();
            return Ok(());
        };
        let doc = &h.snapshot.docs[&row.document];
        let source = |doc: &libraline_core::Document| {
            doc.block(row.source)
                .ok()
                .map(|b| b.content.body.plain())
                .unwrap_or_else(|| "Source deleted".into())
        };
        let why = row
            .match_reason(&doc.title, &self.query)
            .ok_or(Error::Stale)?
            .1;
        let why = match why {
            "全部" => "All",
            "内容相同" => "Exact text",
            "内容包含" => "Text contains query",
            "范围相同" => "Exact scope",
            "范围包含" => "Scope contains query",
            "标题相同" => "Exact title",
            "标题包含" => "Title contains query",
            _ => "Match",
        };
        let current = source(doc);
        let mut state = match row.kind {
            MemoryKind::Current => "Confirmed by you",
            MemoryKind::Candidate => "Automatic suggestion · Unconfirmed",
            MemoryKind::History => "History · Cannot reuse directly",
            MemoryKind::Original => "Original record · Type does not imply approval",
        };
        let mut deps = String::new();
        let original = if let Some(id) = row.decision {
            let d = h.access.decisions[&id]
                .iter()
                .find(|d| d.version == row.version)
                .ok_or(Error::Stale)?;
            if d.withdrawn {
                state = "Withdrawn"
            } else if d.generation != self.generation {
                state = "Previous generation · Confirm again"
            } else if h.access.decisions[&id].last() != Some(d) {
                state = "Older version"
            } else if row.kind == MemoryKind::History {
                state = "Dependencies or source changed · Review required"
            }
            let pins = d
                .dependencies
                .iter()
                .map(|(id, rev)| format!("{id} r{rev}"))
                .collect::<Vec<_>>()
                .join("、");
            deps = format!(
                "Decision {id} v{} · Dependencies {}",
                d.version,
                if pins.is_empty() { "None" } else { &pins }
            );
            // Withdrawal has its own sequence, but retains the pinned source.
            // Read the last confirmation of that revision, not the withdrawal.
            let pinned = h.access.decisions[&id]
                .iter()
                .rev()
                .find(|p| {
                    !p.withdrawn
                        && p.version <= row.version
                        && p.source == row.source
                        && p.revision == row.revision
                })
                .ok_or(Error::Stale)?;
            let past = owner
                .history(Some(pinned.version))
                .map_err(|_| Error::Missing)?;
            if past.versions[&row.document].block(row.source) != Some(row.revision) {
                return Err(Error::Stale);
            }
            source(&past.snapshot.docs[&row.document])
        } else if let Some(child) = h.access.children.get(&row.source) {
            if let Submission::Append(a) = &child.submission {
                a.text.clone()
            } else {
                return Err(Error::Structure);
            }
        } else {
            current.clone()
        };
        self.detail = format!(
            "{} · {state} · {why} · {} r{}\n{}  {}\n{deps}\nOriginal  {original}\nCurrent  {}",
            doc.title,
            row.source,
            row.revision,
            row.scope,
            row.text,
            if h.access.children.contains_key(&row.source) {
                "Original collaboration record".into()
            } else {
                current
            }
        );
        Ok(())
    }
}
impl Desktop {
    pub fn browse(
        &mut self,
        query: String,
        filter: Option<MemoryKind>,
        cx: &mut Context<Self>,
    ) -> Result<()> {
        let owner = self.disk.store.as_ref().ok_or(Error::Dirty)?;
        let h = owner.history(None).map_err(|_| Error::Missing)?;
        let Ok(mut rows) = owner.owner_memory(&query) else {
            self.field = None;
            self.status = "Search unavailable. Rebuild the index and try again.".into();
            return Ok(());
        };
        if owner.history(None).map_err(|_| Error::Missing)?.seq != h.seq {
            return Err(Error::Stale);
        }
        rows.retain(|r| filter.is_none_or(|k| k == r.kind));
        let mut b = Browser {
            targets: vec![],
            target: 0,
            preview: None,
            query: query.clone(),
            filter,
            rows,
            selected: 0,
            seq: h.seq,
            generation: owner.identity().generation,
            action: None,
            detail: String::new(),
        };
        b.describe(owner, &h)?;
        self.show_field(None, None, query, cx);
        self.field.as_mut().unwrap().memory = Some(b);
        Ok(())
    }

    pub fn browser_op(&mut self, op: Op, w: &mut Window, cx: &mut Context<Self>) -> Result<()> {
        let field = self.field.as_ref().ok_or(Error::Missing)?;
        if field
            .view
            .update(cx, |view, cx| view.marked_text_range(w, cx))
            .is_some()
        {
            return Err(Error::Composing);
        }
        if matches!(op, Op::Cancel | Op::Other) {
            self.field = None;
            if matches!(op, Op::Other) && self.paired() {
                return self.run(op, w, cx);
            }
            return Ok(());
        }
        let f = self.field.as_ref().ok_or(Error::Missing)?;
        if f.view.read(cx).document().blocks().len() != 1 {
            return Err(Error::Range);
        }
        let mut b = f.memory.clone().ok_or(Error::Missing)?;
        let value = text(&f.view.read(cx).document().blocks()[0]).to_owned();
        if b.action.is_none() {
            if matches!(op, Op::Apply | Op::MemoryKind) {
                if matches!(op, Op::MemoryKind) {
                    b.filter = match b.filter {
                        None => Some(MemoryKind::Current),
                        Some(MemoryKind::Current) => Some(MemoryKind::Original),
                        Some(MemoryKind::Original) => Some(MemoryKind::Candidate),
                        Some(MemoryKind::Candidate) => Some(MemoryKind::History),
                        Some(MemoryKind::History) => None,
                    }
                }
                return self.browse(value, b.filter, cx);
            }
            if value != b.query {
                return Err(Error::Stale);
            }
        } else if !matches!(op, Op::Apply)
            && (b.targets.is_empty() || !matches!(op, Op::MemoryNext(_)))
        {
            return Err(Error::Stale);
        }
        let owner = self.disk.store.as_ref().ok_or(Error::Dirty)?;
        let h = owner.history(None).map_err(|_| Error::Missing)?;
        if h.seq != b.seq || owner.identity().generation != b.generation {
            self.field = None;
            self.status = "Record changed. Search again.".into();
            return Ok(());
        }
        if self.experimental && (matches!(op, Op::CrossPick) || !b.targets.is_empty()) {
            let row = b
                .rows
                .get(b.selected)
                .filter(|r| r.kind == MemoryKind::Current)
                .ok_or(Error::Structure)?;
            let decision = row.decision.ok_or(Error::Missing)?;
            let source = row.document;
            if b.targets.is_empty() {
                for (&id, d) in &h.snapshot.docs {
                    if id == source {
                        continue;
                    }
                    for block in &d.blocks {
                        if matches!(block.content.kind, Kind::Task { done: false })
                            && !h.access.stopped(block.id)
                            && let Some(body) = libraline_core::access::excerpt(block)
                        {
                            b.targets.push((
                                id,
                                block.id,
                                format!(
                                    "{} · {id}\n{body} · {} r{}",
                                    d.title,
                                    block.id,
                                    h.versions[&id].block(block.id).ok_or(Error::Missing)?
                                ),
                            ));
                        }
                    }
                }
                if b.targets.is_empty() {
                    self.status = "Save an unfinished task in another page first.".into();
                    return Ok(());
                }
                b.action = Some("Enter a plain text excerpt with conditions · Enter to preview");
                self.show_field(None, None, String::new(), cx);
            } else if let Op::MemoryNext(down) = op {
                if b.preview.is_some() {
                    return Err(Error::Stale);
                }
                let n = b.targets.len();
                b.target = (b.target + if down { 1 } else { n - 1 }) % n;
            } else {
                let (doc, task, _) = b.targets[b.target];
                if self.disk.choosing
                    || !self.disk.pending.is_empty()
                    || !self.disk.uncertain.is_empty()
                    || !self.saved_endpoint(source)
                    || !self.saved_endpoint(doc)
                {
                    return Err(Error::Dirty);
                }
                if let Some(p) = &b.preview {
                    if value != "Approve" || !matches!(op, Op::Apply) {
                        return Err(Error::Range);
                    }
                    let id = p.record().id;
                    let result = owner.approve_cross(p);
                    self.field = None;
                    self.board.current = owner.history(None).ok();
                    self.status = match result {
                        Ok(_) => format!(
                            "Approved {id} · Select again for delegation or handoff in the target task"
                        ),
                        Err(_) => "Not approved. Check the source and target.".into(),
                    };
                    return Ok(());
                }
                let prior = h.access.cross.values().find_map(|(_, x)| {
                    (x.decision == decision
                        && x.task == task
                        && !h.access.cross_ended.contains_key(&x.id))
                    .then_some(x.id)
                });
                match owner.preview_cross(decision, doc, task, value, prior) {
                    Ok(preview) => {
                        let x = preview.record();
                        if x.version != row.version
                            || x.source_seq != h.note_revisions[&source]
                            || x.target_seq != h.note_revisions[&doc]
                        {
                            self.field = None;
                            self.status = "Source or target updated. Select again.".into();
                            return Ok(());
                        }
                        b.preview = Some(preview);
                    }
                    Err(_) => {
                        self.status = "Preview unavailable. Check the source and target task. Remove links and paths from the summary.".into();
                        return Ok(());
                    }
                }
                b.action = Some("Review the excerpt below, type 'Approve' and press Enter");
                self.show_field(None, None, String::new(), cx);
            }
            self.field.as_mut().unwrap().memory = Some(b);
            return Ok(());
        }
        if let Op::MemoryNext(down) = op {
            let n = b.rows.len();
            if n > 0 {
                b.selected = (b.selected + if down { 1 } else { n - 1 }) % n;
            }
            b.describe(owner, &h)?;
            self.field.as_mut().unwrap().memory = Some(b);
            return Ok(());
        }
        let row = b.rows.get(b.selected).ok_or(Error::Missing)?;
        let doc = row.document;
        if matches!(op, Op::MemoryJump) {
            if self.tabs.iter().flatten().any(|p| {
                self.workspace
                    .session(p.id)
                    .is_ok_and(|s| s.doc().id == doc && s.dirty())
            }) {
                return Err(Error::Dirty);
            }
            h.snapshot.docs[&doc].block(row.source)?;
            self.jump(
                libraline_core::graph::Target {
                    document: doc,
                    block: Some(row.source),
                },
                cx,
            )?;
            self.field = None;
            self.board.memory = None;
            self.status = "Source located · ⌘, to return to your selection".into();
            return Ok(());
        }
        if self.tabs.iter().flatten().any(|p| p.marked) {
            return Err(Error::Composing);
        }
        if self.disk.choosing
            || !self.disk.pending.is_empty()
            || !self.disk.uncertain.is_empty()
            || self.tabs.iter().flatten().any(|p| {
                self.workspace
                    .session(p.id)
                    .is_ok_and(|s| s.doc().id == doc && s.dirty())
            })
        {
            return Err(Error::Dirty);
        }
        let prior = row
            .decision
            .and_then(|id| h.access.decisions[&id].last())
            .or_else(|| {
                h.access
                    .decisions
                    .values()
                    .filter_map(|chain| chain.last())
                    .find(|d| d.source == row.source && !d.withdrawn && d.proposal.is_none())
            });
        if row.decision.is_some() && prior.is_none_or(|d| d.version != row.version || d.withdrawn) {
            return Err(Error::Stale);
        }
        let old = prior.is_some_and(|d| d.generation != b.generation);
        let v = &h.versions[&doc];
        if let Op::MemoryEdit(remove) = op {
            let (action, initial) = if remove && row.candidate.is_some() {
                (
                    "Hide suggestion and duplicates · Type 'Hide'",
                    String::new(),
                )
            } else if remove
                && row.decision.is_some()
                && prior.is_some_and(|d| d.proposal.is_none())
            {
                ("Withdraw decision · Type 'Withdraw'", String::new())
            } else if remove || row.candidate.is_some() {
                return Err(Error::Structure);
            } else if old && row.decision.is_some() {
                ("Reconfirm older version · Type 'Confirm'", String::new())
            } else {
                if prior.is_some_and(|d| d.proposal.is_some())
                    || h.snapshot.docs[&doc].block(row.source)?.content.kind != Kind::Decision
                    || v.block(row.source) != Some(row.revision)
                {
                    return Err(Error::Structure);
                }
                let ids = prior
                    .map(|d| {
                        d.dependencies
                            .keys()
                            .map(ToString::to_string)
                            .collect::<Vec<_>>()
                            .join(",")
                    })
                    .unwrap_or_default();
                let scope = prior.map_or("This task", |d| d.scope.as_str());
                (
                    if prior.is_some() {
                        "Supersede · Scope | Summary | Dependent block IDs"
                    } else {
                        "Confirm · Scope | Summary | Dependent block IDs"
                    },
                    format!("{scope} | {} | {ids}", row.text),
                )
            };
            b.action = Some(action);
            self.show_field(None, None, initial, cx);
            self.field.as_mut().unwrap().memory = Some(b);
            return Ok(());
        }
        let action = b.action.ok_or(Error::Stale)?;
        if let Some(key) = row.candidate {
            if value != "Hide" {
                return Err(Error::Range);
            }
            owner.suppress(doc, key).map_err(|_| Error::Stale)?;
        } else {
            let change = if action.starts_with("Withdraw") {
                if value != "Withdraw" {
                    return Err(Error::Range);
                }
                DecisionChange::Withdraw
            } else if action.starts_with("Reconfirm") {
                if value != "Confirm" {
                    return Err(Error::Range);
                }
                DecisionChange::Reaffirm
            } else {
                let mut parts = value.split('|').map(str::trim);
                let scope = parts.next().ok_or(Error::Range)?.to_owned();
                let summary = parts.next().ok_or(Error::Range)?.to_owned();
                let mut dependencies = std::collections::BTreeMap::new();
                for input in parts
                    .next()
                    .unwrap_or_default()
                    .split(',')
                    .map(str::trim)
                    .filter(|id| !id.is_empty())
                {
                    let id = input.parse::<Id>().map_err(|_| Error::Range)?;
                    dependencies.insert(id, v.block(id).ok_or(Error::Missing)?);
                }
                if parts.next().is_some() {
                    return Err(Error::Range);
                }
                DecisionChange::Confirm {
                    source: row.source,
                    revision: row.revision,
                    dependencies,
                    summary,
                    scope,
                }
            };
            let id = if let Some(d) = prior {
                d.id
            } else {
                Id::encode(System.bytes()?)
            };
            let command = OwnerDecision {
                id,
                generation: b.generation,
                previous: prior.map(|d| d.version),
                change,
            };
            owner
                .decide_at(doc, command, Some(b.seq))
                .map_err(|_| Error::Stale)?;
        }
        self.field = None;
        self.board.current = owner.history(None).ok();
        self.status = "Recorded. Original text unchanged.".into();
        Ok(())
    }
}

impl Desktop {
    pub fn watch_cross(&self, w: &mut Window, cx: &mut Context<Self>) {
        cx.spawn_in(w, async move |weak, cx| {
            loop {
                cx.background_executor()
                    .timer(std::time::Duration::from_secs(1))
                    .await;
                let Ok(Some(owner)) = weak.update(cx, |h, _| h.disk.store.clone()) else {
                    if weak.upgrade().is_none() {
                        break;
                    }
                    continue;
                };
                let identity = owner.identity();
                let result = cx
                    .background_executor()
                    .spawn(async move { owner.flush_expired() })
                    .await;
                if weak
                    .update_in(cx, |h, w, cx| {
                        if h.disk
                            .store
                            .as_ref()
                            .is_none_or(|s| s.identity() != identity)
                        {
                            return;
                        }
                        if result.is_err() {
                            h.status = "Access frozen · Retry withdrawal".into();
                            cx.notify();
                        }
                        if h.field
                            .as_ref()
                            .and_then(|f| f.memory.as_ref())
                            .and_then(|b| b.preview.as_ref())
                            .is_some_and(|p| p.expired())
                        {
                            let composing = h.field.as_ref().is_some_and(|f| {
                                f.view
                                    .update(cx, |v, cx| v.marked_text_range(w, cx))
                                    .is_some()
                            });
                            if !composing {
                                h.field = None;
                                h.focus(w, cx);
                            }
                            h.status = "Excerpt preview expired. Select again.".into();
                            cx.notify();
                        }
                        let expired = match &h.delegation {
                            Some(delegation::Panel::Handoff(d, ..)) => d.expired(),
                            Some(delegation::Panel::Task { preview, .. }) => preview.expired(),
                            _ => false,
                        };
                        if expired {
                            h.delegation = None;
                            h.status = "Delegation preview expired. Select again.".into();
                            cx.notify();
                        }
                    })
                    .is_err()
                {
                    break;
                }
            }
        })
        .detach()
    }
}
