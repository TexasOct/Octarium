use gpui_kit::component::dock::DockArea;
use gpui_kit::{AppContext as _, TestAppContext};
use minipi_ui_framework::{
    CloseResolution, DockHost, PanelKey, PanelKind, PanelRegistration, PanelRegistry,
    UnavailablePanel,
};

#[gpui_kit::test]
fn original_request_is_pending_cancelled_and_accepted_once(cx: &mut TestAppContext) {
    cx.update(gpui_kit::init);
    let (area, cx) =
        cx.add_window_view(|window, cx| DockArea::new("lifecycle", Some(1), window, cx));
    cx.update(|window, cx| {
        let mut registry = PanelRegistry::default();
        registry
            .register_kind(
                PanelKind::new("sample").unwrap(),
                "Sample",
                |scope, value| {
                    PanelKey::new(
                        scope,
                        PanelKind::new("sample")?,
                        value["id"].as_str().ok_or("missing id")?,
                    )
                },
                |key| Ok(serde_json::json!({"kind":"sample","id":key.id()})),
            )
            .unwrap();
        let key =
            PanelKey::new(registry.scope(), PanelKind::new("sample").unwrap(), "one").unwrap();
        let state = registry.encode_key(&key).unwrap();
        let panel = cx.new(|cx| UnavailablePanel {
            state,
            focus_handle: cx.focus_handle(),
        });
        let panel_id = panel.entity_id().into();
        let registration = PanelRegistration::from_panel(key, panel);
        let mut host = DockHost::from_area(area.clone(), registry);
        assert!(host.open(registration.clone(), window, cx).unwrap());
        assert!(!host.open(registration.clone(), window, cx).unwrap());
        let first = host.request_close(&registration, cx).unwrap();
        assert!(host.request_close(&registration, cx).is_none());
        assert!(host.resolve_close(&first, CloseResolution::Pending, window, cx));
        assert!(host.resolve_close(&first, CloseResolution::Cancelled, window, cx));
        assert!(!host.resolve_close(&first, CloseResolution::Accepted, window, cx));
        let second = host.request_close(&registration, cx).unwrap();
        assert!(host.resolve_close(&second, CloseResolution::Accepted, window, cx));
        assert!(!host.resolve_close(&second, CloseResolution::Accepted, window, cx));
        assert!(host.registry().get(registration.key()).is_none());
        assert!(area.read(cx).panel(panel_id).is_none());
    });
}
