use crate::ui::launch::register_window_close_handler;
use crate::workspaces::registry::ProjectIdExt as _;
#[cfg(unix)]
use std::os::unix::fs::PermissionsExt;

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use gpui_kit::component::Root;

use gpui_kit::{
    AppContext as _, Context, Entity, IntoElement, ParentElement as _, Render, Styled as _,
    TestAppContext, VisualTestContext, Window, div,
};

use crate::domain::workspace::WorkspaceFileId;
use crate::domain::{RuntimeState, SessionId, SessionSummary};
use crate::files::WorkspaceService;
use crate::persistence::{PersistenceCoordinator, UiMetadataStore, UiStateV3};
use crate::pi::protocol::{ExtensionMethod, ExtensionRequest, PiEvent};
use crate::pi::runtime::RuntimeSupervisor;
use crate::theme::{AppearancePreference, ThemePreset};
use crate::ui::app::AppView;
use crate::ui::files::{CloseDecision, CloseRequest, FilesSurface};
use crate::ui::sessions::controller::SessionController;
use crate::ui::sessions::resource::ClosePhase;
use crate::ui::settings::appearance::PendingThemeOverrides;
use crate::ui::shell::background::BackgroundEvent;
use crate::ui::shell::chrome::{ChromeHeader, ChromePlacement, app_window_options};
use crate::ui::shell::close::{
    CLOSE_PERSISTENCE_UNAVAILABLE, CloseFlush, CloseFlushOutcome, SessionShutdown,
};
use crate::ui::shell::persistence::resolve_startup_metadata;
use crate::ui::workspace::dock::WorkspaceDock;
use crate::ui::workspace::files::{mount_files_surface, schedule_files_expansion};
use crate::workspaces::dock::WorkspaceSnapshot;

struct FilesHarness {
    surface: Entity<FilesSurface>,
}

impl Render for FilesHarness {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().size_full().child(self.surface.clone())
    }
}

use crate::ui::test_support::app::init_themed_app;

/// Run a frame callback separately from `update_in`: GPUI callbacks can
/// update the same entity and must not reenter an active entity borrow.
fn next_frame(cx: &mut VisualTestContext) -> usize {
    cx.update(|window, cx| window.simulate_next_frame(cx))
}

/// `tick` runs ready foreground/background tasks without moving the clock.
/// Unlike time-based polling this also fails deterministically on a spin.
fn run_ready_tasks(cx: &VisualTestContext) {
    for _ in 0..1_000 {
        if !cx.background_executor.tick() {
            return;
        }
    }
    panic!("wake task failed to park without advancing the clock");
}

struct EmptyHarness;

impl Render for EmptyHarness {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
    }
}

fn register_test_service(metadata: &mut UiStateV3, service: &WorkspaceService) {
    register_test_service_snapshot(
        metadata,
        service,
        WorkspaceSnapshot::empty(service).unwrap(),
    );
}

fn register_test_service_snapshot(
    metadata: &mut UiStateV3,
    service: &WorkspaceService,
    snapshot: WorkspaceSnapshot,
) {
    use crate::domain::workspace::{ProjectId, ProjectMetadata, WorkspaceDefinition};
    let project_id = ProjectId::from_canonical_root(service.root()).unwrap();
    let id = service.workspace_id().unwrap();
    if !metadata.projects.contains_key(&project_id) {
        metadata.project_order.push(project_id.clone());
        metadata.projects.insert(
            project_id.clone(),
            ProjectMetadata {
                id: project_id.clone(),
                display_name: "Test project".into(),
                description: None,
            },
        );
    }
    if !metadata.workspaces.contains_key(&id) {
        metadata.workspace_order.push(id.clone());
    }
    let owned_sessions = metadata
        .workspaces
        .get(&id)
        .map(|existing| existing.session_ids.clone())
        .unwrap_or_default();
    metadata.workspaces.insert(
        id.clone(),
        WorkspaceDefinition {
            id: id.clone(),
            project_id,
            name: format!("Test {}", metadata.workspace_order.len()),
            session_ids: owned_sessions,
        },
    );
    metadata.snapshots.insert(id.clone(), snapshot);
    metadata.active_workspace = Some(id);
}

fn files_fixture() -> (tempfile::TempDir, WorkspaceService, UiStateV3) {
    thread::spawn(|| {
        let directory = tempfile::tempdir().unwrap();
        std::fs::create_dir(directory.path().join("src")).unwrap();
        let service = WorkspaceService::new(directory.path()).unwrap();
        let mut metadata = UiStateV3::default();
        let mut snapshot = WorkspaceSnapshot::empty(&service).unwrap();
        snapshot.expanded_paths = vec![WorkspaceFileId::new("src").unwrap()];
        register_test_service_snapshot(&mut metadata, &service, snapshot);
        (directory, service, metadata)
    })
    .join()
    .unwrap()
}

fn begin_test_workspace_switch(
    view: &Entity<AppView>,
    cx: &mut VisualTestContext,
) -> crate::domain::workspace::WorkspaceId {
    let target = view.update(cx, |view, _| {
        let active = view.saved.metadata.active_workspace.as_ref().unwrap();
        let project = view.saved.metadata.workspaces[active].project_id.clone();
        view.saved
            .metadata
            .create_workspace(&project, "Target".into())
            .unwrap()
    });
    view.update_in(cx, |view, window, cx| {
        view.prepare_test_workspace_teardown(target.clone(), window, cx)
    });
    drain_until(view, cx, |view, _| {
        view.workspace
            .pending_workspace_switch
            .as_ref()
            .is_some_and(|(id, _)| id == &target)
            || view.saved.metadata.active_workspace.as_ref() == Some(&target)
    });
    target
}

fn close_root_fixture<'a>(
    cx: &'a mut TestAppContext,
    fixture_root: &Path,
) -> (Entity<AppView>, &'a mut VisualTestContext) {
    let captured = Rc::new(RefCell::new(None));
    let result = captured.clone();
    let services =
        minipi_backend::app::AppServices::from_config(minipi_backend::app::StartupConfig {
            metadata_path: fixture_root
                .ancestors()
                .find(|path| path.is_dir())
                .unwrap()
                .join("close-fixture-startup.json"),
            session_root_override: Some(fixture_root.join("sessions")),
        });
    services.metadata_store.save(&UiStateV3::default()).unwrap();
    minipi_backend::app::activate_for_desktop(&services.metadata_store, &services.draft_store)
        .unwrap();
    let (_, visual) = cx.add_window_view(move |window, cx| {
        let view = cx.new(|cx| AppView::test_with_services(window, cx, services));
        *result.borrow_mut() = Some(view.clone());
        Root::new(view, window, cx)
    });
    let view = captured.borrow_mut().take().unwrap();
    (view, visual)
}

fn close_fixture(
    cx: &mut TestAppContext,
) -> (
    tempfile::TempDir,
    Entity<AppView>,
    Entity<FilesSurface>,
    WorkspaceFileId,
    WorkspaceFileId,
    &mut VisualTestContext,
) {
    init_themed_app(cx);
    let directory = tempfile::tempdir().unwrap();
    std::fs::write(directory.path().join("alpha.rs"), "alpha\n").unwrap();
    std::fs::write(directory.path().join("beta.rs"), "beta\n").unwrap();
    let service = WorkspaceService::new(directory.path()).unwrap();
    let (view, cx) = close_root_fixture(cx, directory.path());
    let surface = view.update_in(cx, |view, window, cx| {
        view.saved.startup_metadata_request = None;
        view.saved.metadata_ready = true;
        view.saved.metadata = UiStateV3::default();
        view.saved.persistence = Some(PersistenceCoordinator::new(UiMetadataStore::new(
            directory.path().join("test-ui-state.json"),
        )));
        view.saved.draft_store =
            crate::persistence::DraftStore::new(directory.path().join("drafts"));
        register_test_service(&mut view.saved.metadata, &service);
        view.workspace.workspace_root = Some(service.root().to_path_buf());
        view.workspace.workspace_dock = Some(WorkspaceDock::new(window, cx));
        let surface = cx.new(|cx| {
            FilesSurface::new_manual(service.clone(), "workspace", [], window, cx).unwrap()
        });
        view.install_files_surface(surface.clone(), window, cx);
        surface
    });
    cx.update(|window, cx| {
        register_window_close_handler(view.downgrade(), window, cx);
    });

    let alpha = WorkspaceFileId::new("alpha.rs").unwrap();
    let beta = WorkspaceFileId::new("beta.rs").unwrap();
    for file_id in [&alpha, &beta] {
        surface.update_in(cx, |surface, window, cx| {
            surface.open_file(file_id, window, cx);
            surface.complete_manual_io(window, cx);
        });
        cx.run_until_parked();
        view.update_in(cx, |view, window, cx| {
            view.open_file_panel(&surface, file_id, window, cx);
        });
    }
    surface.update_in(cx, |surface, window, cx| {
        surface.edit_for_test(&alpha, "changed ", window, cx);
        surface.edit_for_test(&beta, "changed ", window, cx);
    });
    (directory, view, surface, alpha, beta, cx)
}

/// Mounts an open, idle session against a real selected test workspace.
/// No Pi process starts: the controller owns a retained resource, and an
/// idle product/native close removes it synchronously.
fn mount_test_session_dock(view: &Entity<AppView>, cx: &mut VisualTestContext) {
    view.update_in(cx, |view, window, cx| {
        assert!(view.saved.metadata.active_workspace.is_some());
        assert!(view.workspace.workspace_root.is_some());
        if view.session_ui.sessions.is_none() {
            view.session_ui.sessions = Some(Rc::new(RefCell::new(SessionController::new(
                RuntimeSupervisor::new(RuntimeSupervisor::default_pi_path()),
                view.workspace
                    .workspace_root
                    .as_ref()
                    .unwrap()
                    .join("sessions"),
            ))));
        }
        view.workspace.workspace_dock = Some(WorkspaceDock::new(window, cx));
        cx.notify();
    });
}

fn open_idle_session(
    view: &Entity<AppView>,
    cx: &mut VisualTestContext,
    root: PathBuf,
    name: &str,
) -> SessionId {
    let id = SessionId::new(name);
    view.update_in(cx, |view, window, cx| {
        if view.saved.metadata.active_workspace.is_none() {
            let service = WorkspaceService::new(&root).unwrap();
            register_test_service(&mut view.saved.metadata, &service);
        }
        view.workspace.workspace_root = Some(root.clone());
        view.workspace.session_root = Some(root.join("sessions"));
        if view.session_ui.sessions.is_none() {
            view.session_ui.sessions = Some(Rc::new(RefCell::new(SessionController::new(
                RuntimeSupervisor::new(RuntimeSupervisor::default_pi_path()),
                root.join("sessions"),
            ))));
        }
        let summary = SessionSummary {
            id: id.clone(),
            session_file: None,
            workspace_root: root,
            name: Some(name.to_owned()),
            first_message: None,
            name_display: None,
            last_activity: 0,
            runtime_state: RuntimeState::Dormant,
            unread_activity: false,
        };
        if let Some(active) = view.saved.metadata.active_workspace.clone()
            && view.saved.metadata.session_owner(&id).is_none()
        {
            view.saved
                .metadata
                .assign_session(&active, id.clone())
                .unwrap();
        }
        view.session_ui.catalog.insert_new(summary.clone());
        view.session_ui
            .sessions
            .as_ref()
            .unwrap()
            .borrow_mut()
            .open_or_focus(summary, window, cx);
    });
    id
}

#[cfg(unix)]
fn fake_pi_for_close(root: &Path) -> PathBuf {
    use std::os::unix::fs::PermissionsExt;

    let script = root.join("fake-pi.sh");
    std::fs::write(
            &script,
            "#!/bin/sh\ndir=$(dirname \"$0\")\nwhile [ \"$#\" -gt 0 ]; do\n  if [ \"$1\" = --session-id ]; then\n    shift\n    id=$1\n    break\n  fi\n  shift\ndone\nprintf '%s' \"$$\" > \"$dir/pid\"\nprintf ready > \"$dir/ready\"\nprintf '%s' \"$$\" > \"$dir/pid-$id\"\nprintf ready > \"$dir/ready-$id\"\ncat >/dev/null\nprintf exited > \"$dir/exited\"\nprintf exited > \"$dir/exited-$id\"\n",
        )
        .unwrap();
    std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
    script
}

/// Gated fake Pi that writes 130 unknown records once released, then exits.
/// `batch-written` marks the last record; `batch-exited` lets a test wait
/// for the whole batch before its first poll.
#[cfg(unix)]
fn fake_pi_for_event_batch(root: &Path) -> PathBuf {
    let script = root.join("batch-pi.sh");
    std::fs::write(
            &script,
            "#!/bin/sh\ndir=$(dirname \"$0\")\nprintf ready > \"$dir/ready-batch\"\nwhile [ ! -f \"$dir/release-batch\" ]; do sleep 0.01; done\ni=0\nwhile [ \"$i\" -lt 130 ]; do printf '{\"type\":\"unknown-batch\",\"n\":%s}\\n' \"$i\"; i=$((i + 1)); done\nprintf done > \"$dir/batch-written\"\nprintf exited > \"$dir/batch-exited\"\n",
        )
        .unwrap();
    std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
    script
}

#[cfg(unix)]
fn fake_pi_for_commands(root: &Path) -> PathBuf {
    let script = root.join("commands-pi.sh");
    // Records every command and defers the clear_queue response until the
    // test creates `release-clear-<session>`. The response echoes the exact
    // request id it received and the id is written to
    // `clear-response-<session>` so tests can verify correlation.
    std::fs::write(
        &script,
        r#"#!/usr/bin/env python3
import json
import pathlib
import sys
import threading
import time

root = pathlib.Path(__file__).parent
args = sys.argv[1:]
session_id = args[args.index('--session-id') + 1]

def log(line):
    with (root / 'commands').open('a') as handle:
        handle.write(line)
    with (root / f'commands-{session_id}').open('a') as handle:
        handle.write(line)

def publish_marker(name, request_id):
    temporary = root / f'{name}.tmp'
    temporary.write_text(request_id)
    temporary.replace(root / name)

def respond_after_release(request_id):
    release = root / f'release-clear-{session_id}'
    while not release.exists():
        time.sleep(0.005)
    publish_marker(f'clear-response-{session_id}', request_id)
    print(json.dumps({
        'type': 'response', 'id': request_id,
        'command': 'clear_queue', 'success': True,
        'data': {'steering': ['queued steer'], 'followUp': ['queued later']},
    }), flush=True)

for line in sys.stdin:
    log(line)
    command = json.loads(line)
    if command.get('type') == 'clear_queue':
        request_id = command['id']
        publish_marker(f'clear-id-{session_id}', request_id)
        threading.Thread(
            target=respond_after_release, args=(request_id,), daemon=True
        ).start()
"#,
    )
    .unwrap();
    std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
    script
}

/// A get_state barrier makes the log assertion wait until Pi has read all
/// earlier commands, rather than racing the process's stdin worker.
#[cfg(unix)]
fn recorded_commands(
    view: &Entity<AppView>,
    cx: &mut VisualTestContext,
    root: &Path,
    id: &SessionId,
) -> Vec<serde_json::Value> {
    let marker = format!("test-barrier-{}", id.0);
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        let result = view.update_in(cx, |view, window, cx| {
            view.poll_updates(window, cx);
            view.session_ui
                .sessions
                .as_ref()
                .unwrap()
                .borrow_mut()
                .send(id, serde_json::json!({"type": "get_state", "id": marker}))
        });
        match result {
            Ok(_) => break,
            Err(crate::ui::sessions::controller::CommandFeedback::Busy) => {
                assert!(Instant::now() < deadline, "barrier was not accepted");
                thread::yield_now();
            }
            Err(error) => panic!("barrier failed: {error:?}"),
        }
    }
    let path = root.join(format!("commands-{}", id.0));
    loop {
        if let Ok(commands) = std::fs::read_to_string(&path) {
            let commands: Vec<serde_json::Value> = commands
                .split_inclusive('\n')
                .filter(|line| line.ends_with('\n'))
                .map(|line| serde_json::from_str(line).expect("valid command JSON"))
                .collect();
            if commands.iter().any(|command| command["id"] == marker) {
                return commands;
            }
        }
        assert!(Instant::now() < deadline, "barrier did not reach fake Pi");
        thread::yield_now();
    }
}

#[cfg(unix)]
fn install_fake_pi(view: &Entity<AppView>, cx: &mut VisualTestContext, root: &Path) {
    let script = fake_pi_for_close(root);
    view.update_in(cx, |view, _, _| {
        assert!(
            view.session_ui
                .sessions
                .as_ref()
                .is_none_or(|sessions| sessions.borrow().open_count() == 0)
        );
        view.session_ui.sessions = Some(Rc::new(RefCell::new(SessionController::new(
            RuntimeSupervisor::new(script),
            root.join("sessions"),
        ))));
    });
}

#[cfg(unix)]
fn install_command_pi(view: &Entity<AppView>, cx: &mut VisualTestContext, root: &Path) {
    let script = fake_pi_for_commands(root);
    view.update_in(cx, |view, _, _| {
        view.session_ui.sessions = Some(Rc::new(RefCell::new(SessionController::new(
            RuntimeSupervisor::new(script),
            root.join("sessions"),
        ))));
    });
}

#[cfg(unix)]
fn drain_until(
    view: &Entity<AppView>,
    cx: &mut VisualTestContext,
    condition: impl Fn(&AppView, &VisualTestContext) -> bool,
) {
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        if view.read_with(cx, |view, _| condition(view, cx)) {
            return;
        }
        assert!(
            Instant::now() < deadline,
            "session did not reach expected state"
        );
        cx.background_executor
            .advance_clock(Duration::from_millis(2));
        run_ready_tasks(cx);
        view.update_in(cx, |view, window, cx| {
            view.poll_updates(window, cx);
        });
        thread::yield_now();
    }
}

#[cfg(unix)]
fn wait_for_file(path: &Path) {
    let deadline = Instant::now() + Duration::from_secs(5);
    while !path.exists() {
        assert!(
            Instant::now() < deadline,
            "missing fake Pi marker: {}",
            path.display()
        );
        thread::yield_now();
    }
}

#[cfg(unix)]
fn attach_fake_pi(view: &Entity<AppView>, cx: &mut VisualTestContext, id: &SessionId, root: &Path) {
    view.update_in(cx, |view, _, cx| {
        view.session_ui
            .sessions
            .as_ref()
            .unwrap()
            .borrow_mut()
            .ensure_runtime(id, cx)
            .unwrap();
    });
    wait_for_file(&root.join(format!("ready-{}", id.0)));
    let resource = view.read_with(cx, |view, _| view.session_resource(id).unwrap());
    let deadline = Instant::now() + Duration::from_secs(5);
    while resource.read_with(cx, |resource, _| resource.runtime_generation()) != Some(1) {
        assert!(
            Instant::now() < deadline,
            "fake Pi generation was not attached"
        );
        view.update_in(cx, |view, _, cx| {
            let mut controller = view.session_ui.sessions.as_ref().unwrap().borrow_mut();
            controller.request_poll();
            controller.drain(cx);
        });
        cx.run_until_parked();
        thread::yield_now();
    }
    resource.update(cx, |resource, _| {
        resource.set_runtime_state(RuntimeState::Running)
    });
}

/// Points the shell at a metadata store whose debounce no test can reach, so
/// the close path is the only way a snapshot can reach disk.
fn install_close_persistence(
    view: &Entity<AppView>,
    cx: &mut VisualTestContext,
    metadata_path: PathBuf,
) -> UiMetadataStore {
    let store = UiMetadataStore::new(metadata_path);
    let coordinator = PersistenceCoordinator::with_debounce(store.clone(), Duration::from_secs(30));
    let root = store.path().ancestors().find(|path| path.is_dir()).unwrap();
    let client_dir = tempfile::Builder::new()
        .prefix("close-client-")
        .tempdir_in(root)
        .unwrap()
        .keep();
    let client_metadata = UiMetadataStore::new(client_dir.join("input.json"));
    let drafts = crate::persistence::DraftStore::for_metadata_path(client_metadata.path());
    let adopted = minipi_backend::app::activate_for_desktop(&client_metadata, &drafts).unwrap();
    let client_store = crate::persistence::ClientPreferenceStore::new(
        crate::persistence::paths_for_metadata_store(&client_metadata),
        adopted.generation,
    );
    client_store.load().unwrap();
    view.update_in(cx, |view, _, _| {
        view.saved.persistence = Some(coordinator);
        view.saved.client_preferences = Some(crate::persistence::ClientPreferenceCoordinator::new(
            client_store.clone(),
        ));
        view.saved.client_preference_store = Some(client_store);
    });
    store
}

/// Opens a close-path window with no mounted files surface and one snapshot
/// already scheduled behind a long debounce. Teal is the default preset;
/// selecting Amber explicitly schedules revision 1 before native close.
fn close_flush_fixture(
    cx: &mut TestAppContext,
    metadata_path: PathBuf,
) -> (Entity<AppView>, UiMetadataStore, &mut VisualTestContext) {
    init_themed_app(cx);
    let (view, cx) = close_root_fixture(cx, metadata_path.parent().unwrap());
    let store = install_close_persistence(&view, cx, metadata_path);
    view.update_in(cx, |view, window, cx| {
        view.saved.startup_metadata_request = None;
        view.saved.metadata_ready = true;
        view.file_ui.files_surface = None;
        view.select_theme_preset(ThemePreset::Amber, window, cx);
    });
    cx.update(|window, cx| {
        register_window_close_handler(view.downgrade(), window, cx);
    });
    (view, store, cx)
}

/// Builds a window reset to its pre-startup state so a test can feed a
/// controlled startup resolution into `apply_startup_metadata`.
///
/// `add_window_view` already parked the real startup load, so clearing the
/// fields here removes whatever the real metadata happened to mount before
/// the test applies its own resolution.
fn startup_fixture(
    cx: &mut TestAppContext,
    metadata_path: PathBuf,
) -> (Entity<AppView>, UiMetadataStore, &mut VisualTestContext) {
    init_themed_app(cx);
    let (view, cx) = cx.add_window_view(crate::ui::test_support::app::new_isolated_app);
    let store = UiMetadataStore::new(metadata_path);
    view.update_in(cx, |view, _, _| {
        view.saved.startup_metadata_request = Some(1);
        view.saved.metadata_ready = false;
        view.saved.backend_owner = None;
        view.saved.client_preferences = None;
        view.saved.client_preference_store = None;
        view.file_ui.files_surface = None;
        view.file_ui._files_expansion_subscription = None;
        view.file_ui._files_surface_observer = None;
        view.saved.metadata = UiStateV3::default();
        view.workspace.workspace_root = None;
        view.workspace.session_root = None;
        view.session_ui.catalog = Default::default();
        view.session_ui.sessions = None;
        view.session_ui.bound_panels.clear();
        view.shell.clear_banner();
        view.saved.persistence = Some(PersistenceCoordinator::with_debounce(
            store.clone(),
            Duration::from_secs(30),
        ));
    });
    (view, store, cx)
}

/// Puts `AppView` back into its startup window.
///
/// `TestAppContext::add_window_view` parks the executor while it builds the
/// window, so the real startup load has already finished by the time a test
/// receives the view. Re-arming the pending request is what lets the close
/// path be exercised with startup still in flight.
fn arm_pending_startup(view: &Entity<AppView>, cx: &mut VisualTestContext) {
    view.update_in(cx, |view, _, _| {
        view.saved.startup_metadata_request = Some(1);
        view.saved.metadata_ready = false;
        view.file_ui.files_surface = None;
    });
}

mod appearance;
mod background;
mod chrome;
mod client_preferences;
mod close;
mod file_opening;
mod files;
mod locale;
mod multi_stream;
mod notices;
mod persistence;
mod session_opening;
mod session_restore;
mod sessions;
mod startup;
mod stream_window_layout;
mod workspace;
