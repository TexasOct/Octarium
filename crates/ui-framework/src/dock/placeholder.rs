use gpui_kit::component::dock::{BasePanel, Panel, PanelEvent, PanelState};
use gpui_kit::{
    App, Context, Empty, EventEmitter, FocusHandle, Focusable, IntoElement, Render, Window,
};

/// Exact saved content, including leaves produced by an unregistered kind.
pub struct PlaceholderPanel {
    pub state: PanelState,
    pub focus_handle: FocusHandle,
}

impl EventEmitter<PanelEvent> for PlaceholderPanel {}
impl Focusable for PlaceholderPanel {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}
impl BasePanel for PlaceholderPanel {
    fn panel_name(&self) -> &'static str {
        "UnavailableWorkspacePanel"
    }
    fn closable(&self, _: &App) -> bool {
        false
    }
    fn dump(&self, _: &App) -> PanelState {
        self.state.clone()
    }
}
impl Panel for PlaceholderPanel {
    fn title(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        self.state.panel_name.clone()
    }
}
impl Render for PlaceholderPanel {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        Empty
    }
}

#[cfg(test)]
mod tests;
