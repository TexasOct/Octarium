use gpui_kit::{TestAppContext, test::TestWindowExt as _};

use crate::panel::{
    completion::trigger,
    tests::{activate, focus_composer, paint, setup},
};

#[gpui_kit::test]
fn file_completion_centers_single_line_rows_and_keeps_more_choices_inside_the_pane(
    cx: &mut TestAppContext,
) {
    use gpui_kit::{px, size};

    use crate::theme;
    let (_, panel, cx) = setup(cx, 0);
    activate(&panel, true, cx);
    focus_composer(&panel, cx);
    cx.update(|window, cx| window.input("@", cx));
    let entries = (0..12)
        .map(|ix| format!("crates/很长的真实目录名-and-a-long-component-{ix}/"))
        .collect::<Vec<_>>();
    for appearance in [
        theme::AppearancePreference::Light,
        theme::AppearancePreference::Dark,
    ] {
        cx.update(|window, cx| {
            theme::register_themes(cx);
            theme::apply_theme(theme::ThemePreset::Teal, appearance, window, cx);
        });
        for rem in [16., 20.] {
            cx.update(|window, cx| {
                gpui_kit::component::Theme::global_mut(cx).font_size = px(rem);
                window.set_rem_size(px(rem));
            });
            for height in [400., 900.] {
                cx.simulate_resize(size(px(720.), px(height)));
                panel.update(cx, |panel, cx| {
                    let completion = &mut panel.composer_state.completion;
                    completion.query = Some(('@', 0..1, String::new()));
                    completion.entries = entries.clone();
                    completion.selected = 0;
                    completion.loading = false;
                    completion.error = None;
                    completion
                        .scroll
                        .set_offset(gpui_kit::point(px(0.), px(0.)));
                    cx.notify();
                });
                for _ in 0..4 {
                    paint(&panel, cx);
                }
                cx.update(|window, _| {
                    let menu = window.find("composer-completion").bounds();
                    let frame = window.find("session-composer-column").bounds();
                    let epsilon = px(1.);
                    assert!(
                        menu.top() >= -epsilon
                            && frame.bottom() <= window.viewport_size().height + epsilon,
                        "menu={menu:?}, frame={frame:?}, viewport={:?}",
                        window.viewport_size()
                    );
                    assert!(menu.bottom() <= frame.top() + epsilon);
                    let mut fully_visible = 0;
                    for (ix, entry) in entries.iter().enumerate() {
                        let row = window.find(("composer-completion-item", ix)).bounds();
                        let name = window.find(("composer-file-completion-name", ix)).bounds();
                        let icon = window.find(("composer-file-completion-icon", ix)).bounds();
                        assert_eq!(row.size.height, px(rem * 1.75));
                        assert_eq!(icon.size.height, px(rem));
                        assert!(name.size.height <= px(rem * 1.25) + epsilon);
                        assert!((icon.center().y - name.center().y).abs() <= epsilon);
                        assert!(icon.left() >= row.left() && name.right() <= row.right());
                        assert_eq!(
                            window.find(("composer-file-completion-name", ix)).label(),
                            Some(entry.as_str())
                        );
                        if row.top() >= menu.top() && row.bottom() <= menu.bottom() {
                            fully_visible += 1;
                        }
                    }
                    if height == 900. {
                        assert!(
                            fully_visible >= 7,
                            "expected at least 7 full rows, got {fully_visible} inside {menu:?}"
                        );
                    }
                });
                for _ in 0..11 {
                    cx.update(|window, cx| window.press("down", cx));
                }
                for _ in 0..4 {
                    paint(&panel, cx);
                }
                cx.update(|window, _| {
                    let menu = window.find("composer-completion").bounds();
                    let row = window.find(("composer-completion-item", 11usize)).bounds();
                    assert!(
                        row.top() >= menu.top() - px(1.) && row.bottom() <= menu.bottom() + px(1.),
                        "keyboard target {row:?} outside {menu:?}"
                    );
                });
                assert_eq!(
                    panel.read_with(cx, |p, _| p.composer_state.completion.entries.clone()),
                    entries
                );
            }
        }
    }
    cx.update(|window, cx| window.press("tab", cx));
    assert_eq!(
        panel.read_with(cx, |p, cx| p
            .composer_state
            .composer
            .read(cx)
            .value()
            .to_string()),
        format!("@{}", entries[11])
    );
}

#[gpui_kit::test]
fn file_completion_leaves_a_grown_editor_inside_a_short_pane(cx: &mut TestAppContext) {
    use gpui_kit::{px, size};
    let (_, panel, cx) = setup(cx, 0);
    activate(&panel, true, cx);
    for rem in [16., 20.] {
        cx.update(|window, cx| {
            gpui_kit::component::Theme::global_mut(cx).font_size = px(rem);
            window.set_rem_size(px(rem));
        });
        cx.simulate_resize(size(px(720.), px(400.)));
        let text = format!("{}@", "A retained multiline draft\n".repeat(20));
        panel.update_in(cx, |panel, window, cx| {
            panel.set_composer_value(text.clone(), window, cx);
            panel.composer_state.composer.update(cx, |editor, cx| {
                editor.set_selected_range(text.len()..text.len(), cx)
            });
        });
        for _ in 0..4 {
            paint(&panel, cx);
        }
        panel.update(cx, |panel, cx| {
            let completion = &mut panel.composer_state.completion;
            completion.query = Some(('@', text.len() - 1..text.len(), String::new()));
            completion.entries = (0..12).map(|i| format!("crates/entry-{i}/")).collect();
            completion.loading = false;
            completion.error = None;
            cx.notify();
        });
        for _ in 0..4 {
            paint(&panel, cx);
        }
        cx.update(|window, _| {
            let menu = window.find("composer-completion").bounds();
            let input = window.find("session-composer-input").bounds();
            let frame = window.find("session-composer-column").bounds();
            assert!(
                input.size.height > px(200.),
                "editor must actually grow: {input:?}"
            );
            assert!(
                menu.size.height > px(0.) && menu.top() >= px(0.),
                "menu={menu:?}, frame={frame:?}"
            );
            assert!(frame.bottom() <= window.viewport_size().height);
            assert!(menu.bottom() <= frame.top());
        });
        assert_eq!(
            panel.read_with(cx, |panel, cx| panel
                .composer_state
                .composer
                .read(cx)
                .value()
                .to_string()),
            text
        );
    }
}

#[gpui_kit::test]
fn file_completion_empty_loading_and_failure_share_one_compact_status_row(cx: &mut TestAppContext) {
    use gpui_kit::{px, size};

    use crate::domain::settings::locale::SupportedLocale;
    let (_, panel, cx) = setup(cx, 0);
    activate(&panel, true, cx);
    for locale in [SupportedLocale::EnUs, SupportedLocale::ZhCn] {
        panel.update_in(cx, |panel, window, cx| panel.set_locale(locale, window, cx));
        cx.simulate_resize(size(px(720.), px(500.)));
        for (loading, error, expected) in [
            (
                false,
                None,
                if locale == SupportedLocale::ZhCn {
                    "没有找到文件或目录"
                } else {
                    "No files or folders found"
                },
            ),
            (
                true,
                None,
                if locale == SupportedLocale::ZhCn {
                    "正在加载文件和目录…"
                } else {
                    "Loading files and folders…"
                },
            ),
            (
                false,
                Some(
                    "Directory unavailable: permission denied for crates/private/path/with/a/long/name",
                ),
                "Directory unavailable: permission denied for crates/private/path/with/a/long/name",
            ),
            (
                false,
                Some("Directory unavailable:\npermission denied\r\ntry again"),
                "Directory unavailable:\npermission denied\r\ntry again",
            ),
        ] {
            panel.update(cx, |panel, cx| {
                let completion = &mut panel.composer_state.completion;
                completion.query = Some(('@', 0..1, String::new()));
                completion.entries.clear();
                completion.loading = loading;
                completion.error = error.map(str::to_owned);
                cx.notify();
            });
            for _ in 0..4 {
                paint(&panel, cx);
            }
            cx.update(|window, _| {
                let status = window.find("composer-file-completion-status").bounds();
                let menu = window.find("composer-completion").bounds();
                let message = window.find("composer-file-completion-status-message");
                assert_eq!(message.label(), Some(expected));
                assert!(message.bounds().size.height <= px(20.));
                assert!(status.size.height <= px(28.) && menu.size.height <= px(40.));
                assert!(
                    window
                        .try_find(("composer-completion-item", 0usize))
                        .is_none()
                );
                assert_eq!(
                    window.try_find("retry-composer-completion").is_some(),
                    error.is_some()
                );
            });
        }
    }
    cx.update(|window, cx| window.click("session-composer-input", cx));
    assert!(panel.read_with(cx, |panel, _| {
        panel.composer_state.completion.query.is_none()
    }));
}

#[gpui_kit::test]
fn file_and_command_completion_share_composer_frame_at_wide_and_narrow_widths(
    cx: &mut TestAppContext,
) {
    use gpui_kit::{px, size};
    let (_, panel, cx) = setup(cx, 0);
    activate(&panel, true, cx);
    for kind in ['@', '/'] {
        panel.update(cx, |panel, cx| {
            let completion = &mut panel.composer_state.completion;
            completion.query = Some((kind, 0..1, String::new()));
            completion.entries = vec!["src".into()];
            completion.loading = false;
            completion.error = None;
            cx.notify();
        });
        for width in [2400., 720.] {
            cx.simulate_resize(size(px(width), px(1200.)));
            for _ in 0..4 {
                paint(&panel, cx);
            }
            cx.update(|window, _| {
                let menu = window.find("composer-completion").bounds();
                let frame = window.find("session-composer-column").bounds();
                assert!(menu.size.height > px(0.));
                assert_eq!(menu.left(), frame.left());
                assert_eq!(menu.right(), frame.right());
            });
        }
    }
}

#[gpui_kit::test]
fn slash_completion_multiline_metadata_stays_inside_single_line_rows(cx: &mut TestAppContext) {
    use gpui_kit::{px, size};
    use octarium_api::queries::SessionCommand;

    use crate::theme;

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
        input_hint: Some("[query] Optional arguments\nKeep this as guidance, not input".into()),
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
                let hint = window.find("composer-completion-input-hint");
                assert_eq!(
                    hint.label(),
                    Some("[query] Optional arguments\nKeep this as guidance, not input")
                );
                let hint_bounds = hint.bounds();
                let card = window.find("composer-completion-detail").bounds();
                assert!(
                    hint_bounds.size.height > px(0.)
                        && hint_bounds.size.height <= label.line_height * 2. + epsilon
                );
                assert!(
                    hint_bounds.left() >= card.left() - epsilon
                        && hint_bounds.right() <= card.right() + epsilon
                );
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
