//! Local Unix-domain lane.
//!
//! The local deployment binds a socket in a per-user directory with mode `0600`;
//! a client on the same machine connects to that path. Framing and limits stay in
//! `octarium-protocol`, so this module only moves complete frames.
//!
//! `receive` reads the fixed header first and refuses a declared payload above
//! [`Limits::CEILING`] before allocating, so a peer cannot ask for a buffer it
//! never earned.
use std::{
    fs::{self, File, OpenOptions},
    io::{self, Read, Write},
    net::Shutdown,
    os::{
        fd::AsRawFd,
        unix::{
            fs::{FileTypeExt, MetadataExt, OpenOptionsExt, PermissionsExt},
            net::{UnixListener as StdListener, UnixStream},
        },
    },
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

use octarium_protocol::{FrameHeader, HEADER_BYTES, Limits};

use crate::{DuplexTransport, FrameLane, Transport, TransportError};

/// A connected Unix-domain lane.
pub struct UnixTransport {
    stream: UnixStream,
    read_buffer: Vec<u8>,
    split: bool,
    write_timeout: Option<Duration>,
}

impl UnixTransport {
    /// Wrap a stream that already completed its connection setup.
    pub fn from_stream(stream: UnixStream) -> Self {
        Self {
            stream,
            read_buffer: Vec::new(),
            split: false,
            write_timeout: None,
        }
    }
}

impl DuplexTransport for UnixTransport {
    fn into_lane(mut self, write_timeout: Duration) -> Result<FrameLane, TransportError> {
        // Only the reader retains buffered input, including bytes received with
        // the handshake. O_NONBLOCK is shared by the duplicated descriptors.
        // Darwin may wait after accepting a partial send with MSG_DONTWAIT
        // alone, so set the socket mode and let both halves poll explicitly.
        self.stream.set_nonblocking(true)?;
        self.split = true;
        let mut writer = Self::from_stream(self.stream.try_clone()?);
        writer.split = true;
        writer.write_timeout = Some(write_timeout);
        let cancel = Self::from_stream(self.stream.try_clone()?);
        Ok(FrameLane {
            reader: Box::new(self),
            writer: Box::new(writer),
            cancel: Box::new(cancel),
        })
    }
}

impl std::fmt::Debug for UnixTransport {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("UnixTransport")
            .finish_non_exhaustive()
    }
}

impl Transport for UnixTransport {
    fn send(&mut self, frame: &[u8]) -> Result<(), TransportError> {
        if self.split {
            let timeout = self.write_timeout.unwrap_or(Duration::MAX);
            return crate::send_frame(self, frame, timeout);
        }
        self.stream.write_all(frame)?;
        self.stream.flush()?;
        Ok(())
    }

    fn send_from(&mut self, frame: &[u8], offset: usize) -> Result<usize, TransportError> {
        if offset > frame.len() {
            return Err(TransportError::Io(io::Error::new(
                io::ErrorKind::InvalidInput,
                "write offset beyond the frame",
            )));
        }
        if offset == frame.len() {
            return Ok(0);
        }
        loop {
            // SAFETY: the descriptor is owned by `self.stream`; the pointer and
            // length describe the still-unwritten suffix of `frame`.
            let written = unsafe {
                libc::send(
                    self.stream.as_raw_fd(),
                    frame[offset..].as_ptr().cast(),
                    frame.len() - offset,
                    libc::MSG_DONTWAIT | libc::MSG_NOSIGNAL,
                )
            };
            if written > 0 {
                return Ok(written as usize);
            }
            if written == 0 {
                return Err(TransportError::Closed);
            }
            let error = io::Error::last_os_error();
            match error.kind() {
                io::ErrorKind::Interrupted => continue,
                io::ErrorKind::WouldBlock => return Err(TransportError::Backpressure),
                io::ErrorKind::BrokenPipe
                | io::ErrorKind::ConnectionReset
                | io::ErrorKind::ConnectionAborted
                | io::ErrorKind::NotConnected => return Err(TransportError::Closed),
                _ => return Err(TransportError::Io(error)),
            }
        }
    }

    fn wait_writable(&mut self, timeout: Duration) -> Result<(), TransportError> {
        let ready = self.poll(libc::POLLOUT, Some(timeout))?;
        if ready & (libc::POLLERR | libc::POLLHUP | libc::POLLNVAL) != 0 {
            return Err(TransportError::Closed);
        }
        Ok(())
    }

    fn shutdown(&mut self) -> Result<(), TransportError> {
        self.stream.shutdown(Shutdown::Both)?;
        Ok(())
    }

    fn set_write_timeout(&mut self, timeout: Option<Duration>) -> Result<(), TransportError> {
        if self.split {
            self.write_timeout = timeout;
        } else {
            self.stream.set_write_timeout(timeout)?;
        }
        Ok(())
    }

    fn receive_timeout(&mut self, timeout: Duration) -> Result<Vec<u8>, TransportError> {
        self.next_frame(Some(Instant::now() + timeout))
    }

    fn receive(&mut self) -> Result<Vec<u8>, TransportError> {
        self.next_frame(None)
    }

    #[cfg(unix)]
    fn raw_fd(&self) -> Option<std::os::fd::RawFd> {
        self.split.then_some(self.stream.as_raw_fd())
    }

    fn try_receive(&mut self) -> Result<Option<Vec<u8>>, TransportError> {
        self.try_next_frame()
    }
}

impl UnixTransport {
    fn try_next_frame(&mut self) -> Result<Option<Vec<u8>>, TransportError> {
        loop {
            if let Some(expected) = self.buffered_frame_len()?
                && self.read_buffer.len() >= expected
            {
                return Ok(Some(self.read_buffer.drain(..expected).collect()));
            }
            let mut chunk = [0_u8; 8192];
            match self.stream.read(&mut chunk) {
                Ok(0) if self.read_buffer.is_empty() => return Err(TransportError::Closed),
                Ok(0) => {
                    return Err(TransportError::Io(io::Error::new(
                        io::ErrorKind::InvalidData,
                        "the peer closed in the middle of a frame",
                    )));
                }
                Ok(count) => self.read_buffer.extend_from_slice(&chunk[..count]),
                Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
                Err(error) if self.split && error.kind() == io::ErrorKind::WouldBlock => {
                    return Ok(None);
                }
                Err(error) => return Err(TransportError::Io(error)),
            }
        }
    }
    fn poll(
        &self,
        events: libc::c_short,
        timeout: Option<Duration>,
    ) -> Result<libc::c_short, TransportError> {
        let milliseconds = timeout.map_or(-1, |timeout| {
            timeout.as_nanos().div_ceil(1_000_000).min(i32::MAX as u128) as i32
        });
        let mut descriptor = libc::pollfd {
            fd: self.stream.as_raw_fd(),
            events,
            revents: 0,
        };
        // SAFETY: one valid pollfd and a bounded millisecond value.
        match unsafe { libc::poll(&mut descriptor, 1, milliseconds) } {
            0 => Err(TransportError::Timeout),
            -1 => {
                let error = io::Error::last_os_error();
                if error.kind() == io::ErrorKind::Interrupted {
                    // Recheck the deadline in the outer read or write loop.
                    return Ok(0);
                }
                Err(error.into())
            }
            _ => Ok(descriptor.revents),
        }
    }

    /// Read the next complete frame. When `deadline` is set, wait at most that
    /// long; bytes already read stay buffered, so a timeout never consumes a
    /// partial frame or loses it for the next call.
    fn next_frame(&mut self, deadline: Option<Instant>) -> Result<Vec<u8>, TransportError> {
        loop {
            if let Some(expected) = self.buffered_frame_len()?
                && self.read_buffer.len() >= expected
            {
                return Ok(self.read_buffer.drain(..expected).collect());
            }
            if self.split || deadline.is_some() {
                let remaining =
                    deadline.map(|deadline| deadline.saturating_duration_since(Instant::now()));
                if remaining == Some(Duration::ZERO) {
                    return Err(TransportError::Timeout);
                }
                if self.poll(libc::POLLIN, remaining)? == 0 {
                    continue;
                }
            }
            let mut chunk = [0_u8; 8192];
            match self.stream.read(&mut chunk) {
                Ok(0) if self.read_buffer.is_empty() => return Err(TransportError::Closed),
                Ok(0) => {
                    return Err(TransportError::Io(io::Error::new(
                        io::ErrorKind::InvalidData,
                        "the peer closed in the middle of a frame",
                    )));
                }
                Ok(count) => self.read_buffer.extend_from_slice(&chunk[..count]),
                Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
                Err(error) if self.split && error.kind() == io::ErrorKind::WouldBlock => continue,
                Err(error) => return Err(TransportError::Io(error)),
            }
        }
    }

    /// Inspect a buffered header, rejecting an impossible declared length.
    fn buffered_frame_len(&self) -> Result<Option<usize>, TransportError> {
        if self.read_buffer.len() < HEADER_BYTES {
            return Ok(None);
        }
        let mut header = [0_u8; HEADER_BYTES];
        header.copy_from_slice(&self.read_buffer[..HEADER_BYTES]);
        let decoded = FrameHeader::decode(&header).map_err(|error| {
            TransportError::Io(io::Error::new(
                io::ErrorKind::InvalidData,
                error.to_string(),
            ))
        })?;
        let ceiling = if decoded.kind.is_output() {
            octarium_protocol::OUTPUT_PAYLOAD_BYTES
        } else if decoded.channel.is_control() {
            Limits::CEILING.max_control_frame
        } else {
            Limits::CEILING.max_bulk_frame
        };
        if decoded.length > ceiling {
            return Err(TransportError::Io(io::Error::new(
                io::ErrorKind::InvalidData,
                format!(
                    "the peer declared a {}-byte payload above the {ceiling}-byte ceiling",
                    decoded.length
                ),
            )));
        }
        Ok(Some(HEADER_BYTES + decoded.length as usize))
    }
}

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
