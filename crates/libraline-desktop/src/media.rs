//! All external navigation and file selection originate in explicit user commands.
use super::*;
use libraline_core::{Span, Style};
use libraline_editor::html::web_url;
use std::ops::Range;

pub enum Detail {
    Alias(libraline_core::graph::Target),
    Formula,
    Link,
    Image {
        asset: String,
        pending: Option<Raster>,
    },
}
pub struct Target {
    pub kind: Detail,
    block: Id,
    range: Range<usize>,
}
impl Target {
    pub fn alias(block: Id, range: Range<usize>, target: libraline_core::graph::Target) -> Self {
        Self {
            kind: Detail::Alias(target),
            block,
            range,
        }
    }
    pub fn label(&self) -> &'static str {
        match self.kind {
            Detail::Alias(_) => "Alias · Clear to use the current name",
            Detail::Formula => "LaTeX source",
            Detail::Link => "Label | https://…",
            Detail::Image { .. } => "Image description",
        }
    }
    pub fn edit(&self, value: &str, d: &libraline_core::Document) -> Result<Edit> {
        let text = match &self.kind {
            Detail::Alias(t) => Body(vec![t.span(value.to_string())]),
            Detail::Formula => Body(vec![Span::Formula(value.into())]),
            Detail::Image { asset, .. } => Body(vec![Span::Image {
                asset: asset.clone(),
                alt: value.into(),
            }]),
            Detail::Link => {
                // Preserve whitespace belonging to the label, including styled
                // spaces separating a pasted link from the following word.
                let (label, url) = value
                    .rsplit_once(" | ")
                    .or_else(|| value.rsplit_once('|'))
                    .ok_or(Error::Range)?;
                if label.trim().is_empty() {
                    return Err(Error::Range);
                }
                let href = web_url(url).ok_or(Error::Range)?;
                let mut old = d
                    .block(self.block)?
                    .content
                    .body
                    .slice(self.range.clone())?;
                if old.plain().trim() != label.trim() {
                    old = Body::from(label)
                }
                for span in &mut old.0 {
                    let Span::Text(_, m) = span else {
                        return Err(Error::Structure);
                    };
                    if m.code {
                        return Err(Error::Structure);
                    }
                    m.href = Some(href.clone())
                }
                old
            }
        };
        Ok(Edit::Replace(self.block, self.range.clone(), text))
    }
}

pub fn selected(d: &libraline_core::Document, s: Selection) -> Result<(Id, Range<usize>)> {
    let (a, b) = ordered(d, s)?;
    if a.block != b.block || matches!(d.block(a.block)?.content.style, Style::Code { .. }) {
        return Err(Error::Structure);
    }
    Ok((a.block, a.gap..b.gap))
}
fn matches_span(span: &Span, op: Op) -> bool {
    match span {
        Span::Text(_, m) => {
            matches!(op, Op::Link | Op::Unlink | Op::OpenLink) && m.href.is_some() && !m.code
        }
        Span::Image { .. } => matches!(op, Op::ImageAlt),
        Span::Formula(_) => matches!(op, Op::Formula),
        _ => false,
    }
}
pub fn target(
    d: &libraline_core::Document,
    s: Selection,
    op: Op,
) -> Result<(Id, Range<usize>, Body)> {
    let (block, mut range) = selected(d, s)?;
    let body = &d.block(block)?.content.body;
    if range.is_empty() {
        let mut pos = 0;
        for (i, span) in body.0.iter().enumerate() {
            let end = pos + span.width();
            if range.start >= pos && range.start <= end && matches_span(span, op) {
                range = pos..end;
                if let Span::Text(_, marks) = span {
                    let same =
                        |s: &&Span| matches!(s,Span::Text(_,m) if m.href==marks.href&&!m.code);
                    range.start -= body.0[..i]
                        .iter()
                        .rev()
                        .take_while(same)
                        .map(Span::width)
                        .sum::<usize>();
                    range.end += body.0[i + 1..]
                        .iter()
                        .take_while(same)
                        .map(Span::width)
                        .sum::<usize>();
                }
                break;
            }
            pos = end;
        }
    }
    let part = body.slice(range.clone())?;
    Ok((block, range, part))
}
pub fn href(body: &Body) -> Option<String> {
    let Span::Text(_, m) = body.0.first()? else {
        return None;
    };
    if body
        .0
        .iter()
        .all(|s| matches!(s,Span::Text(_,other) if !other.code && other.href==m.href))
    {
        web_url(m.href.as_deref()?)
    } else {
        None
    }
}

impl Desktop {
    pub fn show_field(
        &mut self,
        source: Option<Id>,
        detail: Option<Target>,
        value: String,
        cx: &mut Context<Self>,
    ) {
        self.show_field_with_margins(source, detail, value, (8., 5.), cx);
    }
    pub(super) fn show_field_with_margins(
        &mut self,
        source: Option<Id>,
        detail: Option<Target>,
        value: String,
        margins: (f32, f32),
        cx: &mut Context<Self>,
    ) {
        self.make_field(source, detail, value, margins, false, cx);
    }
    pub(super) fn show_title(&mut self, value: String, cx: &mut Context<Self>) {
        self.make_field(None, None, value, (0., 0.), true, cx);
    }
    pub(super) fn finish_title(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if let Some(f) = self.field.as_ref().filter(|f| f.title)
            && f.view
                .update(cx, |v, c| v.marked_text_range(w, c))
                .is_none()
        {
            self.act(Op::Apply, w, cx);
        }
    }
    fn make_field(
        &mut self,
        source: Option<Id>,
        detail: Option<Target>,
        value: String,
        margins: (f32, f32),
        title: bool,
        cx: &mut Context<Self>,
    ) {
        let mut doc = Document::new();
        doc.config.horizontal_layout = gpui_rich::model::style::HorizontalLayout::Fill;
        doc.config.fill_margins_pt = gpui_rich::model::style::Edges::xy(margins.0, margins.1);
        let mut body = InlineContent::empty();
        body.push_text(&value, InlineStyle::default());
        let local = doc.add_paragraph(body, Default::default());
        let view = if title {
            self.styled_editor(doc, true, cx)
        } else {
            editor(doc, cx)
        };
        let sel = DocumentSelection::Text {
            anchor: DocPos::top_level(local, 0),
            focus: DocPos::top_level(local, value.len()),
            goal_x: None,
            stored_marks: None,
            affinity: Affinity::Downstream,
        };
        view.update(cx, |v, cx| {
            v.dispatch_command(RichCommand::SetSelection(Some(Box::new(sel))), cx);
        });
        self.field = Some(Field {
            anchor: self
                .daily
                .blank
                .as_ref()
                .unwrap_or(&self.active().view)
                .read(cx)
                .query(gpui_rich::gpui::view::CaretBounds),
            window: Default::default(),
            title,
            overview: None,
            switcher: None,
            settings: false,
            excerpt: None,
            memory: None,
            date: None,
            review: None,
            palette: None,
            search: None,
            source,
            detail,
            revision: self.active().map.revision,
            view,
        });
    }
    pub fn edit_detail(&mut self, s: Selection, op: Op, cx: &mut Context<Self>) -> Result<()> {
        let d = self.workspace.session(self.active().id)?.doc();
        let (block, range, body) = target(d, s, op)?;
        let (kind, value) = match op {
            Op::Formula => {
                if body
                    .0
                    .iter()
                    .any(|s| !matches!(s, Span::Formula(_) | Span::Text(..)))
                {
                    return Err(Error::Structure);
                }
                (Detail::Formula, body.plain())
            }
            Op::Link => {
                if body
                    .0
                    .iter()
                    .any(|s| !matches!(s,Span::Text(_,m) if !m.code))
                {
                    return Err(Error::Structure);
                }
                (
                    Detail::Link,
                    format!(
                        "{} | {}",
                        body.plain(),
                        href(&body).unwrap_or_else(|| "https://".into())
                    ),
                )
            }
            Op::ImageAlt => {
                let [Span::Image { asset, alt }] = body.0.as_slice() else {
                    return Err(Error::Range);
                };
                (
                    Detail::Image {
                        asset: asset.clone(),
                        pending: None,
                    },
                    alt.clone(),
                )
            }
            _ => return Err(Error::Range),
        };
        self.show_field(None, Some(Target { kind, block, range }), value, cx);
        Ok(())
    }
    pub fn stage_image(
        &mut self,
        s: Selection,
        image: Raster,
        alt: String,
        cx: &mut Context<Self>,
    ) -> Result<()> {
        let (block, range) = selected(self.workspace.session(self.active().id)?.doc(), s)?;
        let kind = Detail::Image {
            asset: image.key.clone(),
            pending: Some(image),
        };
        self.show_field(None, Some(Target { kind, block, range }), alt, cx);
        Ok(())
    }
    pub fn pick_image(&self, s: Selection, w: &mut Window, cx: &mut Context<Self>) {
        let (id, rev) = (self.active().id, self.active().map.revision);
        let origin = self.active().view.entity_id();
        let chosen = cx.prompt_for_paths(gpui_kit::PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("Select a PNG or JPEG".into()),
        });
        cx.spawn_in(w, async move |weak, cx| {
            let Ok(Ok(Some(paths))) = chosen.await else {
                return;
            };
            let Some(path) = paths.into_iter().next() else {
                return;
            };
            let alt = path
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned();
            let image = cx
                .background_executor()
                .spawn(async move { Raster::read(&path) })
                .await;
            let _ = weak.update_in(cx, |h, w, cx| {
                if h.active().view.entity_id() != origin
                    || h.active().id != id
                    || h.active().map.revision != rev
                    || h.field.is_some()
                    || h.active().marked
                    || h.workspace
                        .session(id)
                        .and_then(|d| d.view(id))
                        .is_ok_and(|v| v.selection != Some(s))
                {
                    h.status = "Editing position changed. Choose the image again.".into()
                } else if image
                    .and_then(|img| h.stage_image(s, img, alt, cx))
                    .is_err()
                {
                    h.status = "Image unavailable. Select a valid PNG or JPEG.".into()
                }
                h.focus(w, cx);
                cx.notify()
            });
        })
        .detach();
    }
}

#[cfg(all(target_os = "macos", not(test)))]
pub fn clipboard_html() -> Option<String> {
    objc2_app_kit::NSPasteboard::generalPasteboard()
        .stringForType(&objc2_foundation::NSString::from_str("public.html"))
        .map(|s| s.to_string())
}
#[cfg(all(not(target_os = "macos"), not(test)))]
pub fn clipboard_html() -> Option<String> {
    None
}
