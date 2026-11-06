use octarium_domain::session::{
    event::SessionEvent,
    hook::{HookEntry, HookEntryKind, HookObservation, HookState},
};

use super::*;

fn hook(state: HookState) -> HookObservation {
    HookObservation {
        id: "opaque-hook-run".into(),
        event_name: "preToolUse".into(),
        state,
        entries: if state == HookState::Failed {
            vec![HookEntry {
                kind: HookEntryKind::Error,
                text: "hook timed out after 10s".into(),
            }]
        } else {
            vec![HookEntry {
                kind: HookEntryKind::Feedback,
                text: "Hook observation started".into(),
            }]
        },
        status_message: None,
        duration: (state == HookState::Failed).then(|| std::time::Duration::from_millis(10001)),
        live: true,
        raw: json!({"retained":"hook evidence","status":format!("{state:?}")}),
    }
}

#[gpui_kit::test]
fn typed_hook_visible_status_disclosure_and_exact_row_identity(cx: &mut TestAppContext) {
    use crate::domain::settings::locale::SupportedLocale;

    let (mut source, resource, panel, cx) = setup_source(cx, 0);
    activate(&panel, true, cx);
    for appearance in [
        crate::theme::AppearancePreference::Light,
        crate::theme::AppearancePreference::Dark,
    ] {
        theme(appearance, cx);
        for locale in [SupportedLocale::EnUs, SupportedLocale::ZhCn] {
            panel.update_in(cx, |panel, window, cx| panel.set_locale(locale, window, cx));
            install_source(
                &mut source,
                &resource,
                vec![TimelineItem::Hook(hook(HookState::Running))],
                cx,
            );
            draw(&panel, cx);
            click(&panel, 0, 0, cx);
            draw(&panel, cx);
            let disclosure = key(&panel, 0, 0, cx);
            for state in [HookState::Running, HookState::Failed] {
                source
                    .resource
                    .apply_session_event(SessionEvent::HookObserved(hook(state)));
                source.publish(&resource, cx);
                draw(&panel, cx);
                assert_eq!(key(&panel, 0, 0, cx), disclosure);
                assert!(expanded(&panel, 0, 0, cx));
                let expected = panel.read_with(cx, |panel, _| {
                    panel
                        .locale
                        .text(super::super::super::locale::hook_state(state, true))
                });
                cx.update(|window, _| {
                    let row = window.within(disclosure.clone());
                    assert_eq!(
                        row.find("session-hook-state").label(),
                        Some(expected.as_str())
                    );
                    assert!(row.find(format!("{disclosure}-Detail")).visible());
                    assert!(row.try_find("session-detail-state").is_none());
                });
                assert!(source.resource.conversation().activities.is_empty());
            }
            // Raw evidence remains available independently of the human-readable
            // timeout. Opening it is a disclosure, not a hook/tool retry action.
            let source_disclosure = format!("{disclosure}-Source-disclosure");
            cx.update(|window, cx| window.click(source_disclosure.clone(), cx));
            draw(&panel, cx);
            cx.update(|window, _| {
                assert!(window.find(format!("{disclosure}-Source")).visible());
            });
            resource.read_with(cx, |resource, _| {
                let timeline = &resource.conversation().unwrap().timeline;
                assert_eq!(timeline.len(), 1);
                assert!(matches!(&timeline[0], TimelineItem::Hook(observation)
                    if observation.state == HookState::Failed
                    && observation.entries[0].text == "hook timed out after 10s"
                    && observation.raw["retained"] == "hook evidence"));
            });
            cx.update(|window, cx| window.click(source_disclosure, cx));
            // Start the next locale/theme with a fresh closed disclosure; the
            // completion update above must not be what closes it.
            click(&panel, 0, 0, cx);
        }
    }
}
