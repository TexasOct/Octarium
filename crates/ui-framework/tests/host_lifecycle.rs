use gpui_kit::{AppContext as _, TestAppContext, component::dock::DockArea};
use octarium_ui_framework::{
    CloseResolution, DockHost, PanelKey, PanelKind, PanelRegistration, PanelRegistry,
    UnavailablePanel,
};

struct NamedPanel {
    focus: gpui_kit::FocusHandle,
    caption: String,
    painted: std::sync::Arc<std::sync::Mutex<String>>,
}
impl gpui_kit::Focusable for NamedPanel {
    fn focus_handle(&self, _: &gpui_kit::App) -> gpui_kit::FocusHandle {
        self.focus.clone()
    }
}
impl gpui_kit::EventEmitter<gpui_kit::component::dock::PanelEvent> for NamedPanel {}
impl gpui_kit::Render for NamedPanel {
    fn render(
        &mut self,
        _: &mut gpui_kit::Window,
        _: &mut gpui_kit::Context<Self>,
    ) -> impl gpui_kit::IntoElement {
        gpui_kit::div()
    }
}
impl gpui_kit::component::dock::BasePanel for NamedPanel {
    fn panel_name(&self) -> &'static str {
        "NamedPanel"
    }
    fn dump(&self, _: &gpui_kit::App) -> gpui_kit::component::dock::PanelState {
        gpui_kit::component::dock::PanelState {
            panel_name: "NamedPanel".into(),
            children: vec![],
            info: gpui_kit::component::dock::PanelInfo::Panel(serde_json::json!({"kind":"sample"})),
        }
    }
}
impl gpui_kit::component::dock::Panel for NamedPanel {
    fn title(
        &mut self,
        _: &mut gpui_kit::Window,
        _: &mut gpui_kit::Context<Self>,
    ) -> impl gpui_kit::IntoElement {
        *self.painted.lock().unwrap() = self.caption.clone();
        self.caption.clone()
    }
}

#[gpui_kit::test]
fn panel_notification_refreshes_the_retained_dock_title(cx: &mut TestAppContext) {
    cx.update(gpui_kit::init);
    let (area, cx) = cx.add_window_view(|window, cx| {
        DockArea::new("dynamic-title", Some(1), window, cx)
            .with_renderer(gpui_kit::component::dock::DockSkin::new(cx))
    });
    let painted = std::sync::Arc::new(std::sync::Mutex::new(String::new()));
    let (mut host, panel) = cx.update(|window, cx| {
        let mut registry = PanelRegistry::default();
        registry
            .register_kind(
                PanelKind::new("sample").unwrap(),
                "NamedPanel",
                |scope, _| PanelKey::new(scope, PanelKind::new("sample")?, "one"),
                |_| Ok(serde_json::json!({"kind":"sample"})),
            )
            .unwrap();
        let key =
            PanelKey::new(registry.scope(), PanelKind::new("sample").unwrap(), "one").unwrap();
        let panel = cx.new(|cx| NamedPanel {
            focus: cx.focus_handle(),
            caption: "before".into(),
            painted: painted.clone(),
        });
        let registration = PanelRegistration::from_panel(key, panel.clone());
        let mut host = DockHost::from_area(area.clone(), registry);
        host.open(registration, window, cx).unwrap();
        (host, panel)
    });
    for _ in 0..3 {
        cx.update(|window, app| window.draw(app).clear(app));
    }
    assert_eq!(*painted.lock().unwrap(), "before");
    panel.update(cx, |panel, cx| {
        panel.caption = "after".into();
        cx.notify();
    });
    cx.update(|window, app| window.draw(app).clear(app));
    assert_eq!(
        *painted.lock().unwrap(),
        "after",
        "panel notify must invalidate the owner rendering its title, without window.refresh"
    );
    // Keep the host (and its exact registrations) alive through the draw.
    let _ = &mut host;
}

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
