use std::{
    cell::Cell,
    collections::{HashMap, HashSet},
};

use nsh_core::{ApproxTextEngine, Core, MountItem, NodeId, Size, element::Root};

use crate::nsh::ui::notifications::*;

mod native_stale;

fn copy() -> ReadSignal<Rc<RefCell<octarium_i18n::I18n>>> {
    signal_with(
        Rc::new(RefCell::new(octarium_i18n::I18n::new(
            octarium_domain::settings::locale::SupportedLocale::EnUs,
        ))),
        SignalEquals::Never,
    )
    .read_only()
}

#[component]
fn Fixture() -> impl IntoElement {
    let notifications = Notifications::new();
    notifications.publish(UiText::verbatim("First notification"));
    notifications.publish(UiText::verbatim("Second notification"));
    notifications.publish(UiText::verbatim("Third notification"));
    notifications.publish(UiText::verbatim("Bounded fourth"));
    assert_eq!(notifications.manager.with(|m| m.len()), 3);
    view().child(notifications.host(copy()))
}
thread_local! {
    static ERRORS_REARMED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}
#[component]
fn ErrorTransitions() -> impl IntoElement {
    let notifications = Notifications::new();
    let model = signal((Some("real failure".to_string()), 0_u64));
    notifications.observe_error(move || model.with(|m| m.0.clone()));
    effect(move || {
        match model.with(|m| m.1) {
            0 => {
                assert_eq!(notifications.manager.with(|m| m.len()), 1);
                model.update(|m| m.1 = 1);
            }
            1 => {
                // An unrelated model update cannot publish the same error again.
                assert_eq!(notifications.manager.with(|m| m.len()), 1);
                model.set((None, 2));
            }
            2 => {
                assert_eq!(notifications.manager.with(|m| m.len()), 1);
                model.set((Some("real failure".to_string()), 3));
            }
            _ => {
                assert_eq!(notifications.manager.with(|m| m.len()), 2);
                ERRORS_REARMED.set(true);
            }
        }
    });
    view()
}
#[test]
fn unchanged_errors_do_not_repeat_but_cleared_errors_can_recur() {
    ERRORS_REARMED.set(false);
    let mut core = Core::new(ApproxTextEngine, Size::new(Points(800.0), Points(600.0)));
    core.set_components(nsh_base::registry());
    core.mount_root(&Root::new::<ErrorTransitions>(|| ()));
    for _ in 0..8 {
        let _ = core.commit();
    }
    assert!(
        ERRORS_REARMED.get(),
        "all error transitions must be observed"
    );
}

thread_local! {
    static RESUMED: Cell<Option<u64>> = const { Cell::new(None) };
}

fn input_recovery_fixture() -> (
    Notifications,
    Signal<Option<octarium_ui_terminal::view::TerminalInputFailure>>,
    Signal<bool>,
) {
    use octarium_ui_terminal::view::TerminalInputFailure;
    let notifications = Notifications::new();
    let failure = signal(Some(TerminalInputFailure {
        id: 41,
        message: "PTY write failed".into(),
    }));
    let can_resume = signal(true);
    for i in 0..3 {
        notifications.publish(UiText::verbatim(format!("transient {i}")));
    }
    notifications.terminal_input(
        7,
        TerminalInputRecovery {
            failure: computed(move || failure.get()),
            can_resume: computed(move || can_resume.get()),
            resume: Rc::new(move |id| RESUMED.set(Some(id))),
        },
    );
    (notifications, failure, can_resume)
}

#[component]
fn InputRecovery() -> impl IntoElement {
    let (notifications, _, _) = input_recovery_fixture();
    view().child(notifications.host(copy()))
}

#[test]
fn terminal_recovery_is_keyed_persistent_actionable_and_withdrawn_on_settlement() {
    use nsh_base::ToastTransitionStatus;
    use nsh_core::element::reactive::{Runtime, create_root};
    use octarium_ui_terminal::view::TerminalInputFailure;

    RESUMED.set(None);
    let runtime = Runtime::default();
    let _entered = runtime.enter();
    let (owner, (notifications, failure, enabled)) = create_root(input_recovery_fixture);
    let first_id = ToastId::Terminal {
        binding: 7,
        failure: 41,
    };
    let action = notifications.manager.with(|m| {
        assert_eq!(
            m.len(),
            4,
            "recovery cannot be dropped by the transient cap"
        );
        m.get(&first_id).unwrap().action.clone().unwrap()
    });
    (action.invoke)();
    assert_eq!(RESUMED.get(), Some(41));
    enabled.set(false);
    assert!(!(action.enabled)(), "IME composition disables recovery");
    enabled.set(true);
    assert!((action.enabled)());
    // An unchanged publication must not recreate the same toast.
    failure.set(Some(TerminalInputFailure {
        id: 41,
        message: "PTY write failed".into(),
    }));
    assert_eq!(notifications.manager.with(|m| m.len()), 4);
    failure.set(Some(TerminalInputFailure {
        id: 41,
        message: "PTY write failed. Resume is blocked".into(),
    }));
    notifications.manager.with(|m| {
        assert_eq!(m.len(), 4, "new guidance updates the existing toast");
        assert_eq!(
            m.get(&first_id).unwrap().detail,
            Some(UiText::verbatim("PTY write failed. Resume is blocked"))
        );
    });
    let future = nsh_core::time::now() + Duration::from_secs(60);
    notifications.manager.with(|m| {
        m.advance(future, false);
        m.advance(future + Duration::from_secs(60), false);
        assert!(
            m.iter()
                .any(|(id, _, status)| *id == first_id && status != ToastTransitionStatus::Ending),
            "recovery cannot time out"
        );
    });
    // The same error text on a later failure is a new, exactly bound action.
    failure.set(Some(TerminalInputFailure {
        id: 42,
        message: "PTY write failed".into(),
    }));
    let second_id = ToastId::Terminal {
        binding: 7,
        failure: 42,
    };
    notifications.manager.with(|m| {
        assert!(
            m.iter()
                .any(|(id, _, s)| *id == first_id && s == ToastTransitionStatus::Ending)
        );
        let action = m.get(&second_id).unwrap().action.as_ref().unwrap();
        (action.invoke)();
    });
    assert_eq!(RESUMED.get(), Some(42));
    assert!(
        !(action.enabled)(),
        "old action cannot acknowledge a newer failure"
    );
    (action.invoke)();
    assert_eq!(RESUMED.get(), Some(42));
    failure.set(None);
    notifications.manager.with(|m| {
        assert!(
            m.iter()
                .any(|(id, _, s)| *id == second_id && s == ToastTransitionStatus::Ending)
        );
    });
    owner.dispose();
    assert!(
        !(action.enabled)(),
        "retired owner cannot read stale signals"
    );
}

#[test]
fn retiring_a_terminal_withdraws_its_recovery_without_touching_the_pty() {
    use nsh_base::ToastTransitionStatus;
    use nsh_core::element::reactive::{Runtime, create_root};

    let runtime = Runtime::default();
    let _entered = runtime.enter();
    let (window_owner, notifications) = create_root(Notifications::new);
    let (terminal_owner, ()) = create_root(|| {
        notifications.terminal_input(
            9,
            TerminalInputRecovery {
                failure: computed(|| {
                    Some(TerminalInputFailure {
                        id: 1,
                        message: "native input failed".into(),
                    })
                }),
                can_resume: computed(|| true),
                resume: Rc::new(|_| panic!("retirement must never resume input")),
            },
        );
    });
    let id = ToastId::Terminal {
        binding: 9,
        failure: 1,
    };
    let action = notifications
        .manager
        .with(|m| m.get(&id).unwrap().action.clone().unwrap());
    terminal_owner.dispose();
    notifications.manager.with(|m| {
        assert!(
            m.iter()
                .any(|(key, _, status)| *key == id && status == ToastTransitionStatus::Ending)
        );
    });
    assert!(!(action.enabled)());
    (action.invoke)();
    window_owner.dispose();
}

#[test]
fn mounted_terminal_input_recovery_uses_an_actionable_alert() {
    let mut core = Core::new(ApproxTextEngine, Size::new(Points(800.0), Points(600.0)));
    core.set_components(nsh_base::registry());
    core.mount_root(&Root::new::<InputRecovery>(|| ()));
    let labels = alert_labels(&mut core);
    assert!(
        labels
            .iter()
            .any(|label| label.contains("Input is paused") && label.contains("PTY write failed")),
        "{labels:?}"
    );
}

#[test]
fn mounted_notifications_use_one_host_and_three_semantic_toasts() {
    let mut core = Core::new(ApproxTextEngine, Size::new(Points(800.0), Points(600.0)));
    core.set_components(nsh_base::registry());
    core.mount_root(&Root::new::<Fixture>(|| ()));
    let mut alerts = HashMap::<NodeId, String>::new();
    let mut hosts = HashSet::new();
    for item in core.commit().unwrap().items {
        if let MountItem::ViewProps { id, props } = item {
            if props.test_id.as_deref() == Some("global-toast-host") {
                hosts.insert(id);
            }
            if props.accessibility.role == AccessibilityRole::Alert {
                alerts.insert(
                    id,
                    props
                        .accessibility
                        .label
                        .map(|s| s.to_string())
                        .unwrap_or_default(),
                );
            }
        }
    }
    assert_eq!(hosts.len(), 1);
    assert_eq!(alerts.len(), 3);
    assert!(alerts.values().any(|s| s == "First notification"));
    assert!(!alerts.values().any(|s| s == "Bounded fourth"));
}

thread_local! {
    static LOCALE: std::cell::RefCell<Option<Signal<Rc<RefCell<octarium_i18n::I18n>>>>> =
        const { std::cell::RefCell::new(None) };
    static WANTED: std::cell::Cell<octarium_domain::settings::locale::SupportedLocale> =
        const { std::cell::Cell::new(octarium_domain::settings::locale::SupportedLocale::EnUs) };
}

fn locale() -> Signal<Rc<RefCell<octarium_i18n::I18n>>> {
    LOCALE.with(|slot| {
        *slot.borrow_mut().get_or_insert_with(|| {
            signal_with(
                Rc::new(RefCell::new(octarium_i18n::I18n::new(
                    octarium_domain::settings::locale::SupportedLocale::EnUs,
                ))),
                SignalEquals::Never,
            )
        })
    })
}

/// A mounted toast that resolves one authored message through the shell copy.
#[component]
fn Localized() -> impl IntoElement {
    let notifications = Notifications::new();
    notifications.publish(UiText::message(
        octarium_i18n::message::MessageId::SessionJumpLatest,
    ));
    let copy = locale().read_only();
    let phase = signal(0_u8);
    effect(move || {
        if phase.with(|phase| *phase) == 0 {
            phase.set(1);
            let wanted = WANTED.with(|wanted| wanted.get());
            locale().update(|i18n| i18n.borrow_mut().set_locale(wanted));
        }
    });
    view().child(notifications.host(copy))
}

fn alert_labels(core: &mut Core<ApproxTextEngine>) -> Vec<String> {
    let Some(batch) = core.commit() else {
        return Vec::new();
    };
    batch
        .items
        .into_iter()
        .filter_map(|item| match item {
            MountItem::ViewProps { props, .. }
                if props.accessibility.role == AccessibilityRole::Alert =>
            {
                props.accessibility.label.map(|label| label.to_string())
            }
            _ => None,
        })
        .collect()
}

fn mount_and_collect() -> Vec<String> {
    let mut core = Core::new(ApproxTextEngine, Size::new(Points(800.0), Points(600.0)));
    core.set_components(nsh_base::registry());
    core.mount_root(&Root::new::<Localized>(|| ()));
    let mut labels = Vec::new();
    for _ in 0..4 {
        for label in alert_labels(&mut core) {
            if !labels.contains(&label) {
                labels.push(label);
            }
        }
    }
    labels
}

#[test]
fn mounted_toasts_render_the_authored_message_in_english() {
    WANTED.set(octarium_domain::settings::locale::SupportedLocale::EnUs);
    assert_eq!(mount_and_collect(), vec!["Jump to latest".to_string()]);
}

#[test]
fn mounted_toasts_render_the_authored_message_in_chinese() {
    WANTED.set(octarium_domain::settings::locale::SupportedLocale::ZhCn);
    assert_eq!(mount_and_collect(), vec!["跳到最新".to_string()]);
}
