use super::{TestAppContext, activate, paint, setup_source, setup_with_source};
use crate::domain::{HistoryApplyMode, SessionId};
use crate::i18n::message::MessageId;
use gpui_kit::test::TestWindowExt as _;
use serde_json::json;

#[gpui_kit::test]
fn asynchronous_saved_history_first_paints_tail_and_refresh_preserves_paused_reader(
    cx: &mut TestAppContext,
) {
    let (root, mut presentation_source, resource, panel, cx) = setup_with_source(cx, 0);
    activate(&panel, true, cx);
    assert!(paint(&panel, cx).is_empty());
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("saved.jsonl");
    let mut bytes = format!(
        "{}\n",
        json!({"type":"session","version":3,"id":"session-probe","cwd":"/workspace"})
    );
    for index in 0..160 {
        bytes.push_str(&format!("{}\n", json!({"type":"message","id":format!("m{index}"),"parentId":(index > 0).then(|| format!("m{}", index - 1)),
            "message":{"role":"assistant","content":[{"type":"text","text":format!("History {index}: {}", "saved conversation ".repeat(12))}]}})));
    }
    std::fs::write(&path, &bytes).unwrap();
    let saved =
        crate::pi::history::saved::read_saved_history(&path, &SessionId::new("session-probe"))
            .unwrap();
    presentation_source
        .resource
        .conversation_mut()
        .apply_history_batch(saved.batch, HistoryApplyMode::Full);
    presentation_source.publish(&resource, cx);
    let rows = paint(&panel, cx);
    assert!(rows.contains(&159));
    assert!(!rows.contains(&0));
    assert!(panel.read_with(cx, |p, cx| {
        p.transcript.scroller.read(cx).is_following_tail()
    }));
    panel.update(cx, |p, cx| {
        p.transcript.scroller.update(cx, |s, cx| {
            assert!(s.scroll_to_item(50, cx));
        });
    });
    assert!(paint(&panel, cx).contains(&50));
    for right in [true, false] {
        activate(&panel, false, cx);
        root.update(cx, |h, cx| {
            h.right_pane = right;
            cx.notify();
        });
        activate(&panel, true, cx);
        let rows = paint(&panel, cx);
        assert!(rows.contains(&50));
        assert!(!rows.contains(&159));
    }
    let saved =
        crate::pi::history::saved::read_saved_history(&path, &SessionId::new("session-probe"))
            .unwrap();
    presentation_source
        .resource
        .conversation_mut()
        .apply_history_batch(saved.batch, HistoryApplyMode::Full);
    presentation_source.publish(&resource, cx);
    let rows = paint(&panel, cx);
    assert!(rows.contains(&50));
    assert!(!rows.contains(&159));
    assert!(!panel.read_with(cx, |p, cx| {
        p.transcript.scroller.read(cx).is_following_tail()
    }));
    assert_eq!(std::fs::read_to_string(path).unwrap(), bytes);
}

#[gpui_kit::test]
fn composer_omits_last_known_for_recorded_and_detached_settings_in_both_locales(
    cx: &mut TestAppContext,
) {
    let (mut presentation_source, resource, panel, cx) = setup_source(cx, 0);
    {
        let r = &mut presentation_source.resource;
        r.conversation_mut().current_model = Some("saved-model".into());
        r.conversation_mut().current_thinking_level = Some("high".into());
        r.settings.confirmed = Some(
            crate::pi::protocol::decode_selection(
                json!({"sessionId":"session-probe","thinkingLevel":"low"}),
            )
            .unwrap(),
        );
    }
    presentation_source.publish(&resource, cx);
    activate(&panel, true, cx);
    for locale in [
        crate::domain::settings::locale::SupportedLocale::EnUs,
        crate::domain::settings::locale::SupportedLocale::ZhCn,
    ] {
        panel.update_in(cx, |p, window, cx| p.set_locale(locale, window, cx));
        paint(&panel, cx);
        let high = panel.read_with(cx, |p, _| p.text(MessageId::SessionThinkingHigh));
        cx.update(|window, _| {
            // The composer has no Last Known footer: none of the deprecated
            // footer selectors exist, regardless of locale.
            assert!(window.try_find("session-settings-status").is_none());
            assert!(window.try_find("session-settings-message").is_none());
            assert!(window.try_find("session-settings-retry").is_none());
            // The actual displayed choice surfaces remain and still show the
            // recorded thinking level this fixture provides.
            assert!(window.try_find("session-model-context").is_some());
            let thinking_control = window.find("session-thinking-level");
            let thinking = thinking_control.label().unwrap_or_default();
            assert!(
                thinking.contains(&high),
                "displayed thinking choice in {locale:?}: {thinking}"
            );
        });
    }
}
