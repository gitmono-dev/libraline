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

pub fn family(cx: &gpui_kit::App) -> &'static str {
    if cx
        .text_system()
        .all_font_names()
        .iter()
        .any(|s| s == "Inter")
    {
        "Inter"
    } else {
        "PingFang SC"
    }
}

pub fn fits_pair(width: f32) -> bool {
    width >= 2. * 360. + 8.
}
