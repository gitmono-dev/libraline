//! Task attachments are a separate projection. No RichDocument mutation is
//! needed when a report arrives, and no selection is used as an approval ID.
use super::*;
use libraline_core::{
    collaboration::Submission,
    review::{Action, Card},
};
use libraline_store::{Identity, journal::History};

#[derive(Default)]
pub struct Board {
    pub task: Option<(Id, Id)>,
    pub current: Option<History>,
    pub queued: Option<History>,
    listening: Option<Identity>,
}
pub struct Confirmation {
    pub document: Id,
    pub card: Card,
    pub action: Action,
}
impl Confirmation {
    pub fn label(&self) -> &'static str {
        match self.action {
            Action::Accept => "确认决定文字",
            Action::Reject => "驳回理由",
            Action::Withdraw => "撤回理由",
            Action::Replace => "新版本决定文字",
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
            current: owner
                .history(None)
                .ok()
                .filter(|h| !h.access.order.is_empty()),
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
                            Err(_) => h.status = "协作记录读取失败，请重新打开核对".into(),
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
            || !matches!(
                s.doc().block(task)?.content.kind,
                Kind::Task { done: false }
            )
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
        let Submission::Propose(p) = &card.child.submission else {
            return Err(Error::Structure);
        };
        let value = match action {
            Action::Accept => p.suggestion.clone(),
            Action::Replace => card.decision().ok_or(Error::Stale)?.text.clone(),
            _ => String::new(),
        };
        self.show_field(None, None, value, cx);
        self.field.as_mut().unwrap().review = Some(Confirmation {
            document,
            card,
            action,
        });
        Ok(())
    }
    pub fn finish_review(&mut self, w: &mut Window, cx: &mut Context<Self>) -> Result<()> {
        let f = self.field.as_ref().ok_or(Error::Stale)?;
        let confirmation = f.review.as_ref().ok_or(Error::Stale)?;
        let doc = confirmation.document;
        let task = confirmation.card.child.task;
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
        let result = owner.review(doc, &confirmation.card, body, confirmation.action, value);
        self.field = None;
        self.status = match result {
            Ok(_) => "已记录审阅，正文未改动".into(),
            Err(e) => format!("未确认，请重新核对 · {e:#}"),
        };
        self.open_board(doc, task)
    }
}
