//! Exercise the production tile demand against a real daemon. The Core
//! harness delivers layout events but does not stand in for AppKit acceptance.
use std::{
    thread,
    time::{Duration, Instant},
};

use octarium_api::{Command, CommandResult, RequestPoll, SessionKey};
use octarium_protocol::ClientIdentity;
use octarium_wire::{catalog::WireWorkspaceDefinition, ids::WirePath};

use super::*;
use crate::{LocalDaemon, RemoteWorkspace, runtime::Connection};

thread_local! {
    static CONNECTION: RefCell<Option<Connection>> = const { RefCell::new(None) };
    static WINDOW: RefCell<Option<(ViewState, Signal<bool>, Layout)>> = const { RefCell::new(None) };
    static ACTION: RefCell<Option<Box<dyn FnOnce()>>> = const { RefCell::new(None) };
}

#[component]
fn DetailTiles() -> impl IntoElement {
    let state = ViewState::fixture(CONNECTION.with(|slot| slot.borrow_mut().take().unwrap()));
    let settings = signal(false);
    provide_context(crate::nsh::ui::notifications::Notifications::new());
    let copy = signal_with(
        Rc::new(RefCell::new(octarium_i18n::I18n::new(
            SupportedLocale::EnUs,
        ))),
        SignalEquals::Never,
    );
    state.attach_copy(copy.read_only());
    let layout = Layout::new(&state, &Pane::new(&state));
    WINDOW.with(|slot| *slot.borrow_mut() = Some((state.clone(), settings, layout.clone())));
    let measured = layout.clone();
    let visible = crate::nsh::ui::pages::workspace::workspace_visible(&state, settings);
    view()
        .w_full()
        .h_full()
        .flex_col()
        .on_layout(move |bounds: &Bounds<Points>| measured.measured(bounds))
        .child(
            view()
                .optional_label(Some("Detail test action".into()))
                .on_press(|| {
                    ACTION.with(|slot| slot.borrow_mut().take().unwrap())();
                }),
        )
        .child(
            workspace_area(&state, &layout, settings).child(workspace_tiles(
                state,
                layout,
                computed(|| None),
                visible,
                (
                    computed(|| "monospace".into()),
                    computed(|| "monospace".into()),
                ),
                copy.read_only(),
                None,
            )),
        )
}

fn run<T: 'static>(
    app: &mut MenuHarness,
    action: impl FnOnce(ViewState, Signal<bool>, Layout) -> T + 'static,
) -> T {
    let value = Rc::new(RefCell::new(None));
    let result = value.clone();
    ACTION.with(|slot| {
        *slot.borrow_mut() = Some(Box::new(move || {
            let (state, settings, layout) = WINDOW.with(|slot| slot.borrow().clone().unwrap());
            *result.borrow_mut() = Some(action(state, settings, layout));
        }))
    });
    app.press("Detail test action");
    value.borrow_mut().take().unwrap()
}

fn wait_for(
    app: &mut MenuHarness,
    label: &str,
    ready: impl Fn(&ViewState) -> bool + Clone + 'static,
) {
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        let ready = ready.clone();
        let (done, details, rows, error) = run(app, move |state, _, _| {
            batch(|| state.poll_connection());
            let done = ready(&state);
            state.model.with(|model| {
                (
                    done,
                    model.history.keys().cloned().collect::<Vec<_>>(),
                    model.sessions.len(),
                    model.error.clone(),
                )
            })
        });
        if done {
            return;
        }
        assert!(
            Instant::now() < deadline,
            "{label}: detail={details:?}, rows={rows}, error={error:?}"
        );
        thread::sleep(Duration::from_millis(5));
    }
}

#[test]
fn visible_tiles_park_readings_without_releasing_sessions() {
    let directory = tempfile::Builder::new()
        .prefix("tiles-")
        .tempdir_in("/tmp")
        .unwrap();
    let root = directory.path().join("project");
    std::fs::create_dir(&root).unwrap();
    let root = root.canonicalize().unwrap();
    let socket = directory.path().join("d.sock");
    let daemon = LocalDaemon::start_with_environment(
        std::env::var_os("OCTARIUM_TEST_DAEMON").expect("use scripts/test_client_daemon.py"),
        &socket,
        &directory.path().join("data"),
        None,
        "detail-tiles",
        "test",
        &[
            ("OCTARIUM_DAEMON_FIXTURE_AGENT", "1"),
            ("HOME", directory.path().to_str().unwrap()),
        ],
    )
    .unwrap();
    let control = daemon.control();
    control.register_project(&root, "Tiles", None).unwrap();
    control.select_project_agent(&root, "fixture").unwrap();
    let key = control
        .register_workspace(WireWorkspaceDefinition {
            id: "tiles".into(),
            project: WirePath::from_path(&root).unwrap(),
            name: "Tiles".into(),
            sessions: vec![],
        })
        .unwrap()
        .workspace
        .to_api()
        .unwrap();
    let workspace = RemoteWorkspace::open_key(
        &socket,
        key.clone(),
        ClientIdentity {
            name: "tiles-seed".into(),
            version: "test".into(),
        },
    )
    .unwrap();
    let create = || -> SessionKey {
        let receipt = workspace
            .backend()
            .command(Command::CreateSession {
                workspace: key.clone(),
            })
            .unwrap();
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            match receipt.try_poll() {
                Ok(RequestPoll::Pending) => {}
                Ok(RequestPoll::Ready(Ok(CommandResult::SessionCreated(key)))) => return key,
                Err(error) if error.code == octarium_api::ErrorCode::Busy => {}
                other => panic!("session creation failed: {other:?}"),
            }
            assert!(Instant::now() < deadline, "session creation timed out");
            thread::sleep(Duration::from_millis(5));
        }
    };
    let a = create();
    let b = create();
    CONNECTION.with(|slot| {
        *slot.borrow_mut() =
            Some(Connection::start_isolated(socket, directory.path().join("client")).unwrap())
    });
    let mut app = MenuHarness::new(&Root::new::<DetailTiles>(|| ()), 1100.0, 760.0);
    wait_for(&mut app, "connected", |s| s.model.with(|m| m.connected));
    run(&mut app, move |s, _, _| s.select_workspace(key));
    wait_for(&mut app, "membership", |s| {
        s.model.with(|m| m.sessions.len() == 2)
    });
    run(&mut app, {
        let (a, b) = (a.clone(), b.clone());
        move |s, _, _| {
            s.select_session(a);
            let right = s.split_leaf(Axis::Horizontal).unwrap();
            s.for_leaf(right.0).select_session(b);
        }
    });
    let both = {
        let (a, b) = (a.clone(), b.clone());
        move |s: &ViewState| {
            s.model
                .with(|m| m.history.contains_key(&a) && m.history.contains_key(&b))
        }
    };
    wait_for(&mut app, "both visible", both.clone());
    let namespaces = |app: &mut MenuHarness| {
        run(app, |s, _, _| {
            s.model.with(|m| {
                m.sessions
                    .iter()
                    .map(|row| (row.key.clone(), row.reading_namespace))
                    .collect::<std::collections::HashMap<_, _>>()
            })
        })
    };
    let initial = namespaces(&mut app);
    assert!(initial.values().all(|namespace| *namespace != 0));
    run(&mut app, |_, settings, _| settings.set(true));
    wait_for(&mut app, "settings parks both", |s| {
        s.model
            .with(|m| m.history.is_empty() && m.sessions.len() == 2)
    });
    assert_eq!(namespaces(&mut app), initial);
    run(&mut app, |_, settings, _| settings.set(false));
    wait_for(&mut app, "settings close reopens both", both.clone());
    assert_eq!(namespaces(&mut app), initial);

    app.core
        .set_viewport(nsh_core::Size::new(px(260.0), px(760.0)));
    app.settle();
    wait_for(&mut app, "compact keeps only displayed tile", |s| {
        s.model
            .with(|m| m.history.len() == 1 && m.sessions.len() == 2)
    });
    assert_eq!(namespaces(&mut app), initial);
    app.core
        .set_viewport(nsh_core::Size::new(px(1100.0), px(760.0)));
    app.settle();
    wait_for(&mut app, "wide restores both details", both);
    assert_eq!(namespaces(&mut app), initial);
    // The Inspector still targets the active leaf's selected session while a
    // file or terminal surface is showing instead of the session panes.
    run(&mut app, |s, _, _| {
        for id in s.retained_leaf_ids() {
            s.for_leaf(id.0).session_surface.set(false);
        }
    });
    wait_for(&mut app, "no session surfaces", |s| {
        s.model.with(|m| m.history.is_empty())
    });
    let expected = run(&mut app, |s, _, layout| {
        use crate::nsh::ui::shell::layout::AuxiliaryPage;
        let key = s
            .active_session()
            .get()
            .expect("retained Inspector session");
        layout.show_auxiliary(&s, AuxiliaryPage::Subagents);
        key
    });
    wait_for(
        &mut app,
        "Inspector alone requests its selected session",
        move |s| {
            s.model
                .with(|m| m.history.len() == 1 && m.history.contains_key(&expected))
        },
    );
    run(&mut app, |s, _, layout| layout.close_auxiliary(&s));
    wait_for(&mut app, "closing Inspector releases its detail", |s| {
        s.model.with(|m| m.history.is_empty())
    });
    WINDOW.with(|slot| slot.borrow_mut().take());
    drop(app);
    let _ = daemon.shutdown();
}
