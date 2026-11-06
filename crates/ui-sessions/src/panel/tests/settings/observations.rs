use octarium_domain::session::{
    event::SessionEvent,
    plan::{PlanStep, PlanStepStatus, SessionPlan},
    usage::UsageSnapshot,
};

use super::*;

fn usage() -> UsageSnapshot {
    let mut usage = UsageSnapshot::default();
    usage.provider = Some("codex".into());
    usage.model = Some("observed-model".into());
    usage.context_tokens = Some(28);
    usage.context_window = Some(1000);
    usage.last.input = 20;
    usage.last.cached_input = 5;
    usage.last.output = 8;
    usage.last.reasoning_output = 3;
    usage.last.total = 28;
    usage.total.total = 280;
    usage
}

fn open_usage_tooltip(
    panel: &gpui_kit::Entity<crate::panel::SessionPanel>,
    trigger: &str,
    cx: &mut gpui_kit::VisualTestContext,
) {
    cx.update(|window, cx| window.hover(trigger.to_owned(), cx));
    cx.executor()
        .advance_clock(std::time::Duration::from_millis(600));
    cx.run_until_parked();
    paint(panel, cx);
}

fn close_usage_tooltip(
    panel: &gpui_kit::Entity<crate::panel::SessionPanel>,
    cx: &mut gpui_kit::VisualTestContext,
) {
    cx.update(|window, cx| window.hover("session-composer-input", cx));
    cx.executor()
        .advance_clock(std::time::Duration::from_millis(600));
    cx.run_until_parked();
    paint(panel, cx);
}

#[gpui_kit::test]
fn usage_card_aligns_reported_metrics_in_both_locales_themes_and_capacity_states(
    cx: &mut TestAppContext,
) {
    use gpui_kit::{component::Theme, px, size};

    use crate::{domain::settings::locale::SupportedLocale, theme};
    let (mut source, resource, panel, cx) = setup_source(cx, 0);
    source.resource.settings.local = Some(
        crate::panel::tests::decode_agent_selection(json!({
            "sessionId":"session-probe",
            "model":{"provider":"codex","id":"observed-model","name":"Observed","reasoning":true},
            "thinkingLevel":"high"
        }))
        .unwrap(),
    );
    activate(&panel, true, cx);
    for appearance in [
        theme::AppearancePreference::Light,
        theme::AppearancePreference::Dark,
    ] {
        cx.update(|window, cx| {
            theme::register_themes(cx);
            theme::apply_theme(theme::ThemePreset::default(), appearance, window, cx);
        });
        for (locale, latest, cumulative) in [
            (SupportedLocale::EnUs, "Latest", "Session total"),
            (SupportedLocale::ZhCn, "最近一次", "会话累计"),
        ] {
            panel.update_in(cx, |panel, window, cx| panel.set_locale(locale, window, cx));
            for (rem, width) in [(14., 1120.), (20., 640.)] {
                cx.update(|_, cx| Theme::update(cx, |theme| theme.font_size = px(rem)));
                cx.simulate_resize(size(px(width), px(900.)));
                for capacity in [Some(950_000), None] {
                    let mut snapshot = usage();
                    snapshot.context_window = capacity;
                    snapshot.context_tokens = Some(42_900);
                    snapshot.last.total = 42_900;
                    snapshot.last.input = 42_500;
                    snapshot.last.cached_input = 33_500;
                    snapshot.last.output = 400;
                    snapshot.last.reasoning_output = 300;
                    snapshot.total.total = 124_000;
                    snapshot.total.input = 121_000;
                    snapshot.total.cached_input = 90_000;
                    snapshot.total.cache_write_input = 1_000;
                    snapshot.total.output = 3_000;
                    snapshot.total.reasoning_output = 2_000;
                    source
                        .resource
                        .conversation_mut()
                        .apply(SessionEvent::UsageUpdated(snapshot.clone()));
                    source.publish(&resource, cx);
                    paint(&panel, cx);
                    let trigger = if capacity.is_some() {
                        "session-context-usage"
                    } else {
                        "session-token-usage"
                    };
                    open_usage_tooltip(&panel, trigger, cx);
                    cx.update(|window, _| {
                        let card = window.find("session-usage-card").bounds();
                        let breakdown = window.find("session-usage-breakdown").bounds();
                        assert!(window.find("session-usage-card").visible());
                        assert!(card.left() >= px(0.) && card.right() <= px(width));
                        assert!(card.top() >= px(0.) && card.bottom() <= px(900.));
                        assert_eq!(
                            window.find("session-usage-heading-last").label(),
                            Some(latest)
                        );
                        assert_eq!(
                            window.find("session-usage-heading-total").label(),
                            Some(cumulative)
                        );
                        let mut last_right = None;
                        let mut total_right = None;
                        for (id, last, total) in [
                            ("tokens", "42.9k", "124k"),
                            ("input", "42.5k", "121k"),
                            ("cached", "33.5k", "90k"),
                            ("cache-write", "0", "1k"),
                            ("output", "400", "3k"),
                            ("reasoning", "300", "2k"),
                        ] {
                            let label = window.find(format!("session-usage-label-{id}")).bounds();
                            let last_cell = window.find(format!("session-usage-last-{id}"));
                            let total_cell = window.find(format!("session-usage-total-{id}"));
                            assert_eq!(last_cell.label(), Some(last));
                            assert_eq!(total_cell.label(), Some(total));
                            assert_eq!(label.top(), last_cell.bounds().top());
                            assert_eq!(label.top(), total_cell.bounds().top());
                            assert!(label.right() < last_cell.bounds().left());
                            assert!(last_cell.bounds().right() < total_cell.bounds().left());
                            assert_eq!(
                                *last_right.get_or_insert(last_cell.bounds().right()),
                                last_cell.bounds().right()
                            );
                            assert_eq!(
                                *total_right.get_or_insert(total_cell.bounds().right()),
                                total_cell.bounds().right()
                            );
                        }
                        let note = window.find("session-usage-note");
                        assert!(note.bounds().bottom() <= card.bottom());
                        assert!(
                            note.bounds().top()
                                > window
                                    .find("session-usage-last-reasoning")
                                    .bounds()
                                    .bottom()
                        );
                        if capacity.is_some() {
                            let summary = window.find("session-context-summary").bounds();
                            assert!(summary.bottom() < breakdown.top());
                            assert_eq!(summary.left(), breakdown.left());
                            assert_eq!(summary.right(), breakdown.right());
                            assert_eq!(
                                window.find("session-context-percent").label(),
                                Some("4.5%")
                            );
                            let detail = window.find("session-context-detail");
                            assert!(detail.label().unwrap().contains("42.9k"));
                            assert!(detail.label().unwrap().contains("950k"));
                        } else {
                            assert!(window.try_find("session-context-summary").is_none());
                        }
                    });
                    assert_eq!(
                        resource.read_with(cx, |resource, _| {
                            resource.conversation().unwrap().usage.clone().unwrap()
                        }),
                        snapshot,
                        "painting never alters exact reported counters"
                    );
                    close_usage_tooltip(&panel, cx);
                }
            }
        }
    }
}

#[gpui_kit::test]
fn usage_uses_observed_capacity_and_keeps_totals_inspectable_after_model_change(
    cx: &mut TestAppContext,
) {
    let (mut source, resource, panel, cx) = setup_source(cx, 0);
    source.resource.settings.local = Some(
        crate::panel::tests::decode_agent_selection(json!({
            "sessionId":"session-probe",
            "model":{"provider":"codex","id":"observed-model","name":"Observed","reasoning":true},
            "thinkingLevel":"high"
        }))
        .unwrap(),
    );
    source
        .resource
        .conversation_mut()
        .apply(SessionEvent::UsageUpdated(usage()));
    source.publish(&resource, cx);
    activate(&panel, true, cx);
    paint(&panel, cx);
    cx.update(|window, _| {
        let ring = window.find("session-context-usage");
        assert!(ring.visible());
        assert!(ring.label().unwrap().contains("2.8%"));
        assert!(window.try_find("session-token-usage").is_none());
    });
    open_usage_tooltip(&panel, "session-context-usage", cx);
    cx.update(|window, _| {
        assert_eq!(
            window.find("session-usage-total-tokens").label(),
            Some("280")
        );
        assert_eq!(window.find("session-usage-last-input").label(), Some("20"));
        assert_eq!(window.find("session-usage-last-cached").label(), Some("5"));
        assert_eq!(window.find("session-usage-last-output").label(), Some("8"));
        assert_eq!(
            window.find("session-usage-last-reasoning").label(),
            Some("3")
        );
    });
    close_usage_tooltip(&panel, cx);
    let mut large = usage();
    large.last.input = 81_635;
    large.last.total = 1_200_000;
    large.total.total = 20_000_000;
    source
        .resource
        .conversation_mut()
        .apply(SessionEvent::UsageUpdated(large.clone()));
    source.publish(&resource, cx);
    paint(&panel, cx);
    open_usage_tooltip(&panel, "session-context-usage", cx);
    cx.update(|window, _| {
        assert_eq!(
            window.find("session-usage-last-input").label(),
            Some("81.6k")
        );
        assert_eq!(
            window.find("session-usage-last-tokens").label(),
            Some("1.2m")
        );
        assert_eq!(
            window.find("session-usage-total-tokens").label(),
            Some("20m")
        );
    });
    assert_eq!(
        resource.read_with(cx, |resource, _| {
            resource
                .conversation()
                .unwrap()
                .usage
                .as_ref()
                .unwrap()
                .last
                .input
        }),
        81_635,
        "formatting does not change accounting"
    );
    close_usage_tooltip(&panel, cx);
    source
        .resource
        .settings
        .local
        .as_mut()
        .unwrap()
        .model
        .as_mut()
        .unwrap()
        .id = "different".into();
    source.publish(&resource, cx);
    paint(&panel, cx);
    cx.update(|window, _| {
        assert!(
            window.try_find("session-context-usage").is_none(),
            "old capacity cannot follow a model switch"
        );
        assert!(
            window.find("session-token-usage").visible(),
            "absolute totals remain available"
        );
    });
    open_usage_tooltip(&panel, "session-token-usage", cx);
    cx.update(|window, _| {
        assert!(window.try_find("session-context-summary").is_none());
        assert_eq!(
            window.find("session-usage-total-tokens").label(),
            Some("20m")
        );
    });
    close_usage_tooltip(&panel, cx);
    let conversation = source.resource.conversation_mut();
    conversation.usage.as_mut().unwrap().context_window = None;
    conversation.usage.as_mut().unwrap().context_tokens = None;
    conversation.context_tokens = None;
    source.publish(&resource, cx);
    paint(&panel, cx);
    cx.update(|window, _| assert!(window.find("session-token-usage").visible()));
}

#[gpui_kit::test]
fn context_unknown_and_session_occupancy_never_fabricate_zero_consumption(cx: &mut TestAppContext) {
    use crate::domain::settings::locale::SupportedLocale;
    let (mut source, resource, panel, cx) = setup_source(cx, 0);
    activate(&panel, true, cx);
    for locale in [SupportedLocale::EnUs, SupportedLocale::ZhCn] {
        panel.update_in(cx, |panel, window, cx| panel.set_locale(locale, window, cx));
        for (used, size) in [(None, None), (Some(42), Some(1000)), (Some(0), None)] {
            close_usage_tooltip(&panel, cx);
            let mut snapshot = UsageSnapshot::default();
            snapshot.counters_available = Some(false);
            snapshot.context_tokens = used;
            snapshot.context_window = size;
            source
                .resource
                .conversation_mut()
                .apply(SessionEvent::UsageUpdated(snapshot));
            source.publish(&resource, cx);
            paint(&panel, cx);
            cx.update(|window, _| {
                assert!(
                    window.try_find("session-context-usage").is_none(),
                    "unattributed occupancy cannot authorize a model ring"
                );
                assert_eq!(
                    window.try_find("session-token-usage").is_some(),
                    used.is_some(),
                    "no observations must not add a new Info control"
                );
            });
            if used.is_none() {
                continue;
            }
            open_usage_tooltip(&panel, "session-token-usage", cx);
            cx.update(|window, _| {
                assert!(window.find("session-usage-unavailable").visible());
                assert!(window.try_find("session-usage-last-tokens").is_none());
                assert!(window.try_find("session-usage-total-tokens").is_none());
                let label = window
                    .find("session-context-observed")
                    .label()
                    .unwrap()
                    .to_owned();
                assert!(!label.contains('%'));
                if let Some(used) = used {
                    assert!(label.contains(&used.to_string()));
                }
                if let Some(size) = size {
                    assert!(label.contains("1k") || label.contains(&size.to_string()));
                }
            });
        }
    }
    // A genuinely reported zero remains a zero, not an unavailable heuristic.
    close_usage_tooltip(&panel, cx);
    let mut snapshot = UsageSnapshot::default();
    snapshot.counters_available = Some(true);
    source
        .resource
        .conversation_mut()
        .apply(SessionEvent::UsageUpdated(snapshot));
    source.publish(&resource, cx);
    paint(&panel, cx);
    open_usage_tooltip(&panel, "session-token-usage", cx);
    cx.update(|window, _| assert_eq!(window.find("session-usage-total-tokens").label(), Some("0")));
}

#[gpui_kit::test]
fn context_without_observations_keeps_the_original_quiet_toolbar(cx: &mut TestAppContext) {
    let (_, panel, cx) = setup(cx, 0);
    activate(&panel, true, cx);
    focus_composer(&panel, cx);
    cx.update(|window, cx| window.input("retain this draft", cx));
    paint(&panel, cx);
    cx.update(|window, _| {
        assert!(window.try_find("session-token-usage").is_none());
        assert!(window.try_find("session-context-usage").is_none());
        assert!(window.try_find("session-context-inspect").is_none());
        assert!(window.try_find("session-context-inspector").is_none());
    });
    assert_eq!(visible_draft(&panel, cx), "retain this draft");
}

#[gpui_kit::test]
fn structured_plan_is_a_bounded_read_only_shelf_not_a_chat_reply(cx: &mut TestAppContext) {
    let (mut source, resource, panel, cx) = setup_source(cx, 0);
    source
        .resource
        .conversation_mut()
        .apply(SessionEvent::PlanUpdated(SessionPlan::new(
            "turn".into(),
            Some("Reported plan".into()),
            vec![
                PlanStep::new("Inspect".into(), PlanStepStatus::Completed),
                PlanStep::new("Fix".into(), PlanStepStatus::Running),
                PlanStep::new("Verify".into(), PlanStepStatus::Pending),
            ],
            json!({"evidence":"opaque"}),
        )));
    source.publish(&resource, cx);
    activate(&panel, true, cx);
    paint(&panel, cx);
    cx.update(|window, _| {
        let shelf = window.find("session-plan");
        assert!(shelf.visible());
        assert!(shelf.bounds().size.height <= gpui_kit::px(128.));
        assert!(shelf.bounds().bottom() <= window.find("session-composer-send").bounds().top());
        assert!(
            window
                .find(("session-plan-step", 1usize))
                .label()
                .unwrap()
                .contains("Fix")
        );
    });
    assert!(resource.read_with(cx, |resource, _| {
        resource.conversation().unwrap().timeline.is_empty()
    }));
    source
        .resource
        .conversation_mut()
        .apply(SessionEvent::TurnEnd { raw: json!({}) });
    source.publish(&resource, cx);
    paint(&panel, cx);
    cx.update(|window, _| assert!(window.find("session-plan").visible()));
    source
        .resource
        .conversation_mut()
        .apply(SessionEvent::TurnStart);
    source.publish(&resource, cx);
    paint(&panel, cx);
    cx.update(|window, _| assert!(window.try_find("session-plan").is_none()));
}
