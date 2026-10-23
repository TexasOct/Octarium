//! Production Root keyboard and geometry controls; no synthetic buffer rows.
use super::{TestAppContext, activate, paint, setup};
use gpui_kit::{px, size, test::TestWindowExt as _};

#[gpui_kit::test]
fn visible_frame_padding_acquires_the_retained_content_sized_editor(cx: &mut TestAppContext) {
    let (_, panel, cx) = setup(cx, 0);
    activate(&panel, true, cx);
    for _ in 0..4 {
        paint(&panel, cx);
    }
    let editor = panel.read_with(cx, |panel, _| panel.composer_state.composer.clone());
    let click = cx.update(|window, cx| {
        let frame = window.find("session-composer-column").bounds();
        let click = gpui_kit::point(frame.left() + px(24.), frame.top() + px(24.));
        let engine = editor.read(cx).input_bounds();
        assert!(
            engine.top() - frame.top() <= px(16.),
            "first-line viewport must start near the frame top: {:?}",
            engine.top() - frame.top()
        );
        assert!(!panel.read(cx).composer_focus_handle(cx).is_focused(window));
        click
    });
    cx.simulate_click(click, Default::default());
    paint(&panel, cx);
    cx.update(|window, cx| {
        assert!(panel.read(cx).composer_focus_handle(cx).is_focused(window));
        window.input("frame click", cx);
        assert_eq!(editor.read(cx).value(), "frame click");
        assert_eq!(
            panel.read(cx).composer_state.composer.entity_id(),
            editor.entity_id()
        );
        let frame = window.find("session-composer-column").bounds();
        let first = editor.read(cx).range_to_bounds(&(0..0)).unwrap();
        assert!(first.top() - frame.top() <= px(16.));
    });
}

#[gpui_kit::test]
fn newline_growth_caps_scrolls_and_shrinks_without_replacing_editor(cx: &mut TestAppContext) {
    let (_, panel, cx) = setup(cx, 2);
    activate(&panel, true, cx);
    for _ in 0..4 {
        paint(&panel, cx);
    }
    let editor = panel.read_with(cx, |panel, _| panel.composer_state.composer.clone());
    let target = gpui_kit::ElementId::from(("input", editor.entity_id()));
    cx.update(|window, cx| {
        window.click(target.clone(), cx);
        window.input("first", cx);
        let initial = window.find(target.clone()).bounds().size.height;
        assert_eq!(initial, crate::theme::sizing::TEXTAREA_HEIGHT);
        for _ in 0..6 {
            window.press("shift-enter", cx);
        }
        assert_eq!(editor.read(cx).value(), "first\n\n\n\n\n\n");
        let grown = window.find(target.clone()).bounds().size.height;
        assert!(grown > initial);
        for _ in 0..30 {
            window.press("shift-enter", cx);
        }
        let capped = window.find(target.clone()).bounds().size.height;
        assert!(capped > grown && capped <= super::super::layout::COMPOSER_MAX_HEIGHT);
        assert!(editor.read(cx).scroll_offset().y < px(0.));
        let state = editor.read(cx);
        let caret = state.cursor_layout().unwrap().0;
        assert!(caret.bottom() + state.scroll_offset().y <= state.input_bounds().bottom());
        window.press("secondary-a", cx);
        window.press("backspace", cx);
        assert_eq!(editor.read(cx).value(), "");
        assert_eq!(window.find(target.clone()).bounds().size.height, initial);
        let frame = window.find("session-composer-column").bounds();
        assert!(editor.read(cx).input_bounds().top() - frame.top() <= px(16.));
        assert_eq!(
            panel.read(cx).composer_state.composer.entity_id(),
            editor.entity_id()
        );
    });
}

#[gpui_kit::test]
fn long_tokens_reflow_at_real_pane_width_without_mutating_source(cx: &mut TestAppContext) {
    let (_, panel, cx) = setup(cx, 2);
    activate(&panel, true, cx);
    let editor = panel.read_with(cx, |panel, _| panel.composer_state.composer.clone());
    let target = gpui_kit::ElementId::from(("input", editor.entity_id()));
    for value in ["x".repeat(160), "中文".repeat(80)] {
        for _ in 0..4 {
            paint(&panel, cx);
        }
        cx.update(|window, cx| {
            window.click(target.clone(), cx);
            window.press("secondary-a", cx);
            window.input(&value, cx);
        });
        let mut heights = Vec::new();
        for width in [2400., 800., 2400.] {
            cx.simulate_resize(size(px(width), px(900.)));
            for _ in 0..4 {
                paint(&panel, cx);
            }
            cx.update(|window, cx| {
                let state = editor.read(cx);
                assert_eq!(state.value().as_ref(), value);
                assert_eq!(state.cursor(), value.len());
                assert_eq!(state.selected_range(), value.len()..value.len());
                assert_eq!(state.cursor_position().line, 0);
                let caret = state.cursor_layout().unwrap().0;
                assert!(
                    caret.top() > state.input_bounds().top(),
                    "long token must wrap"
                );
                let frame = window.find("session-composer-column").bounds();
                let start = state.range_to_bounds(&(0..0)).unwrap();
                let left = start.left() - frame.left();
                let right = frame.right() - state.input_bounds().right()
                    + super::super::layout::COMPOSER_WRAP_RESERVE;
                assert!(
                    (left - right).abs() <= px(1.),
                    "actual wrap clearance {left:?}/{right:?}"
                );
                for (offset, character) in value.char_indices() {
                    let glyph = state
                        .range_to_bounds(&(offset..offset + character.len_utf8()))
                        .expect("each source character has rendered geometry");
                    assert!(glyph.left() >= frame.left() + left - px(1.));
                    assert!(glyph.right() <= frame.right() - right + px(1.));
                }
                heights.push(window.find(target.clone()).bounds().size.height);
                assert_eq!(
                    panel.read(cx).composer_state.composer.entity_id(),
                    editor.entity_id()
                );
            });
        }
        assert!(heights[1] > heights[0]);
        assert_eq!(heights[0], heights[2]);
    }
}
