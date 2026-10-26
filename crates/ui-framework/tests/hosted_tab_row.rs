//! One top band: the dock hands the center root group's tab row to the host.
//!
//! The shell draws that row inside the window's chrome card, so the assertions
//! here are about ownership of the row rather than of its pixels: the group
//! stops painting one copy, the retained strip paints the other, and the two
//! are the same row — same tabs, same order, same behaviour, because both
//! render from the group's own context.
use std::sync::{Arc, Mutex};

use gpui_kit::{
    App, AppContext as _, Context, FocusHandle, Focusable, InteractiveElement as _, IntoElement,
    ParentElement as _, Render, Styled as _, TestAppContext, TestSupportExt as _, Window,
    component::{IconName, StyledExt as _, dock::NodeId},
    div,
    test::TestWindowExt as _,
};
use minipi_ui_framework::{
    DockAction, DockActions, DockHost, DockTabStrip, PanelKey, PanelKind, PanelPresentation,
    PanelRegistration, PanelRegistry,
};
use serde_json::json;

struct Page {
    label: &'static str,
    focus: FocusHandle,
}
impl Focusable for Page {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}
impl Render for Page {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .id("ordinary-page-body")
            .test_support()
            .size_full()
            .child(self.label)
    }
}

struct Owner {
    host: DockHost,
    strip: gpui_kit::Entity<DockTabStrip>,
    active: Arc<Mutex<Vec<(&'static str, bool)>>>,
}
impl Render for Owner {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .size_full()
            .v_flex()
            .child(div().h(gpui_kit::px(42.)).child(self.strip.clone()))
            .child(div().flex_1().min_h_0().child(self.host.mount()))
    }
}

fn registration(
    host: &DockHost,
    label: &'static str,
    page: gpui_kit::Entity<Page>,
    active: &Arc<Mutex<Vec<(&'static str, bool)>>>,
    cx: &mut App,
) -> (PanelKey, PanelRegistration) {
    let key = PanelKey::new(
        host.registry().scope(),
        PanelKind::new("minipi.sample.v1").unwrap(),
        label,
    )
    .unwrap();
    let log = active.clone();
    let presentation = PanelPresentation::default()
        .with_title(move |_| label.into())
        .on_active(move |is_active, _, _| log.lock().unwrap().push((label, is_active)));
    let identity = host.registry().encode_key(&key).unwrap();
    let registration = PanelRegistration::new(key.clone(), identity, page, presentation, cx);
    (key, registration)
}

fn harness(cx: &mut TestAppContext) -> (gpui_kit::Entity<Owner>, &mut gpui_kit::VisualTestContext) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        cx.set_reduce_motion(true);
    });
    cx.add_window_view(|window, cx| {
        let mut registry = PanelRegistry::default();
        registry
            .register_kind(
                PanelKind::new("minipi.sample.v1").unwrap(),
                "Sample",
                |scope, value| {
                    PanelKey::new(
                        scope,
                        PanelKind::new("minipi.sample.v1")?,
                        value["id"].as_str().ok_or("id")?,
                    )
                },
                |key| Ok(json!({"kind":"minipi.sample.v1","id":key.id()})),
            )
            .unwrap();
        let actions = DockActions::new(
            Some(DockAction::new(
                "new-sample",
                "New sample",
                IconName::Plus,
                |_: NodeId, _, _| {},
            )),
            Vec::new(),
        );
        let mut host = DockHost::new("hosted-row", registry, actions, window, cx);
        let strip = host.tab_strip(cx);
        let active = Arc::new(Mutex::new(Vec::new()));
        for label in ["alpha", "beta"] {
            let page = cx.new(|cx| Page {
                label,
                focus: cx.focus_handle(),
            });
            let (_, registration) = registration(&host, label, page, &active, cx);
            host.open(registration, window, cx).unwrap();
        }
        Owner {
            host,
            strip,
            active,
        }
    })
}

#[gpui_kit::test]
fn the_hosted_row_replaces_the_docks_own_copy_of_that_one_row(cx: &mut TestAppContext) {
    let (owner, cx) = harness(cx);
    cx.run_until_parked();
    cx.update(|window, cx| window.render_frame(cx));
    cx.update(|window, _| {
        // The dock paints no row for the hosted group — no first tab inside the
        // dock area — while the strip carries it.
        assert!(
            window.within("dock-area").try_find(0usize).is_none(),
            "the dock must not paint the hosted row"
        );
        window.within("dock-tab-strip").find(0usize);
        let band = window.find("framework-tab-band").bounds();
        let last = window.within("dock-tab-strip").find(1usize).bounds();
        let create = window.find("new-sample").bounds();
        let menu = window.find("framework-panel-menu").bounds();
        assert_eq!(create.left() - last.right(), minipi_ui_theme::spacing::XS);
        assert_eq!(
            menu.right(),
            band.right(),
            "hosted strip owns no extra inset"
        );
        let strip = window.find("dock-tab-strip").bounds();
        let group = window.find("tab-panel").bounds();
        assert!(
            strip.bottom() <= group.top(),
            "the strip's band sits above the dock's content: {strip:?} {group:?}"
        );
    });
    // The row is retained: the same strip entity serves every frame, so tab
    // identity, drag state and focus survive layout changes around it.
    let identity = owner.read_with(cx, |owner, _| owner.strip.entity_id());
    cx.update(|window, cx| window.render_frame(cx));
    assert_eq!(
        owner.read_with(cx, |owner, _| owner.strip.entity_id()),
        identity
    );
}

#[gpui_kit::test]
fn clicking_a_strip_tab_selects_through_the_groups_own_callbacks(cx: &mut TestAppContext) {
    let (owner, cx) = harness(cx);
    cx.run_until_parked();
    owner.update(cx, |owner, _| owner.active.lock().unwrap().clear());
    cx.update(|window, cx| window.render_frame(cx));
    cx.update(|window, cx| window.within("dock-tab-strip").click(0usize, cx));
    cx.run_until_parked();
    cx.update(|window, cx| window.render_frame(cx));
    owner.read_with(cx, |owner, _| {
        let log = owner.active.lock().unwrap();
        assert!(
            log.contains(&("alpha", true)),
            "the strip selects through the group: {log:?}"
        );
        // Precision: beta was displayed before the click, so the group told it
        // it is no longer the displayed tab.
        assert!(log.contains(&("beta", false)), "{log:?}");
    });
}

#[gpui_kit::test]
fn hosted_chrome_uses_the_same_rem_control_tier(cx: &mut TestAppContext) {
    let (_, cx) = harness(cx);
    cx.run_until_parked();
    for rem in [14., 16., 20.] {
        for width in [640., 1200.] {
            cx.simulate_resize(gpui_kit::size(gpui_kit::px(width), gpui_kit::px(800.)));
            cx.update(|window, cx| {
                gpui_kit::component::Theme::update(cx, |theme| theme.font_size = gpui_kit::px(rem));
                window.set_rem_size(gpui_kit::px(rem));
                window.render_frame(cx);
                window.render_frame(cx);
                let strip = window.find("dock-tab-strip").bounds();
                let band = window.find("framework-tab-band").bounds();
                let tab = window.within("dock-tab-strip").find(0usize).bounds();
                let action = window.find("new-sample").bounds();
                assert_eq!(strip.size.height, gpui_kit::px(rem * 2.));
                assert_eq!(band.top(), strip.top());
                assert_eq!(band.bottom(), strip.bottom());
                assert_eq!(tab.size.height, gpui_kit::px(rem * 1.75));
                assert!(tab.size.height < strip.size.height);
                assert!((tab.center().y - strip.center().y).abs() <= gpui_kit::px(0.5));
                assert!(action.top() >= tab.top() && action.bottom() <= tab.bottom());
            });
        }
    }
}
