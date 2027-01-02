//! A slash command arms exactly one block. A literal or pasted hashtag never
//! authorizes a request. Only a completed answer enters history and autosave.
use super::*;
use std::{
    sync::mpsc::{Receiver, TryRecvError},
    time::Duration,
};
mod markdown;
mod transport;
#[cfg(test)]
pub(super) use transport::Event as TestEvent;
use transport::{Chat, Event};

pub(super) const TAG: &str = "#chatgpt";
const PREFIX: &str = "#chatgpt ";

#[derive(Clone, Copy, PartialEq)]
struct Owner {
    view: ViewId,
    doc: Id,
    block: Id,
    day: Option<daily::Key>,
}

#[derive(Default)]
pub(super) struct State {
    #[cfg(test)]
    pub live_sample: Option<&'static str>,
    armed: Option<Owner>,
    reply: Option<Reply>,
}
struct Reply {
    owner: Owner,
    revision: u64,
    // The timer only owns the token. Dropping the reply stops the transport.
    token: Rc<()>,
    request: Option<(Chat, Receiver<Event>)>,
    stream: String,
    preview: markdown::Rows,
}

impl State {
    pub fn dismiss(&mut self) {
        self.reply = None;
    }
    pub fn showing(&self) -> bool {
        self.reply.is_some()
    }
    pub fn running(&self) -> bool {
        self.reply.as_ref().is_some_and(|r| r.request.is_some())
    }
    pub fn armed(&self) -> bool {
        self.armed.is_some()
    }
    pub fn preview(&self, d: &libraline_core::Document) -> Option<Preview<'_>> {
        let r = self.reply.as_ref()?;
        (r.owner.doc == d.id && r.revision == d.revision).then_some(Preview {
            parent: r.owner.block,
            rows: &r.preview,
            status: r.stream.is_empty(),
        })
    }
}

#[derive(Clone, Copy)]
pub(super) struct Preview<'a> {
    pub parent: Id,
    pub rows: &'a [(usize, Content)],
    pub status: bool,
}

fn tagged(body: &Body) -> bool {
    matches!(body.0.first(),Some(libraline_core::Span::Text(s,m)) if !m.code && m.href.is_none() && (s==TAG || s.starts_with(PREFIX)))
}

impl Desktop {
    fn chat_owner(&self) -> Option<Owner> {
        if self.daily.unbound() {
            return None;
        }
        let p = self.active();
        let session = self.workspace.session(p.id).ok()?;
        let sel = session.view(p.id).ok()?.selection?;
        (sel.anchor.block == sel.focus.block).then_some(Owner {
            view: p.id,
            doc: session.doc().id,
            block: sel.focus.block,
            day: self.daily.current,
        })
    }

    pub(super) fn check_chat_owner(&mut self) {
        if let Some(owner) = self.chat.armed
            && (self.chat_owner() != Some(owner)
                || !self
                    .workspace
                    .session(owner.view)
                    .and_then(|s| s.doc().block(owner.block))
                    .is_ok_and(|b| tagged(&b.content.body)))
        {
            self.chat.armed = None;
        }
    }

    pub(super) fn tag_chat(&mut self, w: &mut Window, cx: &mut Context<Self>) -> Result<()> {
        if self.daily.composing
            || self.daily.retained
            || self.tabs.iter().flatten().any(|p| p.marked)
        {
            return Err(Error::Composing);
        }
        if self.daily.flow.borrow().hidden || self.disk.choosing || self.disk.confirm.is_some() {
            return Err(Error::Stale);
        }
        let view = self.active().id;
        let session = self.workspace.session(view)?;
        let doc = session.doc();
        if doc.revision != self.active().map.revision {
            return Err(Error::Stale);
        }
        if self.daily.unbound() {
            self.materialize(PREFIX, w, cx)?;
        } else if doc.blocks.is_empty() {
            self.workspace.edit(
                view,
                doc.revision,
                vec![Edit::Insert(Slot::default(), Content::from(PREFIX))],
            )?;
        } else {
            let owner = self.chat_owner().ok_or(Error::Range)?;
            let block = doc.block(owner.block)?;
            if matches!(block.content.style, libraline_core::Style::Code { .. }) {
                return Err(Error::Structure);
            }
            let body = &block.content.body;
            let edit = if !tagged(body) {
                Some((0, PREFIX))
            } else if !body.plain().starts_with(PREFIX) {
                Some((TAG.len(), " "))
            } else {
                None
            };
            if let Some((gap, text)) = edit {
                self.workspace.edit(
                    view,
                    doc.revision,
                    vec![Edit::Replace(owner.block, gap..gap, Body::from(text))],
                )?;
            }
        }
        let view = self.active().id;
        let session = self.workspace.session(view)?;
        let state = session.view(view)?;
        let d = session.doc();
        let id = state.selection.map(|s| s.focus.block).ok_or(Error::Range)?;
        let end = d.block(id)?.content.body.len();
        let mut folds = state.folded.clone();
        folds.remove(&id);
        self.workspace.update_view(
            view,
            d.revision,
            Some(Selection::caret(Point::new(id, end))),
            state.scroll,
            folds,
        )?;
        self.tabs[self.tab][self.side].typing = None;
        self.chat.armed = self.chat_owner();
        Ok(())
    }

    // Return outside the armed block, or in its middle, keeps normal editing semantics.
    pub(super) fn send_chat(&mut self, w: &mut Window, cx: &mut Context<Self>) -> Result<bool> {
        self.check_chat_owner();
        let Some(owner) = self.chat.armed else {
            return Ok(false);
        };
        if self.daily.composing
            || self.daily.retained
            || self.tabs.iter().flatten().any(|p| p.marked)
        {
            return Err(Error::Composing);
        }
        let p = self.active();
        let session = self.workspace.session(owner.view)?;
        let doc = session.doc();
        if self.daily.flow.borrow().hidden
            || self.disk.choosing
            || self.disk.confirm.is_some()
            || doc.revision != p.map.revision
            || !p.map.rows.contains(&owner.block)
            || p.view
                .update(cx, |v, c| v.marked_text_range(w, c))
                .is_some()
        {
            return Err(Error::Stale);
        }
        let body = &doc.block(owner.block)?.content.body;
        let end = Selection::caret(Point::new(owner.block, body.len()));
        if session.view(owner.view)?.selection != Some(end) {
            self.chat.armed = None;
            return Ok(false);
        }
        let plain = body.plain();
        let message = plain.strip_prefix(TAG).unwrap_or_default().trim();
        if message.is_empty() {
            return Ok(true);
        }
        let token = Rc::new(());
        let request = (|| {
            if message.len() > 32768 {
                return Err("Shorten this question before sending.");
            }
            #[cfg(not(test))]
            let chat = Chat::start()?;
            #[cfg(test)]
            let chat = if let Some(sample) = self.chat.live_sample.take() {
                assert_eq!(message, sample);
                Chat::start()?
            } else {
                Chat::fixture()
            };
            let rx = chat.send(message.to_owned())?;
            Ok((chat, rx))
        })();
        let mut reply = Reply {
            owner,
            revision: doc.revision,
            token: token.clone(),
            request: None,
            stream: String::new(),
            preview: vec![(0, Content::from("Thinking…"))],
        };
        match request {
            Ok(job) => reply.request = Some(job),
            Err(e) => reply.fail(e),
        }
        self.chat.reply = Some(reply);
        if self.chat.running() {
            cx.spawn_in(w, async move |weak, c| {
                loop {
                    c.background_executor()
                        .timer(Duration::from_millis(40))
                        .await;
                    if !weak
                        .update_in(c, |h, w, c| h.poll_chat(&token, w, c))
                        .unwrap_or(false)
                    {
                        break;
                    }
                }
            })
            .detach();
        }
        Ok(true)
    }

    fn poll_chat(&mut self, token: &Rc<()>, w: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(job) = self
            .chat
            .reply
            .as_ref()
            .filter(|r| Rc::ptr_eq(token, &r.token))
        else {
            return false;
        };
        let owner = job.owner;
        let rev = job.revision;
        if self.chat_owner() != Some(owner)
            || !self
                .workspace
                .session(owner.view)
                .is_ok_and(|s| s.doc().revision == rev)
        {
            self.chat = Default::default();
            self.sync(cx);
            self.focus(w, cx);
            return false;
        }
        let job = self.chat.reply.as_mut().unwrap();
        let Some((_, events)) = &job.request else {
            return false;
        };
        let mut changed = false;
        let result = loop {
            match events.try_recv() {
                Ok(Event::Delta(s)) => {
                    if !s.is_empty() {
                        job.stream.push_str(&s);
                        changed = true;
                    }
                }
                Ok(Event::Reset) => {
                    job.stream.clear();
                    changed = true;
                }
                Ok(Event::Done(r)) => break r,
                Err(TryRecvError::Disconnected) => break Err("ChatGPT disconnected."),
                Err(TryRecvError::Empty) => {
                    if changed {
                        job.preview = if job.stream.is_empty() {
                            vec![(0, Content::from("Thinking…"))]
                        } else {
                            markdown::parse(&job.stream)
                        };
                        self.sync(cx);
                    }
                    return true;
                }
            }
        };
        match result.and_then(|answer| {
            self.finish_chat(owner, rev, &answer)
                .map_err(|_| "Unable to insert the answer.")
        }) {
            Ok(()) => self.chat = Default::default(),
            Err(reason) => self.chat.reply.as_mut().unwrap().fail(reason),
        }
        self.sync(cx);
        self.focus(w, cx);
        false
    }

    fn finish_chat(&mut self, owner: Owner, revision: u64, answer: &str) -> Result<()> {
        if answer.trim().is_empty() {
            return Err(Error::Range);
        }
        let view = owner.view;
        // Paste the whole tree in one transaction. Paste leaves the caret
        // at the end of its last block, even when the question has children.
        let rows = markdown::parse(answer)
            .into_iter()
            .map(|(level, body)| (None, level, body))
            .collect();
        self.workspace.edit(
            view,
            revision,
            vec![Edit::Paste(
                Slot {
                    parent: Some(owner.block),
                    index: 0,
                },
                None,
                rows,
            )],
        )?;
        self.tabs[self.tab][self.side].typing = None;
        Ok(())
    }
}
impl Reply {
    fn fail(&mut self, reason: &str) {
        self.request = None;
        self.stream.clear();
        self.preview = vec![(
            0,
            Content::from(format!("{reason}  Enter to retry · Esc to dismiss").as_str()),
        )];
    }
}

#[cfg(test)]
impl State {
    pub fn test_stream(&mut self) -> std::sync::mpsc::Sender<Event> {
        let (tx, rx) = std::sync::mpsc::channel();
        self.reply.as_mut().unwrap().request.as_mut().unwrap().1 = rx;
        tx
    }
}
