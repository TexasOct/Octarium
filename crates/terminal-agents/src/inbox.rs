//! Bounded nonblocking Unix frames. A peer cannot stall the PTY owner by
//! trickling bytes or keeping its write side open.
use std::{
    io::{ErrorKind, Read},
    os::unix::net::{UnixListener, UnixStream},
    path::Path,
    time::{Duration, Instant},
};

#[cfg(test)]
mod tests;

struct Pending {
    stream: UnixStream,
    bytes: Vec<u8>,
    expires: Instant,
}
pub(crate) struct Inbox {
    listener: UnixListener,
    pending: Vec<Pending>,
    limit: usize,
}
impl Inbox {
    pub(crate) fn bind(path: &Path, limit: usize) -> Result<Self, String> {
        let listener = UnixListener::bind(path).map_err(|e| e.to_string())?;
        listener.set_nonblocking(true).map_err(|e| e.to_string())?;
        Ok(Self {
            listener,
            pending: Vec::new(),
            limit,
        })
    }
    pub(crate) fn drain(&mut self, capacity: usize) -> Vec<Result<(UnixStream, Vec<u8>), ()>> {
        let mut result = Vec::new();
        for _ in self.pending.len()..capacity.min(16) {
            match self.listener.accept() {
                Ok((stream, _)) => {
                    if stream.set_nonblocking(true).is_err() {
                        result.push(Err(()));
                        continue;
                    }
                    self.pending.push(Pending {
                        stream,
                        bytes: Vec::new(),
                        expires: Instant::now() + Duration::from_millis(250),
                    });
                }
                Err(e) if e.kind() == ErrorKind::WouldBlock => break,
                Err(_) => {
                    result.push(Err(()));
                    break;
                }
            }
        }
        let mut index = 0;
        while index < self.pending.len() {
            let pending = &mut self.pending[index];
            let mut complete = None;
            if Instant::now() >= pending.expires {
                complete = Some(false);
            } else {
                // At most two reads per peer per turn, independent of peer speed.
                for _ in 0..2 {
                    let mut buffer = [0u8; 8193];
                    match pending
                        .stream
                        .read(&mut buffer[..(self.limit + 1 - pending.bytes.len()).min(8193)])
                    {
                        Ok(0) => {
                            complete = Some(true);
                            break;
                        }
                        Ok(count) => {
                            pending.bytes.extend_from_slice(&buffer[..count]);
                            if pending.bytes.len() > self.limit {
                                complete = Some(false);
                                break;
                            }
                        }
                        Err(e) if e.kind() == ErrorKind::WouldBlock => break,
                        Err(e) if e.kind() == ErrorKind::Interrupted => continue,
                        Err(_) => {
                            complete = Some(false);
                            break;
                        }
                    }
                }
            }
            if let Some(valid) = complete {
                let pending = self.pending.swap_remove(index);
                result.push(if valid {
                    Ok((pending.stream, pending.bytes))
                } else {
                    Err(())
                });
            } else {
                index += 1;
            }
        }
        result
    }
}
