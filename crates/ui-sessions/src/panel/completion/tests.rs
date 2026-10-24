//! Completion trigger scanning and menu behavior for the retained composer.
mod interaction;
mod lazy_start;

use super::trigger;

#[test]
fn completion_triggers_are_cursor_scoped_and_utf8_safe() {
    assert_eq!(
        trigger("请看 @src/文", "请看 @src/文".len()),
        Some(('@', 7..15, "src/文".into()))
    );
    assert_eq!(trigger("/agent tail", 6), Some(('/', 0..6, "agent".into())));
    assert!(trigger("text /agent", 11).is_none());
    assert!(trigger("email@example", 13).is_none());
}
