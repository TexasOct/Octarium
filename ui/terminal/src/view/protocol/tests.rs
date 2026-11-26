use super::*;

fn valid(command: Command) -> bool {
    Event {
        mount: 1,
        sequence: 1,
        generation: 1,
        stroke_revision: 0,
        command,
    }
    .validate()
}

#[test]
fn ordinary_large_text_and_paste_are_admitted() {
    assert!(valid(Command::Text("中".repeat(16_384))));
    assert!(valid(Command::Paste("a".repeat(512 << 10))));
}

#[test]
fn input_limits_remain_bounded_and_reject_empty_text() {
    assert!(valid(Command::Text("a".repeat(MAX_TEXT))));
    assert!(!valid(Command::Text("a".repeat(MAX_TEXT + 1))));
    assert!(valid(Command::Paste("a".repeat(MAX_PASTE))));
    assert!(!valid(Command::Paste("a".repeat(MAX_PASTE + 1))));
    assert!(!valid(Command::Text(String::new())));
    assert!(!valid(Command::Paste(String::new())));
    assert!(!valid(Command::Error("a".repeat(4097))));
}

#[test]
fn capacity_diagnostic_reports_backing_capacity_without_serializing_content() {
    let term = alacritty_terminal::Term::new(
        alacritty_terminal::term::Config::default(),
        &crate::runtime::TerminalSize::default(),
        alacritty_terminal::event::VoidListener,
    );
    let mut frame = Frame::capture(&TerminalFrame::capture(&term), 1, 1, 1, Vec::new()).unwrap();
    frame.cells[0].text.reserve(100);
    let mut stats = crate::memory::DisplayMemory::default();
    frame.measure(&mut stats);
    assert!(stats.frame);
    assert_eq!(
        stats.vec_capacity_bytes,
        frame.cells.capacity() * std::mem::size_of::<Cell>()
            + frame.overrides.capacity() * std::mem::size_of::<Option<[u8; 3]>>()
    );
    assert_eq!(
        stats.text_capacity_bytes,
        frame
            .cells
            .iter()
            .map(|cell| cell.text.capacity())
            .sum::<usize>()
    );
    let sample = stats.sampled_at;
    frame.measure(&mut stats);
    assert_eq!(stats.sampled_at, sample, "capacity scans are rate-limited");
}
