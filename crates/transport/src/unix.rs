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
    fs,
    io::{self, Read, Write},
    os::unix::{
        fs::PermissionsExt,
        net::{UnixListener as StdListener, UnixStream},
    },
    path::{Path, PathBuf},
};

use octarium_protocol::{FrameHeader, HEADER_BYTES, Limits};

use crate::{Transport, TransportError};

/// A connected Unix-domain lane.
pub struct UnixTransport {
    stream: UnixStream,
}

impl UnixTransport {
    /// Wrap a stream that already completed its connection setup.
    pub fn from_stream(stream: UnixStream) -> Self {
        Self { stream }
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
        self.stream.write_all(frame)?;
        self.stream.flush()?;
        Ok(())
    }

    fn receive(&mut self) -> Result<Vec<u8>, TransportError> {
        let mut header = [0_u8; HEADER_BYTES];
        self.read_frame_bytes(&mut header)?;
        let decoded = FrameHeader::decode(&header).map_err(|error| {
            TransportError::Io(io::Error::new(
                io::ErrorKind::InvalidData,
                error.to_string(),
            ))
        })?;
        let ceiling = Limits::CEILING.max_bulk_frame;
        if decoded.length > ceiling {
            return Err(TransportError::Io(io::Error::new(
                io::ErrorKind::InvalidData,
                format!(
                    "the peer declared a {}-byte payload above the {ceiling}-byte ceiling",
                    decoded.length
                ),
            )));
        }

        let mut frame = Vec::with_capacity(HEADER_BYTES + decoded.length as usize);
        frame.extend_from_slice(&header);
        let mut payload = vec![0_u8; decoded.length as usize];
        self.read_frame_bytes(&mut payload)?;
        frame.extend_from_slice(&payload);
        Ok(frame)
    }
}

impl UnixTransport {
    /// Fill `buffer` from the lane, keeping the two "the peer went away" cases
    /// apart: nothing read is a clean [`TransportError::Closed`], a partial frame
    /// is a malformed lane rather than a normal disconnect.
    fn read_frame_bytes(&mut self, buffer: &mut [u8]) -> Result<(), TransportError> {
        let mut filled = 0;
        while filled < buffer.len() {
            match self.stream.read(&mut buffer[filled..]) {
                Ok(0) if filled == 0 => return Err(TransportError::Closed),
                Ok(0) => {
                    return Err(TransportError::Io(io::Error::new(
                        io::ErrorKind::InvalidData,
                        "the peer closed in the middle of a frame",
                    )));
                }
                Ok(count) => filled += count,
                Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
                Err(error) => return Err(TransportError::Io(error)),
            }
        }
        Ok(())
    }
}

/// A listening Unix-domain socket that hands out connected lanes.
#[derive(Debug)]
pub struct UnixAcceptor {
    listener: StdListener,
    path: PathBuf,
}

impl UnixAcceptor {
    /// Bind `path` (mode `0600`) and start accepting.
    ///
    /// A stale socket from a previous run is replaced only when nothing answers
    /// on it; an active listener surfaces `AddrInUse` instead of being stolen.
    pub fn bind(path: impl AsRef<Path>) -> io::Result<Self> {
        let path = path.as_ref().to_path_buf();
        if path.exists() {
            match UnixStream::connect(&path) {
                Ok(_) => {
                    return Err(io::Error::new(
                        io::ErrorKind::AddrInUse,
                        format!("{} is already accepting connections", path.display()),
                    ));
                }
                Err(_) => {
                    fs::remove_file(&path)?;
                }
            }
        }

        let listener = StdListener::bind(&path)?;
        fs::set_permissions(&path, fs::Permissions::from_mode(0o600))?;
        Ok(Self { listener, path })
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

impl Drop for UnixAcceptor {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.path);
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
