//! A transient slash query never becomes part of the shared draft or its history.
use super::*;
use libraline_core::Style as BlockStyle;

struct TemplateChoice {
    id: Id,
    name: String,
    label: String,
}

#[derive(Default)]
pub(super) struct Palette {
    owner: Option<(ViewId, Option<Selection>)>,
    pub scroll: gpui_kit::ScrollHandle,
    pub last: std::cell::Cell<Option<usize>>,
    pub evidence: bool,
    pub diary: bool,
    split_available: bool,
    writing: bool,
    pub generation: u64,
    pub escape_armed: bool,
    pub index: usize,
    templates: Option<Vec<TemplateChoice>>,
    pub query: String,
    pub composing: bool,
}
type Entry<'a> = (&'a str, &'static str, Op);
const ENTRIES: &[Entry<'static>] = &[
    ("Task", "todo task done", Op::Task),
    (
        "Page Reference",
        "page reference [[",
        Op::InsertTrigger("[["),
    ),
    (
        "Block Reference",
        "block reference ((",
        Op::InsertTrigger("(("),
    ),
    ("Find", "search view find", Op::Search),
    ("Heading 1", "h1 heading 1", Op::Style(Format::H1)),
    ("Heading 2", "h2 heading 2", Op::Style(Format::H2)),
    ("Heading 3", "h3 heading 3", Op::Style(Format::H3)),
    ("Paragraph", "paragraph", Op::Paragraph),
    ("Proposal", "proposal", Op::Proposal),
    ("Decision", "decision", Op::Decision),
    ("Source", "source", Op::Source),
    ("ChatGPT", "chatgpt ask", Op::ChatGPT),
    (
        "Evidence",
        "repo evidence",
        Op::Evidence(repository::Action::Open),
    ),
    ("Choose local source", "excerpt", Op::Excerpt),
    ("Normal Text", "body h0", Op::Style(Format::Body)),
    ("Code Block", "code block", Op::CodeBlock),
    ("Inline Code", "inline code", Op::Style(Format::Code)),
    ("Formula", "math formula", Op::Formula),
    ("Local image", "image photo", Op::Image),
    ("Alt text", "alt", Op::ImageAlt),
    ("Link", "link url", Op::Link),
    ("Open link", "open link", Op::OpenLink),
    ("Remove link", "unlink", Op::Unlink),
    ("Bold", "bold", Op::Style(Format::Bold)),
    ("Italic", "italic", Op::Style(Format::Italic)),
    ("Highlight", "highlight", Op::Style(Format::Highlight)),
    ("Strikethrough", "strike", Op::Style(Format::Strike)),
    ("Clear formatting", "clear", Op::Style(Format::Clear)),
    ("Toggle task", "toggle", Op::Toggle),
    ("Indent", "indent", Op::Indent),
    ("Outdent", "outdent", Op::Outdent),
    ("Move up", "move up", Op::Up),
    ("Move down", "move down", Op::Down),
    ("Collapse or expand", "fold expand", Op::Fold),
    ("Focus", "zoom", Op::Zoom),
    ("Back", "back", Op::Back),
    ("Delete subtree", "delete tree", Op::Delete),
    ("Copy", "copy", Op::Copy),
    ("Copy subtree", "copy tree", Op::CopyTree),
    ("Copy reference", "copy ref", Op::CopyRef),
    ("Open reference", "follow", Op::Follow),
    ("Alias", "alias", Op::Alias),
    ("Remove reference", "remove ref", Op::RemoveRef),
    ("Block backlinks", "block backlinks", Op::Backlinks(false)),
    ("Page backlinks", "page backlinks", Op::Backlinks(true)),
    ("Paste", "paste", Op::Paste),
    ("Paste as plain text", "plain", Op::Plain),
    ("Undo", "undo", Op::Undo),
    ("Redo", "redo", Op::Redo),
    ("New page", "new page", Op::New),
    ("Rename", "rename", Op::Rename),
    ("Split view", "split", Op::Split),
    ("Close pane", "close pane", Op::Close),
    ("Switch pane", "other", Op::Other),
    ("New graph", "create workspace", Op::CreateWorkspace),
    ("Open graph", "open workspace", Op::OpenWorkspace),
    ("Export Markdown", "export md", Op::Export),
    ("Back up", "backup", Op::Backup),
    (
        "Delegate",
        "delegate agent",
        Op::Delegate(delegation::Choice::Start),
    ),
    (
        "Lock collaboration",
        "lock collaboration",
        Op::Delegate(delegation::Choice::Lock),
    ),
    (
        "Connect agent",
        "connect mcp",
        Op::Delegate(delegation::Choice::Connect),
    ),
    ("Memory", "memory candidates", Op::Memory),
    ("Search memory", "find decisions", Op::Browse),
    ("Rebuild memory index", "rebuild index", Op::RebuildMemory),
    (
        "Handoff",
        "handoff",
        Op::Delegate(delegation::Choice::Handoff),
    ),
    ("Collaboration", "collaboration review", Op::Collaborate),
    (
        "Upgrade evidence copy",
        "upgrade evidence",
        Op::UpgradeEvidence,
    ),
    ("Upgrade graph", "upgrade", Op::Upgrade),
    ("Restore", "restore", Op::Restore),
    (
        "Preview reference",
        "preview block reference embed path children",
        Op::PreviewReference,
    ),
    (
        "Mark as template",
        "session children template",
        Op::SaveTemplate,
    ),
    ("Insert template", "use template", Op::InsertTemplate),
    ("Query pages", "temporary boolean query", Op::QueryPages),
    ("Focus mode", "focus writing zen 专注", Op::FocusWriting),
    ("Go to date", "go to date", Op::PickDay),
    ("Daily Notes", "daily diary", Op::Diary),
    ("Today", "today calendar", Op::Daily),
    ("Schedule", "schedule date", Op::Schedule),
    ("Insert date", "date picker reference", Op::InsertDay(None)),
    ("Insert today", "daily date link", Op::InsertDay(Some(0))),
    (
        "Insert yesterday",
        "daily date link",
        Op::InsertDay(Some(-1)),
    ),
    ("Insert tomorrow", "daily date link", Op::InsertDay(Some(1))),
    (
        "Cross-page records",
        "cross memory log",
        Op::Delegate(delegation::Choice::Log),
    ),
];
impl Palette {
    pub fn entries(&self) -> Vec<Entry<'_>> {
        // Keep literal Unicode substrings intact, matching the command
        // palette's ASCII-insensitive search even for a word prefix.
        let q = self.query.trim().to_ascii_lowercase();
        if let Some(templates) = &self.templates {
            return templates
                .iter()
                .filter(|choice| choice.name.to_ascii_lowercase().contains(&q))
                .map(|choice| (choice.label.as_str(), "", Op::UseTemplate(choice.id)))
                .collect();
        }
        ENTRIES
            .iter()
            .copied()
            // Keep full command keywords reachable even when typing directly in a block.
            .filter(|(_, _, op)| {
                !self.writing
                    || !q.is_empty()
                    || !matches!(
                        op,
                        Op::CreateWorkspace
                            | Op::OpenWorkspace
                            | Op::Restore
                            | Op::Backup
                            | Op::Export
                            | Op::Delegate(_)
                            | Op::Collaborate
                            | Op::Memory
                            | Op::Browse
                            | Op::RebuildMemory
                            | Op::Evidence(_)
                            | Op::UpgradeEvidence
                            | Op::Upgrade
                    )
            })
            .filter(|(_, _, op)| {
                self.diary || !matches!(op, Op::Diary | Op::PickDay | Op::InsertDay(_))
            })
            .filter(|(_, _, op)| self.split_available || !matches!(op, Op::Close | Op::Other))
            .filter(|(_, _, op)| {
                self.evidence || !matches!(op, Op::UpgradeEvidence | Op::Evidence(_))
            })
            .filter(|(label, alias, op)| {
                label.to_ascii_lowercase().contains(&q)
                    || alias.contains(&q)
                    || command_row(label, *op).0.to_ascii_lowercase().contains(&q)
            })
            .collect()
    }
    pub fn cycle(&mut self, down: bool) {
        let n = self.entries().len();
        if n != 0 && !self.composing {
            self.index = (self.index + if down { 1 } else { n - 1 }) % n;
        }
    }
}
impl Desktop {
    pub(super) fn can_slash(&self) -> bool {
        if self.disk.confirm.is_some() {
            return false;
        }
        if self.daily.unbound() {
            return self.daily.blank.is_some();
        }
        let p = self.active();
        let Ok(s) = self.workspace.session(p.id) else {
            return false;
        };
        let Some(sel) = s.view(p.id).ok().and_then(|v| v.selection) else {
            return s.doc().blocks.is_empty();
        };
        let Ok(b) = s.doc().block(sel.focus.block) else {
            return false;
        };
        if matches!(b.content.style, BlockStyle::Code { .. }) {
            return false;
        }
        let gap = sel.focus.gap;
        let body = &b.content.body;
        if sel.anchor != sel.focus {
            if sel.anchor.block != sel.focus.block {
                return true;
            }
            let start = sel.anchor.gap.min(gap);
            return body
                .slice(start..sel.anchor.gap.max(gap))
                .is_ok_and(|part| {
                    !part
                        .0
                        .iter()
                        .all(|span| matches!(span, libraline_core::Span::Text(_, m) if m.code))
                });
        }
        if p.typing
            .as_ref()
            .map_or_else(|| body.marks_at(gap).code, |m| m.code)
        {
            return false;
        }
        gap == 0
            || body
                .slice(gap - 1..gap)
                .is_ok_and(|part| match part.0.as_slice() {
                    [libraline_core::Span::Break] => true,
                    [libraline_core::Span::Text(t, _)] => {
                        !t.is_empty() && t.chars().all(char::is_whitespace)
                    }
                    _ => false,
                })
    }
    pub(super) fn start_commands(
        &mut self,
        typed_slash: bool,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<()> {
        if self.daily.unbound() && self.daily.blank.is_none() {
            return Err(Error::Duplicate);
        }
        if self.active().marked {
            return Err(Error::Composing);
        }
        let p = self.active();
        let owner = Some((p.id, self.workspace.session(p.id)?.view(p.id)?.selection));
        self.show_filter("", cx);
        let split_available = self.daily.current.is_none() && self.paired();
        let f = self.field.as_mut().unwrap();
        f.palette = Some(Palette {
            diary: self.daily.enabled && self.disk.store.is_some(),
            split_available,
            owner,
            evidence: self.repo_evidence,
            writing: typed_slash,
            escape_armed: typed_slash,
            ..Default::default()
        });
        cx.observe_in(&f.view, w, |h, v, w, cx| {
            let Some(menu) = h
                .field
                .as_mut()
                .filter(|f| f.view == v)
                .and_then(|f| f.palette.as_mut())
            else {
                return;
            };
            let composing = v.update(cx, |v, cx| v.marked_text_range(w, cx)).is_some();
            let query = v
                .read(cx)
                .document()
                .blocks()
                .first()
                .map(text)
                .unwrap_or_default();
            if menu.escape_armed && !composing && matches!(query, "/" | "／") {
                menu.composing = false;
                h.act(
                    Op::InsertTrigger(if query == "/" { "/" } else { "／" }),
                    w,
                    cx,
                );
                return;
            }
            if menu.composing != composing || menu.query != query {
                menu.generation += 1;
                menu.escape_armed = false;
                menu.query = query.to_string();
                menu.composing = composing;
                menu.index = 0;
                menu.last.set(None);
                cx.notify()
            }
        })
        .detach();
        Ok(())
    }
    pub(super) fn palette_op(
        &mut self,
        op: Op,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<()> {
        let f = self.field.as_ref().ok_or(Error::Missing)?;
        let menu = f.palette.as_ref().ok_or(Error::Missing)?;
        if menu.composing
            || f.view
                .update(cx, |v, cx| v.marked_text_range(w, cx))
                .is_some()
        {
            return Err(Error::Composing);
        }
        if matches!(op, Op::Cancel) {
            self.field = None;
            return Ok(());
        }
        let p = self.active();
        if f.revision != p.map.revision
            || menu.owner != Some((p.id, self.workspace.session(p.id)?.view(p.id)?.selection))
        {
            self.field = None;
            return Err(Error::Stale);
        }
        if let Op::CommandPage(next) = op {
            let pages = menu.entries().len().div_ceil(7);
            if pages > 1 {
                let page = (menu.index / 7 + if next { 1 } else { pages - 1 }) % pages;
                self.field.as_mut().unwrap().palette.as_mut().unwrap().index = page * 7;
            }
            return Ok(());
        }
        let action = match op {
            Op::InsertTrigger(_) => op,
            Op::Apply | Op::Enter | Op::Execute(..) => {
                let index = if let Op::Execute(i, field, generation) = op {
                    if field != f.view.entity_id() || menu.generation != generation {
                        return Err(Error::Stale);
                    }
                    i
                } else {
                    menu.index
                };
                let Some(&(_, _, action)) = menu.entries().get(index) else {
                    return Ok(());
                };
                action
            }
            _ => return Err(Error::Range),
        };
        self.field = None;
        self.accept_popover_action();
        if let Op::InsertTrigger(ch) = action {
            if self.daily.unbound() {
                self.materialize(ch, w, cx)?;
                return self.complete();
            }
            self.focus(w, cx);
            self.active().view.update(cx, |v, cx| {
                v.dispatch_command(RichCommand::InsertText(ch.into()), cx);
            });
            self.receive(self.side, false, None, cx)?;
            return Ok(());
        }
        self.prune |= matches!(action, Op::Copy | Op::CopyTree | Op::CopyRef);
        self.run(action, w, cx)
    }
}

pub(super) struct Placement {
    pub suffix: Option<(f32, f32)>,
    pub left: f32,
    pub top: f32,
    pub width: f32,
    pub height: f32,
    pub input_x: f32,
    pub input_y: f32,
    pub input_width: f32,
}

impl Desktop {
    pub fn placement(
        &self,
        w: &mut Window,
        cx: &Context<Desktop>,
        n: usize,
        split: bool,
    ) -> Placement {
        self.popup_placement(w, cx, 10. + ROW * n.clamp(1, 9) as f32, split)
    }
    pub(super) fn popup_placement(
        &self,
        w: &mut Window,
        cx: &Context<Desktop>,
        want: f32,
        split: bool,
    ) -> Placement {
        use gpui_rich::gpui::view::{CaretBounds, ViewportBounds};
        let size = w.viewport_size();
        let host = self;
        let field = self.field.as_ref();
        let first = field.and_then(|f| f.window.replace(Some(size)));
        if field.is_some() && first != Some(size) {
            cx.on_next_frame(w, |_, _, cx| cx.notify());
        }
        let v = host
            .daily
            .blank
            .as_ref()
            .unwrap_or(&host.active().view)
            .read(cx);
        // Rich-editor geometry is window-relative. The popup lives inside the writing pane.
        let rail = if host.sidebar_visible(size.width.into()) {
            appearance::RAIL
        } else {
            0.
        };
        let available = (f32::from(size.width) - rail).max(1.);
        let column = if split {
            (available - 8.) / 2.
        } else {
            available
        };
        let fallback = if split && host.repository.is_none() && host.column() == 1 {
            column + 8.
        } else {
            0.
        };
        // During a resize the view can still report the former column's bounds.
        let port = v.query(ViewportBounds).filter(|bounds| {
            let x = f32::from(bounds.center().x) - rail;
            x >= fallback && x <= fallback + column && first.is_none_or(|s| s == size)
        });
        let left = port
            .map_or(fallback, |b| f32::from(b.origin.x) - rail)
            .clamp(fallback, (fallback + column - 1.).max(fallback));
        let right = port
            .map_or(fallback + column, |b| f32::from(b.right()) - rail)
            .clamp(left + 1., fallback + column);
        let width = (right - left).min(400.);
        // A daily block can be only one line tall; use the entire stream for the popup.
        let max_y = (f32::from(size.height) - 4.).max(1.);
        let (top, end) = if host.daily.current.is_some() {
            (
                appearance::TOP.min(max_y),
                (max_y - 36.).max(appearance::TOP.min(max_y)),
            )
        } else {
            let top = port
                .map_or(appearance::TOP, |b| f32::from(b.origin.y))
                .clamp(0., max_y);
            (
                top,
                port.map_or(max_y, |b| f32::from(b.bottom()))
                    .clamp(top, max_y),
            )
        };
        let caret = v
            .query(CaretBounds)
            .or(field
                .and_then(|f| f.anchor)
                .filter(|_| first.is_none() || first == Some(size)))
            .filter(|c| port.is_some_and(|p| p.contains(&c.center())));
        let line = caret
            .and_then(|c| {
                v.query(gpui_rich::model::query::SelectionState)
                    .active_block_id
                    .and_then(|id| v.query(gpui_rich::gpui::view::BlockBounds(id)))
                    .filter(|b| {
                        b.size.height <= px(21.1 * v.query(gpui_rich::gpui::view::ViewState).zoom)
                            && b.contains(&c.center())
                    })
            })
            .or(caret);
        let x = caret.map_or(left, |c| f32::from(c.origin.x) - rail);
        let start = line.map_or(top, |b| f32::from(b.origin.y)).clamp(top, end);
        let finish = line
            .map_or(top + 21., |b| f32::from(b.bottom()))
            .clamp(start, end);
        let above = (start - 4. - top).max(0.);
        let below = (end - finish - 4.).max(0.);

        let mut input_y = ((start + finish) / 2. - 12.).clamp(top, (end - 24.).max(top));
        let (y, height) = if above.max(below) < ROW + 10. {
            // Dock the input and scrolling list together, never one over the other.
            input_y = top.min((max_y - 28. - ROW - 10.).max(0.));
            let y = input_y + 28.;
            (y, (max_y - y).max(0.).min(want))
        } else if below < want && above > below {
            let h = above.min(want);
            (start - 4. - h, h)
        } else {
            (finish + 4., below.min(want))
        };
        let input_width = field
            .and_then(|f| f.palette.as_ref())
            .filter(|menu| !menu.composing)
            .map_or(width, |menu| 32. + menu.query.chars().count() as f32 * 16.)
            .min(width);
        Placement {
            suffix: caret
                .filter(|_| x + 14. <= right)
                .map(|c| (x + 1., f32::from(c.center().y) - 10.5)),
            left: (x + 4.).clamp(left, (right - width).max(left)),
            top: y,
            width,
            height,
            input_x: x.clamp(left, (right - input_width).max(left)),
            input_y,
            input_width,
        }
    }
}

pub(super) const ROW: f32 = 32.;
pub(super) fn command_row(label: &str, op: Op) -> (&str, &'static str, &'static str) {
    use Op::*;
    match op {
        ChatGPT => ("ChatGPT", "", "✦"),
        Task => ("TODO", "Cmd-enter", "✓"),
        InsertTrigger("[[") => ("Page Reference", "[[", "⑂"),
        InsertTrigger("((") => ("Block Reference", "((", "⊹"),
        Search => ("Find", "Cmd-f", "⌕"),
        Style(Format::H1) => ("Heading 1", "Cmd-alt-1", "H₁"),
        Style(Format::H2) => ("Heading 2", "Cmd-alt-2", "H₂"),
        Style(Format::H3) => ("Heading 3", "Cmd-alt-3", "H₃"),
        Style(Format::Body) => ("Normal Text", "Cmd-alt-0", "T"),
        Paragraph => ("Paragraph", "", "¶"),
        Proposal => ("Proposal", "", "◇"),
        Decision => ("Decision", "", "◆"),
        Source => ("Source", "", "≡"),
        CodeBlock => ("Code Block", "Cmd-shift-e", "{}"),
        Style(Format::Code) => ("Inline Code", "Cmd-e", "<>"),
        Style(Format::Bold) => ("Bold", "Cmd-b", "B"),
        Style(Format::Italic) => ("Italic", "Cmd-i", "I"),
        Style(Format::Strike) => ("Strikethrough", "Cmd-shift-x", "S"),
        Style(Format::Highlight) => ("Highlight", "Cmd-shift-h", "▰"),
        Style(Format::Clear) => ("Clear Formatting", "Cmd-shift-k", "×"),
        Link => ("Link", "Cmd-k", "↗"),
        Image => ("Image", "", "▧"),
        Formula => ("Formula", "", "∑"),
        Alias => ("Alias", "", "Aa"),
        Undo => ("Undo", "Cmd-z", "↶"),
        Redo => ("Redo", "Cmd-shift-z", "↷"),
        New => ("New Page", "Cmd-n", "+"),
        Split => ("Split View", "Cmd-d", "◫"),
        Diary => ("Daily Notes", "", "▦"),
        InsertDay(_) => (label, "", "▦"),
        PickDay => ("Go to Date", "", "▦"),
        _ => (label, "", "›"),
    }
}

impl Desktop {
    pub(crate) fn template_action(
        &mut self,
        op: Op,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<()> {
        if self.daily.current.is_some()
            || self.disk.choosing
            || self.tabs.iter().flatten().any(|p| p.marked)
        {
            return Err(Error::Stale);
        }
        let view = self.active().id;
        let session = self.workspace.session(view)?;
        let d = session.doc();
        if daily::parse(d.title.trim()).is_some() {
            return Err(Error::Structure);
        }
        let s = session.view(view)?.selection.ok_or(Error::Range)?;
        if s.anchor != s.focus {
            return Err(Error::Range);
        }
        let block = s.focus.block;
        if matches!(op, Op::InsertTemplate) {
            let mut choices = self
                .templates
                .iter()
                .filter_map(|(&id, t)| {
                    t.current_name(session).ok().map(|name| TemplateChoice {
                        id,
                        label: format!("{name} · {id}"),
                        name,
                    })
                })
                .collect::<Vec<_>>();
            if choices.is_empty() {
                return Err(Error::Missing);
            }
            choices.sort_by(|a, b| (&a.name, a.id).cmp(&(&b.name, b.id)));
            self.start_commands(false, w, cx)?;
            self.field
                .as_mut()
                .and_then(|f| f.palette.as_mut())
                .ok_or(Error::Stale)?
                .templates = Some(choices);
            return Ok(());
        }
        let history = self
            .disk
            .store
            .as_ref()
            .ok_or(Error::Missing)?
            .history(None)
            .map_err(|_| Error::Stale)?;
        let access = &history.access;
        let mut protected = std::collections::BTreeSet::new();
        for grant in access.grants.values() {
            protected.insert(grant.task);
            protected.extend(grant.clips.iter().map(|clip| clip.block));
        }
        for (_, cross) in access.cross.values() {
            protected.extend(cross.dependencies.keys().copied());
            protected.insert(cross.task);
        }
        let graph = libraline_core::graph::Graph::new(self.workspace.documents());
        match op {
            Op::SaveTemplate => {
                let template =
                    libraline_editor::Template::capture(session, block, &protected, &graph)?;
                self.templates.insert(block, template);
                self.status = "Template ready · Choose Insert template in this page".into();
            }
            Op::UseTemplate(id) => {
                let edit = self
                    .templates
                    .get(&id)
                    .ok_or(Error::Stale)?
                    .insertion(session, block, &protected, &graph)?;
                self.workspace.edit(view, d.revision, vec![edit])?;
            }
            _ => return Err(Error::Range),
        }
        Ok(())
    }
}
