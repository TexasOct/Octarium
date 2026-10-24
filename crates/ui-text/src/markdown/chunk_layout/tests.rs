//! Layout-key retirement of measured chunk heights.
use super::*;

#[test]
fn body_font_change_retires_existing_chunk_measurements() {
    let key = LayoutKey::for_render(px(600.), &"Mono".into(), TextMetrics::theme(px(16.)));
    let first = key.with_body_font("First");
    let second = key.with_body_font("Second");
    let mut layout = ChunkLayout::new();
    layout.reset(2);
    layout.observe(0, first, Some(px(100.)), true);
    layout.observe(1, first, Some(px(200.)), false);
    assert!(layout.is_current(1));
    assert!(
        layout
            .observe(0, second, Some(px(120.)), true)
            .version_changed
    );
    assert!(!layout.is_current(1));
    assert_eq!(layout.height(1), Some(px(200.)));
    assert!(!layout.observe(1, second, None, true).version_changed);
    assert!(layout.needs_layout(1));
}
