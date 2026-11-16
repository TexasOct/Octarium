use alacritty_terminal::{
    Term,
    event::VoidListener,
    term::{Config, TermMode, test::TermSize},
    vte::ansi::Processor,
};

use super::*;

fn modes(chunks: &[&[u8]]) -> TermMode {
    let mut term = Term::new(Config::default(), &TermSize::new(80, 24), VoidListener);
    let mut parser: Processor = Processor::new();
    for bytes in chunks {
        parser.advance(&mut term, bytes);
    }
    *term.mode()
}

#[test]
fn checkpoint_is_at_the_evicted_edge_not_the_live_head() {
    let mut replay = Replay::default();
    replay.evict(b"\x1b[?1002h\x1b[?1006h\x1b[?2004h");
    let prelude = replay.prelude();
    assert!(modes(&[&prelude]).contains(TermMode::MOUSE_DRAG | TermMode::SGR_MOUSE));
    // The retained tail can unset modes: it must win over the checkpoint.
    let tail = b"\x1b[?1002l\x1b[?1006l\x1b[?2004l";
    assert!(
        !modes(&[&prelude, tail])
            .intersects(TermMode::MOUSE_MODE | TermMode::SGR_MOUSE | TermMode::BRACKETED_PASTE)
    );
}

#[test]
fn arbitrary_cuts_preserve_split_modes_and_exclusive_tracking() {
    let stream = b"\x1b[?1003h\x1b[?1002h\x1b[?1005h\x1b[?1006h\x1b[?25l\x1b[?1h\x1b[?2004h";
    let expected = modes(&[stream]);
    for cut in 0..=stream.len() {
        let mut replay = Replay::default();
        for chunk in stream[..cut].chunks(3) {
            replay.evict(chunk);
        }
        assert_eq!(
            modes(&[&replay.prelude(), &stream[cut..]]),
            expected,
            "cut {cut}"
        );
    }
}

#[test]
fn reset_and_mouse_disable_do_not_resurrect_old_modes() {
    for tail in [b"\x1b[?1002l\x1b[?1006l".as_slice(), b"\x1bc"] {
        let mut replay = Replay::default();
        replay.evict(b"\x1b[?1002h\x1b[?1006h");
        replay.evict(tail);
        assert!(
            !modes(&[&replay.prelude()]).intersects(TermMode::MOUSE_MODE | TermMode::SGR_MOUSE)
        );
    }
}

#[test]
fn long_csi_prefixes_keep_significant_parameters_at_every_cut() {
    for padding in [vec![0; 600], vec![b'0'; 600], vec![0x7f; 600]] {
        let stream = [b"\x1b[?".as_slice(), &padding, b"1002h"].concat();
        let expected = modes(&[&stream]);
        assert!(expected.contains(TermMode::MOUSE_DRAG));
        for cut in 0..=stream.len() {
            let mut replay = Replay::default();
            replay.evict(&stream[..cut]);
            assert_eq!(
                modes(&[&replay.prelude(), &stream[cut..]]),
                expected,
                "cut {cut}"
            );
        }
    }
}

#[test]
fn subparameters_match_the_client_mode_interpretation() {
    for stream in [b"\x1b[?1002:0h".as_slice(), b"\x1b[?1002h\x1b[?1002:0l"] {
        let mut replay = Replay::default();
        replay.evict(stream);
        assert_eq!(modes(&[&replay.prelude()]), modes(&[stream]));
    }
}

#[test]
fn osc_with_ignored_escape_bytes_is_still_bounded() {
    let mut replay = Replay::default();
    replay.evict(b"\x1b\x7f\x00]0;");
    replay.evict(&vec![b'x'; 16 * 1024]);
    assert!(replay.state.osc, "DEL and C0 do not cancel OSC entry");
    assert_eq!(replay.state.pending.len(), PENDING_BYTES);
    replay.evict(b"\x18\x1b[?1002h");
    assert!(!replay.state.osc);
    assert!(modes(&[&replay.prelude()]).contains(TermMode::MOUSE_DRAG));
}

#[test]
fn long_control_strings_are_bounded_and_cannot_supply_mouse_modes() {
    let mut replay = Replay::default();
    replay.evict(b"\x1b]0;");
    replay.evict(&vec![b'x'; 16 * 1024]);
    assert!(replay.prelude().len() <= octarium_wire::pty::PTY_REPLAY_PRELUDE_BYTES);
    // Mode-looking OSC payload is not a real mode switch.
    replay.evict(b"[?1002h[?1006h\x07");
    assert!(!modes(&[&replay.prelude()]).intersects(TermMode::MOUSE_MODE));
    replay.evict(b"\x1b[?1002h\x1b[?1006h");
    assert!(modes(&[&replay.prelude()]).contains(TermMode::MOUSE_DRAG | TermMode::SGR_MOUSE));
}
