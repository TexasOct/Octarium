//! Bounded, non-authoritative VT replay for the opt-in Termini surface.
use std::sync::Mutex;

use octarium_sync::PoisonExt;

const LIMIT: usize = 8 * 1024 * 1024;
const TURN: usize = 32 * 1024;

#[derive(Default)]
pub(crate) struct Stream(Mutex<Journal>);

#[derive(Default)]
struct Journal {
    epoch: u64,
    bytes: Vec<u8>,
}

pub(crate) struct Read {
    pub(crate) epoch: u64,
    pub(crate) bytes: Vec<u8>,
}

impl Stream {
    pub(crate) fn reset(&self, prelude: &[u8]) {
        let mut journal = self.0.lock_or_recover();
        journal.epoch += 1;
        journal.bytes.clear();
        journal.append(prelude);
    }

    pub(crate) fn append(&self, bytes: &[u8]) {
        self.0.lock_or_recover().append(bytes);
    }

    pub(crate) fn read(&self, epoch: u64, offset: usize) -> Read {
        let journal = self.0.lock_or_recover();
        let start = if epoch == journal.epoch { offset } else { 0 };
        let data = journal.bytes.get(start..).unwrap_or_default();
        Read {
            epoch: journal.epoch,
            bytes: data[..data.len().min(TURN)].to_vec(),
        }
    }
}

impl Journal {
    fn append(&mut self, bytes: &[u8]) {
        if bytes.len() > LIMIT - self.bytes.len() {
            // A long-lived session outgrew the replay window: keep the stream
            // live by starting a new epoch at the newest bytes. Readers reset
            // their emulator and lose only the older scrollback, never the
            // current screen.
            self.bytes.clear();
            self.epoch += 1;
        }
        let keep = bytes.len().min(LIMIT);
        self.bytes.extend_from_slice(&bytes[bytes.len() - keep..]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_live_suffix_and_replays_from_start_after_a_gap() {
        let stream = Stream::default();
        stream.reset(b"modes");
        stream.append(b"one");
        let read = stream.read(0, 0);
        assert_eq!(read.bytes, b"modesone");
        let epoch = read.epoch;
        stream.append(b"two");
        let read = stream.read(epoch, read.bytes.len());
        assert_eq!(read.bytes, b"two");
        stream.reset(b"reset");
        let read = stream.read(epoch, 99);
        assert_ne!(epoch, read.epoch);
        assert_eq!(read.bytes, b"reset");
    }

    #[test]
    fn overflow_falls_back_without_feeding_an_invalid_suffix() {
        let stream = Stream::default();
        stream.append(&vec![0; LIMIT]);
        stream.append(b"overflow");
        // A new epoch keeps the stream live from the newest bytes.
        let read = stream.read(0, 0);
        assert_ne!(read.epoch, 0);
        assert!(read.bytes.ends_with(b"overflow"));
    }
}
