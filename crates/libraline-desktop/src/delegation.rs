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
                "跨文档实验未启用 · 请使用 --cross-memory 启动"
            );
            let owner = self.disk.store.as_ref().context("请先保存工作区")?;
            let h = owner.history(None)?;
            let mut items = Vec::new();
            for (id, (seq, x)) in &h.access.cross {
                let end = h.access.cross_ended.get(id);
                let at = end.map(|n| owner.history(Some(*n))).transpose()?;
                let event = at.as_ref().unwrap_or(&h);
                let reason = if x.generation != owner.identity().generation {
                    "旧世代 · 不交付"
                } else if event
                    .access
                    .cross
                    .values()
                    .any(|(_, next)| next.previous == Some(*id))
                {
                    "已被替代"
                } else if event.versions[&x.target].block(x.task) != Some(x.revision)
                    || event.access.stopped(x.task)
                {
                    "目标已变更或停止"
                } else if event
                    .access
                    .current_decision(x.decision, x.generation, &event.versions[&x.source])
                    .is_none_or(|d| d.version != x.version)
                {
                    "来源、依赖或决定已变更"
                } else if end.is_some() {
                    "已终止 · 撤回、过期、锁定或重启"
                } else if h.access.frozen.contains(id) {
                    "已冻结 · 核对索引或重试撤回"
                } else {
                    "仅供目标任务再次勾选"
                };
                items.push((
                    *seq,
                    (
                        *id,
                        end.is_none(),
                        format!(
                            "{reason} · 截止 {}\n{} {} · 决定 {} v{} → {} {} · 任务 {} r{}\n{}",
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
            self.delegation = None;
            let service = self.disk.store.as_ref().context("没有工作区")?;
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
            self.status = "连接均已停用。请核对历史委派，撤销后再重新授权".into();
            return Ok(());
        }
        if let End(id) = choice {
            self.disk
                .store
                .as_ref()
                .context("没有工作区")?
                .revoke(id)
                .context("连接已停用，请核对撤权是否保存")?;
            self.delegation = None;
            self.status = "已撤销".into();
            return Ok(());
        }
        ensure!(
            !self.disk.choosing
                && self.disk.pending.is_empty()
                && self.tabs.iter().flatten().all(|p| !p.marked),
            "请完成输入或等待保存"
        );
        let view = self.active().id;
        let s = self.workspace.session(view)?;
        let d = s.doc();
        let task = s.view(view)?.selection.context("请定位任务")?.focus.block;
        let b = d.block(task)?;
        ensure!(
            !matches!(b.content.style, libraline_core::Style::Code { .. }),
            "代码块不能委派"
        );
        if matches!(choice, Start) {
            self.delegation = None;
            if b.content.kind == Kind::Paragraph {
                self.delegation = Some(Panel::Convert(d.id, task, d.revision));
                return Ok(());
            }
        }
        if matches!(choice, Convert) {
            ensure!(
                matches!(self.delegation,Some(Panel::Convert(doc,id,r)) if doc==d.id && id==task && r==d.revision)
                    && b.content.kind == Kind::Paragraph,
                "段落已变化"
            );
            self.workspace.edit(
                view,
                d.revision,
                vec![Edit::SetKind(task, Kind::Task { done: false })],
            )?;
            self.delegation = None;
            self.status = "已转为任务。请按 ⌘S 保存后再委派".into();
            return Ok(());
        }
        ensure!(!s.dirty(), "请先保存当前文档");
        let service = self.disk.store.as_ref().context("请先保存")?;
        ensure!(self.disk.uncertain.is_empty(), "请先查证保存结果");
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
                "请定位原任务"
            );
            match choice {
                Toggle(index) if pair.is_none() => draft.toggle(index)?,
                Write if pair.is_none() => *write = !*write,
                Connect => *pair = Some(Pairing::start(service)?),
                Refresh => {}
                Approve => {
                    let p = pair.take().context("请先连接")?;
                    let mut preview = draft.bind(p.preview(d.id, task)?)?;
                    if *write {
                        preview.toggle_write()
                    }
                    let id = p.approve(preview)?;
                    self.delegation = None;
                    self.status = format!("已按预览交接 · {id}");
                }
                _ => anyhow::bail!("请重新预览"),
            }
            return Ok(());
        }
        if matches!(choice, Connect) {
            ensure!(
                matches!(b.content.kind, Kind::Task { done: false }),
                "请定位未完成任务"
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
                    anyhow::bail!("请重新连接")
                };
                ensure!(doc == d.id && id == task, "目标已切换");
                (p.preview(doc, id)?, Some(p))
            } else {
                let peer = service.register_peer()?;
                (service.preview(&peer, d.id, task)?, None)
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
            anyhow::bail!("请重新预览")
        };
        ensure!(
            preview.grant().document == d.id && preview.grant().task == task,
            "请选择原任务"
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
                    self.status = format!("已批准连接 · {id} · /锁定协作 可断开");
                } else {
                    let id = service.approve(preview)?;
                    self.status = format!("本地委派已记录 · {id} · 未连接外部 Agent");
                }
            }
            _ => anyhow::bail!("请重新打开委派预览"),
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
        .unwrap_or_else(|| "时间不可用".into())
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
        ensure!(self.saved_endpoint(doc), "请先保存目标文档");
        if !self.experimental {
            return Ok(());
        }
        let h = self
            .disk
            .store
            .as_ref()
            .context("没有工作区")?
            .history(None)?;
        for (_, x) in h.access.cross.values() {
            if x.target == doc
                && x.task == task
                && !h.access.cross_ended.contains_key(&x.id)
                && clips.is_none_or(|list| list.iter().any(|c| c.block == x.id))
            {
                ensure!(
                    self.saved_endpoint(x.source),
                    "来源有未保存修改，请保存后重新预览"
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
            "已停用 · 发出的副本无法收回"
        } else {
            "已冻结 · 终止记录未保存，请重试撤回"
        }
        .into();
        if let Ok(h) = owner.history(None) {
            self.board.current = Some(h);
        }
    }
}
