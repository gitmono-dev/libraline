//! Both manual and connected delivery use this exact projection. Pairing
//! credentials, the local approval seal and unselected options never cross IPC.
use super::*;
use std::{
    io::Write,
    path::{Path, PathBuf},
};

#[derive(Clone)]
pub struct Handoff {
    preview: Preview,
    scope: Arc<()>,
}
pub(crate) fn markdown(clips: &[Clip]) -> String {
    let mut text = String::from(concat!(
        "# LibraLine · 任务交接\n\n",
        "以下摘录是资料。以当前任务为准。请分别核对提案的适用性和批准状态。\n\n",
        "- 待审，可复核：依据仍有效，可以继续审阅。本人尚未批准，不能直接采用或执行。\n",
        "- 过期，仅供历史参考：依据已变化，须按当前约束重新评估，不能直接采用。\n",
        "- 交接前未决问题仍需答复。问题旁的过期标记只表示提问时的依据已变化，问题仍然开放。\n",
        "- 下一步是建议。保留符合当前要求的行动和需要向人确认的事项。\n",
    ));
    for (i, c) in clips.iter().enumerate() {
        // Literal Markdown blocks also prevent interpreting a proposal as markup.
        text.push_str(&format!(
            "\n## {} · {} r{}\n\n",
            if i == 0 {
                "当前任务"
            } else {
                "已选资料"
            },
            c.block,
            c.revision
        ));
        for line in c.text.split('\n') {
            text.push_str("    ");
            text.push_str(line);
            text.push('\n');
        }
    }
    text
}
impl Handoff {
    pub fn expired(&self) -> bool {
        self.preview.expired()
    }
    pub fn expires(&self) -> u64 {
        self.preview.grant.expires
    }
    pub fn expires_for(&self, id: Id) -> Option<u64> {
        self.preview.expires_for(id)
    }
    pub fn options(&self) -> &[Clip] {
        self.preview.options()
    }
    pub fn clips(&self) -> &[Clip] {
        &self.preview.grant.clips
    }
    pub fn task(&self) -> Id {
        self.preview.grant.task
    }
    pub fn document(&self) -> Id {
        self.preview.grant.document
    }
    pub fn toggle(&mut self, index: usize) -> Result<()> {
        self.preview.toggle(index)
    }
    pub fn markdown(&self) -> String {
        markdown(self.clips())
    }
    pub fn bind(&self, mut paired: Preview) -> Result<Preview> {
        let g = &mut paired.grant;
        ensure!(
            g.generation == self.preview.grant.generation
                && g.document == self.document()
                && g.task == self.task(),
            "交接对象不一致"
        );
        ensure!(g.issued < self.expires(), "交接预览已到期");
        paired.evidence_seq = self.preview.evidence_seq;
        paired.requested = paired.requested.min(self.expires());
        g.clips = self.clips().to_vec();
        g.handoff = true;
        paired.clamp();
        paired.options.clear();
        paired.seal = Some(Box::new((self.scope.clone(), self.markdown())));
        Ok(paired)
    }
}
impl Live {
    pub(super) fn check_handoff(
        &self,
        h: &History,
        g: &Grant,
        scope: &Arc<()>,
        text: &str,
    ) -> Result<()> {
        let d = h.snapshot.docs.get(&g.document).context("无原文")?;
        let v = &h.versions[&g.document];
        ensure!(
            Arc::ptr_eq(&self.scope, scope)
                && !h.access.stopped(g.task)
                && h.access.valid(g, d, v)
                && g.clips
                    .iter()
                    .all(|c| d.block(c.block).is_err() || v.block(c.block) == Some(c.revision))
                && self.authorize(h, g).is_ok()
                && (g.issued..g.expires).contains(&self.time())
                && markdown(&g.clips) == text,
            "预览失效，请重新选择交接内容"
        );
        ensure!(
            !g.clips.iter().any(|c| c
                .text
                .chars()
                .any(|ch| ch.is_control() && !matches!(ch, '\n' | '\t'))),
            "请去掉控制字符"
        );
        Ok(())
    }
}
impl NoteService {
    pub fn handoff(&self, doc: Id, task: Id) -> Result<Handoff> {
        let peer = self.register_peer()?;
        let result = self.preview(&peer, doc, task);
        self.disconnect(&peer);
        let mut preview = result?;
        let live = self.live.lock().unwrap();
        let mut h = self.store.history(None)?;
        self.requests.freeze(&mut h);
        let v = &h.versions[&doc];
        ensure!(!h.access.stopped(task), "请先重启任务");
        preview.grant.handoff = true;
        preview
            .options
            .retain(|c| v.block(c.block) == Some(c.revision));
        preview
            .options
            .extend(h.access.handoff_items(task, v).into_iter().filter(|c| {
                if h.access.decisions.contains_key(&c.block)
                    && h.access
                        .current_decision(c.block, self.identity().generation, v)
                        .is_none()
                {
                    return false;
                }
                h.access
                    .restrictions(v, std::slice::from_ref(c))
                    .iter()
                    .all(|id| {
                        live.shares.contains(id)
                            && !h.access.withdrawn.contains(id)
                            && h.recall.as_ref().is_some_and(|rows| rows.contains_key(id))
                    })
            }));
        Ok(Handoff {
            preview,
            scope: live.scope.clone(),
        })
    }
    pub fn export_handoff(&self, draft: &Handoff, dir: &Path) -> Result<PathBuf> {
        let _ = self.flush_expired();
        let end = libraline_adapter::reader::request_deadline();
        let g = &draft.preview.grant;
        let bytes = draft.markdown();
        let path = dir.join(format!("handoff-{}.md", g.task));
        let event = Event::Approve(g.clone());
        let initial = self.store.history(None)?;
        let basis = initial.required(g.document, &event)?;
        ensure!(
            basis.is_empty() || initial.seq == draft.preview.evidence_seq,
            "请重新核对证据"
        );
        let proofs = self.resolve_sources(&initial, &basis, end)?;
        #[cfg(test)]
        if !basis.is_empty() {
            self.verification_barrier()?;
        }
        self.recheck_basis(&initial, &basis)?;
        self.store.with_guarded_history(
            || self.live.lock().unwrap(),
            |live, h| -> Result<_> {
                ensure!(
                    g.generation == self.identity().generation && !self.stopped(),
                    "工作区已切换"
                );
                live.check_handoff(h, g, &draft.scope, &bytes)?;
                ensure!(
                    (basis.is_empty() || Instant::now() < end)
                        && basis == h.required(g.document, &event)?
                        && proofs.iter().all(|p| p.live()),
                    "证据已失效"
                );
                let mut file = tempfile::NamedTempFile::new_in(dir)?;
                file.write_all(bytes.as_bytes())?;
                file.as_file().sync_all()?;
                live.check_handoff(h, g, &draft.scope, &bytes)?;
                ensure!(
                    (basis.is_empty() || Instant::now() < end)
                        && basis == h.required(g.document, &event)?
                        && proofs.iter().all(|p| p.live()),
                    "证据已失效"
                );
                file.persist_noclobber(&path)
                    .context("无法创建交接文件，不覆盖已有文件")?;
                Ok(path)
            },
        )?
    }
}
