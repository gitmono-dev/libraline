use super::*;
use anyhow::{Context as _, ensure};
use libraline_service::policy::Preview;

#[derive(Clone, Copy)]
pub enum Choice {
    Start,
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
    Convert(Id, Id, u64),
    Locked(Vec<(Id, Id)>),
    Task { preview: Preview, previous: Vec<Id> },
}
impl Desktop {
    pub fn delegate(&mut self, choice: Choice) -> anyhow::Result<()> {
        use Choice::*;
        if matches!(choice, Cancel) {
            self.delegation = None;
            return Ok(());
        }
        if matches!(choice, Lock) {
            self.delegation = None;
            let service = self.disk.store.as_ref().context("没有工作区")?;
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
        if matches!(choice, Start) {
            let peer = service.register_peer()?;
            let preview = service.preview(&peer, d.id, task)?;
            let h = service.history(None)?;
            let previous = h
                .access
                .grants
                .values()
                .filter(|g| g.task == task && !h.access.ended.contains(&g.id))
                .map(|g| g.id)
                .collect();
            self.delegation = Some(Panel::Task { preview, previous });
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
                let Some(Panel::Task { preview, .. }) = self.delegation.take() else {
                    unreachable!()
                };
                let id = service.approve(preview)?;
                self.status = format!("本地委派已记录 · {id} · 未连接外部 Agent");
            }
            _ => unreachable!(),
        }
        Ok(())
    }
}
