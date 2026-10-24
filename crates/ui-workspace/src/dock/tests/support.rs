//! Saved-leaf fixture shared by the Dock ownership suites.
use gpui_kit::component::dock::PanelState;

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
        "MiniPiSessionPanel"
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
