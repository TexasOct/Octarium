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
