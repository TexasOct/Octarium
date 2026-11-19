//! Real daemon/IPC/worker round trip. Core drives the production composer;
//! native readback events are explicit test inputs, not AppKit acceptance.
use std::{cell::RefCell, path::PathBuf, rc::Rc, thread, time::Instant};

use nsh_core::{
    ApproxTextEngine, Core, EventKind, EventPayload, MountItem, NodeId, Points, Size, element::Root,
};
use octarium_ui_sessions::composer::{
    binding::Proposal,
    protocol::{EditorEvent, EditorSnapshot, EventKind as EditorKind, Selection},
};

use crate::nsh::window::*;

mod files;
mod ownership;
mod terminal;

type Action = Box<dyn FnOnce()>;
thread_local! {
    static CONFIG: RefCell<Option<(PathBuf, PathBuf)>> = const { RefCell::new(None) };
    static STATE: RefCell<Option<ViewState>> = const { RefCell::new(None) };
    static ACTION: RefCell<Option<Action>> = const { RefCell::new(None) };
}

#[component]
fn SessionRoundTrip() -> impl IntoElement {
    let (socket, client) = CONFIG.with(|slot| slot.borrow_mut().take().unwrap());
    let state = ViewState::fixture(Connection::start_isolated(socket, client).unwrap());
    STATE.with(|slot| *slot.borrow_mut() = Some(state.clone()));
    let retained = state.clone();
    view()
        .child(view().w(px(20.0)).h(px(20.0)).on_press(|| {
            ACTION.with(|slot| slot.borrow_mut().take().unwrap())();
        }))
        .child(each(
            move || retained.session_hosts(),
            |host| host.id.clone(),
            move |host, _| {
                let host = host.get_untracked();
                host.mount();
                let proposal = host.composer.clone();
                let events = host.composer;
                native(octarium_ui_sessions::composer::macos::NAME)
                    .prop("proposal", move || {
                        serde_json::to_value(proposal.editor_proposal()).unwrap()
                    })
                    .on_native_event(move |event: &NativeEvent| {
                        events.editor_event(
                            &serde_json::from_value::<EditorEvent>(event.data.clone()).unwrap(),
                        )
                    })
            },
        ))
}

fn run<T: 'static>(
    core: &mut Core<ApproxTextEngine>,
    driver: NodeId,
    f: impl FnOnce(ViewState) -> T + 'static,
) -> T {
    let result = Rc::new(RefCell::new(None));
    let output = result.clone();
    ACTION.with(|slot| {
        *slot.borrow_mut() = Some(Box::new(move || {
            let state = STATE.with(|slot| slot.borrow().clone().unwrap());
            *output.borrow_mut() = Some(f(state));
        }))
    });
    assert!(core.component_event(driver, EventKind::Press, &EventPayload::None));
    result.borrow_mut().take().unwrap()
}

fn tick(core: &mut Core<ApproxTextEngine>, driver: NodeId, host: &mut Option<(NodeId, Proposal)>) {
    run(core, driver, |state| batch(|| state.poll_connection()));
    if let Some(batch) = core.commit() {
        for item in batch.items {
            if let MountItem::ComponentProps { id, props } = item {
                for (name, value) in props {
                    if name.as_ref() == "proposal"
                        && let Some(value) = value
                        && let Ok(proposal) = serde_json::from_value::<Proposal>(value)
                    {
                        *host = Some((id, proposal.clone()));
                        emit(
                            core,
                            id,
                            &proposal,
                            EditorKind::Adopted,
                            &proposal.request.text,
                        );
                    }
                }
            }
        }
    }
}

fn emit(
    core: &mut Core<ApproxTextEngine>,
    id: NodeId,
    proposal: &Proposal,
    kind: EditorKind,
    text: &str,
) {
    let event = EditorEvent {
        kind,
        request_id: Some(proposal.request.request_id),
        source: Some(proposal.source.clone()),
        authority_request: Some(proposal.authority_request),
        current: EditorSnapshot {
            text: text.into(),
            selection: Selection::default(),
            editable: proposal.request.editable,
        },
        marked: false,
    };
    assert!(core.component_event(
        id,
        EventKind::NativeEvent,
        &EventPayload::Native {
            name: "editor".into(),
            data: serde_json::to_value(event).unwrap(),
        }
    ));
}

#[test]
fn daemon_session_create_open_edit_send_and_observe_reply() {
    let program = std::env::var_os("OCTARIUM_TEST_DAEMON")
        .expect("run through scripts/test_client_daemon.py to build the real daemon");
    let directory = tempfile::tempdir().unwrap();
    let root = directory.path().join("project");
    std::fs::create_dir_all(&root).unwrap();
    let root = root.canonicalize().unwrap();
    let data = directory.path().join("data");
    let socket = data.join("run/daemon.sock");
    let daemon = crate::LocalDaemon::start_with_environment(
        program,
        &socket,
        &data,
        None,
        "composer-round-trip",
        "test",
        &[("OCTARIUM_DAEMON_FIXTURE_AGENT", "1")],
    )
    .unwrap();
    assert!(daemon.pid().is_some());
    daemon
        .control()
        .register_project(&root, "Composer", None)
        .unwrap();
    daemon
        .control()
        .select_project_agent(&root, "fixture")
        .unwrap();
    let workspace = daemon
        .control()
        .register_workspace(octarium_wire::catalog::WireWorkspaceDefinition {
            id: "composer-round-trip".into(),
            project: octarium_wire::ids::WirePath::from_path(&root).unwrap(),
            name: "Composer".into(),
            sessions: vec![],
        })
        .unwrap()
        .workspace
        .to_api()
        .unwrap();
    CONFIG.with(|slot| *slot.borrow_mut() = Some((socket, directory.path().join("client"))));
    let mut core = Core::new(ApproxTextEngine, Size::new(Points(900.0), Points(700.0)));
    core.set_components(nsh_base::registry());
    core.mount_root(&Root::new::<SessionRoundTrip>(|| ()));
    let initial = core.commit().unwrap();
    let driver = initial
        .items
        .iter()
        .find_map(|item| match item {
            MountItem::Events { id, events } if events.contains(EventKind::Press) => Some(*id),
            _ => None,
        })
        .unwrap();
    let mut host = None;
    let deadline = Instant::now() + Duration::from_secs(30);
    let mut selected = false;
    let mut created = false;
    let mut edited = false;
    let mut sent = false;
    loop {
        tick(&mut core, driver, &mut host);
        let target = workspace.clone();
        if !selected && run(&mut core, driver, |s| s.model.get().connected) {
            run(&mut core, driver, move |s| s.select_workspace(target));
            selected = true;
        }
        if selected && !created && run(&mut core, driver, |s| !s.creating_blocked().get()) {
            run(&mut core, driver, |s| s.create_session());
            created = true;
        }
        if !edited
            && run(&mut core, driver, |s| {
                s.selected_host()
                    .and_then(|h| h.composer.permission_source())
                    .is_some_and(|p| p.request.editable)
            })
        {
            let (id, proposal) = host.as_ref().unwrap();
            assert!(proposal.request.editable);
            emit(
                &mut core,
                *id,
                proposal,
                EditorKind::Changed,
                "真实 daemon 会话消息",
            );
            edited = true;
        }
        if edited
            && !sent
            && run(&mut core, driver, |s| {
                s.selected_host()
                    .is_some_and(|h| !h.composer.send_disabled())
            })
        {
            run(&mut core, driver, |s| {
                s.selected_host().unwrap().composer.send()
            });
            sent = true;
        }
        if sent
            && run(&mut core, driver, |s| {
                s.current()
                    .is_some_and(|row| format!("{:?}", row.transcript).contains("fixture response"))
            })
        {
            break;
        }
        assert!(
            Instant::now() < deadline,
            "session round trip stalled: selected={selected} created={created} edited={edited} sent={sent}; {}",
            run(&mut core, driver, |s| {
                let model = s.model.get();
                format!(
                    "error={:?}; row={:?}; proposal={:?}; source={:?}",
                    model.error,
                    s.current().map(|r| (
                        r.composer.status.clone(),
                        r.composer.editable,
                        r.composer.sendable
                    )),
                    s.selected_host().and_then(|h| h.composer.editor_proposal()),
                    s.selected_host()
                        .and_then(|h| h.composer.permission_source())
                )
            })
        );
        thread::sleep(Duration::from_millis(10));
    }
    // Drive the production queue/worker receipts. Never inject resolve_close.
    use octarium_domain::workspace::WorkspaceFileId;

    use crate::nsh::window::pane::projection::{Pane, PaneItem};
    macro_rules! wait_close {
        ($check:expr) => {{
            let until = Instant::now() + Duration::from_secs(30);
            fn typed_check<F: Fn(ViewState) -> bool + Clone>(check: F) -> F {
                check
            }
            let check = typed_check($check);
            loop {
                tick(&mut core, driver, &mut host);
                if run(&mut core, driver, check.clone()) {
                    break;
                }
                assert!(
                    Instant::now() < until,
                    "close round trip stalled [{}]: {:?}",
                    stringify!($check),
                    run(&mut core, driver, |s| (
                        s.closes.get().requests,
                        s.model
                            .get()
                            .sessions
                            .iter()
                            .map(|r| (r.key.clone(), r.incarnation, r.generation))
                            .collect::<Vec<_>>(),
                        s.model.get().error
                    ))
                );
                thread::sleep(Duration::from_millis(10));
            }
        }};
    }
    let key = run(&mut core, driver, |s| s.current().unwrap().key.clone());
    let closed_key = key.clone();
    run(&mut core, driver, move |s| {
        let active = s.active();
        let pane = Pane::new(&active);
        assert!(
            !s.navigation_blocked(),
            "a retained composition or activation still blocks close admission"
        );
        assert!(
            pane.items().get().contains(&PaneItem::Session(key.clone())),
            "the close action must use the actual owning pane"
        );
        let expected = s.model.with(|model| {
            let row = model.sessions.iter().find(|row| row.key == key).unwrap();
            crate::nsh::window::pane::placement::ResourcePlacementId {
                workspace: key.workspace.clone(),
                identity: crate::nsh::window::pane::placement::ResourceIdentity::Session {
                    key: key.clone(),
                    authority_request: model.request,
                    service: model.service.clone(),
                    incarnation: row.incarnation,
                    generation: row.generation,
                    revision: row.revision,
                },
            }
        });
        assert_eq!(
            s.placements.with(|p| p.resources.get(&expected).copied()),
            Some(active.leaf_id()),
            "the admitted tab must track the current observed close identity: expected={expected:?}, stored={:?}",
            s.placements.with(|p| p.resources.clone())
        );
        pane.close(&PaneItem::Session(key));
        let queue = s.closes.get();
        assert!(
            !queue.requests.is_empty(),
            "ordinary close did not admit a confirmation: unavailable={}",
            queue.unavailable
        );
        let id = queue.requests.last().unwrap().id;
        assert!(pane.confirm_close(id).is_some());
        assert!(!s.closes.get().requests.is_empty());
    });
    wait_close!(|s| s.closes.get().requests.is_empty());
    wait_close!(move |s| !s
        .model
        .get()
        .sessions
        .iter()
        .any(|row| row.key == closed_key));

    assert_eq!(
        run(&mut core, driver, |s| s.model.get().error),
        None,
        "successful session close must not publish a diagnostic"
    );
    std::fs::write(root.join("canonical.rs"), "fn canonical() {}\n").unwrap();
    let file = WorkspaceFileId::new("canonical.rs").unwrap();
    let target = file.clone();
    let editor = run(&mut core, driver, move |s| {
        let editor = s
            .connection
            .as_ref()
            .unwrap()
            .editor(&s.model.get().selected.unwrap())
            .unwrap();
        editor.open(editor.view().scope.unwrap(), target).unwrap();
        editor
    });
    let ready = editor.clone();
    wait_close!(move |_| ready.view().documents.iter().any(|d| d.editable));
    run(&mut core, driver, move |s| {
        let pane = Pane::new(&s.active());
        let item = PaneItem::File(file);
        pane.open_file(item.clone());
        pane.close(&item);
        let id = s.closes.get().requests.last().unwrap().id;
        assert!(pane.confirm_close(id).is_some());
    });
    wait_close!(|s| s.closes.get().requests.is_empty());
    assert!(editor.view().documents.is_empty());

    let binding = run(&mut core, driver, |s| {
        let pane = Pane::new(&s.active());
        pane.open_terminal();
        let Some(PaneItem::Terminal(request)) = pane.selected().get() else {
            panic!("new terminal selected");
        };
        s.connection
            .as_ref()
            .unwrap()
            .retained_terminal(request)
            .unwrap()
    });
    let launched = binding.clone();
    wait_close!(move |_| launched
        .controller
        .latest()
        .is_some_and(|v| v.state == octarium_ui_terminal::controller::TerminalState::Running));
    // The default slot is not the pane's identity. Keep an idle sibling current
    // so this check deterministically covers a retained, nondefault terminal.
    let sibling = run(&mut core, driver, |s| {
        s.connection.as_ref().unwrap().create_terminal().unwrap()
    });
    assert_ne!(sibling.request, binding.request);
    // A → B → A must reuse the exact binding/controller and keep A's acquired
    // PTY lane alive even after session close authorities for A are withdrawn.
    let other = daemon
        .control()
        .register_workspace(octarium_wire::catalog::WireWorkspaceDefinition {
            id: "terminal-parking".into(),
            project: octarium_wire::ids::WirePath::from_path(&root).unwrap(),
            name: "Terminal parking".into(),
            sessions: vec![],
        })
        .unwrap()
        .workspace
        .to_api()
        .unwrap();
    // Registry snapshots may refuse while the durable read-index refresh owns
    // the mutex. The production worker does not replay failed business calls.
    // Simulate a fresh explicit selection only for this exact pre-acquire read
    // refusal; never retry acquisition failures or unknown outcomes.
    for destination in [other, workspace.clone()] {
        let target = destination.clone();
        run(&mut core, driver, move |s| s.select_workspace(target));
        let until = Instant::now() + Duration::from_secs(30);
        loop {
            tick(&mut core, driver, &mut host);
            let expected = destination.clone();
            let (ready, refused_snapshot) = run(&mut core, driver, move |s| {
                let model = s.model.get();
                let current = model.selected.as_ref() == Some(&expected);
                (
                    current && model.service.is_some(),
                    current
                        && model.status == Status::ObservationUnavailable
                        && model.error.as_deref()
                            == Some(
                                "the daemon refused the operation: Busy: the workspace registry is contended; retry",
                            ),
                )
            });
            if ready {
                break;
            }
            assert!(
                Instant::now() < until,
                "explicit workspace selection stalled: {:?}",
                run(&mut core, driver, |s| s.model.get().error)
            );
            if refused_snapshot {
                let target = destination.clone();
                run(&mut core, driver, move |s| s.select_workspace(target));
            }
            thread::sleep(Duration::from_millis(10));
        }
    }
    let parked = binding.clone();
    let restored = run(&mut core, driver, move |s| {
        s.connection
            .as_ref()
            .unwrap()
            .retained_terminal(parked.request)
    })
    .expect("the original terminal tab must remain retained");
    assert_eq!(restored.request, binding.request);
    assert_eq!(restored.scope, binding.scope);
    assert_eq!(
        restored.controller.generation(),
        binding.controller.generation()
    );
    assert_ne!(restored.authority_request, binding.authority_request);
    assert_eq!(
        restored.controller.latest().unwrap().state,
        octarium_ui_terminal::controller::TerminalState::Running
    );
    let request = binding.request;
    run(&mut core, driver, move |s| {
        Pane::new(&s.active()).select(PaneItem::Terminal(request));
    });
    let closing_request = binding.request;
    run(&mut core, driver, move |s| {
        let pane = Pane::new(&s.active());
        pane.close(&PaneItem::Terminal(closing_request));
        let id = s.closes.get().requests.last().unwrap().id;
        assert!(pane.confirm_close(id).is_some());
    });
    wait_close!(|s| s.closes.get().requests.is_empty());
    assert_eq!(
        binding.controller.latest().unwrap().state,
        octarium_ui_terminal::controller::TerminalState::Closed
    );
    run(&mut core, driver, move |s| {
        let pane = Pane::new(&s.active());
        pane.open_terminal();
        let Some(PaneItem::Terminal(request)) = pane.selected().get() else {
            panic!("new terminal selected");
        };
        let reopened = s
            .connection
            .as_ref()
            .unwrap()
            .retained_terminal(request)
            .unwrap();
        assert_ne!(reopened.request, binding.request);
    });
    run(&mut core, driver, |s| s.connection.as_ref().unwrap().stop());
    STATE.with(|slot| slot.borrow_mut().take());
    drop(core);
    daemon.shutdown();
}
