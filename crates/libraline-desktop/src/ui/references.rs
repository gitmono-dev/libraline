//! A collapsed section never scans the graph or changes the editor selection.
use super::*;
use crate::inline_link::Excerpt;
use gpui_kit::EntityId;
use libraline_core::graph::{Graph, Hit, Target};
use std::{collections::BTreeMap, rc::Rc};

#[derive(Clone)]
pub(crate) struct Source {
    excerpt: Excerpt,
    owner: EntityId,
    target: Target,
    revision: u64,
    source: Target,
    versions: Rc<BTreeMap<Id, u64>>,
}

impl Desktop {
    fn reference_ready(&self, owner: EntityId) -> bool {
        self.active().view.entity_id() == owner
            && self.active().root.is_none()
            && self.daily.current.is_none()
            && self.nav.is_none()
            && self.field.is_none()
            && self.bullet_menu.is_none()
            && self.daily.more.is_none()
            && self.menu.is_none()
            && !self.calendar.visible
            && self.daily.confirm.is_none()
            && self.daily.picker.is_none()
            && !self.disk.choosing
            && !self.disk.publishing
            && self.disk.confirm.is_none()
            && self.repository.is_none()
            && self.delegation.is_none()
            && !self.tabs.iter().flatten().any(|p| p.marked)
    }
    pub(crate) fn incoming(&self, target: Target) -> Vec<(Source, Hit)> {
        let graph = Graph::new(self.workspace.documents());
        let Some(revision) = self
            .workspace
            .documents()
            .find(|d| d.id == target.document)
            .map(|d| d.revision)
        else {
            return Vec::new();
        };
        if !graph.exists(target) {
            return Vec::new();
        }
        let revisions = Rc::new(
            self.workspace
                .documents()
                .map(|d| (d.id, d.revision))
                .collect::<BTreeMap<_, _>>(),
        );
        let owner = self.active().view.entity_id();
        let linked = graph.backlinks(target);
        // Only materialize previews for actual sources and their ancestor paths.
        if linked.is_empty() {
            return vec![];
        }
        let mut rows = vec![];
        let mut docs = self.workspace.documents().collect::<Vec<_>>();
        docs.sort_by_key(|d| d.id);
        for d in docs {
            let mut path: Vec<&libraline_core::Body> = Vec::new();
            for b in &d.blocks {
                path.truncate(b.depth);
                let source = Target::row(d.id, b.id);
                if linked.contains(&source) {
                    let hit = Hit {
                        target: source,
                        title: d.title.clone(),
                        path: path.iter().map(|body| graph.visible(body)).collect(),
                        preview: graph.visible(&b.content.body),
                    };
                    rows.push((
                        Source {
                            excerpt: Excerpt::new(&b.content.body, |t, a| graph.label(t, a)),
                            owner,
                            target,
                            revision,
                            source,
                            versions: revisions.clone(),
                        },
                        hit,
                    ));
                }
                path.push(&b.content.body);
            }
        }
        rows
    }
    pub(crate) fn follow_source(&mut self, link: Source, cx: &mut Context<Self>) -> Result<()> {
        if !self.reference_ready(link.owner) || self.references != Some(link.owner) {
            return Err(Error::Stale);
        }
        let d = self.workspace.session(self.active().id)?.doc();
        if d.id != link.target.document
            || d.revision != link.revision
            || *link.versions
                != self
                    .workspace
                    .documents()
                    .map(|s| (s.id, s.revision))
                    .collect::<BTreeMap<_, _>>()
        {
            return Err(Error::Stale);
        }
        let graph = Graph::new(self.workspace.documents());
        if !graph.exists(link.target) || !graph.backlinks(link.target).contains(&link.source) {
            return Err(Error::Stale);
        }
        self.jump(link.source, cx)
    }
    pub(super) fn references(
        &self,
        p: &Pane,
        id: Id,
        w: &Window,
        cx: &Context<Self>,
    ) -> impl IntoElement {
        let owner = p.view.entity_id();
        let open = self.references == Some(owner);
        let mut panel = div()
            .id("reference-section")
            .flex_none()
            .px_4()
            .text_sm()
            .text_color(rgb(0x536879))
            .bg(rgb(0xffffff));
        let links = if open {
            self.incoming(Target::page(id))
        } else {
            vec![]
        };
        let label = if open {
            format!("⌄  Linked References ({})", links.len())
        } else {
            "›  Linked References".to_owned()
        };
        let head = div()
            .id("toggle-links")
            .keyboard("Linked References")
            .cursor_pointer()
            .py_2()
            .hover(|s| s.text_color(rgb(0x137cbd)))
            .on_click(cx.listener(move |h, _, w, c| {
                if h.reference_ready(owner) {
                    h.mention_offset = 0;
                    h.mention = None;
                    h.references = if h.references == Some(owner) {
                        None
                    } else {
                        Some(owner)
                    };
                    h.focus(w, c);
                    c.notify();
                }
            }))
            .child(label);
        #[cfg(test)]
        let head = head.debug_selector(|| "toggle-links".into());
        panel = panel.child(head);
        if open {
            let mut body = div()
                .id("linked-sources")
                .overflow_y_scroll()
                .max_h(px((f32::from(w.viewport_size().height) * 0.26).min(235.)))
                .pb_2();
            let mut group = None;
            if links.is_empty() {
                body = body.child(
                    div()
                        .py_1()
                        .text_color(rgb(0x657a88))
                        .child("No linked references"),
                )
            }
            for (i, (source, hit)) in links.into_iter().enumerate() {
                if group != Some(hit.target.document) {
                    group = Some(hit.target.document);
                    body = body.child(
                        div()
                            .pt_2()
                            .pb_1()
                            .truncate()
                            .border_t_1()
                            .border_color(rgb(0xe1e8ed))
                            .text_color(rgb(0x137cbd))
                            .child(hit.title),
                    );
                }
                let item = div()
                    .id(("linked-source", i))
                    .keyboard(format!("Linked source {}", i + 1))
                    .pl_3()
                    .py_1()
                    .cursor_pointer()
                    .hover(|s| s.bg(rgb(0xf3f7fa)))
                    .when(!hit.path.is_empty(), |r| {
                        r.child(
                            div()
                                .text_xs()
                                .text_color(rgb(0x657a88))
                                .child(hit.path.join("  ›  ")),
                        )
                    })
                    .child(
                        div()
                            .text_color(rgb(0x202b33))
                            .child(source.excerpt.styled("•  ")),
                    )
                    .on_click(cx.listener(move |h, _, w, c| {
                        if !h.reference_ready(owner) {
                            return;
                        }
                        if h.follow_source(source.clone(), c).is_err() {
                            h.status = "References changed. Select a current result.".into();
                        }
                        h.focus(w, c);
                        c.notify();
                    }));
                #[cfg(test)]
                let item = item.debug_selector(move || format!("source-{i}"));
                body = body.child(item);
            }
            panel = panel.child(self.unlinked(body, id, cx));
        }
        panel
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Mention {
    owner: EntityId,
    target: Id,
    source: Target,
    range: std::ops::Range<usize>,
    versions: Rc<BTreeMap<Id, u64>>,
}

// Explicit links are excluded by their marks. Protect unmarked address ranges
// across adjacent runs too. A prose colon such as "Note:Alpha" is not a URL.
fn addresses(value: &str) -> Vec<std::ops::Range<usize>> {
    let known_scheme = |scheme: &str| {
        matches!(
            scheme.to_ascii_lowercase().as_str(),
            "http"
                | "https"
                | "ftp"
                | "file"
                | "data"
                | "mailto"
                | "tel"
                | "sms"
                | "geo"
                | "urn"
                | "news"
                | "about"
                | "blob"
                | "javascript"
                | "magnet"
                | "ssh"
                | "git"
                | "sip"
                | "sips"
                | "irc"
                | "ws"
                | "wss"
                | "webcal"
                | "doi"
                | "bitcoin"
                | "facetime"
                | "im"
                | "maps"
        )
    };
    let stop = |c: char| c.is_whitespace() || "。，、！？；：‘’“”【】（）<>\"".contains(c);
    let bytes = value.as_bytes();
    let mut out = vec![];
    let mut i = 0;
    let mut word = None;
    // Scan mailbox names independently: valid ASCII names can contain
    // URL-like fragments such as //, + or www.
    let mut local = None;
    for (at, b) in bytes.iter().copied().enumerate() {
        if b.is_ascii_alphanumeric() || b".!#$%&'*+/=?^_`{|}~-".contains(&b) {
            local.get_or_insert(at);
            continue;
        }
        if b == b'@'
            && let Some(from) = local
            && bytes.get(at + 1).is_some_and(u8::is_ascii_alphanumeric)
        {
            let len = bytes[at + 1..]
                .iter()
                .take_while(|ch| ch.is_ascii_alphanumeric() || b".-".contains(ch))
                .count();
            let host = value[at + 1..at + 1 + len].trim_end_matches('.');
            if host.contains('.') && host.split('.').all(|part| !part.is_empty()) {
                out.push(from..at + 1 + len);
            }
        }
        local = None;
    }
    let mut prose = Vec::new();
    let mail_count = out.len();
    let mut cursor = 0;
    while i < bytes.len() {
        while cursor < mail_count && out[cursor].end <= i {
            cursor += 1;
        }
        let c = value[i..].chars().next().unwrap();
        let suffix = &value[i..];
        let marker = if suffix.starts_with("//") {
            2
        } else if bytes[i..]
            .get(..4)
            .is_some_and(|p| p.eq_ignore_ascii_case(b"www."))
        {
            4
        } else {
            0
        };
        // RFC-style scheme names themselves can contain "www.".
        // Resolve that prefix before recognizing a bare host marker.
        let scheme_start = if marker == 4 {
            let n = bytes[i..]
                .iter()
                .take_while(|b| b.is_ascii_alphanumeric() || b"+-.".contains(b))
                .count();
            value[i + n..]
                .starts_with("://")
                .then_some(word.unwrap_or(i))
        } else {
            None
        };
        let start = if scheme_start.is_some() {
            scheme_start
        } else if marker != 0 {
            // A marker embedded in a mailbox name belongs to that
            // mailbox, unless a path, query or fragment makes it a URL.
            if cursor < mail_count && out[cursor].start <= i {
                let email = &out[cursor];
                // Never restart a URL within the domain of a mailbox.
                // For an embedded marker only an explicit continuation
                // (path, query, fragment, escape or numeric port) takes priority.
                let prefix = &value[email.start..i];
                let follows = bytes.get(email.end).is_some_and(|ch| {
                    b"/?#%".contains(ch)
                        || (*ch == b':' && bytes.get(email.end + 1).is_some_and(u8::is_ascii_digit))
                });
                let path = value
                    .get(i + marker..email.end)
                    .is_some_and(|s| s.contains(['/', '?', '#']));
                if prefix.contains('@') || (email.start < i && !follows && !path) {
                    i = email.end;
                    word = None;
                    continue;
                }
                // URL wins. Discard the speculative mail interval so
                // punctuation like '=' before the URL remains prose.
                out[cursor].start = i;
            }
            Some(i)
        } else if c == ':'
            && let Some(from) = word
            && value[i + 1..].chars().next().is_some_and(|ch| !stop(ch))
            && (suffix.starts_with("://") || known_scheme(&value[from..i]))
        {
            Some(from)
        } else {
            None
        };
        if let Some(start) = start {
            // An unmatched ')' can be URL data. End at a closing
            // delimiter only when the address itself was wrapped.
            let mut closing = Vec::new();
            let wrapper = prose.last().copied();

            // Treat unescaped Unicode punctuation as part of an IRI.
            // In prose, a final ideographic full stop separates sentences
            // unless the token continues with more address syntax.
            let mut parameter = false;
            let mut sentence = None;
            for ch in suffix.chars() {
                if ch.is_whitespace() || "<>\"".contains(ch) {
                    break;
                }
                // Look ahead at most one sentence. On rewind the next
                // address will only rescan that sentence, never the suffix.
                if sentence.is_some() && ch == '。' {
                    break;
                }
                // Only treat a new *wrapped* address as an independent
                // token after 。. A double slash alone is legal in a path.
                if sentence.is_some() && "([{（【“‘，；：".contains(ch) {
                    let rest = &value[i + ch.len_utf8()..];
                    let scheme = rest
                        .bytes()
                        .take_while(|b| b.is_ascii_alphanumeric() || b"+-.".contains(b))
                        .count();
                    if rest.starts_with("//")
                        || rest
                            .as_bytes()
                            .get(..4)
                            .is_some_and(|v| v.eq_ignore_ascii_case(b"www."))
                        || (rest.as_bytes().first().is_some_and(u8::is_ascii_alphabetic)
                            && (rest[scheme..].starts_with("://")
                                || (rest[scheme..].starts_with(':')
                                    && known_scheme(&rest[..scheme]))))
                    {
                        break;
                    }
                }
                if (matches!(ch, '/' | '?' | '#') && closing.is_empty())
                    || (ch == '%'
                        && bytes
                            .get(i + 1..i + 3)
                            .is_some_and(|v| v.iter().all(u8::is_ascii_hexdigit)))
                {
                    sentence = None;
                }
                parameter |= matches!(ch, '?' | '#');
                if !parameter && ch == '。' && closing.is_empty() && wrapper.is_none() {
                    sentence.get_or_insert(i);
                }
                if wrapper == Some(ch) && closing.last() != Some(&ch) {
                    break;
                }
                match ch {
                    '(' => closing.push(')'),
                    '[' => closing.push(']'),
                    '{' => closing.push('}'),
                    '（' => closing.push('）'),
                    '【' => closing.push('】'),
                    '“' => closing.push('”'),
                    '‘' => closing.push('’'),
                    _ if closing.last() == Some(&ch) => {
                        closing.pop();
                    }

                    _ => {}
                }
                if wrapper.is_some() && !closing.is_empty() && closing.last() != wrapper.as_ref() {
                    closing.pop();
                }
                i += ch.len_utf8();
            }
            i = sentence.unwrap_or(i);
            out.push(start..i);
            word = None;
            continue;
        }
        match c {
            '(' => prose.push(')'),
            '[' => prose.push(']'),
            '{' => prose.push('}'),
            '（' => prose.push('）'),
            '【' => prose.push('】'),
            '“' => prose.push('”'),
            '‘' => prose.push('’'),
            _ if prose.last() == Some(&c) => {
                prose.pop();
            }
            '\n' | '\r' => prose.clear(),
            _ => {}
        }
        if c.is_ascii_alphabetic() {
            word.get_or_insert(i);
        } else if !c.is_ascii_digit() && !"+-.".contains(c) {
            word = None;
        }
        i += c.len_utf8();
    }
    out.sort_unstable_by_key(|r| r.start);
    out
}
fn matches_in(content: &Content, title: &str) -> Vec<std::ops::Range<usize>> {
    use libraline_core::{Span, Style};
    use unicode_segmentation::UnicodeSegmentation;
    if title.trim().is_empty()
        || matches!(content.style, Style::Code { .. })
        || !matches!(content.kind, Kind::Paragraph | Kind::Task { .. })
    {
        return vec![];
    }
    // URLs may cross styled text boundaries, but candidates never do.
    let mut raw = String::new();
    for span in &content.body.0 {
        match span {
            Span::Text(text, marks) if marks.href.is_some() || marks.code => {
                raw.extend(std::iter::repeat_n(' ', text.len()))
            }
            Span::Text(text, _) => raw.push_str(text),
            _ => raw.push(' '),
        }
    }
    // Keep grapheme segmentation independent of the URL mask. Atomic
    // objects take one byte here and force a break on both sides.
    let mut original = String::with_capacity(raw.len());
    for span in &content.body.0 {
        match span {
            Span::Text(text, _) => original.push_str(text),
            _ => original.push('\0'),
        }
    }
    let mut boundary = vec![false; raw.len() + 1];
    for (i, _) in original.grapheme_indices(true) {
        boundary[i] = true;
    }
    boundary[raw.len()] = true;
    let urls = addresses(&raw);
    let mut cursor = 0;
    let mut byte_offset = 0;
    let mut offset = 0;
    let mut result = vec![];
    for span in &content.body.0 {
        if let Span::Text(value, marks) = span
            && *marks == Marks::default()
        {
            if value.len() < title.len() {
                offset += span.width();
                byte_offset += value.len();
                continue;
            }
            let ends = value
                .grapheme_indices(true)
                .map(|(i, _)| i)
                .chain(std::iter::once(value.len()))
                .collect::<Vec<_>>();

            // Knuth-Morris-Pratt keeps overlapping literal hits and
            // scans a repeated prefix only once. Both gap cursors advance.
            let needle = title.as_bytes();
            let mut failure = vec![0; needle.len()];
            let advance = |mut len: usize, byte: u8, table: &[usize]| {
                while len > 0 && byte != needle[len] {
                    len = table[len - 1];
                }
                len + usize::from(byte == needle[len])
            };
            for k in 1..needle.len() {
                failure[k] = advance(failure[k - 1], needle[k], &failure);
            }
            let (mut matched, mut i, mut end) = (0, 0, 0);
            for (k, byte) in value.bytes().enumerate() {
                matched = advance(matched, byte, &failure);
                if matched != needle.len() {
                    continue;
                }
                let start = k + 1 - matched;
                matched = failure[matched - 1];
                while ends[i] < start {
                    i += 1;
                }
                while ends[end] < k + 1 {
                    end += 1;
                }
                if ends[i] != start || ends[end] != k + 1 {
                    continue;
                }
                let start = byte_offset + start;
                if !boundary[start] || !boundary[start + title.len()] {
                    continue;
                }
                while cursor < urls.len() && urls[cursor].end <= start {
                    cursor += 1;
                }
                if urls
                    .get(cursor)
                    .is_some_and(|url| url.start < start + title.len())
                {
                    continue;
                }
                result.push(offset + i..offset + end);
            }
        }
        byte_offset += match span {
            Span::Text(text, _) => text.len(),
            _ => 1,
        };
        offset += span.width();
    }
    result
}
impl Desktop {
    #[cfg(test)]
    pub(crate) fn mentions(&self, id: Id) -> Vec<(Mention, String)> {
        self.mention_page(id, self.mention_offset).1
    }
    fn mention_page(&self, id: Id, offset: usize) -> (usize, Vec<(Mention, String)>) {
        let mut count = 0;

        let brief = |t: &str| {
            let mut chars = t.chars();
            let mut s = chars.by_ref().take(80).collect::<String>();
            if chars.next().is_some() {
                s.push('…');
            }
            s
        };
        let owner = self.active().view.entity_id();
        let mut hits = vec![];
        let Some(d) = self.workspace.documents().find(|d| d.id == id) else {
            return (0, hits);
        };
        let versions: Rc<BTreeMap<Id, u64>> = Rc::new(
            self.workspace
                .documents()
                .map(|d| (d.id, d.revision))
                .collect(),
        );
        for source in self.workspace.documents().filter(|s| s.id != id) {
            for block in &source.blocks {
                let ranges = matches_in(&block.content, &d.title);
                let skip = offset.saturating_sub(count);
                count += ranges.len();
                if skip >= ranges.len() || hits.len() >= 50 {
                    continue;
                }
                use unicode_segmentation::UnicodeSegmentation;
                let mut units = vec![];
                for span in &block.content.body.0 {
                    match span {
                        libraline_core::Span::Text(text, _) => units.extend(text.graphemes(true)),
                        _ => units.push(span.label()),
                    }
                }
                for range in ranges.into_iter().skip(skip).take(50 - hits.len()) {
                    let before = units[range.start.saturating_sub(20)..range.start].concat();
                    let after = units[range.end..(range.end + 20).min(units.len())].concat();
                    let description = format!(
                        "{} · {} · {}–{}  ·  {before}⟦{}⟧{after}",
                        brief(&source.title),
                        block.id,
                        range.start + 1,
                        range.end,
                        brief(&d.title)
                    );
                    hits.push((
                        Mention {
                            owner,
                            target: id,
                            source: Target::row(source.id, block.id),
                            range,
                            versions: versions.clone(),
                        },
                        description,
                    ));
                }
            }
        }
        let last = count.saturating_sub(1) / 50 * 50;
        if offset > last {
            return self.mention_page(id, last);
        }
        (count, hits)
    }
    pub(crate) fn current_mention(&self, m: &Mention) -> bool {
        self.references == Some(m.owner)
            && self.reference_ready(m.owner)
            && self
                .workspace
                .session(self.active().id)
                .is_ok_and(|s| s.doc().id == m.target)
            && self
                .workspace
                .documents()
                .map(|d| (d.id, d.revision))
                .collect::<BTreeMap<_, _>>()
                == *m.versions
    }
    pub(crate) fn apply_mention(&mut self, m: &Mention, cx: &mut Context<Self>) -> Result<()> {
        if self.mention.as_ref() != Some(m) || !self.current_mention(m) {
            return Err(Error::Stale);
        }
        let db = self.disk.store.as_ref().ok_or(Error::Missing)?;
        if db.stopped() || !self.disk.pending.is_empty() || !self.disk.uncertain.is_empty() {
            return Err(Error::Dirty);
        }
        let target = self.workspace.session(self.active().id)?;
        let src = self
            .tabs
            .iter()
            .map(|tab| tab[0].id)
            .find(|v| {
                self.workspace
                    .session(*v)
                    .is_ok_and(|s| s.doc().id == m.source.document)
            })
            .ok_or(Error::Stale)?;
        let source = self.workspace.session(src)?;
        let row = m.source.block.ok_or(Error::Missing)?;
        if target.dirty()
            || source.dirty()
            || self.disk.failed.contains(&m.target)
            || self.disk.failed.contains(&m.source.document)
        {
            return Err(Error::Dirty);
        }
        let page = Target::page(m.target);
        if !matches_in(&source.doc().block(row)?.content, &target.doc().title).contains(&m.range) {
            return Err(Error::Stale);
        }
        let saved = db.targets().map_err(|_| Error::Dirty)?;
        if !saved.contains(&page) || !saved.contains(&m.source) {
            return Err(Error::Stale);
        }
        self.workspace.edit(
            src,
            source.doc().revision,
            vec![Edit::Replace(
                row,
                m.range.clone(),
                libraline_core::Body(vec![page.span(String::new())]),
            )],
        )?;
        self.mention = None;
        self.jump(m.source, cx)
    }
    fn unlinked(
        &self,
        mut body: gpui_kit::Stateful<gpui_kit::Div>,
        id: Id,
        cx: &Context<Self>,
    ) -> gpui_kit::Stateful<gpui_kit::Div> {
        if self.status.starts_with("Could not link ·")
            || self.status.starts_with("References changed.")
        {
            body = body.child(
                div()
                    .py_1()
                    .text_color(rgb(0x8a5314))
                    .child(self.status.clone()),
            );
        }
        let requested = self.mention_offset;
        let (count, mentions) = self.mention_page(id, requested);
        let offset = requested.min(count.saturating_sub(1) / 50 * 50);
        let mut head = div()
            .pt_3()
            .pb_1()
            .text_color(rgb(0x137cbd))
            .child(format!("Unlinked References ({count}) · Target {id}"));
        if count > 50 || offset > 0 {
            let page = |label: &'static str, next| {
                div()
                    .id(label)
                    .keyboard(label)
                    .cursor_pointer()
                    .px_2()
                    .child(label)
                    .on_click(cx.listener(move |h, _, w, c| {
                        if h.mention_offset == requested {
                            h.mention = None;
                            h.mention_offset = next;
                            h.focus(w, c);
                            c.notify();
                        }
                    }))
            };
            let mut nav = div().flex().items_center().child(format!(
                "{} / {}",
                offset / 50 + 1,
                count.div_ceil(50).max(1)
            ));
            if offset > 0 {
                nav = nav.child(page(
                    "Previous mentions",
                    offset
                        .saturating_sub(50)
                        .min(count.saturating_sub(1) / 50 * 50),
                ));
            }
            if count > offset + 50 {
                nav = nav.child(page("Next mentions", offset + 50));
            }
            head = head.child(nav);
        }
        body = body.child(head);
        for (i, (m, label)) in mentions.into_iter().enumerate() {
            let confirm = self.mention.as_ref() == Some(&m);
            let choose = div()
                .id(("mention", i))
                .keyboard(format!("Link mention {}", i + 1))
                .cursor_pointer()
                .py_1()
                .px_2()
                .rounded_sm()
                .bg(rgb(if confirm { 0x137cbd } else { 0xe5f1fa }))
                .text_color(rgb(if confirm { 0xffffff } else { 0x106ba3 }))
                .child(if confirm { "Confirm link" } else { "Link" })
                .on_click(cx.listener(move |h, _, w, c| {
                    if !h.current_mention(&m) {
                        h.mention = None;
                        h.status = "References changed. Review the new matches.".into();
                    } else if !confirm {
                        if h.status.starts_with("Could not link ·")
                            || h.status.starts_with("References changed.")
                        {
                            h.status.clear();
                        }
                        h.mention = Some(m.clone());
                    } else if let Err(e) = h.apply_mention(&m, c) {
                        h.mention = None;
                        h.status = format!("Could not link · {e}. Wait for saving and try again.");
                    }
                    h.focus(w, c);
                    c.notify();
                }));
            #[cfg(test)]
            let choose = choose.debug_selector(move || format!("mention-{i}"));
            let mut row = div()
                .flex()
                .items_center()
                .gap_2()
                .py_1()
                .child(div().flex_1().min_w_0().child(label))
                .child(choose);
            if confirm {
                row = row.child(
                    div()
                        .id("cancel-mention")
                        .keyboard("Cancel link")
                        .cursor_pointer()
                        .child("Cancel")
                        .on_click(cx.listener(|h, _, w, c| {
                            h.mention = None;
                            h.focus(w, c);
                            c.notify()
                        })),
                );
            }
            body = body.child(row);
        }
        body
    }
}

#[test]
fn mention_ranges_and_exclusions() {
    use libraline_core::{Body, Span, Style};
    let plain = |v: &str| Span::Text(v.into(), Marks::default());
    let mut content = Content {
        body: Body(vec![
            plain("海岸海岸 a\u{301} bb "),
            plain("海"),
            plain("岸"),
            Span::Text(
                "海岸".into(),
                Marks {
                    bold: true,
                    ..Default::default()
                },
            ),
            Span::Text(
                "海岸".into(),
                Marks {
                    href: Some("https://example.org".into()),
                    ..Default::default()
                },
            ),
            Span::Formula("海岸".into()),
            Span::Image {
                asset: "asset".into(),
                alt: "海岸".into(),
            },
            Span::Page {
                document: Id::encode([1; 12]),
                label: "海岸".into(),
            },
            plain("https://example.org/海岸 www.site.org/海岸"),
        ]),
        ..Default::default()
    };
    assert_eq!(matches_in(&content, "海岸"), [0..2, 2..4]);
    assert_eq!(
        matches_in(&content, "a\u{301}"),
        std::slice::from_ref(&(5..6))
    );
    for s in ["a", "\u{301}", "BB", "岸海岸x", "  ", ""] {
        assert!(matches_in(&content, s).is_empty())
    }
    content.style = Style::Code {
        language: "rust".into(),
    };
    assert!(matches_in(&content, "海岸").is_empty());
}

#[test]
fn mention_url_boundaries() {
    let find = |text: &str, title: &str| {
        matches_in(
            &Content {
                body: text.into(),
                ..Default::default()
            },
            title,
        )
    };
    assert_eq!(
        find("海岸，详情见https://example.org/海岸。海岸", "海岸").len(),
        2
    );
    assert_eq!(
        find("海岸https://example.org/海岸", "海岸"),
        std::slice::from_ref(&(0..2))
    );
    assert!(
        find(
            "data:text/plain,Alpha tel:Alpha mailto:Alpha www.Alpha.org",
            "Alpha"
        )
        .is_empty()
    );
    assert!(find("see https://example.org", "see https").is_empty());
    assert_eq!(find("@海岸", "海岸"), std::slice::from_ref(&(1..3)));
    assert!(find("//example.org/Alpha", "Alpha").is_empty());
    assert_eq!(find("Alpha:　说明", "Alpha"), std::slice::from_ref(&(0..5)));
    assert_eq!(
        find("Station(https://example.org)", "Station"),
        std::slice::from_ref(&(0..7))
    );
    assert_eq!(find("@home", "@home"), std::slice::from_ref(&(0..5)));
    use libraline_core::{Body, Span};
    let split = Content {
        body: Body(vec![
            Span::Text(
                "https://example.org/".into(),
                Marks {
                    bold: true,
                    ..Default::default()
                },
            ),
            Span::Text("Alpha".into(), Marks::default()),
        ]),
        ..Default::default()
    };
    assert!(matches_in(&split, "Alpha").is_empty());
    assert_eq!(find("(https://example.org)海岸", "海岸").len(), 1);
    assert!(find("https://example.org/(Alpha)/Beta", "Beta").is_empty());
    for marks in [
        Marks {
            bold: true,
            ..Default::default()
        },
        Marks {
            code: true,
            ..Default::default()
        },
        Marks {
            href: Some("https://example.org".into()),
            ..Default::default()
        },
    ] {
        let combining = Content {
            body: Body(vec![
                Span::Text("a".into(), Marks::default()),
                Span::Text("\u{301}".into(), marks),
            ]),
            ..Default::default()
        };
        assert!(matches_in(&combining, "a").is_empty());
    }
    assert_eq!(find("海岸(a@b.com) 海岸,a@b.com 海岸@", "海岸").len(), 3);
    assert_eq!(
        find("[https://example.org]Alpha Alpha:Beta Note:Alpha", "Alpha").len(),
        3
    );
    assert!(find("a@Alpha.com", "Alpha").is_empty());
    assert!(
        find(
            "https://example.org/search?q=x)Alpha&limit=10 Alpha!team@example.org",
            "Alpha"
        )
        .is_empty()
    );
    assert!(
        find(
            "'https://example.org/O'Reilly/Alpha' Alpha.www.team@example.org",
            "Alpha"
        )
        .is_empty()
    );
    assert_eq!(
        find(
            "Alpha=https://example.org/@user Alpha=www.example.org/@user",
            "Alpha"
        )
        .len(),
        2
    );
    assert!(find("Alpha//ops@example.org", "Alpha").is_empty());
    assert_eq!(
        find(
            "(Alpha.www.team@example.org)Beta Alpha.www.team@example.org,Beta",
            "Beta"
        )
        .len(),
        2
    );
    assert_eq!(
        find("Alpha=www.example.org/@user.", "Alpha"),
        std::slice::from_ref(&(0..5))
    );
    assert!(find("//user@example.org/Alpha", "Alpha").is_empty());
    let explicit = Content {
        body: Body(vec![
            Span::Text(
                "https://example.org".into(),
                Marks {
                    href: Some("https://example.org".into()),
                    ..Default::default()
                },
            ),
            Span::Text("Alpha".into(), Marks::default()),
        ]),
        ..Default::default()
    };
    assert_eq!(matches_in(&explicit, "Alpha").len(), 1);
    assert!(
        find(
            "//example.org/?to=a@b.com&next=Alpha www.example.org/?to=a@b.com&next=Alpha",
            "Alpha"
        )
        .is_empty()
    );
    assert_eq!(
        find("Alpha=www.example.org/?to=a@b.com&next=Alpha", "Alpha"),
        std::slice::from_ref(&(0..5))
    );
    assert_eq!(find("(Alpha//ops@example.org)Beta", "Beta").len(), 1);
    assert!(
        find(
            "//user@cdn.example%2Eorg/Alpha Alpha.www.team@example.org: 说明",
            "Alpha"
        )
        .is_empty()
    );
    assert!(find("Alpha@www.example.org(Beta)", "Alpha").is_empty());
    assert_eq!(find("Alpha@www.example.org(Beta)", "Beta").len(), 1);
    assert!(find("https://example.org/search?q=甲，Alpha&lang=zh", "Alpha").is_empty());
    assert_eq!(
        find("（https://example.org?q=中文，中文）Alpha", "Alpha").len(),
        1
    );
    for (a, b) in [
        ('（', '）'),
        ('【', '】'),
        ('“', '”'),
        ('‘', '’'),
        ('(', ')'),
        ('[', ']'),
        ('{', '}'),
    ] {
        let url = format!("{a}https://example.org/search?q={a}甲{b}Alpha&lang=zh{b}Alpha");
        assert_eq!(find(&url, "Alpha").len(), 1);
    }
    assert!(
        find(
            "https://example.org/专题（甲）/Alpha?lang=zh https://example.org/甲。乙/Alpha",
            "Alpha"
        )
        .is_empty()
    );
    assert!(find("https://one.example。另见（www.Alpha.com）", "Alpha").is_empty());
    assert_eq!(
        find("https://one.example。Alpha（https://two.example）", "Alpha").len(),
        1
    );
    assert!(find("https://example.org/甲。Alpha//images/logo.png", "Alpha").is_empty());
    assert_eq!(
        find("https://one.example。Alpha（data:text/plain,ok）", "Alpha").len(),
        1
    );
    assert!(find("https://example.org/甲。乙(Note:Alpha)/file", "Alpha").is_empty());
    assert_eq!(
        find("https://one.example。Alpha（1+1=2）", "Alpha").len(),
        1
    );
    for prose in [
        "https://one.example。Alpha（2026/01）",
        "https://one.example。Alpha占50%",
        "https://one.example。Alpha（mailto:a@b.com?x=1）",
        "（见https://example.org）Alpha",
        "【来源：https://example.org】Alpha",
        "【来源： https://example.org】Alpha",
        "Alpha-www.example.org/?to=a@b.com",
    ] {
        assert_eq!(find(prose, "Alpha").len(), 1, "{prose}");
    }
    assert_eq!(find("[https://example.org/?q=(]Alpha", "Alpha").len(), 1);
    assert!(find(&"www.a.com。".repeat(10_000), "www").is_empty());
    assert!(find("org.www.reader://open/42 ORG.WWW.t://x", "org").is_empty());
    assert!(find(&"a".repeat(2_000_000), &("a".repeat(1_000_000) + "b")).is_empty());
    assert_eq!(find("aaaa", "aaa"), [0..3, 1..4]);
    assert_eq!(find(&"海".repeat(10000), "海").len(), 10000);
}

// LL-91
// An edge lies on a cycle exactly when its endpoints belong to the
// same strongly connected component. Two iterative DFS passes keep
// reference chains off the call stack. Index both child and reference edges,
// never materializes referenced bodies in the preview.
fn block_components<'a>(
    docs: impl Iterator<Item = &'a libraline_core::Document>,
) -> BTreeMap<Target, Target> {
    let mut forward = BTreeMap::<Target, Vec<Target>>::new();
    let mut reverse = BTreeMap::<Target, Vec<Target>>::new();
    for d in docs {
        let mut ancestors = Vec::new();
        for row in &d.blocks {
            let src = Target::row(d.id, row.id);
            ancestors.truncate(row.depth);
            if let Some(&parent) = ancestors.last() {
                forward.entry(parent).or_default().push(src);
                reverse.entry(src).or_default().push(parent);
            }
            ancestors.push(src);
            for dst in row
                .content
                .body
                .0
                .iter()
                .filter_map(Target::of)
                .filter(|t| t.block.is_some())
            {
                forward.entry(src).or_default().push(dst);
                reverse.entry(dst).or_default().push(src);
            }
        }
    }
    let mut seen = std::collections::BTreeSet::new();
    let mut order = Vec::new();
    let mut stack = Vec::new();
    for &start in forward.keys() {
        stack.push((start, false));
        while let Some((v, done)) = stack.pop() {
            if done {
                order.push(v);
            } else if seen.insert(v) {
                stack.push((v, true));
                stack.extend(forward.get(&v).into_iter().flatten().map(|&w| (w, false)));
            }
        }
    }
    let mut group = BTreeMap::new();
    let mut visit = Vec::new();
    for &start in order.iter().rev() {
        visit.push(start);
        while let Some(v) = visit.pop() {
            if seen.remove(&v) {
                group.insert(v, start);
                visit.extend(reverse.get(&v).into_iter().flatten().copied());
            }
        }
    }
    group
}
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Scope {
    Subtree,
    Path,
    Children,
}
#[derive(Clone)]
pub(crate) struct Preview {
    owner: EntityId,
    origin: Target,
    selection: Selection,
    target: Target,
    alias: String,
    pub(crate) scope: Scope,
    cache: Rc<std::cell::RefCell<PreviewCache>>,
}
#[derive(Default)]
struct PreviewCache {
    versions: Vec<(Id, u64)>,
    scopes: [Option<Rc<Snapshot>>; 3],
}
pub(crate) struct Snapshot {
    pub(crate) title: String,
    pub(crate) rows: Vec<(usize, Excerpt)>,
    pub(crate) truncated: bool,
}
impl Desktop {
    fn preview_origin(&self) -> Result<(Target, Selection, Target, String)> {
        if self.daily.unbound() {
            return Err(Error::Stale);
        }
        let view = self.active().id;
        let s = self.workspace.session(view)?;
        let selection = s.view(view)?.selection.ok_or(Error::Range)?;
        let d = s.doc();
        let block = selection.focus.block;
        let (_, target, alias) = links::under(&d.block(block)?.content.body, selection)?;
        target.block.ok_or(Error::Range)?;
        Ok((Target::row(d.id, block), selection, target, alias))
    }
    pub(crate) fn open_preview(&mut self) -> Result<()> {
        if self.disk.store.is_none()
            || self.disk.choosing
            || self.daily.composing
            || self.calendar.visible
            || self.repository.is_some()
            || self.tabs.iter().flatten().any(|p| p.marked)
        {
            return Err(Error::Stale);
        }
        let (origin, selection, target, alias) = self.preview_origin()?;
        self.preview = Some(Rc::new(Preview {
            owner: self.active().view.entity_id(),
            origin,
            selection,
            target,
            alias,
            scope: Scope::Subtree,
            cache: Default::default(),
        }));
        Ok(())
    }
    pub(crate) fn preview_snapshot(&self, p: &Preview) -> Result<Rc<Snapshot>> {
        if p.owner != self.active().view.entity_id()
            || self.preview_origin().ok()
                != Some((p.origin, p.selection, p.target, p.alias.clone()))
        {
            return Err(Error::Stale);
        }
        if p.target == p.origin {
            return Err(Error::Structure);
        }
        // The selection check above must also run on a cache hit. Keep
        // only the three rendered scopes of this open preview. Any edit
        // can change a label or break a cycle in another document.
        let mut cache = p.cache.borrow_mut();
        let versions = || self.workspace.documents().map(|d| (d.id, d.revision));
        if !versions().eq(cache.versions.iter().copied()) {
            cache.versions = versions().collect();
            cache.scopes = Default::default();
        }
        let slot = &mut cache.scopes[p.scope as usize];
        if let Some(data) = slot {
            return Ok(data.clone());
        }
        let d = self
            .workspace
            .documents()
            .find(|d| d.id == p.target.document)
            .ok_or(Error::Missing)?;
        let id = p.target.block.ok_or(Error::Missing)?;
        let mut range = d.subtree(id)?;
        let mut positions = vec![];
        if p.scope == Scope::Path {
            let mut ancestor = d.parent(id)?;
            while let Some(a) = ancestor {
                positions.push(d.index(a)?);
                ancestor = d.parent(a)?;
            }
            positions.reverse();
        } else if p.scope == Scope::Children {
            range.start += 1;
        }
        let truncated = positions.len() + range.len() > 200;
        positions.extend(range.take(200usize.saturating_sub(positions.len())));
        // Plain text and empty scopes never need a workspace graph.
        let graph = std::cell::LazyCell::new(|| Graph::new(self.workspace.documents()));
        let group = std::cell::LazyCell::new(|| block_components(self.workspace.documents()));
        let mut rows = vec![];
        for i in positions.into_iter().take(200) {
            let b = &d.blocks[i];
            let row = Target::row(d.id, b.id);
            let mut excerpt = Excerpt::new(&b.content.body, |t, alias| {
                if t.block.is_some() && group.get(&row).is_some_and(|id| Some(id) == group.get(&t))
                {
                    "[Circular reference]".into()
                } else {
                    graph.label(t, alias)
                }
            });
            if excerpt.text.is_empty() {
                excerpt.text.push_str("Empty block");
            }
            rows.push((b.depth, excerpt));
        }
        let data = Rc::new(Snapshot {
            title: d.title.clone(),
            rows,
            truncated,
        });
        *slot = Some(data.clone());
        Ok(data)
    }
    pub(crate) fn preview_action(
        &mut self,
        p: &Rc<Preview>,
        action: &'static str,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.preview.as_ref().is_some_and(|cur| Rc::ptr_eq(cur, p)) {
            return;
        }
        if action != "Close" && self.preview_snapshot(p).is_err() {
            return;
        }
        match action {
            "Close" => self.preview = None,
            "Open original" => {
                if self.jump(p.target, cx).is_err() {
                    cx.notify();
                    return;
                }
                self.preview = None;
                self.sync(cx);
            }
            _ => {
                let scope = match action {
                    "With path" => Scope::Path,
                    "Children" => Scope::Children,
                    _ => Scope::Subtree,
                };
                self.preview = Some(Rc::new(Preview {
                    scope,
                    ..(**p).clone()
                }));
            }
        }
        self.focus(w, cx);
        cx.notify();
    }
    pub(super) fn preview_panel(&self, p: &Rc<Preview>, cx: &Context<Self>) -> gpui_kit::Div {
        let snapshot = self.preview_snapshot(p);
        let mut root = div()
            .size_full()
            .flex()
            .flex_col()
            .p_3()
            .text_sm()
            .bg(rgb(0xffffff))
            .text_color(rgb(0x202b33))
            .track_focus(&self.nav_focus)
            .capture_key_down(cx.listener(Self::key));
        root = self.safety_bars(root, cx);
        let mut tools = bar().id("preview-actions").overflow_x_scroll();
        for (name, active) in [
            ("Close", false),
            ("Subtree", p.scope == Scope::Subtree),
            ("With path", p.scope == Scope::Path),
            ("Children", p.scope == Scope::Children),
            ("Open original", false),
        ] {
            if name != "Close" && snapshot.is_err() {
                continue;
            }
            let token = p.clone();
            tools = tools.child(
                div()
                    .id(name)
                    .keyboard(name)
                    .cursor_pointer()
                    .px_2()
                    .py_1()
                    .rounded_md()
                    .when(active, |s| s.bg(rgb(0xdceefa)))
                    .child(name)
                    .on_click(cx.listener(move |h, _, w, c| h.preview_action(&token, name, w, c))),
            );
        }
        root = root
            .child("Block preview · Read only · Esc to close")
            .child(tools);
        let data = match snapshot {
            Ok(v) => v,
            Err(Error::Structure) => return root.child("Circular reference"),
            Err(Error::Stale) => return root.child("Source changed. Close and preview again."),
            Err(_) => return root.child("Broken reference"),
        };
        if !p.alias.is_empty() {
            root = root.child(div().truncate().child(p.alias.clone()));
        }
        if p.scope == Scope::Path {
            root = root.child(div().truncate().child(data.title.clone()));
        }
        if data.truncated {
            root = root.child("Showing the first 200 blocks.");
        }
        if data.rows.is_empty() {
            return root.child("No children");
        }
        let mut list = div()
            .id("preview-rows")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll();
        let base = data.rows.iter().map(|(depth, _)| *depth).min().unwrap_or(0);
        for (depth, text) in &data.rows {
            list = list.child(
                div()
                    .pl(px((depth - base).min(12) as f32 * 12.))
                    .py_1()
                    .child(text.styled("•  ")),
            );
        }
        root.child(list)
    }
}
