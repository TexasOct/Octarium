use std::{cell::RefCell, rc::Rc};

use gpui_kit::{
    AppContext as _, Context, Entity, InteractiveElement as _, IntoElement, ParentElement as _,
    Render, Styled as _, TestAppContext, TestSupportExt as _, VisualTestContext, Window,
    component::Root, div, px, test::TestWindowExt as _,
};

use crate::{
    content::{Content, ContentKind},
    domain::settings::locale::SupportedLocale,
    locale::SessionLocale,
};

struct Host {
    content: Content,
}
impl Render for Host {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .id("payload-host")
            .test_support()
            .w(px(420.))
            .h(px(600.))
            .child(self.content.render(
                "payload-view".into(),
                "Menlo".into(),
                false,
                SessionLocale::new(SupportedLocale::ZhCn),
                None,
            ))
    }
}
fn draw(cx: &mut VisualTestContext) {
    cx.run_until_parked();
    for _ in 0..3 {
        cx.update(|window, cx| window.render_frame(cx));
        cx.run_until_parked();
    }
}

#[gpui_kit::test]
fn payload_original_and_wrap_controls_are_retained_and_do_not_mutate_source(
    cx: &mut TestAppContext,
) {
    octarium_test_support::app::init_themed_app(cx);
    cx.update(|cx| {
        cx.bind_keys([gpui_kit::KeyBinding::new(
            "cmd-c",
            gpui_kit::base::input::Copy,
            None,
        )])
    });
    let original = "{\"id\":9007199254740993,\"name\":\"中文\"}\n";
    let capture = Rc::new(RefCell::new(None));
    let saved = capture.clone();
    let (_, cx) = cx.add_window_view(move |window, cx| {
        let host = cx.new(|_| Host {
            content: Content::new(ContentKind::Json, original.into()),
        });
        *saved.borrow_mut() = Some(host.clone());
        Root::new(host, window, cx)
    });
    let host: Entity<Host> = capture.borrow_mut().take().unwrap();
    draw(cx);
    cx.update(|window, _| {
        assert!(
            window
                .find("payload-view-horizontal")
                .label()
                .unwrap()
                .contains("\n  \"id\"")
        );
        assert!(window.find("payload-view-original").visible());
    });
    cx.update(|window, cx| window.click("payload-view-original", cx));
    draw(cx);
    cx.update(|window, _| {
        assert_eq!(
            window.find("payload-view-horizontal").label(),
            Some(original)
        )
    });
    cx.update(|window, cx| window.click("payload-view-wrap", cx));
    draw(cx);
    cx.update(|window, _| assert_eq!(window.find("payload-view-wrap").checked(), Some(true)));
    cx.update(|window, cx| window.press("space", cx));
    draw(cx);
    cx.update(|window, _| assert_eq!(window.find("payload-view-wrap").checked(), Some(false)));
    cx.update(|window, cx| window.click("payload-view-original", cx));
    draw(cx);
    cx.update(|window, cx| window.press("tab", cx));
    draw(cx);
    cx.update(|window, _| assert_eq!(window.find("payload-view-wrap").focused(), Some(true)));
    cx.update(|window, cx| window.press("enter", cx));
    draw(cx);
    cx.update(|window, _| assert_eq!(window.find("payload-view-wrap").checked(), Some(true)));
    cx.update(|window, cx| window.click("payload-view-original", cx));
    draw(cx);
    host.update(cx, |_, cx| cx.notify());
    draw(cx);
    cx.update(|window, _| {
        assert_eq!(
            window.find("payload-view-horizontal").label(),
            Some(original)
        )
    });
    host.read_with(cx, |host, _| {
        assert_eq!(host.content.text.as_ref(), original)
    });
    cx.update(|window, cx| window.click("payload-view-original", cx));
    draw(cx);
    cx.update(|window, _| {
        assert!(
            window
                .find("payload-view-horizontal")
                .label()
                .unwrap()
                .contains("9007199254740993")
        )
    });
    cx.update(|window, cx| {
        window.click_at(
            "payload-view-horizontal",
            gpui_kit::point(px(3.), px(8.)),
            cx,
        )
    });
    draw(cx);
    cx.simulate_keystrokes("cmd-a");
    draw(cx);
    cx.simulate_keystrokes("cmd-c");
    draw(cx);
    assert_eq!(
        cx.read(|cx| cx
            .read_from_clipboard()
            .and_then(|item| item.text())
            .unwrap_or_default()),
        original
    );
    let long = "long_unbroken_terminal_line_".repeat(100);
    host.update(cx, |host, cx| {
        host.content = Content::terminal(long.clone());
        cx.notify();
    });
    draw(cx);
    // Wrapping state survives revisions; reset it to the unwrapped mode first.
    cx.update(|window, cx| window.click("payload-view-wrap", cx));
    draw(cx);
    let unwrapped = cx.update(|window, _| window.find("payload-view-horizontal").bounds());
    cx.update(|window, cx| {
        window.scroll(
            "payload-view-horizontal",
            gpui_kit::ScrollDelta::Pixels(gpui_kit::point(px(-500.), px(0.))),
            cx,
        )
    });
    draw(cx);
    cx.update(|window, _| {
        let text = window.find("payload-view-text-area").bounds();
        let viewport = window.find("payload-view-horizontal").bounds();
        assert!(
            text.size.width > viewport.size.width,
            "long text owns its intrinsic width"
        );
        assert!(
            text.left() < viewport.left(),
            "long technical tail must be horizontally reachable"
        );
    });
    cx.update(|window, cx| window.click("payload-view-wrap", cx));
    draw(cx);
    let wrapped = cx.update(|window, _| window.find("payload-view-horizontal").bounds());
    assert!(wrapped.size.height > unwrapped.size.height);
    host.read_with(cx, |host, _| assert_eq!(host.content.text.as_ref(), long));
}

#[gpui_kit::test]
fn ansi_diagnostic_and_terminal_payloads_share_visible_copy_and_exact_source_copy(
    cx: &mut TestAppContext,
) {
    octarium_test_support::app::init_themed_app(cx);
    cx.update(|cx| {
        cx.bind_keys([gpui_kit::KeyBinding::new(
            "cmd-c",
            gpui_kit::base::input::Copy,
            None,
        )])
    });
    let source = "\x1b[2m时间\x1b[0m \x1b[31mERROR\x1b[0m 中文";
    let saved = Rc::new(RefCell::new(None));
    let capture = saved.clone();
    let (_, cx) = cx.add_window_view(move |window, cx| {
        let host = cx.new(|_| Host {
            content: Content::text(source),
        });
        *capture.borrow_mut() = Some(host.clone());
        Root::new(host, window, cx)
    });
    let host = saved.borrow_mut().take().unwrap();
    for terminal in [false, true] {
        host.update(cx, |host, cx| {
            host.content = if terminal {
                Content::terminal(source)
            } else {
                Content::text(source)
            };
            cx.notify();
        });
        draw(cx);
        let bounds = cx.update(|window, _| window.find("payload-view-text-area").bounds());
        let from = gpui_kit::point(bounds.left() + px(1.), bounds.top() + px(1.));
        let to = gpui_kit::point(bounds.right() - px(1.), bounds.bottom() - px(1.));
        cx.simulate_mouse_down(
            from,
            gpui_kit::MouseButton::Left,
            gpui_kit::Modifiers::default(),
        );
        cx.simulate_mouse_move(
            to,
            Some(gpui_kit::MouseButton::Left),
            gpui_kit::Modifiers::default(),
        );
        cx.simulate_mouse_up(
            to,
            gpui_kit::MouseButton::Left,
            gpui_kit::Modifiers::default(),
        );
        draw(cx);
        assert_eq!(
            cx.update(gpui_kit::base::TextSelection::selected_text),
            "时间 ERROR 中文"
        );
        cx.simulate_keystrokes("cmd-c");
        draw(cx);
        assert_eq!(
            cx.read(|cx| cx.read_from_clipboard().and_then(|item| item.text()))
                .as_deref(),
            Some("时间 ERROR 中文")
        );
        cx.simulate_keystrokes("cmd-a");
        draw(cx);
        cx.simulate_keystrokes("cmd-c");
        draw(cx);
        assert_eq!(
            cx.read(|cx| cx.read_from_clipboard().and_then(|item| item.text()))
                .as_deref(),
            Some(source)
        );
        host.read_with(cx, |host, _| assert_eq!(host.content.text.as_ref(), source));
    }
}
