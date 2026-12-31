//! Window-space measurements, shared by the agenda and the writing surface.
use gpui_kit::{Styled, div, px, rgb};
pub const INK: u32 = 0x202b33;
pub const TOP: f32 = 45.;
pub const WIDTH: f32 = 800.;
pub fn inset(width: f32) -> f32 {
    if width < 640. { 20. } else { 42. }
}
pub fn title() -> gpui_kit::Div {
    div()
        .w_full()
        .text_size(px(36.))
        .line_height(px(45.))
        .font_weight(gpui_kit::FontWeight::MEDIUM)
        .text_color(rgb(INK))
}
pub fn header() -> gpui_kit::Div {
    div()
        .flex()
        .items_center()
        .h(px(TOP))
        .gap_2()
        .px_3()
        .flex_none()
}

pub const RAIL: f32 = 232.;
pub fn docked(width: f32) -> bool {
    width >= RAIL + 640.
}

/// Keep the first three levels at full size. Reserve the rest of the column
/// for text, even in a 360 px pane. The model stores the uncapped depth.
pub fn indent(depth: usize) -> f32 {
    20. + (27. * depth.min(3) as f32 + 4. * depth.saturating_sub(3).min(4) as f32) * 0.75
}

/// Resolve the preferred body face once per window. Only an exact installed
/// match can bypass gpui-rich's system-wide family search.
#[derive(Clone, Copy)]
pub struct WritingFont {
    pub family: &'static str,
    installed: bool,
}

impl WritingFont {
    pub fn select(names: &[String]) -> Self {
        let preferred = ["Inter", "PingFang SC"]
            .into_iter()
            .find(|face| names.iter().any(|name| name == face));
        Self {
            family: preferred.unwrap_or("PingFang SC"),
            installed: preferred.is_some(),
        }
    }

    pub fn resolve(self, family: &str, weight: u16, italic: bool) -> Option<gpui_kit::Font> {
        if !self.installed || family != self.family {
            return None;
        }
        // Match gpui-rich's to_gpui_font, including its explicit fallback list.
        let mut font = gpui_kit::font(self.family);
        font.fallbacks = Some(Default::default());
        font.weight = gpui_kit::FontWeight(f32::from(weight));
        if italic {
            font.style = gpui_kit::FontStyle::Italic;
        }
        Some(font)
    }
}

pub fn fits_pair(width: f32) -> bool {
    width >= 2. * 360. + 8.
}
