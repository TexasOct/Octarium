use super::*;

/// Feed one stream in arbitrary chunk boundaries and collect what the parser
/// would have received.
fn scan(chunks: &[&[u8]]) -> Vec<u8> {
    let mut capture = Capture::new();
    let mut seen = Vec::new();
    for chunk in chunks {
        capture.feed(chunk, &mut |bytes| seen.extend_from_slice(bytes));
    }
    seen
}

#[test]
fn plain_text_is_forwarded_byte_for_byte() {
    assert_eq!(scan(&[b"hello\r\n"]), b"hello\r\n");
    assert_eq!(scan(&[b"hel", b"lo"]), b"hello");
    assert_eq!(scan(&[]), b"");
}

#[test]
fn ordinary_escapes_are_forwarded_whole() {
    assert_eq!(scan(&[b"\x1b[1;2H"]), b"\x1b[1;2H");
    // Split between ESC and its final byte: the pair must not be reordered.
    assert_eq!(scan(&[b"\x1b", b"[1;2H"]), b"\x1b[1;2H");
    // OSC 8 hyperlink (BEL terminated) is not an image and stays untouched.
    let link = b"\x1b]8;;file:///a\x07text\x1b]8;;\x07";
    assert_eq!(scan(&[link]), link.to_vec());
    // An unterminated OSC at the end of the stream is still not swallowed.
    assert_eq!(scan(&[b"\x1b]0;title"]), b"\x1b]0;title");
}

#[test]
fn iterm2_images_are_consumed_and_never_reach_the_parser() {
    let image = b"\x1b]1337;File=name=aGk=;inline=1:aGVsbG8=\x07";
    assert_eq!(scan(&[image]), b"");
    // The introducer may arrive over several chunks.
    assert_eq!(
        scan(&[b"\x1b]1337;Fi", b"le=inline=1:aGk=\x1b", b"\\"]),
        b""
    );
    // Text after a consumed image continues normally.
    assert_eq!(scan(&[image, b"after"]), b"after");
}

#[test]
fn kitty_and_sixel_images_are_consumed() {
    let kitty = b"\x1b_Gf=100,a=T;AAAA\x1b\\";
    assert_eq!(scan(&[kitty]), b"");
    assert_eq!(scan(&[b"\x1b_Gf=100,", b"a=T;AAAA\x1b\\"]), b"");
    let sixel = b"\x1bPq#0;2;0;0;0#0~~@@\x1b\\";
    assert_eq!(scan(&[sixel]), b"");
}

#[test]
fn other_apc_and_dcs_commands_keep_their_bytes() {
    // Not kitty graphics: another APC command.
    let apc = b"\x1b_NotImage\x1b\\";
    assert_eq!(scan(&[apc]), apc.to_vec());
    // ReGIS, not sixel.
    let regis = b"\x1bPpS(0,0)\x1b\\";
    assert_eq!(scan(&[regis]), regis.to_vec());
}

#[test]
fn a_new_stream_after_a_gap_starts_from_ground() {
    // The observation replaces the scanner with the parser on a gap, so a
    // partial sequence can never swallow the replay prelude.
    let mut capture = Capture::new();
    let mut seen = Vec::new();
    capture.feed(b"\x1b]1337;File=inline=1:aG", &mut |bytes| {
        seen.extend_from_slice(bytes)
    });
    let mut capture = Capture::new();
    capture.feed(b"plain", &mut |bytes| seen.extend_from_slice(bytes));
    assert_eq!(seen, b"plain");
}

#[test]
fn osc52_clipboard_sequences_are_not_consumed_here() {
    // The VT parser owns OSC 52 (it turns it into ClipboardStore/Load), so the
    // image scanner must forward it byte for byte.
    let store = b"\x1b]52;c;aGVsbG8=\x07";
    assert_eq!(scan(&[store]), store.to_vec());
    let load = b"\x1b]52;c;\x1b\\";
    assert_eq!(scan(&[load]), load.to_vec());
}

/// Feed a stream in fixed-size chunks and return how many bytes each call
/// settled, plus the final held count.
fn settle_sizes(stream: &[u8], chunk: usize) -> (Vec<u64>, u64) {
    let mut capture = Capture::new();
    let mut sizes = Vec::new();
    for chunk in stream.chunks(chunk) {
        let settled = capture.feed(chunk, &mut |_| {});
        sizes.push(settled);
    }
    (sizes, capture.held())
}

#[test]
fn every_byte_is_settled_exactly_once_across_any_chunk_boundary() {
    let stream: &[u8] = b"plain\x1b[1;2H\x1b]8;;file:///x\x07text\x1b]8;;\x07\
\x1b]1337;File=inline=1:aGk=\x07\x1b_Gf=100;AAAA\x1b\\\x1bPq~~@@\x1b\\done";
    for chunk in [1, 2, 3, 5, 7, 4096] {
        let (sizes, held) = settle_sizes(stream, chunk);
        assert_eq!(held, 0, "chunk {chunk} leaves nothing held");
        assert_eq!(
            sizes.iter().sum::<u64>(),
            stream.len() as u64,
            "chunk {chunk} settles each byte once"
        );
    }
}

#[test]
fn an_open_sequence_holds_exactly_its_own_bytes() {
    let mut capture = Capture::new();
    // Plain text settles immediately; the escape and the partial introducer do not.
    let settled = capture.feed(b"abc\x1b]1337;Fi", &mut |_| {});
    assert_eq!(settled, 3);
    assert_eq!(capture.held(), 9);
    // Completing the image credits this call's bytes *and* the held backlog:
    // credit for the introducer belongs to the call that finally settles it.
    let settled = capture.feed(b"le=inline=1:aGk=\x07", &mut |_| {});
    assert_eq!(settled, 9 + 17);
    assert_eq!(capture.held(), 0);
}
