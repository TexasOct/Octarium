//! Saved-leaf fixture shared by the Dock ownership suites.
use gpui_kit::component::dock::PanelState;

/// Move the real pointer into the overlay before clicking a quiet X.
pub(super) fn click_close(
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

pub(super) struct ResourcePanel {
    pub(super) state: PanelState,
    pub(super) focus: gpui_kit::FocusHandle,
}
impl gpui_kit::EventEmitter<gpui_kit::component::dock::PanelEvent> for ResourcePanel {}
impl gpui_kit::Focusable for ResourcePanel {
    fn focus_handle(&self, _: &gpui_kit::App) -> gpui_kit::FocusHandle {
        self.focus.clone()
    }
}
impl gpui_kit::component::dock::BasePanel for ResourcePanel {
    fn panel_name(&self) -> &'static str {
        "OctariumSessionPanel"
    }
    fn dump(&self, _: &gpui_kit::App) -> PanelState {
        self.state.clone()
    }
}
impl gpui_kit::component::dock::Panel for ResourcePanel {
    fn title(
        &mut self,
        _: &mut gpui_kit::Window,
        _: &mut gpui_kit::Context<Self>,
    ) -> impl gpui_kit::IntoElement {
        "Resource"
    }
}
impl gpui_kit::Render for ResourcePanel {
    fn render(
        &mut self,
        _: &mut gpui_kit::Window,
        _: &mut gpui_kit::Context<Self>,
    ) -> impl gpui_kit::IntoElement {
        gpui_kit::Empty
    }
}
