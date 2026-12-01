//! Headless byte replays at the NSH grid's renderer-facing boundary.

use super::{AlacrittyEmulator, NshSize, TerminalEmulator};

fn size(cols: u16, rows: u16) -> NshSize {
    let mut size = NshSize::default();
    size.cols = cols;
    size.rows = rows;
    size
}

fn replay(initial: NshSize, case: impl Fn(&mut AlacrittyEmulator, usize)) {
    // Run each scenario both as complete frames and with every byte on a
    // separate read, including bytes inside UTF-8 and escape sequences.
    for chunk_size in [usize::MAX, 1] {
        case(&mut AlacrittyEmulator::new(initial, 100), chunk_size);
    }
}

fn feed(emulator: &mut AlacrittyEmulator, bytes: &[u8], chunk_size: usize) {
    for chunk in bytes.chunks(chunk_size) {
        emulator.feed(chunk);
    }
}

fn assert_screen(
    emulator: &AlacrittyEmulator,
    expected_rows: &[&str],
    expected_cursor: (u16, u16),
    phase: &str,
    chunk_size: usize,
) {
    let context = format!("{phase}, max chunk size {chunk_size} bytes");
    let rows = usize::from(emulator.dimensions().rows);
    assert_eq!(rows, expected_rows.len(), "{context}");
    let history = emulator.line_count() - rows;
    for (row, expected) in expected_rows.iter().enumerate() {
        assert_eq!(
            emulator.line(history + row).text(),
            *expected,
            "{context}, screen row {row}"
        );
    }
    assert_eq!(
        emulator.cursor().map(|cursor| (cursor.row, cursor.col)),
        Some(expected_cursor),
        "{context}, cursor (row, col)"
    );
}

#[test]
fn libvterm_carriage_return() {
    // Termless corpus: libvterm/11state_movecursor/0004-carriage-return.
    // Check the upstream cursor expectation and Octarium's rendered text.
    replay(size(80, 25), |emulator, chunk_size| {
        feed(emulator, b"ABC\x08\t\r", chunk_size);
        let mut rows = [""; 25];
        rows[0] = "ABC";
        assert_screen(emulator, &rows, (0, 0), "carriage return", chunk_size);
    });
}

#[test]
fn erase_to_right_clears_a_shorter_redraw_after_resize() {
    replay(size(12, 3), |emulator, chunk_size| {
        feed(emulator, b"working...\r\nnext", chunk_size);
        assert_screen(
            emulator,
            &["working...", "next", ""],
            (1, 4),
            "before resize",
            chunk_size,
        );

        emulator.resize(size(16, 3));
        assert_eq!(emulator.dimensions().columns, 16);
        feed(emulator, b"\x1b[Hdone\x1b[K", chunk_size);
        assert_screen(
            emulator,
            &["done", "next", ""],
            (0, 4),
            "after redraw",
            chunk_size,
        );
    });
}

#[test]
fn concealed_wide_text_preserves_the_following_column() {
    replay(size(10, 2), |emulator, chunk_size| {
        // Conceal a two-cell glyph, then resume visible text at column 3.
        feed(emulator, "a\x1b[8m界\x1b[28mb".as_bytes(), chunk_size);
        assert_screen(emulator, &["a  b", ""], (0, 4), "after conceal", chunk_size);
    });
}

#[test]
fn wide_and_combining_text_wraps_at_the_cell_boundary() {
    replay(size(6, 3), |emulator, chunk_size| {
        // The ideograph occupies two cells; the combining accent occupies none.
        feed(emulator, "ab界e\u{301}Z!".as_bytes(), chunk_size);
        assert_screen(
            emulator,
            &["ab界e\u{301}Z", "!", ""],
            (1, 1),
            "after wrap",
            chunk_size,
        );
    });
}

#[test]
fn reset_clears_an_active_synchronized_update() {
    replay(size(12, 3), |emulator, chunk_size| {
        feed(emulator, b"\x1b[?2026hstale", chunk_size);
        emulator.feed(b"\x1bc");
        feed(emulator, b"fresh", chunk_size);
        assert_screen(
            emulator,
            &["fresh", "", ""],
            (0, 5),
            "after ESC c reset during sync update",
            chunk_size,
        );
    });
}

#[test]
fn resize_flushes_pending_synchronized_update_before_reflow() {
    replay(size(12, 4), |emulator, chunk_size| {
        feed(emulator, b"1234567890\r\nnext", chunk_size);
        // Start a synchronized update targeting column 8 of the 12-column
        // screen, then shrink to 6 columns before ESU arrives.
        feed(emulator, b"\x1b[?2026h\x1b[1;8HXYZ", chunk_size);
        emulator.resize(size(6, 4));
        feed(emulator, b"\x1b[?2026l", chunk_size);
        assert_eq!(emulator.line(0).text(), "123456");
        assert_screen(
            emulator,
            &["7XYZ", "next", "", ""],
            (0, 4),
            "after resize mid-sync",
            chunk_size,
        );
    });
}
