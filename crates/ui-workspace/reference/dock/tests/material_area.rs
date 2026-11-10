//! Material area construction binds the retained intent sink.
use gpui_kit::TestAppContext;

use super::support::ResourcePanel;
use crate::dock::WorkspaceDockHandle;

#[gpui_kit::test]
fn material_constructor_emits_captured_group(cx: &mut TestAppContext) {
    use std::{cell::RefCell, rc::Rc};

    use gpui_kit::test::TestWindowExt as _;
    cx.update(gpui_kit::init);
    let events = Rc::new(RefCell::new(Vec::new()));
    let sink = events.clone();
    let callbacks =
        crate::dock::MaterialCallbacks(Rc::new(move |intent, _, _| sink.borrow_mut().push(intent)));
    let captured = Rc::new(RefCell::new(None));
    let slot = captured.clone();
    let (_, cx) = cx.add_window_view(move |window, cx| {
        let area = crate::dock::material::material_area(callbacks, window, cx);
        *slot.borrow_mut() = Some(area.clone());
        gpui_kit::component::Root::new(area, window, cx)
    });
    let area = captured.borrow_mut().take().unwrap();
    cx.update(|window, cx| {
        let mut handle = WorkspaceDockHandle::from_area(area);
        use gpui_kit::AppContext as _;
        let payload = octarium_domain::workspace::WorkspacePanelPayload::Session(
            octarium_domain::SessionId::new("material"),
        );
        let panel = cx.new(|cx| ResourcePanel {
            state: octarium_ui_framework::encode_panel_state(&payload),
            focus: cx.focus_handle(),
        });
        handle
            .insert(
                payload.key(),
                gpui_kit::component::dock::panel_handle(panel),
                None,
                window,
                cx,
            )
            .unwrap();
        window.render_frame(cx);
        window.click("new-session", cx);
    });
    assert!(matches!(
        events.borrow().first(),
        Some(crate::dock::MaterialIntent::NewSession { .. })
    ));
}
