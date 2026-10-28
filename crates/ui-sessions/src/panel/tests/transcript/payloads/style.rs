//! Native geometry/keyboard controls for Quiet payload commands, not CSS checks.
use super::super::*;
use crate::domain::settings::locale::SupportedLocale;

fn near(a: gpui_kit::Pixels, b: gpui_kit::Pixels) -> bool {
    (a - b).abs() <= gpui_kit::px(1.)
}

#[gpui_kit::test]
fn quiet_payload_disclosures_are_leading_compact_and_multiblock_copy_has_no_empty_heading(
    cx: &mut TestAppContext,
) {
    let (mut source, resource, panel, cx) = setup_source(cx, 0);
    let first = "Successfully replaced 3 blocks.\n";
    let second = "✓ Markdown clean · constructed fixture\n";
    let empty = "";
    let message = crate::pi::protocol::normalize_message(json!({
        "role":"toolResult", "toolCallId":"style", "toolName":"edit",
        "content":[{"type":"text","text":first},{"type":"text","text":second},{"type":"text","text":empty}],
        "details":{"opaque":"inspection only"}
    }));
    install_source(
        &mut source,
        &resource,
        vec![
            call("style", json!({"path":"fixture.md"})),
            TimelineItem::Message(message),
        ],
        cx,
    );
    activate(&panel, true, cx);
    draw(&panel, cx);
    click(&panel, 0, 0, cx);
    draw(&panel, cx);
    let id = key(&panel, 0, 0, cx);
    for locale in [SupportedLocale::ZhCn, SupportedLocale::EnUs] {
        panel.update_in(cx, |panel, window, cx| panel.set_locale(locale, window, cx));
        for appearance in [
            crate::theme::AppearancePreference::Light,
            crate::theme::AppearancePreference::Dark,
        ] {
            theme(appearance, cx);
            for width in [1200., 470., 360.] {
                cx.simulate_resize(gpui_kit::size(
                    gpui_kit::px(width * 2.),
                    gpui_kit::px(1600.),
                ));
                draw(&panel, cx);
                reveal_child(&panel, 0, 0, cx);
                cx.update(|window, _| {
                    let output = window.find(format!("{id}-Output")).bounds();
                    let first_payload = window.find(format!("{id}-payload-1-0")).bounds();
                    let second_payload = window.find(format!("{id}-payload-1-1")).bounds();
                    let heading = window.find(format!("{id}-payload-1-0-heading")).bounds();
                    assert!(near(heading.size.height, gpui_kit::px(24.)), "quiet toolbar is one compact row");
                    assert!(window.try_find(format!("{id}-payload-1-1-heading")).is_none(), "later plain block must not allocate an empty heading row");
                    assert!(second_payload.top() - first_payload.bottom() < gpui_kit::px(12.), "multiple text blocks are content, not repeated sections");
                    for kind in ["Input", "Source"] {
                        let control = window.find(format!("{id}-{kind}-disclosure"));
                        let bounds = control.bounds();
                        let label = window.find(format!("{id}-{kind}-disclosure-label")).bounds();
                        assert!(near(bounds.left(), first_payload.left()), "{kind}: left edge belongs to the result column: button={bounds:?}, payload={first_payload:?}");
                        assert!(bounds.size.width < output.size.width, "{kind}: disclosure must not stretch across the reading area");
                        assert!(bounds.size.height <= gpui_kit::px(28.), "{kind}: low-emphasis compact target");
                        assert!(label.left() - bounds.left() < gpui_kit::px(28.), "{kind}: arrow and label are leading, not centered");
                        assert_eq!(control.expanded(), Some(false));
                    }
                    let first_copy = window.find(format!("{id}-payload-1-0-copy-control"));
                    let second_copy = window.find(format!("{id}-payload-1-1-copy-control"));
                    assert_ne!(first_copy.label(), second_copy.label(), "Copy names distinguish the two original blocks");
                    assert!(second_payload.contains(&second_copy.bounds().center()), "later Copy belongs to its payload, not a blank heading");
                    assert!(window.try_find(format!("{id}-payload-1-2-heading")).is_none());
                    assert!(window.find(format!("{id}-payload-1-2")).bounds().contains(&window.find(format!("{id}-payload-1-2-copy-control")).bounds().center()), "even an empty block retains a reachable Copy target");
                });
            }
        }
    }
    // The two Copy controls still copy independent exact bytes via the real UI.
    for (index, original) in [(0, first), (1, second), (2, empty)] {
        cx.update(|window, cx| {
            cx.write_to_clipboard(gpui_kit::ClipboardItem::new_string("sentinel".into()));
            window.click(format!("{id}-payload-1-{index}-copy-control"), cx);
        });
        assert_eq!(
            cx.read(|cx| cx
                .read_from_clipboard()
                .and_then(|item| item.text())
                .unwrap_or_default()),
            original
        );
    }
    // Disclosure remains a native keyboard control, retains its low-emphasis
    // geometry and reports expanded state after an actual focused activation.
    cx.update(|window, cx| window.click(format!("{id}-Input-disclosure"), cx));
    draw(&panel, cx);
    cx.update(|window, _| {
        assert_eq!(
            window.find(format!("{id}-Input-disclosure")).expanded(),
            Some(true)
        );
        assert_eq!(
            window.find(format!("{id}-Input-disclosure")).focused(),
            Some(true)
        );
    });
    cx.update(|window, cx| window.press("space", cx));
    draw(&panel, cx);
    cx.update(|window, _| {
        assert_eq!(
            window.find(format!("{id}-Input-disclosure")).expanded(),
            Some(false)
        )
    });
    cx.update(|window, cx| window.press("enter", cx));
    draw(&panel, cx);
    cx.update(|window, _| assert!(window.find(format!("{id}-Input")).visible()));
    cx.update(|window, cx| window.click(format!("{id}-Source-disclosure"), cx));
    draw(&panel, cx);
    let source_index = panel.read_with(cx, |panel, _| {
        let presentation = panel.transcript.presentation.borrow();
        let crate::panel::presentation::DisplayBody::Information(info) = &presentation.rows[0].body
        else {
            panic!("info")
        };
        info.sections
            .iter()
            .position(|section| section.kind == SectionKind::Source)
            .unwrap()
    });
    cx.update(|window, _| {
        assert_eq!(
            window
                .find(format!("{id}-payload-{source_index}-0-copy-control"))
                .label(),
            Some("Copy JSON value")
        );
    });
}

#[gpui_kit::test]
fn technical_reading_commands_share_one_toolbar_with_format_and_copy(cx: &mut TestAppContext) {
    let (mut source, resource, panel, cx) = setup_source(cx, 0);
    let original = "{\"id\":9007199254740993,\"label\":\"中文\"}\n";
    install_source(
        &mut source,
        &resource,
        vec![
            call("json", json!({"path":"fixture.json"})),
            result("json", original),
        ],
        cx,
    );
    activate(&panel, true, cx);
    draw(&panel, cx);
    click(&panel, 0, 0, cx);
    draw(&panel, cx);
    let id = key(&panel, 0, 0, cx);
    let payload = format!("{id}-payload-1-0");
    for locale in [SupportedLocale::ZhCn, SupportedLocale::EnUs] {
        panel.update_in(cx, |panel, window, cx| panel.set_locale(locale, window, cx));
        for rem in [14., 20.] {
            cx.update(|_, cx| {
                gpui_kit::component::Theme::update(cx, |theme| theme.font_size = gpui_kit::px(rem))
            });
            for width in [1200., 470., 360.] {
                cx.simulate_resize(gpui_kit::size(
                    gpui_kit::px(width * 2.),
                    gpui_kit::px(1600.),
                ));
                draw(&panel, cx);
                cx.update(|window, _| {
                    let heading = window.find(format!("{payload}-heading")).bounds();
                    let format = window
                        .within(format!("{id}-Output"))
                        .find("payload-format")
                        .bounds();
                    let original = window
                        .find(format!("{payload}-selection-original"))
                        .bounds();
                    let wrap = window.find(format!("{payload}-selection-wrap")).bounds();
                    let copy = window.find(format!("{payload}-copy-control")).bounds();
                    assert!(
                        heading.size.height >= gpui_kit::px(24.)
                            && heading.size.height <= gpui_kit::px(56.),
                        "toolbar remains compact: {heading:?}"
                    );
                    if width > 400. && rem == 14. {
                        assert!(near(heading.size.height, gpui_kit::px(24.)));
                    }
                    for bounds in [format, original, wrap, copy] {
                        assert!(
                            heading.contains(&bounds.center()),
                            "all commands share the payload heading, no second toolbar"
                        );
                        assert!(
                            bounds.left() >= heading.left() && bounds.right() <= heading.right()
                        );
                    }
                    let ordered =
                        |a: gpui_kit::Bounds<gpui_kit::Pixels>,
                         b: gpui_kit::Bounds<gpui_kit::Pixels>| {
                            a.right() <= b.left() || a.bottom() <= b.top()
                        };
                    assert!(
                        ordered(format, original) && ordered(original, wrap) && ordered(wrap, copy),
                        "wrapped commands must remain ordered without overlap"
                    );
                    assert_eq!(
                        window.find(format!("{payload}-selection-wrap")).checked(),
                        Some(false)
                    );
                });
            }
        }
    }
    cx.update(|_, cx| {
        gpui_kit::component::Theme::update(cx, |theme| theme.font_size = gpui_kit::px(14.))
    });
    draw(&panel, cx);
    cx.update(|window, cx| window.click(format!("{payload}-selection-wrap"), cx));
    draw(&panel, cx);
    cx.update(|window, _| {
        assert_eq!(
            window.find(format!("{payload}-selection-wrap")).checked(),
            Some(true)
        )
    });
    cx.update(|window, cx| window.press("space", cx));
    draw(&panel, cx);
    cx.update(|window, _| {
        assert_eq!(
            window.find(format!("{payload}-selection-wrap")).checked(),
            Some(false)
        )
    });
    cx.update(|window, cx| window.click(format!("{payload}-selection-original"), cx));
    draw(&panel, cx);
    cx.update(|window, _| {
        assert_eq!(
            window
                .find(format!("{payload}-selection-horizontal"))
                .label(),
            Some(original)
        )
    });
    cx.update(|window, cx| window.press("tab", cx));
    draw(&panel, cx);
    cx.update(|window, _| {
        assert_eq!(
            window.find(format!("{payload}-selection-wrap")).focused(),
            Some(true)
        )
    });
    cx.update(|window, cx| window.press("enter", cx));
    draw(&panel, cx);
    cx.update(|window, _| {
        assert_eq!(
            window.find(format!("{payload}-selection-wrap")).checked(),
            Some(true)
        )
    });
    assert!(
        expanded(&panel, 0, 0, cx),
        "reading commands must not reactivate the tool header"
    );
    cx.update(|window, cx| window.click(format!("{payload}-copy-control"), cx));
    assert_eq!(
        cx.read(|cx| cx
            .read_from_clipboard()
            .and_then(|item| item.text())
            .unwrap()),
        original
    );
}

#[gpui_kit::test]
fn mixed_json_text_image_text_uses_local_format_and_independent_copy_without_empty_headings(
    cx: &mut TestAppContext,
) {
    let (mut source, resource, panel, cx) = setup_source(cx, 0);
    let json_source = "{\"count\":2}\n";
    let png = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNkYPhfDwAChwGA60e6kgAAAABJRU5ErkJggg==";
    let message = crate::pi::protocol::normalize_message(json!({
        "role":"toolResult","toolCallId":"mixed","toolName":"inspect",
        "content":[{"type":"text","text":json_source},{"type":"text","text":"before image\n"},
            {"type":"image","mimeType":"image/png","data":png},{"type":"text","text":"after image\n"}]
    }));
    install_source(
        &mut source,
        &resource,
        vec![
            call("mixed", json!({"target":"fixture"})),
            TimelineItem::Message(message),
        ],
        cx,
    );
    activate(&panel, true, cx);
    draw(&panel, cx);
    click(&panel, 0, 0, cx);
    draw(&panel, cx);
    let id = key(&panel, 0, 0, cx);
    cx.update(|window, _| {
        assert_eq!(
            window
                .within(format!("{id}-Output"))
                .find("payload-format")
                .label(),
            Some("JSON"),
            "first JSON labels its own format, not all mixed output"
        );
        for index in [1, 2, 3] {
            assert!(
                window
                    .try_find(format!("{id}-payload-1-{index}-heading"))
                    .is_none()
            );
        }
        let bounds = (0..4)
            .map(|index| window.find(format!("{id}-payload-1-{index}")).bounds())
            .collect::<Vec<_>>();
        assert!(
            bounds
                .windows(2)
                .all(|pair| pair[0].bottom() <= pair[1].top()),
            "image position and text order are unchanged"
        );
        for (index, bound) in bounds.iter().enumerate() {
            assert!(
                bound.contains(
                    &window
                        .find(format!("{id}-payload-1-{index}-copy-control"))
                        .bounds()
                        .center()
                ) || index == 0
            );
        }
    });
    for (index, expected) in [
        (0, json_source),
        (1, "before image\n"),
        (3, "after image\n"),
    ] {
        cx.update(|window, cx| window.click(format!("{id}-payload-1-{index}-copy-control"), cx));
        assert_eq!(
            cx.read(|cx| cx
                .read_from_clipboard()
                .and_then(|item| item.text())
                .unwrap()),
            expected
        );
    }
}
