//! Timeline marker rows and their retained details.
use super::*;

#[gpui_kit::test]
fn marker_rows_render_from_the_retained_timeline(cx: &mut TestAppContext) {
    let (mut source, r, p, cx) = setup_source(cx, 0);
    install_source(
        &mut source,
        &r,
        vec![TimelineItem::Marker(TimelineMarker {
            id: "marker".into(),
            kind: crate::domain::MarkerKind::BackgroundTask,
            title: "Background task started".into(),
            detail: Some("cargo test".into()),
            state: Some(crate::domain::ActivityState::Running),
            raw: None,
            source: crate::domain::TimelineSource::Live,
        })],
        cx,
    );
    activate(&p, true, cx);
    let mut rendered = paint(&p, cx);
    rendered.sort_unstable();
    assert_eq!(rendered, vec![0]);
    assert_eq!(
        p.read_with(cx, |p, _| p
            .transcript
            .activity_groups
            .borrow()
            .headers
            .values()
            .next()
            .unwrap()
            .children
            .len()),
        1
    );
    cx.update(|w, _| {
        assert!(
            w.find("session-marker-content")
                .label()
                .unwrap()
                .contains("Background task started")
        )
    });
}

#[gpui_kit::test]
fn unmatched_marker_details_have_one_plain_body_and_retain_distinct_raw_data(
    cx: &mut TestAppContext,
) {
    let (mut source, resource, panel, cx) = setup_source(cx, 0);
    activate(&panel, true, cx);
    for raw in [
        None,
        Some(json!({"detail":"different raw detail","extra":42})),
    ] {
        install_source(
            &mut source,
            &resource,
            vec![TimelineItem::Marker(TimelineMarker {
                id: "unmatched-marker".into(),
                kind: crate::domain::MarkerKind::BackgroundTask,
                title: "Background task updated".into(),
                detail: Some("cargo test".into()),
                state: None,
                raw: raw.clone(),
                source: crate::domain::TimelineSource::Live,
            })],
            cx,
        );
        for appearance in [
            crate::theme::AppearancePreference::Light,
            crate::theme::AppearancePreference::Dark,
        ] {
            theme(appearance, cx);
            for width in [400., 1200.] {
                cx.simulate_resize(gpui_kit::size(
                    gpui_kit::px(width * 2.),
                    gpui_kit::px(1600.),
                ));
                draw(&panel, cx);
                let display = key(&panel, 0, 0, cx);
                cx.update(|window, _| {
                    let row = window.within("session-row-0");
                    assert!(row.try_find("session-detail-preview").is_none());
                    assert!(row.try_find(format!("{display}-header")).is_none());
                    assert_eq!(
                        row.find(format!("{display}-payload-0-0")).label(),
                        Some("cargo test")
                    );
                    if let Some(raw) = &raw {
                        assert_eq!(
                            serde_json::from_str::<serde_json::Value>(
                                row.find(format!("{display}-payload-0-1")).label().unwrap()
                            )
                            .unwrap(),
                            *raw
                        );
                    } else {
                        assert!(row.try_find(format!("{display}-payload-0-1")).is_none());
                    }
                });
                assert!(!expanded(&panel, 0, 0, cx));
            }
        }
    }
}

#[gpui_kit::test]
fn full_markers_keep_localized_activity_states_visible_and_accessible(cx: &mut TestAppContext) {
    use crate::domain::settings::locale::SupportedLocale;
    let (mut source, resource, panel, cx) = setup_source(cx, 0);
    activate(&panel, true, cx);
    for locale in [SupportedLocale::EnUs, SupportedLocale::ZhCn] {
        panel.update_in(cx, |panel, window, cx| panel.set_locale(locale, window, cx));
        for state in [
            crate::domain::ActivityState::Queued,
            crate::domain::ActivityState::Running,
        ] {
            let expected = panel.read_with(cx, |panel, _| {
                panel
                    .locale
                    .text(super::super::super::locale::activity_state(state))
            });
            install_source(
                &mut source,
                &resource,
                vec![TimelineItem::Marker(TimelineMarker {
                    id: "activity-state".into(),
                    kind: crate::domain::MarkerKind::BackgroundTask,
                    title: "Background task updated".into(),
                    detail: Some("cargo test".into()),
                    state: Some(state),
                    raw: None,
                    source: crate::domain::TimelineSource::Live,
                })],
                cx,
            );
            for appearance in [
                crate::theme::AppearancePreference::Light,
                crate::theme::AppearancePreference::Dark,
            ] {
                theme(appearance, cx);
                for width in [400., 1200.] {
                    cx.simulate_resize(gpui_kit::size(
                        gpui_kit::px(width * 2.),
                        gpui_kit::px(1600.),
                    ));
                    draw(&panel, cx);
                    let display = key(&panel, 0, 0, cx);
                    cx.update(|window, _| {
                        let row = window.within("session-row-0");
                        let status = row.find("session-detail-state");
                        assert!(status.visible());
                        assert_eq!(status.label(), Some(expected.as_str()));
                        assert!(
                            row.find("session-marker-content")
                                .label()
                                .unwrap()
                                .contains(&expected)
                        );
                        assert_eq!(
                            row.find(format!("{display}-payload-0-0")).label(),
                            Some("cargo test")
                        );
                        assert!(row.try_find("session-detail-leading-chevron").is_none());
                        assert!(row.try_find("session-detail-expand-affordance").is_none());
                        assert!(row.try_find("session-detail-preview").is_none());
                    });
                    assert!(!expanded(&panel, 0, 0, cx));
                }
            }
        }
    }
}

#[gpui_kit::test]
fn event_markers_show_complete_details_without_repeating_the_header_summary(
    cx: &mut TestAppContext,
) {
    let (mut source, r, p, cx) = setup_source(cx, 0);
    activate(&p, true, cx);
    const LONG_MODEL: &str = "gpt-complete-model-identifier-that-must-remain-in-the-raw-payload-after-the-header-summary-is-truncated";
    const LONG_DETAIL: &str = "openai / gpt-complete-model-identifier-that-must-remain-in-the-raw-payload-after-the-header-summary-is-truncated";
    for (kind, title, detail, raw) in [
        (
            crate::domain::MarkerKind::ModelChange,
            "Model changed",
            "openai / gpt-6.1-sol",
            json!({"type":"model_change","id":"model","parentId":"previous","timestamp":"2026-10-03T16:15:44.184Z","provider":"openai","modelId":"gpt-6.1-sol"}),
        ),
        (
            crate::domain::MarkerKind::ThinkingLevelChange,
            "Thinking level changed",
            "low",
            json!({"type":"thinking_level_change","id":"low","thinkingLevel":"low"}),
        ),
        (
            crate::domain::MarkerKind::ThinkingLevelChange,
            "Thinking level changed",
            "xhigh",
            json!({"type":"thinking_level_change","id":"xhigh","thinkingLevel":"xhigh"}),
        ),
        (
            crate::domain::MarkerKind::ModelChange,
            "Model changed",
            LONG_DETAIL,
            json!({"type":"model_change","id":"long-model","provider":"openai","modelId":LONG_MODEL}),
        ),
    ] {
        install_source(
            &mut source,
            &r,
            vec![TimelineItem::Marker(TimelineMarker {
                id: title.into(),
                kind,
                title: title.into(),
                detail: Some(detail.into()),
                state: None,
                raw: Some(raw.clone()),
                source: crate::domain::TimelineSource::History,
            })],
            cx,
        );
        r.read_with(cx, |r, _| {
            let TimelineItem::Marker(marker) = &r.conversation().unwrap().timeline[0] else {
                unreachable!()
            };
            assert_eq!(marker.raw.as_ref(), Some(&raw));
        });
        let mut retained_display = None;
        for appearance in [
            crate::theme::AppearancePreference::Light,
            crate::theme::AppearancePreference::Dark,
        ] {
            theme(appearance, cx);
            for width in [400., 1200.] {
                cx.simulate_resize(gpui_kit::size(
                    gpui_kit::px(width * 2.),
                    gpui_kit::px(1600.),
                ));
                draw(&p, cx);
                let display = key(&p, 0, 0, cx);
                if let Some(previous) = retained_display.as_ref() {
                    assert_eq!(&display, previous);
                } else {
                    retained_display = Some(display.clone());
                }
                let header = cx.update(|window, _| {
                    let row = window.within("session-row-0");
                    assert!(row.try_find("session-detail-preview").is_none());
                    assert!(row.try_find(format!("{display}-header")).is_none());
                    assert!(row.try_find("session-detail-leading-chevron").is_none());
                    assert!(row.try_find("session-detail-expand-affordance").is_none());
                    let payload = row.find(format!("{display}-payload-0-0"));
                    assert_eq!(payload.label(), Some(detail));
                    assert!(
                        row.try_find(format!("{display}-payload-0-1")).is_none(),
                        "no standalone summary and second raw payload"
                    );
                    row.find("session-detail-summary").bounds()
                });
                cx.update(|window, cx| window.click(format!("{display}-payload-0-0"), cx));
                draw(&p, cx);
                assert!(!expanded(&p, 0, 0, cx));
                assert_eq!(key(&p, 0, 0, cx), display);
                cx.update(|window, _| {
                    let row = window.within("session-row-0");
                    assert_eq!(row.find("session-detail-summary").bounds(), header);
                    assert!(row.find(format!("{display}-payload-0-0")).visible());
                });
            }
        }
    }
}

#[gpui_kit::test]
fn readable_markers_preserve_literal_markdown_selection_and_copy(cx: &mut TestAppContext) {
    let (mut presentation_source, r, p, cx) = setup_source(cx, 0);
    activate(&p, true, cx);
    let original = "# literal model/level\n```rust\n  value [unchanged]\n```";
    for kind in [
        crate::domain::MarkerKind::ModelChange,
        crate::domain::MarkerKind::ThinkingLevelChange,
    ] {
        install_source(
            &mut presentation_source,
            &r,
            vec![TimelineItem::Marker(TimelineMarker {
                id: "literal-marker".into(),
                kind,
                title: "Readable marker".into(),
                detail: Some(original.into()),
                state: None,
                raw: Some(json!({"detail":"different retained raw"})),
                source: crate::domain::TimelineSource::History,
            })],
            cx,
        );
        draw(&p, cx);
        let id = key(&p, 0, 0, cx);
        let bounds = cx.update(|w, cx| {
            p.read(cx).composer_focus_handle(cx).focus(w, cx);
            let row = w.within(id.clone());
            assert!(
                row.try_find(format!("{id}-payload-0-0-markdown-0"))
                    .is_none()
            );
            row.find("session-detail-expanded-content").bounds()
        });
        let start = gpui_kit::point(
            bounds.left() + gpui_kit::px(1.),
            bounds.top() + gpui_kit::px(9.),
        );
        let end = gpui_kit::point(
            bounds.right() - gpui_kit::px(1.),
            bounds.bottom() - gpui_kit::px(9.),
        );
        cx.simulate_mouse_down(
            start,
            gpui_kit::MouseButton::Left,
            gpui_kit::Modifiers::default(),
        );
        cx.simulate_mouse_move(
            end,
            Some(gpui_kit::MouseButton::Left),
            gpui_kit::Modifiers::default(),
        );
        cx.simulate_mouse_up(
            end,
            gpui_kit::MouseButton::Left,
            gpui_kit::Modifiers::default(),
        );
        draw(&p, cx);
        cx.update(|w, cx| {
            assert_eq!(
                gpui_kit::base::TextSelection::selected_text(w, cx),
                original
            )
        });
        cx.simulate_keystrokes("cmd-c");
        cx.update(|_, cx| {
            assert_eq!(
                cx.read_from_clipboard().and_then(|item| item.text()),
                Some(original.to_owned())
            )
        });
        assert!(!expanded(&p, 0, 0, cx));
    }
}
