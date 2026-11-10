use gpui_kit::{TestAppContext, VisualTestContext, test::TestWindowExt as _};

use super::{super::ShellPanelPreferences, support::bare_shell};

#[gpui_kit::test]
fn workspace_header_and_drawer_menu_follow_live_divider_widths(cx: &mut TestAppContext) {
    use gpui_kit::{Modifiers, MouseButton, point, px};
    let (view, cx) = bare_shell(cx);
    view.update(cx, |view, cx| {
        view.adopt_panel_preferences(
            ShellPanelPreferences {
                session_width: 300.,
                session_visible: true,
                workspace_width: 320.,
                workspace_visible: true,
            },
            cx,
        )
    });
    cx.simulate_resize(gpui_kit::size(px(1500.), px(900.)));
    for _ in 0..2 {
        cx.update(|window, cx| window.render_frame(cx));
    }
    let check = |cx: &mut VisualTestContext| {
        cx.update(|window, _| {
            let header = window.find("conversation-chrome").bounds();
            let content = window.find("workspace-window").bounds();
            let menu = window.find("drawer-heading").bounds();
            let drawer = window.find("subagents-drawer").bounds();
            assert_eq!(header.left(), gpui_kit::px(0.));
            assert_eq!(header.right(), gpui_kit::px(1500.));
            assert_eq!(header.bottom(), content.top());
            let toggle = window.find("toggle-sessions").bounds();
            assert_eq!(
                toggle.left(),
                content.left() + crate::chrome::MAIN_CHROME_GAP
            );
            assert_eq!(header.bottom(), menu.top());
            assert_eq!(menu.bottom(), drawer.top());
            assert_eq!(drawer.bottom(), content.bottom());
            assert_eq!(menu.left(), drawer.left());
            assert_eq!(menu.right(), drawer.right());
        })
    };
    check(cx);
    for (panel, delta) in [(0usize, 60.), (2, -60.)] {
        let before = view.read_with(cx, |view, cx| view.layout.read(cx).sizes()[panel]);
        let boundary = cx.update(|window, _| {
            let card = window
                .find(if panel == 0 {
                    "sessions-pane"
                } else {
                    "subagents-drawer"
                })
                .bounds();
            if panel == 0 {
                card.right()
            } else {
                card.left()
            }
        });
        let start = point(boundary - px(2.), px(200.));
        cx.simulate_mouse_move(start, None, Modifiers::default());
        cx.simulate_mouse_down(start, MouseButton::Left, Modifiers::default());
        cx.update(|window, cx| window.render_frame(cx));
        for offset in [delta / 2., delta] {
            cx.simulate_mouse_move(
                point(start.x + px(offset), start.y),
                Some(MouseButton::Left),
                Modifiers::default(),
            );
            cx.update(|window, cx| window.render_frame(cx));
            check(cx);
        }
        let live = view.read_with(cx, |view, cx| view.layout.read(cx).sizes()[panel]);
        assert!(
            (live - before).abs() > px(10.),
            "divider must really resize while held"
        );
        cx.simulate_mouse_up(
            point(start.x + px(delta), start.y),
            MouseButton::Left,
            Modifiers::default(),
        );
        cx.update(|window, cx| window.render_frame(cx));
        check(cx);
        view.read_with(cx, |view, cx| {
            let saved = if panel == 0 {
                view.panels.session_width
            } else {
                view.panels.workspace_width
            };
            assert!((view.layout.read(cx).sizes()[panel].as_f32() - saved).abs() < 1.);
        });
    }
}
