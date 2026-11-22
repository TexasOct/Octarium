use super::*;

#[test]
fn gesture_uses_total_offset_without_jump_and_freezes_on_ime() {
    let mut g = Gesture::default();
    g.begin(0.5, 1000.0);
    assert_eq!(g.moved(100.0, true), Some(0.6));
    assert_eq!(g.moved(200.0, true), Some(0.7));
    assert_eq!(g.moved(300.0, false), Some(0.7));
    // Clearing IME before native drag-end must not resume the old gesture.
    assert_eq!(g.moved(350.0, true), Some(0.7));
    assert_eq!(g.finish(400.0, true), Some(0.7));
    assert_eq!(g.moved(100.0, true), None);
}
