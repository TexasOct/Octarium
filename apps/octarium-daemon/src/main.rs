//! The local backend daemon.
//!
//! The daemon owns the backend: it opens the store, composes the built-in
//! agents, hosts the backend owner and advertises its identity and limits over
//! the protocol. Clients complete `Hello`/`Ready`, keep the lane with
//! `Ping`/`Pong`, look the backend up with `backend.info` and may ask for any
//! other operation, which is refused by name until its schema is served.

use std::{
    fs,
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, Ordering},
    thread,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

mod dispatch;
mod host;

use anyhow::{Context, Result, bail};
use host::Host;
use octarium_host::StartupConfig;
use octarium_protocol::{
    Epoch, FrameKind, Limits, OPERATION_BACKEND_INFO, OperationRequest, PROTOCOL_VERSION,
    ServerIdentity, decode_payload, encode_payload,
};
use octarium_transport::{
    Session, Transport, TransportError, UnixAcceptor, UnixTransport, accept_with,
};

fn main() -> Result<()> {
    let path = listen_path()?;

    // Open the backend before the socket exists: a client that can connect
    // must never reach a daemon that has not finished taking ownership.
    let mut host = Host::open(StartupConfig::from_environment(), epoch())?;
    // Handle termination before the socket can be reached: once a client can
    // connect, a stop request must drain rather than kill the process.
    install_signal_handlers();
    println!(
        "octarium-daemon owns backend {} at epoch {} with {} capabilities",
        host.info().backend_id,
        host.info().epoch,
        OPERATION_BACKEND_INFO
    );

    if let Some(parent) = path.parent() {
        ensure_private_dir(parent)?;
    }
    let acceptor =
        UnixAcceptor::bind(&path).with_context(|| format!("binding {}", path.display()))?;
    println!(
        "octarium-daemon listening on {} (protocol {PROTOCOL_VERSION})",
        acceptor.path().display()
    );

    acceptor
        .set_nonblocking(true)
        .context("making the listening socket pollable")?;
    let identity = ServerIdentity {
        backend_id: host.info().backend_id.clone(),
        epoch: host.info().epoch,
    };
    let backend = host.info().clone();
    while !STOP.load(Ordering::Relaxed) {
        let Some(lane) = acceptor.try_accept().context("accepting a client")? else {
            thread::sleep(Duration::from_millis(20));
            continue;
        };
        let identity = identity.clone();
        let backend = backend.clone();
        thread::spawn(move || {
            if let Err(error) = serve(lane, identity, &backend) {
                eprintln!("connection ended: {error:#}");
            }
        });
    }

    println!("octarium-daemon shutting down");
    host.shutdown().context("shutting the backend down")?;
    drop(acceptor);
    println!("octarium-daemon stopped");
    Ok(())
}

/// Set when the process is asked to terminate.
static STOP: AtomicBool = AtomicBool::new(false);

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

/// Handshake, then answer keepalives until the peer closes the lane.
fn serve(
    lane: UnixTransport,
    identity: ServerIdentity,
    backend: &octarium_protocol::BackendInfo,
) -> Result<()> {
    let (session, mut lane) = accept_with(lane, identity, Limits::default(), |hello| hello.check())
        .map_err(|error| anyhow::anyhow!("the handshake failed: {error}"))?;
    println!("client connected: {}", describe(&session));

    loop {
        let frame = match lane.receive() {
            Ok(frame) => frame,
            Err(TransportError::Closed) => {
                println!("client disconnected: {}", describe(&session));
                return Ok(());
            }
            Err(error) => return Err(error).context("receiving a frame"),
        };
        let (header, payload) = decode_payload(&frame, &session.limits)?;
        match header.kind {
            FrameKind::Ping => {
                let reply =
                    encode_payload(FrameKind::Pong, header.channel, payload, &session.limits)?;
                lane.send(&reply)?;
            }
            FrameKind::Request => {
                let request: OperationRequest = octarium_protocol::deserialize(payload)?;
                let result = dispatch::answer(backend, &request);
                let reply = octarium_protocol::encode(
                    FrameKind::Result,
                    header.channel,
                    &result,
                    &session.limits,
                )?;
                lane.send(&reply)?;
            }
            kind => eprintln!(
                "unhandled frame {kind:?} on channel {}",
                header.channel.get()
            ),
        }
    }
}

fn describe(session: &Session) -> String {
    format!(
        "{} epoch {} (limits: {} control / {} bulk)",
        session.server.backend_id,
        session.server.epoch,
        session.limits.max_control_frame,
        session.limits.max_bulk_frame
    )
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
    let default = || {
        let root = std::env::var_os("XDG_RUNTIME_DIR")
            .map(PathBuf::from)
            .unwrap_or_else(std::env::temp_dir);
        root.join("octarium").join("daemon.sock")
    };

    match arguments.as_slice() {
        [] => Ok(default()),
        [flag] if flag == "--listen" => bail!("--listen needs a socket path"),
        [flag, path] if flag == "--listen" => Ok(PathBuf::from(path)),
        [flag] if flag == "--help" || flag == "-h" => {
            println!(
                "usage: octarium-daemon [--listen <socket path>]\n\
                 \n\
                 Runs the local backend daemon. The default socket lives in\n\
                 $XDG_RUNTIME_DIR/octarium (or the temporary directory)."
            );
            std::process::exit(0);
        }
        flags => bail!("unknown arguments {flags:?}; try --help"),
    }
}
