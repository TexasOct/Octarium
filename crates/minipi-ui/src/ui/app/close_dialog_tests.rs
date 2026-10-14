//! Stock Root controls over backend-owned real executable protocol transport.
use super::AppView;
use crate::domain::{
    SessionId,
    workspace::{ProjectId, ProjectMetadata, WorkspaceDefinition, WorkspaceId},
};
use crate::pi::runtime::RuntimeSupervisor;
use crate::ui::sessions::resource::ClosePhase;
use gpui_kit::component::{Root, WindowExt as _};
use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{AppContext as _, Entity, TestAppContext, VisualTestContext};
use minipi_backend::app::{AppServices, OwnerShutdownPoll, RuntimeDependencies, StartupConfig};
use std::{
    cell::RefCell,
    os::unix::fs::PermissionsExt,
    path::Path,
    rc::Rc,
    sync::Arc,
    time::{Duration, Instant},
};

// Controlled executable peer, not a live model/provider. Every projection below
// comes through RuntimeSupervisor's child pipes and the genuine backend worker.
fn peer(root: &Path) -> std::path::PathBuf {
    let script = root.join("dialog-peer.py");
    std::fs::write(&script, r#"#!/usr/bin/env python3
import json, pathlib, sys, threading, time
root = pathlib.Path(__file__).parent
args = sys.argv[1:]
sid = args[args.index('--session-id') + 1]
def marker(name):
    tmp = root / (name + '.tmp')
    tmp.write_text(sid)
    tmp.replace(root / name)
marker('started-' + sid)
output_lock = threading.Lock()
def send(record):
    with output_lock:
        print(json.dumps(record), flush=True)
def hidden_output():
    for stage in ['b', 'none']:
        while root.exists() and not (root / ('release-output-' + stage + '-' + sid)).exists(): time.sleep(0.002)
        if not root.exists(): return
        send({'type':'message_end','message':{'role':'user','content':'complete hidden ' + stage + ' 中文\n'}})
        marker('output-' + stage + '-' + sid)
threading.Thread(target=hidden_output, daemon=True).start()
for line in sys.stdin:
    with (root / ('commands-' + sid)).open('a') as out:
        out.write(line)
    c = json.loads(line)
    kind = c['type']
    data = {}
    if kind == 'get_state':
        data = {'sessionId': sid, 'model': {'provider': 'isolated', 'id': 'model', 'name': 'Controlled', 'reasoning': False}, 'thinkingLevel': 'off'}
    elif kind == 'get_entries': data = {'entries': []}
    elif kind == 'get_available_models': data = {'models': [{'provider': 'isolated', 'id': 'model', 'name': 'Controlled', 'reasoning': False}]}
    elif kind == 'get_available_thinking_levels': data = {'levels': ['off']}
    send({'type':'response','id':c['id'],'command':kind,'success':True,'data':data})
    if kind == 'prompt':
        send({'type':'agent_start'})
        marker('prompt-' + sid)
marker('stopping-' + sid)
while not (root / 'release-stop').exists(): time.sleep(0.002)
marker('exited-' + sid)
"#).unwrap();
    std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
    script
}

fn fixture(
    cx: &mut TestAppContext,
) -> (
    tempfile::TempDir,
    Entity<AppView>,
    [WorkspaceId; 2],
    &mut VisualTestContext,
) {
    crate::ui::test_support::app::init_themed_app(cx);
    let directory = tempfile::tempdir().unwrap();
    let script = peer(directory.path());
    let ids = [
        WorkspaceId::parse("dialog-a").unwrap(),
        WorkspaceId::parse("dialog-b").unwrap(),
    ];
    let mut state = crate::persistence::UiStateV3::default();
    for (index, id) in ids.iter().enumerate() {
        let root = directory.path().join(format!("project-{index}"));
        std::fs::create_dir(&root).unwrap();
        let project = ProjectId::from_persisted_path(&root.canonicalize().unwrap()).unwrap();
        state.projects.insert(
            project.clone(),
            ProjectMetadata {
                id: project.clone(),
                display_name: format!("Project {index}"),
                description: None,
            },
        );
        state.project_order.push(project.clone());
        state.workspaces.insert(
            id.clone(),
            WorkspaceDefinition {
                id: id.clone(),
                project_id: project,
                name: format!("Workspace {index}"),
                session_ids: vec![],
            },
        );
        state.workspace_order.push(id.clone());
        state.snapshots.insert(
            id.clone(),
            crate::workspaces::dock::WorkspaceSnapshot::for_workspace(
                id.clone(),
                &root.canonicalize().unwrap(),
            ),
        );
    }
    state.active_workspace = Some(ids[0].clone());
    let services = AppServices::from_config_with_runtime_dependencies(
        StartupConfig {
            metadata_path: directory.path().join("metadata.json"),
            session_root_override: Some(directory.path().join("sessions")),
        },
        RuntimeDependencies::new(
            move || Box::new(RuntimeSupervisor::new(script.clone())),
            Arc::new(|_| {
                serde_json::from_value(serde_json::json!({"models":[{"provider":"isolated","id":"model","name":"Controlled","reasoning":false}],"capabilities":[],"default":{"model":{"provider":"isolated","modelId":"model"},"thinking":"off"}})).map_err(|e| e.to_string())
            }),
        ),
    );
    services.metadata_store.save(&state).unwrap();
    minipi_backend::app::activate_for_desktop(&services.metadata_store, &services.draft_store)
        .unwrap();
    let captured = Rc::new(RefCell::new(None));
    let capture = captured.clone();
    let (_, visual) = cx.add_window_view(move |window, cx| {
        let view = cx.new(|cx| AppView::test_with_services(window, cx, services));
        *capture.borrow_mut() = Some(view.clone());
        Root::new(view, window, cx)
    });
    let view = captured.borrow_mut().take().unwrap();
    visual.update(|window, cx| {
        crate::ui::launch::register_window_close_handler(view.downgrade(), window, cx)
    });
    wait(&view, visual, |view, _| {
        view.initial_workspace_ready() && view.session_ui.sessions.is_some()
    });
    (directory, view, ids, visual)
}

#[track_caller]
fn wait(
    view: &Entity<AppView>,
    cx: &mut VisualTestContext,
    ready: impl Fn(&AppView, &gpui_kit::App) -> bool,
) {
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        cx.background_executor
            .advance_clock(Duration::from_millis(2));
        cx.run_until_parked();
        view.update_in(cx, |view, window, cx| {
            view.poll_updates(window, cx);
        });
        if view.read_with(cx, |view, cx| ready(view, cx)) {
            break;
        }
        assert!(
            Instant::now() < deadline,
            "backend dialog state stalled: {:?}",
            view.read_with(cx, |view, cx| (
                view.shell.latest_banner().map(str::to_owned),
                view.shutdown.product_close_decision.clone(),
                view.session_ui
                    .sessions
                    .as_ref()
                    .map(|controller| controller
                        .borrow()
                        .open_ids()
                        .into_iter()
                        .map(|id| {
                            let resource = controller.borrow().resource(&id).unwrap().clone();
                            (
                                id.clone(),
                                resource.read(cx).close_phase(),
                                controller.borrow().feedback(&id).cloned(),
                            )
                        })
                        .collect::<Vec<_>>()),
                view.workspace
                    .workspace_teardown
                    .as_ref()
                    .and_then(|state| state.error.clone()),
            ))
        );
        std::thread::sleep(Duration::from_millis(2));
    }
    paint(cx);
}

fn paint(cx: &mut VisualTestContext) {
    for _ in 0..3 {
        cx.update(|window, cx| window.simulate_next_frame(cx));
        cx.update(|window, cx| window.render_frame(cx));
        cx.run_until_parked();
    }
}

fn start(view: &Entity<AppView>, cx: &mut VisualTestContext) -> SessionId {
    paint(cx);
    cx.update(|window, cx| window.click("new-session", cx));
    wait(view, cx, |view, _| {
        view.initial_workspace_ready()
            && view
                .session_ui
                .sessions
                .as_ref()
                .unwrap()
                .borrow()
                .open_count()
                > 0
    });
    let id = view.read_with(cx, |view, _| {
        view.session_ui.catalog.selected.clone().unwrap()
    });
    view.update(cx, |view, cx| {
        let outcome = view
            .session_ui
            .sessions
            .as_ref()
            .unwrap()
            .borrow_mut()
            .submit_prompt(&id, "original executable work", cx);
        assert!(
            matches!(
                outcome,
                Ok(_) | Err(crate::ui::sessions::controller::CommandFeedback::Deferred)
            ),
            "{outcome:?}"
        );
    });
    wait(view, cx, |view, cx| {
        view.session_resource(&id).is_some_and(|resource| {
            let resource = resource.read(cx);
            matches!(
                resource.conversation().phase,
                crate::domain::ConversationPhase::Streaming
            ) && resource.settings.operation.is_none()
                && !resource.settings.catalog_loading
                && view.initial_workspace_ready()
        })
    });
    id
}

fn open_close(view: &Entity<AppView>, id: &SessionId, cx: &mut VisualTestContext) {
    let panel = view.read_with(cx, |view, _| {
        view.session_ui
            .sessions
            .as_ref()
            .unwrap()
            .borrow()
            .panel(id)
            .unwrap()
            .entity_id()
    });
    paint(cx);
    cx.update(|window, cx| window.click(("workspace-tab-close", panel), cx));
    wait(view, cx, |view, _| {
        view.shutdown.product_close_decision.as_ref() == Some(id)
    });
    cx.update(|window, cx| {
        assert!(window.has_active_dialog(cx));
        assert!(window.find("ok").visible());
        assert!(window.find("cancel").visible());
        assert!(window.try_find("session-stop-and-close").is_none());
    });
}

fn approve_original(view: &Entity<AppView>, id: &SessionId, cx: &mut VisualTestContext) {
    use crate::ui::sessions::controller::CloseDecisionStatus;
    let controller = view.read_with(cx, |view, _| {
        view.session_ui.sessions.as_ref().unwrap().clone()
    });
    let key = controller.borrow().backend_close_key(id).unwrap();
    let deadline = Instant::now() + Duration::from_secs(5);
    let mut approvals = 0;
    loop {
        view.update_in(cx, |view, window, cx| {
            view.poll_updates(window, cx);
        });
        paint(cx);
        let status = controller.borrow().backend_close_status(&key).unwrap();
        match status {
            CloseDecisionStatus::Admitted => return,
            CloseDecisionStatus::Prepared { .. } | CloseDecisionStatus::Refused(_) => {
                // Only an explicit pointer action can retry a known pre-effect
                // refusal; refreshed tokens always receive another approval.
                approvals += 1;
                assert!(
                    approvals <= 16,
                    "too many explicit pre-effect retries: {status:?}"
                );
                let ok_position = cx.update(|window, _| window.find("ok").bounds().center());
                cx.simulate_click(ok_position, gpui_kit::Modifiers::default());
                cx.simulate_click(ok_position, gpui_kit::Modifiers::default());
            }
            CloseDecisionStatus::Unknown(error) => {
                panic!("unknown close outcome is not retryable: {error}")
            }
            _ => {}
        }
        assert!(
            Instant::now() < deadline,
            "original admission stalled: {status:?}"
        );
        std::thread::sleep(Duration::from_millis(2));
    }
}

fn cleanup(directory: &tempfile::TempDir, view: &Entity<AppView>, cx: &mut VisualTestContext) {
    std::fs::write(directory.path().join("release-stop"), "release").unwrap();
    let owner = view.read_with(cx, |view, _| view.saved.backend_owner.clone().unwrap());
    owner
        .lock()
        .unwrap()
        .begin_shutdown(Duration::from_secs(2))
        .unwrap();
    let deadline = Instant::now() + Duration::from_secs(3);
    loop {
        match owner.lock().unwrap().poll_shutdown().unwrap() {
            OwnerShutdownPoll::Complete => break,
            OwnerShutdownPoll::Failed(error) => panic!("{error}"),
            OwnerShutdownPoll::Pending => assert!(Instant::now() < deadline),
        }
        std::thread::sleep(Duration::from_millis(2));
    }
}

#[gpui_kit::test]
fn root_backend_no_frame_b_none_a_preserves_exact_client_entities_and_output(
    cx: &mut TestAppContext,
) {
    use crate::domain::workspace::WorkspaceFileId;
    use minipi_api::{Query, QueryResult, RequestPoll, SessionKey};
    let (directory, view, ids, cx) = fixture(cx);
    let id = start(&view, cx);
    let (controller, panel, resource, surface, dock, handle, workspace, store) =
        view.read_with(cx, |view, _| {
            let controller = view.session_ui.sessions.clone().unwrap();
            let panel = controller.borrow().panel(&id).unwrap().clone();
            let resource = view.session_resource(&id).unwrap();
            let (handle, workspace) = view.catalog_source().unwrap();
            (
                controller,
                panel,
                resource,
                view.file_ui.files_surface.clone().unwrap(),
                view.workspace
                    .workspace_dock
                    .as_ref()
                    .unwrap()
                    .area()
                    .entity_id(),
                handle,
                workspace,
                view.saved.draft_store.clone(),
            )
        });
    let session = SessionKey {
        workspace,
        session: id.clone(),
    };
    let snapshot = || {
        let RequestPoll::Ready(Ok(QueryResult::Session(snapshot))) = handle
            .query(Query::Session {
                session: session.clone(),
            })
            .unwrap()
            .wait_timeout(Duration::from_secs(2))
            .unwrap()
        else {
            panic!("original backend query must settle")
        };
        *snapshot
    };
    let generation = snapshot().generation.unwrap();
    paint(cx);
    let focus = panel.read_with(cx, |panel, cx| panel.composer_focus_handle(cx));
    cx.update(|window, cx| focus.focus(window, cx));
    cx.update(|window, cx| window.input("retained composer 中文", cx));
    cx.run_until_parked();
    let composer = panel.read_with(cx, |panel, cx| panel.locale_composer_probe(cx).0);
    let file = WorkspaceFileId::new("retention.txt").unwrap();
    std::fs::write(
        directory.path().join("project-0/retention.txt"),
        "original editor\n",
    )
    .unwrap();
    surface.update_in(cx, |surface, window, cx| {
        surface.open_file(&file, window, cx)
    });
    wait(&view, cx, |_, cx| {
        surface
            .read(cx)
            .resource_for_test(&file, cx)
            .is_some_and(|resource| resource.read(cx).editor().is_some())
    });
    surface.update_in(cx, |surface, window, cx| {
        surface.edit_for_test(&file, "dirty retained ", window, cx)
    });
    let (editor, draft) = surface.read_with(cx, |surface, cx| {
        (
            surface
                .resource_for_test(&file, cx)
                .unwrap()
                .read(cx)
                .editor()
                .unwrap()
                .entity_id(),
            surface.snapshot_drafts(cx).unwrap()[0].text.clone(),
        )
    });
    for (selection, stage) in [(Some(&ids[1]), "b"), (None, "none")] {
        paint(cx);
        if let Some(selection) = selection {
            cx.update(|window, cx| window.click(selection.as_str().to_owned(), cx));
        } else {
            view.update_in(cx, |view, window, cx| {
                view.clear_workspace_selection(window, cx)
            });
        }
        wait(&view, cx, |view, _| {
            !view.workspace.selection_pending && view.initial_workspace_ready()
        });
        assert!(view.read_with(cx, |view, _| view.shutdown.product_close_decision.is_none()));
        let commands = std::fs::read(directory.path().join(format!("commands-{}", id.0))).unwrap();
        std::fs::write(
            directory
                .path()
                .join(format!("release-output-{stage}-{}", id.0)),
            "",
        )
        .unwrap();
        // This interval performs only actual Backend queries and filesystem reads:
        // no GPUI tick, frame, callback drain or fabricated runtime event.
        let deadline = Instant::now() + Duration::from_secs(2);
        let expected = format!("complete hidden {stage} 中文\n");
        loop {
            let current = snapshot();
            assert_eq!(current.generation, Some(generation));
            if current.conversation.timeline.iter().any(|item| {
                matches!(item, crate::domain::TimelineItem::Message(message) if message.raw["content"] == expected)
            }) { break; }
            assert!(
                Instant::now() < deadline,
                "hidden child output must progress without UI frames"
            );
            std::thread::sleep(Duration::from_millis(2));
        }
        assert_eq!(
            std::fs::read(directory.path().join(format!("commands-{}", id.0))).unwrap(),
            commands
        );
        assert!(!directory.path().join(format!("stopping-{}", id.0)).exists());
    }
    wait(&view, cx, |_, _| {
        store
            .load(&ids[0], &file)
            .unwrap()
            .is_some_and(|saved| saved.text == draft)
    });
    paint(cx);
    cx.update(|window, cx| window.click(ids[0].as_str().to_owned(), cx));
    wait(&view, cx, |view, _| {
        !view.workspace.selection_pending && view.initial_workspace_ready()
    });
    view.read_with(cx, |view, cx| {
        assert!(Rc::ptr_eq(
            &controller,
            view.session_ui.sessions.as_ref().unwrap()
        ));
        assert_eq!(
            view.session_resource(&id).unwrap().entity_id(),
            resource.entity_id()
        );
        assert_eq!(
            controller.borrow().panel(&id).unwrap().entity_id(),
            panel.entity_id()
        );
        assert_eq!(
            view.catalog_source().unwrap().0.identity(),
            handle.identity()
        );
        assert_eq!(
            view.workspace
                .workspace_dock
                .as_ref()
                .unwrap()
                .area()
                .entity_id(),
            dock
        );
        assert_eq!(
            view.file_ui.files_surface.as_ref().unwrap().entity_id(),
            surface.entity_id()
        );
        assert_eq!(panel.read(cx).locale_composer_probe(cx).0, composer);
        assert_eq!(
            panel.read(cx).restored_composer_value(cx),
            "retained composer 中文"
        );
        let file_resource = surface.read(cx).resource_for_test(&file, cx).unwrap();
        assert_eq!(file_resource.read(cx).editor().unwrap().entity_id(), editor);
        assert!(file_resource.read(cx).is_dirty());
        assert_eq!(surface.read(cx).snapshot_drafts(cx).unwrap()[0].text, draft);
    });
    assert_eq!(snapshot().generation, Some(generation));
    cleanup(&directory, &view, cx);
}

#[gpui_kit::test]
fn root_backend_dialog_cancel_escape_programmatic_and_backdrop_preserve_exact_task(
    cx: &mut TestAppContext,
) {
    for mode in ["cancel", "escape", "programmatic", "replacement"] {
        let (directory, view, _, cx) = fixture(cx);
        let id = start(&view, cx);
        let resource = view.read_with(cx, |view, _| view.session_resource(&id).unwrap());
        let generation = resource.read_with(cx, |resource, _| resource.runtime_generation());
        view.update(cx, |view, _| {
            view.shell.push_banner("Unrelated error".into())
        });
        open_close(&view, &id, cx);
        // Alert backdrop must leave the decision and active operation intact.
        cx.simulate_click(
            gpui_kit::point(gpui_kit::px(2.), gpui_kit::px(2.)),
            gpui_kit::Modifiers::default(),
        );
        paint(cx);
        cx.update(|window, cx| assert!(window.has_active_dialog(cx)));
        match mode {
            "cancel" => cx.update(|window, cx| window.click("cancel", cx)),
            "escape" => cx.simulate_keystrokes("escape"),
            "replacement" => cx.update(|window, cx| {
                window.close_dialog(cx);
                window.open_alert_dialog(cx, |dialog, _, _| {
                    dialog.confirm().description("Unrelated decision")
                });
            }),
            _ => cx.update(|window, cx| window.close_dialog(cx)),
        }
        paint(cx);
        wait(&view, cx, |view, _| {
            view.shutdown.product_close_decision.is_none()
        });
        wait(&view, cx, |view, cx| {
            view.session_resource(&id)
                .is_some_and(|resource| matches!(resource.read(cx).close_phase(), ClosePhase::Open))
        });
        assert_eq!(
            resource.read_with(cx, |resource, _| resource.runtime_generation()),
            generation
        );
        assert!(resource.read_with(cx, |resource, _| resource.has_active_work()));
        assert!(!directory.path().join(format!("stopping-{}", id.0)).exists());
        view.read_with(cx, |view, _| {
            assert_eq!(
                view.session_resource(&id).unwrap().entity_id(),
                resource.entity_id()
            );
            assert_eq!(view.shell.latest_banner(), Some("Unrelated error"));
            assert!(
                view.session_ui
                    .sessions
                    .as_ref()
                    .unwrap()
                    .borrow()
                    .backend_close_key(&id)
                    .is_none()
            );
        });
        cx.update(|window, cx| {
            assert_eq!(window.has_active_dialog(cx), mode == "replacement");
            window.close_all_dialogs(cx);
        });
        cleanup(&directory, &view, cx);
    }
}

#[gpui_kit::test]
fn root_backend_dialog_ok_duplicate_and_programmatic_close_keep_admitted_stop(
    cx: &mut TestAppContext,
) {
    let (directory, view, _, cx) = fixture(cx);
    let id = start(&view, cx);
    open_close(&view, &id, cx);
    paint(cx); // repeated frames must not stack decisions
    approve_original(&view, &id, cx);
    paint(cx);
    cx.update(|window, cx| {
        assert!(!window.has_active_dialog(cx));
        window.close_all_dialogs(cx);
    });
    wait(&view, cx, |_, _| {
        directory.path().join(format!("stopping-{}", id.0)).exists()
    });
    view.read_with(cx, |view, cx| {
        let resource = view.session_resource(&id).unwrap();
        assert!(matches!(
            resource.read(cx).close_phase(),
            ClosePhase::Stopping { .. }
        ));
        assert!(
            view.session_ui
                .sessions
                .as_ref()
                .unwrap()
                .borrow()
                .is_open(&id)
        );
    });
    std::fs::write(directory.path().join("release-stop"), "release").unwrap();
    wait(&view, cx, |view, _| {
        !view
            .session_ui
            .sessions
            .as_ref()
            .unwrap()
            .borrow()
            .is_open(&id)
    });
    assert!(directory.path().join(format!("exited-{}", id.0)).exists());
    let commands =
        std::fs::read_to_string(directory.path().join(format!("commands-{}", id.0))).unwrap();
    assert_eq!(
        commands
            .lines()
            .filter(
                |line| serde_json::from_str::<serde_json::Value>(line).unwrap()["type"] == "prompt"
            )
            .count(),
        1
    );
    cleanup(&directory, &view, cx);
}

#[gpui_kit::test]
fn root_backend_ordinary_selection_has_no_stop_dialog(cx: &mut TestAppContext) {
    let (directory, view, ids, cx) = fixture(cx);
    let id = start(&view, cx);
    let resource = view.read_with(cx, |view, _| view.session_resource(&id).unwrap());
    let generation = resource.read_with(cx, |resource, _| resource.runtime_generation());
    cx.update(|window, cx| window.click(ids[1].as_str().to_owned(), cx));
    wait(&view, cx, |view, _| {
        view.saved.metadata.active_workspace.as_ref() == Some(&ids[1])
            && view.initial_workspace_ready()
    });
    cx.update(|window, cx| assert!(!window.has_active_dialog(cx)));
    assert!(!directory.path().join(format!("stopping-{}", id.0)).exists());
    cx.update(|window, cx| window.click(ids[0].as_str().to_owned(), cx));
    wait(&view, cx, |view, _| {
        view.saved.metadata.active_workspace.as_ref() == Some(&ids[0])
            && view.initial_workspace_ready()
    });
    assert_eq!(
        view.read_with(cx, |view, _| view
            .session_resource(&id)
            .unwrap()
            .entity_id()),
        resource.entity_id()
    );
    assert_eq!(
        resource.read_with(cx, |resource, _| resource.runtime_generation()),
        generation
    );
    cleanup(&directory, &view, cx);
}

#[gpui_kit::test]
fn root_backend_stale_preparation_and_replaced_controller_cannot_close_replacement(
    cx: &mut TestAppContext,
) {
    for replaced in [false, true] {
        let (directory, view, _, cx) = fixture(cx);
        let id = start(&view, cx);
        open_close(&view, &id, cx);
        let original = view.read_with(cx, |view, _| {
            view.session_ui.sessions.as_ref().unwrap().clone()
        });
        let original_key = original.borrow().backend_close_key(&id).unwrap();
        // Finish the controller mutation before the outer GPUI transaction
        // flushes its resource notification and redraws the owning AppView.
        cx.update(|_, cx| {
            original.borrow_mut().cancel_close_intent(&original_key, cx);
        });
        wait(&view, cx, |_, _| {
            original.borrow().backend_close_key(&id).is_none()
        });
        if replaced {
            view.update_in(cx, |view, window, cx| {
                let (handle, workspace) = view.catalog_source().unwrap();
                let summary = view.summary_for(&id, cx).unwrap();
                let mut controller =
                    crate::ui::sessions::controller::SessionController::from_backend(
                        handle,
                        workspace,
                        directory.path().join("sessions"),
                        None,
                    )
                    .unwrap();
                controller.open_or_focus(summary, window, cx);
                view.session_ui.sessions = Some(Rc::new(RefCell::new(controller)));
            });
            wait(&view, cx, |view, cx| {
                view.session_resource(&id)
                    .is_some_and(|resource| resource.read(cx).has_active_work())
            });
        }
        view.update(cx, |view, cx| view.request_session_close(&id, cx));
        let replacement_key = view.read_with(cx, |view, _| {
            view.session_ui
                .sessions
                .as_ref()
                .unwrap()
                .borrow()
                .backend_close_key(&id)
                .unwrap()
        });
        if !replaced {
            assert_ne!(original_key, replacement_key);
        }
        cx.update(|window, cx| window.click("ok", cx)); // painted callback still owns the original
        paint(cx);
        cx.update(|window, cx| assert!(window.has_active_dialog(cx)));
        assert_eq!(
            view.read_with(cx, |view, _| view
                .session_ui
                .sessions
                .as_ref()
                .unwrap()
                .borrow()
                .backend_close_key(&id)
                .unwrap()),
            replacement_key
        );
        assert!(!directory.path().join(format!("stopping-{}", id.0)).exists());
        cx.simulate_keystrokes("escape");
        paint(cx);
        // Escape on stale surface cannot withdraw the new close intent.
        assert_eq!(
            view.read_with(cx, |view, _| view
                .session_ui
                .sessions
                .as_ref()
                .unwrap()
                .borrow()
                .backend_close_key(&id)
                .unwrap()),
            replacement_key
        );
        paint(cx);
        cx.update(|window, cx| window.click("cancel", cx)); // refreshed current decision
        wait(&view, cx, |view, _| {
            view.session_ui
                .sessions
                .as_ref()
                .unwrap()
                .borrow()
                .backend_close_key(&id)
                .is_none()
        });
        cleanup(&directory, &view, cx);
    }
}

#[gpui_kit::test]
fn root_backend_native_hidden_dialog_refused_admission_and_cancel_preserve_both_tasks(
    cx: &mut TestAppContext,
) {
    let (directory, view, ids, cx) = fixture(cx);
    let a = start(&view, cx);
    cx.update(|window, cx| window.click(ids[1].as_str().to_owned(), cx));
    wait(&view, cx, |view, _| {
        view.saved.metadata.active_workspace.as_ref() == Some(&ids[1])
            && view.initial_workspace_ready()
    });
    let b = start(&view, cx);
    assert!(!cx.simulate_close());
    wait(&view, cx, |view, _| {
        matches!(
            view.shutdown.session_shutdown,
            crate::ui::shell::close::SessionShutdown::Stopping {
                decision: Some(_),
                ..
            }
        )
    });
    view.update(cx, |view, _| {
        assert_eq!(view.shutdown.session_owners.len(), 2);
        // Exercise the real admission deadline refusal, without manufacturing a
        // successful completion or changing the original session owner keys.
        view.shutdown.finalization_deadline = Some(Instant::now() - Duration::from_millis(1));
    });
    cx.update(|window, cx| window.click("ok", cx));
    paint(cx);
    cx.update(|window, cx| assert!(window.has_active_dialog(cx)));
    view.read_with(cx, |view, _| {
        assert_eq!(
            view.shell.latest_banner(),
            Some("Application finalization deadline exceeded")
        )
    });
    assert!(!directory.path().join(format!("stopping-{}", a.0)).exists());
    assert!(!directory.path().join(format!("stopping-{}", b.0)).exists());
    cx.update(|window, cx| window.click("cancel", cx));
    wait(&view, cx, |view, _| {
        matches!(
            view.shutdown.session_shutdown,
            crate::ui::shell::close::SessionShutdown::Idle
        )
    });
    view.read_with(cx, |view, _| {
        assert_eq!(view.saved.metadata.active_workspace.as_ref(), Some(&ids[1]));
        assert!(view.shutdown.session_owners.is_empty());
        assert!(!view.shutdown.window_remove_scheduled);
    });
    cleanup(&directory, &view, cx);
}

#[gpui_kit::test]
fn root_backend_hidden_removal_dialog_cancel_and_ok_route_exact_preparation(
    cx: &mut TestAppContext,
) {
    let (directory, view, ids, cx) = fixture(cx);
    let a = start(&view, cx);
    cx.update(|window, cx| window.click(ids[1].as_str().to_owned(), cx));
    wait(&view, cx, |view, _| {
        view.saved.metadata.active_workspace.as_ref() == Some(&ids[1])
            && view.initial_workspace_ready()
    });
    let b = start(&view, cx);
    for confirm in [false, true] {
        let before = view.read_with(cx, |view, cx| {
            let (_, workspace) = view.catalog_source().unwrap();
            let a_workspace = minipi_api::WorkspaceKey {
                backend: workspace.backend,
                workspace: ids[0].clone(),
            };
            view.workspace_controller(&a_workspace)
                .unwrap()
                .borrow()
                .opening_binding(&a, cx)
                .unwrap()
        });
        // Enter the production workspace row menu, not the teardown handler.
        cx.update(|window, cx| window.click("workspace-menu-dialog-a", cx));
        paint(cx);
        cx.update(|window, cx| window.within("popup-menu").click(2usize, cx));
        wait(&view, cx, |view, _| view.removal_decision().is_some());
        let decision = view.read_with(cx, |view, _| view.removal_decision().unwrap());
        assert_eq!(decision.session, a);
        assert_eq!(decision.workspace.workspace, ids[0]);
        view.read_with(cx, |view, cx| {
            let preparations = view.removal_preparations();
            assert_eq!(preparations.len(), 1);
            let opening = preparations[0]
                .openings
                .iter()
                .find(|opening| opening.session.session == a)
                .unwrap();
            assert_eq!(opening.before, Some(before.0));
            assert_eq!(opening.lease, before.1);
            assert_ne!(opening.after, opening.before);
            assert_eq!(
                view.removal_original_epoch_for_test(&a),
                opening.before,
                "producer mutation never rewrites original UI epoch"
            );
            assert!(
                view.removal_capture_matches_for_test(cx),
                "own expected epoch and source-specific baselines must match"
            );
        });
        cx.update(|window, cx| {
            assert!(window.has_active_dialog(cx));
            window.click(if confirm { "ok" } else { "cancel" }, cx);
        });
        if confirm {
            let original_assertion_deadline = Instant::now() + Duration::from_secs(5);
            let mut recovery = None;
            let mut fresh_ok = false;
            loop {
                assert!(
                    Instant::now() < original_assertion_deadline,
                    "original removal assertion budget exceeded: {:?}",
                    view.read_with(cx, |view, cx| view.removal_driver_state_for_test(cx))
                );
                if directory.path().join(format!("stopping-{}", a.0)).exists() {
                    break;
                }
                cx.background_executor
                    .advance_clock(Duration::from_millis(2));
                cx.run_until_parked();
                view.update_in(cx, |view, window, cx| {
                    view.poll_updates(window, cx);
                });
                match recovery.as_ref() {
                    None => {
                        if let Some(control) =
                            view.read_with(cx, |view, cx| view.pre_draft_refusal_control(cx))
                        {
                            assert!(!directory.path().join(format!("stopping-{}", a.0)).exists());
                            assert!(!directory.path().join(format!("stopping-{}", b.0)).exists());
                            paint(cx);
                            cx.update(|window, cx| window.click("ok", cx));
                            recovery = Some(control);
                        }
                    }
                    Some(control) if !fresh_ok => {
                        if let Some(fresh) = view.read_with(cx, |view, _| view.removal_decision()) {
                            assert!(
                                control.original_cancelled(),
                                "original token must actually be withdrawn before fresh authority"
                            );
                            assert_ne!(fresh.preparation, control.preparation.token);
                            assert_eq!(fresh.workspace, decision.workspace);
                            assert_eq!(fresh.session, decision.session);
                            assert_eq!(fresh.lease, decision.lease);
                            assert!(!directory.path().join(format!("stopping-{}", a.0)).exists());
                            assert!(!directory.path().join(format!("stopping-{}", b.0)).exists());
                            paint(cx);
                            cx.update(|window, cx| window.click("ok", cx));
                            fresh_ok = true;
                        }
                    }
                    _ => {}
                }
                // Keep the original fixture's real two-millisecond pacing
                // as well as its GPUI clock advancement and real deadline.
                std::thread::sleep(Duration::from_millis(2));
            }
            assert!(!directory.path().join(format!("stopping-{}", b.0)).exists());
            std::fs::write(directory.path().join("release-stop"), "release").unwrap();
            wait(&view, cx, |view, _| {
                assert!(
                    Instant::now() < original_assertion_deadline,
                    "recovery/removal cannot renew original five-second assertion budget"
                );
                !view.saved.metadata.workspaces.contains_key(&ids[0])
            });
        } else {
            wait(&view, cx, |view, _| {
                view.workspace.workspace_teardown.is_none()
            });
            assert!(!directory.path().join(format!("stopping-{}", a.0)).exists());
            assert!(view.read_with(cx, |view, _| {
                view.saved.metadata.workspaces.contains_key(&ids[0])
            }));
        }
    }
    assert!(!directory.path().join(format!("stopping-{}", b.0)).exists());
    cleanup(&directory, &view, cx);
}

#[gpui_kit::test]
fn root_backend_workspace_removal_rejects_actual_concurrent_registry_rename(
    cx: &mut TestAppContext,
) {
    let (directory, view, ids, cx) = fixture(cx);
    let a = start(&view, cx);
    cx.update(|window, cx| window.click("workspace-menu-dialog-a", cx));
    paint(cx);
    cx.update(|window, cx| window.within("popup-menu").click(2usize, cx));
    wait(&view, cx, |view, _| view.removal_decision().is_some());
    let registry = view.read_with(cx, |view, _| {
        view.saved.owner_identity.as_ref().unwrap().registry.clone()
    });
    let baseline = registry.registered(&ids[0]).unwrap().0;
    let mut original = baseline.clone();
    original.name = "Concurrent actual rename".into();
    registry.update_workspace(original).unwrap();
    assert!(!view.read_with(cx, |view, cx| view.removal_capture_matches_for_test(cx)));
    registry.update_workspace(baseline).unwrap();
    assert!(
        !view.read_with(cx, |view, cx| view.removal_capture_matches_for_test(cx)),
        "restoring equal fields cannot erase an actual intervening registry mutation"
    );
    paint(cx);
    cx.update(|window, cx| window.click("ok", cx));
    for _ in 0..5 {
        cx.background_executor
            .advance_clock(Duration::from_millis(2));
        cx.run_until_parked();
        view.update_in(cx, |view, window, cx| {
            view.poll_updates(window, cx);
        });
    }
    assert!(!directory.path().join(format!("stopping-{}", a.0)).exists());
    assert!(view.read_with(cx, |view, cx| {
        view.session_resource(&a)
            .unwrap()
            .read(cx)
            .has_active_work()
    }));
    assert!(view.read_with(cx, |view, _| {
        view.saved.metadata.workspaces.contains_key(&ids[0])
    }));
    cleanup(&directory, &view, cx);
}

#[gpui_kit::test]
fn root_backend_native_ok_waits_for_original_child_reap_before_persistence(
    cx: &mut TestAppContext,
) {
    let (directory, view, _, cx) = fixture(cx);
    let id = start(&view, cx);
    let resource = view.read_with(cx, |view, _| view.session_resource(&id).unwrap());
    let generation = resource.read_with(cx, |resource, _| resource.runtime_generation());
    assert!(generation.is_some());
    assert!(!cx.simulate_close());
    wait(&view, cx, |view, _| {
        matches!(
            &view.shutdown.session_shutdown,
            crate::ui::shell::close::SessionShutdown::Stopping {
                decision: Some(current), ..
            } if current == &id
        )
    });
    approve_original(&view, &id, cx);
    wait(&view, cx, |_, _| {
        directory.path().join(format!("stopping-{}", id.0)).exists()
    });
    view.read_with(cx, |view, _| {
        assert!(view.saved.persistence.is_some());
        assert!(!view.shutdown.window_remove_scheduled);
        assert_eq!(
            view.session_resource(&id).unwrap().entity_id(),
            resource.entity_id()
        );
    });
    assert_eq!(
        resource.read_with(cx, |resource, _| resource.runtime_generation()),
        generation
    );
    assert!(!directory.path().join(format!("exited-{}", id.0)).exists());
    std::fs::write(directory.path().join("release-stop"), "release").unwrap();
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        cx.run_until_parked();
        if view.read_with(cx, |view, _| view.shutdown.window_remove_scheduled) {
            break;
        }
        assert!(
            Instant::now() < deadline,
            "native persistence did not follow matching reap"
        );
        view.update_in(cx, |view, window, cx| view.poll_updates(window, cx));
        cx.background_executor
            .advance_clock(Duration::from_millis(2));
        std::thread::sleep(Duration::from_millis(2));
    }
    assert!(directory.path().join(format!("exited-{}", id.0)).exists());
    view.read_with(cx, |view, _| {
        assert!(view.saved.persistence.is_none());
        assert!(
            !view
                .session_ui
                .sessions
                .as_ref()
                .unwrap()
                .borrow()
                .is_open(&id)
        );
    });
}
