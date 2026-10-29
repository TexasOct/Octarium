//! The compatibility projection uses the real Thinking disclosure and Copy controls.
use super::*;
use crate::panel::presentation::{DisplayBody, InformationKind};

#[gpui_kit::test]
fn tagged_thinking_disclosure_and_copy_use_existing_controls(cx: &mut TestAppContext) {
    const THOUGHT: &str = "  **Hiding the task prompt in UI**\n\t保留原始空白。\n";
    let text = format!("before<thinking>{THOUGHT}</thinking>after");
    let (mut source, resource, panel, cx) = setup_source(cx, 0);
    activate(&panel, true, cx);
    install_source(
        &mut source,
        &resource,
        vec![TimelineItem::Message(NormalizedMessage::new(
            MessageRole::Assistant,
            vec![ContentBlock::Text(text.clone())],
            json!({"content":text}),
        ))],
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
            let id = panel.read_with(cx, |panel, _| {
                let p = panel.transcript.presentation.borrow();
                assert_eq!(p.rows.len(), 3);
                let DisplayBody::Information(info) = &p.rows[1].body else {
                    panic!("tagged thought must not be prose")
                };
                assert_eq!(info.kind, InformationKind::Thinking);
                assert_eq!(info.sections[0].contents[0].text.as_ref(), THOUGHT);
                p.rows[1].key.disclosure()
            });
            cx.update(|window, _| {
                assert!(window.find(format!("{id}-header")).visible());
                assert!(
                    window
                        .within(id.clone())
                        .try_find("session-detail-expanded-content")
                        .is_none()
                );
            });
            cx.update(|window, cx| window.click(format!("{id}-header"), cx));
            draw(&panel, cx);
            cx.update(|window, cx| {
                assert!(window.find(format!("{id}-header")).visible());
                let payload = window
                    .within(id.clone())
                    .find("session-detail-expanded-content");
                assert_eq!(payload.label(), Some(THOUGHT));
                cx.write_to_clipboard(gpui_kit::ClipboardItem::new_string("sentinel".into()));
                window.click(format!("{id}-payload-0-0-copy-control"), cx);
                assert_eq!(
                    cx.read_from_clipboard()
                        .and_then(|item| item.text())
                        .as_deref(),
                    Some(THOUGHT)
                );
                cx.write_to_clipboard(gpui_kit::ClipboardItem::new_string("sentinel".into()));
                window.press("space", cx);
                assert_eq!(
                    cx.read_from_clipboard()
                        .and_then(|item| item.text())
                        .as_deref(),
                    Some(THOUGHT)
                );
                // Closing leaves focus on the header: Space and Enter then
                // exercise the standard keyboard disclosure path.
                window.click(format!("{id}-header"), cx);
            });
            draw(&panel, cx);
            cx.update(|window, cx| window.press("space", cx));
            draw(&panel, cx);
            assert!(resource.read_with(cx, |resource, _| resource.is_expanded(&id)));
            cx.update(|window, cx| window.press("enter", cx));
            draw(&panel, cx);
            assert!(!resource.read_with(cx, |resource, _| resource.is_expanded(&id)));
        }
    }
    assert_eq!(
        source.resource.conversation().timeline[0],
        TimelineItem::Message(NormalizedMessage::new(
            MessageRole::Assistant,
            vec![ContentBlock::Text(text.clone())],
            json!({"content":text}),
        ))
    );
}
