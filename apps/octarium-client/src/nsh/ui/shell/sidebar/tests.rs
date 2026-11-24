mod rename;

use std::collections::{HashMap, HashSet};

use nsh_core::{ApproxTextEngine, Core, EventKind, EventPayload, MountItem, NodeId, element::Root};
use octarium_domain::settings::locale::SupportedLocale;

use crate::nsh::{ui::shell::sidebar::*, window::model::Status};

#[component]
fn Fixture() -> impl IntoElement {
    let state = ViewState::fixture_unavailable();
    state.model.update(|m| m.status = Status::Observing);
    let model = state.model;
    let copy = signal_with(
        Rc::new(RefCell::new(octarium_i18n::I18n::new(
            SupportedLocale::EnUs,
        ))),
        SignalEquals::Never,
    );
    view()
        .child(host_pill(state.clone(), copy.read_only()))
        .child(footer(state, signal(false), copy.read_only()))
        .child(
            button()
                .accessibility_label("Fixture opening workspace")
                .on_press(move || model.update(|m| m.status = Status::OpeningWorkspace)),
        )
        .child(
            button()
                .accessibility_label("Fixture server hostname")
                .on_press(move || {
                    model.update(|m| m.server_hostname = Some("remote-machine".into()));
                }),
        )
        .child(
            button()
                .accessibility_label("Fixture absent hostname")
                .on_press(move || model.update(|m| m.server_hostname = None)),
        )
        .child(
            button()
                .accessibility_label("Fixture connection failed")
                .on_press(move || {
                    model.update(|m| m.status = Status::ObservationUnavailable);
                }),
        )
}
#[test]
fn observing_footer_omits_routine_count_but_keeps_reconnect_and_failure() {
    let mut core = Core::new(
        ApproxTextEngine,
        nsh_core::Size::new(Points(280.0), Points(500.0)),
    );
    core.set_components(nsh_base::registry());
    core.mount_root(&Root::new::<Fixture>(|| ()));
    let mut texts = HashMap::<NodeId, String>::new();
    let mut labels = HashSet::new();
    let mut fail = None;
    let mut opening = None;
    let mut hostname = None;
    let mut absent = None;
    for item in core.commit().unwrap().items {
        match item {
            MountItem::Text { id, text, .. } => {
                texts.insert(id, text.text.clone());
            }
            MountItem::ViewProps { id, props } => {
                if let Some(label) = props.accessibility.label {
                    if label.as_ref() == "Fixture connection failed" {
                        fail = Some(id);
                    }
                    if label.as_ref() == "Fixture opening workspace" {
                        opening = Some(id);
                    }
                    if label.as_ref() == "Fixture server hostname" {
                        hostname = Some(id);
                    }
                    if label.as_ref() == "Fixture absent hostname" {
                        absent = Some(id);
                    }
                    labels.insert(label.to_string());
                }
            }
            _ => {}
        }
    }
    assert!(
        !texts
            .values()
            .any(|s| s.contains("Observing") || s.contains("sessions"))
    );
    assert!(labels.contains("Reconnect"));
    assert!(
        !labels.contains("Sessions"),
        "the paused list has no footer entry"
    );
    let mut i18n = octarium_i18n::I18n::new(SupportedLocale::EnUs);
    let unavailable = i18n.tr(MessageId::CoreUnavailable, &[]);
    let hostname_node = *texts
        .iter()
        .find(|(_, text)| **text == unavailable)
        .expect("missing metadata is explicitly unavailable, not the local hostname")
        .0;
    assert!(core.component_event(hostname.unwrap(), EventKind::Press, &EventPayload::None));
    for item in core.commit().unwrap().items {
        if let MountItem::Text { id, text, .. } = item {
            texts.insert(id, text.text.clone());
        }
    }
    assert_eq!(texts[&hostname_node], "remote-machine");
    assert!(core.component_event(opening.unwrap(), EventKind::Press, &EventPayload::None));
    let mut i18n = octarium_i18n::I18n::new(SupportedLocale::EnUs);
    let opening_copy = i18n.render(&Status::OpeningWorkspace.text(0));
    // Observing -> opening changes no sidebar output, so no commit is valid.
    if let Some(commit) = core.commit() {
        assert!(
            !commit.items.into_iter().any(
                |item| matches!(item, MountItem::Text { text, .. } if text.text == opening_copy)
            )
        );
    }
    assert!(core.component_event(fail.unwrap(), EventKind::Press, &EventPayload::None));
    for item in core.commit().unwrap().items {
        if let MountItem::Text { id, text, .. } = item {
            texts.insert(id, text.text.clone());
        }
    }
    let mut i18n = octarium_i18n::I18n::new(SupportedLocale::EnUs);
    let expected = i18n.render(&Status::ObservationUnavailable.text(11));
    assert_eq!(
        texts[&hostname_node], "remote-machine",
        "status does not replace host metadata"
    );
    assert!(
        texts.values().any(|s| s == &expected),
        "non-healthy connection status remains visible: {texts:?}"
    );
    assert!(core.component_event(absent.unwrap(), EventKind::Press, &EventPayload::None));
    for item in core.commit().unwrap().items {
        if let MountItem::Text { id, text, .. } = item {
            texts.insert(id, text.text.clone());
        }
    }
    assert_eq!(texts[&hostname_node], unavailable);
}
