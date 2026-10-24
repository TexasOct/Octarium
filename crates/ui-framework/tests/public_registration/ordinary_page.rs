use gpui_kit::component::{Root, button::Button};
use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{
    App, AppContext as _, Context, Entity, FocusHandle, Focusable, InteractiveElement as _,
    IntoElement, ParentElement as _, Render, Styled as _, TestAppContext, Window, div,
};
use minipi_ui_framework::{
    DockActions, DockHost, PanelKey, PanelKind, PanelPresentation, PanelRegistration,
    PanelRegistry, RestoreOutcome,
};
use std::sync::{Arc, Mutex};

struct Page {
    focus: FocusHandle,
    edits: usize,
}
impl Focusable for Page {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}
impl Render for Page {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div().track_focus(&self.focus).size_full().child(
            Button::new("sample-edit")
                .label("Edit sample")
                .on_click(cx.listener(|this, _, _, cx| {
                    this.edits += 1;
                    cx.notify();
                })),
        )
    }
}
struct Owner {
    host: DockHost,
}
impl Render for Owner {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        self.host.mount()
    }
}

#[gpui_kit::test]
fn sample_opens_captures_and_reopens_via_registered_factory(cx: &mut TestAppContext) {
    let directory = tempfile::tempdir().unwrap();
    let service = minipi_backend::files::WorkspaceService::new(directory.path()).unwrap();
    cx.update(gpui_kit::init);
    let restored = Arc::new(Mutex::new(Vec::<Entity<Page>>::new()));
    let (registry, original, key) = cx.update(|cx| {
        let mut registry = PanelRegistry::default();
        let kind = PanelKind::new("example.counter.v1").unwrap();
        registry
            .register_kind(
                kind.clone(),
                "ExampleCounter",
                |scope, value| {
                    PanelKey::new(
                        scope,
                        PanelKind::new("example.counter.v1")?,
                        value["id"].as_str().ok_or("missing id")?,
                    )
                },
                |key| Ok(serde_json::json!({"kind":"example.counter.v1","id":key.id()})),
            )
            .unwrap();
        let pages = restored.clone();
        registry
            .register_factory(&kind, move |request, _, cx| {
                let page = cx.new(|cx| Page {
                    focus: cx.focus_handle(),
                    edits: 0,
                });
                pages.lock().unwrap().push(page.clone());
                RestoreOutcome::Ready(PanelRegistration::new(
                    request.key().clone(),
                    request.saved_leaf().clone(),
                    page,
                    PanelPresentation::new("Example counter"),
                    cx,
                ))
            })
            .unwrap();
        let key = PanelKey::new(registry.scope(), kind, "main").unwrap();
        let page = cx.new(|cx| Page {
            focus: cx.focus_handle(),
            edits: 0,
        });
        (registry, page, key)
    });
    let mut content = None;
    let mut original_registration = None;
    let (_root, visual) = cx.add_window_view(|window, cx| {
        let mut dock = DockHost::new(
            "sample-public",
            registry,
            DockActions::default(),
            window,
            cx,
        );
        let registration = PanelRegistration::new(
            key.clone(),
            dock.registry().encode_key(&key).unwrap(),
            original.clone(),
            PanelPresentation::new("Example counter"),
            cx,
        );
        original_registration = Some(registration.clone());
        dock.open(registration, window, cx).unwrap();
        let owner = cx.new(|_| Owner { host: dock });
        content = Some(owner.clone());
        Root::new(owner, window, cx)
    });
    let owner = content.unwrap();
    let original_registration = original_registration.unwrap();
    visual.update(|window, cx| {
        window.render_frame(cx);
        window.click("sample-edit", cx);
    });
    visual.update(|window, cx| {
        assert_eq!(original.read(cx).edits, 1);
        owner.update(cx, |owner, cx| {
            let saved = owner.host.capture(cx);
            let same = PanelRegistration::new(
                key.clone(),
                owner.host.registry().encode_key(&key).unwrap(),
                original.clone(),
                PanelPresentation::new("Same sample"),
                cx,
            );
            assert!(!owner.host.open(same.clone(), window, cx).unwrap());
            assert_eq!(owner.host.capture(cx), saved);
            assert_eq!(original.read(cx).edits, 1);
            assert!(owner.host.request_close(&same, cx).is_none());
            let request = owner
                .host
                .request_close(&original_registration, cx)
                .unwrap();
            assert!(owner.host.resolve_close(
                &request,
                minipi_ui_framework::CloseResolution::Accepted,
                window,
                cx
            ));
            assert!(owner.host.registry().get(&key).is_none());
            let report = owner
                .host
                .restore(
                    &saved,
                    |state| {
                        use minipi_backend::workspaces::dock::{
                            WorkspaceSnapshot, WorkspaceSnapshotAdapter,
                        };
                        let mut snapshot =
                            WorkspaceSnapshot::empty(&service).map_err(|e| e.to_string())?;
                        snapshot.dock = minipi_ui_framework::dock_from_gpui(state);
                        WorkspaceSnapshotAdapter::validate_for_restore(&snapshot, &service, |_| {
                            false
                        })
                        .map(|_| ())
                        .map_err(|e| e.to_string())
                    },
                    window,
                    cx,
                )
                .unwrap();
            assert!(report.rejected.is_empty());
            assert!(report.admission_errors.is_empty());
            assert_eq!(owner.host.capture(cx), saved);
            assert!(owner.host.registry().get(&key).is_some());
            assert!(!owner.host.resolve_close(
                &request,
                minipi_ui_framework::CloseResolution::Accepted,
                window,
                cx
            ));
        });
    });
    visual.update(|window, cx| {
        window.render_frame(cx);
        window.click("sample-edit", cx);
    });
    visual.update(|_, cx| {
        let restored = restored.lock().unwrap();
        assert_eq!(restored.len(), 1);
        assert_ne!(restored[0].entity_id(), original.entity_id());
        assert_eq!(restored[0].read(cx).edits, 1);
        assert_eq!(original.read(cx).edits, 1);
    });
}
