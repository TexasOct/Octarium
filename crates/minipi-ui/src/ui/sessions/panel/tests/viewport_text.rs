//! Full extents, selection and actual current-mask text work.
use super::super::retained_text::{self, metrics};
use gpui_kit::base::{SelectableText, TextSelection};
use gpui_kit::component::StyledExt as _;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{
    AppContext as _, Context, Entity, InteractiveElement as _, IntoElement, ParentElement as _,
    Render, ScrollHandle, SharedString, StatefulInteractiveElement as _, Styled as _,
    TestAppContext, TestSupportExt as _, VisualTestContext, Window, div, px,
};
use std::{cell::RefCell, rc::Rc};

struct Host {
    source: SharedString,
    width: f32,
    parity: bool,
    mono: bool,
    decorated: bool,
    rem: Option<gpui_kit::Pixels>,
    typography: Option<(f32, f32)>,
    scale: Option<f32>,
    scroll: ScrollHandle,
    focus: gpui_kit::FocusHandle,
}
impl Render for Host {
    fn render(&mut self, window: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        if let Some(rem) = self.rem {
            window.set_rem_size(rem);
        }
        if let Some(scale) = self.scale {
            window.set_scale_factor(scale);
        }
        div()
            .id("viewport-text-host")
            .h_flex()
            .items_start()
            .key_context("ViewportTextTest")
            .track_focus(&self.focus)
            .when_some(self.typography, |body, (font, height)| {
                body.text_size(px(font)).line_height(px(height))
            })
            .capture_action(|_: &gpui_kit::base::input::SelectAll, window, cx| {
                TextSelection::select_all(window, cx);
                cx.stop_propagation();
            })
            .capture_action(|_: &gpui_kit::base::input::Copy, window, cx| {
                let selected = TextSelection::selected_text(window, cx);
                cx.write_to_clipboard(gpui_kit::ClipboardItem::new_string(selected));
                cx.stop_propagation();
            })
            .child(
                div()
                    .id("viewport-text-clip")
                    .test_support()
                    .w(px(self.width))
                    .h(px(180.))
                    .overflow_y_scroll()
                    .track_scroll(&self.scroll)
                    .child(
                        div()
                            .id("viewport-text-full")
                            .test_support()
                            .w_full()
                            .when(self.mono, |body| body.font_family("Menlo"))
                            .when(self.decorated, |body| body.underline())
                            .child(retained_text::render(
                                "viewport-text-leaf".into(),
                                self.source.clone(),
                            )),
                    ),
            )
            .when(self.parity, |body| {
                body.child(
                    div()
                        .id("viewport-text-stock")
                        .test_support()
                        .w(px(self.width))
                        .min_w_0()
                        .when(self.mono, |body| body.font_family("Menlo"))
                        .when(self.decorated, |body| body.underline())
                        .child(SelectableText::new(
                            "viewport-stock-leaf",
                            self.source.clone(),
                        )),
                )
            })
    }
}
fn draw(cx: &mut VisualTestContext) {
    for _ in 0..4 {
        cx.update(|window, cx| window.render_frame(cx));
        cx.run_until_parked();
    }
}
fn bounds(cx: &mut VisualTestContext, id: &'static str) -> gpui_kit::Bounds<gpui_kit::Pixels> {
    cx.update(|window, _| window.find(id).bounds())
}
fn setup<'a>(
    cx: &'a mut TestAppContext,
    source: &str,
    parity: bool,
) -> (Entity<Host>, &'a mut VisualTestContext) {
    crate::ui::test_support::app::init_themed_app(cx);
    cx.update(|cx| {
        cx.bind_keys([
            gpui_kit::KeyBinding::new(
                "cmd-a",
                gpui_kit::base::input::SelectAll,
                Some("ViewportTextTest"),
            ),
            gpui_kit::KeyBinding::new(
                "cmd-c",
                gpui_kit::base::input::Copy,
                Some("ViewportTextTest"),
            ),
        ])
    });
    let capture = Rc::new(RefCell::new(None));
    let saved = capture.clone();
    let source: SharedString = source.to_owned().into();
    let (_, cx) = cx.add_window_view(move |window, cx| {
        let host = cx.new(|cx| Host {
            source,
            width: 243.375,
            parity,
            mono: false,
            decorated: false,
            rem: None,
            typography: None,
            scale: None,
            scroll: ScrollHandle::new(),
            focus: cx.focus_handle(),
        });
        let focus = host.read(cx).focus.clone();
        focus.focus(window, cx);
        *saved.borrow_mut() = Some(host.clone());
        gpui_kit::component::Root::new(host, window, cx)
    });
    draw(cx);
    let host = capture.borrow_mut().take().unwrap();
    let focus = host.read_with(cx, |h, _| h.focus.clone());
    cx.update(|window, cx| focus.focus(window, cx));
    draw(cx);
    (host, cx)
}
fn wheel(cx: &mut VisualTestContext, delta: f32) {
    let clip = bounds(cx, "viewport-text-clip");
    cx.simulate_event(gpui_kit::ScrollWheelEvent {
        position: clip.center(),
        delta: gpui_kit::ScrollDelta::Pixels(gpui_kit::point(px(0.), px(delta))),
        ..Default::default()
    });
    draw(cx);
}
fn parity(cx: &mut VisualTestContext) -> gpui_kit::Size<gpui_kit::Pixels> {
    let retained = bounds(cx, "viewport-text-full").size;
    let stock = bounds(cx, "viewport-text-stock").size;
    assert_eq!(
        retained, stock,
        "complete retained/stock measurement parity"
    );
    retained
}

#[gpui_kit::test]
fn full_measurement_matches_stock_after_actual_width_style_rem_and_source_changes(
    cx: &mut TestAppContext,
) {
    let source = "\n\n office ffi e\u{301} 中文 € 😀\t padded  \r\n\ntrailing\n\n".repeat(8);
    let (host, cx) = setup(cx, &source, true);
    parity(cx);
    let initial = metrics::snapshot();
    draw(cx);
    let warm = metrics::delta(initial);
    assert_eq!(warm[metrics::Kind::Preparation as usize], 0);
    assert_eq!(warm[metrics::Kind::SourceBytes as usize], 0);
    assert_eq!(warm[metrics::Kind::MismatchFallback as usize], 0);
    let wide = parity(cx);
    host.update(cx, |h, cx| {
        h.width = 113.625;
        cx.notify();
    });
    draw(cx);
    let narrow = parity(cx);
    assert!(narrow.height > wide.height);
    host.update(cx, |h, cx| {
        h.mono = true;
        cx.notify();
    });
    draw(cx);
    parity(cx);
    let rem = cx.update(|w, _| w.rem_size() * 1.25);
    host.update(cx, |h, cx| {
        h.rem = Some(rem);
        cx.notify();
    });
    draw(cx);
    parity(cx);
    host.update(cx, |h, cx| {
        h.source = "\n\tnew 😀 ffi\r\n\nlast\n".into();
        cx.notify();
    });
    draw(cx);
    parity(cx);
    host.update(cx, |h, cx| {
        h.decorated = true;
        cx.notify();
    });
    draw(cx);
    let before = metrics::snapshot();
    draw(cx);
    parity(cx);
    assert!(metrics::delta(before)[metrics::Kind::StyleFallback as usize] > 0);
}

#[gpui_kit::test]
fn fractional_typography_scale_and_empty_sources_match_complete_stock(cx: &mut TestAppContext) {
    let (host, cx) = setup(cx, "initial wrapped text", true);
    for (font, height, scale) in [
        (13.375, 18.125, 1.),
        (15.625, 21.375, 1.25),
        (17.125, 24.625, 2.),
    ] {
        host.update(cx, |host, cx| {
            host.typography = Some((font, height));
            host.scale = Some(scale);
            host.rem = Some(px(17.375));
            host.width = 97.625;
            cx.notify();
        });
        for source in [
            "",
            "\n",
            "\n\n\t\r\n",
            "office ffi e\u{301} 中文 € 😀\t padded  \r\n\ntrailing\n",
        ] {
            host.update(cx, |host, cx| {
                host.source = SharedString::from(source);
                cx.notify();
            });
            draw(cx);
            parity(cx);
            let before = metrics::snapshot();
            draw(cx);
            let warm = metrics::delta(before);
            assert_eq!(warm[metrics::Kind::Preparation as usize], 0);
            assert_eq!(
                warm[metrics::Kind::GeometryFallback as usize],
                0,
                "monotone glyphs at font {font}, line height {height}, scale {scale}"
            );
            assert_eq!(
                warm[metrics::Kind::MismatchFallback as usize],
                0,
                "full geometry parity at font {font}, line height {height}, scale {scale}"
            );
        }
    }
}

fn work(cx: &mut VisualTestContext) -> metrics::Counts {
    let before = metrics::snapshot();
    let comparisons = retained_text::source_comparisons();
    let constructions = retained_text::constructions();
    for _ in 0..12 {
        wheel(cx, -32.);
    }
    assert_eq!(retained_text::source_comparisons(), comparisons);
    assert_eq!(retained_text::constructions(), constructions);
    metrics::delta(before)
}
#[gpui_kit::test]
fn warm_multiline_and_single_paragraph_paint_visits_stay_within_current_viewport(
    cx: &mut TestAppContext,
) {
    let before = metrics::snapshot();
    let (host, cx) = setup(cx, &"physical line\t  padded\n".repeat(2000), false);
    eprintln!("viewport multiline cold 2000={:?}", metrics::delta(before));
    let full = bounds(cx, "viewport-text-full");
    let small = work(cx);
    assert_eq!(small[metrics::Kind::Preparation as usize], 0);
    assert_eq!(small[metrics::Kind::SourceBytes as usize], 0);
    assert_eq!(small[metrics::Kind::FallbackPaint as usize], 0);
    assert!(small[metrics::Kind::VisualRows as usize] > 0);
    let before = metrics::snapshot();
    host.update(cx, |h, cx| {
        h.source = "physical line\t  padded\n".repeat(8000).into();
        cx.notify();
    });
    draw(cx);
    eprintln!("viewport multiline cold 8000={:?}", metrics::delta(before));
    assert!(bounds(cx, "viewport-text-full").size.height > full.size.height * 3.);
    let large = work(cx);
    assert_eq!(large[metrics::Kind::Preparation as usize], 0);
    assert_eq!(large[metrics::Kind::SourceBytes as usize], 0);
    assert_eq!(large[metrics::Kind::FallbackPaint as usize], 0);
    assert!(large[metrics::Kind::Glyphs as usize] <= small[metrics::Kind::Glyphs as usize] * 2);
    eprintln!("viewport multiline warm 2000={small:?} 8000={large:?}");
    let before = metrics::snapshot();
    host.update(cx, |h, cx| {
        h.source = "a single long paragraph with ffi words "
            .repeat(3000)
            .into();
        cx.notify();
    });
    draw(cx);
    eprintln!(
        "viewport single paragraph cold 3000={:?}",
        metrics::delta(before)
    );
    let paragraph = work(cx);
    assert_eq!(paragraph[metrics::Kind::Preparation as usize], 0);
    assert_eq!(paragraph[metrics::Kind::FallbackPaint as usize], 0);
    assert!(paragraph[metrics::Kind::Glyphs as usize] < 40_000);
    let before = metrics::snapshot();
    host.update(cx, |h, cx| {
        h.source = "a single long paragraph with ffi words "
            .repeat(12000)
            .into();
        cx.notify();
    });
    draw(cx);
    eprintln!(
        "viewport single paragraph cold 12000={:?}",
        metrics::delta(before)
    );
    let huge = work(cx);
    assert_eq!(huge[metrics::Kind::Preparation as usize], 0);
    assert_eq!(huge[metrics::Kind::FallbackPaint as usize], 0);
    assert!(huge[metrics::Kind::Glyphs as usize] <= paragraph[metrics::Kind::Glyphs as usize] * 2);
    eprintln!("viewport single paragraph warm 3000={paragraph:?} 12000={huge:?}");
}

#[gpui_kit::test]
fn complete_offscreen_select_all_copy_survives_wheel_reflow_and_replacement(
    cx: &mut TestAppContext,
) {
    let source = "\n  ffi 中文 😀 e\u{301}\t spaced  \r\n\n".repeat(200);
    let (host, cx) = setup(cx, &source, false);
    for _ in 0..10 {
        wheel(cx, -80.);
    }
    assert!(bounds(cx, "viewport-text-full").top() < bounds(cx, "viewport-text-clip").top());
    let copy = |cx: &mut VisualTestContext| {
        // Establish an actual touch participant, then route CmdA through
        // Base's complete-run SelectAll. A visible-only run universe fails.
        cx.update(TextSelection::clear);
        draw(cx);
        let clip = bounds(cx, "viewport-text-clip");
        // Sparse blank lines can put the viewport center between words.
        // Find an actual visible text hit with bounded pointer input.
        for step in 0..12 {
            let position = gpui_kit::point(
                clip.left() + px(20.),
                clip.top() + px(8. + step as f32 * 14.),
            );
            cx.simulate_mouse_move(position, None, Default::default());
            cx.simulate_event(gpui_kit::LongPressEvent {
                phase: gpui_kit::TouchPhase::Started,
                start_position: position,
                position,
            });
            draw(cx);
            cx.simulate_event(gpui_kit::LongPressEvent {
                phase: gpui_kit::TouchPhase::Ended,
                start_position: position,
                position,
            });
            draw(cx);
            if cx.update(TextSelection::has_selection) {
                break;
            }
        }
        cx.simulate_keystrokes("cmd-a");
        draw(cx);
        assert!(
            cx.update(TextSelection::has_selection),
            "real CmdA activates complete participant selection"
        );
        cx.simulate_keystrokes("cmd-c");
        cx.update(|_, cx| cx.read_from_clipboard().unwrap().text().unwrap())
    };
    assert_eq!(copy(cx), source);
    let before = metrics::snapshot();
    let full_lines = retained_text::paint_source_lines();
    draw(cx);
    let selected = metrics::delta(before);
    assert!(selected[metrics::Kind::SelectionFallback as usize] > 0);
    eprintln!(
        "viewport active selection complete_leaf_physical_lines={} work={selected:?}",
        retained_text::paint_source_lines() - full_lines
    );
    wheel(cx, -80.);
    assert_eq!(copy(cx), source);
    host.update(cx, |h, cx| {
        h.width = 137.25;
        cx.notify();
    });
    draw(cx);
    assert_eq!(copy(cx), source);
    cx.update(TextSelection::clear);
    draw(cx);
    let replaced = "\nnew 😀\t\r\n\nend\n".repeat(300);
    host.update(cx, |h, cx| {
        h.source = replaced.clone().into();
        cx.notify();
    });
    draw(cx);
    assert_eq!(copy(cx), replaced);
}

#[gpui_kit::test]
fn rtl_uses_complete_geometry_fallback(cx: &mut TestAppContext) {
    let (_host, cx) = setup(cx, "hello שלום مرحبا world\n", false);
    let before = metrics::snapshot();
    draw(cx);
    let delta = metrics::delta(before);
    assert!(delta[metrics::Kind::GeometryFallback as usize] > 0);
    assert_eq!(delta[metrics::Kind::Glyphs as usize], 0);
}

#[gpui_kit::test]
fn real_cross_participant_drag_and_multiclick_match_complete_stock_runs(cx: &mut TestAppContext) {
    let source = "alpha beta\ngamma delta";
    let (_host, cx) = setup(cx, source, true);
    let first = bounds(cx, "viewport-text-full");
    let second = bounds(cx, "viewport-text-stock");
    let from = gpui_kit::point(first.left() + px(1.), first.top() + px(1.));
    let to = gpui_kit::point(second.right() - px(1.), second.bottom() - px(1.));
    cx.simulate_mouse_down(from, gpui_kit::MouseButton::Left, Default::default());
    cx.simulate_mouse_move(to, Some(gpui_kit::MouseButton::Left), Default::default());
    cx.simulate_mouse_up(to, gpui_kit::MouseButton::Left, Default::default());
    draw(cx);
    assert_eq!(
        cx.update(TextSelection::selected_text),
        format!("{source}\n{source}")
    );
    let before = metrics::snapshot();
    draw(cx);
    assert!(metrics::delta(before)[metrics::Kind::SelectionFallback as usize] > 0);
    for count in [2, 3] {
        let click = |cx: &mut VisualTestContext, bounds: gpui_kit::Bounds<gpui_kit::Pixels>| {
            cx.update(TextSelection::clear);
            draw(cx);
            let position = gpui_kit::point(bounds.left() + px(25.), bounds.top() + px(13.));
            cx.simulate_event(gpui_kit::MouseDownEvent {
                position,
                button: gpui_kit::MouseButton::Left,
                click_count: count,
                ..Default::default()
            });
            cx.simulate_event(gpui_kit::MouseUpEvent {
                position,
                button: gpui_kit::MouseButton::Left,
                click_count: count,
                ..Default::default()
            });
            draw(cx);
            cx.update(TextSelection::selected_text)
        };
        let stock = click(cx, second);
        let retained = click(cx, first);
        assert!(!stock.is_empty());
        assert_eq!(retained, stock, "real {count}-click complete-run parity");
        if count == 2 {
            assert_eq!(retained, "alpha");
        }
    }
}
