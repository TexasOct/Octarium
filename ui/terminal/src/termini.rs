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
    // One bit per possible byte boundary keeps local markers bounded, even
    // when a key is pressed once per byte. Duplicate markers coalesce.
    clears: Vec<u64>,
}

pub(crate) struct Read {
    pub(crate) epoch: u64,
    pub(crate) bytes: Vec<u8>,
    pub(crate) clear_after: bool,
    pub(crate) has_clear: bool,
}

impl Stream {
    pub(crate) fn reset(&self, prelude: &[u8]) {
        let mut journal = self.0.lock_or_recover();
        journal.epoch += 1;
        journal.bytes.clear();
        journal.clears.clear();
        journal.append(prelude);
    }

    pub(crate) fn append(&self, bytes: &[u8]) {
        self.0.lock_or_recover().append(bytes);
    }

    pub(crate) fn mark_clear(&self) {
        let mut journal = self.0.lock_or_recover();
        let offset = journal.bytes.len();
        let word = offset / 64;
        if journal.clears.len() <= word {
            journal.clears.resize(word + 1, 0);
        }
        journal.clears[word] |= 1 << (offset % 64);
    }

    pub(crate) fn read(&self, epoch: u64, offset: usize, consumed_clear: bool) -> Read {
        let journal = self.0.lock_or_recover();
        let same_epoch = epoch == journal.epoch;
        let start = if same_epoch {
            offset.min(journal.bytes.len())
        } else {
            0
        };
        let limit = (start + TURN).min(journal.bytes.len());
        let first = start + usize::from(same_epoch && consumed_clear);
        let marker = if first > limit || journal.clears.is_empty() {
            None
        } else {
            (first / 64..=limit / 64).find_map(|index| {
                let word = *journal.clears.get(index)?;
                let word = if index == first / 64 {
                    word & (u64::MAX << (first % 64))
                } else {
                    word
                };
                let offset = index * 64 + word.trailing_zeros() as usize;
                (word != 0 && offset <= limit).then_some(offset)
            })
        };
        Read {
            epoch: journal.epoch,
            bytes: journal.bytes[start..marker.unwrap_or(limit)].to_vec(),
            clear_after: marker.is_some(),
            has_clear: !journal.clears.is_empty(),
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
            self.clears.clear();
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
        let read = stream.read(0, 0, false);
        assert_eq!(read.bytes, b"modesone");
        let epoch = read.epoch;
        stream.append(b"two");
        let read = stream.read(epoch, read.bytes.len(), false);
        assert_eq!(read.bytes, b"two");
        stream.reset(b"reset");
        let read = stream.read(epoch, 99, false);
        assert_ne!(epoch, read.epoch);
        assert_eq!(read.bytes, b"reset");
    }

    #[test]
    fn clear_is_ordered_with_bytes_for_live_and_fresh_readers() {
        let stream = Stream::default();
        stream.reset(b"before");
        let first = stream.read(0, 0, false);
        stream.mark_clear();
        stream.mark_clear();
        stream.append(b"after");

        let live = stream.read(first.epoch, first.bytes.len(), false);
        assert!(live.bytes.is_empty() && live.clear_after);
        let replay = stream.read(0, 0, false);
        assert_eq!(replay.bytes, b"before");
        assert!(replay.clear_after && replay.has_clear);
        let tail = stream.read(replay.epoch, replay.bytes.len(), true);
        assert_eq!(tail.bytes, b"after");
        assert!(!tail.clear_after);

        stream.reset(b"next epoch");
        let reset = stream.read(replay.epoch, replay.bytes.len(), true);
        assert_eq!(reset.bytes, b"next epoch");
        assert!(!reset.has_clear);
    }

    #[test]
    fn overflow_falls_back_without_feeding_an_invalid_suffix() {
        let stream = Stream::default();
        stream.append(&vec![0; LIMIT]);
        stream.append(b"overflow");
        // A new epoch keeps the stream live from the newest bytes.
        let read = stream.read(0, 0, false);
        assert_ne!(read.epoch, 0);
        assert!(read.bytes.ends_with(b"overflow"));
    }
}
