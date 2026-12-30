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
    Share(Box<Card>, Id, u64, Option<String>),
}
impl Confirmation {
    pub fn label(&self) -> &'static str {
        let action = match self.intent {
            Intent::Share(_, _, _, None) => return "编辑脱敏摘要 · 回车预览",
            Intent::Share(_, _, _, Some(_)) => return "回车批准所示摘要",
            Intent::Review(_, action) => action,
            Intent::Transition(_, change) => {
                return match change {
                    Change::Complete => "完成并清空正文撤销历史 · 确认理由",
                    Change::Reopen => "重开并清空正文撤销历史 · 确认理由",
                    Change::Pause => "结束委派并暂停 · 原因",
                    Change::Fail => "结束委派并标为失败 · 原因",
                    Change::Resume => "重新启动 · 说明",
                };
            }
        };
        match action {
            Action::Reply => "私有答复 · 新委派可选",
            Action::Changes => "要求修改 · 原提案将关闭",
            Action::Resolve => "处理结论",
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
                .filter(|h| !h.access.grants.is_empty() || !h.access.dates.is_empty()),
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
            self.status = "已撤回候选及重复摘录，原文和历史不变".into();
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
        let value = card.decision().ok_or(Error::Stale)?.text.clone();
        self.show_field(None, None, value, cx);
        self.field.as_mut().unwrap().review = Some(Confirmation {
            document,
            task,
            intent: Intent::Share(Box::new(card), target, rev, None),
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
            self.status = "修改要求无法交付，请去除斜线、路径和链接并缩短至 8177 字节以内".into();
            return Ok(());
        }
        if let Intent::Share(_, _, _, preview) = &confirmation.intent
            && preview.as_ref() != Some(&value)
        {
            if libraline_core::access::safe_text(&value).as_ref() != Some(&value)
                || value.chars().any(|c| c.is_control() && c != '\n')
            {
                self.status = "请去除路径、链接和首尾空白，摘要最多 8192 字节".into();
                return Ok(());
            }
            if let Intent::Share(_, _, _, shown) =
                &mut self.field.as_mut().unwrap().review.as_mut().unwrap().intent
            {
                *shown = Some(value);
            }
            self.status = "请核对接收任务和全部文字。编辑后须再次预览".into();
            return Ok(());
        }
        self.status = match &confirmation.intent {
            Intent::Share(card, target, rev, _) => {
                match owner.share(doc, card, *target, *rev, value) {
                    Ok(_) => "已批准摘要。请在新委派中明确选入".into(),
                    Err(e) => format!("未分享，请重新核对 · {e:#}"),
                }
            }
            Intent::Review(card, action) => match owner.review(doc, card, body, *action, value) {
                Ok(_) => "已记录审阅，正文未改动".into(),
                Err(e) => format!("未确认，请重新核对 · {e:#}"),
            },
            Intent::Transition(expected, change) => {
                match owner.transition(doc, task, *expected, *change, value) {
                    Ok(h) if matches!(change, Change::Complete | Change::Reopen) => {
                        self.workspace
                            .adopt_checkbox(&h.snapshot.docs[&doc], task)?;
                        self.prune = true;
                        "已同步任务勾选，两栏已更新，正文撤销历史已清空".into()
                    }
                    Ok(_) => "已更新任务状态".into(),
                    Err(e) => format!("请先处理未决项、结束写委派并核对最新状态 · {e:#}"),
                }
            }
        };
        self.field = None;
        self.open_board(doc, task)
    }
}
