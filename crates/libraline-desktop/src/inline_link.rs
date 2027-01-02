//! Draw references on the text baseline while retaining one atomic editor position.
use super::appearance::WritingFont;
use gpui_kit::{App, ShapedLine, TextAlign, TextRun, Window, px, rgb};
use gpui_rich::{
    gpui::extension::{
        CustomRenderOutput, InlineMeasureContext, InlineRenderContext, InlineRenderer,
    },
    layout::{geometry::pt_to_px, shaper::InlineBoxMetrics},
    model::inline::InlineSpec,
};

pub const PAGE: u32 = 0x126ba2;
pub const BRACKET: u32 = 0xa7b6c2;
pub const WEB: u32 = 0x337ab7;

/// Daily titles remain canonical in storage, search and graph identity.
pub fn page_label(title: &str) -> &str {
    if super::daily::parse(title).is_some() {
        title.strip_prefix("Daily · ").unwrap_or(title)
    } else {
        title
    }
}
pub fn display_label(
    target: libraline_core::graph::Target,
    alias: &str,
    resolved: String,
) -> String {
    if target.block.is_none() && alias.is_empty() {
        page_label(&resolved).to_owned()
    } else {
        resolved
    }
}

type Position = gpui_kit::Point<gpui_kit::Pixels>;

#[derive(PartialEq, Eq)]
pub enum Destination {
    Reference(libraline_core::graph::Target),
    Web(String),
}

pub struct Press {
    pub position: Position,
    pub revision: u64,
    pub link: Destination,
}

impl Press {
    pub fn moved(&self, position: Position) -> bool {
        let delta = position - self.position;
        delta.x.abs() > px(3.) || delta.y.abs() > px(3.)
    }
}

pub fn hit(
    view: &gpui_rich::gpui::view::RichDocumentView,
    anchors: &[(
        gpui_kit::Bounds<gpui_kit::Pixels>,
        libraline_core::graph::Target,
    )],
    position: Position,
) -> Option<Destination> {
    use gpui_rich::{gpui::view::HitTestPoint, layout::flow::HitTargetKind};
    if let Some((_, target)) = anchors.iter().find(|(b, _)| b.contains(&position)) {
        return Some(Destination::Reference(*target));
    }
    match view.query(HitTestPoint(position))?.kind {
        HitTargetKind::Link { url, .. } => Some(Destination::Web(url)),
        _ => None,
    }
}

pub struct Reference;
impl InlineSpec for Reference {
    const KIND: &'static str = "libraline.reference";
    // Only the visual label is projected here. The canonical target stays in the core span.
    type Data = (String, bool);
}

pub struct Renderer(pub WritingFont);
impl Renderer {
    fn shape(&self, data: &(String, bool), pt: f32, zoom: f32, w: &Window) -> ShapedLine {
        let (label, page) = data;
        let font = self
            .0
            .resolve(self.0.family, 400, false)
            .unwrap_or_else(|| gpui_kit::font(self.0.family));
        let run = |len, color| TextRun {
            len,
            font: font.clone(),
            color: rgb(color).into(),
            background_color: None,
            underline: None,
            strikethrough: None,
        };
        let label = label.replace(['\r', '\n'], " ");
        let (text, runs) = if *page {
            (
                format!("[[{label}]]"),
                vec![run(2, BRACKET), run(label.len(), PAGE), run(2, BRACKET)],
            )
        } else {
            let len = label.len();
            (label, vec![run(len, PAGE)])
        };
        w.text_system()
            .shape_line(text.into(), px(pt_to_px(pt, zoom)), &runs, None)
    }
}
impl InlineRenderer for Renderer {
    type Spec = Reference;
    fn measure(&self, c: InlineMeasureContext<'_, (String, bool)>, w: &Window) -> InlineBoxMetrics {
        let line = self.shape(c.data(), c.font_size_pt(), c.zoom(), w);
        InlineBoxMetrics::baseline_with_depth(
            line.width.into(),
            (line.ascent + line.descent).into(),
            line.descent.into(),
        )
    }
    fn render(
        &self,
        c: InlineRenderContext<'_, (String, bool)>,
        w: &mut Window,
        _: &mut App,
    ) -> Option<CustomRenderOutput> {
        let line = self.shape(c.data(), c.font_size_pt(), c.zoom(), w);
        Some(CustomRenderOutput::DirectPaint(Box::new(
            move |bounds, _, w, cx| {
                let _ = line.paint(
                    bounds.origin,
                    bounds.size.height,
                    TextAlign::Left,
                    None,
                    w,
                    cx,
                );
            },
        )))
    }
    fn plain_text(&self, (label, page): &(String, bool)) -> Option<String> {
        Some(if *page {
            format!("[[{label}]]")
        } else {
            label.clone()
        })
    }
}

// Read-only summaries use the same colours without parsing literal "[[...]]" as a link.
#[derive(Clone, Default)]
pub struct Excerpt {
    pub text: String,
    highlights: Vec<(std::ops::Range<usize>, gpui_kit::HighlightStyle)>,
}
impl Excerpt {
    pub fn new(
        body: &libraline_core::Body,
        mut label: impl FnMut(libraline_core::graph::Target, &str) -> String,
    ) -> Self {
        use libraline_core::{Span, graph::Target};
        let mut out = Self::default();
        for span in &body.0 {
            if let Some(t) = Target::of(span) {
                if t.block.is_none() {
                    out.push("[[", BRACKET);
                }
                out.push(
                    &display_label(t, span.label(), label(t, span.label())),
                    PAGE,
                );
                if t.block.is_none() {
                    out.push("]]", BRACKET);
                }
            } else if matches!(span,Span::Text(_,m) if !m.code && m.href.as_deref().and_then(libraline_editor::html::web_url).is_some())
            {
                out.push(span.label(), WEB);
            } else {
                out.text.push_str(span.label());
            }
        }
        out
    }
    fn push(&mut self, text: &str, color: u32) {
        if text.is_empty() {
            return;
        }
        let start = self.text.len();
        self.text.push_str(text);
        self.highlights.push((
            start..self.text.len(),
            gpui_kit::HighlightStyle {
                color: Some(rgb(color).into()),
                ..Default::default()
            },
        ));
    }
    pub fn styled(&self, prefix: &str) -> gpui_kit::StyledText {
        let n = prefix.len();
        gpui_kit::StyledText::new(format!("{prefix}{}", self.text)).with_highlights(
            self.highlights
                .iter()
                .map(|(r, s)| (r.start + n..r.end + n, *s)),
        )
    }
}
