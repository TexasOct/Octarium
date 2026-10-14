//! Production shell input joined to the retained opening workers.
use super::{
    AppView, Entity, Rc, RefCell, Root, RuntimeSupervisor, SessionController, SessionId,
    TestAppContext, UiMetadataStore, UiStateV3, VisualTestContext, WorkspaceService,
    init_themed_app, register_test_service,
};
use crate::domain::{RuntimeState, SessionSummary};
use crate::pi::offline::OfflineSettings;
use crate::ui::sessions::controller::OpeningJobs as Jobs;
use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{AppContext as _, px};
use serde_json::json;
use std::sync::Arc;

/// Every test owns restoration beyond its fixture and window lifetimes.
struct ToolkitLocaleGuard(String);

impl ToolkitLocaleGuard {
    fn capture() -> Self {
        Self(gpui_kit::component::locale().to_string())
    }
}

impl Drop for ToolkitLocaleGuard {
    fn drop(&mut self) {
        gpui_kit::component::set_locale(&self.0);
        assert_eq!(gpui_kit::component::locale().to_string(), self.0);
    }
}

fn catalog() -> OfflineSettings {
    serde_json::from_value(json!({
        "models":[
            {"provider":"p","id":"a","name":"Model A","reasoning":true},
            {"provider":"p","id":"b","name":"Model B","reasoning":true}
        ],
        "capabilities":[
            {"model":{"provider":"p","modelId":"a"},"levels":["off","low","high","max"],"defaultThinking":"high","continuationThinking":"low","isVirtual":false},
            {"model":{"provider":"p","modelId":"b"},"levels":["off","low"],"defaultThinking":"low","continuationThinking":"off","isVirtual":false}
        ],
        "default":{"model":{"provider":"p","modelId":"b"},"thinking":"low"}
    })).unwrap()
}

fn frames(cx: &mut VisualTestContext) {
    for _ in 0..3 {
        cx.update(|window, cx| window.simulate_next_frame(cx));
        cx.update(|window, cx| window.render_frame(cx));
        cx.run_until_parked();
    }
}

/// Complete a real queued job on an OS thread, then let AppView apply its result.
fn job(
    jobs: &Jobs,
    index: usize,
    view: &Entity<AppView>,
    cx: &mut VisualTestContext,
) -> Vec<(SessionId, Vec<usize>)> {
    job_observed(jobs, index, view, cx, None).0
}

fn job_observed(
    jobs: &Jobs,
    index: usize,
    view: &Entity<AppView>,
    cx: &mut VisualTestContext,
    tail: Option<(&SessionId, usize)>,
) -> (Vec<(SessionId, Vec<usize>)>, Vec<serde_json::Value>) {
    let job = jobs.lock().unwrap().remove(index).expect("queued I/O job");
    std::thread::spawn(job).join().unwrap();
    view.read_with(cx, |view, _| {
        assert!(view.background.session_wake.deliver_worker_wake());
    });
    super::run_ready_tasks(cx);
    let mut painted = Vec::new();
    let mut observations = Vec::new();
    for _ in 0..3 {
        for next in [true, false] {
            let panels = view.read_with(cx, |view, cx| {
                let owner = view.session_ui.sessions.as_ref().unwrap().borrow();
                owner
                    .open_ids()
                    .into_iter()
                    .map(|id| {
                        let panel = owner.panel(&id).unwrap().clone();
                        let before = panel.read(cx).opening_painted_rows().len();
                        (id, panel, before)
                    })
                    .collect::<Vec<_>>()
            });
            cx.update(|window, cx| {
                if next {
                    window.simulate_next_frame(cx);
                } else {
                    window.render_frame(cx);
                }
            });
            cx.run_until_parked();
            for (id, panel, before) in panels {
                let rows = panel.read_with(cx, |panel, _| panel.opening_painted_rows());
                if rows.len() > before {
                    if let Some((target, tail_row)) = tail.filter(|(target, _)| *target == &id) {
                        let viewport = panel.read_with(cx, |panel, cx| panel.opening_viewport(cx));
                        let bounds = cx.update(|window, _| {
                            window.find(format!("session-row-{tail_row}")).bounds()
                        });
                        assert!(
                            bounds.intersects(&viewport),
                            "every populated history frame must expose the tail"
                        );
                        observations.push(json!({"sessionId":target.0,"frame":observations.len(),
                            "firstPopulatedFrame":observations.is_empty(),"rows":rows[before..],
                            "tailRow":tail_row,"tailBounds":format!("{bounds:?}"),
                            "viewport":format!("{viewport:?}"),"intersects":true}));
                    }
                    painted.push((id, rows[before..].to_vec()));
                }
            }
        }
    }
    (painted, observations)
}

fn fixture<'a>(
    cx: &'a mut TestAppContext,
    root: &std::path::Path,
    reader: crate::pi::offline::OfflineReader,
    saved: Option<SessionSummary>,
) -> (Entity<AppView>, Jobs, &'a mut VisualTestContext) {
    init_themed_app(cx);
    let service = WorkspaceService::new(root).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        let script = root.join("fixture-pi");
        std::fs::write(&script, r##"#!/usr/bin/env node
const fs = require('fs');
const readline = require('readline');
const args = process.argv.slice(2);
const value = name => args[args.indexOf(name) + 1];
const saved = args.includes('--session') ? value('--session') : null;
const id = saved ? JSON.parse(fs.readFileSync(saved, 'utf8').split('\n')[0]).id : value('--session-id');
fs.appendFileSync('starts', 'start\n');
fs.writeFileSync('argv', args.join('\n') + '\n');
fs.writeFileSync('cwd', process.cwd() + '\n');
const finish = () => { fs.writeFileSync('exited', 'exited'); process.exit(0); };
process.on('SIGTERM', finish);
const input = readline.createInterface({input: process.stdin});
input.on('close', finish);
input.on('line', line => {
    fs.appendFileSync('commands', line + '\n');
    const command = JSON.parse(line);
    let data;
    if (command.type === 'get_state') {
        data = {sessionId: id, model: {provider: value('--provider'), id: value('--model'), name: 'Fixture selected model', reasoning: true}, thinkingLevel: value('--thinking'), isStreaming: false, isCompacting: false};
    } else if (command.type === 'get_entries') {
        let entries = saved ? fs.readFileSync(saved, 'utf8').trim().split('\n').slice(1).map(JSON.parse) : [];
        if (fs.existsSync('sync-entries.json')) entries = entries.concat(JSON.parse(fs.readFileSync('sync-entries.json', 'utf8')));
        const leafId = entries.length ? entries[entries.length - 1].id : null;
        if (command.since) entries = entries.slice(entries.findIndex(entry => entry.id === command.since) + 1);
        data = {entries, leafId};
    }
    console.log(JSON.stringify({type: 'response', id: command.id, command: command.type, success: true, data}));
});
"##).unwrap();
        std::fs::set_permissions(script, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    let captured = Rc::new(RefCell::new(None));
    let capture = captured.clone();
    let jobs = Jobs::default();
    let queued = jobs.clone();
    let mut metadata = UiStateV3 {
        locale_override: Some("en-US".into()),
        ..UiStateV3::default()
    };
    register_test_service(&mut metadata, &service);
    if let Some(summary) = &saved {
        use crate::workspaces::dock::{PanelSnapshot, PanelSnapshotInfo, encode_panel_snapshot};
        let active = metadata.active_workspace.clone().unwrap();
        metadata
            .assign_session(&active, summary.id.clone())
            .unwrap();
        let snapshot = metadata.snapshots.get_mut(&active).unwrap();
        snapshot.dock.center.children = vec![PanelSnapshot {
            panel_name: "TabPanel".into(),
            children: vec![encode_panel_snapshot(
                &crate::domain::workspace::WorkspacePanelPayload::Session(summary.id.clone()),
            )],
            info: PanelSnapshotInfo::Tabs { active_index: 0 },
        }];
        snapshot.dock.center.info = PanelSnapshotInfo::Stack {
            sizes: vec![600.],
            axis: 0,
        };
    }
    let store = UiMetadataStore::new(root.join("ui-state.json"));
    store.save(&metadata).unwrap();
    let services =
        minipi_backend::app::AppServices::from_config(minipi_backend::app::StartupConfig {
            session_root_override: Some(root.join("sessions")),
            metadata_path: store.path().to_path_buf(),
        });
    minipi_backend::app::activate_for_desktop(&services.metadata_store, &services.draft_store)
        .unwrap();
    let executable = root.join("fixture-pi");
    let (_, cx) = cx.add_window_view(move |window, cx| {
        let view = cx.new(|cx| {
            let mut view = AppView::with_services(window, cx, services);
            view.opening_controller_factory = Some(Box::new(move |root| {
                SessionController::with_opening_io(
                    RuntimeSupervisor::new(executable),
                    root,
                    reader,
                    queued,
                )
            }));
            if let Some(summary) = saved {
                view.session_ui.catalog.insert_new(summary);
            }
            view
        });
        *capture.borrow_mut() = Some(view.clone());
        Root::new(view, window, cx)
    });
    let view = captured.borrow_mut().take().unwrap();
    assert!(view.read_with(cx, |view, _| view.saved.metadata_ready));
    // The explicit queued-job fixture owns history/catalog chronology. Its
    // separate workspace discovery still settles through the real producer.
    super::close::backend_wait(&view, cx, |view, _| !view.workspace.catalog_pending);
    cx.simulate_resize(gpui_kit::size(px(1536.), px(1000.)));
    frames(cx);
    (view, jobs, cx)
}

fn current(view: &Entity<AppView>, cx: &VisualTestContext) -> SessionId {
    view.read_with(cx, |view, _| {
        view.session_ui
            .sessions
            .as_ref()
            .unwrap()
            .borrow()
            .focused()
            .unwrap()
            .clone()
    })
}

fn archive_case(root: &std::path::Path, name: &str, receipt: serde_json::Value) {
    let Some(output) = std::env::var_os("MINIPI_OPENING_EVIDENCE_DIR") else {
        return;
    };
    let output = std::path::PathBuf::from(output).join(name);
    std::fs::create_dir_all(&output).unwrap();
    for file in [
        "saved.jsonl",
        "fixture-pi",
        "argv",
        "cwd",
        "commands",
        "starts",
        "exited",
        "sync-entries.json",
    ] {
        if root.join(file).exists() {
            std::fs::copy(root.join(file), output.join(file)).unwrap();
        }
    }
    std::fs::write(
        output.join("receipt.json"),
        serde_json::to_vec_pretty(&receipt).unwrap(),
    )
    .unwrap();
}

fn pump_until(
    view: &Entity<AppView>,
    jobs: &Jobs,
    cx: &mut VisualTestContext,
    condition: impl Fn(&VisualTestContext) -> bool,
) {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
    loop {
        if condition(cx) {
            return;
        }
        assert!(
            std::time::Instant::now() < deadline,
            "production worker result did not arrive"
        );
        if !jobs.lock().unwrap().is_empty() {
            job(jobs, 0, view, cx);
        } else {
            view.read_with(cx, |view, _| {
                view.background.session_wake.deliver_worker_wake()
            });
            super::run_ready_tasks(cx);
            frames(cx);
            std::thread::yield_now();
        }
    }
}

fn close_runtime(view: &Entity<AppView>, jobs: &Jobs, id: &SessionId, cx: &mut VisualTestContext) {
    view.update_in(cx, |view, _, cx| {
        view.request_session_close(id, cx);
    });
    frames(cx);
    cx.update(|window, cx| {
        if window.try_find("dialog").is_some() {
            assert_eq!(
                view.read(cx).shutdown.product_close_decision.as_ref(),
                Some(id)
            );
            window.within("dialog").click("ok", cx);
        }
    });
    frames(cx);
    pump_until(view, jobs, cx, |cx| {
        !view.read_with(cx, |view, _| {
            view.session_ui
                .sessions
                .as_ref()
                .unwrap()
                .borrow()
                .is_open(id)
        })
    });
}

#[cfg(unix)]
fn liveness_source_argument(args: &[&str]) -> String {
    use std::os::unix::fs::PermissionsExt as _;
    assert_eq!(args[4], "--extension");
    let path = std::path::Path::new(args[5]);
    assert!(path.is_absolute());
    assert_eq!(path.file_name().unwrap(), "app-bridge.ts");
    let source = std::fs::read_to_string(path).unwrap();
    assert!(source.contains("import liveness from './liveness.ts'"));
    assert!(source.contains("import subagents from './subagents_bridge.ts'"));
    assert!(source.contains("liveness(pi); subagents(pi);"));
    let liveness = path.parent().unwrap().join("liveness.ts");
    let subagents = path.parent().unwrap().join("subagents_bridge.ts");
    let source = std::fs::read_to_string(&liveness).unwrap();
    assert!(source.contains("@agegr/pi-web/session-liveness/v1"));
    assert!(source.contains("minipi-session-liveness"));
    assert!(
        std::fs::read_to_string(&subagents)
            .unwrap()
            .contains("subagents:rpc:v1:request")
    );
    for sibling in [&liveness, &subagents] {
        assert_eq!(
            std::fs::metadata(sibling).unwrap().permissions().mode() & 0o777,
            0o600
        );
    }
    assert_eq!(
        std::fs::metadata(path).unwrap().permissions().mode() & 0o777,
        0o600
    );
    assert_eq!(
        std::fs::metadata(path.parent().unwrap())
            .unwrap()
            .permissions()
            .mode()
            & 0o777,
        0o700
    );
    args[5].to_owned()
}

fn choose_a(view: &Entity<AppView>, jobs: &Jobs, cx: &mut VisualTestContext) {
    cx.update(|window, cx| window.click("session-model-context", cx));
    frames(cx);
    let id = current(view, cx);
    for _ in 0..4 {
        if !view.read_with(cx, |view, cx| {
            view.session_resource(&id)
                .unwrap()
                .read(cx)
                .settings
                .catalog_loading
        }) {
            break;
        }
        job(jobs, 0, view, cx);
    }
    cx.update(|window, cx| {
        assert!(window.find("session-model-popup").visible());
        window.input("Model A", cx);
    });
    frames(cx);
    cx.update(|window, _| {
        assert!(window.find("session-model-option-1-p-a").visible());
        assert!(window.try_find("session-model-option-1-p-b").is_none());
    });
    cx.simulate_keystrokes("down enter");
    frames(cx);
    cx.update(|window, cx| window.click("session-thinking-level", cx));
    frames(cx);
    cx.update(|window, cx| window.within("popup-menu").click(3usize, cx));
    frames(cx);
}

#[gpui_kit::test]
fn dormant_shell_choices_are_independent_and_preserve_drafts(cx: &mut TestAppContext) {
    let _locale_guard = ToolkitLocaleGuard::capture();
    let directory = tempfile::tempdir().unwrap();
    let calls = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let count = calls.clone();
    let (view, jobs, cx) = fixture(
        cx,
        directory.path(),
        Arc::new(move |_| {
            count.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            Ok(catalog())
        }),
        None,
    );
    cx.update(|window, cx| window.click("new-session", cx));
    frames(cx);
    let a = current(&view, cx);
    while !jobs.lock().unwrap().is_empty() {
        job(&jobs, 0, &view, cx);
    }
    let resource = view.read_with(cx, |view, _| view.session_resource(&a).unwrap());
    // Queue drafts are initial fixture state; model/thinking interaction must retain them.
    resource.update(cx, |resource, _| {
        resource.drafts_mut().steer = "steer A\n中文".into();
        resource.drafts_mut().follow_up = "follow A\nsecond".into();
    });
    let input = cx.update(|window, _| {
        let bounds = window.find("session-composer-column").bounds();
        gpui_kit::point(bounds.center().x, bounds.top() + px(20.))
    });
    cx.simulate_click(input, Default::default());
    cx.update(|window, cx| window.input("prompt A exact", cx));
    frames(cx);
    choose_a(&view, &jobs, cx);
    resource.read_with(cx, |r, _| {
        let selection = r.settings.displayed().unwrap();
        assert_eq!(selection.model.as_ref().unwrap().identity().id, "a");
        assert_eq!(selection.thinking_level.as_ref().unwrap().as_str(), "max");
        assert!(!r.has_runtime());
        assert_eq!(r.drafts().prompt, "prompt A exact");
        assert_eq!(r.drafts().steer, "steer A\n中文");
        assert_eq!(r.drafts().follow_up, "follow A\nsecond");
    });
    cx.update(|window, cx| window.click("new-session", cx));
    frames(cx);
    let b = current(&view, cx);
    assert_ne!(a, b);
    while !jobs.lock().unwrap().is_empty() {
        job(&jobs, 0, &view, cx);
    }
    let other = view.read_with(cx, |view, _| view.session_resource(&b).unwrap());
    choose_model_b_and_off(&view, &jobs, cx);
    other.read_with(cx, |r, _| {
        assert_eq!(
            r.settings
                .displayed()
                .unwrap()
                .model
                .as_ref()
                .unwrap()
                .identity()
                .id,
            "b"
        );
        assert_eq!(
            r.settings
                .displayed()
                .unwrap()
                .thinking_level
                .as_ref()
                .unwrap()
                .as_str(),
            "off"
        );
        assert!(!r.has_runtime());
    });
    assert!(!directory.path().join("sessions").exists());
    assert_eq!(calls.load(std::sync::atomic::Ordering::SeqCst), 4);
    assert_eq!(
        resource.read_with(cx, |r, _| r.drafts().prompt.clone()),
        "prompt A exact"
    );
    let b_panel = view.read_with(cx, |view, _| {
        view.session_ui
            .sessions
            .as_ref()
            .unwrap()
            .borrow()
            .panel(&b)
            .unwrap()
            .clone()
    });
    cx.update(|window, cx| window.within("tab-bar").click(0usize, cx));
    frames(cx);
    cx.update(|window, cx| window.click("session-model-context", cx));
    frames(cx);
    cx.simulate_keystrokes("escape");
    frames(cx);
    cx.update(|window, cx| window.click(("workspace-tab-close", b_panel.entity_id()), cx));
    frames(cx);
    // Finish A's popup Refresh after closure; its defaults must not replace
    // either explicit choice or any retained draft.
    while !jobs.lock().unwrap().is_empty() {
        job(&jobs, 0, &view, cx);
    }
    assert_eq!(calls.load(std::sync::atomic::Ordering::SeqCst), 5);
    assert!(!view.read_with(cx, |view, _| {
        view.session_ui
            .sessions
            .as_ref()
            .unwrap()
            .borrow()
            .is_open(&b)
    }));
    assert_eq!(
        view.read_with(cx, |view, _| view.session_resource(&a).unwrap().entity_id()),
        resource.entity_id()
    );
    resource.read_with(cx, |r, _| {
        assert_eq!(
            r.settings
                .displayed()
                .unwrap()
                .model
                .as_ref()
                .unwrap()
                .identity()
                .id,
            "a"
        );
        assert_eq!(
            r.settings
                .displayed()
                .unwrap()
                .thinking_level
                .as_ref()
                .unwrap()
                .as_str(),
            "max"
        );
        assert_eq!(r.drafts().prompt, "prompt A exact");
        assert_eq!(r.drafts().steer, "steer A\n中文");
        assert_eq!(r.drafts().follow_up, "follow A\nsecond");
    });
    assert!(!directory.path().join("starts").exists());
    archive_case(
        directory.path(),
        "dormant-choices",
        json!({"a":a.0,"b":b.0,"aResource":format!("{:?}", resource.entity_id()),"catalogCalls":calls.load(std::sync::atomic::Ordering::SeqCst),"starts":0,"drafts":{"prompt":"prompt A exact","steer":"steer A\n中文","followUp":"follow A\nsecond"}}),
    );
}

fn choose_model_b_and_off(view: &Entity<AppView>, jobs: &Jobs, cx: &mut VisualTestContext) {
    cx.update(|window, cx| window.click("session-model-context", cx));
    frames(cx);
    while !jobs.lock().unwrap().is_empty() {
        job(jobs, 0, view, cx);
    }
    cx.update(|window, cx| window.click("session-model-option-1-p-b", cx));
    frames(cx);
    cx.update(|window, cx| window.click("session-thinking-level", cx));
    frames(cx);
    cx.update(|window, cx| window.within("popup-menu").click(0usize, cx));
    frames(cx);
}

#[gpui_kit::test]
#[cfg(unix)]
fn saved_worker_paints_tail_before_catalog_and_wheel_pauses(cx: &mut TestAppContext) {
    let _locale_guard = ToolkitLocaleGuard::capture();
    saved_order(cx, false);
}

#[gpui_kit::test]
#[cfg(unix)]
fn saved_worker_paints_tail_after_catalog_and_wheel_pauses(cx: &mut TestAppContext) {
    let _locale_guard = ToolkitLocaleGuard::capture();
    saved_order(cx, true);
}

#[cfg(unix)]
fn saved_order(cx: &mut TestAppContext, catalog_first: bool) {
    let directory = tempfile::tempdir().unwrap();
    let id = SessionId::new("saved-opening");
    let path = directory.path().join("saved.jsonl");
    let mut bytes = format!(
        "{}\n",
        json!({"type":"session","version":3,"id":id.0,"cwd":directory.path()})
    );
    bytes.push_str(&format!(
        "{}\n",
        json!({"type":"model_change","id":"model","parentId":null,"provider":"p","modelId":"a"})
    ));
    bytes.push_str(&format!("{}\n", json!({"type":"thinking_level_change","id":"level","parentId":"model","thinkingLevel":"high"})));
    for index in 0..160 {
        let parent = if index == 0 {
            "level".into()
        } else {
            format!("m{}", index - 1)
        };
        bytes.push_str(&format!("{}\n", json!({"type":"message","id":format!("m{index}"),"parentId":parent,
            "message":{"role":"assistant","content":[{"type":"text","text":format!("History {index}: {}", "saved conversation ".repeat(12))}]}})));
    }
    std::fs::write(&path, &bytes).unwrap();
    let source_modified = std::fs::metadata(&path).unwrap().modified().unwrap();
    let (view, jobs, cx) = fixture(
        cx,
        directory.path(),
        Arc::new(|_| Ok(catalog())),
        Some(SessionSummary {
            id: id.clone(),
            session_file: Some(path.clone()),
            workspace_root: directory.path().to_path_buf(),
            name: Some("Saved opening".into()),
            first_message: None,
            name_display: None,
            last_activity: 0,
            runtime_state: RuntimeState::Dormant,
            unread_activity: false,
        }),
    );
    frames(cx);
    if catalog_first {
        job(&jobs, 1, &view, cx);
        assert!(view.read_with(cx, |view, cx| {
            view.session_resource(&id)
                .unwrap()
                .read(cx)
                .conversation()
                .timeline
                .is_empty()
        }));
    }
    let (opening_frames, tail_observations) = job_observed(&jobs, 0, &view, cx, Some((&id, 161)));
    assert!(!tail_observations.is_empty());
    let resource = view.read_with(cx, |view, _| view.session_resource(&id).unwrap());
    let history_frames: Vec<_> = opening_frames
        .iter()
        .filter(|(painted_id, _)| painted_id == &id)
        .map(|(_, rows)| rows.clone())
        .collect();
    assert!(!history_frames.is_empty());
    for rows in &history_frames {
        assert!(
            rows.contains(&161),
            "each initial history frame paints its tail: {rows:?}"
        );
        assert!(rows.iter().all(|index| *index > 2));
    }
    assert!(!resource.read_with(cx, |r, _| r.has_runtime()));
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
    let viewport = panel.read_with(cx, |panel, cx| panel.opening_viewport(cx));
    let painted = panel.read_with(cx, |panel, _| panel.opening_painted_rows());
    assert!(painted.contains(&161));
    assert!(
        painted.iter().all(|row| *row > 2),
        "every initial history paint stays at the tail: {painted:?}"
    );
    cx.update(|window, _| {
        assert!(
            window
                .find("session-row-161")
                .bounds()
                .intersects(&viewport)
        );
        assert!(window.try_find("session-row-2").is_none());
    });
    cx.simulate_event(gpui_kit::ScrollWheelEvent {
        position: viewport.center(),
        delta: gpui_kit::ScrollDelta::Pixels(gpui_kit::point(px(0.), px(500.))),
        ..Default::default()
    });
    frames(cx);
    let paused = panel.read_with(cx, |panel, cx| panel.locale_stream_probe(cx));
    assert!(!paused.3);
    if !catalog_first {
        job(&jobs, 0, &view, cx);
    }
    assert_eq!(
        panel.read_with(cx, |panel, cx| panel.locale_stream_probe(cx)),
        paused
    );
    resource.read_with(cx, |r, _| {
        assert_eq!(
            r.settings
                .displayed()
                .unwrap()
                .model
                .as_ref()
                .unwrap()
                .identity()
                .id,
            "a"
        );
        assert_eq!(
            r.settings
                .displayed()
                .unwrap()
                .thinking_level
                .as_ref()
                .unwrap()
                .as_str(),
            "high"
        );
        assert_eq!(r.conversation().last_entry_id.as_deref(), Some("m159"));
        let expected: Vec<serde_json::Value> = bytes
            .lines()
            .skip(1)
            .map(|line| serde_json::from_str(line).unwrap())
            .collect();
        assert_eq!(
            r.conversation()
                .history_entries
                .iter()
                .map(|entry| entry.raw.clone())
                .collect::<Vec<_>>(),
            expected
        );
    });
    let scroller_id = panel.read_with(cx, |panel, _| panel.scroller().entity_id());
    let anchor_bounds =
        cx.update(|window, _| window.find(format!("session-row-{}", paused.1)).bounds());
    cx.update(|window, cx| window.click("new-session", cx));
    frames(cx);
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
    while !jobs.lock().unwrap().is_empty() {
        assert!(std::time::Instant::now() < deadline);
        job(&jobs, 0, &view, cx);
    }
    cx.update(|window, cx| window.within("tab-bar").click(0usize, cx));
    frames(cx);
    assert_eq!(
        panel.read_with(cx, |panel, cx| panel.locale_stream_probe(cx)),
        paused
    );
    assert_eq!(
        panel.read_with(cx, |panel, _| panel.scroller().entity_id()),
        scroller_id
    );
    assert_eq!(
        view.read_with(cx, |view, _| view
            .session_resource(&id)
            .unwrap()
            .entity_id()),
        resource.entity_id()
    );
    assert_eq!(
        cx.update(|window, _| window.find(format!("session-row-{}", paused.1)).bounds()),
        anchor_bounds
    );
    assert!(!directory.path().join("starts").exists());
    assert_eq!(std::fs::read_to_string(path).unwrap(), bytes);
    // The actual first Send attaches the runtime. Its ordinary initial
    // get_entries synchronization supplies an appended source while paused.
    let sync = json!({"type":"message","id":"m160","parentId":"m159","message":{"role":"assistant","content":[{"type":"text","text":"new runtime history exact\n中文"}]}});
    std::fs::write(
        directory.path().join("sync-entries.json"),
        format!("[{sync}]"),
    )
    .unwrap();
    let input = cx.update(|window, _| {
        let bounds = window.find("session-composer-column").bounds();
        gpui_kit::point(bounds.center().x, bounds.top() + px(20.))
    });
    cx.simulate_click(input, Default::default());
    cx.update(|window, cx| window.input("continue with recorded parameters", cx));
    frames(cx);
    cx.update(|window, cx| window.click("session-composer-send", cx));
    frames(cx);
    pump_until(&view, &jobs, cx, |cx| {
        resource.read_with(cx, |r, _| {
            r.conversation().last_entry_id.as_deref() == Some("m160")
        })
    });
    let synced = panel.read_with(cx, |panel, cx| panel.locale_stream_probe(cx));
    assert_eq!(
        (synced.1, synced.2, synced.3),
        (paused.1, paused.2, paused.3)
    );
    assert_eq!(&synced.0[..paused.0.len()], paused.0.as_slice());
    assert_eq!(
        cx.update(|window, _| window.find(format!("session-row-{}", paused.1)).bounds()),
        anchor_bounds
    );
    resource.read_with(cx, |r, _| {
        assert_eq!(r.conversation().history_entries.len(), 163);
        assert_eq!(r.conversation().history_entries.last().unwrap().raw, sync);
        let original: Vec<serde_json::Value> = bytes
            .lines()
            .skip(1)
            .map(|line| serde_json::from_str(line).unwrap())
            .collect();
        assert_eq!(
            r.conversation().history_entries[..162]
                .iter()
                .map(|entry| entry.raw.clone())
                .collect::<Vec<_>>(),
            original
        );
        assert_eq!(
            r.settings
                .displayed()
                .unwrap()
                .model
                .as_ref()
                .unwrap()
                .identity()
                .id,
            "a"
        );
        assert_eq!(
            r.settings
                .displayed()
                .unwrap()
                .thinking_level
                .as_ref()
                .unwrap()
                .as_str(),
            "high"
        );
    });
    let argv = std::fs::read_to_string(directory.path().join("argv")).unwrap();
    let arguments = argv.lines().collect::<Vec<_>>();
    let bridge = liveness_source_argument(&arguments);
    assert_eq!(
        arguments,
        [
            "--mode",
            "rpc",
            "--session-dir",
            directory.path().join("sessions").to_str().unwrap(),
            "--extension",
            bridge.as_str(),
            "--session",
            directory.path().join("saved.jsonl").to_str().unwrap(),
            "--provider",
            "p",
            "--model",
            "a",
            "--thinking",
            "high",
        ]
    );
    assert_eq!(
        std::fs::read_to_string(directory.path().join("saved.jsonl")).unwrap(),
        bytes
    );
    assert_eq!(
        std::fs::metadata(directory.path().join("saved.jsonl"))
            .unwrap()
            .modified()
            .unwrap(),
        source_modified
    );
    close_runtime(&view, &jobs, &id, cx);
    assert!(directory.path().join("exited").exists());
    archive_case(
        directory.path(),
        if catalog_first {
            "catalog-first"
        } else {
            "history-first"
        },
        json!({"sessionId":id.0,"resource":format!("{:?}", resource.entity_id()),"scroller":format!("{scroller_id:?}"),"initialPaint":painted,"historyFrames":history_frames,"tailObservations":tail_observations,"paused":{"index":paused.1,"offset":format!("{:?}",paused.2),"following":paused.3},"syncedCursor":"m160","argv":argv.lines().collect::<Vec<_>>()}),
    );
}

#[gpui_kit::test]
fn dormant_retry_uses_real_readers_and_keeps_drafts_in_both_locales(cx: &mut TestAppContext) {
    let _locale_guard = ToolkitLocaleGuard::capture();
    retry_locale(cx, 1);
    retry_locale(cx, 2);
}

fn retry_locale(cx: &mut TestAppContext, final_locale_index: usize) {
    let directory = tempfile::tempdir().unwrap();
    let id = SessionId::new("retry-opening");
    let path = directory.path().join("saved.jsonl");
    let broken = format!(
        "{}\n{{broken\n",
        json!({"type":"session","version":3,"id":id.0,"cwd":directory.path()})
    );
    std::fs::write(&path, &broken).unwrap();
    let calls = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let count = calls.clone();
    let (view, jobs, cx) = fixture(
        cx,
        directory.path(),
        Arc::new(move |_| {
            if count.fetch_add(1, std::sync::atomic::Ordering::SeqCst) == 0 {
                Err("isolated catalog read failed".into())
            } else {
                Ok(catalog())
            }
        }),
        Some(SessionSummary {
            id: id.clone(),
            session_file: Some(path.clone()),
            workspace_root: directory.path().to_path_buf(),
            name: Some("Retry opening".into()),
            first_message: None,
            name_display: None,
            last_activity: 0,
            runtime_state: RuntimeState::Dormant,
            unread_activity: false,
        }),
    );
    while !jobs.lock().unwrap().is_empty() {
        job(&jobs, 0, &view, cx);
    }
    // The failed catalog read surfaces as a Stream diagnostic whose own row
    // carries the retry affordance the removed composer footer used to own.
    let panel = view
        .read_with(cx, |view, _| {
            view.session_ui
                .sessions
                .as_ref()
                .and_then(|controller| controller.borrow().panel(&id).cloned())
        })
        .expect("session panel is bound after opening");
    // The broken history and the failed catalog read each surface a
    // diagnostic; only the retryable model-discovery one carries a Retry.
    let diagnostic_keys = panel.read_with(cx, |panel, _| {
        vec![
            panel.locale_disclosure_probe(0, 0),
            panel.locale_disclosure_probe(1, 0),
        ]
    });
    let display_key = cx
        .update(|window, _| {
            diagnostic_keys
                .iter()
                .find(|display| {
                    window
                        .try_find(format!("{display}-diagnostic-retry"))
                        .is_some()
                })
                .cloned()
        })
        .expect("the retryable model-discovery diagnostic is rendered");
    let retry_id = format!("{display_key}-diagnostic-retry");
    let resource = view.read_with(cx, |view, _| view.session_resource(&id).unwrap());
    resource.update(cx, |r, _| {
        r.drafts_mut().steer = "retry steer exact".into();
        r.drafts_mut().follow_up = "retry follow exact".into();
    });
    let input = cx.update(|window, _| {
        let bounds = window.find("session-composer-column").bounds();
        gpui_kit::point(bounds.center().x, bounds.top() + px(20.))
    });
    cx.simulate_click(input, Default::default());
    cx.update(|window, cx| window.input("retry prompt exact", cx));
    frames(cx);
    cx.update(|window, cx| window.click("settings", cx));
    frames(cx);
    cx.update(|window, cx| window.click("settings-page-language", cx));
    frames(cx);
    for locale_index in [3 - final_locale_index, final_locale_index] {
        cx.update(|window, cx| window.click("locale-selector", cx));
        frames(cx);
        cx.update(|window, cx| window.within("popup-menu").click(locale_index, cx));
        frames(cx);
        cx.update(|window, _| {
            assert_eq!(
                window.find("locale-selector").label(),
                Some(if locale_index == 2 {
                    "语言"
                } else {
                    "Language"
                })
            );
            // The composer footer is gone, so none of its selectors exist.
            assert!(window.try_find("session-settings-status").is_none());
            assert!(window.try_find("session-settings-retry").is_none());
            assert!(window.try_find("session-settings-message").is_none());
            // The Stream diagnostic row owns the localized failure text and a
            // real Retry button, and never claims a Last Known footer.
            let retry = window.find(retry_id.clone());
            assert_eq!(retry.role(), Some(gpui_kit::Role::Button));
            assert_eq!(
                retry.label(),
                Some(if locale_index == 2 { "重试" } else { "Retry" })
            );
            let row = window.within(display_key.clone());
            let content = row.find("session-diagnostic-content");
            let content_label = content.label().unwrap_or_default();
            assert!(content_label.contains("isolated catalog read failed"));
            assert!(!content_label.contains("Last known Pi settings"));
            assert!(!content_label.contains("上次已知"));
        });
    }
    cx.update(|window, cx| window.within("settings-footer").click("settings-done", cx));
    frames(cx);
    let bytes = format!(
        "{}\n{}\n",
        json!({"type":"session","version":3,"id":id.0,"cwd":directory.path()}),
        json!({"type":"message","id":"recovered","parentId":null,"message":{"role":"user","content":"recovered original 中文"}})
    );
    std::fs::write(&path, &bytes).unwrap();
    let retry_point = cx.update(|window, _| window.find(retry_id.clone()).bounds().center());
    cx.simulate_click(retry_point, Default::default());
    frames(cx);
    let pending_jobs = jobs.lock().unwrap().len();
    cx.simulate_click(retry_point, Default::default());
    frames(cx);
    assert_eq!(
        jobs.lock().unwrap().len(),
        pending_jobs,
        "pending Retry cannot dispatch a duplicate read"
    );
    while !jobs.lock().unwrap().is_empty() {
        job(&jobs, 0, &view, cx);
    }
    resource.read_with(cx, |r, _| {
        assert_eq!(r.conversation().last_entry_id.as_deref(), Some("recovered"));
        assert_eq!(r.drafts().prompt, "retry prompt exact");
        assert_eq!(r.drafts().steer, "retry steer exact");
        assert_eq!(r.drafts().follow_up, "retry follow exact");
        assert!(!r.has_runtime());
        assert!(r.settings.failure.is_none());
    });
    cx.update(|window, _| assert!(window.find("session-row-1").visible()));
    assert_eq!(calls.load(std::sync::atomic::Ordering::SeqCst), 2);
    assert_eq!(std::fs::read_to_string(path).unwrap(), bytes);
    assert!(!directory.path().join("starts").exists());
    archive_case(
        directory.path(),
        if final_locale_index == 1 {
            "retry-en"
        } else {
            "retry-zh"
        },
        json!({"sessionId":id.0,"catalogCalls":calls.load(std::sync::atomic::Ordering::SeqCst),"cursor":"recovered","starts":0,"pendingReadJobs":pending_jobs}),
    );
}

#[cfg(unix)]
#[gpui_kit::test]
fn shell_send_uses_actual_supervisor_argv_and_delivers_one_first_prompt(cx: &mut TestAppContext) {
    let _locale_guard = ToolkitLocaleGuard::capture();
    let directory = tempfile::tempdir().unwrap();
    let (view, jobs, cx) = fixture(cx, directory.path(), Arc::new(|_| Ok(catalog())), None);
    cx.update(|window, cx| window.click("new-session", cx));
    frames(cx);
    while !jobs.lock().unwrap().is_empty() {
        job(&jobs, 0, &view, cx);
    }
    choose_a(&view, &jobs, cx);
    let id = current(&view, cx);
    assert!(!directory.path().join("starts").exists());
    let input = cx.update(|window, _| {
        let bounds = window.find("session-composer-column").bounds();
        gpui_kit::point(bounds.center().x, bounds.top() + px(20.))
    });
    cx.simulate_click(input, Default::default());
    cx.update(|window, cx| window.input("first exact 中文 / $literal", cx));
    frames(cx);
    cx.update(|window, cx| window.click("session-composer-send", cx));
    frames(cx);
    for _ in 0..8 {
        if jobs.lock().unwrap().is_empty() {
            break;
        }
        job(&jobs, 0, &view, cx);
    }
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
    let commands = loop {
        let bytes = std::fs::read_to_string(directory.path().join("commands")).unwrap_or_default();
        let commands: Vec<serde_json::Value> = bytes
            .split_inclusive('\n')
            .filter(|s| s.ends_with('\n'))
            .map(|s| serde_json::from_str(s).unwrap())
            .collect();
        if commands.iter().any(|c| c["type"] == "prompt") {
            break commands;
        }
        assert!(
            std::time::Instant::now() < deadline,
            "first prompt was not consumed"
        );
        std::thread::yield_now();
    };
    let prompts: Vec<_> = commands.iter().filter(|c| c["type"] == "prompt").collect();
    assert_eq!(prompts.len(), 1);
    assert_eq!(prompts[0]["message"], "first exact 中文 / $literal");
    assert!(prompts[0]["id"].as_str().unwrap().starts_with("gui-"));
    let args = std::fs::read_to_string(directory.path().join("argv")).unwrap();
    let arguments = args.lines().collect::<Vec<_>>();
    let bridge = liveness_source_argument(&arguments);
    assert_eq!(
        arguments,
        vec![
            "--mode",
            "rpc",
            "--session-dir",
            directory.path().join("sessions").to_str().unwrap(),
            "--extension",
            bridge.as_str(),
            "--session-id",
            &id.0,
            "--provider",
            "p",
            "--model",
            "a",
            "--thinking",
            "max",
        ]
    );
    assert_eq!(
        std::fs::read_to_string(directory.path().join("starts")).unwrap(),
        "start\n"
    );
    assert_eq!(
        std::fs::canonicalize(
            std::fs::read_to_string(directory.path().join("cwd"))
                .unwrap()
                .trim()
        )
        .unwrap(),
        std::fs::canonicalize(directory.path()).unwrap()
    );
    // End is the real production sink; its worker owns bounded process shutdown.
    close_runtime(&view, &jobs, &id, cx);
    assert!(directory.path().join("exited").exists());
    assert!(!view.read_with(cx, |view, cx| {
        view.session_resource(&id)
            .is_some_and(|r| r.read(cx).has_runtime())
    }));
    let final_bytes = std::fs::read_to_string(directory.path().join("commands")).unwrap();
    assert!(final_bytes.ends_with('\n'));
    let final_commands: Vec<serde_json::Value> = final_bytes
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    let final_prompts: Vec<_> = final_commands
        .iter()
        .filter(|c| c["type"] == "prompt")
        .collect();
    assert_eq!(final_prompts, prompts);
    assert_eq!(final_prompts.len(), 1);
    assert_eq!(
        std::fs::read_to_string(directory.path().join("starts")).unwrap(),
        "start\n"
    );
    assert_eq!(
        std::fs::read_to_string(directory.path().join("argv")).unwrap(),
        args
    );
    archive_case(
        directory.path(),
        "first-send",
        json!({"sessionId":id.0,"argv":args.lines().collect::<Vec<_>>(),"commands":final_commands,"finalLogAfterReap":true,"promptCount":final_prompts.len(),"starts":1,"reaped":true}),
    );
}
