//! Paint-order assertions shared by the source-mapped Markdown regressions.
use gpui_kit::{App, Bounds, Pixels, Point, TextLayout, Window, point};

pub(super) fn assert_code_selection_visible(
    layout: &TextLayout,
    range: std::ops::Range<usize>,
    window: &Window,
    cx: &App,
) {
    let tokens = crate::theme::MaterialTokens::current(cx);
    let start = layout.position_for_index(range.start).unwrap();
    let end = layout.position_for_index(range.end).unwrap();
    let center = point((start.x + end.x) / 2., start.y + layout.line_height() / 2.);
    let scale = window.scale_factor();
    let contains = |bounds: Bounds<gpui_kit::ScaledPixels>, point: Point<Pixels>| {
        point.x.as_f32() * scale > bounds.left().as_f32()
            && point.x.as_f32() * scale < bounds.right().as_f32()
            && point.y.as_f32() * scale > bounds.top().as_f32()
            && point.y.as_f32() * scale < bounds.bottom().as_f32()
    };
    let quads = window.painted_quads();
    let layers = |color| {
        quads.iter().enumerate().filter_map(move |(ix, quad)| {
            (quad.background.as_solid() == Some(color)
                && contains(quad.bounds, center)
                && contains(quad.content_mask.bounds, center))
            .then_some((quad.order, ix))
        })
    };
    let code = layers(tokens.surface_container_low)
        .max()
        .expect("code background at selected glyphs");
    let selected = layers(tokens.primary.alpha(0.22))
        .max()
        .expect("selection fill at selected glyphs");
    assert!(
        selected > code,
        "opaque code background must not cover selection: code={code:?}, selection={selected:?}"
    );
}
