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
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

mod agents;
mod backend;
mod ipc;
mod logging;
mod metadata;

use anyhow::{Context, Result, anyhow, bail};
use backend::{
    host::{Host, lock::StoreLock},
    state::DaemonState,
};
use ipc::{connection, security};
use octarium_bootstrap::LocalPaths;
use octarium_host::{RuntimeDependencies, StartupConfig};
use octarium_logging::LoggingGuard;
use octarium_protocol::{Epoch, Limits, PROTOCOL_VERSION, ServerIdentity};
use octarium_transport::{Transport, TransportError, UnixAcceptor, accept_first_frame};

fn main() -> Result<()> {
    // Native agent hooks run the daemon executable, never a UI entrypoint.
    if octarium_terminal_agents::run_hook_helper() || octarium_terminal_agents::run_shell_helper() {
        return Ok(());
    }
    let path = listen_path()?;

    // `--help` and native hooks exit above without creating log files. A
    // failed logging start degrades to stderr rather than blocking the daemon.
    let logging: Option<LoggingGuard> = match logging::start() {
        Ok(guard) => Some(guard),
        Err(error) => {
            eprintln!("octarium-daemon logging unavailable: {error}");
            None
        }
    };
    if let Some(guard) = logging.as_ref() {
        logging::install(guard.logger());
    }
    let result = serve(path);
    if let Some(guard) = logging {
        logging::shutdown(guard);
    }
    result
}

fn serve(path: PathBuf) -> Result<()> {
    // Open the backend before the socket exists: a client that can connect
    // must never reach a daemon that has not finished taking ownership.
    let config = StartupConfig::from_environment();
    let store_lock = StoreLock::acquire(&config.metadata_path)
        .inspect_err(|_| logging::start_failed("store_lock"))?;
    let mut dependencies: RuntimeDependencies = agents::dependencies();
    if let Some(logger) = logging::logger() {
        dependencies = dependencies.with_logger(logger.clone());
    }
    let host = Host::open(config, epoch(), dependencies)
        .inspect_err(|_| logging::start_failed("backend_open"))?;
    let (owner, info, capabilities) = host.into_parts();
    let service = octarium_api::ServiceId {
        backend: octarium_api::BackendId::parse(info.backend_id.clone()).map_err(|error| {
            logging::start_failed("backend_identity");
            anyhow!("owner backend id: {error}")
        })?,
        epoch: info.epoch.0,
    };
    let state = Arc::new(DaemonState::new(owner, info, capabilities, service));
    state.files.start_cleanup();
    // Handle termination before the socket can be reached: once a client can
    // connect, a stop request must drain rather than kill the process.
    install_signal_handlers();
    logging::started(
        PROTOCOL_VERSION,
        octarium_wire::MIN_WIRE_SCHEMA_VERSION,
        octarium_wire::WIRE_SCHEMA_VERSION,
        MAX_CONNECTIONS,
    );

    if let Some(parent) = path.parent() {
        ensure_private_dir(parent).inspect_err(|_| logging::start_failed("socket_directory"))?;
    }
    let expected_token = security::load_or_create(&path)
        .with_context(|| format!("publishing the user token beside {}", path.display()))
        .inspect_err(|_| logging::start_failed("token"))?;
    let acceptor = UnixAcceptor::bind(&path)
        .with_context(|| format!("binding {}", path.display()))
        .inspect_err(|_| logging::start_failed("socket_bind"))?;
    // The parent directory is private, and the socket itself is owner-only:
    // local clients never need group or world access.
    fs::set_permissions(acceptor.path(), fs::Permissions::from_mode(0o600))
        .with_context(|| format!("making {} owner-only", acceptor.path().display()))
        .inspect_err(|_| logging::start_failed("socket_permissions"))?;
    logging::listening(PROTOCOL_VERSION);

    acceptor
        .set_nonblocking(true)
        .context("making the listening socket pollable")
        .inspect_err(|_| logging::start_failed("socket_nonblocking"))?;
    let identity = ServerIdentity {
        backend_id: state.info().backend_id.clone(),
        epoch: state.info().epoch,
        hostname: metadata::hostname(),
    };
    while !STOP.load(Ordering::Relaxed) {
        let Some(mut lane) = acceptor
            .try_accept()
            .context("accepting a client")
            .inspect_err(|_| logging::accept_failed())?
        else {
            thread::sleep(Duration::from_millis(20));
            continue;
        };
        let previous = ACTIVE_CONNECTIONS.fetch_add(1, Ordering::AcqRel);
        if previous >= MAX_CONNECTIONS {
            ACTIVE_CONNECTIONS.fetch_sub(1, Ordering::AcqRel);
            logging::connection_refused(previous, MAX_CONNECTIONS);
            continue;
        }
        let state = state.clone();
        let identity = identity.clone();
        let expected_token = expected_token.clone();
        thread::spawn(move || {
            let _slot = ConnectionSlot;
            let first = match lane.receive_timeout(Duration::from_secs(5)) {
                Ok(frame) => frame,
                Err(TransportError::Timeout) => {
                    logging::first_frame_timed_out();
                    return;
                }
                Err(error) => {
                    logging::transport_failed(&error);
                    return;
                }
            };
            // Native socket setup stays at the composition edge. IPC drivers
            // receive explicit I/O ownership, not a cloneable Unix socket.
            let mut lane = match octarium_transport::DuplexTransport::into_lane(
                lane,
                Duration::from_secs(2),
            ) {
                Ok(lane) => lane,
                Err(error) => {
                    logging::transport_failed(&error);
                    return;
                }
            };
            if octarium_protocol::FrameHeader::decode(&first)
                .is_ok_and(|header| header.kind == octarium_protocol::FrameKind::OutputBind)
            {
                let result = match ipc::output_admission::accept(
                    &mut lane,
                    &first,
                    &expected_token,
                    &state.outputs,
                ) {
                    Ok(Some(lease)) => ipc::pty_output::serve(lane, lease, state),
                    Ok(None) => return,
                    Err(error) => Err(error),
                };
                if let Err(error) = result {
                    logging::connection_failed(
                        logging::Lane::PtyOutput,
                        "output",
                        error.downcast_ref::<octarium_transport::TransportError>(),
                    );
                    eprintln!("PTY output connection ended: {error:#}");
                }
                return;
            }
            let session = match accept_first_frame(
                &mut lane,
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
                Ok((session, _)) => session,
                Err(error) => {
                    let _ = lane.shutdown();
                    logging::handshake_failed(&error);
                    eprintln!("handshake failed: {error}");
                    return;
                }
            };
            logging::client_connected(logging::Lane::Business);
            if let Err(error) = connection::serve(lane, session, state) {
                // The connection owner records its first typed terminal reason.
                eprintln!("connection ended: {error:#}");
            }
        });
    }

    logging::shutdown_started();
    let shutdown_started = Instant::now();
    drop(acceptor);
    if let Err(error) = state.shutdown() {
        logging::shutdown_failed();
        return Err(anyhow!("shutting the backend down: {error}"));
    }
    logging::stopped(shutdown_started.elapsed());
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
