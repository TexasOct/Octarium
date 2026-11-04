//! Isolated terminal cells have no wrapping or line decorations. Use their
//! already-shaped glyphs without setting up a full text-line layer per cell.
use gpui_kit::{Hsla, Pixels, Point, ShapedLine, Window, point};

pub(super) fn paint_cell(
    line: &ShapedLine,
    origin: Point<Pixels>,
    line_height: Pixels,
    color: Hsla,
    window: &mut Window,
) {
    let baseline = (line_height - line.ascent - line.descent) / 2. + line.ascent;
    // Match ShapedLine's left-aligned baseline and each fallback run's glyph
    // offsets. Preserve traversal/overlap order, emoji and combining marks;
    // never combine cells into ligatures or approximate wide advances.
    for run in &line.runs {
        for glyph in &run.glyphs {
            let origin = origin + point(glyph.position.x, baseline + glyph.position.y);
            // One ordering barrier per primitive, not one shared order for
            // overlapping glyphs. The inherited clip covers all raster support.
            window.paint_layer(window.content_mask().bounds, |window| {
                if glyph.is_emoji {
                    let _ = window.paint_emoji(origin, run.font_id, glyph.id, line.font_size);
                } else {
                    let _ =
                        window.paint_glyph(origin, run.font_id, glyph.id, line.font_size, color);
                }
            });
        }
    }
}
