//! Pointer interaction for a hover-revealed close command.
pub fn click(
    window: &mut gpui_kit::Window,
    id: impl Into<gpui_kit::ElementId>,
    cx: &mut gpui_kit::App,
) {
    use gpui_kit::{InputEvent as _, test::TestWindowExt as _};
    window.render_frame(cx);
    let id = id.into();
    let bounds = window.find(id.clone()).bounds();
    window.dispatch_event(
        gpui_kit::MouseMoveEvent {
            position: bounds.center(),
            pressed_button: None,
            modifiers: Default::default(),
        }
        .to_platform_input(),
        cx,
    );
    window.render_frame(cx);
    let close = window.find(id.clone());
    assert!(
        close.visible(),
        "pointer entry must reveal the exact close command"
    );
    assert_eq!(
        close.bounds(),
        bounds,
        "revealing close must preserve its overlay bounds"
    );
    window.click(id, cx);
}
