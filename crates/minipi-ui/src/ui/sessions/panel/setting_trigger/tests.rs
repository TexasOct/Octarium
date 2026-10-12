use super::setting_trigger;
use gpui_kit::base::actions::{Cancel, Confirm};
use gpui_kit::component::{Root, button::Button, popover::Popover};
use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{
    AppContext as _, Context, Entity, FocusHandle, InteractiveElement as _, IntoElement,
    ParentElement as _, Render, Role, Styled as _, TestAppContext, TestSupportExt as _,
    VisualTestContext, Window, div,
};
use std::{cell::RefCell, rc::Rc};

struct Probe {
    focus: FocusHandle,
    open: bool,
    confirms: usize,
    pointer_changes: usize,
    cancels: usize,
    propagated: usize,
}

impl Render for Probe {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let owner = cx.weak_entity();
        let pointer_owner = owner.clone();
        let cancel_owner = owner.clone();
        let control = Popover::new("probe-popover")
            .open(self.open)
            .overlay_closable(false)
            .trigger(
                Button::new("probe-button")
                    .label("Current value")
                    .accessibility_label("Choose setting"),
            )
            .on_open_change(move |open, _, cx| {
                pointer_owner
                    .update(cx, |p, cx| {
                        p.open = *open;
                        p.pointer_changes += 1;
                        cx.notify();
                    })
                    .unwrap();
            })
            .content(|_, _, _| div().child("Caller content"));
        let trigger = setting_trigger(
            "probe-focus",
            "Choose setting",
            self.open,
            &self.focus,
            control,
            move |_, cx| {
                owner
                    .update(cx, |p, cx| {
                        p.confirms += 1;
                        p.open = !p.open;
                        cx.notify();
                    })
                    .unwrap();
            },
        )
        .test_support()
        .capture_action(move |_: &Cancel, window, cx| {
            cancel_owner
                .update(cx, |p, cx| {
                    if p.open {
                        cx.stop_propagation();
                        p.open = false;
                        p.cancels += 1;
                        p.focus.focus(window, cx);
                        cx.notify();
                    }
                })
                .unwrap();
        });
        div()
            .size_full()
            .on_action(cx.listener(|p, _: &Confirm, _, _| p.propagated += 1))
            .child(trigger)
    }
}

fn setup(cx: &mut TestAppContext) -> (Entity<Probe>, &mut VisualTestContext) {
    crate::ui::test_support::app::init_themed_app(cx);
    let captured = Rc::new(RefCell::new(None));
    let capture = captured.clone();
    let (_, cx) = cx.add_window_view(move |window, cx| {
        let probe = cx.new(|cx| Probe {
            focus: cx.focus_handle(),
            open: false,
            confirms: 0,
            pointer_changes: 0,
            cancels: 0,
            propagated: 0,
        });
        *capture.borrow_mut() = Some(probe.clone());
        Root::new(probe, window, cx)
    });
    let probe = captured.borrow_mut().take().unwrap();
    paint(cx);
    (probe, cx)
}

fn paint(cx: &mut VisualTestContext) {
    cx.run_until_parked();
    cx.update(|window, cx| window.render_frame(cx));
    cx.update(|window, cx| window.render_frame(cx));
}

fn assert_semantics(cx: &mut VisualTestContext, expanded: bool) {
    cx.update(|window, _| {
        let trigger = window.find("probe-focus");
        assert_eq!(trigger.role(), Some(Role::Button));
        assert_eq!(trigger.label(), Some("Choose setting"));
        assert_eq!(trigger.expanded(), Some(expanded));
        assert!(trigger.bounds().size.width > gpui_kit::px(0.));
        assert_eq!(window.find("probe-button").label(), Some("Choose setting"));
    });
}

#[gpui_kit::test]
fn retained_focus_confirm_is_consumed_once_and_reports_expanded(cx: &mut TestAppContext) {
    let (probe, cx) = setup(cx);
    assert_semantics(cx, false);
    let focus = probe.read_with(cx, |p, _| p.focus.clone());
    for expanded in [true, false] {
        cx.update(|window, cx| focus.focus(window, cx));
        paint(cx);
        cx.dispatch_action(Confirm { secondary: false });
        paint(cx);
        assert_semantics(cx, expanded);
    }
    probe.read_with(cx, |p, _| {
        assert_eq!(p.confirms, 2);
        assert_eq!(p.pointer_changes, 0);
        assert_eq!(p.propagated, 0);
    });
    cx.update(|window, _| assert!(focus.is_focused(window)));
}

#[gpui_kit::test]
fn stock_pointer_trigger_and_caller_cancel_restore_retained_focus(cx: &mut TestAppContext) {
    let (probe, cx) = setup(cx);
    cx.update(|window, cx| window.click("probe-button", cx));
    paint(cx);
    assert_semantics(cx, true);
    cx.dispatch_action(Cancel);
    paint(cx);
    assert_semantics(cx, false);
    probe.read_with(cx, |p, _| {
        assert_eq!(p.pointer_changes, 1);
        assert_eq!(p.cancels, 1);
        assert_eq!(p.confirms, 0);
        assert_eq!(p.propagated, 0);
    });
    let focus = probe.read_with(cx, |p, _| p.focus.clone());
    cx.update(|window, _| assert!(focus.is_focused(window)));
    cx.dispatch_action(Confirm { secondary: false });
    paint(cx);
    assert_semantics(cx, true);
    probe.read_with(cx, |p, _| assert_eq!(p.confirms, 1));
}
