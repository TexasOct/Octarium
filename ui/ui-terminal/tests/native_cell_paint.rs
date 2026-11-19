//! Native offscreen pixel equivalence, not a virtual-window performance claim.
#[path = "../src/panel/paint/glyph.rs"]
mod glyph;

use std::{cell::Cell, rc::Rc, sync::Arc};

use gpui_kit::{
    AppContext as _, Bounds, ContentMask, Context, FontStyle, FontWeight, HeadlessAppContext,
    IntoElement, ParentElement as _, Render, Styled as _, TextAlign, TextRun, Window, canvas, div,
    fill, point, px, rgb, size, test::TestWindowExt as _,
};

struct Comparison {
    direct: Rc<Cell<bool>>,
}
impl Render for Comparison {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let direct = self.direct.get();
        div().size_full().bg(rgb(0x171a20)).child(
            canvas(
                |bounds, window, _| {
                    let base_font = window.text_style().font();
                    let mut cells = Vec::new();
                    for (row, (text, width)) in [
                        ("fi!=->jW", 8.),
                        ("é中😀", 16.),
                        ("a\u{301}👩\u{200d}💻", 24.),
                        ("gÅمرحبا", 8.),
                    ]
                    .into_iter()
                    .enumerate()
                    {
                        for (column, character) in text.chars().enumerate() {
                            let mut font = base_font.clone();
                            if row % 2 == 1 {
                                font.style = FontStyle::Italic;
                            }
                            if column % 2 == 1 {
                                font.weight = FontWeight::BOLD;
                            }
                            let color = if column % 2 == 0 {
                                rgb(0xe6e8ef)
                            } else {
                                rgb(0xe9aa77)
                            }
                            .into();
                            let text = character.to_string();
                            let line = window.text_system().shape_line(
                                text.clone().into(),
                                px(13.),
                                &[TextRun {
                                    len: text.len(),
                                    font,
                                    color,
                                    underline: None,
                                    strikethrough: None,
                                    background_color: None,
                                }],
                                None,
                            );
                            // Fractional grid origins and edge overhang exercise clipping.
                            let origin = bounds.origin
                                + point(
                                    px(-2.25 + column as f32 * width),
                                    px(-1.5 + row as f32 * 18.),
                                );
                            cells.push((line, origin, color));
                        }
                    }
                    // A single cell can contain several shaped glyphs/fallback runs.
                    for (column, text) in ["a\u{301}", "👩\u{200d}💻", "\u{05d0}\u{05b7}"]
                        .into_iter()
                        .enumerate()
                    {
                        let color = rgb(0xc0def0).into();
                        let line = window.text_system().shape_line(
                            text.into(),
                            px(13.),
                            &[TextRun {
                                len: text.len(),
                                font: base_font.clone(),
                                color,
                                underline: None,
                                strikethrough: None,
                                background_color: None,
                            }],
                            None,
                        );
                        cells.push((
                            line,
                            bounds.origin + point(px(3.5 + column as f32 * 25.), px(70.)),
                            color,
                        ));
                    }
                    cells
                },
                move |bounds, cells, window, cx| {
                    window.with_content_mask(Some(ContentMask { bounds }), |window| {
                        window.paint_quad(fill(
                            Bounds::new(
                                bounds.origin + point(px(12.), px(18.)),
                                size(px(26.), px(18.)),
                            ),
                            rgb(0x48546a),
                        ));
                        for (line, origin, color) in cells {
                            if direct {
                                glyph::paint_cell(&line, origin, px(18.), color, window);
                            } else {
                                line.paint(origin, px(18.), TextAlign::Left, None, window, cx)
                                    .unwrap();
                            }
                        }
                    });
                },
            )
            .size_full(),
        )
    }
}

fn main() {
    let mut cx = HeadlessAppContext::with_platform(
        gpui_kit::platform::current_platform(true).text_system(),
        Arc::new(()),
        gpui_kit::platform::current_headless_renderer,
    );
    cx.update(gpui_kit::init);
    let direct = Rc::new(Cell::new(false));
    let supplied = direct.clone();
    let handle = cx
        .open_window(size(px(96.), px(88.)), move |_, cx| {
            cx.new(|_| Comparison { direct: supplied })
        })
        .unwrap();
    cx.update_window(handle.into(), |_, window, cx| window.render_frame(cx))
        .unwrap();
    let expected = cx
        .capture_screenshot(handle.into())
        .expect("native offscreen renderer required");
    direct.set(true);
    cx.update_window(handle.into(), |_, window, cx| window.render_frame(cx))
        .unwrap();
    let actual = cx.capture_screenshot(handle.into()).unwrap();
    assert_eq!(expected.dimensions(), actual.dimensions());
    let differences = expected
        .pixels()
        .zip(actual.pixels())
        .filter(|(left, right)| left != right)
        .count();
    assert_eq!(
        differences, 0,
        "direct cell glyphs must be pixel-equivalent to ShapedLine::paint"
    );
    println!(
        "native_cell_paint: pixel-equivalent ({} pixels; combining, fallback, emoji, clipping and overhang)",
        expected.width() * expected.height()
    );
}
