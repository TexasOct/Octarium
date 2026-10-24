use super::*;
use gpui_kit::component::dock::DockArea;
use gpui_kit::{AppContext as _, TestAppContext};
use minipi_ui_framework::{CloseResolution, DockHost};

#[gpui_kit::test]
fn terminal_host_preserves_entity_wire_and_exact_close_request(cx: &mut TestAppContext) {
    cx.update(gpui_kit::init);
    let (area, cx) =
        cx.add_window_view(|window, cx| DockArea::new("terminal-host", Some(1), window, cx));
    cx.update(|window, cx| {
        let id = WorkspaceTerminalId::parse("host-terminal").unwrap();
        let panel = cx.new(|cx| {
            TerminalPanel::<crate::runtime::NoTerminalRuntime>::unstarted(id.clone(), cx)
        });
        let mut registry = PanelRegistry::default();
        register_terminal_kind(&mut registry).unwrap();
        assert!(register_terminal_kind(&mut registry).is_err());
        let scope = registry.scope();
        let registration =
            terminal_registration(scope, &id, panel.clone(), "Close".into()).unwrap();
        let state = registry.encode_key(registration.key()).unwrap();
        assert_eq!(
            state,
            minipi_ui_framework::encode_panel_state(&WorkspacePanelPayload::Terminal(id))
        );
        let mut host = DockHost::from_area(area.clone(), registry);
        assert!(host.open(registration.clone(), window, cx).unwrap());
        assert!(!host.open(registration.clone(), window, cx).unwrap());
        assert_eq!(
            host.registry()
                .get(registration.key())
                .unwrap()
                .view()
                .entity_id(),
            panel.entity_id()
        );
        let saved = host.capture(cx);
        let report = host.restore(&saved, |_| Ok(()), window, cx).unwrap();
        assert!(report.rejected.is_empty());
        assert!(report.admission_errors.is_empty());
        let first = host.request_close(&registration, cx).unwrap();
        assert!(host.request_close(&registration, cx).is_none());
        assert!(host.resolve_close(&first, CloseResolution::Pending, window, cx));
        assert!(host.resolve_close(&first, CloseResolution::Refused, window, cx));
        assert!(!host.resolve_close(&first, CloseResolution::Accepted, window, cx));
        assert!(host.select(registration.key(), window, cx));
        let accepted = host.request_close(&registration, cx).unwrap();
        assert!(host.resolve_close(&accepted, CloseResolution::Accepted, window, cx));
        assert!(!host.resolve_close(&accepted, CloseResolution::Accepted, window, cx));
        assert!(host.registry().get(registration.key()).is_none());
    });
}
