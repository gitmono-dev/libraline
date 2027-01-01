//! Transient owner-only panel. A view never replaces either editor entity.
use super::*;
use anyhow::Result as Read;
use gpui_kit::{
    InteractiveElement, IntoElement, ParentElement, StatefulInteractiveElement, Styled, div, rgb,
};
use libraline_adapter::{
    binding::Bound,
    git, libra,
    tool::{self, Kind as ToolKind, Status as ToolStatus},
};
use libraline_core::{
    Entropy, System,
    access::{EvidenceChange, EvidenceEdit},
    evidence::{Algorithm, Anchor, EvidenceRef, Oid, Origin, Target},
};
use libraline_service::NoteService;
use std::{
    num::NonZeroU64 as N,
    sync::Arc,
    time::{SystemTime, UNIX_EPOCH},
};
#[derive(Clone, Copy)]
pub(super) enum Action {
    Open,
    Close,
    Choose(bool),
    Diagnose(ToolKind, bool),
    Later,
    Review(usize),
    Verify(usize),
    Manual,
    Confirm,
    Detach(usize),
}
fn fresh() -> Result<Id> {
    Ok(Id::encode(System.bytes()?))
}
fn now() -> N {
    N::new(
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis() as u64,
    )
    .unwrap_or(N::MIN)
}
fn preview(text: &[u8]) -> String {
    let bytes = &text[..text.len().min(4096)];
    let mut s = match std::str::from_utf8(bytes) {
        Ok(value) => value
            .chars()
            .map(|c| match c {
                '\0' => " · ".into(),
                '\n' => "\n".into(),
                '\\' => "\\\\".into(),
                c if c.is_control()
                    || matches!(c,'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}') =>
                {
                    c.escape_default().to_string()
                }
                c => c.to_string(),
            })
            .collect(),
        Err(_) => format!("Raw bytes · {}", bytes.escape_ascii()),
    };
    if text.len() > 4096 {
        s.push_str("… (truncated)");
    }
    s
}
pub(super) fn git_status(bytes: &[u8]) -> Read<String> {
    if bytes.is_empty() {
        return Ok("No changes found".into());
    }
    let mut lines = Vec::new();
    let records = bytes
        .strip_suffix(&[0])
        .ok_or_else(|| anyhow::anyhow!("Incomplete status"))?;
    for record in records.split(|x| *x == 0) {
        if lines.len() >= 100 {
            lines.push("… (first 100 items)".into());
            break;
        }
        let (kind, path) = if let Some(path) = record.strip_prefix(b"? ") {
            ("Untracked".to_owned(), path)
        } else {
            let (n, conflict) = match record.first() {
                Some(b'1') => (9, false),
                Some(b'u') => (11, true),
                _ => anyhow::bail!("Unknown status"),
            };
            let parts = record.splitn(n, |b| *b == b' ').collect::<Vec<_>>();
            anyhow::ensure!(parts.len() == n && parts[1].len() == 2, "Unknown status");
            let xy = parts[1];
            let label = if conflict {
                "Conflict"
            } else {
                match (xy[0] == b'.', xy[1] == b'.') {
                    (true, false) => "Unstaged",
                    (false, true) => "Staged",
                    (false, false) => "Staged and unstaged",
                    _ => "Other changes",
                }
            };
            (format!("{label} {}", xy.escape_ascii()), parts[n - 1])
        };
        anyhow::ensure!(!path.is_empty(), "No path");
        lines.push(format!("{kind} · {}", preview(path).replace('\n', "\\n")));
    }
    Ok(lines.join("\n"))
}
fn label(r: &EvidenceRef) -> String {
    let EvidenceRef::V1 { origin, .. } = r;
    match origin {
        Origin::Manual => "Personal note, unverified · See task".into(),
        Origin::Temporal { .. } => "Time correlation only".into(),
        Origin::Observed { target, .. } => match target.as_ref() {
            Target::Commit { oid } => format!("Commit {}", oid.hex()),
            Target::ExactDiffV1 { base, tip, .. } => format!("Diff {} → {}", base.hex(), tip.hex()),
            Target::Session(f) => format!("Session {}", f.key.as_str()),
            Target::Checkpoint {
                checkpoint,
                session,
                ..
            } => format!(
                "Checkpoint {} · Session {}",
                checkpoint.key.as_str(),
                session.as_str()
            ),
            _ => "Unsupported in this version".into(),
        },
    }
}
struct Page {
    summary: String,
    items: Vec<(String, EvidenceRef)>,
}
fn page(source: &Bound) -> Read<Page> {
    let anchor = source.selection().scope().task;
    let mut items = vec![];
    let mut add = |target: Target, title: String| -> Read<()> {
        let r = EvidenceRef::V1 {
            id: fresh()?,
            anchor,
            observed_utc_ms: now(),
            origin: Origin::Observed {
                binding: source.binding().clone(),
                target: Box::new(target),
            },
        };
        r.validate()?;
        items.push((format!("{title} {}", label(&r)), r));
        Ok(())
    };
    let summary = if source.selection().is_libra() {
        // The private redb build pins the fixture AND both endpoints.
        if let (Some(a), Some(b)) = (option_env!("LL_BASE"), option_env!("LL_TIP")) {
            let base = Oid::new(Algorithm::Blake3, a.into())?;
            let tip = Oid::new(Algorithm::Blake3, b.into())?;
            for oid in [base.clone(), tip.clone()] {
                add(Target::Commit { oid }, "Preset".into())?;
            }
            add(
                Target::ExactDiffV1 {
                    base,
                    tip,
                    before: None,
                    after: None,
                },
                "Fixed endpoints".into(),
            )?;
        }
        let sessions = source.episode(None)?;
        for row in sessions.observations {
            add(row.target, format!("r{}", row.source_revision))?;
        }
        "Libra · Synthetic redb repository · Partial snapshot. Status, history, runs and artifacts unavailable. Choose a session for checkpoints."
            .into()
    } else {
        let data = source.git_snapshot(20)?;
        let head = match data.head {
            git::Head::Unborn(name) => format!("Branch {} · No commits yet", preview(&name)),
            git::Head::Branch(name, id) => format!("Branch {} · HEAD {}", preview(&name), id.hex()),
            git::Head::Detached(id) => format!("Detached HEAD {}", id.hex()),
        };
        let mut limited = data.more;
        for c in data.commits {
            limited |= c.parents.len() > 8;
            add(
                Target::Commit { oid: c.oid.clone() },
                preview(c.subject.as_bytes()).chars().take(80).collect(),
            )?;
            for (n, base) in c.parents.into_iter().take(8).enumerate() {
                add(
                    Target::ExactDiffV1 {
                        base,
                        tip: c.oid.clone(),
                        before: None,
                        after: None,
                    },
                    format!("Compare with parent {}", n + 1),
                )?;
            }
        }
        format!(
            "Git · Current binding {} · {}\n{head}\nUp to 20 recent commits{}{}\nWorking tree snapshot (submodules excluded, untracked directories grouped)\n{}\nUnstaged diff\n{}\nStaged diff\n{}",
            &source.binding().id.to_string()[..8],
            chrono::Local::now().format("%F %T"),
            if limited {
                " · Partial, up to 8 parents"
            } else {
                ""
            },
            if data.shallow {
                " · Shallow repository, earlier history unavailable"
            } else {
                ""
            },
            git_status(&data.status)?,
            if data.unstaged.is_empty() {
                "None".into()
            } else {
                preview(&data.unstaged)
            },
            if data.staged.is_empty() {
                "None".into()
            } else {
                preview(&data.staged)
            }
        )
    };
    Ok(Page { summary, items })
}
fn inspect(b: &Bound, r: &EvidenceRef) -> Read<(String, Vec<EvidenceRef>)> {
    let mut children = vec![];
    let detail = if !b.selection().is_libra() {
        match b.git_resolve(r)? {
            git::Resolved::Commit(c) => preview(c.subject.as_bytes()),
            git::Resolved::Diff { changes, .. } => preview(&changes),
        }
    } else if matches!(
        r.resolve_in(b.binding())?,
        Target::Session(_) | Target::Checkpoint { .. }
    ) {
        let o = b.capture_resolve(r)?;
        if let Target::Session(f) = &o.target {
            let snap = b.episode(Some(&f.key))?;
            anyhow::ensure!(snap.observations.contains(&o), "Session updated");
            for row in snap.observations {
                if matches!(row.target, Target::Checkpoint { .. }) {
                    children.push(EvidenceRef::V1 {
                        id: fresh()?,
                        anchor: r.anchor(),
                        observed_utc_ms: now(),
                        origin: Origin::Observed {
                            binding: b.binding().clone(),
                            target: Box::new(row.target),
                        },
                    })
                }
            }
        }
        format!(
            "Snapshot · r{} · Time {} · May be incomplete. Do not use as approval.",
            o.source_revision, o.source_time
        )
    } else {
        match b.libra_resolve(r)? {
            libra::Resolved::Commit(c) => format!("Tree {} · {} parents", c.tree, c.parents.len()),
            libra::Resolved::Diff(files) => files
                .into_iter()
                .map(|f| preview(f.path.bytes()))
                .collect::<Vec<_>>()
                .join("\n"),
        }
    };
    Ok((
        format!(
            "{}\n{detail}\nChecked at {}",
            label(r),
            chrono::Local::now().format("%F %T")
        ),
        children,
    ))
}
pub(super) struct Panel {
    owner: Arc<NoteService>,
    view: ViewId,
    anchor: Anchor,
    revision: u64,
    version: u64,
    active: Vec<EvidenceRef>,
    page: Option<Page>,
    checkpoints: Vec<(String, EvidenceRef)>,
    detail: String,
    confirm: Option<EvidenceChange>,
    busy: bool,
    token: Id,
    tools: [Option<tool::Diagnostic>; 2],
    show_tools: bool,
    probe: tool::Probe,
    pending: Option<libraline_adapter::binding::Cancel>,
}
impl Drop for Panel {
    fn drop(&mut self) {
        // Registered Git capabilities belong to the service until lock or replacement.
        // Dropping the panel cancels only its pending choice and diagnostic ticket.
        if let Some(cancel) = self.pending.take() {
            cancel.revoke();
        }
    }
}
impl Panel {
    fn load(h: &Desktop, block: Id) -> Result<Self> {
        let view = h.active().id;
        let session = h.workspace.session(view)?;
        let d = session.doc();
        if !h.repo_evidence || !matches!(d.block(block)?.content.kind, Kind::Task { done: false }) {
            return Err(Error::Structure);
        }
        let owner = h
            .disk
            .store
            .clone()
            .filter(|o| o.schema() == 4)
            .ok_or(Error::Dirty)?;
        if session.dirty() || !h.disk.pending.is_empty() || !h.disk.uncertain.is_empty() {
            return Err(Error::Dirty);
        }
        let history = owner.history(None).map_err(|_| Error::Stale)?;
        let rev = history
            .versions
            .get(&d.id)
            .and_then(|v| v.block(block))
            .and_then(N::new)
            .ok_or(Error::Stale)?;
        let anchor = Anchor {
            document: d.id,
            block,
            revision: rev,
        };
        let selected = owner
            .selected_git()
            .filter(|t| t.active())
            .map(|tool| tool::Diagnostic {
                status: ToolStatus::Ready,
                version: Some("This session".into()),
                tool: Some(tool),
            });
        Ok(Self {
            owner,
            view,
            anchor,
            revision: d.revision,
            version: history.evidence.version(d.id, block),
            active: history
                .evidence
                .active(d.id, block)
                .map(|(_, r)| r.clone())
                .collect(),
            page: None,
            checkpoints: vec![],
            detail: "Private · Repository contents treated as external text".into(),
            confirm: None,
            busy: false,
            token: fresh()?,
            tools: [selected, None],
            show_tools: true,
            probe: tool::Probe::default(),
            pending: None,
        })
    }
    fn entries(&self) -> impl Iterator<Item = &(String, EvidenceRef)> {
        self.page
            .iter()
            .flat_map(|p| p.items.iter())
            .chain(self.checkpoints.iter())
    }
    fn set_children(&mut self, item: &EvidenceRef, children: Vec<EvidenceRef>) {
        self.checkpoints.clear();
        let Some(binding) = item.binding() else {
            return;
        };
        let Ok(Target::Session(f)) = item.resolve_in(binding) else {
            return;
        };
        for child in children {
            if matches!(child.resolve_in(binding),Ok(Target::Checkpoint{session,..}) if session==&f.key)
            {
                self.checkpoints.push((label(&child), child));
            }
        }
    }
    pub(super) fn finish_diagnostic(
        &mut self,
        kind: ToolKind,
        result: Option<tool::Diagnostic>,
        end: std::time::Instant,
    ) {
        self.busy = false;
        if std::time::Instant::now() >= end {
            self.detail = "Tool detection timed out. Retry.".into();
            return;
        }
        let Some(result) = result else {
            self.detail = "Canceled. Previous selection kept.".into();
            return;
        };
        if kind == ToolKind::Git {
            if self
                .owner
                .replace_git_until(result.tool.clone(), end)
                .is_err()
            {
                self.detail = "Tool selection expired.".into();
                return;
            }
            self.page = None;
        }
        if std::time::Instant::now() >= end {
            self.tools[usize::from(kind == ToolKind::Libra)] = None;
            self.detail = "Tool detection timed out. Retry.".into();
            return;
        }
        let slot = &mut self.tools[usize::from(kind == ToolKind::Libra)];
        if let Some(old) = slot.replace(result).and_then(|d| d.tool) {
            old.revoke()
        }
        self.detail = "Diagnostics complete. No repository read.".into();
    }
    fn valid(&self, h: &Desktop) -> bool {
        h.repo_evidence
            && !h.tabs.iter().flatten().any(|p| p.marked)
            && h.disk
                .store
                .as_ref()
                .is_some_and(|o| Arc::ptr_eq(o, &self.owner))
            && h.active().id == self.view
            && !h.calendar.visible
            && h.workspace.session(self.view).is_ok_and(|s| {
                !s.dirty()
                    && s.doc().revision == self.revision
                    && s.view(self.view).is_ok_and(|v| {
                        v.selection
                            .is_some_and(|p| p.focus.block == self.anchor.block)
                    })
            })
    }
    pub(super) fn render(&self, cx: &Context<Desktop>) -> impl IntoElement {
        use Action::*;
        let button = |name: String, action| ui::button(name, Op::Evidence(action), false, cx);
        let mut col = div()
            .id("repository-evidence")
            .border_l_1()
            .border_color(rgb(0xdce3e8))
            .flex_1()
            .min_w_0()
            .h_full()
            .overflow_y_scroll()
            .bg(rgb(0xf5f8fa))
            .p_3()
            .text_sm()
            .child(
                ui::bar()
                    .child("Task evidence")
                    .id("evidence-header")
                    .overflow_x_scroll()
                    .child(button("Back to page".into(), Close)),
            )
            .child(
                div()
                    .text_xs()
                    .text_color(rgb(0x42596b))
                    .child("Esc to return · Closing cancels pending selections and checks. Authorized sources remain available this session. ⌃⌘L to lock."),
            )
            .child(div().py_2().child(self.detail.clone()));
        if self.busy {
            return col.child("Reading or saving…");
        }
        if self.show_tools {
            for (i, (name, kind)) in [("Git", ToolKind::Git), ("Libra", ToolKind::Libra)]
                .into_iter()
                .enumerate()
            {
                let label = match self.tools[i].as_ref() {
                    None => "Not checked".to_owned(),
                    Some(d) => match d.status {
                        ToolStatus::Ready => {
                            format!(
                                "Verified · {} · {}",
                                d.tool.as_ref().map_or("", |t| t.source()),
                                d.version.as_deref().unwrap_or("")
                            )
                        }
                        ToolStatus::Missing => "Not found. Select an installed application.".into(),
                        ToolStatus::Untrusted => "Untrusted. Did not launch.".into(),
                        ToolStatus::Unsupported => "Build not on the compatibility list".into(),
                        ToolStatus::Failed => "Verification failed. Try again.".into(),
                    },
                };
                col = col.child(format!("{name} · {label}")).child(
                    ui::bar()
                        .child(button(
                            format!(
                                "{} {name}",
                                if self.tools[i].is_some() {
                                    "Retry"
                                } else {
                                    "Detect"
                                }
                            ),
                            Diagnose(kind, false),
                        ))
                        .child(button(
                            format!("Choose {name} executable"),
                            Diagnose(kind, true),
                        )),
                );
            }
            col = col
                .child("Changing Git revokes related repository access. The standard build does not include read-only Libra access.")
                .child(button("Later · Continue with pages or Git".into(), Later));
        }
        if self.confirm.is_some() {
            col = col
                .child(button("Confirm changes".into(), Confirm))
                .child(button("Discard".into(), Open));
        }
        col = col.child(
            ui::bar()
                .child(button("Choose Git".into(), Choose(false)))
                .child(button("Choose Libra".into(), Choose(true)))
                .child(button("Record manual evidence".into(), Manual)),
        );
        if self.active.is_empty() {
            col = col.child("No association");
        }
        for (i, r) in self.active.iter().enumerate() {
            let EvidenceRef::V1 {
                observed_utc_ms, ..
            } = r;
            col = col.child(
                div()
                    .py_2()
                    .child(label(r))
                    .child(format!(
                        " · Recorded at {}",
                        i64::try_from(observed_utc_ms.get())
                            .ok()
                            .and_then(chrono::DateTime::from_timestamp_millis)
                            .map(|t| t.with_timezone(&chrono::Local).format("%F %T").to_string())
                            .unwrap_or_else(|| "Unknown time".into())
                    ))
                    .child(button(format!("Recheck {}", i + 1), Verify(i)))
                    .child(button(format!("Unlink {}", i + 1), Detach(i))),
            );
        }
        if let Some(p) = &self.page {
            col = col.child(div().py_2().child(p.summary.clone()));
        }
        {
            for (i, (name, _)) in self.entries().enumerate() {
                if i == self.page.as_ref().map_or(0, |p| p.items.len()) {
                    col = col.child(div().py_2().child("Session checkpoints · Partial snapshot"));
                }
                col = col.child(div().py_1().child(button(
                    format!(
                        "{} · {}{}",
                        i + 1,
                        name.chars().take(28).collect::<String>(),
                        if name.chars().count() > 28 { "…" } else { "" }
                    ),
                    Review(i),
                )));
            }
        }
        col
    }
}
impl Desktop {
    pub(super) fn prune_repository(&mut self) {
        if self.repository.as_ref().is_some_and(|r| !r.valid(self)) {
            self.repository = None;
        }
    }
    pub(super) fn repository_op(
        &mut self,
        block: Id,
        action: Action,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<()> {
        use Action::*;
        if matches!(action, Close) {
            self.repository = None;
            return Ok(());
        }
        if self.tabs.iter().flatten().any(|p| p.marked) {
            return Err(Error::Composing);
        }
        if matches!(action, Open) {
            self.repository = Some(Panel::load(self, block)?);
            return Ok(());
        }
        self.prune_repository();
        let r = self.repository.as_mut().ok_or(Error::Stale)?;
        if r.busy || r.anchor.block != block {
            return Err(Error::Stale);
        }
        let token = fresh()?;
        r.token = token;
        let owner = r.owner.clone();
        let anchor = r.anchor;
        if !matches!(action, Confirm) {
            r.confirm = None;
        }
        if !matches!(action, Review(_) | Verify(_)) {
            r.checkpoints.clear();
        }
        match action {
            Open | Close => unreachable!(),
            Later => {
                r.show_tools = false;
                r.detail = "Skipped this time. Reopen task evidence to check again.".into();
            }
            Diagnose(kind, manual) => {
                let ticket = r.probe.ticket();
                let automatic = (!manual).then(libraline_adapter::reader::request_deadline);
                let picker = manual.then(|| {
                    cx.prompt_for_paths(disk::picker(
                        true,
                        "Choose an installed application · Only trusted versions will be checked",
                    ))
                });
                r.busy = true;
                cx.spawn_in(w, async move |weak, cx| {
                    let selected = match picker {
                        Some(p) => p
                            .await
                            .ok()
                            .and_then(|v| v.ok())
                            .flatten()
                            .and_then(|v| v.into_iter().next()),
                        None => None,
                    };
                    let end = automatic.unwrap_or_else(libraline_adapter::reader::request_deadline);
                    let active = weak
                        .update_in(cx, |h, _, _| {
                            h.prune_repository();
                            h.repository.as_ref().is_some_and(|r| r.token == token)
                        })
                        .unwrap_or(false);
                    if !active {
                        return;
                    }
                    let result = if manual && selected.is_none() {
                        None
                    } else {
                        Some(
                            cx.background_executor()
                                .spawn(async move {
                                    tool::diagnose_until(kind, selected.as_deref(), &ticket, end)
                                })
                                .await,
                        )
                    };
                    let _ = weak.update_in(cx, |h, _, cx| {
                        h.prune_repository();
                        if let Some(r) = h.repository.as_mut().filter(|r| r.token == token) {
                            r.finish_diagnostic(kind, result, end);
                            cx.notify()
                        }
                    });
                })
                .detach();
            }
            Manual => {
                r.detail = "Mark the task text as your unverified note. Paths in the text will not be read.".into();
                r.confirm = Some(EvidenceChange::Attach {
                    project: anchor.document,
                    reference: Box::new(EvidenceRef::V1 {
                        id: fresh()?,
                        anchor,
                        observed_utc_ms: now(),
                        origin: Origin::Manual,
                    }),
                });
            }
            Detach(i) => {
                let item = r.active.get(i).ok_or(Error::Stale)?;
                r.detail = format!(
                    "Unlink {}? Related access will end. History will be retained.",
                    label(item)
                );
                r.confirm = Some(EvidenceChange::Detach(item.id()));
            }
            Confirm => {
                let end = libraline_adapter::reader::request_deadline();
                let ticket = r.probe.ticket();
                let change = r.confirm.take().ok_or(Error::Stale)?;
                let edit = EvidenceEdit {
                    generation: owner.identity().generation,
                    anchor,
                    request: fresh()?,
                    expected: r.version,
                    change,
                };
                r.busy = true;
                cx.spawn_in(w, async move |weak, cx| {
                    let result = cx
                        .background_executor()
                        .spawn(async move { owner.confirm_evidence_until(edit, ticket, end) })
                        .await;
                    let _ = weak.update_in(cx, |h, _, cx| {
                        h.prune_repository();
                        if h.repository.as_ref().is_some_and(|r| r.token == token) {
                            h.repository = Panel::load(h, block).ok();
                            h.status = if result.is_ok() {
                                "Evidence change recorded"
                            } else {
                                "Write not confirmed. Check the record again."
                            }
                            .into();
                            cx.notify();
                        }
                    });
                })
                .detach();
            }
            Choose(libra) => {
                let picker = cx.prompt_for_paths(disk::picker(
                    false,
                    "Select a local repository · Read-only for this session",
                ));
                r.busy = true;
                r.page = None;
                let ticket = r.probe.ticket();
                cx.spawn_in(w,async move|weak,cx|{
                    let path=picker.await.ok().and_then(|v|v.ok()).flatten().and_then(|v|v.into_iter().next());
                    let end=libraline_adapter::reader::request_deadline();
                    let diagnostic=if !libra&&path.is_some()&&owner.selected_git().is_none(){
                        Some(cx.background_executor().spawn(async move{tool::diagnose_until(ToolKind::Git,None,&ticket,end)}).await)
                    }else{None};
                    let choice=weak.update_in(cx,|h,_,cx|{
                        h.prune_repository();
                        let r=h.repository.as_mut().filter(|r|r.token==token)?;
                        if std::time::Instant::now()>=end{r.busy=false;r.detail="Read timed out. Select again.".into();cx.notify();return None}
                        if let Some(d)=diagnostic{
                            if owner.replace_git_until(d.tool.clone(),end).is_err() || std::time::Instant::now()>=end {
                                r.busy=false;r.detail="Tool selection expired.".into();cx.notify();return None
                            }
                            r.tools[0]=Some(d);
                        }
                        let selection=path.and_then(|p|if libra{
                            owner.choose_repository(&p,true,anchor,now().get()).ok()
                        }else{
                            owner.selected_git().and_then(|t|owner.choose_git(&p,anchor,now().get(),t).ok())
                        });
                        if let Some(selection)=selection{r.pending=Some(selection.cancellation());return Some(selection)}
                        owner.check_selected_git();
                        r.busy=false;r.detail="Canceled or source unavailable. Enter evidence manually in the task.".into();cx.notify();None
                    }).ok().flatten();
                    let Some(choice)=choice else{return};
                    let result=cx.background_executor().spawn(async move{
                        let source=choice.bind_until(end)?;
                        let list=page(&source.for_request(end))?;
                        Ok::<_,anyhow::Error>((source,list))
                    }).await;
                    owner.check_selected_git();
                    let _=weak.update_in(cx,|h,_,cx|{
                        h.prune_repository();
                        if let Some(r)=h.repository.as_mut().filter(|r|r.token==token){
                            r.busy=false;
                            if let Ok((source,list))=result && let Ok(bound)=owner.register_repository(source) && owner.publish_in_time(&bound,end){
                                r.pending=None;r.page=Some(list);r.detail="Select an item to check. The list shows this read only and may omit earlier records.".into()
                            }else{r.detail=if libra{"Source unavailable or failed read-only checks. Libra supports only approved redb test builds. Enter evidence manually in the task."}else{"Git status unknown. The repository changed, exceeded a limit or failed read-only checks. Select again or enter manually."}.into()}
                            cx.notify()
                        }
                    });
                }).detach();
            }
            Review(i) | Verify(i) => {
                let pin = matches!(action, Review(_));
                let item = if pin {
                    r.entries().nth(i).map(|(_, r)| r)
                } else {
                    r.active.get(i)
                }
                .ok_or(Error::Stale)?
                .clone();
                r.checkpoints.clear();
                if !pin {
                    r.page = None;
                }
                let Some(binding) = item.binding() else {
                    r.detail = "Unverified personal note. Check the task text.".into();
                    return Ok(());
                };
                let Some(source) = owner.registered_source(binding.id) else {
                    r.detail = "No read permission for this session. Select the repository and link it again.".into();
                    return Ok(());
                };
                let end = libraline_adapter::reader::request_deadline();
                let review = source.for_request(end).for_review(r.probe.ticket());
                r.busy = true;
                cx.spawn_in(w, async move |weak, cx| {
                    let result = cx
                        .background_executor()
                        .spawn(async move {
                            let result = inspect(&review, &item);
                            owner.check_selected_git();
                            if result.as_ref().is_err_and(|e| {
                                e.downcast_ref::<libraline_adapter::Failure>()
                                    != Some(&libraline_adapter::Failure::Cancelled)
                            }) {
                                owner.invalidate_repository(source.binding().id);
                            }
                            (source, item, result)
                        })
                        .await;
                    let _ = weak.update_in(cx, |h, _, cx| {
                        h.prune_repository();
                        if let Some(r) = h.repository.as_mut().filter(|r| r.token == token) {
                            let (source, mut item, result) = result;
                            r.owner.check_selected_git();
                            r.busy = false;
                            if let Ok((detail, children)) = result
                                && r.owner.publish_in_time(&source, end)
                            {
                                r.detail = detail;
                                r.set_children(&item, children);
                                if pin {
                                    let EvidenceRef::V1 {
                                        observed_utc_ms, ..
                                    } = &mut item;
                                    *observed_utc_ms = now();
                                    r.confirm = Some(EvidenceChange::Attach {
                                        project: anchor.document,
                                        reference: Box::new(item),
                                    });
                                }
                            } else {
                                r.detail =
                                    "Cannot verify this version. Related approvals frozen. Select the source again.".into();
                                r.page = None;
                            }
                            cx.notify()
                        }
                    });
                })
                .detach();
            }
        }
        Ok(())
    }
}

#[cfg(test)]
impl Panel {
    pub(super) fn diagnostic_ticket(&self) -> tool::Ticket {
        self.probe.ticket()
    }
    pub(super) fn snapshot(&self) -> Option<&str> {
        self.page.as_ref().map(|p| p.summary.as_str())
    }
    pub(super) fn titles(&self) -> Vec<String> {
        self.entries().map(|(title, _)| title.clone()).collect()
    }
    pub(super) fn simulate_empty_session(&mut self) {
        let session = self.active[0].clone();
        let mut next = session.clone();
        let EvidenceRef::V1 {
            origin: Origin::Observed { target, .. },
            ..
        } = &mut next
        else {
            panic!()
        };
        let Target::Session(f) = target.as_mut() else {
            panic!()
        };
        f.key = "empty02".to_string().try_into().unwrap();
        assert!(!self.checkpoints.is_empty());
        let old = self.checkpoints[0].1.clone();
        self.set_children(&next, vec![]);
        assert!(self.checkpoints.is_empty());
        self.set_children(&next, vec![old]);
        assert!(self.checkpoints.is_empty());
    }
    pub(super) fn detail(&self) -> &str {
        &self.detail
    }
}
