use gpui_kit::{AppContext as _, TestAppContext};

use super::*;
use crate::test_support::Fixture;

mod mouse;
mod paint;
mod restore;
mod title;

struct Factory(Arc<Fixture>);
struct FailedFactory;
impl TerminalFactory for FailedFactory {
    type Runtime = Fixture;
    fn spawn(self, _: &std::path::Path) -> Result<Arc<Fixture>, String> {
        Err("original launch failure 42".into())
    }
}

#[gpui_kit::test]
fn original_launch_error_is_physically_finished_but_remains_error(cx: &mut TestAppContext) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        octarium_ui_theme::register_themes(cx);
    });
    let (panel, cx) = cx.add_window_view(|window, cx| {
        TerminalPanel::new(
            WorkspaceTerminalId::new(),
            PathBuf::from("/"),
            FailedFactory,
            window,
            cx,
        )
    });
    let guard = panel.update(cx, |panel, _| panel.settlement());
    cx.run_until_parked();
    assert!(guard.cleanup_finished());
    assert_eq!(
        guard.shutdown_until(std::time::Instant::now()),
        Err("original launch failure 42".into())
    );
}

struct WithheldFactory {
    runtime: Arc<Fixture>,
    started: std::sync::mpsc::Sender<()>,
    release: std::sync::mpsc::Receiver<()>,
    calls: Arc<std::sync::atomic::AtomicUsize>,
}
impl TerminalFactory for WithheldFactory {
    type Runtime = Fixture;
    fn spawn(self, _: &std::path::Path) -> Result<Arc<Fixture>, String> {
        self.calls.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        self.started.send(()).unwrap();
        self.release
            .recv_timeout(std::time::Duration::from_secs(5))
            .expect("bounded factory release");
        Ok(self.runtime)
    }
}

#[gpui_kit::test]
fn withheld_physical_launch_survives_dead_entity_and_dropped_ui_task(cx: &mut TestAppContext) {
    use std::{
        sync::{
            atomic::{AtomicUsize, Ordering},
            mpsc,
        },
        time::{Duration, Instant},
    };
    cx.update(|cx| {
        gpui_kit::init(cx);
        octarium_ui_theme::register_themes(cx);
    });
    let runtime = Arc::new(Fixture::new());
    let calls = Arc::new(AtomicUsize::new(0));
    let (started_tx, started_rx) = mpsc::channel();
    let (release_tx, release_rx) = mpsc::channel();
    let (guard_tx, guard_rx) = mpsc::channel::<crate::settlement::StartSettlement<Fixture>>();
    let helper = std::thread::spawn(move || {
        let guard = guard_rx.recv_timeout(Duration::from_secs(5)).unwrap();
        started_rx.recv_timeout(Duration::from_secs(5)).unwrap();
        let deadline = Instant::now();
        assert!(!guard.cleanup_finished());
        assert_eq!(
            guard.shutdown_until(deadline),
            Err("terminal launch still pending at deadline".into())
        );
        assert!(!guard.cleanup_finished());
        guard.request_close();
        guard.request_close();
        release_tx.send(()).unwrap();
        (guard, deadline)
    });
    let factory = WithheldFactory {
        runtime: runtime.clone(),
        started: started_tx,
        release: release_rx,
        calls: calls.clone(),
    };
    let (_, cx) = cx.add_window_view(move |window, cx| {
        let panel = cx.new(|cx| {
            TerminalPanel::new(
                WorkspaceTerminalId::new(),
                PathBuf::from("/"),
                factory,
                window,
                cx,
            )
        });
        panel.update(cx, |panel, _| {
            guard_tx.send(panel.settlement()).unwrap();
            drop(panel.take_start_task());
        });
        drop(panel);
        Empty
    });
    cx.run_until_parked();
    let (guard, deadline) = helper.join().unwrap();
    assert_eq!(calls.load(Ordering::SeqCst), 1);
    assert_eq!(runtime.requests(), 1);
    assert!(!guard.cleanup_finished());
    assert_eq!(guard.shutdown_until(deadline), Err("not reaped".into()));
    assert!(!guard.cleanup_finished());
    runtime.reap();
    assert!(guard.cleanup_finished());
    assert!(guard.shutdown_until(deadline).is_ok());
    assert_eq!(calls.load(Ordering::SeqCst), 1);
}
struct Empty;
impl Render for Empty {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
    }
}
impl TerminalFactory for Factory {
    type Runtime = Fixture;
    fn spawn(self, _: &std::path::Path) -> Result<Arc<Fixture>, String> {
        Ok(self.0)
    }
}

#[gpui_kit::test]
fn normal_start_preserves_runtime_and_close_before_delivery_does_not_adopt(
    cx: &mut TestAppContext,
) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        octarium_ui_theme::register_themes(cx);
    });
    let runtime = Arc::new(Fixture::new());
    let supplied = runtime.clone();
    let (panel, cx) = cx.add_window_view(move |window, cx| {
        let mut panel = TerminalPanel::new(
            WorkspaceTerminalId::new(),
            PathBuf::from("/"),
            Factory(supplied),
            window,
            cx,
        );
        panel.request_close();
        panel
    });
    let settlement = panel.update(cx, |panel, _| {
        panel.request_close();
        panel.settlement()
    });
    cx.run_until_parked();
    panel.update(cx, |panel, _| assert!(panel.runtime().is_none()));
    assert!(runtime.closing());
    assert!(
        settlement
            .shutdown_until(std::time::Instant::now())
            .is_err()
    );
    runtime.reap();
    assert!(settlement.shutdown_until(std::time::Instant::now()).is_ok());
}

#[gpui_kit::test]
fn dropping_ui_start_handle_cannot_cancel_factory_result(cx: &mut TestAppContext) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        octarium_ui_theme::register_themes(cx);
    });
    let runtime = Arc::new(Fixture::new());
    let supplied = runtime.clone();
    let (panel, cx) = cx.add_window_view(move |window, cx| {
        TerminalPanel::new(
            WorkspaceTerminalId::new(),
            PathBuf::from("/"),
            Factory(supplied),
            window,
            cx,
        )
    });
    let settlement = panel.update(cx, |panel, _| {
        drop(panel.take_start_task());
        panel.request_close();
        panel.settlement()
    });
    cx.run_until_parked();
    assert!(runtime.closing());
    runtime.reap();
    assert!(settlement.shutdown_until(std::time::Instant::now()).is_ok());
}

#[gpui_kit::test]
fn dropped_entity_failed_weak_update_retains_physical_settlement(cx: &mut TestAppContext) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        octarium_ui_theme::register_themes(cx);
    });
    let runtime = Arc::new(Fixture::new());
    let supplied = runtime.clone();
    let guard = Arc::new(std::sync::Mutex::new(None));
    let retained = guard.clone();
    let (_, cx) = cx.add_window_view(move |window, cx| {
        let panel = cx.new(|cx| {
            TerminalPanel::new(
                WorkspaceTerminalId::new(),
                PathBuf::from("/"),
                Factory(supplied),
                window,
                cx,
            )
        });
        *retained.lock().unwrap() = Some(panel.read(cx).settlement());
        drop(panel);
        Empty
    });
    cx.run_until_parked();
    let settlement = guard.lock().unwrap().take().unwrap();
    assert!(runtime.closing());
    assert!(
        settlement
            .shutdown_until(std::time::Instant::now())
            .is_err()
    );
    runtime.reap();
    assert!(settlement.shutdown_until(std::time::Instant::now()).is_ok());
}

#[gpui_kit::test]
fn ready_registry_remount_preserves_entity_and_original_runtime(cx: &mut TestAppContext) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        octarium_ui_theme::register_themes(cx);
    });
    let runtime = Arc::new(Fixture::new());
    let supplied = runtime.clone();
    let id = WorkspaceTerminalId::new();
    let key = id.clone();
    let (panel, cx) = cx.add_window_view(move |window, cx| {
        TerminalPanel::new(id, PathBuf::from("/"), Factory(supplied), window, cx)
    });
    cx.run_until_parked();
    panel.update(cx, |panel, _| {
        assert!(Arc::ptr_eq(panel.runtime().unwrap(), &runtime))
    });
    let mut registry = crate::lifecycle::TerminalRegistry::default();
    let workspace = octarium_domain::workspace::WorkspaceId::new();
    let first = registry.get_or_insert_with(workspace.clone(), key.clone(), || panel.clone());
    let second =
        registry.get_or_insert_with(workspace, key, || panic!("must not relaunch on remount"));
    assert_eq!(first.entity_id(), second.entity_id());
}

#[gpui_kit::test]
fn focused_terminal_keeps_root_focus_keys_and_leaves_its_commands_to_the_keymap(
    cx: &mut TestAppContext,
) {
    use std::sync::Mutex;

    use octarium_component::shortcuts::{Platform, Shortcut};
    cx.update(|cx| {
        gpui_kit::init(cx);
        octarium_ui_theme::register_themes(cx);
    });
    let runtime = Arc::new(Fixture::new());
    let supplied = runtime.clone();
    let retained: Arc<Mutex<Option<gpui_kit::Entity<TerminalPanel<Fixture>>>>> =
        Arc::new(Mutex::new(None));
    let handle = retained.clone();
    let (_, cx) = cx.add_window_view(move |window, cx| {
        let view = cx.new(|cx| {
            TerminalPanel::new(
                WorkspaceTerminalId::new(),
                PathBuf::from("/"),
                Factory(supplied),
                window,
                cx,
            )
        });
        *handle.lock().unwrap() = Some(view.clone());
        gpui_kit::component::Root::new(view, window, cx)
    });
    let panel = retained.lock().unwrap().clone().expect("mounted terminal");
    cx.run_until_parked();
    cx.update(|window, cx| {
        use gpui_kit::test::TestWindowExt as _;
        window.render_frame(cx);
        panel.read(cx).focus_handle(cx).focus(window, cx);
        window.render_frame(cx);
        assert!(panel.read(cx).focus_handle(cx).is_focused(window));
    });
    // Root binds Tab/Shift+Tab to focus navigation; the focused terminal keeps
    // those and every other PTY key instead of letting the binding resolve.
    for (key, expected) in [
        ("tab", b"\t".to_vec()),
        ("shift-tab", b"\x1b[Z".to_vec()),
        ("f1", b"\x1bOP".to_vec()),
        ("up", b"\x1b[A".to_vec()),
        ("ctrl-d", vec![4]),
    ] {
        cx.update(|window, cx| {
            use gpui_kit::test::TestWindowExt as _;
            let written = runtime.writes().len();
            window.press(key, cx);
            assert_eq!(
                runtime.writes()[written..],
                [expected],
                "{key} reaches the PTY exactly once"
            );
            assert!(
                panel.read(cx).focus_handle(cx).is_focused(window),
                "Root focus navigation must not take {key} from the terminal"
            );
        });
    }
    // Commands declared in the terminal's own key context keep the keymap path
    // even when their stroke also has a control-byte form (Ctrl+Shift+C/V).
    cx.update(|window, cx| {
        for shortcut in Shortcut::ALL.iter().filter(|shortcut| {
            shortcut.context().is_none()
                || shortcut.context() == Some(octarium_component::shortcuts::TERMINAL_CONTEXT)
        }) {
            for keystroke in shortcut.declared(Platform::current()) {
                assert!(
                    !panel.read(cx).owns_keystroke(&keystroke, window),
                    "{shortcut:?} {keystroke:?} belongs to the application"
                );
            }
        }
    });
}
