//! One top band: the dock hands the center root group's tab row to the host.
//!
//! The shell draws that row inside the window's chrome card, so the assertions
//! here are about ownership of the row rather than of its pixels: the group
//! stops painting one copy, the retained strip paints the other, and the two
//! are the same row — same tabs, same order, same behaviour, because both
//! render from the group's own context.
use std::{
    cell::RefCell,
    rc::Rc,
    sync::{Arc, Mutex},
};

use gpui_kit::{
    App, AppContext as _, Context, FocusHandle, Focusable, InteractiveElement as _, IntoElement,
    ParentElement as _, Render, Styled as _, TestAppContext, TestSupportExt as _, Window,
    component::{IconName, StyledExt as _, dock::NodeId},
    div,
    test::TestWindowExt as _,
};
use octarium_ui_framework::{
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
            .track_focus(&self.focus)
            .size_full()
            .child(self.label)
    }
}

struct Owner {
    host: DockHost,
    strip: gpui_kit::Entity<DockTabStrip>,
    active: Arc<Mutex<Vec<(&'static str, bool)>>>,
    pages: Vec<gpui_kit::Entity<Page>>,
    keys: Vec<PanelKey>,
    closes: Arc<Mutex<usize>>,
}
impl Render for Owner {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .size_full()
            .v_flex()
            .child(
                div()
                    .h(octarium_component::pane_tabs::PANE_CONTROL_HEIGHT)
                    .child(self.strip.clone()),
            )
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
        PanelKind::new("octarium.sample.v1").unwrap(),
        label,
    )
    .unwrap();
    let log = active.clone();
    let title_page = page.clone();
    let presentation = PanelPresentation::default()
        .with_title(move |cx| title_page.read(cx).label.into())
        .on_active(move |is_active, _, _| log.lock().unwrap().push((label, is_active)));
    let identity = host.registry().encode_key(&key).unwrap();
    let registration = PanelRegistration::new(key.clone(), identity, page, presentation, cx);
    (key, registration)
}

fn harness(cx: &mut TestAppContext) -> (gpui_kit::Entity<Owner>, &mut gpui_kit::VisualTestContext) {
    harness_with_close(cx, true)
}

fn harness_with_close(
    cx: &mut TestAppContext,
    closable: bool,
) -> (gpui_kit::Entity<Owner>, &mut gpui_kit::VisualTestContext) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        cx.set_reduce_motion(true);
    });
    let saved = Rc::new(RefCell::new(None));
    let captured = saved.clone();
    let (_, cx) = cx.add_window_view(move |window, cx| {
        let owner = cx.new(|cx| {
            let mut registry = PanelRegistry::default();
            registry
                .register_kind(
                    PanelKind::new("octarium.sample.v1").unwrap(),
                    "Sample",
                    |scope, value| {
                        PanelKey::new(
                            scope,
                            PanelKind::new("octarium.sample.v1")?,
                            value["id"].as_str().ok_or("id")?,
                        )
                    },
                    |key| Ok(json!({"kind":"octarium.sample.v1","id":key.id()})),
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
            let closes = Arc::new(Mutex::new(0));
            let captured_closes = closes.clone();
            if closable {
                host.set_close_sink(
                    Arc::new(move |_, _, _| *captured_closes.lock().unwrap() += 1),
                    cx,
                );
            }
            let strip = host.tab_strip(cx);
            let active = Arc::new(Mutex::new(Vec::new()));
            let mut pages = Vec::new();
            let mut keys = Vec::new();
            for label in ["alpha", "beta"] {
                let page = cx.new(|cx| Page {
                    label,
                    focus: cx.focus_handle(),
                });
                pages.push(page.clone());
                let (key, registration) = registration(&host, label, page, &active, cx);
                host.open(registration, window, cx).unwrap();
                keys.push(key);
            }
            Owner {
                host,
                strip,
                active,
                pages,
                keys,
                closes,
            }
        });
        *captured.borrow_mut() = Some(owner.clone());
        gpui_kit::component::Root::new(owner, window, cx)
    });
    let owner = saved.borrow_mut().take().unwrap();
    (owner, cx)
}

#[gpui_kit::test]
fn close_overlay_does_not_add_width_to_short_or_truncated_titles(cx: &mut TestAppContext) {
    use gpui_kit::{px, size};
    let (owner, cx) = harness_with_close(cx, false);
    cx.simulate_resize(size(px(1200.), px(700.)));
    cx.run_until_parked();
    let ids = owner.read_with(cx, |owner, _| {
        [0, 1].map(|ix| {
            owner
                .host
                .registry()
                .get(&owner.keys[ix])
                .unwrap()
                .view()
                .entity_id()
        })
    });
    let mut without_close = Vec::new();
    for closable in [false, true] {
        if closable {
            owner.update(cx, |owner, cx| {
                let closes = owner.closes.clone();
                owner
                    .host
                    .set_close_sink(Arc::new(move |_, _, _| *closes.lock().unwrap() += 1), cx);
                owner.host.refresh_presentation(cx);
            });
        }
        let mut case = 0;
        for rem in [14., 16., 20.] {
            cx.update(|window, cx| {
                gpui_kit::component::Theme::update(cx, |theme| theme.font_size = px(rem));
                window.set_rem_size(px(rem));
            });
            for captions in [
                ["UI", "UI 重构"],
                [
                    "A deliberately long title 包含中文 that must truncate without a close reservation",
                    "README.md",
                ],
            ] {
                owner.update(cx, |owner, cx| {
                    for (page, label) in owner.pages.iter().zip(captions) {
                        page.update(cx, |page, cx| {
                            page.label = label;
                            cx.notify();
                        });
                    }
                    owner.host.refresh_presentation(cx);
                });
                cx.update(|window, cx| {
                    window.render_frame(cx);
                    window.hover("ordinary-page-body", cx);
                    window.render_frame(cx);
                    let widths = [0usize, 1usize]
                        .map(|ix| window.within("dock-tab-strip").find(ix).bounds().size.width);
                    if closable {
                        assert_eq!(
                            widths, without_close[case],
                            "close must add no width at rem={rem}, titles={captions:?}"
                        );
                        for (ix, id) in ids.into_iter().enumerate() {
                            let title = window.find(("framework-tab-title", id)).bounds();
                            let tab = window.within("dock-tab-strip").find(ix).bounds();
                            let close = window.find(("framework-tab-close", id));
                            let bounds = close.bounds();
                            assert!(!close.visible());
                            assert_eq!(
                                bounds.right(),
                                tab.right(),
                                "X reuses the trailing inset at the tab's right edge"
                            );
                            assert_eq!(bounds.size.width, px(rem * 1.25));
                            assert!(bounds.left() >= tab.left());
                            assert!(
                                (bounds.center().y - title.center().y).abs()
                                    <= px(1.) / window.scale_factor()
                            );
                        }
                    } else {
                        without_close.push(widths);
                        for id in ids {
                            assert!(window.try_find(("framework-tab-close", id)).is_none());
                        }
                    }
                });
                case += 1;
            }
        }
    }
}

#[gpui_kit::test]
fn long_tab_close_has_a_local_fade_on_hover_and_keyboard_focus(cx: &mut TestAppContext) {
    use gpui_kit::{linear_color_stop, linear_gradient, px, size};
    use octarium_component::pane_tabs::{PANE_CLOSE_FADE, PANE_CLOSE_WIDTH};
    use octarium_ui_theme::{AppearancePreference, MaterialTokens, ThemePreset};

    let (owner, cx) = harness(cx);
    cx.simulate_resize(size(px(1200.), px(700.)));
    cx.run_until_parked();
    owner.update(cx, |owner, cx| {
        for page in &owner.pages {
            page.update(cx, |page, cx| {
                page.label = "分析下当前的项目 A long title that must truncate without moving";
                cx.notify();
            });
        }
        owner.host.refresh_presentation(cx);
    });
    let (ids, page_focus) = owner.read_with(cx, |owner, cx| {
        (
            [0, 1].map(|ix| {
                owner
                    .host
                    .registry()
                    .get(&owner.keys[ix])
                    .unwrap()
                    .view()
                    .entity_id()
            }),
            owner.pages[1].read(cx).focus.clone(),
        )
    });
    for appearance in [AppearancePreference::Light, AppearancePreference::Dark] {
        for rem in [14., 16., 20.] {
            cx.update(|window, cx| {
                octarium_ui_theme::register_themes(cx);
                octarium_ui_theme::apply_theme(ThemePreset::default(), appearance, window, cx);
                gpui_kit::component::Theme::update(cx, |theme| theme.font_size = px(rem));
                window.set_rem_size(px(rem));
                page_focus.focus(window, cx);
                window.render_frame(cx);
                window.hover("ordinary-page-body", cx);
                window.render_frame(cx);

                let surface = MaterialTokens::raised(cx);
                let width = PANE_CLOSE_FADE + PANE_CLOSE_WIDTH;
                let mask = linear_gradient(
                    90.,
                    linear_color_stop(surface.alpha(0.), 0.),
                    linear_color_stop(surface, PANE_CLOSE_FADE.0 / width.0),
                );
                let masks = |window: &Window| {
                    window
                        .painted_quads()
                        .into_iter()
                        .filter(|quad| quad.background == mask)
                        .collect::<Vec<_>>()
                };
                assert!(masks(window).is_empty(), "no title mask at rest");
                let tabs =
                    [0usize, 1usize].map(|ix| window.within("dock-tab-strip").find(ix).bounds());
                for (ix, id) in ids.into_iter().enumerate() {
                    // Both the selected and unselected tab reveal just one local
                    // backing. It becomes opaque before the icon lane begins.
                    window.hover(ix, cx);
                    window.render_frame(cx);
                    let close = window.find(("framework-tab-close", id));
                    assert!(close.visible());
                    let bounds = close.bounds().scale(window.scale_factor());
                    let painted = masks(window);
                    assert_eq!(painted.len(), 1);
                    let mask_bounds = painted[0].bounds;
                    assert_eq!(mask_bounds.right(), bounds.right());
                    assert_eq!(mask_bounds.top(), bounds.top());
                    assert_eq!(mask_bounds.bottom(), bounds.bottom());
                    assert_eq!(
                        bounds.left() - mask_bounds.left(),
                        size(px(rem * 0.75), px(0.))
                            .scale(window.scale_factor())
                            .width,
                    );
                    assert!(mask_bounds.left() >= tabs[ix].scale(window.scale_factor()).left());
                    assert_eq!(
                        tabs,
                        [0usize, 1usize]
                            .map(|ix| window.within("dock-tab-strip").find(ix).bounds())
                    );

                    window.hover(("framework-tab-close", id), cx);
                    window.render_frame(cx);
                    assert_eq!(masks(window).len(), 1, "button hover must retain the mask");
                }
                window.hover("ordinary-page-body", cx);
                window.render_frame(cx);
                assert!(
                    masks(window).is_empty(),
                    "leaving restores the original ellipsis"
                );
                for _ in 0..12 {
                    window.press("tab", cx);
                    window.render_frame(cx);
                    if ids
                        .iter()
                        .any(|id| window.find(("framework-tab-close", *id)).focused() == Some(true))
                    {
                        break;
                    }
                }
                assert!(
                    ids.iter().any(|id| {
                        window.find(("framework-tab-close", *id)).focused() == Some(true)
                    }),
                    "close remains keyboard reachable"
                );
                assert_eq!(
                    masks(window).len(),
                    1,
                    "focus must reveal the mask without hover"
                );
            });
            cx.run_until_parked();
        }
    }
}

#[gpui_kit::test]
fn the_fade_is_title_area_not_an_expanded_close_target(cx: &mut TestAppContext) {
    use gpui_kit::{point, px, size};
    let (owner, cx) = harness(cx);
    cx.simulate_resize(size(px(1200.), px(700.)));
    cx.run_until_parked();
    let id = owner.read_with(cx, |owner, _| {
        owner.active.lock().unwrap().clear();
        owner
            .host
            .registry()
            .get(&owner.keys[0])
            .unwrap()
            .view()
            .entity_id()
    });
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.hover(0usize, cx);
        let tab = window.within("dock-tab-strip").find(0usize).bounds();
        let close = window.find(("framework-tab-close", id)).bounds();
        let fade_width =
            octarium_component::pane_tabs::PANE_CLOSE_FADE.to_pixels(window.rem_size());
        let offset = close.left() - tab.left() - fade_width / 2.;
        assert!(offset > px(0.));
        window.click_at(0usize, point(offset, tab.size.height / 2.), cx);
    });
    cx.run_until_parked();
    owner.read_with(cx, |owner, _| {
        assert_eq!(
            *owner.closes.lock().unwrap(),
            0,
            "fade must not close the tab"
        );
        assert!(owner.active.lock().unwrap().contains(&("alpha", true)));
    });
    cx.update(|window, cx| window.click(("framework-tab-close", id), cx));
    cx.run_until_parked();
    assert_eq!(
        owner.read_with(cx, |owner, _| *owner.closes.lock().unwrap()),
        1
    );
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
        assert_eq!(create.left() - last.right(), octarium_ui_theme::spacing::XS);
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
    cx.update(|window, cx| {
        let id = owner
            .read(cx)
            .host
            .registry()
            .get(&owner.read(cx).keys[0])
            .unwrap()
            .view()
            .entity_id();
        let tab = window.within("dock-tab-strip").find(0usize).bounds();
        let close = window.find(("framework-tab-close", id)).bounds();
        // The trailing text is now the close target. Select through the
        // uncovered leading portion, as a user would outside that overlay.
        assert!(close.left() > tab.left());
        window.click_at(
            0usize,
            gpui_kit::point((close.left() - tab.left()) / 2., tab.size.height / 2.),
            cx,
        );
    });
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
                assert_eq!(strip.size.height, gpui_kit::px(rem * 2.5));
                assert_eq!(band.top(), strip.top());
                assert_eq!(band.bottom(), strip.bottom());
                assert_eq!(tab.size.height, gpui_kit::px(rem * 2.));
                assert!(tab.size.height < strip.size.height);
                assert!((tab.center().y - strip.center().y).abs() <= gpui_kit::px(0.5));
                assert!(action.top() >= tab.top() && action.bottom() <= tab.bottom());
            });
        }
    }
}

#[gpui_kit::test]
fn tab_close_reveals_only_for_its_hover_or_keyboard_focus_without_reflow(cx: &mut TestAppContext) {
    let (owner, cx) = harness(cx);
    cx.simulate_resize(gpui_kit::size(gpui_kit::px(1200.), gpui_kit::px(700.)));
    cx.run_until_parked();
    let ids = owner.read_with(cx, |owner, _| {
        [0, 1].map(|ix| {
            owner
                .host
                .registry()
                .get(&owner.keys[ix])
                .unwrap()
                .view()
                .entity_id()
        })
    });
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.hover("ordinary-page-body", cx);
        window.render_frame(cx);
    });
    let original = cx.update(|window, _| {
        [
            window.within("dock-tab-strip").find(0usize).bounds(),
            window.within("dock-tab-strip").find(1usize).bounds(),
            window.find("new-sample").bounds(),
            window.find("tabs").bounds(),
        ]
    });
    let slots = cx.update(|window, _| {
        ids.map(|id| {
            let close = window.find(("framework-tab-close", id));
            assert!(!close.visible(), "close must not paint at rest");
            close.bounds()
        })
    });
    for selected in [0usize, 1usize] {
        cx.update(|window, cx| {
            window.hover(selected, cx);
            window.render_frame(cx);
            for (ix, id) in ids.into_iter().enumerate() {
                let close = window.find(("framework-tab-close", id));
                assert_eq!(
                    close.visible(),
                    ix == selected,
                    "hover must be isolated to one tab"
                );
                assert_eq!(close.bounds(), slots[ix]);
            }
            assert_eq!(
                [
                    window.within("dock-tab-strip").find(0usize).bounds(),
                    window.within("dock-tab-strip").find(1usize).bounds(),
                    window.find("new-sample").bounds(),
                    window.find("tabs").bounds(),
                ],
                original,
                "revealing X must not move or resize tabs, new or viewport"
            );
        });
    }
    let page_focus = owner.read_with(cx, |owner, cx| owner.pages[1].read(cx).focus.clone());
    cx.update(|window, cx| {
        window.hover("ordinary-page-body", cx);
        page_focus.focus(window, cx);
        window.render_frame(cx);
        for _ in 0..12 {
            if ids
                .iter()
                .any(|id| window.find(("framework-tab-close", *id)).focused() == Some(true))
            {
                break;
            }
            window.press("tab", cx);
            window.render_frame(cx);
        }
        let focused = ids
            .iter()
            .find(|id| window.find(("framework-tab-close", **id)).focused() == Some(true))
            .expect("close must remain keyboard reachable while quiet");
        assert!(window.find(("framework-tab-close", *focused)).visible());
        window.press("enter", cx);
    });
    cx.run_until_parked();
    assert_eq!(
        owner.read_with(cx, |owner, _| *owner.closes.lock().unwrap()),
        1,
        "keyboard activation must use the original close owner exactly once"
    );
}

#[gpui_kit::test]
fn keyboard_creation_targets_the_focused_split_group(cx: &mut TestAppContext) {
    use gpui_kit::component::{
        Placement,
        dock::{DockArea, DockPlacement},
    };
    let (owner, cx) = harness(cx);
    owner.update_in(cx, |owner, window, cx| {
        let area = owner.host.mount().downcast::<DockArea>().ok().unwrap();
        let first = owner
            .host
            .registry()
            .get(&owner.keys[0])
            .unwrap()
            .panel_id(cx);
        let origin = area
            .read(cx)
            .layout(DockPlacement::Center)
            .unwrap()
            .find_panel_node(first)
            .unwrap();
        area.update(cx, |area, cx| {
            area.split_at(origin, first, Placement::Right, window, cx);
        });
    });
    cx.run_until_parked();
    cx.update(|window, cx| window.render_frame(cx));
    let mut targets = Vec::new();
    for ix in 0..2 {
        owner.update_in(cx, |owner, window, cx| {
            owner.pages[ix].focus_handle(cx).focus(window, cx);
        });
        cx.update(|window, cx| window.render_frame(cx));
        owner.update_in(cx, |owner, window, cx| {
            let area = owner.host.mount().downcast::<DockArea>().ok().unwrap();
            let expected = area
                .read(cx)
                .layout(DockPlacement::Center)
                .unwrap()
                .find_panel_node(
                    owner
                        .host
                        .registry()
                        .get(&owner.keys[ix])
                        .unwrap()
                        .panel_id(cx),
                );
            let target = owner.host.creation_target(window, cx);
            assert_eq!(target, expected);
            targets.push(target);
        });
    }
    assert_ne!(
        targets[0], targets[1],
        "each split keeps its own insertion target"
    );
}
