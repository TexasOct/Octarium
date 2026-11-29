use std::{
    fs::{self, File, OpenOptions},
    io::{self, Read, Write},
    os::{
        fd::AsRawFd,
        unix::{
            fs::{MetadataExt, OpenOptionsExt, PermissionsExt},
            net::UnixStream,
            process::CommandExt,
        },
    },
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::{Duration, Instant},
};

use serde::{Serialize, de::DeserializeOwned};

use crate::{
    FailureKind, LocalLaunch, LocalProfile, ManagementError, ManagementSnapshot, RuntimeState,
};

/// Companion executables ship beside the client that runs them.
pub(crate) const DAEMON: &str = "octarium-daemon";
pub(crate) const SUPERVISOR: &str = "octarium-supervisor";

/// Resolve a bundled companion relative to the running executable.
///
/// Production layouts keep all three binaries in one directory
/// (`Octarium.app/Contents/MacOS` on macOS, `usr/lib/octarium-ui` on Linux), so
/// the bundle is the only authority: no environment variable and no file in the
/// user's home may redirect which daemon this client starts.
pub(crate) fn companion(name: &str) -> PathBuf {
    std::env::current_exe()
        .ok()
        .and_then(|executable| executable.parent().map(|dir| dir.join(name)))
        .unwrap_or_else(|| PathBuf::from(name))
}

/// A stable, owner-only lock inode. Never unlink this file, including on drop.
pub struct DeploymentLock {
    _file: File,
}
impl DeploymentLock {
    pub fn acquire(path: &Path) -> io::Result<Self> {
        let file = OpenOptions::new()
            .create(true)
            .truncate(false)
            .read(true)
            .write(true)
            .mode(0o600)
            .custom_flags(libc::O_NOFOLLOW | libc::O_CLOEXEC | libc::O_NONBLOCK)
            .open(path)?;
        let metadata = file.metadata()?;
        validate_file(&metadata)?;
        // SAFETY: file owns a valid descriptor, with no borrowed pointers.
        if unsafe { libc::flock(file.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) } != 0 {
            return Err(io::Error::last_os_error());
        }
        let named = fs::symlink_metadata(path)?;
        if named.dev() != metadata.dev() || named.ino() != metadata.ino() {
            return Err(io::Error::other("lock path changed during acquisition"));
        }
        file.set_permissions(fs::Permissions::from_mode(0o600))?;
        Ok(Self { _file: file })
    }
}
fn validate_file(metadata: &fs::Metadata) -> io::Result<()> {
    // SAFETY: geteuid has no arguments or side effects.
    if !metadata.is_file()
        || metadata.uid() != unsafe { libc::geteuid() }
        || metadata.nlink() != 1
        || metadata.mode() & 0o022 != 0
    {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "management file must be a regular, single-link, user-owned, non-writable-by-others file",
        ));
    }
    Ok(())
}
/// Verify each ancestor before creating a child. Only root/user-owned,
/// non-writable ancestors are accepted (root-owned sticky temp roots are safe).
/// Root-owned system aliases such as macOS /var are resolved; user symlinks
/// cannot redirect management files. No caller-supplied directory is deleted.
pub fn ensure_private_directory(path: &Path) -> io::Result<()> {
    inspect_private_directory(path, true)?;
    fs::set_permissions(path, fs::Permissions::from_mode(0o700))
}

/// Apply the same ancestor safety policy without creating directories or
/// changing permissions. Missing ancestors return `NotFound`, not authority.
pub fn validate_private_directory(path: &Path) -> io::Result<()> {
    inspect_private_directory(path, false)
}

fn inspect_private_directory(path: &Path, create: bool) -> io::Result<()> {
    use std::os::unix::fs::DirBuilderExt;
    if !path.is_absolute()
        || path
            .components()
            .any(|c| matches!(c, std::path::Component::ParentDir))
    {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "private directory must be an absolute path without parent traversal",
        ));
    }
    // SAFETY: geteuid has no arguments or side effects.
    let uid = unsafe { libc::geteuid() };
    let mut prefix = PathBuf::new();
    for component in path.components() {
        prefix.push(component);
        let metadata = match fs::symlink_metadata(&prefix) {
            Ok(metadata) => metadata,
            Err(error) if create && error.kind() == io::ErrorKind::NotFound => {
                match fs::DirBuilder::new().mode(0o700).create(&prefix) {
                    Ok(()) => {}
                    Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
                    Err(e) => return Err(e),
                }
                fs::symlink_metadata(&prefix)?
            }
            Err(error) => return Err(error),
        };
        let metadata = if metadata.file_type().is_symlink() && metadata.uid() == 0 && prefix != path
        {
            fs::metadata(&prefix)?
        } else {
            metadata
        };
        let sticky_root = metadata.uid() == 0 && metadata.mode() & 0o1000 != 0 && prefix != path;
        if !metadata.is_dir()
            || (metadata.uid() != uid && metadata.uid() != 0)
            || (metadata.mode() & 0o022 != 0 && !sticky_root)
        {
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                format!("unsafe private-directory ancestor {}", prefix.display()),
            ));
        }
        if prefix == path && metadata.uid() != uid {
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                "management directory is not user-owned",
            ));
        }
    }
    Ok(())
}
pub(crate) fn read_json<T: DeserializeOwned>(path: &Path) -> io::Result<T> {
    let file = OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_CLOEXEC | libc::O_NONBLOCK)
        .open(path)?;
    validate_file(&file.metadata()?)?;
    let mut bytes = Vec::new();
    file.take(65537).read_to_end(&mut bytes)?;
    if bytes.len() > 65536 {
        return Err(io::Error::other("management document exceeds 64 KiB"));
    }
    serde_json::from_slice(&bytes).map_err(io::Error::other)
}
pub(crate) fn write_json<T: Serialize>(path: &Path, value: &T) -> io::Result<()> {
    let bytes = serde_json::to_vec(value).map_err(io::Error::other)?;
    if bytes.len() > 65536 {
        return Err(io::Error::other("management document exceeds 64 KiB"));
    }
    let temp = path.with_extension(format!(
        "{}-{}.tmp",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos()
    ));
    let result = (|| {
        let mut file = OpenOptions::new()
            .create_new(true)
            .write(true)
            .mode(0o600)
            .custom_flags(libc::O_NOFOLLOW | libc::O_CLOEXEC)
            .open(&temp)?;
        file.write_all(&bytes)?;
        file.sync_all()?;
        fs::rename(&temp, path)?;
        File::open(path.parent().unwrap())?.sync_all()
    })();
    let _ = fs::remove_file(temp);
    result
}

/// What one launch needs, assembled in memory: the endpoint plus the storage
/// roots and executables of the installation that is running. Nothing here is
/// persisted.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Config {
    pub socket: PathBuf,
    pub launch: LocalLaunch,
}
pub(crate) fn config(profile: &LocalProfile) -> Result<Config, ManagementError> {
    let launch = profile
        .launch()
        .ok_or_else(|| {
            ManagementError::new(
                FailureKind::Denied,
                "profile",
                "external profile cannot start a process",
            )
        })?
        .clone();
    if [
        &launch.data(),
        &launch.sessions(),
        &launch.daemon(),
        &launch.supervisor(),
        &profile.socket(),
    ]
    .iter()
    .any(|p| !p.is_absolute())
    {
        return Err(ManagementError::new(
            FailureKind::InvalidState,
            "profile",
            "managed paths must be absolute",
        ));
    }
    Ok(Config {
        socket: profile.socket().to_owned(),
        launch,
    })
}
pub(crate) fn rpc(profile: &LocalProfile, request: &str) -> io::Result<ManagementSnapshot> {
    let mut stream = UnixStream::connect(
        profile
            .directory()
            .map_err(io::Error::other)?
            .join("control.sock"),
    )?;
    stream.set_read_timeout(Some(Duration::from_secs(2)))?;
    stream.set_write_timeout(Some(Duration::from_secs(2)))?;
    stream.write_all(format!("v1 {request}").as_bytes())?;
    stream.shutdown(std::net::Shutdown::Write)?;
    let mut bytes = Vec::new();
    stream.take(65537).read_to_end(&mut bytes)?;
    if bytes.len() > 65536 {
        return Err(io::Error::other("management reply exceeds limit"));
    }
    serde_json::from_slice(&bytes).map_err(io::Error::other)
}
/// Ask the managed supervisor to stop its worker and exit.
///
/// Written and flushed rather than awaited: the caller is usually the app that
/// quits right after, and a supervisor that is already gone must not delay that
/// exit.
pub(crate) fn stop(profile: &LocalProfile) -> io::Result<()> {
    let mut stream = UnixStream::connect(
        profile
            .directory()
            .map_err(io::Error::other)?
            .join("control.sock"),
    )?;
    stream.set_write_timeout(Some(Duration::from_secs(2)))?;
    stream.write_all(b"v1 stop")?;
    stream.shutdown(std::net::Shutdown::Write)
}

/// Ask the managed supervisor to stop its worker and exit, and wait until both
/// are gone.
///
/// The supervisor ends its worker and leaves on `v1 stop`, so waiting for its
/// deployment lock is waiting for the worker too. The request is repeated while
/// the endpoint still answers: a stop that raced a start must not leave a worker
/// behind.
///
/// A worker whose supervisor is gone has nothing left to ask, and a quit that
/// promises to stop the local service cannot leave it behind. Only that
/// deployment's own worker is signalled: the exact bundled executable, listening
/// on this deployment's endpoint. Nothing else is ever signalled.
pub(crate) fn shutdown(profile: &LocalProfile, timeout: Duration) -> Result<(), ManagementError> {
    let launch = match profile.launch() {
        // An attach-only profile owns no process: another operator does.
        None => return Ok(()),
        Some(launch) => launch,
    };
    let directory = profile.directory()?;
    let control = directory.join("control.sock");
    let worker = profile.socket().to_owned();
    let lock = directory.join("supervisor.lock");
    let own_worker = format!(
        "{} --listen {}",
        launch.daemon().display(),
        worker.display()
    );
    let deadline = Instant::now() + timeout;
    let mut killed = false;
    loop {
        if let Ok(mut stream) = UnixStream::connect(&control) {
            let _ = stream.set_write_timeout(Some(Duration::from_millis(200)));
            let _ = stream.write_all(b"v1 stop");
            let _ = stream.shutdown(std::net::Shutdown::Write);
        }
        let supervised = !supervisor_exited(&lock);
        if !supervised && listening(&worker) {
            // One polite round, then the one that cannot be ignored: a worker
            // may be draining a terminal, but not for the rest of the timeout.
            signal_own_worker(&own_worker, killed);
            killed = true;
        } else if !supervised {
            return Ok(());
        }
        if Instant::now() >= deadline {
            return Err(ManagementError::new(
                FailureKind::InvalidState,
                "stop",
                if supervised {
                    "the local supervisor did not exit in time"
                } else {
                    "a worker outside this app's supervisor still owns the endpoint"
                },
            ));
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// The supervisor holds its deployment lock for as long as it lives; the probe
/// takes it only to learn that it can, and drops it at once.
fn supervisor_exited(lock: &Path) -> bool {
    match DeploymentLock::acquire(lock) {
        Ok(released) => {
            drop(released);
            true
        }
        Err(error) if error.kind() == io::ErrorKind::WouldBlock => false,
        // No lock file, or one this user may not open: nothing holds a worker.
        Err(_) => true,
    }
}

/// Something still accepts connections on the worker's endpoint.
fn listening(socket: &Path) -> bool {
    UnixStream::connect(socket).is_ok()
}

/// Signals the process whose command line is exactly `command`, when there is
/// one: `kill` after the polite round.
///
/// The match is the whole command line of a process that is running now, so it
/// names this installation's worker on this deployment's endpoint. A PID from a
/// record file would name nothing that can be checked.
fn signal_own_worker(command: &str, kill: bool) {
    let Ok(output) = Command::new("/bin/ps")
        .args(["-axo", "pid=,command="])
        .output()
    else {
        return;
    };
    for line in String::from_utf8_lossy(&output.stdout).lines() {
        let Some((pid, command_line)) = line.trim_start().split_once(' ') else {
            continue;
        };
        if command_line.trim() != command {
            continue;
        }
        let Ok(pid) = pid.parse::<libc::pid_t>() else {
            continue;
        };
        // SAFETY: `pid` is the live process whose own command line matched.
        unsafe {
            libc::kill(pid, if kill { libc::SIGKILL } else { libc::SIGTERM });
        }
    }
}
pub(crate) fn observe(profile: &LocalProfile) -> Result<ManagementSnapshot, ManagementError> {
    if profile.launch().is_none() {
        return Ok(ManagementSnapshot::new(
            RuntimeState::Unknown,
            0,
            0,
            Some("external profile; lifecycle is owned by its operator".into()),
        ));
    }
    match rpc(profile, "observe") {
        Ok(snapshot) => Ok(snapshot),
        Err(error) if absent(&error) => {
            let path = profile.directory()?.join("status.json");
            let old = match read_json::<ManagementSnapshot>(&path) {
                Ok(old) => Some(old),
                Err(e) if e.kind() == io::ErrorKind::NotFound => None,
                Err(e) => return Err(e.into()),
            };
            Ok(ManagementSnapshot::new(
                RuntimeState::Unknown,
                old.as_ref().map_or(0, ManagementSnapshot::revision),
                old.as_ref().map_or(0, ManagementSnapshot::starts),
                Some("local supervisor is unavailable; last process status is historical".into()),
            ))
        }
        Err(error) => Err(error.into()),
    }
}
pub(crate) fn absent(error: &io::Error) -> bool {
    matches!(
        error.kind(),
        io::ErrorKind::NotFound | io::ErrorKind::ConnectionRefused
    )
}
/// The launch context of the installation that is running now.
///
/// Companions come from this bundle, storage roots from the same derivation the
/// daemon uses, and the environment from this process. Nothing here is read from
/// — or written to — the deployment directory, so no host-specific path is ever
/// stored next to the user's data.
pub(crate) fn runtime_launch() -> LocalLaunch {
    let paths = octarium_paths::UserPaths::discover();
    LocalLaunch::new(
        companion(DAEMON),
        companion(SUPERVISOR),
        PathBuf::from(paths.data()),
        PathBuf::from(paths.sessions()),
    )
    .capture_environment()
}
pub(crate) fn ensure(profile: &LocalProfile) -> Result<(), ManagementError> {
    let config = config(profile)?;
    let directory = profile.directory()?;
    ensure_private_directory(&directory)?;
    // BSD Unix socket paths are short. Fail without unlinking or spawning.
    if directory.join("control.sock").as_os_str().len() > 100 {
        return Err(ManagementError::new(
            FailureKind::Unsupported,
            "profile",
            "management socket path exceeds the portable Unix limit; use a shorter data root",
        ));
    }
    let deadline = Instant::now() + profile.timeout();
    let _lock = loop {
        match DeploymentLock::acquire(&directory.join("launch.lock")) {
            Ok(lock) => break lock,
            Err(e) if e.kind() == io::ErrorKind::WouldBlock && Instant::now() < deadline => {
                std::thread::sleep(Duration::from_millis(20))
            }
            Err(e) => return Err(e.into()),
        }
    };
    // Earlier versions pinned absolute launch paths and the ambient environment
    // in this file. A deployment holds no host-specific state any more, so the
    // document is dead weight that could only block a moved or upgraded
    // installation.
    let _ = fs::remove_file(directory.join("deployment.json"));
    match rpc(profile, "ensure") {
        Ok(snapshot) => return check_snapshot(snapshot),
        Err(e) if absent(&e) => {}
        Err(e) => return Err(e.into()),
    }
    let mut command = Command::new(config.launch.supervisor());
    let diagnostics = directory.join("supervisor-stderr.log");
    let stderr = diagnostic_file(&diagnostics)?;
    command
        .arg("--deployment")
        .arg(&directory)
        // The endpoint and the storage roots travel on the command line and the
        // environment instead of a persisted document, so the same user data
        // keeps working after the tree is copied to another host.
        .arg("--socket")
        .arg(&config.socket)
        .env_clear()
        .envs(config.launch.environment())
        .env("OCTARIUM_UI_DATA_DIR", config.launch.data())
        .env("OCTARIUM_SESSION_DIR", config.launch.sessions())
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(stderr);
    // SAFETY: only async-signal-safe setsid is called between fork and exec.
    unsafe {
        command.pre_exec(|| {
            if libc::setsid() < 0 {
                Err(io::Error::last_os_error())
            } else {
                Ok(())
            }
        });
    }
    let mut child = command.spawn().map_err(|e| {
        ManagementError::new(
            FailureKind::Startup,
            "supervisor",
            format!("{}: {e}", config.launch.supervisor().display()),
        )
    })?;
    let result = (|| {
        loop {
            match rpc(profile, "ensure") {
                Ok(snapshot) => return check_snapshot(snapshot),
                Err(e) if absent(&e) => {}
                Err(e) => return Err(e.into()),
            }
            if let Some(status) = child.try_wait()? {
                return Err(ManagementError::new(
                    FailureKind::Startup,
                    "supervisor",
                    format!(
                        "supervisor exited {status}; inspect {}",
                        diagnostics.display()
                    ),
                ));
            }
            if Instant::now() >= deadline {
                return Err(ManagementError::new(
                    FailureKind::Startup,
                    "supervisor",
                    "management endpoint readiness timed out; process was not killed",
                ));
            }
            std::thread::sleep(Duration::from_millis(20));
        }
    })();
    // Readiness errors do not authorize killing the independent host. Reap it
    // eventually on EVERY return path, not only on successful readiness.
    std::thread::spawn(move || {
        let _ = child.wait();
    });
    result
}
fn check_snapshot(snapshot: ManagementSnapshot) -> Result<(), ManagementError> {
    if matches!(
        snapshot.runtime(),
        RuntimeState::Failed | RuntimeState::CrashLoop
    ) {
        Err(ManagementError::new(
            FailureKind::Startup,
            "worker",
            snapshot.detail().unwrap_or("worker failed"),
        ))
    } else {
        Ok(())
    }
}
fn diagnostic_file(path: &Path) -> io::Result<File> {
    let stderr = OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .mode(0o600)
        .custom_flags(libc::O_NOFOLLOW | libc::O_CLOEXEC | libc::O_NONBLOCK)
        .open(path)?;
    let metadata = stderr.metadata()?;
    validate_file(&metadata)?;
    let named = fs::symlink_metadata(path)?;
    if (named.dev(), named.ino()) != (metadata.dev(), metadata.ino()) {
        return Err(io::Error::other(
            "diagnostic path changed during acquisition",
        ));
    }
    stderr.set_len(0)?;
    Ok(stderr)
}

#[cfg(test)]
mod tests;

pub(crate) fn read_binding(profile: &LocalProfile) -> Result<Option<String>, ManagementError> {
    match read_json(&profile.directory()?.join("backend.json")) {
        Ok(value) => Ok(Some(value)),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e.into()),
    }
}
pub(crate) fn bind(profile: &LocalProfile, backend: &str) -> Result<(), ManagementError> {
    let directory = profile.directory()?;
    ensure_private_directory(&directory)?;
    let deadline = Instant::now() + profile.timeout();
    let _lock = loop {
        match DeploymentLock::acquire(&directory.join("binding.lock")) {
            Ok(lock) => break lock,
            Err(error)
                if error.kind() == io::ErrorKind::WouldBlock && Instant::now() < deadline =>
            {
                std::thread::sleep(Duration::from_millis(10))
            }
            Err(error) => return Err(error.into()),
        }
    };
    if read_binding(profile)?.is_some_and(|existing| existing != backend) {
        return Err(ManagementError::new(
            FailureKind::WrongBackend,
            "binding",
            "store backend changed",
        ));
    }
    // Only the store backend is worth recording: it is a portable identity, and
    // a different one means the endpoint now serves another store.
    write_json(&directory.join("backend.json"), &backend)?;
    Ok(())
}
