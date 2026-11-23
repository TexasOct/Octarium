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
    sync::Arc,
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
use ipc::{auth, control, unix::UnixHalf};
use octarium_bootstrap::LocalPaths;
use octarium_host::{RuntimeDependencies, StartupConfig};
use octarium_logging::LoggingGuard;
use octarium_protocol::{Epoch, FrameHeader, FrameKind, Limits, PROTOCOL_VERSION, ServerIdentity};
use octarium_transport::{
    DuplexTransport, FrameLane, HandshakeError, Transport, TransportError, UnixAcceptor,
    UnixTransport, prepare_accept,
};
use tokio::{
    io::{Interest, unix::AsyncFd},
    runtime::Runtime,
    signal::unix::{SignalKind, signal},
    sync::{OwnedSemaphorePermit, Semaphore, watch},
    task::JoinSet,
};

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
    let result = (|| {
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(1)
            .max_blocking_threads(control::IPC_BLOCKING_THREADS)
            .thread_name("octarium-ipc")
            .enable_io()
            .enable_time()
            .build()
            .context("starting daemon Tokio runtime")?;
        let result = serve(path, &runtime);
        // Service shutdown already gave accepted work a bounded drain window.
        runtime.shutdown_background();
        result
    })();
    if let Some(guard) = logging {
        logging::shutdown(guard);
    }
    result
}

fn serve(path: PathBuf, runtime: &Runtime) -> Result<()> {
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
    let state =
        Arc::new(DaemonState::new(owner, info, capabilities, service).with_store_lock(store_lock));
    state.files.start_cleanup();
    // Install signal receivers before publishing the endpoint. The main
    // thread stays outside the runtime for synchronous backend shutdown.
    let (term, interrupt) = {
        let _entered = runtime.enter();
        (
            signal(SignalKind::terminate())?,
            signal(SignalKind::interrupt())?,
        )
    };
    logging::started(
        PROTOCOL_VERSION,
        octarium_wire::MIN_WIRE_SCHEMA_VERSION,
        octarium_wire::WIRE_SCHEMA_VERSION,
        MAX_CONNECTIONS,
    );

    if let Some(parent) = path.parent() {
        ensure_private_dir(parent).inspect_err(|_| logging::start_failed("socket_directory"))?;
    }
    let expected_token = auth::load_or_create(&path)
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
    acceptor
        .set_nonblocking(true)
        .context("making the listening socket pollable")
        .inspect_err(|_| logging::start_failed("socket_nonblocking"))?;
    let identity = ServerIdentity {
        backend_id: state.info().backend_id.clone(),
        epoch: state.info().epoch,
        hostname: metadata::hostname(),
    };
    let (stop, _) = watch::channel(false);
    let context = Connections {
        state: state.clone(),
        identity,
        token: expected_token.into(),
        tasks: control::IpcTasks::new(runtime.handle().clone()),
    };
    let mut peers = JoinSet::new();
    let accept_result =
        runtime.block_on(context.accept(acceptor, term, interrupt, &stop, &mut peers));
    logging::shutdown_started();
    let shutdown_started = Instant::now();
    stop.send_replace(true);
    let shutdown_result = state.shutdown();
    // Running frame routing and origin cleanup retain the state/store lock.
    // Don't wait forever for native I/O or a failed backend to unwind.
    if runtime
        .block_on(async {
            tokio::time::timeout(Duration::from_secs(5), async {
                while let Some(result) = peers.join_next().await {
                    log_connection_task(result);
                }
            })
            .await
        })
        .is_err()
    {
        eprintln!("timed out draining daemon connections");
    }
    if let Err(error) = shutdown_result {
        logging::shutdown_failed();
        return Err(anyhow!("shutting the backend down: {error}"));
    }
    logging::stopped(shutdown_started.elapsed());
    accept_result
}

// Output leases have their own 128-stream bound. Leave another 128 lane
// slots for business/control connections and bounded in-flight handshakes.
const MAX_CONNECTIONS: usize = 256;

#[derive(Clone)]
struct Connections {
    state: Arc<DaemonState>,
    identity: ServerIdentity,
    token: Arc<str>,
    tasks: control::IpcTasks,
}

impl Connections {
    async fn accept(
        self,
        acceptor: UnixAcceptor,
        mut term: tokio::signal::unix::Signal,
        mut interrupt: tokio::signal::unix::Signal,
        stop: &watch::Sender<bool>,
        peers: &mut JoinSet<()>,
    ) -> Result<()> {
        let listener = AsyncFd::with_interest(acceptor, Interest::READABLE)
            .context("registering the listening socket")
            .inspect_err(|_| logging::start_failed("socket_registration"))?;
        logging::listening(PROTOCOL_VERSION);
        let slots = Arc::new(Semaphore::new(MAX_CONNECTIONS));
        loop {
            tokio::select! {
                biased;
                _ = term.recv() => return Ok(()),
                _ = interrupt.recv() => return Ok(()),
                Some(result) = peers.join_next(), if !peers.is_empty() => log_connection_task(result),
                socket = listener.async_io(Interest::READABLE, |listener| {
                    listener.try_accept()?.ok_or_else(|| std::io::ErrorKind::WouldBlock.into())
                }) => {
                    let socket = socket.context("accepting a client").inspect_err(|_| logging::accept_failed())?;
                    let Ok(slot) = slots.clone().try_acquire_owned() else {
                        logging::connection_refused(MAX_CONNECTIONS, MAX_CONNECTIONS);
                        continue;
                    };
                    peers.spawn(self.clone().serve(socket, stop.subscribe(), slot));
                }
            }
        }
    }

    async fn serve(
        self,
        socket: UnixTransport,
        mut stop: watch::Receiver<bool>,
        slot: OwnedSemaphorePermit,
    ) {
        let (mut reader, mut writer, cancel) = match split(socket) {
            Ok(halves) => halves,
            Err(error) => {
                logging::transport_failed(&error);
                return;
            }
        };
        let first = tokio::select! {
            biased;
            _ = stop.wait_for(|stop| *stop) => return,
            result = tokio::time::timeout(Duration::from_secs(5), reader.receive()) => match result {
                Ok(Ok(frame)) => frame,
                Ok(Err(error)) => { logging::transport_failed(&error); return; }
                Err(_) => { logging::first_frame_timed_out(); return; }
            }
        };
        let _slot = slot;
        if FrameHeader::decode(&first).is_ok_and(|header| header.kind == FrameKind::OutputBind) {
            // Keep the async halves and native decoder, including read-ahead.
            if let Err(error) = ipc::pty_lane::serve(
                reader,
                writer,
                cancel,
                &first,
                &self.token,
                self.state,
                stop,
            )
            .await
            {
                logging::connection_failed(
                    logging::Lane::PtyOutput,
                    "output",
                    error.downcast_ref::<TransportError>(),
                );
                eprintln!("PTY output connection ended: {error:#}");
            }
            return;
        }
        let handshake = async {
            let (reply, session) = prepare_accept(
                &first,
                self.identity,
                Limits::default(),
                octarium_protocol::WireSchemaRange::new(
                    octarium_wire::MIN_WIRE_SCHEMA_VERSION,
                    octarium_wire::WIRE_SCHEMA_VERSION,
                ),
                |hello| auth::authorize(&self.token, hello.credential.as_deref()),
            )?;
            writer.send(&reply, Duration::from_secs(2)).await?;
            session.map_err(HandshakeError::Refused)
        };
        let session = tokio::select! {
            biased;
            _ = stop.wait_for(|stop| *stop) => return,
            result = handshake => match result {
                Ok(session) => session,
                Err(error) => { logging::handshake_failed(&error); return; }
            },
        };
        logging::client_connected(logging::Lane::Business);
        if let Err(error) = control::serve(
            reader, writer, cancel, session, self.state, self.tasks, stop,
        )
        .await
        {
            eprintln!("connection ended: {error:#}");
        }
    }
}

fn split(
    socket: UnixTransport,
) -> Result<(UnixHalf, UnixHalf, Box<dyn Transport>), TransportError> {
    let FrameLane {
        reader,
        writer,
        cancel,
    } = socket.into_lane(Duration::from_secs(2))?;
    Ok((UnixHalf::new(reader)?, UnixHalf::new(writer)?, cancel))
}

fn log_connection_task(result: Result<(), tokio::task::JoinError>) {
    if let Err(error) = result {
        eprintln!("connection task failed: {error}");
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
