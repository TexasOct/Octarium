use super::*;

#[test]
fn ime_unspecified_selection_does_not_reject_composition() {
    assert_eq!(
        composition_selection("中文😀", NSRange::new(NSNotFound as usize, 0)),
        Some(NSRange::new(4, 0))
    );
}

#[test]
fn ime_selection_is_clamped_in_utf16_units_without_overflow() {
    assert_eq!(
        composition_selection("中文😀", NSRange::new(2, 2)),
        Some(NSRange::new(2, 2))
    );
    assert_eq!(
        composition_selection("中文😀", NSRange::new(2, usize::MAX)),
        Some(NSRange::new(2, 2))
    );
    assert_eq!(
        composition_selection("中文😀", NSRange::new(99, 1)),
        Some(NSRange::new(4, 0))
    );
    assert_eq!(
        composition_selection("", NSRange::new(NSNotFound as usize, 0)),
        Some(NSRange::new(0, 0))
    );
}

#[test]
fn long_composition_is_allowed_but_remains_bounded() {
    let text = "中".repeat(4096);
    assert_eq!(
        composition_selection(&text, NSRange::new(4096, 0)),
        Some(NSRange::new(4096, 0))
    );
    let text = "a".repeat(protocol::MAX_TEXT);
    assert!(composition_selection(&text, NSRange::new(text.len(), 0)).is_some());
    assert!(composition_selection(&(text + "a"), NSRange::new(0, 0)).is_none());
}
