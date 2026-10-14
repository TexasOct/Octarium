use super::{
    AppView, CloseDecision, CloseFlush, CloseFlushOutcome, ClosePhase, CloseRequest, Duration,
    Instant, RuntimeState, SessionShutdown, TestAppContext, ThemePreset, WorkspaceFileId,
    arm_pending_startup, close_fixture, close_flush_fixture, init_themed_app, open_idle_session,
    register_window_close_handler, thread, wait_for_file,
};

use gpui_kit::test::TestWindowExt as _;

/// Actual process transport for close fixtures; this is a controlled protocol
/// provider, not the configured Pi SDK or a live model.
fn backend_peer(root: &std::path::Path) -> std::path::PathBuf {
    let path = root.join("close-fixture-peer.py");
    std::fs::write(&path, r#"#!/usr/bin/env python3
import json, os, pathlib, sys, time
root = pathlib.Path(__file__).parent
args = sys.argv[1:]
sid = args[args.index('--session-id') + 1]
def marker(name, value):
    if root.exists():
        tmp = root / (name + '.tmp')
        tmp.write_text(value)
        tmp.replace(root / name)
marker('pid-' + sid, str(os.getpid()))
marker('pid', str(os.getpid()))
marker('ready-' + sid, sid)
marker('ready', sid)
for line in sys.stdin:
    with (root / ('commands-' + sid)).open('a') as out: out.write(line)
    command = json.loads(line)
    kind = command['type']
    data = {}
    if kind == 'get_state':
        data = {'sessionId':sid, 'model':{'provider':'isolated','id':'model','name':'Controlled','reasoning':False}, 'thinkingLevel':'off'}
    elif kind == 'get_entries': data = {'entries':[]}
    elif kind == 'get_available_models': data = {'models':[{'provider':'isolated','id':'model','name':'Controlled','reasoning':False}]}
    elif kind == 'get_available_thinking_levels': data = {'levels':['off']}
    print(json.dumps({'type':'response','id':command['id'],'command':kind,'success':True,'data':data}), flush=True)
    if kind == 'prompt':
        print(json.dumps({'type':'agent_start'}), flush=True)
        if command.get('message') == 'fixture-expired-extension':
            print(json.dumps({'type':'extension_ui_request','id':'expired','method':'input','timeout':1}), flush=True)
        if command.get('message') == 'fixture-idle':
            print(json.dumps({'type':'agent_end','messages':[]}), flush=True)
            print(json.dumps({'type':'agent_settled'}), flush=True)
marker('stopping-' + sid, sid)
while root.exists() and not (root / ('release-stop-' + sid)).exists(): time.sleep(0.002)
marker('exited-' + sid, sid)
marker('exited', sid)
"#).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    path
}

/// Production startup, activated metadata and scoped owner/controller acquisition.
pub(super) fn backend_root_fixture<'a>(
    cx: &'a mut TestAppContext,
    root: &std::path::Path,
) -> (
    gpui_kit::Entity<AppView>,
    &'a mut gpui_kit::VisualTestContext,
) {
    use gpui_kit::AppContext as _;
    use minipi_backend::app::{AppServices, RuntimeDependencies, StartupConfig};
    init_themed_app(cx);
    let service = crate::files::WorkspaceService::new(root).unwrap();
    let mut metadata = crate::persistence::UiStateV3::default();
    super::register_test_service(&mut metadata, &service);
    let services = AppServices::from_config_with_runtime_dependencies(
        StartupConfig {
            metadata_path: root.join("backend-fixture.json"),
            session_root_override: Some(root.join("sessions")),
        },
        RuntimeDependencies::new(
            {
                let script = backend_peer(root);
                move || Box::new(crate::pi::runtime::RuntimeSupervisor::new(script.clone()))
            },
            std::sync::Arc::new(|_| {
                serde_json::from_value(serde_json::json!({
                    "models": [{"provider":"isolated", "id":"model", "name":"Controlled", "reasoning":false}],
                    "capabilities": [],
                    "default": {"model":{"provider":"isolated", "modelId":"model"}, "thinking":"off"}
                })).map_err(|error| error.to_string())
            }),
        ),
    );
    services.metadata_store.save(&metadata).unwrap();
    minipi_backend::app::activate_for_desktop(&services.metadata_store, &services.draft_store)
        .unwrap();
    let capture = std::rc::Rc::new(std::cell::RefCell::new(None));
    let result = capture.clone();
    let (_, visual) = cx.add_window_view(move |window, cx| {
        let view = cx.new(|cx| AppView::test_with_services(window, cx, services));
        *result.borrow_mut() = Some(view.clone());
        gpui_kit::component::Root::new(view, window, cx)
    });
    let view = capture.borrow_mut().take().unwrap();
    backend_wait(&view, visual, |view, _| {
        view.initial_workspace_ready()
            && view.session_ui.sessions.is_some()
            && view.file_ui.files_surface.is_some()
    });
    visual.update(|window, cx| register_window_close_handler(view.downgrade(), window, cx));
    (view, visual)
}

pub(super) fn backend_files_fixture(
    cx: &mut TestAppContext,
) -> (
    tempfile::TempDir,
    gpui_kit::Entity<AppView>,
    gpui_kit::Entity<crate::ui::files::FilesSurface>,
    WorkspaceFileId,
    WorkspaceFileId,
    &mut gpui_kit::VisualTestContext,
) {
    let directory = tempfile::tempdir().unwrap();
    std::fs::write(directory.path().join("alpha.rs"), "alpha\n").unwrap();
    std::fs::write(directory.path().join("beta.rs"), "beta\n").unwrap();
    let (view, visual) = backend_root_fixture(cx, directory.path());
    let surface = view.read_with(visual, |view, _| {
        view.file_ui.files_surface.clone().unwrap()
    });
    let alpha = WorkspaceFileId::new("alpha.rs").unwrap();
    let beta = WorkspaceFileId::new("beta.rs").unwrap();
    for file in [&alpha, &beta] {
        surface.update_in(visual, |surface, window, cx| {
            surface.open_file(file, window, cx)
        });
        backend_wait(&view, visual, |_, cx| {
            surface.read_with(cx, |surface, cx| surface.is_open(file, cx))
        });
        view.update_in(visual, |view, window, cx| {
            view.open_file_panel(&surface, file, window, cx)
        });
    }
    (directory, view, surface, alpha, beta, visual)
}

#[track_caller]
pub(super) fn backend_wait(
    view: &gpui_kit::Entity<AppView>,
    cx: &mut gpui_kit::VisualTestContext,
    ready: impl Fn(&AppView, &gpui_kit::App) -> bool,
) {
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        cx.run_until_parked();
        view.update_in(cx, |view, window, cx| view.poll_updates(window, cx));
        if view.read_with(cx, |view, cx| ready(view, cx)) {
            break;
        }
        assert!(
            Instant::now() < deadline,
            "production close fixture did not settle: {:?}",
            view.read_with(cx, |view, cx| (
                view.shutdown.close_flush.clone(),
                view.shutdown.session_shutdown.clone(),
                view.shutdown.finalization_deadline,
                view.shutdown.owner_admission.is_some(),
                view.shutdown.pending_native_close.is_some(),
                view.session_ui
                    .sessions
                    .as_ref()
                    .map(|controller| controller.borrow().readiness_diagnostic(cx)),
                view.shutdown
                    .product_closes
                    .iter()
                    .map(|target| (
                        target.id.clone(),
                        target.workspace.clone(),
                        target.resource,
                        target.binding.clone(),
                        target.intent.clone(),
                        target.intent.as_ref().and_then(|intent| target
                            .controller
                            .borrow()
                            .backend_close_status(intent))
                    ))
                    .collect::<Vec<_>>()
            ))
        );
        thread::yield_now();
    }
    // Pane activation is deferred by GPUI. Retiring the backend resource is
    // followed by a real toolkit frame and a later drain that adopts the
    // remaining active tab; no fixture writes the catalog selection.
    for _ in 0..3 {
        cx.update(|window, cx| window.simulate_next_frame(cx));
        cx.update(|window, cx| window.render_frame(cx));
        cx.run_until_parked();
        view.update_in(cx, |view, window, cx| view.poll_updates(window, cx));
    }
}

pub(super) fn backend_idle_session(
    view: &gpui_kit::Entity<AppView>,
    cx: &mut gpui_kit::VisualTestContext,
    _root: std::path::PathBuf,
    _name: &str,
) -> crate::domain::SessionId {
    // Registration, neutral snapshot ownership and the opening must travel
    // through the same production metadata path as the New Session action.
    view.update_in(cx, |view, window, cx| view.create_session(window, cx));
    let id = view.read_with(cx, |view, _| {
        view.session_ui.catalog.selected.clone().unwrap()
    });
    backend_wait(view, cx, |view, cx| {
        view.initial_workspace_ready()
            && view.session_resource(&id).is_some_and(|resource| {
                let resource = resource.read(cx);
                !resource.settings.catalog_loading && resource.settings.operation.is_none()
            })
    });
    id
}

pub(super) fn backend_start_session(
    view: &gpui_kit::Entity<AppView>,
    cx: &mut gpui_kit::VisualTestContext,
    id: &crate::domain::SessionId,
    idle: bool,
) {
    let result = view.update(cx, |view, cx| {
        view.session_ui
            .sessions
            .as_ref()
            .unwrap()
            .borrow_mut()
            .submit_prompt(
                id,
                if idle {
                    "fixture-idle"
                } else {
                    "fixture-active"
                },
                cx,
            )
    });
    assert!(
        matches!(
            result,
            Ok(_) | Err(crate::ui::sessions::controller::CommandFeedback::Deferred)
        ),
        "{result:?}"
    );
    backend_wait(view, cx, |view, cx| {
        view.session_resource(id).is_some_and(|resource| {
            let resource = resource.read(cx);
            resource.runtime_generation() == Some(1)
                && !resource.settings.catalog_loading
                && resource.settings.operation.is_none()
                && if idle {
                    matches!(resource.runtime_state(), RuntimeState::Idle)
                } else {
                    matches!(
                        resource.conversation().phase,
                        crate::domain::ConversationPhase::Streaming
                    )
                }
        })
    });
}

fn backend_flush_fixture(
    cx: &mut TestAppContext,
    metadata_path: std::path::PathBuf,
) -> (
    gpui_kit::Entity<AppView>,
    crate::persistence::UiMetadataStore,
    &mut gpui_kit::VisualTestContext,
) {
    let (view, visual) = backend_root_fixture(cx, metadata_path.parent().unwrap());
    let store = crate::persistence::UiMetadataStore::new(metadata_path);
    view.update_in(visual, |view, window, cx| {
        // Keep the actual adopted preference writer and generation. Only the
        // legacy snapshot output/debounce is controlled by this close fixture.
        view.saved.persistence = Some(crate::persistence::PersistenceCoordinator::with_debounce(
            store.clone(),
            Duration::from_secs(30),
        ));
        view.select_theme_preset(ThemePreset::Amber, window, cx);
    });
    (view, store, visual)
}

fn backend_approve_close(
    view: &gpui_kit::Entity<AppView>,
    cx: &mut gpui_kit::VisualTestContext,
    id: &crate::domain::SessionId,
) {
    use crate::ui::sessions::controller::CloseDecisionStatus;
    let controller = view.read_with(cx, |view, _| view.session_ui.sessions.clone().unwrap());
    let key = controller.borrow().backend_close_key(id).unwrap();
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        backend_wait(view, cx, |_, _| true);
        let status = controller.borrow().backend_close_status(&key).unwrap();
        match status {
            CloseDecisionStatus::Admitted => break,
            CloseDecisionStatus::Prepared { .. } | CloseDecisionStatus::Refused(_) => {
                // Each captured preparation and known pre-effect refusal gets
                // its own explicit pointer approval. Never replay Busy blindly.
                cx.update(|window, cx| window.click("ok", cx));
            }
            CloseDecisionStatus::Unknown(error) => panic!("unknown close outcome: {error}"),
            _ => {}
        }
        assert!(
            Instant::now() < deadline,
            "original close was not admitted: {status:?}"
        );
        thread::yield_now();
    }
}

#[gpui_kit::test]
fn dock_dormant_session_close_control_releases_resource_and_panel(cx: &mut TestAppContext) {
    let (directory, view, _surface, _alpha, _beta, cx) = backend_files_fixture(cx);
    let id = backend_idle_session(&view, cx, directory.path().to_path_buf(), "dock-dormant");
    view.update_in(cx, |view, window, cx| {
        view.bind_session_panel(&id, window, cx)
    });
    let (panel, resource) = view.read_with(cx, |view, _| {
        let controller = view.session_ui.sessions.as_ref().unwrap().borrow();
        (
            controller.panel(&id).unwrap().clone(),
            view.session_resource(&id).unwrap(),
        )
    });
    let close_id = ("workspace-tab-close", panel.entity_id());
    let panel_weak = panel.downgrade();
    let resource_weak = resource.downgrade();
    drop(panel);
    drop(resource);
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.click(close_id, cx);
    });
    cx.run_until_parked();
    view.update_in(cx, |view, window, cx| view.poll_updates(window, cx));
    cx.update(|window, cx| window.render_frame(cx));
    cx.run_until_parked();
    backend_wait(&view, cx, |view, _| {
        !view
            .session_ui
            .sessions
            .as_ref()
            .unwrap()
            .borrow()
            .is_open(&id)
    });
    view.read_with(cx, |view, _| {
        assert!(
            !view
                .session_ui
                .sessions
                .as_ref()
                .unwrap()
                .borrow()
                .is_open(&id)
        );
        assert!(
            !view
                .workspace
                .workspace_dock
                .as_ref()
                .unwrap()
                .is_registered(&crate::domain::workspace::WorkspaceTabKey::session(id))
        );
    });
    assert!(panel_weak.upgrade().is_none());
    assert!(resource_weak.upgrade().is_none());
}

#[gpui_kit::test]
fn dock_session_close_adopts_remaining_tab_without_stealing_file_selection(
    cx: &mut TestAppContext,
) {
    let (directory, view, surface, _alpha, beta, cx) = backend_files_fixture(cx);
    let a = backend_idle_session(&view, cx, directory.path().to_path_buf(), "remaining-a");
    let b = backend_idle_session(&view, cx, directory.path().to_path_buf(), "selected-b");
    view.update_in(cx, |view, window, cx| {
        view.bind_session_panel(&a, window, cx);
        view.select_session(b.clone(), window, cx);
    });
    cx.run_until_parked();
    let close_b = view.read_with(cx, |view, _| {
        let controller = view.session_ui.sessions.as_ref().unwrap().borrow();
        (
            "workspace-tab-close",
            controller.panel(&b).unwrap().entity_id(),
        )
    });
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.click(close_b, cx);
    });
    cx.run_until_parked();
    view.update_in(cx, |view, window, cx| view.poll_updates(window, cx));
    cx.run_until_parked();
    view.update_in(cx, |view, window, cx| view.poll_updates(window, cx));
    backend_wait(&view, cx, |view, _| {
        !view
            .session_ui
            .sessions
            .as_ref()
            .unwrap()
            .borrow()
            .is_open(&b)
    });
    view.read_with(cx, |view, cx| {
        assert_eq!(
            view.session_ui
                .sessions
                .as_ref()
                .unwrap()
                .borrow()
                .open_count(),
            1
        );
        assert_eq!(view.session_ui.catalog.selected, Some(a.clone()));
        assert!(view.session_resource(&a).unwrap().read(cx).is_active());
    });
    view.update_in(cx, |view, window, cx| {
        view.open_file_panel(&surface, &beta, window, cx)
    });
    cx.run_until_parked();
    let close_a = view.read_with(cx, |view, _| {
        let controller = view.session_ui.sessions.as_ref().unwrap().borrow();
        (
            "workspace-tab-close",
            controller.panel(&a).unwrap().entity_id(),
        )
    });
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.click(close_a, cx);
    });
    cx.run_until_parked();
    view.update_in(cx, |view, window, cx| view.poll_updates(window, cx));
    cx.update(|window, cx| window.render_frame(cx));
    backend_wait(&view, cx, |view, _| {
        !view
            .session_ui
            .sessions
            .as_ref()
            .unwrap()
            .borrow()
            .is_open(&a)
    });
    view.read_with(cx, |view, _| {
        assert_eq!(
            view.session_ui
                .sessions
                .as_ref()
                .unwrap()
                .borrow()
                .open_count(),
            0
        );
        assert!(view.session_ui.catalog.selected.is_none());
    });
    assert_eq!(
        surface.read_with(cx, |surface, _| surface.active_file().cloned()),
        Some(beta)
    );
    cx.update(|window, _| assert!(window.find("file-editor-viewport").visible()));
}

#[cfg(unix)]
#[gpui_kit::test]
fn dock_active_session_controls_cancel_then_stop_wait_for_ack(cx: &mut TestAppContext) {
    let (directory, view, _surface, _alpha, _beta, cx) = backend_files_fixture(cx);
    let root = directory.path();
    let id = backend_idle_session(&view, cx, root.to_path_buf(), "dock-active");
    backend_start_session(&view, cx, &id, false);
    let resource_weak = view.read_with(cx, |view, _| {
        view.session_resource(&id).unwrap().downgrade()
    });
    view.update_in(cx, |view, window, cx| {
        view.bind_session_panel(&id, window, cx)
    });
    let panel = view.read_with(cx, |view, _| {
        view.session_ui
            .sessions
            .as_ref()
            .unwrap()
            .borrow()
            .panel(&id)
            .unwrap()
            .clone()
    });
    let close_id = ("workspace-tab-close", panel.entity_id());
    let weak = panel.downgrade();
    drop(panel);
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.click(close_id, cx);
    });
    cx.run_until_parked();
    backend_wait(&view, cx, |view, _| {
        view.shutdown.product_close_decision.as_ref() == Some(&id)
    });
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.click("cancel", cx);
    });
    cx.run_until_parked();
    backend_wait(&view, cx, |view, _| {
        view.shutdown.product_close_decision.is_none()
            && view
                .session_ui
                .sessions
                .as_ref()
                .unwrap()
                .borrow()
                .backend_close_key(&id)
                .is_none()
    });
    assert!(view.read_with(cx, |view, _| {
        view.session_ui
            .sessions
            .as_ref()
            .unwrap()
            .borrow()
            .is_open(&id)
    }));
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.click(close_id, cx);
    });
    backend_approve_close(&view, cx, &id);
    assert!(view.read_with(cx, |view, _| {
        view.session_ui
            .sessions
            .as_ref()
            .unwrap()
            .borrow()
            .is_open(&id)
    }));
    assert!(weak.upgrade().is_some());
    assert!(matches!(
        resource_weak
            .upgrade()
            .unwrap()
            .read_with(cx, |resource, _| resource.close_phase()),
        ClosePhase::Stopping { generation: 1, .. }
    ));
    std::fs::write(root.join(format!("release-stop-{}", id.0)), "release").unwrap();
    wait_for_file(&root.join("exited"));
    let deadline = Instant::now() + Duration::from_secs(5);
    while view.read_with(cx, |view, _| {
        view.session_ui
            .sessions
            .as_ref()
            .unwrap()
            .borrow()
            .is_open(&id)
    }) {
        assert!(
            Instant::now() < deadline,
            "tab stop acknowledgement was not drained"
        );
        view.update_in(cx, |view, window, cx| view.poll_updates(window, cx));
        thread::yield_now();
    }
    cx.run_until_parked();
    cx.update(|window, cx| window.render_frame(cx));
    assert!(weak.upgrade().is_none());
    assert!(resource_weak.upgrade().is_none());
}

#[gpui_kit::test]
fn dock_file_close_control_cancel_then_discard_releases_only_target(cx: &mut TestAppContext) {
    let (_directory, view, surface, alpha, beta, cx) = close_fixture(cx);
    let panel = surface.read_with(cx, |surface, _| surface.panel(&alpha).unwrap());
    let weak = panel.downgrade();
    let close_id = ("workspace-tab-close", panel.entity_id());
    drop(panel);
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.click(close_id, cx);
    });
    cx.run_until_parked();
    assert!(!view.read_with(cx, |view, _| view.file_ui.file_close_requested));
    assert!(surface.read_with(cx, |surface, cx| surface.is_open(&alpha, cx)));
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.click("file-close-cancel", cx);
    });
    cx.run_until_parked();
    assert!(surface.read_with(cx, |surface, cx| surface.is_open(&alpha, cx)));
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.click(close_id, cx);
        window.render_frame(cx);
        window.click("file-close-discard", cx);
    });
    cx.run_until_parked();
    assert!(!surface.read_with(cx, |surface, cx| surface.is_open(&alpha, cx)));
    assert!(surface.read_with(cx, |surface, cx| surface.is_open(&beta, cx)));
    assert!(weak.upgrade().is_none());
    view.read_with(cx, |view, _| {
        let dock = view.workspace.workspace_dock.as_ref().unwrap();
        assert!(!dock.is_registered(&crate::domain::workspace::WorkspaceTabKey::file(alpha)));
        assert!(dock.is_registered(&crate::domain::workspace::WorkspaceTabKey::file(beta)));
    });
}

#[gpui_kit::test]
fn dock_file_close_control_save_retains_tab_until_write_completes(cx: &mut TestAppContext) {
    let (directory, view, surface, alpha, _beta, cx) = close_fixture(cx);
    let panel = surface.read_with(cx, |surface, _| surface.panel(&alpha).unwrap());
    let close_id = ("workspace-tab-close", panel.entity_id());
    let weak = panel.downgrade();
    drop(panel);
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.click(close_id, cx);
    });
    cx.run_until_parked();
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.click("file-close-save", cx);
    });
    assert!(surface.read_with(cx, |surface, cx| surface.is_open(&alpha, cx)));
    assert!(weak.upgrade().is_some());
    surface.update_in(cx, |surface, window, cx| {
        surface.complete_manual_io(window, cx)
    });
    cx.run_until_parked();
    cx.update(|window, cx| window.render_frame(cx));
    assert!(!surface.read_with(cx, |surface, cx| surface.is_open(&alpha, cx)));
    assert!(weak.upgrade().is_none());
    assert_eq!(
        std::fs::read_to_string(directory.path().join("alpha.rs")).unwrap(),
        "changed alpha\n"
    );
    view.read_with(cx, |view, _| {
        assert!(
            !view
                .workspace
                .workspace_dock
                .as_ref()
                .unwrap()
                .is_registered(&crate::domain::workspace::WorkspaceTabKey::file(alpha))
        )
    });
}

#[gpui_kit::test]
fn dock_clean_inactive_file_close_control_preserves_selected_tab(cx: &mut TestAppContext) {
    let (_directory, view, surface, alpha, beta, cx) = close_fixture(cx);
    surface.update_in(cx, |surface, window, cx| {
        surface.save_for_test(&alpha, window, cx);
        surface.complete_manual_io(window, cx);
    });
    cx.run_until_parked();
    view.update_in(cx, |view, window, cx| {
        view.open_file_panel(&surface, &beta, window, cx)
    });
    let panel = surface.read_with(cx, |surface, _| surface.panel(&alpha).unwrap());
    let close_id = ("workspace-tab-close", panel.entity_id());
    drop(panel);
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.click(close_id, cx);
    });
    cx.run_until_parked();
    cx.update(|window, cx| window.render_frame(cx));
    assert!(!surface.read_with(cx, |surface, cx| surface.is_open(&alpha, cx)));
    assert_eq!(
        surface.read_with(cx, |surface, _| surface.active_file().cloned()),
        Some(beta)
    );
    cx.update(|window, _| assert!(window.try_find("file-decision").is_none()));
    view.read_with(cx, |view, cx| {
        let live = view.workspace.workspace_dock.as_ref().unwrap().dump(cx);
        let id = view.saved.metadata.active_workspace.as_ref().unwrap();
        assert_eq!(view.saved.metadata.snapshots[id].dock, live);
    });
}

#[gpui_kit::test]
fn native_close_waits_for_startup_metadata_before_deciding(cx: &mut TestAppContext) {
    init_themed_app(cx);
    let (view, cx) = cx.add_window_view(crate::ui::test_support::app::new_isolated_app);
    arm_pending_startup(&view, cx);
    cx.update(|window, cx| {
        register_window_close_handler(view.downgrade(), window, cx);
    });

    assert!(!cx.simulate_close());
    view.read_with(cx, |view, _| {
        assert!(view.file_ui.file_close_requested);
        assert!(view.file_ui.closing_file_id.is_none());
        assert!(!view.shutdown.window_remove_scheduled);
    });
}

#[gpui_kit::test]
fn file_cancel_does_not_enter_session_shutdown(cx: &mut TestAppContext) {
    let (directory, view, surface, alpha, _beta, cx) = close_fixture(cx);
    let id = open_idle_session(&view, cx, directory.path().to_path_buf(), "keep-open");
    assert!(!cx.simulate_close());
    surface.update_in(cx, |surface, window, cx| {
        assert_eq!(
            surface.resolve_close(&alpha, CloseDecision::Cancel, window, cx),
            CloseRequest::Cancelled
        );
    });
    cx.run_until_parked();
    view.read_with(cx, |view, _| {
        assert!(!view.is_closing());
        assert_eq!(view.shutdown.session_shutdown, SessionShutdown::Idle);
        assert!(
            view.session_ui
                .sessions
                .as_ref()
                .unwrap()
                .borrow()
                .is_open(&id)
        );
    });
}

#[gpui_kit::test]
fn controller_only_session_is_included_before_native_persistence(cx: &mut TestAppContext) {
    let directory = tempfile::tempdir().unwrap();
    let (view, _store, cx) = backend_flush_fixture(cx, directory.path().join("ui-state.json"));
    let id = backend_idle_session(&view, cx, directory.path().to_path_buf(), "controller-only");
    backend_start_session(&view, cx, &id, false);
    view.update_in(cx, |view, _, _| {
        view.session_ui.catalog.sessions.remove(&id);
        view.session_ui
            .catalog
            .active_order
            .retain(|item| item != &id);
        view.session_ui.catalog.selected = None;
    });
    assert!(!cx.simulate_close());
    view.read_with(cx, |view, _| {
            assert!(view.session_ui.sessions.as_ref().unwrap().borrow().is_open(&id));
            assert!(matches!(&view.shutdown.session_shutdown, SessionShutdown::Stopping { decision: Some(pending), .. } if pending == &id));
            assert!(matches!(view.shutdown.close_flush, CloseFlush::Idle));
            assert!(view.saved.persistence.is_some());
            assert!(!view.shutdown.window_remove_scheduled);
            assert!(!view.shutdown.closing_sessions.is_empty());
        });
}

#[cfg(unix)]
#[gpui_kit::test]
fn controller_only_child_is_reaped_before_final_persistence(cx: &mut TestAppContext) {
    let directory = tempfile::tempdir().unwrap();
    let root = directory.path();
    let (view, store, cx) = backend_flush_fixture(cx, root.join("ui-state.json"));
    let id = backend_idle_session(&view, cx, root.to_path_buf(), "controller-only-child");
    backend_start_session(&view, cx, &id, false);
    let pid: i32 = std::fs::read_to_string(root.join("pid"))
        .unwrap()
        .parse()
        .unwrap();
    view.update_in(cx, |view, _, _| {
        view.session_ui.catalog.sessions.remove(&id);
        view.session_ui
            .catalog
            .active_order
            .retain(|candidate| candidate != &id);
        view.session_ui.catalog.selected = None;
        assert!(!view.shutdown.closing_sessions.contains(&id));
    });
    assert!(!cx.simulate_close());
    view.read_with(cx, |view, _| {
            assert!(matches!(&view.shutdown.session_shutdown, SessionShutdown::Stopping { decision: Some(pending), .. } if pending == &id));
            assert!(matches!(view.shutdown.close_flush, CloseFlush::Idle));
            assert!(view.saved.persistence.is_some());
            assert!(!view.shutdown.window_remove_scheduled);
        });
    backend_approve_close(&view, cx, &id);
    view.read_with(cx, |view, _| {
        assert!(
            view.session_ui
                .sessions
                .as_ref()
                .unwrap()
                .borrow()
                .is_open(&id)
        );
        assert!(matches!(view.shutdown.close_flush, CloseFlush::Idle));
        assert!(view.saved.persistence.is_some());
    });
    // The marker comes from the child after stdin closes. Only the
    // controller's matching stop outcome may then advance the shell.
    std::fs::write(root.join(format!("release-stop-{}", id.0)), "release").unwrap();
    wait_for_file(&root.join("exited"));
    let deadline = Instant::now() + Duration::from_secs(5);
    while view.read_with(cx, |view, _| view.saved.persistence.is_some()) {
        assert!(
            Instant::now() < deadline,
            "stop acknowledgement did not reach AppView"
        );
        view.update_in(cx, |view, window, cx| {
            view.poll_updates(window, cx);
        });
        thread::yield_now();
    }
    assert_eq!(
        unsafe { libc::kill(pid, 0) },
        -1,
        "child must be reaped before final flush"
    );
    cx.run_until_parked();
    super::persistence::wait_native_removal(&view, cx);
    view.read_with(cx, |view, _| {
        assert!(
            !view
                .session_ui
                .sessions
                .as_ref()
                .unwrap()
                .borrow()
                .is_open(&id)
        );
        assert!(matches!(
            view.shutdown.close_flush,
            CloseFlush::Settled(CloseFlushOutcome::Persisted { .. })
        ));
        assert!(view.shutdown.window_remove_scheduled);
    });
    assert!(store.path().exists());
}

#[gpui_kit::test]
fn native_close_waits_for_generation_ack_before_persistence(cx: &mut TestAppContext) {
    let directory = tempfile::tempdir().unwrap();
    let (view, _store, cx) = backend_flush_fixture(cx, directory.path().join("ui-state.json"));
    let id = backend_idle_session(&view, cx, directory.path().to_path_buf(), "attached-idle");
    let resource = view.read_with(cx, |view, _| view.session_resource(&id).unwrap());
    backend_start_session(&view, cx, &id, true);
    assert_eq!(
        resource.read_with(cx, |resource, _| resource.runtime_generation()),
        Some(1)
    );

    assert!(!cx.simulate_close());
    view.read_with(cx, |view, _| {
        assert!(
            view.session_ui
                .sessions
                .as_ref()
                .unwrap()
                .borrow()
                .is_open(&id)
        );
        assert!(matches!(
            view.shutdown.session_shutdown,
            SessionShutdown::Stopping { .. }
        ));
        assert!(matches!(view.shutdown.close_flush, CloseFlush::Idle));
        assert!(
            view.saved.persistence.is_some(),
            "finalization cannot start before the matching stop acknowledgement"
        );
    });
    // The original synthetic lease/NotRunning setup is retained in the failed
    // predecessor source receipt. The production fixture has a real generation:
    // its executable peer withholds process exit, so no matching reap exists.
    // No local presentation lease can authorize native persistence.
    cx.run_until_parked();
    view.read_with(cx, |view, _| {
        assert!(
            view.session_ui
                .sessions
                .as_ref()
                .unwrap()
                .borrow()
                .is_open(&id)
        );
        assert!(matches!(view.shutdown.close_flush, CloseFlush::Idle));
        assert!(view.saved.persistence.is_some());
    });
}

#[gpui_kit::test]
fn native_session_close_cancel_keeps_active_resource_and_unfreezes_settings(
    cx: &mut TestAppContext,
) {
    let directory = tempfile::tempdir().unwrap();
    let (view, _store, cx) = backend_flush_fixture(cx, directory.path().join("ui-state.json"));
    let id = backend_idle_session(&view, cx, directory.path().to_path_buf(), "native-cancel");
    let resource = view.read_with(cx, |view, _| view.session_resource(&id).unwrap());
    backend_start_session(&view, cx, &id, false);
    assert!(!cx.simulate_close());
    backend_wait(&view, cx, |view, _| {
        matches!(
            &view.shutdown.session_shutdown,
            SessionShutdown::Stopping { decision: Some(pending), .. } if pending == &id
        )
    });
    view.read_with(cx, |view, _| {
            assert!(matches!(&view.shutdown.session_shutdown, SessionShutdown::Stopping { decision: Some(pending), .. } if pending == &id));
            assert!(matches!(view.shutdown.close_flush, CloseFlush::Idle));
        });
    cx.update(|window, cx| window.click("cancel", cx));
    backend_wait(&view, cx, |view, _| !view.is_closing());
    view.update_in(cx, |view, window, cx| {
        assert!(!view.is_closing());
        view.select_theme_preset(ThemePreset::Green, window, cx);
    });
    view.read_with(cx, |view, _| {
        assert_eq!(view.saved.metadata.theme_preset, ThemePreset::Green);
        assert!(
            view.session_ui
                .sessions
                .as_ref()
                .unwrap()
                .borrow()
                .is_open(&id)
        );
        assert_eq!(
            resource.read_with(cx, |resource, _| resource.runtime_state().clone()),
            RuntimeState::Running
        );
        assert!(matches!(view.shutdown.close_flush, CloseFlush::Idle));
    });
}

#[gpui_kit::test]
fn confirmed_a_cancelled_b_leaves_c_untouched(cx: &mut TestAppContext) {
    let directory = tempfile::tempdir().unwrap();
    let (view, _store, cx) = backend_flush_fixture(cx, directory.path().join("ui-state.json"));
    let a = backend_idle_session(&view, cx, directory.path().to_path_buf(), "a");
    let b = backend_idle_session(&view, cx, directory.path().to_path_buf(), "b");
    let c = backend_idle_session(&view, cx, directory.path().to_path_buf(), "c");
    for id in [&a, &b, &c] {
        backend_start_session(&view, cx, id, false);
    }
    assert!(!cx.simulate_close());
    view.read_with(cx, |view, _| {
            assert!(matches!(&view.shutdown.session_shutdown, SessionShutdown::Stopping { decision: Some(id), .. } if id == &a));
        });
    backend_approve_close(&view, cx, &a);
    std::fs::write(
        directory.path().join(format!("release-stop-{}", a.0)),
        "release",
    )
    .unwrap();
    backend_wait(&view, cx, |view, _| {
        matches!(&view.shutdown.session_shutdown,
        SessionShutdown::Stopping { decision: Some(id), .. } if id == &b)
            && !view
                .session_ui
                .sessions
                .as_ref()
                .unwrap()
                .borrow()
                .is_open(&a)
    });
    view.read_with(cx, |view, _| {
            assert!(matches!(&view.shutdown.session_shutdown, SessionShutdown::Stopping { decision: Some(id), .. } if id == &b));
        });
    cx.update(|window, cx| window.click("cancel", cx));
    backend_wait(&view, cx, |view, _| !view.is_closing());
    view.read_with(cx, |view, _| {
        assert!(!view.is_closing());
        assert!(matches!(view.shutdown.close_flush, CloseFlush::Idle));
        let controller = view.session_ui.sessions.as_ref().unwrap().borrow();
        assert!(!controller.is_open(&a));
        assert!(controller.is_open(&b) && controller.is_open(&c));
        assert!(matches!(
            view.session_resource(&c)
                .unwrap()
                .read_with(cx, |resource, _| resource.close_phase()),
            crate::ui::sessions::resource::ClosePhase::Open
        ));
    });
    view.update_in(cx, |view, window, cx| view.poll_updates(window, cx));
    cx.run_until_parked();
    view.read_with(cx, |view, _| {
        assert!(!view.is_closing());
        let controller = view.session_ui.sessions.as_ref().unwrap().borrow();
        assert!(controller.is_open(&b) && controller.is_open(&c));
        for id in [&b, &c] {
            assert_eq!(
                view.session_resource(id)
                    .unwrap()
                    .read_with(cx, |resource, _| resource.close_phase()),
                ClosePhase::Open
            );
        }
        assert!(
            !view.shutdown.closing_sessions.contains(&b)
                && !view.shutdown.closing_sessions.contains(&c)
        );
        assert!(matches!(view.shutdown.close_flush, CloseFlush::Idle));
        assert!(view.saved.persistence.is_some());
        assert!(!view.shutdown.window_remove_scheduled);
    });
}

#[gpui_kit::test]
fn native_cancel_preserves_files_surface_and_leaves_c_untouched(cx: &mut TestAppContext) {
    let (directory, view, surface, alpha, beta, cx) = backend_files_fixture(cx);
    let root = view.read_with(cx, |view, _| view.workspace.workspace_root.clone().unwrap());
    let a = backend_idle_session(&view, cx, root.clone(), "n-a");
    let b = backend_idle_session(&view, cx, root.clone(), "n-b");
    let c = backend_idle_session(&view, cx, root, "n-c");
    for id in [&a, &b, &c] {
        backend_start_session(&view, cx, id, false);
    }
    for file in [&alpha, &beta] {
        surface.update_in(cx, |surface, window, cx| {
            surface.edit_for_test(file, "changed ", window, cx)
        });
    }

    assert!(!cx.simulate_close());
    // Resolve every dirty-file decision first. Session decisions come next,
    // but the FilesSurface is deliberately not torn down yet.
    surface.update_in(cx, |surface, window, cx| {
        assert_eq!(
            surface.resolve_close(&alpha, CloseDecision::Save, window, cx),
            CloseRequest::Deferred
        );
    });
    backend_wait(&view, cx, |view, _| {
        view.file_ui.closing_file_id.as_ref() == Some(&beta)
    });
    cx.run_until_parked();
    surface.update_in(cx, |surface, window, cx| {
        assert_eq!(
            surface.resolve_close(&beta, CloseDecision::Discard, window, cx),
            CloseRequest::Ready
        );
    });
    cx.run_until_parked();
    backend_wait(&view, cx, |view, _| {
        matches!(&view.shutdown.session_shutdown,
        SessionShutdown::Stopping { decision: Some(id), .. } if id == &a)
    });
    view.read_with(cx, |view, _| {
            assert!(
                matches!(&view.shutdown.session_shutdown, SessionShutdown::Stopping { decision: Some(id), .. } if id == &a),
                "the first active session decision must be raised before any teardown"
            );
            assert!(view.file_ui.files_surface.is_some());
        });

    // Approve exactly A, then await its real matching process reap.
    backend_approve_close(&view, cx, &a);
    std::fs::write(
        directory.path().join(format!("release-stop-{}", a.0)),
        "release",
    )
    .unwrap();
    backend_wait(&view, cx, |view, _| {
        matches!(&view.shutdown.session_shutdown,
        SessionShutdown::Stopping { decision: Some(id), .. } if id == &b)
            && !view
                .session_ui
                .sessions
                .as_ref()
                .unwrap()
                .borrow()
                .is_open(&a)
    });
    view.read_with(cx, |view, _| {
            assert!(matches!(&view.shutdown.session_shutdown, SessionShutdown::Stopping { decision: Some(id), .. } if id == &b));
        });
    // B cancels: the whole native close is withdrawn and C is untouched.
    cx.update(|window, cx| window.click("cancel", cx));
    backend_wait(&view, cx, |view, _| !view.is_closing());
    view.read_with(cx, |view, _| {
        assert!(!view.is_closing());
        assert!(matches!(view.shutdown.close_flush, CloseFlush::Idle));
        let controller = view.session_ui.sessions.as_ref().unwrap().borrow();
        assert!(!controller.is_open(&a));
        assert!(controller.is_open(&b) && controller.is_open(&c));
    });
    // The workspace is still alive and usable after the canceled close:
    // its retained surface reopened a file instead of being torn down.
    assert_eq!(
        view.read_with(cx, |view, _| view
            .file_ui
            .files_surface
            .as_ref()
            .unwrap()
            .entity_id()),
        surface.entity_id()
    );
    surface.update_in(cx, |surface, window, cx| {
        surface.open_file(&alpha, window, cx);
    });
    cx.run_until_parked();
    backend_wait(&view, cx, |_, cx| {
        surface.read_with(cx, |surface, cx| surface.is_open(&alpha, cx))
    });
    assert!(view.read_with(cx, |view, _| view.file_ui.files_surface.is_some()));
    assert!(surface.read_with(cx, |surface, cx| surface.is_open(&alpha, cx)));
    // The retained surface must still support a fresh edit and tree traversal.
    surface.update_in(cx, |surface, window, cx| {
        surface.edit_for_test(&alpha, "after cancel ", window, cx);
        surface.open_file(&beta, window, cx);
    });
    backend_wait(&view, cx, |_, cx| {
        surface.read_with(cx, |surface, cx| surface.is_open(&beta, cx))
    });
    surface.update_in(cx, |surface, window, cx| {
        surface.edit_for_test(&beta, "still editable ", window, cx)
    });
    cx.run_until_parked();
    assert!(surface.read_with(cx, |surface, cx| surface.is_open(&beta, cx)));
    assert!(surface.read_with(cx, |surface, cx| {
        surface.files_needing_decision(cx).contains(&beta)
    }));
    view.read_with(cx, |view, _| {
        assert_eq!(
            view.file_ui.files_surface.as_ref().unwrap().entity_id(),
            surface.entity_id()
        );
        assert!(!view.shutdown.window_remove_scheduled);
        assert!(matches!(view.shutdown.close_flush, CloseFlush::Idle));
    });
}

#[cfg(unix)]
#[gpui_kit::test]
fn native_file_decisions_and_two_live_pi_children_cancel_without_teardown(cx: &mut TestAppContext) {
    let (directory, view, surface, alpha, beta, cx) = backend_files_fixture(cx);
    let root = directory.path();
    std::fs::create_dir(root.join("src")).unwrap();
    std::fs::write(root.join("src/after.rs"), "after\n").unwrap();
    let store = crate::persistence::UiMetadataStore::new(root.join("close-ui-state.json"));
    view.update(cx, |view, _| {
        view.saved.persistence = Some(crate::persistence::PersistenceCoordinator::with_debounce(
            store.clone(),
            Duration::from_secs(30),
        ))
    });
    let a = backend_idle_session(&view, cx, root.to_path_buf(), "a");
    let b = backend_idle_session(&view, cx, root.to_path_buf(), "b");
    let c = backend_idle_session(&view, cx, root.to_path_buf(), "c");
    backend_start_session(&view, cx, &a, false);
    backend_start_session(&view, cx, &b, false);
    let a_pid: i32 = std::fs::read_to_string(root.join(format!("pid-{}", a.0)))
        .unwrap()
        .parse()
        .unwrap();
    let b_pid: i32 = std::fs::read_to_string(root.join(format!("pid-{}", b.0)))
        .unwrap()
        .parse()
        .unwrap();
    assert_ne!(a_pid, b_pid);
    backend_start_session(&view, cx, &c, false);
    for file in [&alpha, &beta] {
        surface.update_in(cx, |surface, window, cx| {
            surface.edit_for_test(file, "changed ", window, cx)
        });
    }

    assert!(!cx.simulate_close());
    assert_eq!(
        view.read_with(cx, |view, _| view.file_ui.closing_file_id.clone()),
        Some(alpha.clone())
    );
    assert_eq!(
        surface.update_in(cx, |surface, window, cx| surface.resolve_close(
            &alpha,
            CloseDecision::Save,
            window,
            cx
        )),
        CloseRequest::Deferred
    );
    backend_wait(&view, cx, |view, _| {
        view.file_ui.closing_file_id.as_ref() == Some(&beta)
    });
    cx.run_until_parked();
    assert_eq!(
        view.read_with(cx, |view, _| view.file_ui.closing_file_id.clone()),
        Some(beta.clone())
    );
    assert_eq!(
        surface.update_in(cx, |surface, window, cx| surface.resolve_close(
            &beta,
            CloseDecision::Discard,
            window,
            cx
        )),
        CloseRequest::Ready
    );
    cx.run_until_parked();
    view.read_with(cx, |view, _| {
            assert!(matches!(&view.shutdown.session_shutdown, SessionShutdown::Stopping { decision: Some(id), .. } if id == &a));
            assert_eq!(view.file_ui.files_surface.as_ref().unwrap().entity_id(), surface.entity_id());
            assert!(view.saved.persistence.is_some());
        });
    backend_approve_close(&view, cx, &a);
    backend_wait(&view, cx, |view, _| {
        matches!(&view.shutdown.session_shutdown,
        SessionShutdown::Stopping { decision: Some(id), .. } if id == &b)
    });
    view.read_with(cx, |view, _| {
            assert!(matches!(&view.shutdown.session_shutdown, SessionShutdown::Stopping { decision: Some(id), .. } if id == &b));
            assert!(view.session_ui.sessions.as_ref().unwrap().borrow().is_open(&a));
        });
    cx.update(|window, cx| window.click("cancel", cx));
    std::fs::write(root.join(format!("release-stop-{}", a.0)), "release").unwrap();
    wait_for_file(&root.join(format!("exited-{}", a.0)));
    let deadline = Instant::now() + Duration::from_secs(5);
    while view.read_with(cx, |view, _| {
        view.session_ui
            .sessions
            .as_ref()
            .unwrap()
            .borrow()
            .is_open(&a)
    }) {
        assert!(
            Instant::now() < deadline,
            "A's stop acknowledgement was not drained"
        );
        view.update_in(cx, |view, window, cx| view.poll_updates(window, cx));
        thread::yield_now();
    }
    backend_wait(&view, cx, |view, _| !view.is_closing());
    cx.run_until_parked();
    view.update_in(cx, |view, window, cx| view.poll_updates(window, cx));
    assert_eq!(unsafe { libc::kill(a_pid, 0) }, -1, "A must be reaped");
    assert_eq!(unsafe { libc::kill(b_pid, 0) }, 0, "B must remain alive");
    assert!(!root.join(format!("exited-{}", b.0)).exists());
    assert!(!root.join("exited-b").exists());
    view.read_with(cx, |view, _| {
        let controller = view.session_ui.sessions.as_ref().unwrap().borrow();
        assert!(!controller.is_open(&a));
        assert!(controller.is_open(&b) && controller.is_open(&c));
        for id in [&b, &c] {
            assert_eq!(
                view.session_resource(id)
                    .unwrap()
                    .read_with(cx, |resource, _| resource.close_phase()),
                ClosePhase::Open
            );
            assert!(!view.shutdown.closing_sessions.contains(id));
        }
        assert!(!view.is_closing());
        assert_eq!(
            view.file_ui.files_surface.as_ref().unwrap().entity_id(),
            surface.entity_id()
        );
        assert!(view.saved.persistence.is_some());
        assert!(matches!(view.shutdown.close_flush, CloseFlush::Idle));
        assert!(!view.shutdown.window_remove_scheduled);
    });
    assert!(
        !store.path().exists(),
        "Cancel must not schedule a final snapshot"
    );
    view.update_in(cx, |view, window, cx| {
        view.select_theme_preset(ThemePreset::Green, window, cx)
    });
    view.read_with(cx, |view, _| {
        assert_eq!(view.saved.metadata.theme_preset, ThemePreset::Green)
    });

    // The tree remains mounted after Cancel. Reopening and editing a
    // contained file exercises the same FilesSurface path as the browser.
    let after = WorkspaceFileId::new("src/after.rs").unwrap();
    surface.update_in(cx, |surface, window, cx| {
        surface.open_file(&after, window, cx);
    });
    cx.run_until_parked();
    backend_wait(&view, cx, |_, cx| {
        surface.read_with(cx, |surface, cx| surface.is_open(&after, cx))
    });
    assert!(surface.read_with(cx, |surface, cx| surface.is_open(&after, cx)));
    surface.update_in(cx, |surface, window, cx| {
        surface.edit_for_test(&after, "edited ", window, cx)
    });
    cx.run_until_parked();
    assert!(surface.read_with(cx, |surface, cx| {
        surface.files_needing_decision(cx).contains(&after)
    }));
    assert_eq!(unsafe { libc::kill(b_pid, 0) }, 0);
    // Explicitly release B; the canceled native close must not have done so.
    view.update_in(cx, |view, _, cx| view.request_session_close(&b, cx));
    backend_approve_close(&view, cx, &b);
    std::fs::write(root.join(format!("release-stop-{}", b.0)), "release").unwrap();
    wait_for_file(&root.join(format!("exited-{}", b.0)));
}

#[gpui_kit::test]
fn pending_session_deadline_keeps_files_and_persistence_alive(cx: &mut TestAppContext) {
    let (directory, view, surface, alpha, beta, cx) = backend_files_fixture(cx);
    let store = crate::persistence::UiMetadataStore::new(directory.path().join("ui-state.json"));
    view.update(cx, |view, _| {
        view.saved.persistence = Some(crate::persistence::PersistenceCoordinator::with_debounce(
            store.clone(),
            Duration::from_secs(30),
        ));
    });
    for file in [&alpha, &beta] {
        surface.update_in(cx, |surface, window, cx| {
            surface.edit_for_test(file, "changed ", window, cx)
        });
    }
    let id = backend_idle_session(&view, cx, directory.path().to_path_buf(), "unacknowledged");
    let resource = view.read_with(cx, |view, _| view.session_resource(&id).unwrap());
    backend_start_session(&view, cx, &id, true);
    // Keep the FilesSurface mounted while resolving the file stage.
    assert!(!cx.simulate_close());
    surface.update_in(cx, |surface, window, cx| {
        assert_eq!(
            surface.resolve_close(&alpha, CloseDecision::Discard, window, cx),
            CloseRequest::Ready
        );
    });
    cx.run_until_parked();
    surface.update_in(cx, |surface, window, cx| {
        let beta = WorkspaceFileId::new("beta.rs").unwrap();
        assert_eq!(
            surface.resolve_close(&beta, CloseDecision::Discard, window, cx),
            CloseRequest::Ready
        );
    });
    cx.run_until_parked();
    view.update_in(cx, |view, window, cx| {
        let SessionShutdown::Stopping {
            deadline,
            decision,
            pending,
            ..
        } = &mut view.shutdown.session_shutdown
        else {
            panic!("session stop was not requested");
        };
        assert!(decision.is_none());
        assert!(pending.contains(&id));
        *deadline = Instant::now();
        view.advance_session_shutdown(window, cx);
    });
    // The process has not reaped: the executable peer holds its actual exit.
    // Timing out native shutdown cannot substitute an acknowledgement.
    view.read_with(cx, |view, cx| {
            assert!(matches!(&view.shutdown.session_shutdown, SessionShutdown::Stopping { timed_out: true, pending, .. } if pending.contains(&id)));
            assert!(view.shell.latest_banner().unwrap().contains("did not stop"));
            assert!(view.session_ui.sessions.as_ref().unwrap().borrow().is_open(&id));
            assert!(matches!(
                resource.read_with(cx, |resource, _| resource.close_phase()),
                ClosePhase::Stopping { generation: 1, .. }
            ));
            assert!(view.file_ui.files_surface.as_ref().is_some_and(|mounted| mounted.entity_id() == surface.entity_id()));
            assert!(view.saved.persistence.is_some());
            assert!(matches!(view.shutdown.close_flush, CloseFlush::Idle));
            assert!(!view.shutdown.window_remove_scheduled);
        });
    assert!(!store.path().exists());
}

#[gpui_kit::test]
fn product_session_close_cancel_keeps_the_resource(cx: &mut TestAppContext) {
    let directory = tempfile::tempdir().unwrap();
    let (view, _store, cx) = close_flush_fixture(cx, directory.path().join("ui-state.json"));
    let id = open_idle_session(&view, cx, directory.path().to_path_buf(), "product-cancel");
    let resource = view.read_with(cx, |view, _| view.session_resource(&id).unwrap());
    resource.update(cx, |resource, _| {
        resource.set_runtime_state(RuntimeState::Running)
    });
    view.update_in(cx, |view, _, cx| view.request_session_close(&id, cx));
    view.read_with(cx, |view, _| {
        assert_eq!(view.shutdown.product_close_decision.as_ref(), Some(&id));
        assert!(
            view.session_ui
                .sessions
                .as_ref()
                .unwrap()
                .borrow()
                .is_open(&id)
        );
    });
    view.update_in(cx, |view, window, cx| {
        view.decide_session_close(&id, false, window, cx)
    });
    view.read_with(cx, |view, _| {
        assert!(
            view.session_ui
                .sessions
                .as_ref()
                .unwrap()
                .borrow()
                .is_open(&id)
        );
        assert_eq!(
            view.session_resource(&id)
                .unwrap()
                .read_with(cx, |resource, _| resource.runtime_state().clone()),
            RuntimeState::Running
        );
        assert!(view.shutdown.product_close_decision.is_none());
        assert!(view.shutdown.closing_sessions.is_empty());
    });
}

#[gpui_kit::test]
fn native_close_rejects_dirty_and_in_flight_files_and_cancel_resets_it(cx: &mut TestAppContext) {
    let (_directory, view, surface, alpha, _beta, cx) = close_fixture(cx);

    assert!(!cx.simulate_close());
    assert_eq!(
        view.read_with(cx, |view, _| view.file_ui.closing_file_id.clone()),
        Some(alpha.clone())
    );
    assert_eq!(
        surface.update_in(cx, |surface, window, cx| surface.resolve_close(
            &alpha,
            CloseDecision::Cancel,
            window,
            cx
        )),
        CloseRequest::Cancelled
    );
    cx.run_until_parked();
    assert!(!view.read_with(cx, |view, _| view.file_ui.file_close_requested));

    surface.update_in(cx, |surface, window, cx| {
        surface.save_for_test(&alpha, window, cx);
    });
    assert!(
        surface
            .read_with(cx, |surface, cx| surface.pending_close_files(cx))
            .contains(&alpha)
    );
    assert!(!cx.simulate_close());
    assert_eq!(
        view.read_with(cx, |view, _| view.file_ui.closing_file_id.clone()),
        Some(alpha.clone())
    );
    surface.update_in(cx, |surface, window, cx| {
        assert_eq!(
            surface.resolve_close(&alpha, CloseDecision::Cancel, window, cx),
            CloseRequest::Cancelled
        );
    });
    cx.run_until_parked();
    view.read_with(cx, |view, _| {
        assert!(!view.file_ui.file_close_requested);
        assert!(view.file_ui.closing_file_id.is_none());
    });
    assert!(surface.read_with(cx, |surface, cx| surface.is_open(&alpha, cx)));
}

#[gpui_kit::test]
fn native_close_keeps_target_decision_visible_when_another_file_opens(cx: &mut TestAppContext) {
    let (_directory, view, surface, alpha, beta, cx) = close_fixture(cx);

    assert!(!cx.simulate_close());
    assert_eq!(
        view.read_with(cx, |view, _| view.file_ui.closing_file_id.clone()),
        Some(alpha.clone())
    );
    surface.update_in(cx, |surface, window, cx| {
        surface.open_file(&beta, window, cx);
        surface.complete_manual_io(window, cx);
    });
    cx.run_until_parked();

    assert_eq!(
        surface.read_with(cx, |surface, _| surface.active_file().cloned()),
        Some(alpha.clone())
    );
    cx.update(|window, cx| {
        window.render_frame(cx);
        assert!(window.try_find("file-decision").is_some());
        assert!(window.try_find("file-close-cancel").is_some());
        window.click("file-close-cancel", cx);
    });
    cx.run_until_parked();
    assert!(!view.read_with(cx, |view, _| view.file_ui.file_close_requested));

    surface.update_in(cx, |surface, window, cx| {
        surface.open_file(&beta, window, cx);
        surface.complete_manual_io(window, cx);
    });
    cx.run_until_parked();
    assert_eq!(
        surface.read_with(cx, |surface, _| surface.active_file().cloned()),
        Some(beta)
    );
    cx.update(|window, cx| {
        window.render_frame(cx);
        assert!(window.try_find("file-decision").is_none());
    });
}

#[gpui_kit::test]
fn save_and_discard_close_multiple_dirty_files_then_remove_window(cx: &mut TestAppContext) {
    let (_directory, view, surface, alpha, beta, cx) = close_fixture(cx);
    assert!(!cx.simulate_close());
    view.read_with(cx, |view, _| {
        assert_eq!(view.file_ui.closing_file_id.as_ref(), Some(&alpha));
        assert!(view.workspace.workspace_dock.is_some());
    });
    assert_eq!(
        surface.read_with(cx, |surface, _| surface.active_file().cloned()),
        Some(alpha.clone())
    );
    assert_eq!(
        surface.update_in(cx, |surface, window, cx| surface.resolve_close(
            &alpha,
            CloseDecision::Save,
            window,
            cx
        )),
        CloseRequest::Deferred
    );
    surface.update_in(cx, |surface, window, cx| {
        surface.complete_manual_io(window, cx)
    });
    cx.run_until_parked();

    assert!(!surface.read_with(cx, |surface, cx| surface.is_open(&alpha, cx)));
    assert_eq!(
        view.read_with(cx, |view, _| view.file_ui.closing_file_id.clone()),
        Some(beta.clone())
    );
    assert_eq!(
        surface.read_with(cx, |surface, _| surface.active_file().cloned()),
        Some(beta.clone())
    );
    assert_eq!(
        surface.update_in(cx, |surface, window, cx| surface.resolve_close(
            &beta,
            CloseDecision::Discard,
            window,
            cx
        )),
        CloseRequest::Ready
    );
    cx.run_until_parked();

    assert!(!surface.read_with(cx, |surface, cx| surface.is_open(&beta, cx)));
    super::persistence::wait_native_removal(&view, cx);
    assert!(view.read_with(cx, |view, _| view.shutdown.window_remove_scheduled));
}

#[gpui_kit::test]
fn root_pre_effect_error_cancels_original_tokens_and_retries_with_same_deadline(
    cx: &mut TestAppContext,
) {
    use minipi_api::{Query, RequestPoll};
    for action in ["cancel", "ok", "expired"] {
        let directory = tempfile::tempdir().unwrap();
        let (view, visual) = backend_root_fixture(cx, directory.path());
        let (project, before, owner, mut writer, handle) =
            view.update_in(visual, |view, window, cx| {
                let workspace = view.selected_workspace_key().unwrap();
                let project = view.saved.metadata.workspaces[&workspace.workspace]
                    .project_id
                    .clone();
                let owner = view.saved.backend_owner.clone().unwrap();
                let handle = owner.lock().unwrap().workspace_handle(&workspace).unwrap();
                let before = view.saved.metadata.clone();
                let writer = view.saved.persistence.take();
                view.remove_project(&project, window, cx);
                (project, before, owner, writer, handle)
            });
        backend_wait(&view, visual, |view, cx| view.removal_failure(cx).is_some());
        let (key, original, deadline) = view.read_with(visual, |view, cx| {
            (
                view.removal_failure(cx).unwrap(),
                view.removal_preparations(),
                view.removal_deadline().unwrap(),
            )
        });
        assert!(
            !original.is_empty(),
            "the actual owner must retain prepared tokens"
        );
        assert_eq!(
            view.read_with(visual, |view, _| view.saved.metadata.clone()),
            before
        );
        if action == "ok" {
            view.update(visual, |view, _| view.saved.persistence = writer.take());
        } else if action == "expired" {
            // Observe the original absolute deadline, without changing time or budgets.
            while Instant::now() < deadline {
                super::run_ready_tasks(visual);
                visual.run_until_parked();
                thread::yield_now();
            }
            visual.update(|window, cx| window.within("dialog").click("ok", cx));
            assert!(
                view.read_with(visual, |view, cx| view.removal_failure(cx).as_ref()
                    == Some(&key))
            );
            assert_eq!(
                view.read_with(visual, |view, _| view.removal_preparations()[0]
                    .token
                    .clone()),
                original[0].token
            );
        }
        visual.update(|window, cx| {
            window
                .within("dialog")
                .click(if action == "ok" { "ok" } else { "cancel" }, cx)
        });
        assert!(
            !view.update(visual, |view, cx| view
                .decide_removal_failure(&key, true, cx)),
            "duplicate/stale captured callbacks must refuse"
        );
        if action == "ok" {
            let wait_deadline = Instant::now() + Duration::from_secs(5);
            loop {
                visual.run_until_parked();
                view.update_in(visual, |view, window, cx| view.poll_updates(window, cx));
                if let Some(fresh) = view.read_with(visual, |view, _| {
                    view.removal_preparations().first().cloned()
                }) && fresh.token != original[0].token
                {
                    assert_eq!(
                        view.read_with(visual, |view, _| view.removal_deadline()),
                        Some(deadline)
                    );
                    let outcome = handle
                        .query(Query::ValidateWorkspaceRelease {
                            token: original[0].token.clone(),
                        })
                        .unwrap();
                    backend_wait(&view, visual, |_, _| {
                        matches!(outcome.try_poll(), Ok(RequestPoll::Ready(Err(_))))
                    });
                    break;
                }
                assert!(
                    Instant::now() < wait_deadline,
                    "fresh correlated preflight did not arrive"
                );
                thread::yield_now();
            }
            backend_wait(&view, visual, |view, _| {
                !view.saved.metadata.projects.contains_key(&project)
            });
        } else {
            backend_wait(&view, visual, |view, _| {
                view.workspace.workspace_teardown.is_none()
            });
            let outcome = handle
                .query(Query::ValidateWorkspaceRelease {
                    token: original[0].token.clone(),
                })
                .unwrap();
            backend_wait(&view, visual, |_, _| {
                matches!(outcome.try_poll(), Ok(RequestPoll::Ready(Err(_))))
            });
            assert_eq!(
                view.read_with(visual, |view, _| view.saved.metadata.clone()),
                before
            );
        }
        // Cancellation has a producer acknowledgement, not a send-only inference.
        // This control has no opened process; physical child reaping is covered by
        // the transport fixtures above and the Root process controls.
        assert!(!directory.path().join("pid").exists());
        if let Some(writer) = writer.as_mut() {
            writer.shutdown(Duration::from_secs(2)).unwrap();
        }
        view.update(visual, |view, _| {
            if let Some(writer) = view.saved.persistence.as_mut() {
                writer.shutdown(Duration::from_secs(2)).unwrap();
            }
        });
        owner
            .lock()
            .unwrap()
            .begin_shutdown(Duration::from_secs(2))
            .unwrap();
        let join_deadline = Instant::now() + Duration::from_secs(5);
        while !matches!(
            owner.lock().unwrap().poll_shutdown(),
            Ok(minipi_backend::app::OwnerShutdownPoll::Complete)
        ) {
            assert!(
                Instant::now() < join_deadline,
                "actual owner must join before TempDir deletion"
            );
            visual.run_until_parked();
            thread::yield_now();
        }
    }
}
