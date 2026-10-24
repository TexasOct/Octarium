use super::*;
use gpui_kit::component::dock::PanelInfo;
use gpui_kit::{AppContext as _, TestAppContext};

#[gpui_kit::test]
fn future_leaf_retains_exact_payload_and_focus(cx: &mut TestAppContext) {
    let saved = PanelState {
        panel_name: "FuturePanel".into(),
        children: vec![],
        info: PanelInfo::Panel(serde_json::json!({"kind":"future","version":99,"nested":[1,2]})),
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
