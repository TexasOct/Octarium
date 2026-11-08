//! Reattaching a new VT parser must preserve native TUI scroll routing after
//! the startup mode sequences have fallen out of the bounded byte window.
use alacritty_terminal::{
    Term,
    event::VoidListener,
    term::{Config, TermMode},
    vte::ansi::Processor,
};

use super::*;

#[test]
fn reattached_tui_retains_mouse_modes_after_startup_bytes_are_evicted() {
    let fixture = Fixture::new();
    let workspace = fixture.open();
    let pty = workspace.open_pty(size(24, 80)).expect("remote PTY");
    start_tui(&fixture, &pty);
    let stale = pty.read(0).expect("stale observer read");
    assert!(
        stale.gap,
        "a lagging observer must explicitly reset its parser"
    );
    let mut reset_term = Term::new(
        Config::default(),
        &alacritty_terminal::term::test::TermSize::new(80, 24),
        VoidListener,
    );
    let mut reset_parser: Processor = Processor::new();
    reset_parser.advance(&mut reset_term, &stale.replay_prelude);
    reset_parser.advance(&mut reset_term, &stale.bytes);
    assert_native_modes(*reset_term.mode());
    let id = pty.id();
    drop(pty);
    drop(workspace);

    let workspace = fixture.open();
    let pty = workspace.attach_pty(id).expect("new client attachment");
    let mut cursor = pty.mapped_cursor();
    assert!(cursor > 0, "startup modes must have been evicted");
    let mut parser: Processor = Processor::new();
    let mut term = Term::new(
        Config::default(),
        &alacritty_terminal::term::test::TermSize::new(80, 24),
        VoidListener,
    );
    let mut fresh_parser = true;
    loop {
        let output = pty.read(cursor).expect("replay bytes");
        assert!(!output.gap, "a mapped attachment starts at retained first");
        cursor = output.next;
        if fresh_parser {
            parser.advance(&mut term, &output.replay_prelude);
            fresh_parser = false;
        }
        parser.advance(&mut term, &output.bytes);
        if output.bytes.is_empty() {
            break;
        }
    }
    let modes = *term.mode();
    // Close before assertions so a failed control also releases its real PTY.
    pty.close().expect("close TUI");
    wait_closed(&pty);
    assert_native_modes(modes);
}

fn start_tui(fixture: &Fixture, pty: &RemotePty) {
    // Use raw mode so shell echo cannot masquerade as the program's output.
    std::fs::write(
        fixture.root.join("scroll.py"),
        r#"import os, tty
tty.setraw(0)
os.write(1, b'\x1b[?1049h\x1b[?1h\x1b[?1002h\x1b[?1006h\x1b[?2004h\x1b[?25l')
os.write(1, b'\0' * 1200000)
os.write(1, b'\x1b[2J\x1b[Hcurrent-frame\r\nREPLAY_READY')
while True:
    command = os.read(0, 1)
    if not command: break
    if command == b'o': os.write(1, b'\x1b[?1002l\x1b[?1006l')
"#,
    )
    .expect("TUI fixture");
    pty.write(b"python3 scroll.py\n").expect("start TUI");
    let deadline = Instant::now() + Duration::from_secs(5);
    let mut cursor = 0;
    let mut tail = Vec::new();
    loop {
        let output = pty.read(cursor).expect("TUI output");
        cursor = output.next;
        tail.extend_from_slice(&output.bytes);
        if tail
            .windows(b"REPLAY_READY".len())
            .any(|bytes| bytes == b"REPLAY_READY")
        {
            break;
        }
        let keep = tail.len().saturating_sub(b"REPLAY_READY".len() - 1);
        tail.drain(..keep);
        assert!(Instant::now() < deadline, "TUI fixture readiness timeout");
        thread::sleep(Duration::from_millis(5));
    }
}

#[cfg(feature = "ui-tests")]
#[test]
fn production_observer_restores_modes_once_and_accepts_live_disables() {
    use octarium_client::startup::{NativeStartupResources, RemoteStartup};
    use octarium_domain::workspace::WorkspaceTerminalId;
    use octarium_ui_app::{
        client::{ClientPreferencesWriter, Navigation},
        ports::StartupPort,
    };
    use octarium_ui_terminal::runtime::{TerminalFactory, TerminalRuntime};

    let fixture = Fixture::new();
    let workspace = fixture.open();
    let terminal = WorkspaceTerminalId::parse("restored-tui").unwrap();
    let pty = workspace
        .pty_opener()
        .open_terminal(size(24, 80), &terminal)
        .unwrap();
    start_tui(&fixture, &pty);
    assert!(workspace.attach_pty(pty.id()).unwrap().mapped_cursor() > 0);

    let socket = fixture._directory.path().join("daemon.sock");
    let client = fixture._directory.path().join("client");
    let mut resources = RemoteStartup::connect_to(socket.clone(), client.clone(), None).resolve(1);
    resources
        .writer
        .schedule_navigation(Navigation {
            project_order: vec![ProjectId::from_persisted_path(&fixture.root).unwrap()],
            workspace_order: vec![fixture.key.workspace.clone()],
            active_workspace: Some(fixture.key.workspace.clone()),
        })
        .unwrap();
    resources
        .writer
        .activated
        .as_mut()
        .unwrap()
        .shutdown(Duration::from_secs(5))
        .unwrap();
    drop(resources);
    let resources = RemoteStartup::connect_to(socket, client, None).resolve(2);
    assert!(
        resources.backend_error.is_none(),
        "{:?}",
        resources.backend_error
    );
    assert!(
        resources.workspace_error.is_none(),
        "{:?}",
        resources.workspace_error
    );
    let native = NativeStartupResources::new(resources);
    let factory = native.terminal_factory(&fixture.key, terminal).unwrap();
    let runtime = factory.spawn(&fixture.root).unwrap();
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        assert!(runtime.error().is_none(), "{:?}", runtime.error());
        if runtime.with_term(|term| {
            term.mode()
                .contains(TermMode::MOUSE_DRAG | TermMode::SGR_MOUSE)
        }) {
            break;
        }
        assert!(
            Instant::now() < deadline,
            "production observer failed to restore native modes"
        );
        thread::sleep(Duration::from_millis(5));
    }
    assert_native_modes(runtime.with_term(|term| *term.mode()));
    runtime.write(b"o".to_vec()).unwrap();
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        if runtime.with_term(|term| {
            !term
                .mode()
                .intersects(TermMode::MOUSE_MODE | TermMode::SGR_MOUSE)
        }) {
            break;
        }
        assert!(Instant::now() < deadline, "live mode disable was lost");
        thread::sleep(Duration::from_millis(5));
    }
    // Empty polling responses must not re-enable the old checkpoint.
    thread::sleep(Duration::from_millis(80));
    assert!(runtime.with_term(|term| {
        !term
            .mode()
            .intersects(TermMode::MOUSE_MODE | TermMode::SGR_MOUSE)
    }));
    runtime
        .shutdown_until(Instant::now() + Duration::from_secs(5))
        .unwrap();
}

fn assert_native_modes(modes: TermMode) {
    assert!(
        modes.contains(TermMode::MOUSE_DRAG | TermMode::SGR_MOUSE),
        "new client lost native scroll/drag routing after replay: {modes:?}"
    );
    assert!(
        modes.contains(TermMode::ALT_SCREEN | TermMode::APP_CURSOR | TermMode::BRACKETED_PASTE)
    );
    assert!(!modes.contains(TermMode::SHOW_CURSOR));
}
