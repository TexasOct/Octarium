use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};

use gpui_kit::component::dock::{DockArea, DockPlacement, InsertTarget, PanelInfo, PanelState};
use gpui_kit::{AppContext as _, TestAppContext};
use minipi_backend::{
    files::WorkspaceService,
    workspaces::dock::{WorkspaceSnapshot, WorkspaceSnapshotAdapter},
};
use minipi_domain::workspace::{
    DecodedPanelPayload, WorkspacePanelPayload, WorkspaceTabKey, decode_panel_payload,
    encode_panel_payload,
};
use minipi_ui_framework::{
    HostScope, PanelKey, PanelKind, PanelRegistry, UnavailablePanel, dock_from_gpui,
};
use serde_json::{Value, json};

fn legacy_key(scope: HostScope, value: &Value) -> Result<PanelKey, String> {
    let DecodedPanelPayload::Known(payload) =
        decode_panel_payload(value).map_err(|e| e.to_string())?
    else {
        return Err("legacy kind required".into());
    };
    PanelKey::new(
        scope,
        PanelKind::new(value["kind"].as_str().unwrap())?,
        serde_json::to_string(&payload.key()).unwrap(),
    )
}

#[test]
fn unchecked_codec_cannot_bypass_wire_limits_or_limit_legacy_file_identity() {
    let mut registry = PanelRegistry::default();
    let calls = Arc::new(AtomicUsize::new(0));
    let count = calls.clone();
    registry
        .register_kind(
            PanelKind::new("minipi.unchecked.v1").unwrap(),
            "Unchecked",
            move |scope, value| {
                count.fetch_add(1, Ordering::Relaxed);
                PanelKey::new(
                    scope,
                    PanelKind::new("minipi.unchecked.v1")?,
                    value["id"].as_str().unwrap_or("unchecked"),
                )
            },
            |key| Ok(json!({"kind":"minipi.unchecked.v1","id":key.id()})),
        )
        .unwrap();
    registry
        .register_kind(
            PanelKind::new("file").unwrap(),
            "MiniPiFilePanel",
            legacy_key,
            legacy_value,
        )
        .unwrap();
    for value in [
        json!({"kind":"minipi.unchecked.v1","id":"x".repeat(513)}),
        json!({"kind":"minipi.unchecked.v1","id":42}),
        json!({"kind":"minipi.unchecked.v1","id":"valid","state":{}}),
        json!({"kind":"unregistered.v1","id":"x".repeat(513)}),
    ] {
        assert!(
            registry
                .decode_key(&PanelState {
                    panel_name: "Unchecked".into(),
                    children: vec![],
                    info: PanelInfo::Panel(value)
                })
                .is_err()
        );
        assert_eq!(calls.load(Ordering::Relaxed), 0);
    }
    let path = format!(
        "{}/{}/{}/{}/file.txt",
        "a".repeat(200),
        "b".repeat(200),
        "c".repeat(200),
        "d".repeat(200)
    );
    let leaf = PanelState {
        panel_name: "MiniPiFilePanel".into(),
        children: vec![],
        info: PanelInfo::Panel(json!({"kind":"file","path":path})),
    };
    let key = registry.decode_key(&leaf).unwrap().unwrap();
    assert!(key.id().len() > 512);
    assert_eq!(registry.encode_key(&key).unwrap(), leaf);
}

fn legacy_value(key: &PanelKey) -> Result<Value, String> {
    let key: WorkspaceTabKey = serde_json::from_str(key.id()).map_err(|e| e.to_string())?;
    let payload = match key {
        WorkspaceTabKey::Session { session_id } => WorkspacePanelPayload::Session(session_id),
        WorkspaceTabKey::File { path } => WorkspacePanelPayload::File(path),
        _ => return Err("test fixture has no other legacy kinds".into()),
    };
    Ok(encode_panel_payload(&payload))
}

fn registry() -> PanelRegistry {
    let mut registry = PanelRegistry::default();
    for (kind, name) in [
        ("session", "MiniPiSessionPanel"),
        ("file", "MiniPiFilePanel"),
    ] {
        registry
            .register_kind(
                PanelKind::new(kind).unwrap(),
                name,
                legacy_key,
                legacy_value,
            )
            .unwrap();
    }
    registry
        .register_kind(
            PanelKind::new("minipi.sample.v1").unwrap(),
            "SamplePage",
            |scope, value| {
                decode_panel_payload(value).map_err(|e| e.to_string())?;
                let id = value["id"].as_str().ok_or("sample id required")?;
                PanelKey::new(scope, PanelKind::new("minipi.sample.v1")?, id)
            },
            |key| Ok(json!({"kind": key.kind().as_str(), "id": key.id()})),
        )
        .unwrap();
    registry
}

fn leaf(name: &str, value: Value) -> PanelState {
    PanelState {
        panel_name: name.into(),
        children: vec![],
        info: PanelInfo::Panel(value),
    }
}

fn tabs(children: Vec<PanelState>) -> PanelState {
    PanelState {
        panel_name: "TabPanel".into(),
        children,
        info: PanelInfo::Tabs { active_index: 0 },
    }
}

#[gpui_kit::test]
fn legacy_and_registered_future_share_one_map_after_full_validation(cx: &mut TestAppContext) {
    let directory = tempfile::tempdir().unwrap();
    let service = WorkspaceService::new(directory.path()).unwrap();
    let long_path = (0..12)
        .map(|n| format!("segment-{n}-{}", "x".repeat(40)))
        .collect::<Vec<_>>()
        .join("/");
    assert!(long_path.len() > 512);
    let full_path = directory.path().join(&long_path);
    std::fs::create_dir_all(full_path.parent().unwrap()).unwrap();
    std::fs::write(&full_path, "retained draft\n").unwrap();
    let states = vec![
        leaf(
            "MiniPiSessionPanel",
            json!({"kind":"session","sessionId":"saved"}),
        ),
        leaf("MiniPiFilePanel", json!({"kind":"file","path":long_path})),
        leaf(
            "SamplePage",
            json!({"kind":"minipi.sample.v1","id":"sample-1"}),
        ),
    ];
    cx.update(gpui_kit::init);
    let (area, cx) =
        cx.add_window_view(|window, cx| DockArea::new("public-registration", Some(1), window, cx));
    let mut registry = registry();
    cx.update(|window, cx| {
        let mut wire = area.read(cx).dump(cx);
        wire.center = PanelState {
            panel_name: "StackPanel".into(),
            children: vec![tabs(states.clone())],
            info: PanelInfo::Stack {
                sizes: vec![gpui_kit::px(0.)],
                axis: 0,
            },
        };
        let mut snapshot = WorkspaceSnapshot::empty(&service).unwrap();
        snapshot.dock = dock_from_gpui(&wire);
        let validated =
            WorkspaceSnapshotAdapter::validate_for_restore(&snapshot, &service, |_| true).unwrap();
        assert_eq!(validated.snapshot().dock, snapshot.dock);

        let mut originals = Vec::new();
        for state in &states {
            let key = registry.decode_key(state).unwrap().unwrap();
            assert_eq!(key.scope(), registry.scope());
            assert_eq!(registry.encode_key(&key).unwrap(), *state);
            let panel = cx.new(|cx| UnavailablePanel {
                state: state.clone(),
                focus_handle: cx.focus_handle(),
            });
            let view = gpui_kit::component::dock::panel_handle(panel);
            assert!(registry.register(key.clone(), view.clone()));
            assert!(!registry.register(key.clone(), view.clone()));
            originals.push((key, view));
        }
        assert!(originals[1].0.id().len() > 512);
        let layout = registry.restore(&wire.center, cx).unwrap();
        area.update(cx, |area, cx| area.set_center(layout, window, cx));
        for (key, view) in &originals {
            assert!(Arc::ptr_eq(view, registry.get(key).unwrap()));
            assert!(Arc::ptr_eq(
                view,
                area.read(cx).panel(view.panel_id(cx)).unwrap()
            ));
        }
        let saved = area.read(cx).dump(cx);
        let layout = registry.restore_live(&area, cx).unwrap();
        area.update(cx, |area, cx| area.set_center(layout, window, cx));
        assert_eq!(area.read(cx).dump(cx), saved);
        assert_eq!(
            std::fs::read_to_string(full_path).unwrap(),
            "retained draft\n"
        );
    });
}

#[gpui_kit::test]
fn duplicate_and_bad_codec_preflight_construct_no_placeholder(cx: &mut TestAppContext) {
    cx.update(gpui_kit::init);
    let (area, cx) =
        cx.add_window_view(|window, cx| DockArea::new("atomic-preflight", Some(1), window, cx));
    let mut registry = registry();
    let builds = Arc::new(AtomicUsize::new(0));
    let counter = builds.clone();
    registry.set_placeholder_builder(move |state, _, cx| {
        counter.fetch_add(1, Ordering::Relaxed);
        let panel = cx.new(|cx| UnavailablePanel {
            state: state.clone(),
            focus_handle: cx.focus_handle(),
        });
        gpui_kit::component::dock::panel_handle(panel)
    });
    cx.update(|_, cx| {
        let before = area.read(cx).dump(cx);
        let sample = leaf("SamplePage", json!({"kind":"minipi.sample.v1","id":"same"}));
        let unknown = leaf(
            "Unregistered",
            json!({"kind":"unregistered.v1","id":"first"}),
        );
        assert!(
            registry
                .restore(&tabs(vec![unknown, sample.clone(), sample.clone()]), cx)
                .is_err()
        );
        let mut mismatched = sample;
        mismatched.panel_name = "WrongName".into();
        assert!(registry.restore(&tabs(vec![mismatched]), cx).is_err());
        let oversized = leaf(
            "SamplePage",
            json!({"kind":"minipi.sample.v1","id":"x".repeat(513)}),
        );
        assert!(registry.restore(&tabs(vec![oversized]), cx).is_err());
        assert_eq!(builds.load(Ordering::Relaxed), 0);
        assert_eq!(area.read(cx).dump(cx), before);
    });
    assert!(
        registry
            .register_kind(
                PanelKind::new("minipi.sample.v1").unwrap(),
                "OtherName",
                legacy_key,
                legacy_value
            )
            .is_err()
    );
    assert!(
        registry
            .register_kind(
                PanelKind::new("other.v1").unwrap(),
                "SamplePage",
                legacy_key,
                legacy_value
            )
            .is_err()
    );
}

#[gpui_kit::test]
fn registered_future_late_adoption_retains_live_unknown_instances(cx: &mut TestAppContext) {
    cx.update(gpui_kit::init);
    let (area, cx) =
        cx.add_window_view(|window, cx| DockArea::new("future-live-adoption", Some(1), window, cx));
    let mut registry = registry();
    let pending = leaf("SamplePage", json!({"kind":"minipi.sample.v1","id":"late"}));
    let unknown = leaf(
        "Unregistered",
        json!({"kind":"unregistered.v1","id":"equal"}),
    );
    cx.update(|window, cx| {
        let layout = registry
            .restore(&tabs(vec![pending.clone(), unknown.clone(), unknown]), cx)
            .unwrap();
        area.update(cx, |area, cx| area.set_center(layout, window, cx));
        let views = {
            let area = area.read(cx);
            area.layout(DockPlacement::Center)
                .unwrap()
                .panels()
                .map(|id| area.panel(id).unwrap().clone())
                .collect::<Vec<_>>()
        };
        assert_ne!(views[1].panel_id(cx), views[2].panel_id(cx));
        let key = registry.decode_key(&pending).unwrap().unwrap();
        let panel = cx.new(|cx| UnavailablePanel {
            state: pending,
            focus_handle: cx.focus_handle(),
        });
        let view = gpui_kit::component::dock::panel_handle(panel);
        let target = area
            .read(cx)
            .layout(DockPlacement::Center)
            .unwrap()
            .find_panel_node(views[0].panel_id(cx))
            .unwrap();
        area.update(cx, |area, cx| {
            area.move_panel(
                views[0].panel_id(cx),
                InsertTarget::Tabs {
                    node: target,
                    ix: Some(2),
                    activate: true,
                },
                window,
                cx,
            )
        });
        let moved = area.read(cx).dump(cx);
        let foreign = PanelKey::new(HostScope::new(), key.kind().clone(), key.id()).unwrap();
        assert!(
            registry
                .register_in_live_layout(foreign, view.clone(), &area, window, cx)
                .is_err()
        );
        assert_eq!(area.read(cx).dump(cx), moved);
        assert!(registry.get(&key).is_none());
        assert!(
            registry
                .register_in_live_layout(key.clone(), view.clone(), &area, window, cx)
                .unwrap()
        );
        assert_eq!(area.read(cx).dump(cx), moved);
        assert!(Arc::ptr_eq(&view, registry.get(&key).unwrap()));
        assert!(area.read(cx).panel(views[0].panel_id(cx)).is_none());
        for peer in &views[1..] {
            assert!(Arc::ptr_eq(
                peer,
                area.read(cx).panel(peer.panel_id(cx)).unwrap()
            ));
        }
    });
}

// New kinds use only ordinary retained content and the public host. This is
// deliberately independent of the legacy Kit Panel adaptation cases above.
mod ordinary_page {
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
                            WorkspaceSnapshotAdapter::validate_for_restore(
                                &snapshot,
                                &service,
                                |_| false,
                            )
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
}
