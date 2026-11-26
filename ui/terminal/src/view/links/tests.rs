use alacritty_terminal::{Term, event::VoidListener, term::Config, vte::ansi::Processor};

use super::*;
use crate::runtime::TerminalSize;

fn render(bytes: &[u8], columns: u16) -> Frame {
    let size = TerminalSize {
        rows: 4,
        columns,
        ..TerminalSize::default()
    };
    let mut term = Term::new(Config::default(), &size, VoidListener);
    let mut processor: Processor = Processor::new();
    processor.advance(&mut term, bytes);
    Frame::capture(&TerminalFrame::capture(&term), 1, 1, 1, Vec::new()).unwrap()
}

#[test]
fn hit_test_follows_soft_wrap_not_hard_breaks() {
    let frame = render(b"(/tmp/main.rs:12:3),\r\nsrc/relative.rs", 12);
    for (row, column) in [(0, 1), (0, 11), (1, 0), (1, 5)] {
        assert!(target(&frame, row, column, false).is_none());
        let target = target(&frame, row, column, true).unwrap();
        assert_eq!(target.path.to_str(), Some("/tmp/main.rs"));
        assert_eq!((target.line, target.column), (Some(12), Some(3)));
    }
    for (row, column) in [(0, 0), (1, 6), (2, 1), (-1, 1), (0, 12)] {
        assert!(target(&frame, row, column, true).is_none());
    }
    let frame = render(b"/tmp/first\r\nsecond", 12);
    assert_eq!(target(&frame, 0, 1, true).unwrap().original, "/tmp/first");
    assert!(target(&frame, 1, 1, true).is_none());
}

#[test]
fn osc8_label_uses_daemon_file_uri_not_the_visible_label() {
    let frame = render(
        b"\x1b]8;;file:///outside/my%20file.rs\x1b\\label here\x1b]8;;\x1b\\ \
          \x1b]8;;file://other-host/tmp/a\x1b\\remote\x1b]8;;\x1b\\",
        40,
    );
    for column in [0, 5, 9] {
        assert_eq!(
            target(&frame, 0, column, false).unwrap().path.to_str(),
            Some("/outside/my file.rs")
        );
    }
    assert!(target(&frame, 0, 10, false).is_none());
    assert!(target(&frame, 0, 11, false).is_none());
}

#[test]
fn pressed_underline_tracks_the_link_span_only_while_it_matches() {
    let frame = render(
        b"  \x1b]8;;file:///tmp/file.rs\x1b\\label\x1b]8;;\x1b\\",
        40,
    );
    let mut click = Click {
        notice: Notice::of(&frame),
        row: 0,
        column: 3,
        allow_plain_path: false,
        original: "file:///tmp/file.rs".into(),
    };
    assert_eq!(pressed_osc_range(&frame, &click), Some(2..7));
    click.original = "file:///tmp/other.rs".into();
    assert!(pressed_osc_range(&frame, &click).is_none());
    click.original = "file:///tmp/file.rs".into();
    click.column = 7;
    assert!(pressed_osc_range(&frame, &click).is_none());
}

#[test]
fn pi_markdown_link_is_clickable_on_each_wrapped_row() {
    // Pi emits OSC 8 around the label, including its styles, not around the URL text.
    let frame = render(
        "\x1b]8;;file:///repo/../%E8%AE%BE%E8%AE%A1%20notes.md\x1b\\\x1b[4m遮罩实现\x1b[24m\x1b]8;;\x1b\\ ".as_bytes(),
        6,
    );
    for (row, column) in [(0, 0), (0, 4), (1, 0)] {
        assert_eq!(
            target(&frame, row, column, false).unwrap().path.to_str(),
            Some("/repo/../设计 notes.md")
        );
    }
    assert!(target(&frame, 1, 2, false).is_none());
}
