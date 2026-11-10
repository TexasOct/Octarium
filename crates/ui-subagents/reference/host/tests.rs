use octarium_domain::session::subagents::observation::ObservationIdentity;
use serde_json::json;

use super::*;

#[test]
fn host_adapter_subagent_codecs_keep_exact_owner_provider_run_node_and_wire() {
    let id = SessionId::new("owner");
    let mut registry = PanelRegistry::default();
    register_subagents_kind(&mut registry).unwrap();
    register_agent_kind(&mut registry).unwrap();
    assert!(register_subagents_kind(&mut registry).is_err());
    assert!(register_agent_kind(&mut registry).is_err());
    let mut keys = Vec::new();
    for (provider, run, node) in [
        ("a:b", "c", "node"),
        ("a", "b:c", "node"),
        ("a", "b:c", "other"),
    ] {
        let identity = serde_json::from_value(
            json!({"ownerSessionUuid":"owner", "providerId":provider, "runId":run, "nodeId":node}),
        )
        .unwrap();
        let payload = WorkspacePanelPayload::Agent {
            session_id: id.clone(),
            identity,
        };
        let key = registry
            .decode_key(&octarium_ui_framework::encode_panel_state(&payload))
            .unwrap()
            .unwrap();
        assert_eq!(
            registry.encode_key(&key).unwrap(),
            octarium_ui_framework::encode_panel_state(&payload)
        );
        assert!(!keys.contains(&key));
        keys.push(key);
    }
    let overview = subagents_key(registry.scope(), &id).unwrap();
    assert!(!keys.contains(&overview));
    assert_eq!(
        registry.encode_key(&overview).unwrap(),
        octarium_ui_framework::encode_panel_state(&WorkspacePanelPayload::Subagents(id.clone()))
    );
    let invalid: ObservationIdentity = serde_json::from_value(
        json!({"ownerSessionUuid":"", "providerId":"a", "runId":"b", "nodeId":"node"}),
    )
    .unwrap();
    assert!(agent_key(registry.scope(), &id, &invalid).is_err());
    assert_ne!(subagents_key(HostScope::new(), &id).unwrap(), overview);
}

#[test]
fn observed_agent_host_key_preserves_distinct_logical_and_native_owners() {
    let mut registry = PanelRegistry::default();
    register_agent_kind(&mut registry).unwrap();
    let logical = SessionId::new("logical-parent");
    let native: ObservationIdentity = serde_json::from_value(json!({
        "ownerSessionUuid":"native-parent-uuid", "providerId":"pi-session-observer",
        "runId":"child-session-uuid", "nodeId":"capture-uuid"
    }))
    .unwrap();
    let key = agent_key(registry.scope(), &logical, &native).unwrap();
    let wire = registry.encode_key(&key).unwrap();
    assert_eq!(registry.decode_key(&wire).unwrap(), Some(key.clone()));
    let payload = WorkspacePanelPayload::Agent {
        session_id: logical.clone(),
        identity: native.clone().into(),
    };
    assert_eq!(wire, octarium_ui_framework::encode_panel_state(&payload));
    assert_ne!(
        key,
        agent_key(
            registry.scope(),
            &SessionId::new("other-logical-parent"),
            &native
        )
        .unwrap()
    );
}

#[gpui_kit::test]
fn host_adapter_overview_reuses_surface_across_dock_removal_and_return(
    cx: &mut gpui_kit::TestAppContext,
) {
    use std::rc::Rc;

    use gpui_kit::{AppContext as _, Focusable as _};
    use octarium_api::{BackendId, WorkspaceKey};
    use octarium_domain::workspace::WorkspaceId;
    use octarium_test_support::backend::ControlledBackend;
    use octarium_ui_framework::{CloseResolution, DockHost};
    use octarium_ui_sessions::SessionsHandle;

    use crate::{BrowserActions, SubagentsSurface};
    cx.update(gpui_kit::init);
    let (area, cx) = cx.add_window_view(|window, cx| {
        gpui_kit::component::dock::DockArea::new("overview-adapter", Some(1), window, cx)
    });
    cx.update(|window, cx| {
        let id = SessionId::new("overview-owner");
        let workspace = WorkspaceKey {
            backend: BackendId::parse("overview-backend").unwrap(),
            workspace: WorkspaceId::new(),
        };
        let backend = ControlledBackend::for_workspace(16, workspace.clone());
        let sessions = SessionsHandle::from_backend(backend.handle(), workspace, None).unwrap();
        sessions.open_retained_initialized(
            octarium_test_support::pi::session_summary(&id.0),
            None,
            window,
            cx,
        );
        backend.complete_open();
        let observed = sessions.read().resource(&id).unwrap();
        let surface =
            cx.new(|cx| SubagentsSurface::new(id.clone(), observed, sessions.downgrade(), cx));
        let actions = BrowserActions {
            hydrate: Rc::new(|_, _, _| {}),
            place: Rc::new(|_, _, _, _| {}),
            close: Rc::new(|_, _, _| {}),
        };
        let panel = cx.new(|cx| {
            SubagentDockPanel::new(id.clone(), surface.clone(), actions.clone(), None, None, cx)
        });
        let wrong = cx.new(|cx| {
            SubagentDockPanel::new(
                SessionId::new("other-owner"),
                surface.clone(),
                actions.clone(),
                None,
                None,
                cx,
            )
        });
        let mut registry = PanelRegistry::default();
        register_subagents_kind(&mut registry).unwrap();
        assert!(subagent_registration(registry.scope(), wrong, "Close".into(), cx).is_err());
        let registration =
            subagent_registration(registry.scope(), panel.clone(), "Close overview".into(), cx)
                .unwrap();
        assert_eq!(
            registry.encode_key(registration.key()).unwrap(),
            octarium_ui_framework::encode_panel_state(&WorkspacePanelPayload::Subagents(
                id.clone()
            ))
        );
        let mut host = DockHost::from_area(area.clone(), registry);
        assert!(host.open(registration.clone(), window, cx).unwrap());
        assert!(!host.open(registration.clone(), window, cx).unwrap());
        assert_eq!(
            panel.read(cx).focus_handle(cx),
            surface.read(cx).focus_handle(cx)
        );
        let request = host.request_close(&registration, cx).unwrap();
        assert!(host.resolve_close(&request, CloseResolution::Accepted, window, cx));
        // The original surface can now be rendered by the existing drawer or
        // float container; returning to Dock wraps that exact same surface.
        let returned = cx
            .new(|cx| SubagentDockPanel::new(id.clone(), surface.clone(), actions, None, None, cx));
        let next = subagent_registration(
            host.registry().scope(),
            returned.clone(),
            "Close".into(),
            cx,
        )
        .unwrap();
        assert!(host.open(next.clone(), window, cx).unwrap());
        assert!(!host.resolve_close(&request, CloseResolution::Accepted, window, cx));
        assert_eq!(
            returned.read(cx).focus_handle(cx),
            surface.read(cx).focus_handle(cx)
        );
        assert_eq!(
            host.registry().get(next.key()).unwrap().view().entity_id(),
            returned.entity_id()
        );
        assert!(sessions.summary(&id, cx).is_some());
        assert!(
            backend.try_next().is_none(),
            "overview placement does not stop or release the session"
        );
    });
}

#[test]
fn workspace_browser_codec_has_no_session_membership_and_preserves_legacy_keys() {
    let mut registry = PanelRegistry::default();
    register_browser_kind(&mut registry).unwrap();
    register_subagents_kind(&mut registry).unwrap();
    register_agent_kind(&mut registry).unwrap();
    let payload = WorkspacePanelPayload::SubagentsBrowser;
    let wire = octarium_ui_framework::encode_panel_state(&payload);
    let key = browser_key(registry.scope()).unwrap();
    assert_eq!(registry.decode_key(&wire).unwrap(), Some(key.clone()));
    assert_eq!(registry.encode_key(&key).unwrap(), wire);
    assert_ne!(browser_key(HostScope::new()).unwrap(), key);
    assert_ne!(
        subagents_key(registry.scope(), &SessionId::new("browser")).unwrap(),
        key
    );
    assert_eq!(
        encode_panel_payload(&payload),
        json!({"kind":"subagents_browser"})
    );
    assert!(
        decode_panel_payload(&json!({"kind":"subagents_browser", "sessionId":"sentinel"})).is_err()
    );
}
