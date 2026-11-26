//! Bounded, non-authoritative VT replay for the opt-in Termini surface.
use std::sync::Mutex;

use octarium_sync::PoisonExt;

const LIMIT: usize = 4 * 1024 * 1024;
const TURN: usize = 32 * 1024;

#[derive(Default)]
pub(crate) struct Stream(Mutex<Journal>);

#[derive(Default)]
struct Journal {
    epoch: u64,
    bytes: Vec<u8>,
    overflow: bool,
}

pub(crate) enum Read {
    Disabled,
    Ready { epoch: u64, bytes: Vec<u8> },
}

impl Stream {
    pub(crate) fn reset(&self, prelude: &[u8]) {
        let mut journal = self.0.lock_or_recover();
        journal.epoch += 1;
        journal.bytes.clear();
        journal.overflow = false;
        journal.append(prelude);
    }

    pub(crate) fn append(&self, bytes: &[u8]) {
        self.0.lock_or_recover().append(bytes);
    }

    pub(crate) fn read(&self, epoch: u64, offset: usize) -> Read {
        let journal = self.0.lock_or_recover();
        if journal.overflow {
            return Read::Disabled;
        }
        let start = if epoch == journal.epoch { offset } else { 0 };
        let data = journal.bytes.get(start..).unwrap_or_default();
        Read::Ready {
            epoch: journal.epoch,
            bytes: data[..data.len().min(TURN)].to_vec(),
        }
    }
}

impl Journal {
    fn append(&mut self, bytes: &[u8]) {
        if self.overflow {
            return;
        }
        if bytes.len() > LIMIT - self.bytes.len() {
            self.bytes = Vec::new();
            self.overflow = true;
        } else {
            self.bytes.extend_from_slice(bytes);
        }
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
        let Read::Ready { epoch, bytes } = stream.read(0, 0) else {
            panic!()
        };
        assert_eq!(bytes, b"modesone");
        stream.append(b"two");
        let Read::Ready { bytes, .. } = stream.read(epoch, bytes.len()) else {
            panic!()
        };
        assert_eq!(bytes, b"two");
        stream.reset(b"reset");
        let Read::Ready { epoch: next, bytes } = stream.read(epoch, 99) else {
            panic!()
        };
        assert_ne!(epoch, next);
        assert_eq!(bytes, b"reset");
    }

    #[test]
    fn overflow_falls_back_without_feeding_an_invalid_suffix() {
        let stream = Stream::default();
        stream.append(&vec![0; LIMIT]);
        stream.append(b"overflow");
        assert!(matches!(stream.read(0, 0), Read::Disabled));
    }
}
