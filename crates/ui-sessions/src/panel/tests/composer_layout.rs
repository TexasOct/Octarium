//! Production Root keyboard and geometry controls; no synthetic buffer rows.
use gpui_kit::{Styled as _, px, size, test::TestWindowExt as _};

use super::{TestAppContext, activate, paint, setup};

#[gpui_kit::test]
fn quiet_composer_owns_an_opaque_input_surface_without_clipping_focus(cx: &mut TestAppContext) {
    let (_, _, cx) = setup(cx, 0);
    cx.update(|_, cx| crate::theme::register_themes(cx));
    for appearance in [
        crate::theme::AppearancePreference::Light,
        crate::theme::AppearancePreference::Dark,
    ] {
        cx.update(|window, cx| {
            crate::theme::apply_theme(crate::theme::ThemePreset::Teal, appearance, window, cx);
            let tokens = crate::theme::MaterialTokens::current(cx);
            let mut frame = super::super::composer::composer_input_frame(&tokens);
            let mut unclipped = gpui_kit::div();
            let style = frame.style();
            assert_eq!(style.background, Some(tokens.surface_container.into()));
            assert_eq!(tokens.surface_container.a, 1.);
            assert_eq!(style.border_color, Some(tokens.outline_variant));
            assert_eq!(tokens.outline_variant.a, 1.);
            assert_eq!(
                style.corner_radii.top_left,
                Some(crate::theme::shape::INPUT.into())
            );
            assert_eq!(style.overflow, unclipped.style().overflow);
            assert!(style.box_shadow.is_none());
        });
    }
}

#[gpui_kit::test]
fn toolbar_keeps_one_row_inside_the_shared_reading_column(cx: &mut TestAppContext) {
    let (_, panel, cx) = setup(cx, 2);
    activate(&panel, true, cx);
    let mut toolbar_heights = Vec::new();
    for width in [2400., 560., 2400.] {
        cx.simulate_resize(size(px(width), px(900.)));
        for _ in 0..4 {
            paint(&panel, cx);
        }
        cx.update(|window, _| {
            let frame = window.find("session-composer-column").bounds();
            let reading = window.find("session-reading-column-0").bounds();
            assert_eq!(frame.origin.x, reading.origin.x);
            assert_eq!(frame.size.width, reading.size.width);
            let input = window.find("session-composer-input").bounds();
            let toolbar = window.find("session-composer-toolbar").bounds();
            let send = window.find("session-composer-send").bounds();
            let attach = window.find("session-attach-images").bounds();
            assert!(input.bottom() <= toolbar.top());
            for control in [send, attach] {
                assert!(control.left() >= toolbar.left());
                assert!(control.right() <= toolbar.right());
                assert!(control.top() >= toolbar.top());
                assert!(control.bottom() <= toolbar.bottom());
            }
            assert!(toolbar.bottom() < frame.bottom());
            toolbar_heights.push(toolbar.size.height);
        });
    }
    assert_eq!(toolbar_heights[1], toolbar_heights[0]);
    assert_eq!(toolbar_heights[0], toolbar_heights[2]);
}

#[gpui_kit::test]
fn long_model_and_factual_context_keep_toolbar_lanes_inside_both_appearances(
    cx: &mut TestAppContext,
) {
    let (mut source, resource, panel, cx) = super::setup_source(cx, 0);
    let name = "A long model name with extended capabilities and a shared provider identity";
    source.resource.settings.local = Some(crate::panel::tests::decode_agent_selection(
        serde_json::json!({
            "sessionId":"session-probe",
            "model":{"provider":"alpha","id":"shared","name":name,"reasoning":true,"contextWindow":100000},
            "thinkingLevel":"xhigh"
        })
    ).unwrap());
    source.resource.settings.levels = vec![octarium_agent_protocol::ThinkingLevel::Xhigh];
    source.resource.settings.levels_model = Some(
        crate::panel::tests::decode_agent_model(
            serde_json::json!({"provider":"alpha","id":"shared","name":name,"reasoning":true}),
        )
        .unwrap()
        .identity(),
    );
    source.resource.conversation_mut().context_tokens = Some(28000);
    source.publish(&resource, cx);
    activate(&panel, true, cx);
    cx.update(|_, cx| crate::theme::register_themes(cx));
    let editor = panel.read_with(cx, |panel, _| panel.composer_state.composer.clone());
    for appearance in [
        crate::theme::AppearancePreference::Light,
        crate::theme::AppearancePreference::Dark,
    ] {
        cx.update(|window, cx| {
            crate::theme::apply_theme(crate::theme::ThemePreset::Teal, appearance, window, cx);
        });
        for width in [2400., 560., 2400.] {
            cx.simulate_resize(size(px(width), px(900.)));
            for _ in 0..4 {
                paint(&panel, cx);
            }
            cx.update(|window, _| {
                let toolbar = window.find("session-composer-toolbar").bounds();
                let model = window.find("session-model-context");
                assert!(
                    model
                        .label()
                        .is_some_and(|label| label.contains(name) && label.contains("alpha"))
                );
                assert!(
                    model.bounds().size.width <= gpui_kit::rems(11.25).to_pixels(window.rem_size())
                );
                for id in [
                    "session-model-context",
                    "session-thinking-level",
                    "session-attach-images",
                    "session-context-usage",
                    "session-composer-send",
                ] {
                    let control = window.find(id).bounds();
                    assert!(control.left() >= toolbar.left(), "{id} left");
                    assert!(control.right() <= toolbar.right(), "{id} right");
                    assert!(control.top() >= toolbar.top(), "{id} top");
                    assert!(control.bottom() <= toolbar.bottom(), "{id} bottom");
                }
                let model = window.find("session-model-context").bounds();
                let thinking = window.find("session-thinking-level").bounds();
                assert!(
                    thinking.left() - model.right()
                        <= gpui_kit::rems(1.5).to_pixels(window.rem_size()),
                    "model and thinking stay one control group: {model:?} {thinking:?}"
                );
                let context = window.find("session-context-usage").bounds();
                let send = window.find("session-composer-send").bounds();
                assert!(context.right() <= send.left());
                assert_eq!(context.center().y, send.center().y);
            });
            assert_eq!(
                editor.entity_id(),
                panel.read_with(cx, |panel, _| panel.composer_state.composer.entity_id())
            );
        }
    }
}

#[gpui_kit::test]
fn full_acp_controls_remain_bounded_at_narrow_width_and_large_text(cx: &mut TestAppContext) {
    use octarium_agent_protocol::{SessionSettingsFacts, ThinkingLevel};
    use octarium_domain::session::settings::SessionOption;
    use octarium_sessions::{SettingsFailure, SettingsFailureKind};
    let (mut source, resource, panel, cx) = super::setup_source(cx, 0);
    source.resource.attach_runtime(1).unwrap();
    source
        .resource
        .set_runtime_state(crate::domain::RuntimeState::Running);
    source.agent = Some("acp".into());
    source.agents = vec![octarium_api::snapshots::AgentOption::new(
        "acp",
        "Codex ACP with an intentionally long agent label",
        true,
        None,
    )];
    source.session_settings_required = true;
    let mut selection = super::decode_agent_selection(serde_json::json!({
        "sessionId":"session-probe",
        "model":{"provider":"acp","id":"long-model","name":"A very long ACP model label for a narrow toolbar","reasoning":true},
        "thinkingLevel":"high"
    })).unwrap();
    selection.settings = Some(
        SessionSettingsFacts::discovered(9, vec![], true, true)
            .with_options(vec![SessionOption::boolean("fast", "Fast mode", false)]),
    );
    source.resource.settings.levels_model = selection.model.as_ref().map(|model| model.identity());
    source.resource.settings.levels = vec![ThinkingLevel::High];
    source.resource.settings.confirmed = Some(selection);
    source.resource.settings.runtime_confirmed = true;
    source.resource.settings.failure = Some(SettingsFailure {
        kind: SettingsFailureKind::Read,
        detail: "fixture read refused".into(),
    });
    source.publish(&resource, cx);
    activate(&panel, true, cx);
    super::focus_composer(&panel, cx);
    cx.update(|window, cx| window.input("retain complete ACP draft", cx));
    cx.update(|_, cx| crate::theme::register_themes(cx));
    let editor = panel.read_with(cx, |panel, _| panel.composer_state.composer.clone());
    for locale in [
        crate::domain::settings::locale::SupportedLocale::EnUs,
        crate::domain::settings::locale::SupportedLocale::ZhCn,
    ] {
        panel.update_in(cx, |panel, window, cx| panel.set_locale(locale, window, cx));
        for appearance in [
            crate::theme::AppearancePreference::Light,
            crate::theme::AppearancePreference::Dark,
        ] {
            for rem in [16., 20.] {
                cx.update(|window, cx| {
                    crate::theme::apply_theme(
                        crate::theme::ThemePreset::Teal,
                        appearance,
                        window,
                        cx,
                    );
                    gpui_kit::component::Theme::global_mut(cx).font_size = px(rem);
                    window.set_rem_size(px(rem));
                    cx.notify(panel.entity_id());
                });
                for width in [1120., 560., 1120.] {
                    cx.simulate_resize(size(px(width), px(900.)));
                    for _ in 0..4 {
                        paint(&panel, cx);
                    }
                    cx.update(|window, _| {
                        let frame = window.find("session-composer-column").bounds();
                        assert!(
                            window
                                .try_find("session-composer-additional-settings")
                                .is_none()
                        );
                        let toolbar = window.find("session-composer-toolbar").bounds();
                        let input = window.find("session-composer-input").bounds();
                        assert!(input.bottom() <= toolbar.top());
                        assert!(window.try_find("session-token-usage").is_none());
                        assert!(window.try_find("session-context-inspect").is_none());
                        let agent = window.find("session-agent").bounds();
                        let model = window.find("session-model-context").bounds();
                        let thinking = window.find("session-thinking-level").bounds();
                        assert!(agent.right() <= model.left());
                        assert!(model.right() <= thinking.left());
                        assert_eq!(agent.center().y, model.center().y);
                        assert_eq!(model.center().y, thinking.center().y);
                        let viewport = window.find("session-composer-settings").bounds();
                        let stop = window.find("session-stop").bounds();
                        assert!(viewport.left() >= toolbar.left());
                        assert!(
                            viewport.right() <= stop.left(),
                            "settings cannot cover actions"
                        );
                        let mut primary = Vec::new();
                        for id in [
                            "session-attach-images",
                            "session-stop",
                            "session-composer-send",
                        ] {
                            let bounds = window.find(id).bounds();
                            assert!(
                                bounds.size.width > px(0.) && bounds.size.height > px(0.),
                                "{id} remains operable"
                            );
                            assert!(
                                bounds.left() >= toolbar.left()
                                    && bounds.right() <= toolbar.right(),
                                "{id}: {bounds:?} within {toolbar:?}"
                            );
                            assert!(
                                bounds.top() >= toolbar.top()
                                    && bounds.bottom() <= toolbar.bottom()
                            );
                            assert_eq!(
                                bounds.center().y,
                                agent.center().y,
                                "{id} stays on the same row"
                            );
                            primary.push(bounds);
                        }
                        for (index, left) in primary.iter().enumerate() {
                            for right in &primary[index + 1..] {
                                assert!(
                                    left.right() <= right.left()
                                        || right.right() <= left.left()
                                        || left.bottom() <= right.top()
                                        || right.bottom() <= left.top(),
                                    "toolbar controls cannot overlap: {left:?} {right:?}"
                                );
                            }
                        }
                        assert!(
                            frame.left() >= px(0.) && frame.right() <= window.viewport_size().width
                        );
                        assert!(frame.bottom() <= window.viewport_size().height);
                    });
                    // An actual narrow Dock pane cannot fit every trigger at
                    // once. The single-row viewport must reveal each retained
                    // keyboard target without moving or covering Stop/Send.
                    for (control, id) in [
                        (
                            crate::panel::settings::toolbar::Control::Agent,
                            "session-agent",
                        ),
                        (
                            crate::panel::settings::toolbar::Control::Model,
                            "session-model-context",
                        ),
                        (
                            crate::panel::settings::toolbar::Control::Thinking,
                            "session-thinking-level",
                        ),
                        (
                            crate::panel::settings::toolbar::Control::Options,
                            "session-options-trigger",
                        ),
                        (
                            crate::panel::settings::toolbar::Control::Retry,
                            "session-settings-retry",
                        ),
                    ] {
                        panel.update_in(cx, |panel, window, cx| {
                            panel.settings_toolbar.focus(control).focus(window, cx);
                        });
                        for _ in 0..4 {
                            paint(&panel, cx);
                        }
                        cx.update(|window, _| {
                            let viewport = window.find("session-composer-settings").bounds();
                            let bounds = window.find(id).bounds();
                            assert!(bounds.size.width > px(0.) && bounds.size.height > px(0.));
                            assert!(
                                bounds.left() >= viewport.left()
                                    && bounds.right() <= viewport.right(),
                                "keyboard target {id}: {bounds:?} inside {viewport:?}"
                            );
                            assert_eq!(
                                bounds.center().y,
                                window.find("session-stop").bounds().center().y
                            );
                            let send = window.find("session-composer-send").bounds();
                            assert!(viewport.right() <= send.left());
                        });
                    }
                    assert_eq!(
                        super::visible_draft(&panel, cx),
                        "retain complete ACP draft"
                    );
                    assert_eq!(
                        editor.entity_id(),
                        panel.read_with(cx, |panel, _| panel.composer_state.composer.entity_id())
                    );
                }
            }
        }
    }
}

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
        assert_eq!(
            initial,
            super::super::composer::COMPOSER_MIN_HEIGHT.to_pixels(window.rem_size())
        );
        assert!(initial < crate::theme::sizing::TEXTAREA_HEIGHT);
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

#[gpui_kit::test]
fn quiet_initial_height_and_toolbar_insets_survive_short_multiline_panes(cx: &mut TestAppContext) {
    let (_, panel, cx) = setup(cx, 0);
    activate(&panel, true, cx);
    cx.simulate_resize(size(px(1120.), px(400.)));
    for _ in 0..4 {
        paint(&panel, cx);
    }
    let editor = panel.read_with(cx, |panel, _| panel.composer_state.composer.clone());
    let target = gpui_kit::ElementId::from(("input", editor.entity_id()));
    cx.update(|window, cx| {
        let frame = window.find("session-composer-column").bounds();
        let input = window.find(target.clone()).bounds();
        let toolbar = window.find("session-composer-toolbar").bounds();
        let send = window.find("session-composer-send").bounds();
        assert_eq!(
            input.size.height,
            gpui_kit::rems(5.5).to_pixels(window.rem_size())
        );
        let first_line = editor.read(cx).input_bounds();
        assert!(first_line.top() - frame.top() <= px(16.));
        assert!(first_line.top() > frame.top());
        assert!(send.top() - toolbar.top() >= px(4.));
        assert!(toolbar.bottom() - send.bottom() >= px(4.));
        assert!(
            frame.size.height <= px(144.),
            "comfortable initial frame: {frame:?}"
        );
        window.click(target.clone(), cx);
        window.input("first\nsecond\nthird\nfourth\nfifth", cx);
        let grown = window.find(target.clone()).bounds();
        assert!(grown.size.height > input.size.height);
        assert!(grown.size.height <= px(240.));
        let frame = window.find("session-composer-column").bounds();
        let send = window.find("session-composer-send").bounds();
        assert!(send.top() >= grown.bottom());
        assert!(send.bottom() < frame.bottom());
        assert!(frame.bottom() <= window.viewport_size().height);
        assert_eq!(
            editor.read(cx).value(),
            "first\nsecond\nthird\nfourth\nfifth"
        );
    });
}

#[gpui_kit::test]
fn preview_blank_and_single_line_have_readable_writing_and_toolbar_bounds(cx: &mut TestAppContext) {
    let (_, panel, cx) = setup(cx, 0);
    activate(&panel, true, cx);
    let editor = panel.read_with(cx, |panel, _| panel.composer_state.composer.clone());
    for rem in [16., 20.] {
        cx.update(|window, cx| {
            gpui_kit::component::Theme::global_mut(cx).font_size = px(rem);
            window.set_rem_size(px(rem));
            cx.notify(panel.entity_id());
        });
        cx.simulate_resize(size(px(1120.), px(400.)));
        for text in ["", "写下你的问题 A readable single line"] {
            cx.update(|window, cx| {
                editor.update(cx, |state, cx| state.set_value(text, window, cx))
            });
            for _ in 0..4 {
                paint(&panel, cx);
            }
            cx.update(|window, cx| {
                let frame = window.find("session-composer-column").bounds();
                let input = window.find("session-composer-input").bounds();
                let toolbar = window.find("session-composer-toolbar").bounds();
                let send = window.find("session-composer-send").bounds();
                let attach = window.find("session-attach-images").bounds();
                assert_eq!(send.size.height, px(rem * 2.));
                assert_eq!(send.size.width, px(rem * 2.));
                // Attach shares the square 2rem action tier with send/stop.
                assert_eq!(attach.size.height, send.size.height);
                assert_eq!(attach.size.width, px(rem * 2.));
                assert_eq!(
                    window
                        .find("session-composer-send-icon")
                        .bounds()
                        .size
                        .height,
                    px(rem * 1.125)
                );
                assert_eq!(
                    window.viewport_size().height - frame.bottom(),
                    px(rem * 1.25)
                );
                assert_eq!(
                    window.find("session-model-value").bounds().size.height,
                    px(rem * 1.25)
                );
                assert_eq!(
                    window.find("session-thinking-value").bounds().size.height,
                    px(rem * 1.25)
                );
                assert_eq!(
                    window.find("session-thinking-icon").bounds().size.height,
                    px(rem)
                );
                assert_eq!(toolbar.bottom() - send.bottom(), px(rem * 0.5));
                assert!(
                    input.size.height >= px(5.5 * rem),
                    "writing area must exceed the old 4rem frame"
                );
                assert!(frame.size.height >= px(110. * rem / 16.));
                assert!(frame.size.height <= px(144. * rem / 16.));
                assert!(input.bottom() <= toolbar.top());
                assert!(send.bottom() < frame.bottom());
                assert!(frame.bottom() <= window.viewport_size().height);
                let first = editor.read(cx).input_bounds();
                assert!(first.top() - frame.top() >= px(8.));
                assert!(first.top() - frame.top() <= px(16. * rem / 16.));
            });
        }
    }
}
