#[cfg(unix)]
use std::os::fd::AsRawFd;
use std::{
    io::{self, Write},
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc::TrySendError,
    },
    thread,
};

use super::supervisor::{EventSender, RuntimeEvent};
use crate::pi::protocol::JsonlDecoder;

#[cfg(unix)]
pub(super) fn set_nonblocking(pipe: &impl AsRawFd) -> io::Result<()> {
    let fd = pipe.as_raw_fd();
    // The child pipe is exclusively owned here. Only change the parent's fd.
    let flags = unsafe { libc::fcntl(fd, libc::F_GETFL) };
    if flags < 0 {
        return Err(io::Error::last_os_error());
    }
    if unsafe { libc::fcntl(fd, libc::F_SETFL, flags | libc::O_NONBLOCK) } < 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

/// Apply backpressure while Pi runs. Once the PID is reaped, abandon an
/// undeliverable tail rather than leaving a reader blocked indefinitely.
pub(super) fn send_until_reaped(
    sender: &EventSender,
    reaped: &AtomicBool,
    mut event: RuntimeEvent,
) -> bool {
    event.observation.trace(
        sender.logger(),
        &event.session_id.0,
        event.generation,
        if event.observation.is_stdout() {
            "decoded"
        } else {
            "created"
        },
        "received",
        ("unknown", "unknown"),
    );
    loop {
        match sender.try_send(event) {
            Ok(()) => return true,
            Err(error) => match *error {
                TrySendError::Disconnected(_) => return false,
                TrySendError::Full(unsent) => {
                    event = unsent;
                    if reaped.load(Ordering::Acquire) && !sender.protects_response(&event) {
                        return false;
                    }
                    thread::sleep(super::supervisor::WORKER_POLL_INTERVAL);
                }
            },
        }
    }
}

/// A synthetic delimiter reveals whether stdout ended with a buffered line.
/// It is only used for accounting after delivery of earlier frames fails;
/// incomplete JSON must never be delivered as a fabricated malformed frame.
/// An already-reported oversized line produces nothing in discard mode.
pub(super) fn count_decoder_tail(decoder: &mut JsonlDecoder) -> usize {
    decoder.push(b"\n").len()
}

/// Count complete lines and a nonempty trailing partial line in a bounded stderr chunk.
pub(super) fn count_stderr_records(bytes: &[u8]) -> usize {
    let complete = bytes.iter().filter(|&&byte| byte == b'\n').count();
    complete + usize::from(!bytes.is_empty() && bytes.last() != Some(&b'\n'))
}

pub(super) fn write_command(
    stdin: &mut impl Write,
    bytes: &[u8],
    reaped: &AtomicBool,
) -> io::Result<()> {
    let mut remaining = bytes;
    while !remaining.is_empty() {
        if reaped.load(Ordering::Acquire) {
            return Err(io::Error::new(
                io::ErrorKind::BrokenPipe,
                "Pi process exited",
            ));
        }
        match stdin.write(remaining) {
            Ok(0) => return Err(io::ErrorKind::WriteZero.into()),
            Ok(n) => remaining = &remaining[n..],
            #[cfg(unix)]
            Err(error) if error.kind() == io::ErrorKind::WouldBlock => {
                thread::sleep(super::supervisor::WORKER_POLL_INTERVAL);
            }
            Err(error) => return Err(error),
        }
    }
    Ok(())
}
