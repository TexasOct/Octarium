//! Bounded VT protocol checkpoint at the *evicted* edge of the byte window.
//! This is not a screen emulator: drawing and scrollback still belong to clients.
use std::collections::BTreeMap;

use vte::{Params, Parser, Perform};

const PENDING_BYTES: usize = 512;
// Only persistent input/screen modes, never transient synchronized-output mode.
const MODES: &[u16] = &[
    1, 6, 7, 12, 25, 1000, 1002, 1003, 1004, 1005, 1006, 1007, 1042, 1049, 2004,
];

#[derive(Default)]
pub(super) struct Replay {
    parser: Parser,
    state: Protocol,
}
#[derive(Default)]
struct Protocol {
    modes: BTreeMap<u16, bool>,
    pending: Vec<u8>,
    osc: bool,
    dcs: bool,
}
impl Replay {
    pub(super) fn evict(&mut self, bytes: &[u8]) {
        // Preserve an incomplete sequence crossing the cut. vte's std OSC
        // buffer is unbounded, so once its prefix is full, skip payload only;
        // still feed every terminator/cancellation and keep the parser state.
        for &byte in bytes {
            if self.state.pending.len() == PENDING_BYTES
                && self.state.osc
                && !matches!(byte, 0x07 | 0x18 | 0x1a | 0x1b)
            {
                continue;
            }
            if byte == 0x1b {
                // ESC terminates OSC/DCS and starts a new escape sequence.
                // Callbacks may clear pending, so save ESC after advancing.
                self.parser.advance(&mut self.state, &[byte]);
                self.state.osc = false;
                self.state.dcs = false;
                self.state.pending.clear();
                self.state.pending.push(byte);
                continue;
            }
            if byte == b']' && self.state.pending == b"\x1b" {
                self.state.osc = true;
            }
            // Executed C0 and ignored DEL cannot consume the bounded header:
            // arbitrary runs of them leave Escape/CSI/DCS parsing unchanged.
            let significant = self.state.osc || !(byte < 0x20 || byte == 0x7f);
            if significant {
                let numeric_header = !self.state.dcs
                    && (self.state.pending.starts_with(b"\x1b[")
                        || self.state.pending.starts_with(b"\x1bP"));
                if numeric_header && byte.is_ascii_digit() {
                    // VTE saturates parameters at u16. Normalize each numeric
                    // run so leading zeroes/long numbers cannot hide its tail.
                    let start = self
                        .state
                        .pending
                        .iter()
                        .rposition(|b| !b.is_ascii_digit())
                        .map_or(0, |index| index + 1);
                    let number = self.state.pending[start..]
                        .iter()
                        .chain(std::iter::once(&byte))
                        .fold(0u16, |n, digit| {
                            n.saturating_mul(10).saturating_add((digit - b'0') as u16)
                        });
                    if self.state.pending.len() < PENDING_BYTES {
                        self.state.pending.truncate(start);
                        self.state
                            .pending
                            .extend_from_slice(number.to_string().as_bytes());
                    }
                } else if (self.state.pending.is_empty() && (0xc2..=0xf4).contains(&byte))
                    || (!self.state.pending.is_empty() && self.state.pending.len() < PENDING_BYTES)
                {
                    self.state.pending.push(byte);
                }
            }
            self.parser.advance(&mut self.state, &[byte]);
        }
    }
    pub(super) fn prelude(&self) -> Vec<u8> {
        let mut bytes = Vec::new();
        for (&mode, &enabled) in &self.state.modes {
            bytes.extend_from_slice(
                format!("\x1b[?{mode}{}", if enabled { 'h' } else { 'l' }).as_bytes(),
            );
        }
        // A bounded OSC/DCS prefix keeps the resumed parser inside the string
        // until its actual terminator, without retaining the evicted payload.
        bytes.extend_from_slice(&self.state.pending);
        debug_assert!(bytes.len() <= octarium_wire::pty::PTY_REPLAY_PRELUDE_BYTES);
        bytes
    }
}
impl Perform for Protocol {
    fn print(&mut self, _: char) {
        self.pending.clear();
    }
    fn execute(&mut self, byte: u8) {
        if matches!(byte, 0x18 | 0x1a) {
            self.osc = false;
            self.dcs = false;
            self.pending.clear();
        }
    }
    fn osc_dispatch(&mut self, _: &[&[u8]], _: bool) {
        self.osc = false;
        self.pending.clear();
    }
    fn hook(&mut self, _: &Params, _: &[u8], _: bool, _: char) {
        self.dcs = true;
    }
    fn unhook(&mut self) {
        self.dcs = false;
        self.pending.clear();
    }
    fn esc_dispatch(&mut self, intermediates: &[u8], _: bool, byte: u8) {
        if intermediates.is_empty() && byte == b'c' {
            self.modes.clear();
        }
        self.pending.clear();
    }
    fn csi_dispatch(&mut self, params: &Params, intermediates: &[u8], ignore: bool, action: char) {
        self.pending.clear();
        if ignore || intermediates != b"?" || !matches!(action, 'h' | 'l') {
            return;
        }
        let enabled = action == 'h';
        for param in params {
            let Some(mode) = param.first() else { continue };
            if !MODES.contains(mode) {
                continue;
            }
            // Match VT mouse tracking/encoding exclusivity. Replaying sorted
            // enables without clearing the old choice would change routing.
            if enabled {
                let exclusive: &[u16] = match mode {
                    1000 | 1002 | 1003 => &[1000, 1002, 1003],
                    1005 | 1006 => &[1005, 1006],
                    _ => &[],
                };
                for &other in exclusive {
                    self.modes.insert(other, false);
                }
            }
            self.modes.insert(*mode, enabled);
        }
    }
}

#[cfg(test)]
mod tests;
