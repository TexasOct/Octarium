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
mod tests {
    use super::*;
    use gpui_kit::component::dock::PanelInfo;
    use gpui_kit::{AppContext as _, TestAppContext};

    #[gpui_kit::test]
    fn future_leaf_retains_exact_payload_and_focus(cx: &mut TestAppContext) {
        let saved = PanelState {
            panel_name: "FuturePanel".into(),
            children: vec![],
            info: PanelInfo::Panel(
                serde_json::json!({"kind":"future","version":99,"nested":[1,2]}),
            ),
        };
        let panel = cx.new(|cx| PlaceholderPanel {
            state: saved.clone(),
            focus_handle: cx.focus_handle(),
        });
        cx.update(|cx| {
            let panel = panel.read(cx);
            assert_eq!(
                serde_json::to_value(panel.dump(cx)).unwrap(),
                serde_json::to_value(&saved).unwrap()
            );
            assert_eq!(panel.focus_handle(cx), panel.focus_handle(cx));
            assert!(!panel.closable(cx));
        });
    }
}
