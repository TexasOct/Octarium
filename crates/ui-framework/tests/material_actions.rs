#[path = "support/close.rs"]
mod close_support;

use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};

use gpui_kit::{
    App, AppContext as _, Context, FocusHandle, Focusable, InteractiveElement as _, IntoElement,
    ParentElement as _, Render, SharedString, Styled as _, TestAppContext, TestSupportExt as _,
    Window,
    component::{IconName, dock::NodeId},
    div,
    test::TestWindowExt as _,
};
use octarium_ui_framework::{
    CloseRequest, CloseResolution, DockAction, DockActions, DockHost, PanelKey, PanelKind,
    PanelPresentation, PanelRegistration, PanelRegistry,
};

struct Page {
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
            .track_focus(&self.focus)
            .child("Retained page")
    }
}
impl gpui_kit::EventEmitter<gpui_kit::component::dock::PanelEvent> for Page {}
impl gpui_kit::component::dock::BasePanel for Page {
    fn panel_name(&self) -> &'static str {
        "FeaturePage"
    }
    fn dump(&self, _: &App) -> gpui_kit::component::dock::PanelState {
        gpui_kit::component::dock::PanelState {
            panel_name: "Sample".into(),
            children: Vec::new(),
            info: gpui_kit::component::dock::PanelInfo::Panel(serde_json::json!({
                "kind": "octarium.sample.v1", "id": "ordinary-page"
            })),
        }
    }
}
impl gpui_kit::component::dock::Panel for Page {
    fn dropdown_menu(
        &mut self,
        menu: gpui_kit::component::menu::PopupMenu,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> gpui_kit::component::menu::PopupMenu {
        menu.item(
            gpui_kit::component::menu::PopupMenuItem::new("Feature copy").on_click(|_, _, cx| {
                cx.write_to_clipboard(gpui_kit::ClipboardItem::new_string("feature source".into()));
            }),
        )
    }
}

struct Owner {
    host: DockHost,
    key: PanelKey,
    actions: DockActions,
    presentation: PanelPresentation,
    caption: SharedString,
    active: Vec<bool>,
    removed: usize,
    closed: Vec<CloseRequest>,
    resolution: CloseResolution,
    events: Vec<(&'static str, NodeId)>,
}
impl Owner {
    fn new(
        window: &mut Window,
        cx: &mut Context<Self>,
        title_calls: Arc<AtomicUsize>,
        open: bool,
    ) -> Self {
        let weak = cx.entity().downgrade();
        let actions = DockActions::new(
            Some(DockAction::new(
                "owned-primary",
                "Owned primary",
                IconName::Plus,
                {
                    let owner = weak.clone();
                    move |target, _, cx| {
                        owner
                            .update(cx, |owner, cx| {
                                owner.events.push(("original-owner:primary", target));
                                owner.caption = "Updated caption".into();
                                owner
                                    .actions
                                    .set_labels("Updated options", "Expand", "Restore");
                                owner.presentation.set_close_label("Fermer");
                                owner.host.refresh_presentation(cx);
                            })
                            .unwrap()
                    }
                },
            )),
            vec![DockAction::new(
                "owned-secondary",
                "Owned secondary",
                IconName::Plus,
                {
                    let owner = weak.clone();
                    move |target, _, cx| {
                        owner
                            .update(cx, |owner, _| {
                                owner.events.push(("original-owner:secondary", target))
                            })
                            .unwrap()
                    }
                },
            )],
        );
        let mut registry = PanelRegistry::default();
        let kind = PanelKind::new("octarium.sample.v1").unwrap();
        registry
            .register_kind(
                kind.clone(),
                "Sample",
                |scope, value| {
                    PanelKey::new(
                        scope,
                        PanelKind::new("octarium.sample.v1")?,
                        value["id"].as_str().ok_or("id")?,
                    )
                },
                |key| Ok(serde_json::json!({"kind":"octarium.sample.v1","id":key.id()})),
            )
            .unwrap();
        let key = PanelKey::new(registry.scope(), kind, "ordinary-page").unwrap();
        let mut host = DockHost::new("material-owner", registry, actions.clone(), window, cx);
        host.set_close_sink(
            Arc::new({
                let owner = weak.clone();
                move |request, window, cx| {
                    // Deliberately resolve immediately through the owning entity. This
                    // would panic/deadlock if a framework mutation lease/lock were held.
                    owner
                        .update(cx, |owner, cx| {
                            assert!(owner.host.resolve_close(
                                &request,
                                owner.resolution,
                                window,
                                cx
                            ));
                            owner.closed.push(request);
                        })
                        .unwrap();
                }
            }),
            cx,
        );
        let presentation = PanelPresentation::default()
            .with_title({
                let owner = weak.clone();
                move |cx| {
                    title_calls.fetch_add(1, Ordering::Relaxed);
                    owner.upgrade().unwrap().read(cx).caption.clone()
                }
            })
            .on_active({
                let owner = weak.clone();
                move |active, _, cx| {
                    owner
                        .update(cx, |owner, _| owner.active.push(active))
                        .unwrap();
                }
            })
            .on_removed({
                let owner = weak;
                move |_, cx| {
                    owner.update(cx, |owner, _| owner.removed += 1).unwrap();
                }
            });
        let page = cx.new(|cx| Page {
            focus: cx.focus_handle(),
        });
        let identity = host.registry().encode_key(&key).unwrap();
        if open {
            host.open(
                PanelRegistration::new(key.clone(), identity, page, presentation.clone(), cx),
                window,
                cx,
            )
            .unwrap();
        }
        Self {
            host,
            key,
            actions,
            presentation,
            caption: "Original caption".into(),
            active: vec![],
            removed: 0,
            closed: vec![],
            resolution: CloseResolution::Cancelled,
            events: vec![],
        }
    }
}
impl Render for Owner {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        self.host.mount_surface()
    }
}

#[gpui_kit::test]
fn material_actions_and_lifecycle_call_original_owner_outside_leases(cx: &mut TestAppContext) {
    cx.update(gpui_kit::init);
    let title_calls = Arc::new(AtomicUsize::new(0));
    let (owner, cx) =
        cx.add_window_view(|window, cx| Owner::new(window, cx, title_calls.clone(), true));
    cx.run_until_parked();
    cx.update(|window, cx| {
        window.render_frame(cx);
        assert!(title_calls.load(Ordering::Relaxed) > 0);
        assert_eq!(owner.read(cx).active, vec![true]);
        assert!(window.try_find("ordinary-page-body").is_some());
        let create = window.find("owned-primary");
        let options = window.find("framework-panel-menu");
        assert_eq!(
            create.bounds().size.height,
            window.rem_size() * 2.,
            "ordinary create command uses the compact Dock tier"
        );
        assert!(create.bounds().size.height >= options.bounds().size.height);
        assert_eq!(create.label(), Some("Owned primary"));
        assert_eq!(create.role(), Some(gpui_kit::Role::Button));
        window.click("owned-primary", cx);
    });
    cx.run_until_parked();
    cx.update(|window, cx| {
        window.render_frame(cx);
        let owner = owner.read(cx);
        assert_eq!(owner.events.len(), 1);
        assert_eq!(owner.events[0].0, "original-owner:primary");
        assert_eq!(owner.caption.as_ref(), "Updated caption");
        assert_eq!(
            window.find("framework-panel-menu").label(),
            Some("Updated options")
        );
        let content = owner.host.registry().get(&owner.key).unwrap();
        assert_eq!(
            window
                .find(("framework-tab-close", content.view().entity_id()))
                .label(),
            Some("Fermer")
        );
        window.click("framework-panel-menu", cx);
        assert_eq!(
            window.find("dock-command-owned-secondary").label(),
            Some("Owned secondary")
        );
        window.within("popup-menu").click(0usize, cx);
    });
    cx.run_until_parked();
    cx.update(|window, cx| {
        let data = owner.read(cx);
        assert_eq!(data.events.len(), 2);
        assert_eq!(data.events[1].0, "original-owner:secondary");
        assert_eq!(data.events[0].1, data.events[1].1);
        let panel = data
            .host
            .registry()
            .get(&data.key)
            .unwrap()
            .view()
            .entity_id();
        window.click("framework-panel-menu", cx);
        assert!(
            window.within("popup-menu").try_find(4usize).is_none(),
            "the group menu must not offer Close tab"
        );
        window.press("escape", cx);
        close_support::click(window, ("framework-tab-close", panel), cx);
    });
    cx.run_until_parked();
    cx.update(|window, cx| {
        window.render_frame(cx);
        assert_eq!(owner.read(cx).closed.len(), 1);
        assert_eq!(owner.read(cx).removed, 0);
        assert_eq!(owner.read(cx).active, vec![true]);
        assert!(window.try_find("ordinary-page-body").is_some());
        let button = owner.update(cx, |owner, _| {
            owner.resolution = CloseResolution::Accepted;
            (
                "framework-tab-close",
                owner
                    .host
                    .registry()
                    .get(&owner.key)
                    .unwrap()
                    .view()
                    .entity_id(),
            )
        });
        close_support::click(window, button, cx);
    });
    cx.run_until_parked();
    cx.update(|window, cx| {
        window.render_frame(cx);
        let owner = owner.read(cx);
        assert_eq!(owner.closed.len(), 2);
        assert_eq!(owner.closed[0].key(), Some(&owner.key));
        assert_eq!(owner.closed[1].key(), Some(&owner.key));
        assert!(!owner.closed[0].is_unavailable());
        assert_eq!(owner.removed, 1);
        assert_eq!(owner.active, vec![true, false]);
        assert!(owner.host.registry().get(&owner.key).is_none());
        assert!(window.try_find("ordinary-page-body").is_none());
        assert!(window.try_find("workspace-empty-state").is_some());
    });
}

#[gpui_kit::test]
fn feature_commands_stay_in_the_group_menu_unless_the_owner_opts_out(cx: &mut TestAppContext) {
    cx.update(gpui_kit::init);
    let (owner, cx) = cx
        .add_window_view(|window, cx| Owner::new(window, cx, Arc::new(AtomicUsize::new(0)), false));
    owner.update_in(cx, |owner, window, cx| {
        let page = cx.new(|cx| Page {
            focus: cx.focus_handle(),
        });
        owner
            .host
            .open(
                PanelRegistration::from_panel(owner.key.clone(), page),
                window,
                cx,
            )
            .unwrap();
    });
    cx.run_until_parked();
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.click("framework-panel-menu", cx);
        assert_eq!(
            window.within("popup-menu").find(1usize).label(),
            Some("Feature copy")
        );
        window.within("popup-menu").click(1usize, cx);
    });
    cx.run_until_parked();
    cx.update(|_, cx| {
        assert_eq!(
            cx.read_from_clipboard()
                .and_then(|item| item.text())
                .as_deref(),
            Some("feature source")
        )
    });
}

#[gpui_kit::test]
fn empty_center_actions_create_the_first_panel_and_return_after_close(cx: &mut TestAppContext) {
    cx.update(gpui_kit::init);
    let (owner, cx) = cx
        .add_window_view(|window, cx| Owner::new(window, cx, Arc::new(AtomicUsize::new(0)), false));
    cx.run_until_parked();
    for mode in [
        gpui_kit::component::ThemeMode::Light,
        gpui_kit::component::ThemeMode::Dark,
    ] {
        for width in [420., 1280.] {
            cx.simulate_resize(gpui_kit::size(gpui_kit::px(width), gpui_kit::px(700.)));
            cx.update(|window, cx| {
                gpui_kit::component::Theme::change(mode, None, cx);
                window.render_frame(cx);
                let card = window.find("workspace-empty-state").bounds();
                let action = window.find("workspace-empty-owned-primary").bounds();
                assert!(action.size.width <= gpui_kit::px(360.));
                assert!(action.left() >= card.left() && action.right() <= card.right());
                assert!(action.top() > card.top() && action.bottom() < card.bottom());
                assert!((action.center().x - card.center().x).abs() < gpui_kit::px(1.));
            });
        }
    }
    cx.update(|window, cx| {
        window.render_frame(cx);
        assert!(window.try_find("workspace-empty-state").is_some());
        window.click("workspace-empty-owned-primary", cx);
        window.click("workspace-empty-owned-secondary", cx);
    });
    cx.run_until_parked();
    owner.update_in(cx, |owner, window, cx| {
        assert_eq!(owner.events.len(), 2);
        let target = owner.events[0].1;
        assert_eq!(owner.events[1].1, target);
        assert!(owner.host.has_target(target, cx));
        let page = cx.new(|cx| Page {
            focus: cx.focus_handle(),
        });
        let identity = owner.host.registry().encode_key(&owner.key).unwrap();
        owner
            .host
            .open_at(
                PanelRegistration::new(
                    owner.key.clone(),
                    identity,
                    page,
                    owner.presentation.clone(),
                    cx,
                ),
                target,
                window,
                cx,
            )
            .unwrap();
        owner.resolution = CloseResolution::Accepted;
        cx.notify();
    });
    cx.run_until_parked();
    cx.update(|window, cx| {
        window.render_frame(cx);
        assert!(window.try_find("workspace-empty-state").is_none());
        assert!(window.try_find("ordinary-page-body").is_some());
        let panel = owner
            .read(cx)
            .host
            .registry()
            .get(&owner.read(cx).key)
            .unwrap()
            .view()
            .entity_id();
        close_support::click(window, ("framework-tab-close", panel), cx);
    });
    cx.run_until_parked();
    cx.update(|window, cx| {
        window.render_frame(cx);
        assert!(window.try_find("workspace-empty-state").is_some());
        assert!(window.try_find("ordinary-page-body").is_none());
    });
}
