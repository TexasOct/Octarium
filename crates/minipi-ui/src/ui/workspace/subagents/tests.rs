use super::SubagentPlacement;
use crate::{
    domain::{
        SessionId,
        workspace::{ProjectId, ProjectMetadata, WorkspaceTabKey},
    },
    pi::{protocol::PiEvent, runtime::RuntimeSupervisor},
    ui::{app::AppView, sessions::controller::SessionController, workspace::dock::WorkspaceDock},
};
use gpui_kit::component::WindowExt as _;
use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{AppContext as _, Entity, TestAppContext, VisualTestContext, px};
use minipi_domain::session::subagents::{
    SubagentEvent, SubagentInspectRequest, SubagentInspection, SubagentSnapshot,
};
use serde_json::json;
use std::{cell::RefCell, rc::Rc};

fn draw(cx: &mut VisualTestContext) {
    for _ in 0..4 {
        cx.update(|window, cx| window.render_frame(cx));
        cx.run_until_parked();
    }
}

fn assert_browser_toolbar(cx: &mut VisualTestContext) {
    cx.update(|window, _| {
        let toolbar = window.find("sa-browser-toolbar").bounds();
        let selector = window.find("sa-conversation-selector").bounds();
        assert!(selector.size.width > px(0.));
        assert!(selector.left() > toolbar.left());
        for id in [
            "subagents-dock",
            "subagents-sidebar",
            "subagents-floating",
            "sa-pane-close",
        ] {
            let button = window.find(id).bounds();
            assert!(button.left() > selector.right());
            assert!(button.right() < toolbar.right());
            assert!(button.top() >= toolbar.top() && button.bottom() <= toolbar.bottom());
            assert!((button.center().y - selector.center().y).as_f32().abs() < 1.);
        }
    });
}

mod agent;
fn setup(
    cx: &mut TestAppContext,
) -> (
    Entity<AppView>,
    tempfile::TempDir,
    SessionId,
    &mut VisualTestContext,
) {
    crate::ui::test_support::app::init_themed_app(cx);
    let directory = tempfile::tempdir().unwrap();
    let root = directory.path().canonicalize().unwrap();
    let services =
        minipi_backend::app::AppServices::from_config(minipi_backend::app::StartupConfig {
            metadata_path: root.join("metadata.json"),
            session_root_override: Some(root.join("sessions")),
        });
    let capture = Rc::new(RefCell::new(None));
    let saved = capture.clone();
    let (_, cx) = cx.add_window_view(move |window, cx| {
        let view = cx.new(|cx| AppView::test_with_services(window, cx, services));
        *saved.borrow_mut() = Some(view.clone());
        gpui_kit::component::Root::new(view, window, cx)
    });
    let view = capture.borrow_mut().take().unwrap();
    let id = SessionId::new("native-subagents-owner");
    view.update_in(cx, |view, window, cx| {
        view.saved.startup_metadata_request = None; view.saved.metadata_ready = true;
        let workspace = view.saved.metadata.register_project(ProjectMetadata {
            id: ProjectId::from_persisted_path(&root).unwrap(), display_name: "Fixture".into(), description: None,
        }).unwrap();
        view.saved.metadata.select_workspace(Some(workspace.clone())).unwrap();
        view.saved.metadata.assign_session(&workspace, id.clone()).unwrap();
        view.workspace.workspace_root = Some(root.clone()); view.workspace.session_root = Some(root.join("sessions"));
        view.workspace.workspace_dock = Some(WorkspaceDock::new(window, cx));
        let controller = Rc::new(RefCell::new(SessionController::new(RuntimeSupervisor::new(root.join("never-execute-pi")), root.join("sessions"))));
        let mut summary = crate::ui::test_support::pi::session_summary(&id.0);
        summary.workspace_root = root.clone();
        controller.borrow_mut().open_retained(summary, window, cx);
        let resource = controller.borrow().resource(&id).unwrap().clone();
        let snapshot: SubagentSnapshot = serde_json::from_value(json!({
            "kind":"pi-subagents.async-status-snapshot","version":1,"generatedAt":1,
            "caps":{"maxRuns":20,"maxChildrenPerNode":8,"maxDepth":3,"maxStringLength":160,"maxSerializedBytes":32768},
            "omitted":{"runs":0,"children":0,"byteLimitExceeded":false},
            "runs":[{"id":"run","kind":"workflow","label":"Build","state":"running","children":[
                {"id":"step:0","kind":"step","label":"Check","state":"running"}]}]
        })).unwrap();
        resource.update(cx, |resource, cx| {
            resource.conversation_mut().apply(PiEvent::Subagents(SubagentEvent::Snapshot(Some(Box::new(snapshot)))));
            resource.drafts_mut().prompt = "unsent draft".into(); cx.notify();
        });
        view.session_ui.sessions = Some(controller); view.session_ui.catalog.selected = Some(id.clone());
        view.shell.shell_panels.session_visible = false;
        view.reconcile_subagents(window, cx); cx.notify();
    });
    cx.simulate_resize(gpui_kit::size(px(1440.), px(900.)));
    draw(cx);
    (view, directory, id, cx)
}

fn setup_docked(
    cx: &mut TestAppContext,
) -> (
    Entity<AppView>,
    tempfile::TempDir,
    SessionId,
    &mut VisualTestContext,
) {
    let (view, directory, id, cx) = setup(cx);
    view.update_in(cx, |view, window, cx| {
        view.bind_session_panel(&id, window, cx)
    });
    draw(cx);
    (view, directory, id, cx)
}

#[gpui_kit::test]
fn saved_subagents_only_dock_binds_owner_without_opening_stream(cx: &mut TestAppContext) {
    let (view, _directory, id, cx) = setup(cx);
    let key = WorkspaceTabKey::subagents(id.clone());
    let session_key = WorkspaceTabKey::session(id.clone());
    view.update_in(cx, |view, window, cx| {
        let resource = view.session_resource(&id).unwrap();
        resource.update(cx, |resource, cx| {
            resource
                .conversation_mut()
                .apply(PiEvent::Subagents(SubagentEvent::Snapshot(None)));
            cx.notify();
        });
        view.session_ui.catalog.selected = None;
        let mut saved = view.workspace.workspace_dock.as_ref().unwrap().dump(cx);
        saved.center = crate::workspaces::dock::PanelSnapshot {
            panel_name: "TabPanel".into(),
            children: vec![crate::workspaces::dock::encode_panel_snapshot(
                &crate::domain::workspace::WorkspacePanelPayload::Subagents(id.clone()),
            )],
            info: crate::workspaces::dock::PanelSnapshotInfo::Tabs { active_index: 0 },
        };
        view.workspace
            .workspace_dock
            .as_mut()
            .unwrap()
            .load(saved, window, cx)
            .unwrap();
        // The catalog-completion path binds the retained owner after loading
        // the saved auxiliary slot. It must preserve that saved presentation.
        view.bind_restored_session_panel(&id, window, cx);
    });
    draw(cx);
    view.read_with(cx, |view, cx| {
        let dock = view.workspace.workspace_dock.as_ref().unwrap();
        assert!(dock.is_registered(&key));
        assert!(!dock.has_saved_slot(&key));
        assert!(!dock.is_registered(&session_key));
        assert_eq!(
            view.session_resource(&id).unwrap().read(cx).drafts().prompt,
            "unsent draft"
        );
    });
    assert!(cx.update(|window, _| {
        gpui_kit::base::test_support::snapshots(window)
            .iter()
            .any(|element| {
                element.visible()
                    && element.path().last() == Some(&"sa-conversation-selector".into())
            })
    }));
    view.read_with(cx, |view, cx| {
        let browser = view.subagent_ui.browsers.values().next().unwrap().read(cx);
        assert_eq!(browser.test_choices().len(), 1);
        assert_eq!(browser.test_choices()[0].0, None);
    });
    view.update_in(cx, |view, window, cx| {
        view.bind_restored_session_panel(&id, window, cx)
    });
    draw(cx);
    assert!(!view.read_with(cx, |view, _| {
        view.workspace
            .workspace_dock
            .as_ref()
            .unwrap()
            .is_registered(&session_key)
    }));
    // A late owner completion after the auxiliary slot closes keeps its draft
    // without recreating either presentation.
    view.update_in(cx, |view, window, cx| {
        view.workspace
            .workspace_dock
            .as_mut()
            .unwrap()
            .remove(&key, window, cx);
        view.bind_restored_session_panel(&id, window, cx);
    });
    draw(cx);
    view.read_with(cx, |view, cx| {
        let dock = view.workspace.workspace_dock.as_ref().unwrap();
        assert!(!dock.is_registered(&session_key));
        assert!(!dock.is_registered(&key));
        assert_eq!(
            view.session_resource(&id).unwrap().read(cx).drafts().prompt,
            "unsent draft"
        );
    });
    view.update_in(cx, |view, window, cx| {
        view.place_subagents(id.clone(), SubagentPlacement::Dock, window, cx)
    });
    draw(cx);
    // Opening the owning conversation remains an explicit user action.
    view.update_in(cx, |view, window, cx| {
        view.select_session(id.clone(), window, cx)
    });
    draw(cx);
    view.read_with(cx, |view, cx| {
        let dock = view.workspace.workspace_dock.as_ref().unwrap();
        assert!(dock.is_registered(&session_key));
        assert!(dock.is_registered(&key));
        assert_eq!(
            view.session_resource(&id).unwrap().read(cx).drafts().prompt,
            "unsent draft"
        );
    });
}

#[gpui_kit::test]
fn native_placement_transfers_same_surface_and_auxiliary_close_keeps_owner(
    cx: &mut TestAppContext,
) {
    let (view, _directory, id, cx) = setup_docked(cx);
    let surface_id = view.read_with(cx, |view, _| view.subagent_ui.surfaces[&id].entity_id());
    view.update_in(cx, |view, window, cx| {
        view.place_subagents(id.clone(), SubagentPlacement::Dock, window, cx)
    });
    draw(cx);
    assert_browser_toolbar(cx);
    cx.update(|window, cx| window.click("sa-disclosure-/3:run", cx));
    draw(cx);
    cx.update(|window, cx| window.click("subagents-sidebar", cx));
    draw(cx);
    assert_browser_toolbar(cx);
    view.read_with(cx, |view, cx| {
        assert_eq!(view.subagent_ui.surfaces[&id].entity_id(), surface_id);
        assert!(
            !view
                .workspace
                .workspace_dock
                .as_ref()
                .unwrap()
                .is_registered(&WorkspaceTabKey::subagents(id.clone()))
        );
        assert!(view.subagent_ui.sidebar_selected);
        assert!(view.subagent_ui.surfaces[&id].read(cx).available());
    });
    cx.update(|window, cx| window.click("subagents-dock", cx));
    draw(cx);
    assert_eq!(
        cx.update(|window, _| gpui_kit::base::test_support::snapshots(window)
            .iter()
            .filter(
                |element| element.path().last() == Some(&"sa-node-/3:run/6:step:0".into())
                    && element.visible()
            )
            .count()),
        0
    );
    cx.update(|window, cx| window.click("sa-pane-close", cx));
    draw(cx);
    view.read_with(cx, |view, cx| {
        assert!(
            view.session_ui
                .sessions
                .as_ref()
                .unwrap()
                .borrow()
                .is_open(&id)
        );
        assert!(
            view.workspace
                .workspace_dock
                .as_ref()
                .unwrap()
                .is_registered(&WorkspaceTabKey::session(id.clone()))
        );
        assert_eq!(view.subagent_ui.surfaces[&id].entity_id(), surface_id);
        let resource = view
            .session_ui
            .sessions
            .as_ref()
            .unwrap()
            .borrow()
            .resource(&id)
            .unwrap()
            .clone();
        assert_eq!(resource.read(cx).drafts().prompt, "unsent draft");
        assert!(!resource.read(cx).has_runtime());
    });
}

#[gpui_kit::test]
fn narrow_sheet_dismissal_survives_resize_and_reuses_surface(cx: &mut TestAppContext) {
    let (view, _directory, id, cx) = setup_docked(cx);
    view.update_in(cx, |view, window, cx| {
        view.place_subagents(id.clone(), SubagentPlacement::Sidebar, window, cx)
    });
    draw(cx);
    let surface_id = view.read_with(cx, |view, _| view.subagent_ui.surfaces[&id].entity_id());
    cx.simulate_resize(gpui_kit::size(px(760.), px(700.)));
    draw(cx);
    assert!(cx.update(|window, cx| window.has_active_sheet(cx)));
    assert_eq!(
        view.read_with(cx, |view, _| view.subagent_ui.floating.clone()),
        Some(id.clone())
    );
    cx.simulate_keystrokes("escape");
    draw(cx);
    assert!(!cx.update(|window, cx| window.has_active_sheet(cx)));
    cx.simulate_resize(gpui_kit::size(px(1440.), px(900.)));
    draw(cx);
    cx.simulate_resize(gpui_kit::size(px(760.), px(700.)));
    draw(cx);
    assert!(!cx.update(|window, cx| window.has_active_sheet(cx)));
    view.update_in(cx, |view, window, cx| {
        view.place_subagents(id.clone(), SubagentPlacement::Floating, window, cx)
    });
    draw(cx);
    assert!(cx.update(|window, cx| window.has_active_sheet(cx)));
    assert_eq!(
        view.read_with(cx, |view, _| view.subagent_ui.surfaces[&id].entity_id()),
        surface_id
    );
    cx.executor()
        .advance_clock(std::time::Duration::from_millis(200));
    draw(cx);
    // The Sheet's unsynced animation uses wall time. Wait for painted bounds,
    // independently of scheduler timers, before checking or clicking its edge.
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(1);
    while !cx.update(|window, _| {
        let viewport = window.viewport_size();
        [
            window.find("subagents-surface").bounds(),
            window.find("sa-pane-close").bounds(),
        ]
        .into_iter()
        .all(|bounds| {
            bounds.left() >= px(0.)
                && bounds.right() <= viewport.width
                && bounds.top() >= px(0.)
                && bounds.bottom() <= viewport.height
        })
    }) && std::time::Instant::now() < deadline
    {
        std::thread::sleep(std::time::Duration::from_millis(10));
        draw(cx);
    }
    cx.update(|window, _| {
        let viewport = window.viewport_size();
        let surface = window.find("subagents-surface").bounds();
        let close = window.find("sa-pane-close").bounds();
        let selector = window.find("sa-conversation-selector").bounds();
        for bounds in [surface, close, selector] {
            assert!(bounds.size.width > px(0.) && bounds.size.height > px(0.));
            assert!(
                bounds.left() >= px(0.) && bounds.right() <= viewport.width,
                "bounds: {bounds:?}, viewport: {viewport:?}"
            );
            assert!(
                bounds.top() >= px(0.) && bounds.bottom() <= viewport.height,
                "bounds: {bounds:?}, viewport: {viewport:?}"
            );
        }
    });
    assert_browser_toolbar(cx);
    cx.update(|window, cx| window.click("sa-pane-close", cx));
    draw(cx);
    assert!(!cx.update(|window, cx| window.has_active_sheet(cx)));
}

#[gpui_kit::test]
fn removed_owner_prunes_auxiliary_view_without_placeholder(cx: &mut TestAppContext) {
    let (view, _directory, id, cx) = setup(cx);
    view.update_in(cx, |view, window, cx| {
        view.place_subagents(id.clone(), SubagentPlacement::Dock, window, cx)
    });
    draw(cx);
    let before = view.read_with(cx, |view, _| view.subagent_ui.surfaces[&id].downgrade());
    view.update_in(cx, |view, window, cx| {
        view.session_ui
            .sessions
            .as_ref()
            .unwrap()
            .borrow_mut()
            .request_close(&id, std::time::Instant::now(), cx);
        view.reconcile_subagents(window, cx);
        cx.notify();
    });
    draw(cx);
    assert!(before.upgrade().is_none());
    view.read_with(cx, |view, cx| {
        assert!(!view.subagent_ui.surfaces.contains_key(&id));
        assert!(
            !view
                .workspace
                .workspace_dock
                .as_ref()
                .unwrap()
                .center_has_tabs(cx)
        );
    });
}

#[gpui_kit::test]
fn explicitly_opened_empty_sidebar_mounts_once_and_close_removes_its_space(
    cx: &mut TestAppContext,
) {
    let (view, _directory, id, cx) = setup_docked(cx);
    view.update_in(cx, |view, _, cx| {
        let resource = view
            .session_ui
            .sessions
            .as_ref()
            .unwrap()
            .borrow()
            .resource(&id)
            .unwrap()
            .clone();
        resource.update(cx, |resource, cx| {
            resource
                .conversation_mut()
                .apply(PiEvent::Subagents(SubagentEvent::Snapshot(None)));
            cx.notify();
        });
    });
    draw(cx);
    view.update_in(cx, |view, window, cx| {
        view.place_subagents(id.clone(), SubagentPlacement::Sidebar, window, cx)
    });
    draw(cx);
    assert_eq!(
        cx.update(|window, _| gpui_kit::base::test_support::snapshots(window)
            .iter()
            .filter(
                |element| element.path().last() == Some(&"subagents-surface".into())
                    && element.visible()
            )
            .count()),
        1
    );
    view.read_with(cx, |view, cx| {
        assert!(view.selected_subagents(cx).is_some());
        assert!(!view.subagent_ui.surfaces[&id].read(cx).available());
    });
    cx.update(|window, cx| window.click("sa-pane-close", cx));
    draw(cx);
    assert_eq!(
        cx.update(|window, _| gpui_kit::base::test_support::snapshots(window)
            .iter()
            .filter(
                |element| element.path().last() == Some(&"subagents-surface".into())
                    && element.visible()
            )
            .count()),
        0
    );
    // Closing the view leaves the workspace browser entry available even for an empty session.
    assert!(view.read_with(cx, |view, cx| view.selected_subagents(cx).is_some()));
}

fn wheel(id: &str, delta: f32, cx: &mut VisualTestContext) {
    let viewport = cx.update(|window, _| window.find(id.to_owned()).bounds());
    cx.simulate_event(gpui_kit::ScrollWheelEvent {
        position: viewport.center(),
        delta: gpui_kit::ScrollDelta::Pixels(gpui_kit::point(px(0.), px(delta))),
        ..Default::default()
    });
    draw(cx);
}

#[gpui_kit::test]
fn placement_keeps_raw_selection_and_both_scrollers_at_current_reading_position(
    cx: &mut TestAppContext,
) {
    let (view, _directory, id, cx) = setup_docked(cx);
    let surface = view.read_with(cx, |view, _| view.subagent_ui.surfaces[&id].clone());
    let requests = Rc::new(RefCell::new(Vec::new()));
    let sent = requests.clone();
    surface.update(cx, |surface, _| {
        surface.set_test_inspection_sink(Rc::new(move |_, target, lines, _| {
            let minipi_domain::session::subagents::SubagentInspectionTarget::Legacy {
                async_id,
                child_id,
            } = target
            else {
                panic!("legacy fixture")
            };
            let request = SubagentInspectRequest {
                request_id: "placement-request".into(),
                async_id: async_id.clone(),
                child_id: child_id.clone(),
                lines,
            };
            sent.borrow_mut().push(request.clone());
            Ok(minipi_domain::session::subagents::SubagentInspectionRequest::Legacy(request))
        }))
    });
    let resource = view.read_with(cx, |view, _| {
        view.session_ui
            .sessions
            .as_ref()
            .unwrap()
            .borrow()
            .resource(&id)
            .unwrap()
            .clone()
    });
    resource.update(cx, |resource, cx| {
        let snapshot = resource.conversation_mut().subagents.as_mut().unwrap();
        snapshot.caps.max_children_per_node = 40;
        let example = snapshot.runs[0].children[0].clone();
        snapshot.runs[0].children = (0..30)
            .map(|index| {
                let mut child = example.clone();
                child.id = format!("step:{index}");
                child.label = format!("Check {index}");
                child
            })
            .collect();
        cx.notify();
    });
    draw(cx);
    view.update_in(cx, |view, window, cx| {
        view.place_subagents(id.clone(), SubagentPlacement::Dock, window, cx)
    });
    draw(cx);
    cx.update(|window, cx| window.click("sa-node-/3:run", cx));
    draw(cx);
    let request = requests.borrow()[0].clone();
    let value = json!({"kind":"pi-subagents.inspect-reply","version":1,"requestId":request.request_id,"asyncId":request.async_id,
        "task":"original task", "finalOutput":"large output", "future":"paragraph with preserved spaces 😀\n".repeat(300)});
    let source = format!(" {value}\n");
    resource.update(cx, |resource, cx| {
        resource
            .conversation_mut()
            .apply(PiEvent::Subagents(SubagentEvent::Inspection(Some(
                Box::new(SubagentInspection {
                    reply: serde_json::from_str(&source).unwrap(),
                    source: source.clone(),
                }),
            ))));
        cx.notify();
    });
    draw(cx);
    cx.update(|window, cx| window.click("subagents-raw", cx));
    draw(cx);
    wheel("sa-inspector", -200., cx);
    wheel("sa-tree-scroll", -120., cx);
    let before = cx.update(|window, _| {
        (
            window.find("sa-detail-source").bounds().origin.y
                - window.find("sa-inspector").bounds().origin.y,
            window.find("sa-row-/3:run").bounds().origin.y
                - window.find("sa-tree-scroll").bounds().origin.y,
        )
    });
    assert!(
        before.0 < px(0.) && before.1 < px(0.),
        "Both actual wheel events must advance the view"
    );
    cx.update(|window, cx| window.click("subagents-sidebar", cx));
    draw(cx);
    let after = cx.update(|window, _| {
        (
            window.find("sa-detail-source").bounds().origin.y
                - window.find("sa-inspector").bounds().origin.y,
            window.find("sa-row-/3:run").bounds().origin.y
                - window.find("sa-tree-scroll").bounds().origin.y,
        )
    });
    assert!((after.0 - before.0).as_f32().abs() < 1.);
    assert!((after.1 - before.1).as_f32().abs() < 1.);
    assert_eq!(requests.borrow().len(), 1);
    wheel("sa-inspector", 1000., cx);
    cx.update(|window, cx| window.click("sa-copy", cx));
    assert_eq!(
        cx.update(|_, cx| cx.read_from_clipboard().unwrap().text().unwrap()),
        source
    );
    assert_eq!(
        cx.update(|window, _| gpui_kit::base::test_support::snapshots(window)
            .iter()
            .filter(
                |element| element.path().last() == Some(&"subagents-surface".into())
                    && element.visible()
            )
            .count()),
        1
    );
}

#[gpui_kit::test]
fn shared_files_sidebar_switches_sources_without_recreating_either_view(cx: &mut TestAppContext) {
    let (view, directory, id, cx) = setup_docked(cx);
    view.update_in(cx, |view, window, cx| {
        let service = crate::files::WorkspaceService::new(directory.path()).unwrap();
        view.file_ui.files_surface = Some(crate::ui::workspace::files::mount_files_surface(
            service,
            &view.saved.metadata,
            window,
            cx,
        ));
        view.shell.shell_panels.workspace_visible = true;
        cx.notify();
    });
    draw(cx);
    let files_id = view.read_with(cx, |view, _| {
        view.file_ui.files_surface.as_ref().unwrap().entity_id()
    });
    cx.update(|window, _| assert!(window.find("files-tree-navigator").visible()));
    cx.update(|window, cx| window.click("sidebar-subagents-tab", cx));
    draw(cx);
    let surface_id = view.read_with(cx, |view, _| view.subagent_ui.surfaces[&id].entity_id());
    cx.update(|window, _| assert!(window.find("subagents-sidebar-content").visible()));
    assert_eq!(
        view.read_with(cx, |view, _| view.subagent_ui.sidebar_session.clone()),
        Some(id.clone())
    );
    cx.update(|window, cx| window.click("sidebar-files-tab", cx));
    draw(cx);
    view.read_with(cx, |view, _| {
        assert_eq!(
            view.file_ui.files_surface.as_ref().unwrap().entity_id(),
            files_id
        );
        assert!(!view.subagent_ui.sidebar_selected);
        assert_eq!(view.subagent_ui.surfaces[&id].entity_id(), surface_id);
    });
    assert_eq!(
        cx.update(|window, _| gpui_kit::base::test_support::snapshots(window)
            .iter()
            .filter(
                |element| element.path().last() == Some(&"subagents-surface".into())
                    && element.visible()
            )
            .count()),
        0
    );
}

#[gpui_kit::test]
fn session_selection_cancels_sidebar_and_explicit_floating_inspection(cx: &mut TestAppContext) {
    let (view, directory, id, cx) = setup_docked(cx);
    let next = SessionId::new("second-subagents-owner");
    let requests = Rc::new(RefCell::new(Vec::<SubagentInspectRequest>::new()));
    let sent = requests.clone();
    view.update_in(cx, |view, window, cx| {
        let workspace = view.saved.metadata.active_workspace.clone().unwrap();
        view.saved
            .metadata
            .assign_session(&workspace, next.clone())
            .unwrap();
        let mut summary = crate::ui::test_support::pi::session_summary(&next.0);
        summary.workspace_root = directory.path().canonicalize().unwrap();
        view.session_ui
            .sessions
            .as_ref()
            .unwrap()
            .borrow_mut()
            .open_retained(summary, window, cx);
        view.subagent_ui.surfaces[&id].update(cx, |surface, _| {
            surface.set_test_inspection_sink(Rc::new(move |_, target, lines, _| {
                let minipi_domain::session::subagents::SubagentInspectionTarget::Legacy {
                    async_id,
                    child_id,
                } = target
                else {
                    panic!("legacy fixture")
                };
                let request = SubagentInspectRequest {
                    request_id: format!("session-switch-{}", sent.borrow().len()),
                    async_id: async_id.clone(),
                    child_id: child_id.clone(),
                    lines,
                };
                sent.borrow_mut().push(request.clone());
                Ok(minipi_domain::session::subagents::SubagentInspectionRequest::Legacy(request))
            }));
        });
    });
    for placement in [SubagentPlacement::Sidebar, SubagentPlacement::Floating] {
        view.update_in(cx, |view, window, cx| {
            view.session_ui.catalog.selected = Some(id.clone());
            view.place_subagents(id.clone(), placement, window, cx);
        });
        cx.executor()
            .advance_clock(std::time::Duration::from_millis(200));
        draw(cx);
        cx.update(|window, cx| window.click("sa-node-/3:run", cx));
        draw(cx);
        let request = requests.borrow().last().unwrap().clone();
        view.update_in(cx, |view, _, cx| {
            view.session_ui.catalog.selected = Some(next.clone());
            cx.notify();
        });
        draw(cx);
        assert!(!cx.update(|window, cx| window.has_active_sheet(cx)));
        let resource = view.read_with(cx, |view, _| {
            view.session_ui
                .sessions
                .as_ref()
                .unwrap()
                .borrow()
                .resource(&id)
                .unwrap()
                .clone()
        });
        let value = json!({"kind":"pi-subagents.inspect-reply","version":1,
            "requestId":request.request_id,"asyncId":request.async_id,"task":"late owner content"});
        resource.update(cx, |resource, cx| {
            resource
                .conversation_mut()
                .apply(PiEvent::Subagents(SubagentEvent::Inspection(Some(
                    Box::new(SubagentInspection {
                        reply: serde_json::from_value(value.clone()).unwrap(),
                        source: value.to_string(),
                    }),
                ))));
            cx.notify();
        });
        view.update_in(cx, |view, window, cx| {
            view.session_ui.catalog.selected = Some(id.clone());
            view.place_subagents(id.clone(), SubagentPlacement::Sidebar, window, cx);
        });
        draw(cx);
        assert_eq!(
            cx.update(|window, _| gpui_kit::base::test_support::snapshots(window)
                .iter()
                .filter(
                    |element| element.path().last() == Some(&"sa-detail-source".into())
                        && element.visible()
                )
                .count()),
            0,
            "reselecting the original owner must not revive the cancelled reply"
        );
    }
    assert_eq!(requests.borrow().len(), 2);
}

#[gpui_kit::test]
fn workspace_change_closes_float_and_rejects_old_owner_placement(cx: &mut TestAppContext) {
    let (view, directory, id, cx) = setup(cx);
    view.update_in(cx, |view, window, cx| {
        view.place_subagents(id.clone(), SubagentPlacement::Floating, window, cx);
    });
    draw(cx);
    let old_surface = view.read_with(cx, |view, _| view.subagent_ui.surfaces[&id].downgrade());
    assert!(cx.update(|window, cx| window.has_active_sheet(cx)));
    let next_root = directory.path().join("next-workspace");
    std::fs::create_dir(&next_root).unwrap();
    let next_root = next_root.canonicalize().unwrap();
    view.update_in(cx, |view, window, cx| {
        let next = view
            .saved
            .metadata
            .register_project(ProjectMetadata {
                id: ProjectId::from_persisted_path(&next_root).unwrap(),
                display_name: "Next workspace".into(),
                description: None,
            })
            .unwrap();
        view.saved.metadata.select_workspace(Some(next)).unwrap();
        view.workspace.workspace_dock = Some(WorkspaceDock::new(window, cx));
        view.reconcile_subagents(window, cx);
        view.place_subagents(id.clone(), SubagentPlacement::Sidebar, window, cx);
        cx.notify();
    });
    draw(cx);
    assert!(old_surface.upgrade().is_none());
    assert!(!cx.update(|window, cx| window.has_active_sheet(cx)));
    view.read_with(cx, |view, _| {
        assert!(view.subagent_ui.surfaces.is_empty());
        assert!(view.subagent_ui.floating.is_none());
        assert!(!view.subagent_ui.sidebar_selected);
    });
}

#[gpui_kit::test]
fn floating_dismissal_restores_the_mounted_session_focus(cx: &mut TestAppContext) {
    use gpui_kit::Focusable as _;
    let (view, _directory, id, cx) = setup(cx);
    view.update_in(cx, |view, window, cx| {
        view.bind_session_panel(&id, window, cx)
    });
    draw(cx);
    let focus = view.read_with(cx, |view, cx| {
        view.session_ui
            .sessions
            .as_ref()
            .unwrap()
            .borrow()
            .panel(&id)
            .unwrap()
            .read(cx)
            .focus_handle(cx)
    });
    cx.update(|window, cx| focus.focus(window, cx));
    view.update_in(cx, |view, window, cx| {
        view.place_subagents(id, SubagentPlacement::Floating, window, cx)
    });
    draw(cx);
    assert!(!cx.update(|window, _| focus.is_focused(window)));
    cx.simulate_keystrokes("escape");
    draw(cx);
    assert!(!cx.update(|window, cx| window.has_active_sheet(cx)));
    assert!(cx.update(|window, _| focus.is_focused(window)));
}
