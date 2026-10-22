//! TestPlatform roots prove callback routing, not native chrome/compositor behavior.
use gpui_kit::base::Root;
use gpui_kit::component::{
    StyledExt as _, WindowExt as _,
    button::Button,
    menu::{DropdownMenu as _, PopupMenuItem},
};
use gpui_kit::test::{TestAppContextExt as _, TestWindowExt as _};
use gpui_kit::{
    AnyWindowHandle, AppContext as _, Context, Entity, FocusHandle, InteractiveElement as _,
    IntoElement, ParentElement as _, Render, Styled as _, TestAppContext, TestSupportExt as _,
    VisualTestContext, WeakEntity, Window, WindowOptions, div,
};
use minipi_ui_framework::{CloseResolution, WindowCloseRequest, WindowHost, WindowSpec};
use std::{cell::RefCell, rc::Rc, time::Duration};

struct Page {
    host: WindowHost,
    focus: FocusHandle,
    requests: Vec<WindowCloseRequest>,
    callbacks: Vec<AnyWindowHandle>,
    decisions: Vec<&'static str>,
    retained_draft: String,
}
impl Page {
    fn admit(&mut self, request: WindowCloseRequest, window: &mut Window, cx: &mut Context<Self>) {
        self.requests.push(request.clone());
        self.callbacks.push(window.window_handle());
        let ok_owner = cx.weak_entity();
        let cancel_owner = ok_owner.clone();
        let ok = request.clone();
        window.open_alert_dialog(cx, move |dialog, _, _| {
            let ok_owner = ok_owner.clone();
            let cancel_owner = cancel_owner.clone();
            let ok = ok.clone();
            let cancel = request.clone();
            dialog
                .title("Owner close decision")
                .confirm()
                .on_ok(move |_, window, cx| {
                    ok_owner
                        .update(cx, |page, cx| {
                            page.callbacks.push(window.window_handle());
                            page.decisions.push("pending");
                            assert!(page.host.resolve_close(
                                &ok,
                                CloseResolution::Pending,
                                window,
                                cx
                            ));
                        })
                        .unwrap();
                    true
                })
                .on_cancel(move |_, window, cx| {
                    cancel_owner
                        .update(cx, |page, cx| {
                            page.callbacks.push(window.window_handle());
                            page.decisions.push("cancelled");
                            assert!(page.host.resolve_close(
                                &cancel,
                                CloseResolution::Cancelled,
                                window,
                                cx
                            ));
                        })
                        .unwrap();
                    true
                })
        });
    }
}
impl Render for Page {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let menu_owner = cx.weak_entity();
        div()
            .size_full()
            .v_flex()
            .track_focus(&self.focus)
            .child(
                Button::new("focus-content")
                    .label("Focus retained content")
                    .on_click(cx.listener(|page, _, window, cx| {
                        page.focus.focus(window, cx);
                        page.callbacks.push(window.window_handle());
                    })),
            )
            .child(
                Button::new("page-menu")
                    .label("Page menu")
                    .dropdown_menu(move |menu, _, _| {
                        let owner = menu_owner.clone();
                        menu.item(PopupMenuItem::new("Use supplied Window").on_click(
                            move |_, window, cx| {
                                owner
                                    .update(cx, |page, cx| {
                                        page.callbacks.push(window.window_handle());
                                        page.focus.focus(window, cx);
                                        cx.notify();
                                    })
                                    .unwrap();
                            },
                        ))
                    }),
            )
            .child(
                Button::new("settle-close")
                    .label("Owner cleanup settled")
                    .on_click(cx.listener(|page, _, window, cx| {
                        let request = page.requests.last().unwrap();
                        assert!(page.host.resolve_close(
                            request,
                            CloseResolution::Accepted,
                            window,
                            cx
                        ));
                        page.decisions.push("accepted");
                    })),
            )
            .child(
                div()
                    .id("retained-draft")
                    .test_support()
                    .child(self.retained_draft.clone()),
            )
    }
}
fn open(cx: &mut TestAppContext) -> (WindowHost, Entity<Page>, VisualTestContext) {
    let target: Rc<RefCell<Option<WeakEntity<Page>>>> = Rc::default();
    let owner = target.clone();
    let (host, page) = cx.update(|cx| {
        WindowHost::open(
            WindowSpec::new(WindowOptions::default()),
            Rc::new(move |request, window, cx| {
                owner
                    .borrow()
                    .as_ref()
                    .unwrap()
                    .update(cx, |page, cx| page.admit(request, window, cx))
                    .unwrap();
            }),
            cx,
            |host, _, cx| {
                let page = cx.new(|cx| Page {
                    host: host.clone(),
                    focus: cx.focus_handle(),
                    requests: Vec::new(),
                    callbacks: Vec::new(),
                    decisions: Vec::new(),
                    retained_draft: "draft\t原文\n".into(),
                });
                *target.borrow_mut() = Some(page.downgrade());
                page
            },
        )
        .unwrap()
    });
    let mut visual = VisualTestContext::from_window(host.window(), cx);
    visual.simulate_resize(gpui_kit::size(gpui_kit::px(900.), gpui_kit::px(700.)));
    visual.update(|window, cx| window.render_frame(cx));
    (host, page, visual)
}
fn init(cx: &mut TestAppContext) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        minipi_ui::theme::register_themes(cx);
        cx.set_reduce_motion(true);
    });
}

#[gpui_kit::test]
async fn two_roots_keep_focus_overlays_and_supplied_window_callbacks_local(
    cx: &mut TestAppContext,
) {
    init(cx);
    let (first, page1, mut one) = open(cx);
    let (second, page2, mut two) = open(cx);
    one.update(|window, cx| {
        assert_eq!(Root::read(window, cx).view().entity_id(), page1.entity_id());
        window.click("focus-content", cx);
        assert!(page1.read(cx).focus.is_focused(window));
    });
    two.update(|window, cx| {
        window.click("focus-content", cx);
        assert!(page2.read(cx).focus.is_focused(window));
        assert!(!page1.read(cx).focus.is_focused(window));
    });
    one.update(|window, cx| {
        window.click("page-menu", cx);
        assert_eq!(
            window.within("popup-menu").find(0usize).label(),
            Some("Use supplied Window")
        );
    });
    two.update(|window, _| assert!(window.try_find("popup-menu").is_none()));
    one.update(|window, cx| window.within("popup-menu").click(0usize, cx));
    assert!(!one.simulate_close());
    one.update(|window, cx| {
        window.render_frame(cx);
        assert!(window.find("cancel").visible());
        assert!(window.find("ok").visible());
    });
    two.update(|window, cx| {
        window.render_frame(cx);
        assert!(!window.has_active_dialog(cx));
        assert!(window.try_find("cancel").is_none());
        assert!(page2.read(cx).requests.is_empty());
    });
    assert!(!one.simulate_close());
    one.update(|window, cx| {
        assert_eq!(page1.read(cx).requests.len(), 1);
        window.click("cancel", cx);
    });
    cx.wait_for(first.window(), Duration::from_secs(1), |window, cx| {
        !window.has_active_dialog(cx)
    })
    .await;
    one.update(|window, cx| {
        assert!(!first.is_closing());
        assert_eq!(page1.read(cx).decisions, ["cancelled"]);
        assert_eq!(page1.read(cx).retained_draft, "draft\t原文\n");
        assert!(
            page1
                .read(cx)
                .callbacks
                .iter()
                .all(|window| *window == first.window())
        );
        assert!(
            page2
                .read(cx)
                .callbacks
                .iter()
                .all(|window| *window == second.window())
        );
        window.click("focus-content", cx);
        assert!(page1.read(cx).focus.is_focused(window));
    });
}

#[gpui_kit::test]
async fn pending_owner_cleanup_retains_root_until_accepted_and_rejects_old_request(
    cx: &mut TestAppContext,
) {
    init(cx);
    let (host, page, mut visual) = open(cx);
    assert!(!visual.simulate_close());
    visual.update(|window, cx| {
        window.render_frame(cx);
        window.click("cancel", cx);
    });
    cx.wait_for(host.window(), Duration::from_secs(1), |window, cx| {
        !window.has_active_dialog(cx)
    })
    .await;
    let old = cx.update(|cx| page.read(cx).requests[0].clone());
    assert!(!visual.simulate_close());
    visual.update(|window, cx| {
        assert!(!host.resolve_close(&old, CloseResolution::Accepted, window, cx));
        window.render_frame(cx);
        window.click("ok", cx);
    });
    cx.wait_for(host.window(), Duration::from_secs(1), |window, cx| {
        !window.has_active_dialog(cx)
    })
    .await;
    visual.update(|window, cx| {
        assert!(host.is_closing());
        assert_eq!(page.read(cx).requests.len(), 2);
        assert_eq!(page.read(cx).decisions, ["cancelled", "pending"]);
        assert_eq!(Root::read(window, cx).view().entity_id(), page.entity_id());
        window.render_frame(cx);
        assert!(window.find("retained-draft").visible());
    });
    assert!(!visual.simulate_close());
    visual.update(|window, cx| window.click("settle-close", cx));
    cx.update(|cx| {
        assert!(!cx.windows().contains(&host.window()));
        assert_eq!(
            page.read(cx).decisions,
            ["cancelled", "pending", "accepted"]
        );
    });
}

#[gpui_kit::test]
fn foreign_window_replaced_root_and_refused_requests_are_fenced(cx: &mut TestAppContext) {
    init(cx);
    let (first, page1, mut one) = open(cx);
    let (second, page2, mut two) = open(cx);
    assert!(!one.simulate_close());
    let request = cx.update(|cx| page1.read(cx).requests[0].clone());
    two.update(|window, cx| {
        assert!(!first.request_close(window, cx));
        assert!(!first.resolve_close(&request, CloseResolution::Accepted, window, cx));
        assert!(!second.resolve_close(&request, CloseResolution::Accepted, window, cx));
    });
    one.update(|window, cx| {
        assert!(first.resolve_close(&request, CloseResolution::Refused, window, cx));
        assert!(!first.is_closing());
        assert!(!first.resolve_close(&request, CloseResolution::Accepted, window, cx));
        window.close_all_dialogs(cx);
    });
    assert!(!one.simulate_close());
    let current = cx.update(|cx| page1.read(cx).requests[1].clone());
    one.update(|window, cx| {
        window.replace_root(cx, |window, cx| Root::new(page2.clone(), window, cx));
        assert!(!first.resolve_close(&current, CloseResolution::Accepted, window, cx));
        assert!(!first.request_close(window, cx));
        assert_eq!(Root::read(window, cx).view().entity_id(), page2.entity_id());
    });
    cx.update(|cx| assert!(cx.windows().contains(&first.window())));
}
