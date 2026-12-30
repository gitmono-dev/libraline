use super::*;
use anyhow::{Context as _, Result as Fallible, ensure};
use libraline_store::{Receipt, Request, Store};
use std::{collections::BTreeMap, path::PathBuf};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Intent {
    Open,
    Create,
    Quit,
    FirstSave,
}
#[derive(Default)]
pub struct Disk {
    pub store: Option<Store>,
    pub path: PathBuf,
    pub pending: BTreeMap<Id, Id>,
    pub uncertain: std::collections::BTreeSet<Id>,
    pub confirm: Option<Intent>,
    pub choosing: bool,
}
impl Desktop {
    fn revisions(&self) -> Vec<(Id, u64)> {
        self.workspace
            .documents()
            .map(|d| (d.id, d.revision))
            .collect()
    }
    fn blocked(&self) -> bool {
        self.field.is_some()
            || self.tabs.iter().flatten().any(|p| p.marked)
            || self.disk.choosing
            || !self.disk.pending.is_empty()
    }
    fn dirty_tab(&self) -> Option<usize> {
        self.tabs
            .iter()
            .position(|tab| self.workspace.session(tab[0].id).unwrap().dirty())
    }
    fn pristine(&self) -> bool {
        self.disk.store.is_none()
            && self.tabs.len() == 1
            && self.workspace.session(self.active().id).is_ok_and(|s| {
                s.doc().revision == 1
                    && s.doc().blocks.len() == 1
                    && s.doc().blocks[0].content == Content::default()
            })
    }
    pub fn request_exit(&mut self, w: &mut Window, cx: &mut Context<Self>) -> bool {
        if !self.blocked() && (self.dirty_tab().is_none() || self.pristine()) {
            return true;
        }
        self.intent(Intent::Quit, false, w, cx);
        cx.notify();
        false
    }
    pub fn intent(
        &mut self,
        action: Intent,
        discard: bool,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.blocked() {
            self.status = "请先完成输入、选择或在途保存".into();
            return;
        }
        if action != Intent::FirstSave && !discard && self.dirty_tab().is_some() && !self.pristine()
        {
            self.disk.confirm = Some(action);
            self.status = "工作区有未保存的文档".into();
            return;
        }
        self.disk.confirm = None;
        if action == Intent::Quit {
            cx.quit();
            return;
        }
        self.disk.choosing = true;
        let before = self.revisions();
        let original_tab = self.tab;
        let choice = cx.prompt_for_paths(gpui_kit::PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some(
                if action == Intent::Open {
                    "打开工作区目录"
                } else {
                    "在此目录新建工作区"
                }
                .into(),
            ),
        });
        cx.spawn_in(w, async move |weak, cx| {
            let Some(path) = choice
                .await
                .ok()
                .and_then(|r| r.ok())
                .flatten()
                .and_then(|p| p.into_iter().next())
            else {
                let _ = weak.update(cx, |h, cx| {
                    h.disk.choosing = false;
                    cx.notify()
                });
                return;
            };
            let result = cx
                .background_executor()
                .spawn(async move {
                    let store = if action == Intent::Open {
                        Store::open(&path)
                    } else {
                        Store::create(&path)
                    }?;
                    Ok::<_, anyhow::Error>((path, store))
                })
                .await;
            let _ = weak.update_in(cx, |h, w, cx| {
                h.disk.choosing = false;
                if h.blocked() || h.revisions() != before || original_tab != h.tab {
                    h.status = "编辑期间取消切换，当前文档已保留".into();
                } else {
                    let result = result.and_then(|(path, store)| {
                        if action == Intent::FirstSave {
                            h.disk.path = path;
                            h.disk.store = Some(store);
                            h.save_active(w, cx)
                        } else {
                            h.attach(path, store, w, cx)
                        }
                    });
                    if let Err(e) = result {
                        h.status = format!("工作区操作失败 · {e:#}")
                    }
                }
                h.sync(cx);
                h.focus(w, cx)
            });
        })
        .detach()
    }
    pub fn attach(
        &mut self,
        path: PathBuf,
        store: Store,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Fallible<()> {
        ensure!(!self.blocked(), "仍有未完成的操作");
        let snapshot = store.snapshot()?;
        let workspace = snapshot.hydrate()?;
        let mut assets = Assets::default();
        for bytes in snapshot.images.into_values() {
            assets.insert(Raster::decode(bytes).context("图片损坏")?);
        }
        let ids: Vec<_> = workspace.documents().map(|d| d.id).collect();
        // Allocate the first empty draft before replacing the current workspace.
        let mut workspace = workspace;
        if ids.is_empty() {
            let doc = workspace.create("未命名 1")?;
            let v = workspace.open(doc)?;
            workspace.edit(
                v,
                0,
                vec![Edit::Insert(Slot::default(), Content::default())],
            )?;
            self.workspace = workspace;
            self.assets = Rc::new(RefCell::new(assets));
            let p = self.pane(doc, w, cx)?;
            self.workspace.close(v, libraline_core::Close::IfClean)?;
            self.tabs = vec![vec![p]];
        } else {
            self.workspace = workspace;
            self.assets = Rc::new(RefCell::new(assets));
            self.tabs = ids
                .into_iter()
                .map(|id| self.pane(id, w, cx).map(|p| vec![p]))
                .collect::<Result<Vec<_>>>()?;
        }
        self.tab = 0;
        self.side = 0;
        self.clipboard = None;
        self.menu = None;
        self.returns.clear();
        self.prune = false;
        self.disk = Disk {
            store: Some(store),
            path,
            ..Default::default()
        };
        self.status = "工作区已打开".into();
        self.sync(cx);
        self.focus(w, cx);
        Ok(())
    }
    pub fn save_dirty(&mut self, w: &mut Window, cx: &mut Context<Self>) -> Fallible<()> {
        self.disk.confirm = None;
        if let Some(i) = self.dirty_tab() {
            self.tab = i;
            self.side = 0;
            self.sync(cx);
            self.save_active(w, cx)?;
        }
        Ok(())
    }
    pub fn save_active(&mut self, w: &mut Window, cx: &mut Context<Self>) -> Fallible<()> {
        ensure!(
            !self.disk.choosing
                && self.field.is_none()
                && !self.tabs[self.tab].iter().any(|p| p.marked),
            "请先完成当前输入"
        );
        let Some(store) = &self.disk.store else {
            self.intent(Intent::FirstSave, false, w, cx);
            return Ok(());
        };
        let session = self.workspace.session(self.active().id)?;
        let d = session.doc();
        let doc = d.id;
        if self.disk.pending.contains_key(&doc) {
            self.status = "已在保存，未重复提交".into();
            return Ok(());
        }
        if !session.dirty() {
            self.status = "已保存".into();
            return Ok(());
        }
        let base = session.saved_revision();
        let mut q = Request::from_session(store.identity(), session)?;
        let images = self.assets.borrow();
        for span in d.blocks.iter().flat_map(|b| &b.content.body.0) {
            if let libraline_core::Span::Image { asset, .. } = span
                && !asset.is_empty()
                && !q.images.contains_key(asset)
            {
                q.images.insert(
                    asset.clone(),
                    images.images.get(asset).context("缺少图片")?.bytes.clone(),
                );
            }
        }
        let request = q.id;
        let ticket = store.submit(q)?;
        self.disk.pending.insert(doc, request);
        self.disk.confirm = None;
        self.status = "保存中…".into();
        cx.spawn(async move |weak, cx| {
            loop {
                let done = weak.update(cx, |h, cx| {
                    if h.disk.pending.get(&doc) != Some(&request) {
                        return true;
                    }
                    if let Some(outcome) = ticket.poll(h.disk.store.as_ref().unwrap()) {
                        h.disk.uncertain.remove(&doc);
                        h.finished(doc, request, base, outcome);
                        cx.notify();
                        return true;
                    }
                    if ticket.overdue() && h.disk.uncertain.insert(doc) {
                        h.status = format!("结果待确认 · {request} · 已保留草稿");
                        cx.notify();
                    }
                    false
                });
                if done.unwrap_or(true) {
                    break;
                }
                cx.background_executor()
                    .timer(std::time::Duration::from_millis(if ticket.overdue() {
                        200
                    } else {
                        16
                    }))
                    .await;
            }
        })
        .detach();
        Ok(())
    }
    fn finished(&mut self, doc: Id, request: Id, base: Option<u64>, result: Fallible<Receipt>) {
        if self.disk.pending.get(&doc) != Some(&request) {
            return;
        }
        self.disk.pending.remove(&doc);
        let name = self
            .workspace
            .documents()
            .find(|d| d.id == doc)
            .map(|d| d.title.clone())
            .unwrap_or_default();
        self.status = match result.and_then(|r| {
            ensure!(
                r.id == request
                    && r.doc == doc
                    && Some(r.identity) == self.disk.store.as_ref().map(Store::identity),
                "回执不匹配"
            );
            self.workspace.acknowledge(doc, base, r.revision)?;
            Ok(r.revision)
        }) {
            Ok(rev) => format!("{name} · 已保存 r{rev}"),
            Err(e) => format!("{name} · 保存失败，草稿保留 · {e:#}"),
        }
    }
}
