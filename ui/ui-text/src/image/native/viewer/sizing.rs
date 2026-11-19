//! Source-aware outer size, independent of the viewer's current zoom/pan.
use octarium_ui_theme::style::{dimension, space};

// Logical-point caps for this preview surface, not image admission limits.
const MAX_CARD: (f32, f32) = (960.0, 720.0);
pub(super) const SCALE_WIDTH: f32 = 52.0;
pub(super) const TOOLBAR_WIDTH: f32 =
    dimension::CONTROL_HEIGHT * 3.0 + SCALE_WIDTH + space::XS * 3.0 + space::SM * 2.0;
pub(super) const HEADER_HEIGHT: f32 = dimension::CONTROL_HEIGHT + space::XS * 2.0;
pub(super) const FOOTER_HEIGHT: f32 = dimension::CONTROL_HEIGHT + space::SM * 2.0;

pub(super) fn card_size(
    viewport: (f32, f32),
    source: Option<(u32, u32)>,
    chrome_height: f32,
) -> (f32, f32) {
    // Measured modal bounds include the native available area. Reserve a
    // backdrop on every edge, including small/short windows.
    let bound = |edge: f32, cap: f32| {
        if edge.is_finite() {
            (edge * 0.8).clamp(0.0, cap)
        } else {
            0.0
        }
    };
    let max = (bound(viewport.0, MAX_CARD.0), bound(viewport.1, MAX_CARD.1));
    let border = dimension::BORDER * 2.0;
    let chrome = chrome_height.max(0.0) + border;
    let content = ((max.0 - border).max(0.0), (max.1 - chrome).max(0.0));
    // Pending/failed sources get a small diagnostic canvas, not a full-window card.
    let source = source.unwrap_or((320, 160));
    let source = (source.0.max(1) as f32, source.1.max(1) as f32);
    let scale = (content.0 / source.0).min(content.1 / source.1).min(1.0);
    (
        (source.0 * scale + border)
            .max(TOOLBAR_WIDTH + border)
            .min(max.0),
        (source.1 * scale + chrome).min(max.1),
    )
}

#[cfg(test)]
mod tests;
