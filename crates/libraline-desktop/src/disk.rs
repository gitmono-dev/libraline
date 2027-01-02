use super::*;
use anyhow::{Context as _, Result as Fallible, ensure};
use libraline_service::NoteService as Store;
use libraline_store::Receipt;
use std::{collections::BTreeMap, path::PathBuf};

pub(super) const GRAPH_OPENED: &str = "Graph opened · Collaboration is off by default. Use /Lock collaboration to review prior grants.";

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Intent {
    Recent(usize),
    Open,
    Create,
    Quit,
    FirstSave,
}
#[derive(Default)]
pub struct Disk {
    pub(super) publishing: bool,
    pub(super) automatic: Option<Id>,
    placeholder: Option<Id>,
    // Drafts created before the first directory choice have no consent to join
    // the new graph until the user explicitly saves each one.
    unbound: std::collections::BTreeSet<Id>,
    // Use acknowledged names, never the current UI title, to order renames.
    owners: BTreeMap<String, Id>,
    in_flight_names: BTreeMap<Id, String>,
    save_hint: Option<(Id, String)>,
    waiting: BTreeMap<Id, (u64, u8)>,
    drain: Option<(Intent, Vec<(Id, u64)>)>,

    pub store: Option<std::sync::Arc<Store>>,
    pub path: PathBuf,
    pub pending: BTreeMap<Id, Id>,
    // A failed write needs explicit retry. It cannot acknowledge a revision.
    pub failed: std::collections::BTreeSet<Id>,
    pub uncertain: std::collections::BTreeSet<Id>,
    pub confirm: Option<Intent>,
    pub choosing: bool,
}
impl Desktop {
    pub(super) fn save_hint(&mut self, doc: Id, message: String) {
        self.disk.save_hint = Some((doc, message.clone()));
        self.status = message;
    }

    pub(super) fn transient_save_hint(&self) -> bool {
        self.disk.save_hint.as_ref().is_some_and(|(doc, text)| {
            self.disk.pending.contains_key(doc)
                && !self.disk.uncertain.contains(doc)
                && *text == self.status
        })
    }

    pub(super) fn failed_pages(&self) -> Vec<String> {
        if self.disk.failed.is_empty() {
            return Vec::new();
        }
        self.workspace
            .documents()
            .filter(|doc| {
                self.disk.failed.contains(&doc.id) && !self.disk.pending.contains_key(&doc.id)
            })
            .map(|doc| format!("Save failed · Open “{}” and retry with ⌘S", doc.title))
            .collect()
    }

    fn owns_save_hint(&self, doc: Id) -> bool {
        self.disk
            .save_hint
            .as_ref()
            .is_some_and(|(owner, msg)| *owner == doc && self.status == *msg)
    }

    pub(super) fn check_rename(&self, id: Id, title: &str) -> Result<()> {
        let title = title.trim();
        if self
            .workspace
            .documents()
            .any(|d| d.id != id && d.title.trim() == title)
        {
            return Err(Error::Duplicate);
        }
        // Refuse only the edge that would complete a cycle. Both outcomes
        // of an in-flight write must leave a legal serial save order.
        let mut todo = vec![(id, title)];
        let mut seen = std::collections::BTreeSet::new();
        while let Some((from, name)) = todo.pop() {
            for owner in self.disk.owners.get(name).copied().into_iter().chain(
                self.disk
                    .in_flight_names
                    .iter()
                    .filter(|(_, n)| n.as_str() == name)
                    .map(|(k, _)| *k),
            ) {
                if owner == from {
                    continue;
                }
                if owner == id {
                    return Err(Error::Duplicate);
                }
                if seen.insert(owner)
                    && let Some(doc) = self.workspace.documents().find(|d| d.id == owner)
                {
                    todo.push((owner, doc.title.trim()));
                }
            }
        }
        Ok(())
    }
    pub(super) fn needs_binding(&self, id: Id) -> bool {
        self.disk.unbound.contains(&id)
    }
    // The initial blank pane is a navigation aid.
    pub(super) fn unsaved(&self, view: ViewId) -> bool {
        self.workspace.session(view).is_ok_and(|s| {
            s.dirty() && !(Some(s.doc().id) == self.disk.placeholder && s.doc().revision == 1)
        })
    }
    pub(super) fn start_autosave(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.autosave = true;
        cx.observe_window_activation(w, |h, w, c| {
            if !w.is_window_active() {
                h.finish_title(w, c);
                h.autosave_tick(true, w, c);
            }
        })
        .detach();
        cx.spawn_in(w, async move |weak, c| {
            loop {
                c.background_executor()
                    .timer(std::time::Duration::from_millis(300))
                    .await;
                if weak
                    .update_in(c, |h, w, c| h.autosave_tick(false, w, c))
                    .is_err()
                {
                    break;
                }
            }
        })
        .detach();
    }
    pub(super) fn autosave_tick(&mut self, flush: bool, w: &mut Window, cx: &mut Context<Self>) {
        if self.disk.store.is_none()
            || self.disk.choosing
            || self.disk.confirm.is_some()
            || self.disk.publishing
        {
            return;
        }
        if let Some((_, before)) = &self.disk.drain
            && (self.field.is_some()
                || self.daily.composing
                || self.tabs.iter().flatten().any(|p| p.marked)
                || *before != self.revisions())
        {
            self.disk.drain = None;
        }
        if !self.disk.pending.is_empty() {
            return;
        }
        let mut next = None;
        let mut dirty = false;
        for tab in &self.tabs {
            let view = tab[0].id;
            let Ok(session) = self.workspace.session(view) else {
                continue;
            };
            let d = session.doc();
            if !self.unsaved(view) {
                self.disk.waiting.remove(&d.id);
                continue;
            }
            dirty = true;
            if self.disk.unbound.contains(&d.id)
                || self
                    .disk
                    .owners
                    .get(d.title.trim())
                    .is_some_and(|owner| *owner != d.id)
                || self.disk.store.as_ref().is_some_and(|s| s.stopped())
                || self.disk.failed.contains(&d.id)
                || self.disk.uncertain.contains(&d.id)
                || tab.iter().any(|p| p.marked)
                || (self.daily.bound == Some(d.id) && (self.daily.composing || self.daily.retained))
            {
                continue;
            }
            // Wait for a quiet interval, with a bounded delay for continuous typing.
            let (prev, age) = self.disk.waiting.entry(d.id).or_insert((d.revision, 0));
            let ready = flush
                || self.disk.drain.is_some()
                || *age >= 8
                || (*age > 0 && *prev == d.revision);
            *prev = d.revision;
            *age = age.saturating_add(1);
            if ready && next.is_none_or(|(_, _, old)| old < *age) {
                next = Some((view, d.id, *age));
            }
        }
        if let Some((view, doc, _)) = next {
            self.disk.waiting.remove(&doc);
            if let Err(e) = self.submit_page(view, true, cx) {
                self.disk.failed.insert(doc);
                self.status = format!(
                    "Autosave failed. Draft retained. Retry with ⌘S · {}",
                    locale::diagnostic(e)
                );
            }
            cx.notify();
        } else if let Some((action, _)) = self.disk.drain.take() {
            if dirty {
                self.disk.confirm = Some(action);
                cx.notify();
            } else {
                self.intent(action, false, w, cx);
            }
        }
    }
    fn revisions(&self) -> Vec<(Id, u64)> {
        self.workspace
            .documents()
            .map(|d| (d.id, d.revision))
            .collect()
    }
    fn blocked(&self) -> bool {
        self.daily.composing
            || self.daily.retained
            || self.field.is_some()
            || self.tabs.iter().flatten().any(|p| p.marked)
            || self.disk.choosing
            || !self.disk.pending.is_empty()
    }
    fn dirty_tab(&self) -> Option<usize> {
        self.tabs.iter().position(|tab| self.unsaved(tab[0].id))
    }
    pub(super) fn pristine(&self) -> bool {
        self.tabs.len() == 1
            && self.workspace.session(self.active().id).is_ok_and(|s| {
                s.saved_revision().is_none()
                    && matches!(s.doc().title.as_str(), "未命名 1" | "Untitled 1")
                    && s.doc().revision == 1
                    && s.doc().blocks.len() == 1
                    && s.doc().blocks[0].content == Content::default()
            })
    }
    pub(super) fn shutdown_connections(&mut self) {
        self.chat = Default::default();
        self.repository = None;
        self.delegation = None;
        if let Some(owner) = &self.disk.store {
            owner.lock_access();
        }
    }
    // Searching graphs and viewing an unchanged name have no edits to protect.
    // A pending rename or IME composition must still be resolved explicitly.
    fn dismiss_transient_ui_for_exit(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.finish_title(w, cx);
        if self.daily.more.take().is_some() {
            self.focus(w, cx);
        }
        let Some(f) = &self.field else { return };
        if f.switcher.is_none() && f.overview.is_none() && !f.settings {
            return;
        }
        if f.view
            .update(cx, |v, c| v.marked_text_range(w, c))
            .is_some()
        {
            return;
        }
        if f.settings && self.disk.store.is_some() {
            let blocks = f.view.read(cx).document().blocks();
            if blocks.len() != 1 || text(&blocks[0]) != self.prefs.name {
                return;
            }
        }
        self.field = None;
        self.focus(w, cx);
    }
    pub fn request_exit(&mut self, w: &mut Window, cx: &mut Context<Self>) -> bool {
        self.dismiss_transient_ui_for_exit(w, cx);
        if !self.blocked() && (self.dirty_tab().is_none() || self.pristine()) {
            self.shutdown_connections();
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
        // A repeat shortcut while a confirmation is visible must not arm
        // another deferred transition behind the modal.
        self.disk.drain = None;
        if !discard && self.disk.confirm.is_some() {
            return;
        }
        if action == Intent::Quit {
            self.dismiss_transient_ui_for_exit(w, cx);
        }
        if self.autosave
            && self.disk.store.is_some()
            && !discard
            && action != Intent::FirstSave
            && !self.disk.choosing
            && !self.disk.publishing
            && self.field.is_none()
            && !self.daily.composing
            && !self.daily.retained
            && !self.tabs.iter().flatten().any(|p| p.marked)
            && (!self.disk.pending.is_empty() || self.dirty_tab().is_some())
        {
            self.disk.drain = Some((action, self.revisions()));
            self.autosave_tick(true, w, cx);
            return;
        }
        if self.blocked() {
            self.status = if self.field.as_ref().is_some_and(|f| f.settings) {
                "Press Enter to save settings or Esc to cancel before quitting".into()
            } else {
                "Finish typing, choosing or saving first".into()
            };
            return;
        }
        if action != Intent::FirstSave && !discard && self.dirty_tab().is_some() && !self.pristine()
        {
            self.disk.confirm = Some(action);
            self.status = "The graph contains unsaved pages".into();
            return;
        }
        self.disk.confirm = None;
        if action == Intent::Quit {
            self.shutdown_connections();
            cx.quit();
            return;
        }
        self.disk.choosing = true;
        let before = self.revisions();
        let original_tab = self.tab;
        let evidence = self.repo_evidence;
        let recent = if let Intent::Recent(index) = action {
            let Some((path, _)) = self.recents.entries.get(index) else {
                self.disk.choosing = false;
                return;
            };
            Some(path.clone())
        } else {
            None
        };
        let choice = recent.is_none().then(|| {
            cx.prompt_for_paths(gpui_kit::PathPromptOptions {
                files: false,
                directories: true,
                multiple: false,
                prompt: Some(
                    if action == Intent::Open {
                        "Open graph folder"
                    } else if evidence {
                        "Create a v4 experimental graph here. Earlier versions cannot open it."
                    } else {
                        "Create a graph in this folder"
                    }
                    .into(),
                ),
            })
        });
        cx.spawn_in(w, async move |weak, cx| {
            let path = if let Some(choice) = choice {
                choice
                    .await
                    .ok()
                    .and_then(|r| r.ok())
                    .flatten()
                    .and_then(|p| p.into_iter().next())
            } else {
                recent
            };
            let Some(path) = path else {
                let _ = weak.update(cx, |h, cx| {
                    h.disk.choosing = false;
                    cx.notify()
                });
                return;
            };
            let result = cx
                .background_executor()
                .spawn(async move {
                    let store = if matches!(action, Intent::Open | Intent::Recent(_)) {
                        Store::open_for(&path, evidence)
                    } else {
                        Store::create_for(&path, evidence)
                    }?;
                    Ok::<_, anyhow::Error>((path, store))
                })
                .await;
            let _ = weak.update_in(cx, |h, w, cx| {
                h.disk.choosing = false;
                if h.blocked() || h.revisions() != before || original_tab != h.tab {
                    h.status = "Switch canceled during editing. Your page was retained.".into();
                } else {
                    let result = result.and_then(|(path, store)| {
                        if action == Intent::FirstSave {
                            h.prefs = home::Preferences::load(&path);
                            h.recents.remember(&path, &h.prefs.name);
                            let current = h.workspace.session(h.active().id)?.doc().id;
                            h.disk.unbound = h
                                .workspace
                                .documents()
                                .map(|d| d.id)
                                .filter(|id| *id != current)
                                .collect();
                            h.disk.path = path;
                            h.disk.store = Some(store.into());
                            h.watch_collaboration(cx);
                            h.save_active(w, cx)
                        } else {
                            h.attach(path, store, w, cx)
                        }
                    });
                    if result.is_err() {
                        h.status = if matches!(action, Intent::Create | Intent::FirstSave) {
                            "Could not create the graph. Choose a writable empty folder or use Open Graph for an existing graph."
                        } else {
                            "Could not open the graph. Check the folder, permissions and database version."
                        }.into();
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
        ensure!(!self.blocked(), "Some operations are still pending");
        let snapshot = store.snapshot()?;
        let owners = snapshot
            .docs
            .values()
            .map(|d| (d.title.trim().to_owned(), d.id))
            .collect();
        let workspace = snapshot.hydrate()?;
        let mut assets = Assets::default();
        for bytes in snapshot.images.into_values() {
            assets.insert(Raster::decode(bytes).context("Damaged image")?);
        }
        // Daily Notes can paint other days before they ever become the active editor.
        let graph =
            std::cell::LazyCell::new(|| libraline_core::graph::Graph::new(workspace.documents()));
        for span in workspace
            .documents()
            .flat_map(|d| &d.blocks)
            .flat_map(|b| &b.content.body.0)
        {
            if let Some(t) = libraline_core::graph::Target::of(span) {
                assets
                    .labels
                    .entry((t, span.label().to_owned()))
                    .or_insert_with(|| graph.label(t, span.label()));
            }
        }
        let ids: Vec<_> = workspace.documents().map(|d| d.id).collect();
        // Allocate the first empty draft before replacing the current workspace.
        let mut workspace = workspace;
        let mut placeholder = None;
        if ids.is_empty() {
            let doc = workspace.create("Untitled 1")?;
            placeholder = Some(doc);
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
        self.pair = None;
        self.returns.clear();
        self.prune = false;
        self.shutdown_connections();
        self.prefs = home::Preferences::load(&path);
        self.recents.remember(&path, &self.prefs.name);
        self.disk = Disk {
            store: Some(store.into()),
            placeholder,
            owners,
            path,
            ..Default::default()
        };
        self.watch_collaboration(cx);
        #[cfg(target_os = "macos")]
        {
            self.replay = None;
            self.measurement = None;
        }
        self.daily.switched();
        self.calendar.switched();
        self.status = GRAPH_OPENED.into();
        if self.daily.enabled && self.open_diary(w, cx).is_err() {
            self.status = "Daily Notes unavailable. Retry from All Pages.".into();
        }
        self.sync(cx);
        self.focus(w, cx);
        Ok(())
    }
    fn reconnect(&mut self, w: &mut Window, cx: &mut Context<Self>) -> Fallible<()> {
        ensure!(
            self.disk.pending.is_empty(),
            "Wait for the pending save before retrying"
        );
        let selected = self.workspace.session(self.active().id)?.doc();
        let target = (selected.id, selected.revision);
        let mut store = self.disk.store.take().context("No graph open")?;
        self.disk.choosing = true;
        self.status = "Reconnecting and checking save receipts".into();
        cx.spawn_in(w, async move |weak, cx| {
            let (store, result) = cx
                .background_executor()
                .spawn(async move {
                    let result = std::sync::Arc::get_mut(&mut store)
                        .context("Graph in use. Try again later.")
                        .and_then(Store::recover);
                    (store, result)
                })
                .await;
            let _ = weak.update_in(cx, |h, w, cx| {
                h.disk.store = Some(store);
                h.disk.choosing = false;
                let retry = result.and_then(|receipt| {
                    if let Some((base, r)) = receipt {
                        // The previous poll may already have seen this receipt.
                        let saved = h
                            .tabs
                            .iter()
                            .filter_map(|t| h.workspace.session(t[0].id).ok())
                            .find(|s| s.doc().id == r.doc)
                            .context("Original page not found")?
                            .saved_revision();
                        if saved != Some(r.revision) {
                            h.workspace.acknowledge(r.doc, base, r.revision)?;
                        }
                        let snapshot = h
                            .disk
                            .store
                            .as_ref()
                            .context("Graph disconnected")?
                            .snapshot()?;
                        h.disk.owners = snapshot
                            .docs
                            .values()
                            .map(|d| (d.title.trim().to_owned(), d.id))
                            .collect();
                        h.disk.failed.remove(&r.doc);
                    }
                    let current = h.workspace.session(h.active().id)?.doc();
                    ensure!(
                        (current.id, current.revision) == target,
                        "Page switched or changed during reconnection. Save again."
                    );
                    h.save_active(w, cx)
                });
                if let Err(e) = retry {
                    h.status = format!("Draft retained · {}", locale::diagnostic(e));
                }
                cx.notify();
            });
        })
        .detach();
        Ok(())
    }
    pub fn save_active(&mut self, w: &mut Window, cx: &mut Context<Self>) -> Fallible<()> {
        ensure!(
            !self.disk.choosing
                && self.field.is_none()
                && !self.tabs[self.tab].iter().any(|p| p.marked),
            "Finish composing first"
        );
        let Some(store) = &self.disk.store else {
            self.intent(Intent::FirstSave, false, w, cx);
            return Ok(());
        };
        if store.stopped() {
            return self.reconnect(w, cx);
        }
        let session = self.workspace.session(self.active().id)?;
        let d = session.doc();
        let doc = d.id;
        if self.disk.pending.contains_key(&doc) {
            self.save_hint(doc, "Save already in progress".into());
            return Ok(());
        }
        if !session.dirty() {
            self.disk.failed.remove(&doc);
            self.status.clear();
            return Ok(());
        }
        ensure!(
            self.disk
                .owners
                .get(d.title.trim())
                .is_none_or(|owner| *owner == doc),
            "Save the page using this title first, or choose another title"
        );
        ensure!(
            !self
                .disk
                .in_flight_names
                .iter()
                .any(|(owner, name)| *owner != doc && name == d.title.trim()),
            "This title is being saved. Try again later."
        );
        self.disk.unbound.remove(&doc);
        let result = self.submit_page(self.active().id, false, cx);
        if result.is_err() {
            self.disk.failed.insert(doc);
        }
        result
    }
    fn submit_page(
        &mut self,
        view: ViewId,
        automatic: bool,
        cx: &mut Context<Self>,
    ) -> Fallible<()> {
        let store = self.disk.store.as_ref().context("Graph disconnected")?;
        let session = self.workspace.session(view)?;
        let d = session.doc();
        let doc = d.id;
        let base = session.saved_revision();
        let mut q = store.prepare(session, Default::default())?;
        let images = self.assets.borrow();
        for span in d.blocks.iter().flat_map(|b| &b.content.body.0) {
            if let libraline_core::Span::Image { asset, .. } = span
                && !asset.is_empty()
                && !q.images.contains_key(asset)
            {
                q.images.insert(
                    asset.clone(),
                    images
                        .images
                        .get(asset)
                        .context("Missing image")?
                        .bytes
                        .clone(),
                );
            }
        }
        let request = q.id;
        drop(images);
        let submitted_title = d.title.trim().to_owned();
        let submitted_revision = d.revision;
        let mut ticket = store.submit(q)?;
        let store = store.clone();
        self.disk
            .in_flight_names
            .insert(doc, submitted_title.clone());
        self.disk.pending.insert(doc, request);
        self.disk.confirm = None;
        if automatic {
            self.disk.automatic = Some(doc);
        } else {
            self.save_hint(doc, "Saving…".into());
        }
        cx.spawn(async move |weak, cx| {
            loop {
                // Confirmation can read redb and hash a large image payload.
                // Keep both operations off the window thread.
                let reader = store.clone();
                let (returned, outcome) = cx
                    .background_executor()
                    .spawn(async move {
                        let outcome = reader.poll(&ticket);
                        (ticket, outcome)
                    })
                    .await;
                ticket = returned;
                let done = weak.update(cx, |h, cx| {
                    if h.disk.pending.get(&doc) != Some(&request) {
                        return true;
                    }
                    if let Some(outcome) = outcome {
                        h.disk.uncertain.remove(&doc);
                        h.finished(doc, request, base, submitted_revision, outcome);
                        if !h.disk.failed.contains(&doc) {
                            h.disk.owners.retain(|_, owner| *owner != doc);
                            h.disk.owners.insert(submitted_title.clone(), doc);
                        }
                        if h.calendar.visible && h.refresh_agenda().is_err() {
                            h.board.current = None;
                            h.board.queued = None;
                            h.status
                                .push_str(" · Calendar refresh failed. Reopen to check.");
                        }
                        if h.board.memory == Some(doc) && h.memory(doc, None).is_err() {
                            h.board.memory = None;
                        }
                        if let Some((d, t)) = h.board.task
                            && doc == d
                            && h.open_board(d, t).is_err()
                        {
                            h.board.task = None;
                        }
                        cx.notify();
                        return true;
                    }
                    if ticket.overdue() && h.disk.uncertain.insert(doc) {
                        // An automatic write may outlive the UI that started it.
                        // Keep intervening feedback (e.g. Settings validation).
                        if h.owns_save_hint(doc) || h.status.is_empty() {
                            h.save_hint(
                                doc,
                                format!("Pending confirmation · {request} · Draft retained"),
                            );
                        }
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
    pub(super) fn finished(
        &mut self,
        doc: Id,
        request: Id,
        base: Option<u64>,
        submitted_revision: u64,
        result: Fallible<Receipt>,
    ) {
        if self.disk.pending.get(&doc) != Some(&request) {
            return;
        }
        self.disk.in_flight_names.remove(&doc);
        self.disk.pending.remove(&doc);
        if self.disk.automatic == Some(doc) {
            self.disk.automatic = None;
        }
        let name = self
            .workspace
            .documents()
            .find(|d| d.id == doc)
            .map(|d| d.title.clone())
            .unwrap_or_default();
        let outcome = result.and_then(|r| {
            ensure!(
                r.id == request
                    && r.revision == submitted_revision
                    && r.doc == doc
                    && Some(r.identity) == self.disk.store.as_deref().map(Store::identity),
                "Receipt mismatch"
            );
            self.workspace.acknowledge(doc, base, r.revision)?;
            Ok(r.revision)
        });
        let Err(e) = outcome else {
            self.disk.failed.remove(&doc);
            // The live document may already have a new revision or title.
            // Let the active session's indicator report whether it is clean.
            if self.owns_save_hint(doc) {
                self.disk.save_hint = None;
                self.status.clear();
            }
            return;
        };
        self.disk.failed.insert(doc);
        let message = if self.disk.store.as_ref().is_some_and(|s| s.stopped()) {
            format!(
                "{name} · Write failed. Draft retained. Restore disk space or permissions and retry with ⌘S."
            )
        } else {
            format!(
                "{name} · Save failed. Draft retained · {}",
                locale::diagnostic(e)
            )
        };
        self.save_hint(doc, message);
    }
}

pub(super) fn picker(file: bool, prompt: &'static str) -> gpui_kit::PathPromptOptions {
    gpui_kit::PathPromptOptions {
        files: file,
        directories: !file,
        multiple: false,
        prompt: Some(prompt.into()),
    }
}
impl Desktop {
    pub fn exchange(&mut self, op: Op, w: &mut Window, cx: &mut Context<Self>) {
        if self.blocked() || !self.disk.uncertain.is_empty() {
            self.status = "Finish typing or confirm the save result".into();
            return;
        }
        let store = self.disk.store.clone();
        let session = self.workspace.session(self.active().id).unwrap();
        let id = session.doc().id;
        let prompt = match op {
            Op::UpgradeEvidence if self.repo_evidence => {
                "Choose a phase 3 graph to copy as a v4 evidence graph"
            }
            Op::UpgradeEvidence => {
                self.status = "Start with --repo-evidence".into();
                return;
            }
            Op::Upgrade => "Choose a phase 1 or 2 graph folder. The original will be kept.",
            Op::Restore => "Choose a graph JSON backup",
            Op::Export if store.is_some() && !session.dirty() => {
                "Export the saved page to this folder"
            }
            Op::Backup if store.is_some() && self.dirty_tab().is_none() => {
                "Back up all saved pages and private history, including evidence locations"
            }
            Op::Export => {
                self.status = "Save this page first".into();
                return;
            }
            _ => {
                self.status = "Save all pages first".into();
                return;
            }
        };
        // While choosing, saves and workspace switches are blocked. Later edits
        // stay dirty and never leak into this committed snapshot.
        self.disk.choosing = true;
        let choice = cx.prompt_for_paths(picker(matches!(op, Op::Restore), prompt));
        cx.spawn_in(w, async move |weak, cx| {
            let result: Fallible<Option<PathBuf>> = async {
                let Some(path) = choice.await??.and_then(|v| v.into_iter().next()) else {
                    return Ok(None);
                };
                let dest = if matches!(op, Op::Restore | Op::Upgrade | Op::UpgradeEvidence) {
                    let next = weak.update(cx, |_, cx| {
                        cx.prompt_for_paths(picker(false, "Restore to an empty folder"))
                    })?;
                    let Some(dir) = next.await??.and_then(|v| v.into_iter().next()) else {
                        return Ok(None);
                    };
                    Some(dir)
                } else {
                    None
                };
                cx.background_executor()
                    .spawn(async move {
                        if let Some(dir) = dest {
                            if matches!(op, Op::UpgradeEvidence) {
                                return Store::upgrade_evidence(&path, &dir).map(Some);
                            }
                            if matches!(op, Op::Upgrade) {
                                return Store::upgrade(&path, &dir).map(Some);
                            }
                            return Store::restore_backup(&path, &dir).map(Some);
                        }
                        let store = store.context("No graph open")?;
                        if matches!(op, Op::Export) {
                            store.export_markdown(id, &path)
                        } else {
                            store.backup(&path)
                        }
                        .map(Some)
                    })
                    .await
            }
            .await;
            let _ = weak.update_in(cx, |h, w, cx| {
                h.disk.choosing = false;
                h.status = match result {
                    Ok(None) => "Canceled".into(),
                    Ok(Some(p))
                        if matches!(op, Op::Restore | Op::Upgrade | Op::UpgradeEvidence) =>
                    {
                        format!("Restored. Use ⌘O to open the folder · {}", p.display())
                    }
                    Ok(Some(p)) => format!(
                        "Exported the version saved when the operation began · {}",
                        p.display()
                    ),
                    Err(e) => format!("File operation failed · {}", locale::diagnostic(e)),
                };
                h.focus(w, cx);
                cx.notify()
            });
        })
        .detach()
    }
}

impl Desktop {
    pub fn export_handoff(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.blocked() || !self.disk.uncertain.is_empty() {
            self.status = "Finish typing or saving first".into();
            return;
        }
        let Some(delegation::Panel::Handoff(draft, None, _)) = &self.delegation else {
            return;
        };
        if let Err(e) = self.validate_sources(draft.document(), draft.task(), Some(draft.clips())) {
            self.status = locale::diagnostic(e);
            return;
        }
        let draft = draft.clone();
        self.disk.choosing = true;
        let choice = cx.prompt_for_paths(picker(
            false,
            "Write the previewed handoff here without overwriting files",
        ));
        cx.spawn_in(w,async move|weak,cx|{
            let path=choice.await;
            let _=weak.update(cx,|h,cx|{
                h.disk.choosing=false;
                let result=(||->Fallible<_>{
                    let Some(dir)=path??.and_then(|paths|paths.into_iter().next()) else{return Ok(None)};
                    ensure!(!h.blocked() && h.disk.uncertain.is_empty() &&
                        matches!(&h.delegation,Some(delegation::Panel::Handoff(current,None,_)) if current.markdown()==draft.markdown()),"Handoff canceled or content changed");
                    let session=h.workspace.session(h.active().id)?;
                    ensure!(session.doc().id==draft.document() && !session.dirty(),"Save and preview again");
                    h.validate_sources(draft.document(),draft.task(),Some(draft.clips()))?;
                    h.disk.store.as_ref().context("Graph closed")?.export_handoff(&draft,&dir).map(Some)
                })();
                h.status=match result{Ok(Some(path))=>format!("Exported {} · Copies cannot be recalled",path.display()),Ok(None)=>"Canceled".into(),Err(e)=>format!("Export failed · {}", locale::diagnostic(e))};
                cx.notify();
            });
        }).detach();
    }
}

pub(super) struct Excerpt {
    preview: libraline_core::source::Preview,
    target: Id,
    view: ViewId,
    range: Option<std::ops::Range<usize>>,
    pub comparison: Option<String>,
}

impl Desktop {
    pub(super) fn choose_excerpt(
        &mut self,
        target: Id,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<()> {
        let view = self.active().id;
        let session = self.workspace.session(view)?;
        let revision = session.doc().revision;
        session.doc().block(target)?;
        if !self.repo_evidence
            || self.blocked()
            || session.dirty()
            || !self
                .disk
                .store
                .as_ref()
                .is_some_and(|s| s.schema() == 4 && !s.stopped())
        {
            return Err(Error::Dirty);
        }
        self.disk.choosing = true;
        let choice = cx.prompt_for_paths(picker(true, "Choose a UTF-8 text or Markdown file"));
        cx.spawn_in(w, async move |weak, cx| {
            let selected = choice
                .await
                .ok()
                .and_then(|v| v.ok())
                .flatten()
                .and_then(|v| v.into_iter().next());
            let preview = cx
                .background_executor()
                .spawn(async move { selected.map(|p| libraline_core::source::Preview::read(&p)) })
                .await;
            let _ = weak.update_in(cx, |h, w, cx| {
                h.disk.choosing = false;
                if let Some(Ok(preview)) = preview
                    && h.active().id == view
                    && !h.blocked()
                    && h.workspace
                        .session(view)
                        .is_ok_and(|s| !s.dirty() && s.doc().revision == revision)
                {
                    h.show_field(None, None, "1-1".into(), cx);
                    if let Some(f) = h.field.as_mut() {
                        f.excerpt = Some(Excerpt {
                            preview,
                            target,
                            view,
                            range: None,
                            comparison: None,
                        })
                    }
                    h.focus(w, cx);
                } else {
                    h.status = "Source not imported. Canceled, invalid file or page changed.".into()
                }
                cx.notify();
            });
        })
        .detach();
        Ok(())
    }
    pub(super) fn excerpt_op(&mut self, op: Op, cx: &mut Context<Self>) -> Result<()> {
        if matches!(op, Op::Cancel) {
            self.field = None;
            return Ok(());
        }
        if !matches!(op, Op::Apply | Op::Enter) {
            return Err(Error::Stale);
        }
        let active = self.active().id;
        let f = self.field.as_mut().ok_or(Error::Missing)?;
        let x = f.excerpt.as_mut().ok_or(Error::Missing)?;
        let session = self.workspace.session(active)?;
        let d = session.doc();
        if x.view != active
            || f.revision != d.revision
            || session.dirty()
            || !self.disk.pending.is_empty()
            || self.tabs.iter().flatten().any(|p| p.marked)
        {
            return Err(Error::Stale);
        }
        let value = text(&f.view.read(cx).document().blocks()[0]);
        let (first, last) = value.trim().split_once('-').ok_or(Error::Range)?;
        let range = x.preview.lines(
            first.parse().map_err(|_| Error::Range)?,
            last.parse().map_err(|_| Error::Range)?,
        )?;
        if x.range.as_ref() != Some(&range) {
            let old = &d.block(x.target)?.content;
            let prior = if let Kind::ExcerptV1(meta) = &old.kind {
                format!(
                    "Original excerpt {:02x?}\n{}",
                    meta.file_digest,
                    old.body.plain()
                )
            } else {
                "A source block will be added".into()
            };
            let next = x.preview.selected(range.clone())?;
            x.comparison = Some(format!(
                "{prior}\nNew excerpt · Bytes {}..{} · SHA-256 {:02x?}\n{next}",
                range.start, range.end, x.preview.digest
            ));
            x.range = Some(range);
            return Ok(());
        }
        let x = self
            .field
            .take()
            .and_then(|f| f.excerpt)
            .ok_or(Error::Missing)?;
        let stage = self.workspace.stage_excerpt(
            active,
            d.revision,
            x.target,
            x.preview.confirm(range)?,
        )?;
        let store = self
            .disk
            .store
            .as_ref()
            .filter(|s| s.schema() == 4 && !s.stopped())
            .ok_or(Error::Missing)?;
        let q = store
            .prepare(stage.session(), Default::default())
            .map_err(|_| Error::Dirty)?;
        let request = q.id;
        let doc = d.id;

        let store = store.clone();
        self.disk.publishing = true;
        self.disk.pending.insert(doc, request);
        self.status = "Saving excerpt…".into();
        // submit and confirm can synchronously drain expired grants. Keep
        // the complete operation off both the UI and GPUI test executors.
        let (sender, receiver) = std::sync::mpsc::sync_channel(1);
        if std::thread::Builder::new()
            .name("excerpt-save".into())
            .spawn(move || {
                let result = (|| -> Fallible<Receipt> {
                    let ticket = store.submit(q.clone())?;
                    match ticket.recv_blocking() {
                        Ok(Ok(receipt)) => Ok(receipt),
                        _ => store.confirm(&q)?.context("Not submitted"),
                    }
                })();
                let _ = sender.send(result);
            })
            .is_err()
        {
            self.disk.pending.remove(&doc);
            self.disk.publishing = false;
            return Err(Error::Dirty);
        }
        cx.spawn(async move |weak, cx| {
            let start = std::time::Instant::now();
            let result = loop {
                match receiver.try_recv() {
                    Ok(result) => break result,
                    Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                        break Err(anyhow::anyhow!("Save interrupted"));
                    }
                    Err(std::sync::mpsc::TryRecvError::Empty) => {}
                }
                if start.elapsed().as_secs() >= 5
                    && weak
                        .update(cx, |h, cx| {
                            if h.disk.uncertain.insert(doc) {
                                h.status =
                                    "Editing paused while the excerpt save is pending".into();
                                cx.notify();
                            }
                        })
                        .is_err()
                {
                    return;
                }
                cx.background_executor()
                    .timer(std::time::Duration::from_millis(20))
                    .await;
            };
            let _ = weak.update(cx, |h, cx| {
                if h.disk.pending.get(&doc) != Some(&request) {
                    return;
                }
                h.disk.pending.remove(&doc);
                h.disk.uncertain.remove(&doc);
                h.disk.publishing = false;
                h.status = match result {
                    Ok(r)
                        if r.id == request
                            && r.doc == doc
                            && Some(r.identity) == h.disk.store.as_deref().map(Store::identity) =>
                    {
                        if h.workspace.publish_excerpt(stage, r.revision).is_ok() {
                            "Source excerpt saved"
                        } else {
                            "Saved. Reopen the graph to verify."
                        }
                    }
                    _ => "Excerpt not confirmed. Original retained. Reopen to check.",
                }
                .into();
                h.sync(cx);
            });
        })
        .detach();
        Ok(())
    }
}
