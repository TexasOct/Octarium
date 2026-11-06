use gpui_kit::{AppContext as _, ParentElement as _, TestAppContext, div};

use super::*;

#[gpui_kit::test]
fn original_bytes_and_every_public_shaped_glyph_keep_wrap_baselines_and_fonts(
    cx: &mut TestAppContext,
) {
    crate::init_themed_app(cx);
    let (_, cx) = cx.add_window_view(|window, cx| {
        gpui_kit::component::Root::new(cx.new(|_| TestHost), window, cx)
    });
    cx.update(|window, cx| {
        let source: SharedString = "\nfirst ffi\t e\u{301} 中文 € 😀\r\n\nsecond longer text that wraps many times office\nlast\n\n".into();
        let style = window.text_style();
        let font_size = style.font_size.to_pixels(window.rem_size());
        let line_height = window.pixel_snap(style.line_height.to_pixels(font_size.into(), window.rem_size()));
        for width in [px(43.25), px(95.625), px(350.)] {
            let prepared = Prepared::new(&source, &style, font_size, line_height, Some(width), window, cx);
            assert!(prepared.monotone);
            let mut byte_start = 0;
            let mut glyph_ix = 0;
            for ((text, physical), line) in source.split('\n').zip(&prepared.physical).zip(&prepared.lines) {
                assert_eq!(physical.source, byte_start..byte_start + text.len());
                assert_eq!(&source[physical.source.clone()], text);
                byte_start += text.len() + 1;
                for (run_ix, run) in line.runs().iter().enumerate() {
                    for (ix, shaped) in run.glyphs.iter().enumerate() {
                        let row_ix = line.wrap_boundaries.partition_point(|boundary|
                            (boundary.run_ix, boundary.glyph_ix) <= (run_ix, ix));
                        let reset_x = if row_ix == 0 { Pixels::ZERO } else {
                            let boundary = line.wrap_boundaries[row_ix - 1];
                            line.runs()[boundary.run_ix].glyphs[boundary.glyph_ix].position.x
                        };
                        let baseline = (line_height - line.ascent() - line.descent()) / 2. + line.ascent();
                        let indexed = &prepared.glyphs[glyph_ix];
                        assert_eq!(indexed.origin, point(shaped.position.x - reset_x,
                            physical.top + line_height * row_ix + baseline + shaped.position.y));
                        assert_eq!(indexed.font, run.font_id);
                        assert_eq!(indexed.id, shaped.id);
                        assert_eq!(indexed.size, line.font_size());
                        assert_eq!(indexed.emoji, shaped.is_emoji);
                        assert_eq!(indexed.byte, physical.source.start + shaped.index);
                        assert!(source.is_char_boundary(indexed.byte));
                        glyph_ix += 1;
                    }
                }
            }
            assert_eq!(glyph_ix, prepared.glyphs.len());
            assert_eq!(prepared.rows.iter().map(|row| row.glyphs.len()).sum::<usize>(), glyph_ix);
            assert_eq!(prepared.physical.len(), source.split('\n').count());
            let full = Bounds::new(point(px(20.), px(-700.)), prepared.size);
            let mask = Bounds::new(point(px(20.), px(0.)), size(width, px(120.)));
            let rows = prepared.visible_rows(full, mask);
            let moved = Bounds::new(point(full.origin.x, full.origin.y + px(51.)), full.size);
            let moved_rows = prepared.visible_rows(moved, mask);
            assert!(moved_rows.start <= rows.start && moved_rows.end <= rows.end);
            let outside = Bounds::new(point(px(20.), full.bottom() + px(1.)), size(width, px(120.)));
            assert!(prepared.visible_rows(full, outside).is_empty());
        }
    });
}

#[test]
fn foreground_lookup_uses_original_utf8_bytes_and_literal_gaps() {
    let default = gpui_kit::Hsla::default();
    let accent = gpui_kit::Hsla { a: 0.5, ..default };
    let colors: octarium_ui_syntax::ForegroundHighlights = vec![(
        3..9,
        gpui_kit::HighlightStyle {
            color: Some(accent),
            ..Default::default()
        },
    )]
    .into();
    assert_eq!(glyph_color(0, default, &colors), default);
    assert_eq!(glyph_color(3, default, &colors), accent);
    assert_eq!(glyph_color(8, default, &colors), accent);
    assert_eq!(glyph_color(9, default, &colors), default);
}

struct TestHost;
impl gpui_kit::Render for TestHost {
    fn render(
        &mut self,
        _: &mut Window,
        _: &mut gpui_kit::Context<Self>,
    ) -> impl gpui_kit::IntoElement {
        div().child("index geometry")
    }
}
