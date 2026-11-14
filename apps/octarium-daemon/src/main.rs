//! The local backend daemon.
//!
//! The daemon owns the backend: it opens the store, composes the built-in
//! agents, hosts the backend owner and serves typed queries, commands and
//! workspace acquisition over the protocol. Clients complete `Hello`/`Ready`,
//! keep the lane with `Ping`/`Pong`, and send business operations whose payload
//! schema travels with each request.
use std::{
    fs,
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicUsize, Ordering},
    },
    thread,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

mod agents;
mod backend;
mod ipc;

use anyhow::{Context, Result, anyhow, bail};
use backend::{host::Host, lock, state::DaemonState};
use ipc::{connection, security};
use octarium_bootstrap::LocalPaths;
use octarium_host::StartupConfig;
use octarium_protocol::{Epoch, Limits, PROTOCOL_VERSION, ServerIdentity};
use octarium_transport::{Transport, UnixAcceptor, accept_first_frame};

fn main() -> Result<()> {
    // Native agent hooks run the daemon executable, never a UI entrypoint.
    if octarium_terminal_agents::run_hook_helper() {
        return Ok(());
    }
    let path = listen_path()?;

    // Open the backend before the socket exists: a client that can connect
    // must never reach a daemon that has not finished taking ownership.
    let config = StartupConfig::from_environment();
    let store_lock = lock::StoreLock::acquire(&config.metadata_path)?;
    let host = Host::open(config, epoch())?;
    let (owner, info, capabilities) = host.into_parts();
    let service = octarium_api::ServiceId {
        backend: octarium_api::BackendId::parse(info.backend_id.clone())
            .map_err(|error| anyhow!("owner backend id: {error}"))?,
        epoch: info.epoch.0,
    };
    let state = Arc::new(DaemonState::new(owner, info, capabilities, service));
    state.files.start_cleanup();
    // Handle termination before the socket can be reached: once a client can
    // connect, a stop request must drain rather than kill the process.
    install_signal_handlers();
    println!(
        "octarium-daemon owns backend {} at epoch {} (wire schema {}..={})",
        state.info().backend_id,
        state.info().epoch,
        octarium_wire::MIN_WIRE_SCHEMA_VERSION,
        octarium_wire::WIRE_SCHEMA_VERSION
    );

    if let Some(parent) = path.parent() {
        ensure_private_dir(parent)?;
    }
    let expected_token = security::load_or_create(&path)
        .with_context(|| format!("publishing the user token beside {}", path.display()))?;
    let acceptor =
        UnixAcceptor::bind(&path).with_context(|| format!("binding {}", path.display()))?;
    // The parent directory is private, and the socket itself is owner-only:
    // local clients never need group or world access.
    fs::set_permissions(acceptor.path(), fs::Permissions::from_mode(0o600))
        .with_context(|| format!("making {} owner-only", acceptor.path().display()))?;
    println!(
        "octarium-daemon listening on {} (protocol {PROTOCOL_VERSION})",
        acceptor.path().display()
    );

    acceptor
        .set_nonblocking(true)
        .context("making the listening socket pollable")?;
    let identity = ServerIdentity {
        backend_id: state.info().backend_id.clone(),
        epoch: state.info().epoch,
    };
    while !STOP.load(Ordering::Relaxed) {
        let Some(mut lane) = acceptor.try_accept().context("accepting a client")? else {
            thread::sleep(Duration::from_millis(20));
            continue;
        };
        if ACTIVE_CONNECTIONS.fetch_add(1, Ordering::AcqRel) >= MAX_CONNECTIONS {
            ACTIVE_CONNECTIONS.fetch_sub(1, Ordering::AcqRel);
            eprintln!("refusing a connection: the daemon already serves {MAX_CONNECTIONS} lanes");
            continue;
        }
        let state = state.clone();
        let identity = identity.clone();
        let expected_token = expected_token.clone();
        thread::spawn(move || {
            let _slot = ConnectionSlot;
            let first = match lane.receive_timeout(Duration::from_secs(5)) {
                Ok(frame) => frame,
                _ => return,
            };
            if octarium_protocol::FrameHeader::decode(&first)
                .is_ok_and(|header| header.kind == octarium_protocol::FrameKind::OutputBind)
            {
                if let Err(error) = ipc::pty_output::serve(lane, &first, &expected_token, state) {
                    eprintln!("PTY output connection ended: {error:#}");
                }
                return;
            }
            let (session, lane) = match accept_first_frame(
                lane,
                &first,
                identity,
                Limits::default(),
                octarium_protocol::WireSchemaRange::new(
                    octarium_wire::MIN_WIRE_SCHEMA_VERSION,
                    octarium_wire::WIRE_SCHEMA_VERSION,
                ),
                |hello| {
                    hello.check().and_then(|()| {
                        security::authorize(&expected_token, hello.credential.as_deref())
                    })
                },
            ) {
                Ok(accepted) => accepted,
                Err(error) => {
                    eprintln!("handshake failed: {error}");
                    return;
                }
            };
            if let Err(error) = connection::serve(lane, session, state) {
                eprintln!("connection ended: {error:#}");
            }
        });
    }

    println!("octarium-daemon shutting down");
    drop(acceptor);
    state
        .shutdown()
        .map_err(|error| anyhow!("shutting the backend down: {error}"))?;
    println!("octarium-daemon stopped");
    drop(store_lock);
    Ok(())
}

/// Set when the process is asked to terminate.
static STOP: AtomicBool = AtomicBool::new(false);
/// Concurrent lanes this daemon accepts before refusing new peers.
// Output leases have their own 128-stream bound. Leave another 128 lane
// slots for business/control connections and bounded in-flight handshakes.
const MAX_CONNECTIONS: usize = 256;
static ACTIVE_CONNECTIONS: AtomicUsize = AtomicUsize::new(0);

/// Releases one connection slot when its serving thread ends.
struct ConnectionSlot;

impl Drop for ConnectionSlot {
    fn drop(&mut self) {
        ACTIVE_CONNECTIONS.fetch_sub(1, Ordering::AcqRel);
    }
}

/// Treat a termination request as a request to shut the owned backend down.
///
/// The flag is lock-free, so recording it is safe inside the handler; the
/// accept loop performs the orderly shutdown and then exits.
fn install_signal_handlers() {
    extern "C" fn mark(_: libc::c_int) {
        STOP.store(true, Ordering::Relaxed);
    }
    let handler: extern "C" fn(libc::c_int) = mark;
    unsafe {
        libc::signal(libc::SIGTERM, handler as libc::sighandler_t);
        libc::signal(libc::SIGINT, handler as libc::sighandler_t);
    }
}

fn epoch() -> Epoch {
    Epoch(
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|elapsed| elapsed.as_nanos())
            .unwrap_or_default(),
    )
}

fn ensure_private_dir(path: &Path) -> Result<()> {
    fs::create_dir_all(path).with_context(|| format!("creating {}", path.display()))?;
    fs::set_permissions(path, fs::Permissions::from_mode(0o700))
        .with_context(|| format!("securing {}", path.display()))?;
    Ok(())
}

fn listen_path() -> Result<PathBuf> {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let default = || LocalPaths::discover().socket().to_path_buf();

    match arguments.as_slice() {
        [] => Ok(default()),
        [flag] if flag == "--listen" => bail!("--listen needs a socket path"),
        [flag, path] if flag == "--listen" => Ok(PathBuf::from(path)),
        [flag] if flag == "--help" || flag == "-h" => {
            println!(
                "usage: octarium-daemon [--listen <socket path>]\n\
                 \n\
                 Runs the local backend daemon. The default socket lives in\n\
                 the private per-user runtime directory (or a per-uid\n\
                 temporary fallback)."
            );
            std::process::exit(0);
        }
        flags => bail!("unknown arguments {flags:?}; try --help"),
    }
}
