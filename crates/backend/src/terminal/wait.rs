//! PTY readiness and coalescing ingress wakeups. This owns no child/process state.
use std::{io, time::Instant};
#[cfg(unix)]
use std::{
    io::{Read, Write},
    os::{fd::AsRawFd, unix::net::UnixStream},
    sync::Arc,
};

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
    /// The caller checks child/sync/close deadlines on every bounded work turn.
    /// `read_open` is latched off after EOF so persistent POLLHUP cannot spin.
    pub(super) fn wait(
        &mut self,
        #[cfg(unix)] pty: std::os::fd::RawFd,
        read_open: bool,
        writing: bool,
        deadline: Instant,
    ) -> io::Result<()> {
        #[cfg(unix)]
        {
            let mut fds = [
                libc::pollfd {
                    fd: self.reader.as_raw_fd(),
                    events: libc::POLLIN,
                    revents: 0,
                },
                libc::pollfd {
                    fd: if read_open || writing { pty } else { -1 },
                    events: if read_open { libc::POLLIN } else { 0 }
                        | if writing { libc::POLLOUT } else { 0 },
                    revents: 0,
                },
            ];
            loop {
                // Ceiling avoids a sub-ms busy loop before a real deadline.
                let remaining = deadline.saturating_duration_since(Instant::now());
                let millis = remaining.as_millis().saturating_add(u128::from(
                    !remaining.subsec_nanos().is_multiple_of(1_000_000),
                ));
                let timeout = millis.min(i32::MAX as u128) as i32;
                let result = unsafe { libc::poll(fds.as_mut_ptr(), fds.len() as _, timeout) };
                if result < 0 {
                    let error = io::Error::last_os_error();
                    if error.kind() == io::ErrorKind::Interrupted {
                        continue;
                    }
                    return Err(error);
                }
                if fds.iter().any(|fd| fd.revents & libc::POLLNVAL != 0) {
                    return Err(io::Error::new(
                        io::ErrorKind::BrokenPipe,
                        "Terminal descriptor closed",
                    ));
                }
                // Bounded drain: a continuously active producer must not keep
                // the worker here instead of servicing PTY/close deadlines.
                // Remaining bytes keep the next poll ready. Producers enqueue
                // first; remaining bounded queue work is tracked separately.
                if fds[0].revents != 0 {
                    let mut bytes = [0; 256];
                    for _ in 0..16 {
                        match self.reader.read(&mut bytes) {
                            Ok(0) => {
                                return Err(io::Error::new(
                                    io::ErrorKind::BrokenPipe,
                                    "Terminal wake channel closed",
                                ));
                            }
                            Ok(_) => {}
                            Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
                            Err(error) if error.kind() == io::ErrorKind::WouldBlock => break,
                            Err(error) => return Err(error),
                        }
                    }
                }
                return Ok(());
            }
        }
        #[cfg(not(unix))]
        {
            let _ = (read_open, writing);
            std::thread::sleep(
                deadline
                    .saturating_duration_since(Instant::now())
                    .min(std::time::Duration::from_millis(8)),
            );
            Ok(())
        }
    }
}

#[cfg(all(test, unix))]
mod tests;
