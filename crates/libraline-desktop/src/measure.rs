//! Opt-in LL-10 and synthetic LL-22 workloads. Never inspect key values or emit user text.
use super::*;
use objc2_app_kit::{NSApplication, NSEventType};
use std::time::Instant;

#[derive(Default)]
pub(super) struct Measurement {
    refresh: Option<Refresh>,
    pipe: bool,
    split: bool,
    opened: Option<Instant>,
    pending: Option<f64>,
    previous: f64,
    revision: u64,
    samples: Vec<u64>,
}
impl Measurement {
    pub(super) fn changed(&mut self) {
        if let Some(refresh) = &self.refresh {
            refresh.state.store(1, std::sync::atomic::Ordering::Release);
        }
        if self.pipe && self.samples.is_empty() && self.pending.is_none() {
            println!("begin");
        }
        let time = objc2::MainThreadMarker::new()
            .and_then(|mtm| NSApplication::sharedApplication(mtm).currentEvent())
            .filter(|e| e.r#type() == NSEventType::KeyDown)
            .map(|e| e.timestamp());
        self.pending = Some(match time {
            Some(t) if self.pending.is_none() && t > self.previous => {
                self.previous = t;
                t
            }
            _ => f64::NAN,
        });
    }
}
impl Desktop {
    pub(super) fn measure(&mut self, start: Instant, cx: &mut Context<Self>) {
        let view = self.active().id;
        let d = self.workspace.session(view).unwrap().doc();
        let original: Id = "LLLLLLLL0001".parse().unwrap();
        let rows = include_str!("../../../tests/fixtures/work-note/long.md")
            .lines()
            .enumerate()
            .map(|(i, line)| {
                let raw = line.strip_prefix("- ").unwrap();
                let content = if let Some(prefix) = raw.strip_suffix("((0001))") {
                    let mut c = Content::from(prefix);
                    c.body.0.push(libraline_core::Span::Reference {
                        document: d.id,
                        block: original,
                        label: "((0001))".into(),
                    });
                    c
                } else {
                    Content::from(raw)
                };
                ((i == 0).then_some(original), 0, content)
            })
            .collect();
        let edits = Forest {
            source: Some(d.id),
            rows,
        }
        .paste(d, Selection::caret(Point::new(d.blocks[0].id, 0)))
        .unwrap();
        let rev = self.workspace.edit(view, d.revision, edits).unwrap();
        let first = &self.workspace.session(view).unwrap().doc().blocks[0];
        let at = Point::new(first.id, first.content.body.len());
        self.workspace
            .update_view(
                view,
                rev,
                Some(Selection::caret(at)),
                None,
                Default::default(),
            )
            .unwrap();
        self.measurement = Some(Measurement {
            opened: Some(start),
            revision: rev,
            ..Default::default()
        });
        self.status =
            "1,000 blocks · Type abcdefghij ten times at the end of the first line".into();
        self.sync(cx);
    }
    pub(super) fn measure_frame(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if let Some(r) = &self.replay
            && r.ime
        {
            let p = self.active();
            let d = self.workspace.session(p.id).unwrap().doc();
            let both = self.tabs[self.tab].iter().all(|pane| {
                pane.map.revision == d.revision
                    && pane
                        .map
                        .changes(pane.view.read(cx), d, None)
                        .is_ok_and(|ops| ops.is_empty())
            });
            let text = d
                .blocks
                .first()
                .map(|b| b.content.body.plain())
                .unwrap_or_default();
            let state = match text.as_str() {
                "记录 0001 • 摘要新" => "base",
                "记录 0001 • 摘要新你好" => "commit",
                _ => "other",
            };
            let stale = self
                .board
                .queued
                .as_ref()
                .or(self.board.current.as_ref())
                .is_some_and(|h| h.access.children.values().any(|c| c.stale_at_commit));
            let now = (
                d.revision,
                p.marked,
                stale,
                both,
                p.view.read(cx).focus_handle(cx).is_focused(w),
                state,
                self.side,
                self.repository.is_some(),
            );
            if r.last.replace(Some(now)) != Some(now) {
                eprintln!("LL22 ime (revision,marked,stale,both,focus,state,side,panel)={now:?}");
            }
        }
        let Some(m) = &mut self.measurement else {
            return;
        };
        let open = m.opened.take();
        let event = m.pending.take();
        if open.is_none() && event.is_none() {
            return;
        }
        let weak = cx.weak_entity();
        w.on_next_frame(move |_, cx| {
            if let Some(t) = open {
                eprintln!("LL10 open_us={}", t.elapsed().as_micros())
            }
            let Some(t) = event else { return };
            let elapsed = objc2_foundation::NSProcessInfo::processInfo().systemUptime() - t;
            let _ = weak.update(cx, |h, cx| {
                let id = h.active().id;
                let Some(m) = &mut h.measurement else { return };
                let n = m.samples.len() + 1;
                let d = h.workspace.session(id).unwrap().doc();
                if !elapsed.is_finite()
                    || elapsed < 0.
                    || d.revision != m.revision + n as u64
                    || (m.split
                        && (h.tabs[h.tab].len() != 2
                            || h.tabs[h.tab].iter().any(|p| {
                                p.map.revision != d.revision
                                    || !h.workspace.session(p.id).is_ok_and(|s| s.doc().id == d.id)
                            })))
                    || d.blocks.len() != 1000
                    || d.blocks[0].content.body.plain()
                        != format!("记录 0001 • 摘要{}", &"abcdefghij".repeat(10)[..n])
                {
                    h.status = format!("Invalid measurement · Key {n}");
                    eprintln!("LL10 invalid={n}");
                    h.measurement = None;
                    cx.notify();
                    return;
                }
                if let Some(replay) = &mut h.replay
                    && n % 5 == 1
                {
                    replay.post(cx);
                }
                m.samples.push((elapsed * 1_000_000.).round() as u64);
                if n == 1 && m.split {
                    eprintln!("LL44 first_key={t:.6}");
                }
                if n == 100 {
                    if m.split {
                        eprintln!("LL44 last_key={t:.6}");
                    }
                    if m.pipe {
                        println!("end");
                    }
                    eprintln!("LL10 samples_us={:?}", m.samples);
                    m.samples.sort_unstable();
                    h.status = format!("100 keystrokes · p95 {} µs", m.samples[94]);
                    eprintln!("LL10 p95_us={}", m.samples[94]);
                    h.measurement = None;
                    cx.notify()
                }
            });
        });
    }
}

// The fixture always starts from the embedded thousand rows in a fresh
// directory. Its local producer cannot be pointed at an existing workspace.
use libraline_core::collaboration::{Propose, Submission};
use libraline_service::{NoteService, policy::Peer};
use std::sync::Weak;
type Observation = (u64, bool, bool, bool, bool, &'static str, usize, bool);
pub(super) struct Replay {
    owner: Weak<NoteService>,
    peer: Peer,
    template: Propose,
    sent: usize,
    ime: bool,
    load: bool,
    last: std::cell::Cell<Option<Observation>>,
}
impl Replay {
    pub fn input(&mut self, marked: bool, cx: &mut Context<Desktop>) {
        if self.ime && marked && self.sent == 0 {
            self.post(cx);
        }
    }
    fn post(&mut self, cx: &mut Context<Desktop>) {
        if !self.load && !self.ime {
            return;
        }
        let Some(owner) = self.owner.upgrade() else {
            return;
        };
        self.sent += 1;
        let n = self.sent;
        let peer = self.peer.clone();
        let mut proposal = self.template.clone();
        proposal.op_id.push_str(&n.to_string());
        cx.background_executor()
            .spawn(async move {
                let result = owner.contribute(&peer, Submission::Propose(proposal));
                eprintln!("LL22 replay={n} committed={}", result.is_ok());
            })
            .detach();
    }
}
impl Desktop {
    pub(super) fn prepare_replay(
        &mut self,
        mode: &str,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> anyhow::Result<()> {
        let ll44 = mode.starts_with("--ll44-");
        let ime = mode == "--ll22-ime" || mode == "--ll44-ime";
        if ll44 {
            anyhow::ensure!(self.repo_evidence, "missing evidence flag");
        }
        let dir = tempfile::Builder::new().prefix("ll22-fixture-").tempdir()?;
        let owner = std::sync::Arc::new(NoteService::create_for(dir.path(), ll44)?);
        let v = self.active().id;
        let d = self.workspace.session(v)?.doc();
        let doc = d.id;
        let task = d.blocks[usize::from(!ime)].id;
        self.workspace.edit(
            v,
            d.revision,
            vec![Edit::SetKind(task, Kind::Task { done: false })],
        )?;
        let save = |workspace: &mut Workspace| -> anyhow::Result<()> {
            let s = workspace.session(v)?;
            let receipt = owner
                .submit(owner.prepare(s, Default::default())?)?
                .recv_blocking()??;
            workspace.acknowledge(doc, s.saved_revision(), receipt.revision)?;
            Ok(())
        };
        save(&mut self.workspace)?;
        let peer = owner.register_peer()?;
        let mut preview = owner.preview(&peer, doc, task)?;
        preview.toggle_write();
        let vector = preview.grant().vector();
        let grant = owner.approve(preview)?;
        if ime {
            let d = self.workspace.session(v)?.doc();
            let end = d.block(task)?.content.body.len();
            self.workspace.edit(
                v,
                d.revision,
                vec![Edit::Replace(task, end..end, "新".into())],
            )?;
            save(&mut self.workspace)?;
            self.measurement = None;
        }
        let d = self.workspace.session(v)?.doc();
        if let Some(m) = &mut self.measurement {
            m.revision = d.revision;
            m.split = ll44;
            if mode == "--ll44-refresh" {
                if option_env!("LL44_PIPE") == Some("1") {
                    anyhow::ensure!(
                        option_env!("LL_FACTS_FIXTURE").is_some()
                            && option_env!("LL_GIT_FIXTURE").is_some()
                    );
                    m.pipe = true;
                    eprintln!("LL44 external reader required");
                } else {
                    m.refresh = Some(Refresh::start()?.0);
                }
            }
        }
        let first = &d.blocks[0];
        self.workspace.update_view(
            v,
            d.revision,
            Some(Selection::caret(Point::new(
                first.id,
                first.content.body.len(),
            ))),
            None,
            Default::default(),
        )?;
        self.disk.path = dir.keep();
        self.disk.store = Some(owner.clone());
        self.watch_collaboration(cx);
        self.sync(cx);
        self.run(Op::Split, w, cx)?;
        self.side = 0;
        self.sync(cx);
        self.focus(w, cx);
        self.replay = Some(Replay {
            owner: std::sync::Arc::downgrade(&owner),
            peer,
            template: Propose {
                evidence_handle: None,
                block_id: task,
                expected_rev: vector[0].1,
                suggestion: "复核原要求".into(),
                next_step: "核对".into(),
                op_id: format!("{grant}.sample"),
                read_set: vector.clone(),
                dependency_vector: vector,
            },
            sent: 0,
            ime,
            load: mode == "--ll22-load",
            last: Default::default(),
        });
        self.status = if ime {
            "IME test · Type nihao, select the Chinese greeting, undo and redo"
        } else {
            "Input test · Type abcdefghij ten times"
        }
        .into();
        Ok(())
    }
}

struct Refresh {
    state: std::sync::Arc<std::sync::atomic::AtomicUsize>,
}
impl Drop for Refresh {
    fn drop(&mut self) {
        self.state.store(2, std::sync::atomic::Ordering::Release);
    }
}
impl Refresh {
    fn start() -> anyhow::Result<(Self, std::thread::JoinHandle<bool>)> {
        use libraline_adapter::binding::{Scope, Selection};
        use libraline_core::evidence::{Anchor, EvidenceRef, Oid, Origin, Target};
        use std::num::NonZeroU64 as N;
        use std::sync::atomic::Ordering;
        let get =
            |v: Option<&'static str>| v.ok_or_else(|| anyhow::anyhow!("isolated fixture required"));
        let endpoints = [
            (
                true,
                get(option_env!("LL_FACTS_FIXTURE"))?,
                get(option_env!("LL_BASE"))?,
                get(option_env!("LL_TIP"))?,
            ),
            (
                false,
                get(option_env!("LL_GIT_FIXTURE"))?,
                get(option_env!("LL_GIT_BASE"))?,
                get(option_env!("LL_GIT_TIP"))?,
            ),
        ];
        let state = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let flag = state.clone();
        let job = std::thread::Builder::new()
            .name("ll44-refresh".into())
            .spawn(move || {
                let run = || -> anyhow::Result<()> {
                    let mut jobs = Vec::new();
                    for (libra, root, base, tip) in endpoints {
                        let anchor = Anchor {
                            document: Id::encode([1; 12]),
                            block: Id::encode([2; 12]),
                            revision: N::MIN,
                        };
                        let scope = Scope {
                            workspace_generation: Id::encode([3; 12]),
                            task: anchor,
                            request: 1,
                            evidence_version: 0,
                        };
                        let root = std::path::Path::new(root);
                        let selected = if libra {
                            // RFO-01 remains restricted to its compiled synthetic input.
                            Selection::choose(root, true, scope)?
                        } else {
                            use libraline_adapter::tool::{Kind, Probe, diagnose};
                            let tool = diagnose(Kind::Git, None, &Probe::default().ticket())
                                .tool
                                .ok_or_else(|| anyhow::anyhow!("missing approved Git"))?;
                            Selection::choose_git(root, scope, tool)?
                        };
                        let b = selected.0.bind()?;
                        let object = |s: &str| Oid::new(b.binding().algorithm, s.to_string());
                        let reference = EvidenceRef::V1 {
                            id: Id::encode([4; 12]),
                            observed_utc_ms: N::MIN,
                            anchor,
                            origin: Origin::Observed {
                                binding: b.binding().clone(),
                                target: Box::new(Target::ExactDiffV1 {
                                    base: object(base)?,
                                    tip: object(tip)?,
                                    before: None,
                                    after: None,
                                }),
                            },
                        };
                        jobs.push((b, reference));
                    }
                    let mut ok = [0usize; 2];
                    let mut failures = 0;
                    let mut started = 0;
                    let deadline = Instant::now() + std::time::Duration::from_secs(120);
                    eprintln!("LL44 refresh ready");
                    for (index, (bound, r)) in jobs.iter().enumerate().cycle() {
                        let phase = flag.load(Ordering::Acquire);
                        if phase == 2 {
                            break;
                        }
                        anyhow::ensure!(Instant::now() < deadline);
                        started += 1;
                        let start = objc2_foundation::NSProcessInfo::processInfo().systemUptime();
                        let success = bound.observe(r).is_ok();
                        let end = objc2_foundation::NSProcessInfo::processInfo().systemUptime();
                        eprintln!("LL44 window={started} from={start:.6} to={end:.6}");
                        if !success {
                            failures += 1;
                        }
                        if success && phase == 1 && flag.load(Ordering::Acquire) == 1 {
                            ok[index] += 1;
                        }
                        eprintln!(
                            "LL44 read={started} source={index} success={success} phase={phase}"
                        );
                        if !success {
                            break;
                        }
                    }
                    eprintln!(
                        "LL44 refresh end started={started} overlap={ok:?} failures={failures}"
                    );
                    anyhow::ensure!(failures == 0 && ok.iter().all(|&n| n > 0));
                    Ok(())
                };
                let valid = run().is_ok();
                if !valid {
                    eprintln!("LL44 refresh invalid");
                }
                valid
            })?;
        Ok((Self { state }, job))
    }
}

// macOS rejects a second sandbox in the desktop sandbox. In the pinned
// acceptance build a sibling process runs the identical read loop. Its
// only input is two fixed markers, never a path, query or document.
pub(super) fn isolated_reader() -> anyhow::Result<()> {
    use std::io::Read;
    anyhow::ensure!(
        option_env!("LL44_PIPE") == Some("1")
            && std::env::args_os().any(|v| v == "--repo-evidence")
    );
    let (refresh, job) = Refresh::start()?;
    let (tx, rx) = std::sync::mpsc::sync_channel(2);
    std::thread::spawn(move || {
        let mut input = std::io::stdin().lock();
        let mut marker = [0u8; 6];
        if input.read_exact(&mut marker).is_ok()
            && &marker == b"begin\n"
            && tx.send(()).is_ok()
            && input.read_exact(&mut marker[..4]).is_ok()
            && &marker[..4] == b"end\n"
        {
            let _ = tx.send(());
        }
    });
    let wait = || rx.recv_timeout(std::time::Duration::from_secs(55));
    let result = wait().and_then(|()| {
        refresh.state.store(1, std::sync::atomic::Ordering::Release);
        wait()
    });
    drop(refresh);
    anyhow::ensure!(matches!(job.join(), Ok(true)));
    result?;
    Ok(())
}
