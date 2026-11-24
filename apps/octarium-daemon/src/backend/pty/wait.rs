//! Coalescing ingress wakeups and their async readiness registration. This owns
//! no child/process state.
use std::io;
#[cfg(unix)]
use std::{io::Write, os::unix::net::UnixStream, sync::Arc};

/// The wake socket as an owned descriptor for async readiness.
#[cfg(unix)]
pub(super) struct PipeFd(pub(super) std::fs::File);
#[cfg(unix)]
impl std::os::fd::AsRawFd for PipeFd {
    fn as_raw_fd(&self) -> std::os::fd::RawFd {
        std::os::fd::AsRawFd::as_raw_fd(&self.0)
    }
}
#[cfg(not(unix))]
pub(super) struct PipeFd;

#[derive(Clone)]
pub(super) struct Wake {
    #[cfg(unix)]
    writer: Arc<UnixStream>,
}

pub(super) struct Wait {
    #[cfg(unix)]
    reader: UnixStream,
}

pub(super) fn channel() -> io::Result<(Wake, Wait)> {
    #[cfg(unix)]
    {
        let (reader, writer) = UnixStream::pair()?;
        reader.set_nonblocking(true)?;
        writer.set_nonblocking(true)?;
        Ok((
            Wake {
                writer: Arc::new(writer),
            },
            Wait { reader },
        ))
    }
    #[cfg(not(unix))]
    Ok((Wake {}, Wait {}))
}

impl Wake {
    /// A full socket already contains a wake. Never block a parser callback or
    /// the UI, including when shutdown bypasses a saturated input queue.
    pub(super) fn notify(&self) -> io::Result<()> {
        #[cfg(unix)]
        loop {
            match (&*self.writer).write(&[1]) {
                Ok(_) => return Ok(()),
                Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
                Err(error) if error.kind() == io::ErrorKind::WouldBlock => return Ok(()),
                Err(error) => return Err(error),
            }
        }
        #[cfg(not(unix))]
        Ok(())
    }
}

impl Wait {
    /// Hand the wake socket to async readiness. The socket is already
    /// nonblocking, and a full socket keeps containing a wake.
    pub(super) fn into_async(self) -> std::io::Result<tokio::io::unix::AsyncFd<PipeFd>> {
        #[cfg(unix)]
        {
            let file = std::fs::File::from(std::os::fd::OwnedFd::from(self.reader));
            tokio::io::unix::AsyncFd::with_interest(PipeFd(file), tokio::io::Interest::READABLE)
        }
        #[cfg(not(unix))]
        {
            let _ = self;
            Err(std::io::Error::new(
                std::io::ErrorKind::Unsupported,
                "PTY wake requires Unix",
            ))
        }
    }
}
