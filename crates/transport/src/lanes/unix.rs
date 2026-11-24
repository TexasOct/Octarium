//! Local Unix-domain lane.
//!
//! The local deployment binds a socket in a per-user directory with mode `0600`;
//! a client on the same machine connects to that path. Framing and limits stay in
//! [`super::stream::StreamTransport`] and `octarium-protocol`.
use std::{
    fs::{self, File, OpenOptions},
    io,
    os::{
        fd::AsRawFd,
        unix::{
            fs::{FileTypeExt, MetadataExt, OpenOptionsExt, PermissionsExt},
            net::{UnixListener as StdListener, UnixStream},
        },
    },
    path::{Path, PathBuf},
};

use super::stream::StreamTransport;

/// A connected Unix-domain lane.
pub type UnixTransport = StreamTransport<UnixStream>;

/// A listening Unix-domain socket that hands out connected lanes.
#[derive(Debug)]
pub struct UnixAcceptor {
    listener: StdListener,
    path: PathBuf,
    inode: (u64, u64),
}

// Serialize cooperative bind/cleanup without unlinking the lock inode. A PID
// file is never evidence of ownership, and arbitrary path contents are not stale
// sockets. Keep this transport-local: business and management remain separate.
fn endpoint_lock(path: &Path) -> io::Result<File> {
    let lock = path.with_extension("bind.lock");
    let file = OpenOptions::new()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .mode(0o600)
        .custom_flags(libc::O_NOFOLLOW | libc::O_CLOEXEC)
        .open(&lock)?;
    let metadata = file.metadata()?;
    if !metadata.is_file()
        || metadata.uid() != nix::unistd::geteuid().as_raw()
        || metadata.nlink() != 1
        || metadata.mode() & 0o022 != 0
    {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "unsafe socket bind lock",
        ));
    }
    match file.try_lock() {
        Ok(()) => {}
        Err(std::fs::TryLockError::WouldBlock) => {
            return Err(io::Error::new(
                io::ErrorKind::AddrInUse,
                "socket bind/cleanup is already in progress",
            ));
        }
        Err(std::fs::TryLockError::Error(error)) => return Err(error),
    }
    let named = fs::symlink_metadata(lock)?;
    if (named.dev(), named.ino()) != (metadata.dev(), metadata.ino()) {
        return Err(io::Error::other("socket lock path changed"));
    }
    Ok(file)
}

impl UnixAcceptor {
    /// Bind `path` (mode `0600`) and start accepting.
    ///
    /// A stale socket from a previous run is replaced only when nothing answers
    /// on it; an active listener surfaces `AddrInUse` instead of being stolen.
    pub fn bind(path: impl AsRef<Path>) -> io::Result<Self> {
        let path = path.as_ref().to_path_buf();
        let _lock = endpoint_lock(&path)?;
        match fs::symlink_metadata(&path) {
            Ok(metadata) => {
                if !metadata.file_type().is_socket()
                    || metadata.uid() != nix::unistd::geteuid().as_raw()
                {
                    return Err(io::Error::new(
                        io::ErrorKind::PermissionDenied,
                        "refusing to replace a non-owned socket path",
                    ));
                }
                match UnixStream::connect(&path) {
                    Ok(_) => {
                        return Err(io::Error::new(
                            io::ErrorKind::AddrInUse,
                            format!("{} is already accepting connections", path.display()),
                        ));
                    }
                    Err(error)
                        if matches!(
                            error.kind(),
                            io::ErrorKind::NotFound | io::ErrorKind::ConnectionRefused
                        ) =>
                    {
                        let current = fs::symlink_metadata(&path)?;
                        if (current.dev(), current.ino()) != (metadata.dev(), metadata.ino()) {
                            return Err(io::Error::other(
                                "socket changed during stale-endpoint inspection",
                            ));
                        }
                        fs::remove_file(&path)?;
                    }
                    Err(error) => return Err(error),
                }
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => return Err(error),
        }
        let listener = StdListener::bind(&path)?;
        let metadata = fs::symlink_metadata(&path)?;
        fs::set_permissions(&path, fs::Permissions::from_mode(0o600))?;
        Ok(Self {
            listener,
            path,
            inode: (metadata.dev(), metadata.ino()),
        })
    }

    /// Wait for one client.
    pub fn accept(&self) -> io::Result<UnixTransport> {
        self.listener
            .accept()
            .and_then(|(stream, _)| connected(stream))
    }

    /// Accept a waiting client, or `Ok(None)` when none has connected.
    ///
    /// Only meaningful on a listener switched with [`Self::set_nonblocking`].
    pub fn try_accept(&self) -> io::Result<Option<UnixTransport>> {
        match self.listener.accept() {
            Ok((stream, _)) => connected(stream).map(Some),
            Err(error) if error.kind() == io::ErrorKind::WouldBlock => Ok(None),
            Err(error) => Err(error),
        }
    }

    /// Switch the listener between blocking and polling accepts.
    pub fn set_nonblocking(&self, nonblocking: bool) -> io::Result<()> {
        self.listener.set_nonblocking(nonblocking)
    }

    pub fn path(&self) -> &Path {
        &self.path
    }
}

impl AsRawFd for UnixAcceptor {
    fn as_raw_fd(&self) -> std::os::fd::RawFd {
        self.listener.as_raw_fd()
    }
}

impl Drop for UnixAcceptor {
    fn drop(&mut self) {
        let Ok(_lock) = endpoint_lock(&self.path) else {
            return;
        };
        if fs::symlink_metadata(&self.path).is_ok_and(|metadata| {
            metadata.file_type().is_socket() && (metadata.dev(), metadata.ino()) == self.inode
        }) {
            let _ = fs::remove_file(&self.path);
        }
    }
}

/// An accepted stream always blocks, even when the listener polls.
///
/// BSD-derived systems make an accepted socket inherit the listener's
/// non-blocking flag, which would turn every frame read into `WouldBlock`.
fn connected(stream: UnixStream) -> io::Result<UnixTransport> {
    stream.set_nonblocking(false)?;
    Ok(UnixTransport::from_stream(stream))
}

/// Connect to a listening lane.
pub fn connect(path: impl AsRef<Path>) -> io::Result<UnixTransport> {
    UnixStream::connect(path).map(UnixTransport::from_stream)
}

#[cfg(test)]
mod tests;
