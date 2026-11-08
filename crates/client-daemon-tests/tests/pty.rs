//! Real daemon PTYs run disposable local shells, never provider agents. Every
//! test explicitly closes its terminals before the RAII daemon guard exits.
use std::{
    path::PathBuf,
    process::Command,
    thread,
    time::{Duration, Instant},
};

use octarium_api::{Command as ApiCommand, ErrorCode, WorkspaceKey};
use octarium_client::{ClientControl, PtySize, PtyStatus, RemotePty, RemoteWorkspace};
use octarium_domain::workspace::{ProjectId, WorkspaceDefinition, WorkspaceId};
#[path = "support/binaries.rs"]
mod binaries;
#[path = "pty/managed.rs"]
mod managed;
#[path = "pty/replay.rs"]
mod replay;
#[path = "support/process.rs"]
mod support;
use support::TestDaemon;

struct Fixture {
    _directory: tempfile::TempDir,
    daemon: TestDaemon,
    control: ClientControl,
    key: WorkspaceKey,
    root: PathBuf,
}
impl Fixture {
    fn new() -> Self {
        Self::with_fake_agent(false)
    }
    fn with_fake_agent(fake: bool) -> Self {
        let directory = tempfile::tempdir().expect("fixture directory");
        let root = directory.path().join("workspace");
        std::fs::create_dir(&root).expect("fixture workspace");
        let root = root.canonicalize().expect("canonical fixture root");
        let socket = directory.path().join("daemon.sock");
        let mut command = Command::new(crate::binaries::daemon_binary());
        command
            .arg("--listen")
            .arg(&socket)
            .env("OCTARIUM_UI_DATA_DIR", directory.path().join("store"))
            .env("OCTARIUM_SESSION_DIR", directory.path().join("sessions"))
            .env("OCTARIUM_DAEMON_FIXTURE_AGENT", "1")
            .env("SHELL", "/bin/sh");
        if fake {
            use std::os::unix::fs::PermissionsExt as _;
            let executable = directory.path().join("fake-pi");
            std::fs::write(&executable, r#"#!/usr/bin/env python3
import os, sys, json, socket
if '--version' in sys.argv:
    if os.path.exists(__file__ + '.slow'):
        import time
        with open(__file__ + '.probe', 'w') as f: f.write(str(os.getpid()))
        time.sleep(60)
    print('0.84.4'); sys.exit(0)
print('FAKE_AGENT_PID=' + str(os.getpid()), flush=True)
print('FAKE_EXTENSION=' + sys.argv[sys.argv.index('--extension')+1], flush=True)
seq = 0
if '--session' in sys.argv:
    transcript = sys.argv[sys.argv.index('--session')+1]
    with open(transcript) as f: session = json.loads(f.readline())['id']
else:
    session = 'fake-session'
    transcript = os.path.join(os.path.dirname(__file__), session + '.jsonl')
    with open(transcript, 'w') as f: f.write(json.dumps(dict(type='session', id=session)) + '\n')
def emit(event):
    global seq
    seq += 1
    payload = dict(token=os.environ['OCTARIUM_PI_OBSERVER_TOKEN'], event=event, session=session, transcript=transcript, stream='fake-process', seq=seq)
    with socket.socket(socket.AF_UNIX, socket.SOCK_STREAM) as s:
        s.connect(os.environ['OCTARIUM_PI_OBSERVER_SOCKET']); s.sendall(json.dumps(payload).encode())
emit('observer.connected')
for line in sys.stdin:
    if line.strip() == 'work': emit('PiAgentStart'); print('FAKE_WORK', flush=True)
    elif line.strip() == 'done': emit('PiSettled'); print('FAKE_DONE', flush=True)
    elif line.strip() == 'switch':
        session = 'switched-session'
        transcript = os.path.join(os.path.dirname(__file__), session + '.jsonl')
        with open(transcript, 'w') as f: f.write(json.dumps(dict(type='session', id=session)) + '\n')
        emit('SessionReady'); emit('PiSettled')
"#).expect("fake executable");
            std::fs::set_permissions(&executable, std::fs::Permissions::from_mode(0o700))
                .expect("executable permissions");
            command.env("OCTARIUM_PI_BIN", &executable);
        }
        let mut daemon = TestDaemon::spawn(command);
        let deadline = Instant::now() + Duration::from_secs(10);
        let control = loop {
            if let Some(status) = daemon.try_wait().expect("daemon status") {
                panic!("daemon exited {status}: {}", daemon.diagnostics());
            }
            if let Ok(control) = ClientControl::connect_socket(&socket, "pty-fixture", "0.0.0") {
                break control;
            }
            assert!(Instant::now() < deadline, "daemon readiness timeout");
            thread::sleep(Duration::from_millis(10));
        };
        control
            .registry_command(&ApiCommand::RegisterProject {
                root: root.clone(),
                display_name: "PTY fixture".into(),
                description: None,
            })
            .expect("register project");
        let workspace = WorkspaceId::parse("pty-fixture").expect("workspace identity");
        control
            .registry_command(&ApiCommand::RegisterWorkspace {
                definition: WorkspaceDefinition {
                    id: workspace.clone(),
                    project_id: ProjectId::from_persisted_path(&root).expect("project identity"),
                    name: "PTY fixture".into(),
                    session_ids: Vec::new(),
                },
            })
            .expect("register workspace");
        let key = WorkspaceKey {
            backend: control
                .bootstrap()
                .service
                .backend
                .to_api()
                .expect("backend identity"),
            workspace,
        };
        Self {
            _directory: directory,
            daemon,
            control,
            key,
            root,
        }
    }
    fn open(&self) -> RemoteWorkspace {
        self.control
            .open_workspace_key(self.key.clone())
            .expect("acquired workspace")
    }
}
fn size(rows: u16, columns: u16) -> PtySize {
    PtySize {
        rows,
        columns,
        pixel_width: 0,
        pixel_height: 0,
    }
}
fn collect_until(pty: &RemotePty, cursor: &mut u64, needle: &str) -> Vec<u8> {
    let deadline = Instant::now() + Duration::from_secs(10);
    let mut bytes = Vec::new();
    loop {
        let output = pty.read(*cursor).expect("PTY read");
        assert!(!output.gap, "unexpected output gap");
        *cursor = output.next;
        bytes.extend(output.bytes);
        if String::from_utf8_lossy(&bytes).contains(needle) {
            return bytes;
        }
        assert!(
            Instant::now() < deadline,
            "PTY output timeout: {} ({:?})",
            String::from_utf8_lossy(&bytes),
            output.status
        );
        assert!(
            !matches!(output.status, PtyStatus::Failed { .. }),
            "PTY failed: {:?}",
            output.status
        );
        thread::sleep(Duration::from_millis(10));
    }
}
fn wait_closed(pty: &RemotePty) {
    let deadline = Instant::now() + Duration::from_secs(3);
    loop {
        let output = pty.read(0).expect("PTY terminal status");
        if matches!(
            output.status,
            PtyStatus::Exited { .. } | PtyStatus::Failed { .. }
        ) {
            return;
        }
        assert!(Instant::now() < deadline, "PTY close exceeded deadline");
        thread::sleep(Duration::from_millis(10));
    }
}

#[test]
fn daemon_pty_preserves_process_output_and_resize_across_last_observer_drop() {
    let fixture = Fixture::new();
    let workspace = fixture.open();
    let pty = workspace.open_pty(size(24, 80)).expect("remote PTY");
    let terminal = pty.id();
    pty.write(b"printf '\\107\\157\\164\\055\\160\\164\\171\\012'; pwd; stty size\n")
        .expect("shell input");
    let mut cursor = 0;
    let bytes = collect_until(&pty, &mut cursor, "24 80");
    let text = String::from_utf8_lossy(&bytes);
    assert!(
        text.contains("Got-pty"),
        "escaped output must come from the child"
    );
    assert!(text.contains(fixture.root.to_str().expect("UTF-8 fixture root")));
    pty.write(b"saved_daemon_value=retained\n")
        .expect("set process-local variable");
    pty.write(b"printf '\\122\\105\\101\\104\\131\\012'\n")
        .expect("shell barrier");
    collect_until(&pty, &mut cursor, "READY");
    drop(pty);
    drop(workspace);
    let replacement = fixture.open();
    let pty = replacement.attach_pty(terminal).expect("terminal mapping");
    let mapped = pty.mapped_cursor();
    let mapped_output = pty.read(mapped).expect("mapped tail");
    assert!(
        !mapped_output.gap,
        "mapping must start inside retained output"
    );
    pty.resize(size(33, 101)).expect("remote physical resize");
    pty.write(b"printf '%s\\n' \"$saved_daemon_value\"; stty size\n")
        .expect("retained shell input");
    let bytes = collect_until(&pty, &mut cursor, "33 101");
    assert!(
        String::from_utf8_lossy(&bytes).contains("retained"),
        "reattach must not spawn a new shell"
    );
    assert_eq!(
        pty.write(&[]).expect_err("empty write refused").code,
        ErrorCode::InvalidInput
    );
    assert_eq!(
        pty.write(&vec![0; 16385])
            .expect_err("large write refused")
            .code,
        ErrorCode::InvalidInput
    );
    assert_eq!(
        pty.resize(size(0, 80)).expect_err("zero rows refused").code,
        ErrorCode::InvalidInput
    );
    assert_eq!(
        pty.read(u64::MAX).expect_err("future cursor refused").code,
        ErrorCode::InvalidInput
    );
    pty.close().expect("explicit close");
    wait_closed(&pty);
    pty.close().expect("idempotent close");
    assert_eq!(
        pty.write(b"exit\n")
            .expect_err("closed terminal input refused")
            .code,
        ErrorCode::Stopping
    );
}

#[test]
fn named_shell_reconnects_while_live_and_reopens_after_cleanup() {
    let fixture = Fixture::new();
    let workspace = fixture.open();
    let terminal = octarium_domain::workspace::WorkspaceTerminalId::parse("saved-shell")
        .expect("terminal identity");
    let pty = workspace
        .pty_opener()
        .open_terminal(size(24, 80), &terminal)
        .expect("named shell");
    let id = pty.id();
    drop(pty);
    drop(workspace);
    let workspace = fixture.open();
    let pty = workspace
        .pty_opener()
        .open_terminal(size(24, 80), &terminal)
        .expect("reattach live named shell");
    assert_eq!(pty.id(), id);
    pty.write(b"exit\n").expect("normal shell exit");
    wait_closed(&pty);
    let replacement = workspace
        .pty_opener()
        .open_terminal(size(24, 80), &terminal)
        .expect("new shell without waiting for retained output expiry");
    assert_ne!(replacement.id(), id);
    replacement
        .write(b"printf '%s%s\\n' NEW_ SHELL\n")
        .expect("replacement shell input");
    collect_until(&replacement, &mut 0, "NEW_SHELL");
    replacement.close().expect("close replacement shell");
    wait_closed(&replacement);
}

#[test]
fn daemon_pty_reports_bounded_output_gaps_and_drains_foreground_processes() {
    let mut fixture = Fixture::new();
    let workspace = fixture.open();
    let pty = workspace.open_pty(size(24, 80)).expect("remote PTY");
    pty.write(b"head -c 1200000 /dev/zero | tr '\\000' x; printf '\\104\\117\\116\\105\\012'\n")
        .expect("bounded output stress");
    let deadline = Instant::now() + Duration::from_secs(10);
    let first = loop {
        let output = pty.read(0).expect("bounded output read");
        if output.first > 0 {
            assert!(output.gap);
            break output.first;
        }
        assert!(
            Instant::now() < deadline,
            "PTY did not produce bounded output"
        );
        thread::sleep(Duration::from_millis(10));
    };
    let mut cursor = first;
    let mut retained = 0;
    loop {
        let output = pty.read(cursor).expect("retained output read");
        // The producer can evict another prefix while this reader catches up.
        retained += output.bytes.len();
        cursor = output.next;
        if String::from_utf8_lossy(&output.bytes).contains("DONE") {
            break;
        }
        assert!(Instant::now() < deadline, "PTY output completion timeout");
    }
    assert!(
        retained <= (1 << 20) + (64 << 10),
        "bounded producer replay plus one racing prefix"
    );
    let mapped = workspace.attach_pty(pty.id()).expect("terminal mapping");
    assert!(
        mapped.mapped_cursor() > 0,
        "mapping starts at retained first"
    );
    let mapped_output = mapped.read(mapped.mapped_cursor()).expect("mapped tail");
    assert!(
        !mapped_output.gap,
        "a newly mapped observer must not report a false gap"
    );
    pty.write(b"echo $$ > shell.pid; sh -c 'echo $$ > foreground.pid; exec sleep 60'\n")
        .expect("foreground workload");
    let deadline = Instant::now() + Duration::from_secs(5);
    let (shell, foreground) = loop {
        let pids = (|| {
            let shell = std::fs::read_to_string(fixture.root.join("shell.pid"))
                .ok()?
                .trim()
                .parse::<i32>()
                .ok()?;
            let foreground = std::fs::read_to_string(fixture.root.join("foreground.pid"))
                .ok()?
                .trim()
                .parse::<i32>()
                .ok()?;
            Some((shell, foreground))
        })();
        if let Some(pids) = pids {
            break pids;
        }
        assert!(
            Instant::now() < deadline,
            "fixture foreground child did not start"
        );
        thread::sleep(Duration::from_millis(10));
    };
    // Real SIGTERM must drain the shell/process group rather than relying on
    // TestDaemon::drop's emergency kill. The guard still handles assertion panic.
    unsafe {
        libc::kill(fixture.daemon.id() as i32, libc::SIGTERM);
    }
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        if let Some(status) = fixture.daemon.try_wait().expect("daemon drain status") {
            assert!(
                status.success(),
                "daemon drain failed: {}",
                fixture.daemon.diagnostics()
            );
            break;
        }
        assert!(Instant::now() < deadline, "daemon drain exceeded deadline");
        thread::sleep(Duration::from_millis(10));
    }
    for pid in [shell, foreground] {
        let deadline = Instant::now() + Duration::from_secs(3);
        while unsafe { libc::kill(pid, 0) } == 0 {
            assert!(
                Instant::now() < deadline,
                "daemon left its fixture PTY process {pid} alive"
            );
            thread::sleep(Duration::from_millis(10));
        }
        assert_eq!(
            std::io::Error::last_os_error().raw_os_error(),
            Some(libc::ESRCH)
        );
    }
}
