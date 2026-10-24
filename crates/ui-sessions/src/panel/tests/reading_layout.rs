//! Focused tests for the shared reading-column foundation.
//!
//! These pin the column arithmetic against the real rendered column and
//! composer frame, measure the composer's own Kit input frame, and record the
//! widths at which the column is capped. They use the stock `Root` harness and
//! the panel's existing virtual-window setup.

use super::{TestAppContext, activate, paint, setup};

use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{Entity, VisualTestContext, px};

use super::super::layout::{self, ReadingColumn};

fn draw(panel: &Entity<super::SessionPanel>, cx: &mut VisualTestContext) {
    for _ in 0..4 {
        paint(panel, cx);
    }
}

fn resize(cx: &mut VisualTestContext, pane_width: f32, height: f32) {
    cx.simulate_resize(gpui_kit::size(px(pane_width * 2.), px(height)));
}

#[test]
fn column_arithmetic_clamps_and_caps() {
    // Nothing to show yet.
    assert_eq!(ReadingColumn::for_pane(px(0.)).width(), px(0.));
    assert_eq!(ReadingColumn::for_pane(px(0.)).text_width(), px(0.));
    assert_eq!(ReadingColumn::for_pane(px(-10.)).width(), px(0.));

    // Narrower than both gutters: the column collapses.
    assert_eq!(ReadingColumn::for_pane(px(20.)).width(), px(0.));
    assert_eq!(ReadingColumn::for_pane(px(20.)).text_width(), px(0.));

    // Gutter only: the column is the pane minus both gutters.
    let narrow = ReadingColumn::for_pane(px(400.));
    assert_eq!(narrow.width(), px(400.) - layout::GUTTER * 2.);
    assert_eq!(
        narrow.text_width(),
        narrow.width() - layout::TEXT_INSET * 2.
    );
    assert_eq!(narrow.origin_x(), layout::GUTTER);

    // The 760..792 px band is where the cap and the gutter disagree: the pane is
    // wider than the cap but not by a full pair of gutters.
    let below = ReadingColumn::for_pane(px(776.));
    assert!(below.width() < layout::MAX_COLUMN_WIDTH);
    assert_eq!(below.width(), px(776.) - layout::GUTTER * 2.);
    let at_cap = ReadingColumn::for_pane(px(792.));
    assert_eq!(at_cap.width(), layout::MAX_COLUMN_WIDTH);
    let above = ReadingColumn::for_pane(px(1200.));
    assert_eq!(above.width(), layout::MAX_COLUMN_WIDTH);
    assert!(above.origin_x() > layout::GUTTER);
    assert_eq!(above.origin_x(), (above.pane_width() - above.width()) / 2.);

    // The text area is symmetric and the padded-surface helpers match it.
    assert_eq!(above.text_left(), above.origin_x() + layout::TEXT_INSET);
    assert_eq!(
        above.text_right(),
        above.origin_x() + above.width() - layout::TEXT_INSET
    );
    assert_eq!(
        above.padded_surface_width(px(12.)),
        above.text_width() + px(24.)
    );
    assert_eq!(
        above.padded_surface_right(px(12.)),
        above.text_right() + px(12.)
    );
}

#[test]
fn composer_insets_reach_the_shared_text_boundary() {
    // The Kit editor padding and the frame border already cover part of the
    // shared inset; the composer adds only the remainder.
    assert_eq!(
        layout::composer_input_padding()
            + layout::COMPOSER_BORDER
            + layout::COMPOSER_SIZE.input_px(),
        layout::TEXT_INSET
    );
    assert_eq!(
        layout::composer_toolbar_padding() + layout::COMPOSER_BORDER,
        layout::TEXT_INSET
    );
}

#[gpui_kit::test]
fn rendered_column_and_composer_track_the_resolved_column(cx: &mut TestAppContext) {
    let (_, panel, cx) = setup(cx, 4);
    activate(&panel, true, cx);
    for pane_width in [1200., 792., 780., 776., 590., 470., 361., 360., 100.] {
        resize(cx, pane_width, 800.);
        draw(&panel, cx);
        cx.update(|window, _| {
            let pane = window.find("session-pane-left").bounds();
            let column = window.find("session-reading-column-0").bounds();
            let composer = window.find("session-composer-column").bounds();
            let expected = ReadingColumn::for_pane(pane.size.width);
            assert_eq!(expected.width(), column.size.width, "pane {pane_width}");
            assert_eq!(composer.origin.x, column.origin.x, "pane {pane_width}");
            assert_eq!(composer.size.width, column.size.width, "pane {pane_width}");
            assert!(
                (column.origin.x - pane.origin.x - expected.origin_x()).abs() <= px(1.),
                "pane {pane_width}: column origin {:?} pane origin {:?}",
                column.origin.x,
                pane.origin.x
            );
        });
    }
}

#[gpui_kit::test]
fn column_caps_at_the_maximum_and_shrinks_below_it(cx: &mut TestAppContext) {
    let (_, panel, cx) = setup(cx, 2);
    activate(&panel, true, cx);
    for (pane_width, capped) in [
        (1200., true),
        (792., true),
        (776., false),
        (470., false),
        (360., false),
    ] {
        resize(cx, pane_width, 800.);
        draw(&panel, cx);
        cx.update(|window, _| {
            let pane = window.find("session-pane-left").bounds();
            let column = window.find("session-reading-column-0").bounds();
            let expected = ReadingColumn::for_pane(pane.size.width);
            if capped {
                assert_eq!(
                    column.size.width,
                    layout::MAX_COLUMN_WIDTH,
                    "pane {pane_width} must reach the cap"
                );
            } else {
                assert!(
                    column.size.width < layout::MAX_COLUMN_WIDTH,
                    "pane {pane_width} must shrink below the cap"
                );
                assert_eq!(column.size.width, expected.width(), "pane {pane_width}");
            }
            assert!(column.size.width <= layout::MAX_COLUMN_WIDTH);
        });
    }
}

#[gpui_kit::test]
fn small_panes_keep_a_nonnegative_column(cx: &mut TestAppContext) {
    let (_, panel, cx) = setup(cx, 2);
    activate(&panel, true, cx);
    for pane_width in [100., 40., 33., 32., 24.] {
        resize(cx, pane_width, 400.);
        draw(&panel, cx);
        cx.update(|window, _| {
            let pane = window.find("session-pane-left").bounds();
            let expected = ReadingColumn::for_pane(pane.size.width);
            assert!(expected.width() >= px(0.));
            assert!(expected.text_width() >= px(0.));
            let composer = window.find("session-composer-column").bounds();
            assert!(composer.size.width >= px(0.), "pane {pane_width}");
            assert!(composer.size.width <= layout::MAX_COLUMN_WIDTH);
            // Below a full gutter pair the collapsed frame keeps a couple of
            // pixels from sub-pixel rounding; it never exceeds the resolved
            // column by more than that.
            assert!(
                composer.size.width <= expected.width() + px(2.),
                "pane {pane_width}: composer {:?} expected {:?}",
                composer.size.width,
                expected.width()
            );
            let input = window.find("session-composer-input").bounds();
            assert!(input.size.width >= px(0.), "pane {pane_width}");
        });
    }
}

#[gpui_kit::test]
fn composer_inner_content_stops_at_the_shared_text_boundary(cx: &mut TestAppContext) {
    let (_, panel, cx) = setup(cx, 2);
    activate(&panel, true, cx);
    draw(&panel, cx);
    cx.update(|window, cx| {
        window.click("session-composer-input", cx);
        window.input("layout draft", cx);
    });
    for pane_width in [1200., 470.] {
        resize(cx, pane_width, 900.);
        draw(&panel, cx);
        cx.update(|window, _| {
            let composer = window.find("session-composer-column").bounds();
            // The observed input wrapper is the Kit input frame the composer
            // mounts; it spans the frame's content box (inside the border).
            let input = window.find("session-composer-input").bounds();
            assert_eq!(
                input.origin.x,
                composer.origin.x + layout::COMPOSER_BORDER,
                "pane {pane_width}"
            );
            assert_eq!(
                input.size.width,
                composer.size.width - layout::COMPOSER_BORDER * 2.,
                "pane {pane_width}"
            );
            // The toolbar's trailing control stops at the shared text inset,
            // one border inside the frame edge.
            let send = window.find("session-composer-send");
            let expected_right =
                composer.right() - layout::COMPOSER_BORDER - layout::composer_toolbar_padding();
            assert!(
                (send.bounds().right() - expected_right).abs() <= px(1.),
                "pane {pane_width}: send right {:?} expected {:?}",
                send.bounds().right(),
                expected_right
            );
            assert!(send.bounds().right() < composer.right());
        });
    }
}

#[gpui_kit::test]
fn composer_draft_start_uses_the_committed_editor_layout(cx: &mut TestAppContext) {
    let (_, panel, cx) = setup(cx, 2);
    cx.update(|_, cx| crate::theme::register_themes(cx));
    activate(&panel, true, cx);
    for appearance in [
        crate::theme::AppearancePreference::Light,
        crate::theme::AppearancePreference::Dark,
    ] {
        cx.update(|window, cx| {
            crate::theme::apply_theme(crate::theme::ThemePreset::Teal, appearance, window, cx)
        });
        for pane_width in [1200., 470.] {
            resize(cx, pane_width, 900.);
            cx.update(|window, cx| {
                panel.update(cx, |panel, cx| {
                    panel.set_composer_value("draft 起点".to_owned(), window, cx);
                });
            });
            draw(&panel, cx);
            let start = panel.read_with(cx, |panel, cx| {
                let editor = panel.composer_state.composer.read(cx);
                assert_eq!(editor.value().as_ref(), "draft 起点");
                editor
                    .range_to_bounds(&(0..0))
                    .expect("the real editor commits the first draft position")
            });
            cx.update(|window, _| {
                let composer = window.find("session-composer-column").bounds();
                assert!(
                    (start.left() - composer.left() - layout::TEXT_INSET
                        - layout::COMPOSER_WRAP_RESERVE / 2.)
                        .abs() <= px(1.),
                    "{appearance:?}/{pane_width}: committed draft start {start:?}, frame {composer:?}"
                );
                assert!(start.top() >= composer.top());
                assert!(start.bottom() <= composer.bottom());
            });
        }
    }
}

#[gpui_kit::test]
fn collapsed_column_origin_matches_the_rendered_frame(cx: &mut TestAppContext) {
    let (_, panel, cx) = setup(cx, 2);
    activate(&panel, true, cx);
    for pane_width in [32., 24., 20.] {
        resize(cx, pane_width, 400.);
        draw(&panel, cx);
        cx.update(|window, _| {
            let pane = window.find("session-pane-left").bounds();
            let composer = window.find("session-composer-column").bounds();
            let expected = ReadingColumn::for_pane(pane.size.width);
            assert!(
                (composer.left() - pane.left() - expected.origin_x()).abs() <= px(1.),
                "pane {pane_width}: rendered {composer:?}, pane {pane:?}, origin {:?}",
                expected.origin_x()
            );
        });
    }
}
