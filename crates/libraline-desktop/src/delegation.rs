use super::*;
use anyhow::{Context as _, ensure};
use libraline_service::{ipc::Pairing, policy::Preview};

#[derive(Clone, Copy)]
pub enum Choice {
    Log,
    Handoff,
    ExportHandoff,
    Start,
    Connect,
    Refresh,
    Match,
    Lock,
    Convert,
    Toggle(usize),
    Write,
    Duration(u64),
    Approve,
    End(Id),
    Cancel,
}
pub enum Panel {
    Log(Vec<(Id, bool, String)>),
    Handoff(
        Box<libraline_service::policy::Handoff>,
        Option<Pairing>,
        bool,
    ),
    Convert(Id, Id, u64),
    Pending(Pairing, Id, Id),
    Locked(Vec<(Id, Id)>),
    Task {
        preview: Preview,
        previous: Vec<Id>,
        pair: Option<Pairing>,
    },
}
impl Desktop {
    pub fn delegate(&mut self, choice: Choice) -> anyhow::Result<()> {
        use Choice::*;
        if matches!(choice, Cancel) {
            self.delegation = None;
            return Ok(());
        }
        if matches!(choice, Log) {
            ensure!(
                self.experimental,
                "Start with --cross-memory to use cross-page memory"
            );
            let owner = self.disk.store.as_ref().context("Save the graph first")?;
            let h = owner.history(None)?;
            let mut items = Vec::new();
            for (id, (seq, x)) in &h.access.cross {
                let end = h.access.cross_ended.get(id);
                let at = end.map(|n| owner.history(Some(*n))).transpose()?;
                let event = at.as_ref().unwrap_or(&h);
                let reason = if x.generation != owner.identity().generation {
                    "Old generation · Delivery blocked"
                } else if event
                    .access
                    .cross
                    .values()
                    .any(|(_, next)| next.previous == Some(*id))
                {
                    "Superseded"
                } else if event.versions[&x.target].block(x.task) != Some(x.revision)
                    || event.access.stopped(x.task)
                {
                    "Target changed or stopped"
                } else if event
                    .access
                    .current_decision(x.decision, x.generation, &event.versions[&x.source])
                    .is_none_or(|d| d.version != x.version)
                {
                    "Source, dependencies or decision changed"
                } else if end.is_some() {
                    "Ended · Revoked, expired, locked or restarted"
                } else if h.access.frozen.contains(id) {
                    "Frozen · Check the index or retry withdrawal"
                } else {
                    "Only the target task may select this again"
                };
                items.push((
                    *seq,
                    (
                        *id,
                        end.is_none(),
                        format!(
                            "{reason} · Expires {}\n{} {} · Decision {} v{} → {} {} · Task {} r{}\n{}",
                            cutoff(x.expires),
                            h.snapshot.docs[&x.source].title,
                            x.source,
                            x.decision,
                            x.version,
                            h.snapshot.docs[&x.target].title,
                            x.target,
                            x.task,
                            x.revision,
                            x.summary
                        ),
                    ),
                ));
            }
            items.sort_by_key(|item| std::cmp::Reverse(item.0));
            self.board.current = Some(h);
            self.delegation = Some(Panel::Log(items.into_iter().map(|(_, v)| v).collect()));
            return Ok(());
        }
        if matches!(choice, Lock) {
            self.mention = None;
            self.references = None;
            self.delegation = None;
            let service = self.disk.store.as_ref().context("No graph")?;
            self.repository = None;
            service.lock_access();
            let h = service.history(None)?;
            self.delegation = Some(Panel::Locked(
                h.access
                    .grants
                    .values()
                    .filter(|g| !h.access.ended.contains(&g.id))
                    .map(|g| (g.id, g.task))
                    .collect(),
            ));
            self.status = "Connections disabled. Review previous delegations and revoke them before granting access again.".into();
            return Ok(());
        }
        if let End(id) = choice {
            self.disk
                .store
                .as_ref()
                .context("No graph")?
                .revoke(id)
                .context("Connections disabled. Verify that revocation was saved.")?;
            self.delegation = None;
            self.status = "Revoked".into();
            return Ok(());
        }
        ensure!(
            !self.disk.choosing
                && self.disk.pending.is_empty()
                && self.tabs.iter().flatten().all(|p| !p.marked),
            "Finish typing or wait for saving to complete"
        );
        let view = self.active().id;
        let s = self.workspace.session(view)?;
        let d = s.doc();
        let task = s
            .view(view)?
            .selection
            .context("Select a task")?
            .focus
            .block;
        let b = d.block(task)?;
        ensure!(
            !matches!(b.content.style, libraline_core::Style::Code { .. }),
            "Code blocks cannot be delegated"
        );
        if matches!(choice, Start) {
            self.delegation = None;
            if b.content.kind == Kind::Paragraph {
                self.delegation = Some(Panel::Convert(d.id, task, d.revision));
                return Ok(());
            }
            ensure!(
                matches!(b.content.kind, Kind::Task { done: false }),
                "Select an unfinished task"
            );
        }
        if matches!(choice, Convert) {
            ensure!(
                matches!(self.delegation,Some(Panel::Convert(doc,id,r)) if doc==d.id && id==task && r==d.revision)
                    && b.content.kind == Kind::Paragraph,
                "Paragraph changed"
            );
            self.workspace.edit(
                view,
                d.revision,
                vec![Edit::SetKind(task, Kind::Task { done: false })],
            )?;
            self.delegation = None;
            self.status = "Converted to a task. Save with ⌘S before delegating.".into();
            return Ok(());
        }
        ensure!(!s.dirty(), "Save this page first");
        let service = self.disk.store.as_ref().context("Save first")?;
        ensure!(
            self.disk.uncertain.is_empty(),
            "Check the save result first"
        );
        let selected = match (&self.delegation, choice) {
            (Some(Panel::Handoff(draft, ..)), Approve | Connect) => Some(draft.clips()),
            (Some(Panel::Task { preview, .. }), Approve) => Some(preview.grant().clips.as_slice()),
            _ => None,
        };
        if matches!(choice, Connect | Approve | Match) {
            self.validate_sources(d.id, task, selected)?;
        }
        if matches!(choice, Handoff) {
            self.delegation = Some(Panel::Handoff(
                Box::new(service.handoff(d.id, task)?),
                None,
                false,
            ));
            return Ok(());
        }
        if let Some(Panel::Handoff(draft, pair, write)) = &mut self.delegation {
            ensure!(
                draft.document() == d.id && draft.task() == task,
                "Locate the original task"
            );
            match choice {
                Toggle(index) if pair.is_none() => draft.toggle(index)?,
                Write if pair.is_none() => *write = !*write,
                Connect => *pair = Some(Pairing::start(service)?),
                Refresh => {}
                Approve => {
                    let p = pair.take().context("Connect first")?;
                    let mut preview = draft.bind(p.preview(d.id, task)?)?;
                    if *write {
                        preview.toggle_write()
                    }
                    let id = p.approve(preview)?;
                    self.delegation = None;
                    self.status = format!("Handoff completed as previewed · {id}");
                }
                _ => anyhow::bail!("Preview again"),
            }
            return Ok(());
        }
        if matches!(choice, Connect) {
            ensure!(
                matches!(b.content.kind, Kind::Task { done: false }),
                "Select an unfinished task"
            );
            self.delegation = Some(Panel::Pending(Pairing::start(service)?, d.id, task));
            return Ok(());
        }
        if matches!(choice, Refresh) {
            return Ok(());
        }
        if matches!(choice, Start | Match) {
            let (preview, pair) = if matches!(choice, Match) {
                let Some(Panel::Pending(p, doc, id)) = self.delegation.take() else {
                    anyhow::bail!("Reconnect")
                };
                ensure!(doc == d.id && id == task, "Target switched");
                (p.preview(doc, id)?, Some(p))
            } else {
                let peer = service.register_peer()?;
                let preview = service
                    .preview(&peer, d.id, task)
                    .context("Cannot preview this task. Check its saved text and try again.")?;
                (preview, None)
            };
            let h = service.history(None)?;
            let previous = h
                .access
                .grants
                .values()
                .filter(|g| g.task == task && !h.access.ended.contains(&g.id))
                .map(|g| g.id)
                .collect();
            self.delegation = Some(Panel::Task {
                preview,
                previous,
                pair,
            });
            return Ok(());
        }
        let Some(Panel::Task { preview, .. }) = &mut self.delegation else {
            anyhow::bail!("Preview again")
        };
        ensure!(
            preview.grant().document == d.id && preview.grant().task == task,
            "Select the original task"
        );
        match choice {
            Toggle(index) => preview.toggle(index)?,
            Write => preview.toggle_write(),
            Duration(seconds) => preview.lifetime(seconds)?,
            Approve => {
                let Some(Panel::Task { preview, pair, .. }) = self.delegation.take() else {
                    unreachable!()
                };
                if let Some(p) = pair {
                    let id = p.approve(preview)?;
                    self.status = format!(
                        "Connection approved · {id} · Use /Lock collaboration to disconnect"
                    );
                } else {
                    let id = service.approve(preview)?;
                    self.status =
                        format!("Local delegation recorded · {id} · No external agent connected");
                }
            }
            _ => anyhow::bail!("Reopen the delegation preview"),
        }
        Ok(())
    }
}

pub fn cutoff(seconds: u64) -> String {
    chrono::DateTime::from_timestamp(seconds as i64, 0)
        .map(|t| {
            t.with_timezone(&chrono::Local)
                .format("%m-%d %H:%M:%S")
                .to_string()
        })
        .unwrap_or_else(|| "Time unavailable".into())
}
impl Desktop {
    pub fn saved_endpoint(&self, doc: Id) -> bool {
        !self.disk.pending.contains_key(&doc)
            && !self.disk.uncertain.contains(&doc)
            && self.tabs.iter().flatten().all(|p| {
                self.workspace
                    .session(p.id)
                    .is_ok_and(|s| s.doc().id != doc || (!s.dirty() && !p.marked))
            })
    }
    pub fn validate_sources(
        &self,
        doc: Id,
        task: Id,
        clips: Option<&[libraline_core::access::Clip]>,
    ) -> anyhow::Result<()> {
        ensure!(self.saved_endpoint(doc), "Save the target page first");
        if !self.experimental {
            return Ok(());
        }
        let h = self
            .disk
            .store
            .as_ref()
            .context("No graph")?
            .history(None)?;
        for (_, x) in h.access.cross.values() {
            if x.target == doc
                && x.task == task
                && !h.access.cross_ended.contains_key(&x.id)
                && clips.is_none_or(|list| list.iter().any(|c| c.block == x.id))
            {
                ensure!(
                    self.saved_endpoint(x.source),
                    "The source has unsaved changes. Save and preview again."
                );
            }
        }
        Ok(())
    }
    // No focus changes or document projection while the native IME owns marked text.
    pub fn emergency_stop(&mut self, op: Op) {
        let Some(owner) = self.disk.store.as_ref() else {
            return;
        };
        self.delegation = None;
        self.board.queued = None;
        let result = if let Op::CrossStop(id) = op {
            owner.stop_cross(id)
        } else {
            self.repository = None;
            owner.lock_access();
            owner.flush_expired()
        };
        self.status = if result.is_ok() {
            "Disabled · Copies already sent cannot be recalled"
        } else {
            "Frozen · Could not save termination. Retry withdrawal."
        }
        .into();
        if let Ok(h) = owner.history(None) {
            self.board.current = Some(h);
        }
    }
}
