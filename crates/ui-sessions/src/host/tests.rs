use super::*;
use gpui_kit::component::dock::DockArea;
use gpui_kit::{AppContext as _, TestAppContext};
use minipi_ui_framework::{CloseResolution, DockHost};

#[gpui_kit::test]
fn retained_session_uses_legacy_wire_and_rejects_mismatched_admission(cx: &mut TestAppContext) {
    cx.update(gpui_kit::init);
    let (area, cx) =
        cx.add_window_view(|window, cx| DockArea::new("session-host", Some(1), window, cx));
    cx.update(|window, cx| {
        let id = SessionId::new("host-session");
        let resource = cx.new(|_| {
            crate::SessionResource::new(minipi_domain::SessionSummary {
                id: id.clone(),
                session_file: None,
                workspace_root: "/workspace".into(),
                name: Some("Retained session".into()),
                name_display: None,
                first_message: None,
                last_activity: 0,
                runtime_state: Default::default(),
                unread_activity: false,
            })
        });
        let panel = cx.new(|cx| SessionPanel::new(id.clone(), resource, window, cx));
        let mut registry = PanelRegistry::default();
        register_session_kind(&mut registry).unwrap();
        assert!(register_session_kind(&mut registry).is_err());
        let scope = registry.scope();
        let registration = session_registration(scope, &id, panel.clone(), "Close".into()).unwrap();
        let state = registry.encode_key(registration.key()).unwrap();
        assert_eq!(state.panel_name, SESSION_PANEL_NAME);
        assert_eq!(
            state,
            minipi_ui_framework::encode_panel_state(&WorkspacePanelPayload::Session(id.clone()))
        );
        let mut host = DockHost::from_area(area.clone(), registry);
        let wrong = session_registration(
            scope,
            &SessionId::new("wrong"),
            panel.clone(),
            "Close".into(),
        )
        .unwrap();
        assert!(host.open(wrong, window, cx).is_err());
        assert!(host.open(registration.clone(), window, cx).unwrap());
        assert!(!host.open(registration.clone(), window, cx).unwrap());
        let mounted = host.registry().get(registration.key()).unwrap();
        assert_eq!(mounted.view().entity_id(), panel.entity_id());
        let saved = host.capture(cx);
        let report = host.restore(&saved, |_| Ok(()), window, cx).unwrap();
        assert!(report.rejected.is_empty());
        assert!(report.admission_errors.is_empty());
        assert_eq!(
            host.registry()
                .get(registration.key())
                .unwrap()
                .view()
                .entity_id(),
            panel.entity_id()
        );
        let request = host.request_close(&registration, cx).unwrap();
        assert!(host.resolve_close(&request, CloseResolution::Cancelled, window, cx));
        assert!(host.select(registration.key(), window, cx));
        let request = host.request_close(&registration, cx).unwrap();
        assert!(host.resolve_close(&request, CloseResolution::Accepted, window, cx));
        assert!(host.registry().get(registration.key()).is_none());
    });
}

#[test]
fn invalid_session_identity_cannot_become_a_host_key() {
    for id in ["".to_owned(), "x".repeat(513), "line\nbreak".into()] {
        assert!(session_key(HostScope::new(), &SessionId::new(id)).is_err());
    }
}
