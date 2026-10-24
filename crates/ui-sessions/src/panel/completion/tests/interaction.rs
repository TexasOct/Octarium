use crate::panel::completion::trigger;
use crate::panel::tests::{activate, focus_composer, paint, setup};
use gpui_kit::{TestAppContext, test::TestWindowExt as _};

#[gpui_kit::test]
fn slash_completion_multiline_metadata_stays_inside_single_line_rows(cx: &mut TestAppContext) {
    use crate::theme;
    use gpui_kit::{px, size};
    use minipi_api::queries::SessionCommand;

    let (_, panel, cx) = setup(cx, 0);
    activate(&panel, true, cx);
    panel.update_in(cx, |panel, window, cx| {
        panel.set_composer_value("/".into(), window, cx);
        panel.composer_state.composer.update(cx, |editor, cx| {
            editor.set_selected_range(1..1, cx);
        });
    });
    cx.run_until_parked();
    focus_composer(&panel, cx);

    let metadata = [
        ("ctx-doctor", "Inspect\ncontext\nhealth\nnow"),
        ("index", " Index\r\nsource\tfiles "),
        ("insight", "洞察\u{3000}项目\n状态"),
        ("purge", "\tPurge\u{a0}cache\nentries"),
        (
            "a-very-long-extension-command-name-for-narrow-panes",
            "Status\nready",
        ),
        ("sixth", "Sixth command"),
        ("seventh", "Seventh command"),
        ("tail-command", "Tail\ncommand"),
    ]
    .into_iter()
    .map(|(name, description)| SessionCommand {
        name: name.into(),
        description: Some(description.into()),
        source: "extension".into(),
    })
    .collect::<Vec<_>>();
    panel.update(cx, |panel, cx| {
        let completion = &mut panel.composer_state.completion;
        completion.entries = metadata
            .iter()
            .map(|command| command.name.clone())
            .collect();
        completion.metadata = metadata.clone();
        completion.query = Some(('/', 0..1, String::new()));
        completion.selected = 0;
        completion.loading = false;
        completion.error = None;
        cx.notify();
    });

    let body = theme::typography::BODY_MEDIUM;
    let label = theme::typography::LABEL_MEDIUM;
    let epsilon = px(1.);
    for appearance in [
        theme::AppearancePreference::Light,
        theme::AppearancePreference::Dark,
    ] {
        cx.update(|window, cx| {
            theme::register_themes(cx);
            theme::apply_theme(theme::ThemePreset::Teal, appearance, window, cx);
        });
        for width in [360., 470., 1200.] {
            // The stock Root harness gives each session pane half the window.
            cx.simulate_resize(size(px(width * 2.), px(1600.)));
            for _ in 0..4 {
                paint(&panel, cx);
            }
            cx.update(|window, _| {
                let mut previous_bottom = None;
                for ix in 0usize..5 {
                    let row = window.find(("composer-completion-item", ix)).bounds();
                    let name = window.find(("composer-completion-name", ix)).bounds();
                    let description = window
                        .find(("composer-completion-description", ix))
                        .bounds();
                    assert!(
                        description.size.height > px(0.)
                            && description.size.height <= label.line_height + epsilon,
                        "pane {width}, row {ix}: description must occupy one physical line; \
                         description={description:?}, row={row:?}"
                    );
                    assert!(
                        name.size.height > px(0.) && name.size.height <= body.line_height + epsilon,
                        "pane {width}, row {ix}: name must occupy one physical line; \
                         name={name:?}, row={row:?}"
                    );
                    for bounds in [name, description] {
                        assert!(
                            bounds.top() >= row.top() - epsilon
                                && bounds.bottom() <= row.bottom() + epsilon,
                            "pane {width}, row {ix}: text box {bounds:?} exceeds {row:?}"
                        );
                    }
                    if let Some(bottom) = previous_bottom {
                        assert!(row.top() >= bottom - epsilon);
                    }
                    previous_bottom = Some(row.bottom());
                }
                let detail = window
                    .find("composer-completion-detail-description")
                    .bounds();
                assert!(
                    detail.size.height > label.line_height
                        && detail.size.height <= label.line_height * 3. + epsilon,
                    "selected command's original multiline detail must remain bounded \
                     separately from the list summary: {detail:?}"
                );
            });
            panel.read_with(cx, |panel, cx| {
                assert_eq!(panel.composer_state.completion.metadata, metadata);
                assert_eq!(panel.composer_state.composer.read(cx).value().as_ref(), "/");
            });
        }
    }

    for _ in 0..7 {
        cx.update(|window, cx| window.press("down", cx));
    }
    for _ in 0..4 {
        paint(&panel, cx);
    }
    panel.read_with(cx, |panel, _| {
        assert_eq!(panel.composer_state.completion.selected, 7);
        assert_eq!(panel.composer_state.completion.metadata, metadata);
    });
    cx.update(|window, _| {
        let list = window.find("composer-completion-list").bounds();
        let row = window.find(("composer-completion-item", 7usize)).bounds();
        assert!(
            row.top() >= list.top() - epsilon && row.bottom() <= list.bottom() + epsilon,
            "keyboard-selected row must scroll fully into view: {row:?} in {list:?}"
        );
        for id in [
            ("composer-completion-name", 7_usize),
            ("composer-completion-description", 7_usize),
        ] {
            let text = window.find(id).bounds();
            assert!(
                text.top() >= row.top() - epsilon && text.bottom() <= row.bottom() + epsilon,
                "selected row text {text:?} exceeds {row:?}"
            );
        }
    });
    cx.update(|window, cx| window.press("tab", cx));
    panel.read_with(cx, |panel, cx| {
        assert_eq!(
            panel.composer_state.composer.read(cx).value().as_ref(),
            "/tail-command "
        );
        assert_eq!(panel.composer_state.completion.metadata, metadata);
    });
}

#[gpui_kit::test]
fn completion_replaces_entire_token_preserving_following_prompt(cx: &mut TestAppContext) {
    let (_, panel, cx) = setup(cx, 0);
    for (text, cursor, name, expected) in [
        ("/agent tail", 3, "agent", "/agent tail"),
        ("@src/main.rs tail", 7, "src/main.rs", "@src/main.rs tail"),
    ] {
        panel.update_in(cx, |panel, window, cx| {
            panel.set_composer_value(text.into(), window, cx);
            panel.composer_state.completion.query = trigger(text, cursor);
            panel.composer_state.completion.entries = vec![name.into()];
            panel.composer_state.completion.selected = 0;
            panel.accept_completion(window, cx);
            assert_eq!(
                panel.composer_state.composer.read(cx).value().as_ref(),
                expected
            );
        });
    }
}

#[gpui_kit::test]
fn marked_composition_keeps_every_completion_key_with_the_input(cx: &mut TestAppContext) {
    use gpui_kit::InputHandler as _;
    let (_, panel, cx) = setup(cx, 0);
    activate(&panel, true, cx);
    focus_composer(&panel, cx);
    panel.update_in(cx, |panel, window, cx| {
        let mut handler = gpui_kit::ElementInputHandler::new(
            panel.composer_state.composer.read(cx).input_bounds(),
            panel.composer_state.composer.clone(),
        );
        handler.replace_and_mark_text_in_range(None, "/ag", Some(3..3), window, cx);
        assert!(handler.marked_text_range(window, cx).is_some());
        panel.composer_state.completion.query = Some(('/', 0..3, "ag".into()));
        panel.composer_state.completion.entries = vec!["agent".into(), "agents".into()];
        for key in ["down", "up", "tab", "enter", "escape"] {
            panel.completion_action(key, window, cx);
            assert_eq!(panel.composer_state.completion.selected, 0);
            assert!(panel.composer_state.completion.query.is_some());
            assert_eq!(
                panel.composer_state.composer.read(cx).value().as_ref(),
                "/ag"
            );
        }
    });
}

#[gpui_kit::test]
fn completion_tab_edits_without_submitting_and_escape_dismisses(cx: &mut TestAppContext) {
    let (_, panel, cx) = setup(cx, 0);
    activate(&panel, true, cx);
    focus_composer(&panel, cx);
    cx.update(|window, cx| window.input("/ag", cx));
    panel.update(cx, |panel, cx| {
        panel.composer_state.completion.query = Some(('/', 0..3, "ag".into()));
        panel.composer_state.completion.entries = vec!["agent".into(), "agents".into()];
        panel.composer_state.completion.loading = false;
        panel.composer_state.completion.error = None;
        cx.notify();
    });
    paint(&panel, cx);
    cx.update(|window, cx| window.press("down", cx));
    cx.update(|window, cx| window.press("tab", cx));
    assert_eq!(
        panel.update(cx, |panel, cx| panel
            .composer_state
            .composer
            .read(cx)
            .value()
            .to_string()),
        "/agents "
    );
    panel.update(cx, |panel, cx| {
        panel.composer_state.completion.query = Some(('@', 0..1, String::new()));
        cx.notify();
    });
    paint(&panel, cx);
    cx.update(|window, cx| window.press("escape", cx));
    assert!(panel.update(cx, |panel, _| {
        panel.composer_state.completion.query.is_none()
    }));
}
