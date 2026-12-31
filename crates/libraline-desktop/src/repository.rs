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
        Err(_) => format!("原始字节 · {}", bytes.escape_ascii()),
    };
    if text.len() > 4096 {
        s.push_str("…（截断）");
    }
    s
}
pub(super) fn git_status(bytes: &[u8]) -> Read<String> {
    if bytes.is_empty() {
        return Ok("未发现变更".into());
    }
    let mut lines = Vec::new();
    let records = bytes
        .strip_suffix(&[0])
        .ok_or_else(|| anyhow::anyhow!("状态不完整"))?;
    for record in records.split(|x| *x == 0) {
        if lines.len() >= 100 {
            lines.push("…（只列前 100 项）".into());
            break;
        }
        let (kind, path) = if let Some(path) = record.strip_prefix(b"? ") {
            ("未跟踪".to_owned(), path)
        } else {
            let (n, conflict) = match record.first() {
                Some(b'1') => (9, false),
                Some(b'u') => (11, true),
                _ => anyhow::bail!("未知状态"),
            };
            let parts = record.splitn(n, |b| *b == b' ').collect::<Vec<_>>();
            anyhow::ensure!(parts.len() == n && parts[1].len() == 2, "未知状态");
            let xy = parts[1];
            let label = if conflict {
                "冲突"
            } else {
                match (xy[0] == b'.', xy[1] == b'.') {
                    (true, false) => "未暂存",
                    (false, true) => "已暂存",
                    (false, false) => "已暂存及未暂存",
                    _ => "其他变化",
                }
            };
            (format!("{label} {}", xy.escape_ascii()), parts[n - 1])
        };
        anyhow::ensure!(!path.is_empty(), "无路径");
        lines.push(format!("{kind} · {}", preview(path).replace('\n', "\\n")));
    }
    Ok(lines.join("\n"))
}
fn label(r: &EvidenceRef) -> String {
    let EvidenceRef::V1 { origin, .. } = r;
    match origin {
        Origin::Manual => "本人记录，未核验 · 见任务正文".into(),
        Origin::Temporal { .. } => "仅时间关联".into(),
        Origin::Observed { target, .. } => match target.as_ref() {
            Target::Commit { oid } => format!("提交 {}", oid.hex()),
            Target::ExactDiffV1 { base, tip, .. } => format!("差异 {} → {}", base.hex(), tip.hex()),
            Target::Session(f) => format!("会话 {}", f.key.as_str()),
            Target::Checkpoint {
                checkpoint,
                session,
                ..
            } => format!(
                "检查点 {} · 所属会话 {}",
                checkpoint.key.as_str(),
                session.as_str()
            ),
            _ => "当前版本不支持".into(),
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
                add(Target::Commit { oid }, "预置".into())?;
            }
            add(
                Target::ExactDiffV1 {
                    base,
                    tip,
                    before: None,
                    after: None,
                },
                "固定两端".into(),
            )?;
        }
        let sessions = source.episode(None)?;
        for row in sessions.observations {
            add(row.target, format!("r{}", row.source_revision))?;
        }
        "Libra · redb 合成仓 · 仅部分首屏。状态、历史、运行与产物未开放。选择会话查看检查点。"
            .into()
    } else {
        let data = source.git_snapshot(20)?;
        let head = match data.head {
            git::Head::Unborn(name) => format!("分支 {} · 尚无提交", preview(&name)),
            git::Head::Branch(name, id) => format!("分支 {} · HEAD {}", preview(&name), id.hex()),
            git::Head::Detached(id) => format!("游离 HEAD {}", id.hex()),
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
                    format!("与第 {} 个父提交比较", n + 1),
                )?;
            }
        }
        format!(
            "Git · 本次绑定 {} · {}\n{head}\n最近 20 条以内{}{}\n工作区快照（不含子模块，未跟踪目录合并显示）\n{}\n未暂存差异\n{}\n已暂存差异\n{}",
            &source.binding().id.to_string()[..8],
            chrono::Local::now().format("%F %T"),
            if limited {
                " · 部分，最多展示 8 个父提交"
            } else {
                ""
            },
            if data.shallow {
                " · 浅仓，边界之前未读取"
            } else {
                ""
            },
            git_status(&data.status)?,
            if data.unstaged.is_empty() {
                "无".into()
            } else {
                preview(&data.unstaged)
            },
            if data.staged.is_empty() {
                "无".into()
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
            anyhow::ensure!(snap.observations.contains(&o), "会话已更新");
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
            "首屏观测 · r{} · 时间 {} · 不保证完整，不作为批准依据",
            o.source_revision, o.source_time
        )
    } else {
        match b.libra_resolve(r)? {
            libra::Resolved::Commit(c) => format!("树 {} · {} 个父提交", c.tree, c.parents.len()),
            libra::Resolved::Diff(files) => files
                .into_iter()
                .map(|f| preview(f.path.bytes()))
                .collect::<Vec<_>>()
                .join("\n"),
        }
    };
    Ok((
        format!(
            "{}\n{detail}\n核对时间 {}",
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
                version: Some("本次会话".into()),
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
            detail: "仅本人可见 · 仓库内容按外部文本处理".into(),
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
            self.detail = "工具检测超时，请重试。".into();
            return;
        }
        let Some(result) = result else {
            self.detail = "已取消，保留原选择。".into();
            return;
        };
        if kind == ToolKind::Git {
            if self
                .owner
                .replace_git_until(result.tool.clone(), end)
                .is_err()
            {
                self.detail = "工具选择已过期。".into();
                return;
            }
            self.page = None;
        }
        if std::time::Instant::now() >= end {
            self.tools[usize::from(kind == ToolKind::Libra)] = None;
            self.detail = "工具检测超时，请重试。".into();
            return;
        }
        let slot = &mut self.tools[usize::from(kind == ToolKind::Libra)];
        if let Some(old) = slot.replace(result).and_then(|d| d.tool) {
            old.revoke()
        }
        self.detail = "诊断完成，未读取仓库。".into();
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
                    .child("任务证据")
                    .id("evidence-header")
                    .overflow_x_scroll()
                    .child(button("返回文档".into(), Close)),
            )
            .child(
                div()
                    .text_xs()
                    .text_color(rgb(0x42596b))
                    .child("Esc 返回 · 关闭取消待处理的选择和诊断，保留本次已授权来源。⌃⌘L 锁定。"),
            )
            .child(div().py_2().child(self.detail.clone()));
        if self.busy {
            return col.child("正在读取或保存…");
        }
        if self.show_tools {
            for (i, (name, kind)) in [("Git", ToolKind::Git), ("Libra", ToolKind::Libra)]
                .into_iter()
                .enumerate()
            {
                let label = match self.tools[i].as_ref() {
                    None => "未检测".to_owned(),
                    Some(d) => match d.status {
                        ToolStatus::Ready => {
                            format!(
                                "已验证 · {} · {}",
                                d.tool.as_ref().map_or("", |t| t.source()),
                                d.version.as_deref().unwrap_or("")
                            )
                        }
                        ToolStatus::Missing => "未找到，可选择已安装程序".into(),
                        ToolStatus::Untrusted => "未获信任，未启动".into(),
                        ToolStatus::Unsupported => "此构建不在兼容清单".into(),
                        ToolStatus::Failed => "验证失败，请重试".into(),
                    },
                };
                col = col.child(format!("{name} · {label}")).child(
                    ui::bar()
                        .child(button(
                            format!(
                                "{} {name}",
                                if self.tools[i].is_some() {
                                    "重试"
                                } else {
                                    "检测"
                                }
                            ),
                            Diagnose(kind, false),
                        ))
                        .child(button(format!("指定 {name} 程序"), Diagnose(kind, true))),
                );
            }
            col = col
                .child("重选 Git 程序会撤销相关仓库许可。普通包未开放 Libra 只读接口。")
                .child(button("稍后 · 继续使用文档或 Git".into(), Later));
        }
        if self.confirm.is_some() {
            col = col
                .child(button("确认本次变更".into(), Confirm))
                .child(button("放弃".into(), Open));
        }
        col = col.child(
            ui::bar()
                .child(button("选择 Git".into(), Choose(false)))
                .child(button("选择 Libra".into(), Choose(true)))
                .child(button("记录手填依据".into(), Manual)),
        );
        if self.active.is_empty() {
            col = col.child("尚无关联");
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
                        " · 记录于 {}",
                        i64::try_from(observed_utc_ms.get())
                            .ok()
                            .and_then(chrono::DateTime::from_timestamp_millis)
                            .map(|t| t.with_timezone(&chrono::Local).format("%F %T").to_string())
                            .unwrap_or_else(|| "时间未知".into())
                    ))
                    .child(button(format!("重验 {}", i + 1), Verify(i)))
                    .child(button(format!("解绑 {}", i + 1), Detach(i))),
            );
        }
        if let Some(p) = &self.page {
            col = col.child(div().py_2().child(p.summary.clone()));
        }
        {
            for (i, (name, _)) in self.entries().enumerate() {
                if i == self.page.as_ref().map_or(0, |p| p.items.len()) {
                    col = col.child(div().py_2().child("当前会话的检查点 · 仅部分首屏"));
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
                r.detail = "本次跳过。重新打开任务证据可再检测。".into();
            }
            Diagnose(kind, manual) => {
                let ticket = r.probe.ticket();
                let automatic = (!manual).then(libraline_adapter::reader::request_deadline);
                let picker = manual.then(|| {
                    cx.prompt_for_paths(disk::picker(true, "选择已安装程序 · 仅检查受信任版本"))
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
                r.detail = "将当前任务正文标为本人记录，未核验。不会读取正文中的路径。".into();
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
                r.detail = format!("解绑 {}？相关授权将失效，历史仍保留。", label(item));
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
                                "已记录证据变更"
                            } else {
                                "未确认写入，请重新核对记录"
                            }
                            .into();
                            cx.notify();
                        }
                    });
                })
                .detach();
            }
            Choose(libra) => {
                let picker =
                    cx.prompt_for_paths(disk::picker(false, "选择本地仓库 · 仅本次会话只读"));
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
                        if std::time::Instant::now()>=end{r.busy=false;r.detail="读取超时，请重选".into();cx.notify();return None}
                        if let Some(d)=diagnostic{
                            if owner.replace_git_until(d.tool.clone(),end).is_err() || std::time::Instant::now()>=end {
                                r.busy=false;r.detail="工具选择已过期。".into();cx.notify();return None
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
                        r.busy=false;r.detail="已取消，或来源不可用。可在任务中手填。".into();cx.notify();None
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
                                r.pending=None;r.page=Some(list);r.detail="选择一项核对。列表为本次读取，不能证明完整历史。".into()
                            }else{r.detail=if libra{"来源不可用或未通过只读检查。Libra 仅支持获准的 redb 测试包。可在任务中手填。"}else{"Git 状态未知。仓库已变化、超限或只读检查未通过，请重选或手填。"}.into()}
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
                    r.detail = "本人记录，未核验。请核对任务正文。".into();
                    return Ok(());
                };
                let Some(source) = owner.registered_source(binding.id) else {
                    r.detail = "没有本次会话读取许可。请重新选仓并建立新关联。".into();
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
                                    "无法验证当前版本。关联的批准已冻结，请重选来源。".into();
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
