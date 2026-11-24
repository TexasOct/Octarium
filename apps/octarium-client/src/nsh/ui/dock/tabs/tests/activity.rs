//! Headless production decorations and window-local read lifecycle.
use nsh_core::{Color, element::Root};
use octarium_api::ServiceId;
use octarium_domain::RuntimeState;
use octarium_ui_sessions::row::{RowRecord, SessionRow};

use super::*;
use crate::{nsh::ui::shell::menu::tests::MenuHarness, runtime::snapshot::NativeTab};

thread_local! {
    static INDICATORS: RefCell<std::collections::HashMap<String, Indicator>> = RefCell::new(Default::default());
}
fn row(name: &str) -> SessionRow {
    SessionRow::from_record(RowRecord {
        reading_namespace: 0,
        key: key(name),
        title: name.into(),
        state: RuntimeState::Running,
        revision: 1,
        generation: Some(1),
        incarnation: Some(1),
        transcript: Default::default(),
        composer: Default::default(),
        completion: Default::default(),
        agent: Default::default(),
        session_settings: Default::default(),
        subagents: Default::default(),
        stop: Default::default(),
        queue: Default::default(),
        recovery_status: String::new(),
        permissions: Vec::new(),
        permission_timeout: None,
        history_error: None,
    })
}
#[component]
fn ActivityFixture() -> impl IntoElement {
    use octarium_ui_surface::dock::tiling::Axis;
    let state = ViewState::fixture_unavailable();
    state.observe_tab_foreground();
    state.model.update(|model| {
        model.selected = Some(key("a").workspace);
        model.connected = true;
        model.status = crate::nsh::window::model::Status::Observing;
        model.service = Some(ServiceId {
            backend: key("a").workspace.backend,
            epoch: 1,
        });
        model.sessions = vec![row("a"), row("b")];
        for name in ["a", "b"] {
            model.session_tabs.insert(
                key(name),
                NativeTab {
                    settings_agent: None,
                    history_loading: false,
                    agent: Some(octarium_api::terminal_agents::TerminalAgentKind::Pi),
                    completion: None,
                    unread: false,
                    last_activity: None,
                },
            );
        }
    });
    let right = state.split_leaf(Axis::Horizontal).unwrap();
    let left = state.for_leaf(0);
    let other = state.for_leaf(right.0);
    left.selected.set(Some(key("a")));
    left.session_surface.set(true);
    other.selected.set(Some(key("b")));
    other.session_surface.set(true);
    left.activate();
    let activity = state.clone();
    effect(move || {
        let values = ["a", "b"]
            .into_iter()
            .map(|name| {
                (
                    name.to_owned(),
                    activity.tab_indicator(&key(name).workspace, &PaneItem::Session(key(name))),
                )
            })
            .collect();
        INDICATORS.with(|slot| *slot.borrow_mut() = values);
    });
    let finish = state.clone();
    let focus = other.clone();
    let close = state.clone();
    let reopen = state.clone();
    let offline = state.clone();
    let copy = signal_with(
        Rc::new(RefCell::new(I18n::new(
            octarium_domain::settings::locale::SupportedLocale::EnUs,
        ))),
        SignalEquals::Never,
    );
    let pane = Pane::new(&left);
    let layout = Layout::new(&left, &pane);
    view()
        .flex_col()
        .w(px(620.0))
        .child(tabs(left, layout, pane, copy.read_only()))
        .child(view().label("finish").on_press(move || {
            finish.model.update(|model| {
                for row in &mut model.sessions {
                    row.state = RuntimeState::Idle;
                    model.session_tabs.get_mut(&row.key).unwrap().completion =
                        Some(("work:1".into(), Outcome::Success));
                    model.session_tabs.get_mut(&row.key).unwrap().unread = true;
                }
            })
        }))
        .child(
            view()
                .label("focus right")
                .on_press(move || focus.activate()),
        )
        .child(view().label("close b").on_press(move || {
            close
                .closed_tabs
                .update(|tabs| tabs.push((key("b").workspace, PaneItem::Session(key("b")))))
        }))
        .child(
            view()
                .label("reopen b")
                .on_press(move || reopen.closed_tabs.update(|tabs| tabs.clear())),
        )
        .child(view().label("offline").on_press(move || {
            offline.model.update(|model| {
                model.connected = false;
                model.service = None;
            })
        }))
}
fn indicator(name: &str) -> Indicator {
    INDICATORS.with(|slot| slot.borrow()[name])
}
fn environment(focused: bool, reduced_motion: bool) -> nsh_core::element::Environment {
    let mut window = nsh_core::desktop::WindowState::default();
    window.focused = focused;
    window.visible = true;
    nsh_core::element::Environment {
        window: nsh_core::Size::new(nsh_core::Points(620.0), nsh_core::Points(400.0)),
        os: nsh_core::platform::Os::MacOs,
        idiom: nsh_core::platform::Idiom::Desktop,
        lifecycle: if focused {
            nsh_core::platform::Lifecycle::Active
        } else {
            nsh_core::platform::Lifecycle::Inactive
        },
        window_state: Some(window),
        reduce_motion: reduced_motion,
        ..Default::default()
    }
}
fn activity_harness() -> MenuHarness {
    let mut app = MenuHarness::new(&Root::new::<ActivityFixture>(|| ()), 620.0, 400.0);
    app.core.set_environment(environment(true, false));
    app.settle();
    app
}
#[test]
fn production_tab_keeps_equal_status_brand_and_title_gaps() {
    use nsh_core::{ApproxTextEngine, Core, MountItem, Points, Size, ViewKind};

    let mut core = Core::new(ApproxTextEngine, Size::new(Points(620.0), Points(400.0)));
    core.set_environment(environment(true, false));
    core.set_components(nsh_base::registry());
    core.mount_root(&Root::new::<ActivityFixture>(|| ()));
    let mut title = None;
    let mut parents = std::collections::HashMap::new();
    let mut tabs = std::collections::HashSet::new();
    let mut images = std::collections::HashSet::new();
    for _ in 0..24 {
        core.run_component_tasks();
        let Some(batch) = core.commit() else { continue };
        for item in batch.items {
            match item {
                MountItem::Text { id, text, .. } if text.text == "a" => title = Some(id),
                MountItem::Insert { parent, child, .. } => {
                    parents.insert(child, parent);
                }
                MountItem::ViewProps { id, props }
                    if props.accessibility.role == AccessibilityRole::Tab =>
                {
                    tabs.insert(id);
                }
                MountItem::Create {
                    id,
                    kind: ViewKind::Image | ViewKind::Canvas,
                } => {
                    images.insert(id);
                }
                _ => {}
            }
        }
    }
    let title_id = title.expect("production tab title");
    let mut tab = title_id;
    while !tabs.contains(&tab) {
        tab = parents[&tab];
    }
    let within = |id| {
        let mut current = id;
        while let Some(parent) = parents.get(&current) {
            if *parent == tab {
                return true;
            }
            current = *parent;
        }
        false
    };
    let brand_id = *images
        .iter()
        .find(|id| within(**id))
        .expect("official brand mark");
    let brand = core.measure(brand_id).unwrap();
    let title = core.measure(title_id).unwrap();
    let mut group_id = brand_id;
    loop {
        group_id = parents[&group_id];
        let group = core.measure(group_id).unwrap();
        if group.frame.size.width.0 > dimension::ICON + 0.5 {
            let status_to_brand = brand.page.x.0 - group.page.x.0 - dimension::TAB_STATUS_SLOT;
            let brand_to_title = title.page.x.0 - brand.page.x.0 - brand.frame.size.width.0;
            assert!(
                (status_to_brand - dimension::TAB_GAP).abs() <= 0.5,
                "status to brand: {status_to_brand}"
            );
            assert!(
                (brand_to_title - status_to_brand).abs() <= 0.5,
                "status/logo/title must use equal gaps: {status_to_brand} != {brand_to_title}"
            );
            break;
        }
        assert_ne!(
            group_id, tab,
            "status and brand have a shared decoration group"
        );
    }
}

#[test]
fn inactive_split_is_not_read_and_closing_reopening_cannot_replay_result() {
    let mut app = activity_harness();
    assert!(indicator("a").active && indicator("b").active);
    app.press("finish");
    assert_eq!(indicator("a").unread, None);
    assert_eq!(
        indicator("b").unread,
        Some(Outcome::Success),
        "visible inactive split is not read"
    );
    app.press("close b");
    app.press("reopen b");
    assert_eq!(
        indicator("b").unread,
        None,
        "backend unread=true cannot replay acknowledged result"
    );
}
#[test]
fn focus_reads_exact_active_pane_but_unavailable_content_does_not() {
    let mut app = activity_harness();
    app.press("finish");
    app.press("focus right");
    assert_eq!(indicator("b").unread, None);
    drop(app);
    let mut app = activity_harness();
    app.press("finish");
    app.press("offline");
    app.press("focus right");
    assert_eq!(indicator("b").unread, Some(Outcome::Success));
}

#[test]
fn background_completion_is_unread_until_the_window_regains_focus() {
    let mut app = activity_harness();
    app.core.set_environment(environment(false, false));
    app.settle();
    app.press("finish");
    assert_eq!(indicator("a").unread, Some(Outcome::Success));
    app.core.set_environment(environment(true, false));
    app.settle();
    assert_eq!(indicator("a").unread, None);
    assert_eq!(indicator("b").unread, Some(Outcome::Success));
}

#[component]
fn MarksFixture() -> impl IntoElement {
    let make = |terminal: bool, indicator: Indicator| {
        let key = key("marks");
        let agent = Some(octarium_api::terminal_agents::TerminalAgentKind::Pi);
        let row = signal(TabRow {
            item: if terminal {
                PaneItem::Terminal(7)
            } else {
                PaneItem::Session(key.clone())
            },
            scope: MenuScope {
                workspace: Some(key.workspace),
                request: 1,
                service: None,
            },
            presentation: resource::Presentation {
                title: String::new(),
                close_title: String::new(),
                accessibility: String::new(),
                mark: if terminal {
                    resource::Mark::Terminal(agent)
                } else {
                    resource::Mark::Session(agent)
                },
                dirty: false,
            },
            menu: if terminal {
                resource::Menu::Terminal(7)
            } else {
                resource::Menu::Session(None)
            },
            indicator,
        });
        marks::leading(row.read_only())
    };
    view()
        .flex_col()
        .items_start()
        .child(
            view()
                .label("native idle")
                .child(make(false, Indicator::default())),
        )
        .child(view().label("native active").child(make(
            false,
            Indicator {
                active: true,
                ..Default::default()
            },
        )))
        .child(view().label("native unread").child(make(
            false,
            Indicator {
                unread: Some(Outcome::Success),
                ..Default::default()
            },
        )))
        .child(
            view()
                .label("terminal idle")
                .child(make(true, Indicator::default())),
        )
        .child(view().label("terminal waiting").child(make(
            true,
            Indicator {
                waiting: true,
                ..Default::default()
            },
        )))
        .child(view().label("terminal unread").child(make(
            true,
            Indicator {
                unread: Some(Outcome::Error),
                ..Default::default()
            },
        )))
        .child(view().label("terminal active").child(make(
            true,
            Indicator {
                active: true,
                ..Default::default()
            },
        )))
        .child(view().label("native completed").child(make(
            false,
            Indicator {
                flash: true,
                unread: Some(Outcome::Success),
                ..Default::default()
            },
        )))
        .child(view().label("terminal completed").child(make(
            true,
            Indicator {
                flash: true,
                unread: Some(Outcome::Success),
                ..Default::default()
            },
        )))
}
fn animation_count(app: &MenuHarness, label: &str) -> usize {
    app.styles
        .iter()
        .filter(|(id, style)| {
            if style.animation.is_none() {
                return false;
            }
            let mut current = **id;
            while let Some(parent) = app.parents.get(&current) {
                if *parent == app.labels[label] {
                    return true;
                }
                current = *parent;
            }
            false
        })
        .count()
}
#[test]
fn reduce_motion_disables_activity_and_completion_animation_on_both_surfaces() {
    let mut app = MenuHarness::new(&Root::new::<MarksFixture>(|| ()), 400.0, 240.0);
    let labels = [
        "native active",
        "terminal active",
        "native completed",
        "terminal completed",
    ];
    for label in labels {
        assert!(animation_count(&app, label) > 0, "{label}");
    }
    app.core.set_environment(environment(true, true));
    app.settle();
    for label in labels {
        assert_eq!(animation_count(&app, label), 0, "{label}");
    }
}
#[test]
fn native_idle_has_no_dot_and_both_surfaces_preserve_authored_brand_fills() {
    let app = MenuHarness::new(&Root::new::<MarksFixture>(|| ()), 400.0, 200.0);
    let mut pi = vec![Color(0xf09082ff), Color(0x4d9abfff), Color(0xf1be58ff)];
    pi.sort_by_key(|color| color.0);
    for label in [
        "native idle",
        "native active",
        "native unread",
        "terminal unread",
    ] {
        assert_eq!(app.icon_fills(app.labels[label]), pi, "{label}");
    }
    let width = |label: &str| {
        app.core
            .measure(app.labels[label])
            .unwrap()
            .frame
            .size
            .width
            .0
    };
    // Wrapper views stretch, so measure the decoration's only direct child.
    let decoration = |label: &str| {
        *app.parents
            .iter()
            .find(|(_, parent)| **parent == app.labels[label])
            .unwrap()
            .0
    };
    let idle = app
        .core
        .measure(decoration("native idle"))
        .unwrap()
        .frame
        .size
        .width
        .0;
    let active = app
        .core
        .measure(decoration("native active"))
        .unwrap()
        .frame
        .size
        .width
        .0;
    assert!(
        (active - idle - dimension::TAB_STATUS_SLOT - dimension::TAB_MARK_GAP).abs() <= 1.0,
        "idle must not reserve the removed dot's slot: idle={idle}, active={active}, wrapper={}",
        width("native idle")
    );
    assert_eq!(
        app.image_count(app.labels["terminal unread"]),
        app.image_count(app.labels["native idle"]) + 1,
        "terminal glyph is additional to, not a replacement for, the agent mark"
    );
    let animated = |label: &str| animation_count(&app, label);
    assert_eq!(animated("native idle"), 0);
    assert!(animated("native active") > 0);
    assert_eq!(animated("native unread"), 0, "unread success stays solid");
    assert_eq!(animated("terminal unread"), 0, "unread error stays solid");
}

#[test]
fn terminal_hints_stay_on_the_terminal_glyph() {
    let app = MenuHarness::new(&Root::new::<MarksFixture>(|| ()), 400.0, 400.0);
    for label in [
        "terminal idle",
        "terminal waiting",
        "terminal active",
        "terminal unread",
        "terminal completed",
    ] {
        let root = app.labels[label];
        let within = |id: nsh_core::NodeId| {
            let mut node = id;
            while let Some(parent) = app.parents.get(&node) {
                if *parent == root {
                    return true;
                }
                node = *parent;
            }
            false
        };
        let mut icons: Vec<_> = app
            .images
            .iter()
            .filter(|id| within(**id))
            .map(|id| (*id, app.core.measure(*id).unwrap()))
            .collect();
        icons.sort_by(|a, b| a.1.page.x.0.total_cmp(&b.1.page.x.0));
        assert_eq!(icons.len(), 2, "{label}: terminal glyph followed by brand");
        let terminal = icons[0].0;
        let brand = icons[1].0;
        let active = matches!(label, "terminal active" | "terminal completed");
        assert_eq!(
            app.styles
                .get(&terminal)
                .is_some_and(|s| s.animation.is_some()),
            active,
            "{label}: activity pulses the terminal glyph itself"
        );
        assert!(
            app.styles.get(&brand).is_none_or(|s| s.animation.is_none()),
            "brand stays static"
        );
        let dots: Vec<_> = app
            .styles
            .iter()
            .filter(|(id, _)| within(**id))
            .filter(|(id, _)| {
                app.core.measure(**id).is_some_and(|bounds| {
                    bounds.frame.size.width.0 == dimension::TAB_STATUS_DOT
                        && bounds.frame.size.height.0 == dimension::TAB_STATUS_DOT
                })
            })
            .collect();
        if matches!(label, "terminal unread" | "terminal completed") {
            assert_eq!(dots.len(), 1, "{label}: one unread corner marker");
            let (dot, style) = dots[0];
            assert!(style.animation.is_none(), "unread result remains steady");
            let dot = app.core.measure(*dot).unwrap();
            let glyph = icons[0].1;
            assert!(
                (dot.page.x.0 + dot.frame.size.width.0 - glyph.page.x.0 - glyph.frame.size.width.0)
                    .abs()
                    <= 0.5
            );
            assert!(
                (dot.page.y.0 + dot.frame.size.height.0
                    - glyph.page.y.0
                    - glyph.frame.size.height.0)
                    .abs()
                    <= 0.5
            );
        } else {
            assert!(dots.is_empty(), "{label}: no idle/activity status dot");
        }
    }
}

#[test]
fn decoration_groups_keep_compact_gaps_and_contain_the_activity_halo() {
    let app = MenuHarness::new(&Root::new::<MarksFixture>(|| ()), 400.0, 240.0);
    for (label, expected_width) in [
        ("native idle", dimension::ICON),
        (
            "native active",
            dimension::TAB_STATUS_SLOT + dimension::TAB_MARK_GAP + dimension::ICON,
        ),
        (
            "native unread",
            dimension::TAB_STATUS_SLOT + dimension::TAB_MARK_GAP + dimension::ICON,
        ),
        (
            "native completed",
            dimension::TAB_STATUS_SLOT + dimension::TAB_MARK_GAP + dimension::ICON,
        ),
        (
            "terminal active",
            dimension::ICON * 2.0 + dimension::TAB_MARK_GAP,
        ),
        (
            "terminal completed",
            dimension::ICON * 2.0 + dimension::TAB_MARK_GAP,
        ),
    ] {
        let root = app.labels[label];
        let within = |id: nsh_core::NodeId| {
            let mut current = id;
            while let Some(parent) = app.parents.get(&current) {
                if *parent == root {
                    return true;
                }
                current = *parent;
            }
            false
        };
        let bounds = app.core.measure(root).unwrap();
        assert!(
            (bounds.frame.size.width.0 - expected_width).abs() <= 1.0,
            "{label}: expected {expected_width}, got {bounds:?}"
        );
        let center_y = bounds.page.y.0 + bounds.frame.size.height.0 / 2.0;
        let mut icons = app
            .images
            .iter()
            .filter(|id| within(**id))
            .map(|id| app.core.measure(*id).unwrap())
            .collect::<Vec<_>>();
        icons.sort_by(|a, b| a.page.x.0.total_cmp(&b.page.x.0));
        for icon in &icons {
            assert!(
                (icon.page.y.0 + icon.frame.size.height.0 / 2.0 - center_y).abs() <= 0.5,
                "{label}: icon is vertically off center: {icon:?}"
            );
        }
        let brand = icons.last().unwrap();
        assert!(
            (bounds.page.x.0 + bounds.frame.size.width.0
                - brand.page.x.0
                - brand.frame.size.width.0)
                .abs()
                <= 0.5,
            "{label}: no trailing mark gap"
        );
        if icons.len() == 2 {
            assert!(
                (brand.page.x.0
                    - icons[0].page.x.0
                    - icons[0].frame.size.width.0
                    - dimension::TAB_MARK_GAP)
                    .abs()
                    <= 0.5,
                "{label}: terminal-brand gap"
            );
        }
        if label == "native completed" {
            let halo = app
                .styles
                .iter()
                .filter(|(id, style)| within(**id) && style.animation.is_some())
                .map(|(id, _)| app.core.measure(*id).unwrap())
                .next()
                .unwrap();
            assert_eq!(halo.frame.size.width.0, dimension::TAB_STATUS_SLOT);
            assert!(
                halo.page.x.0 >= bounds.page.x.0,
                "halo must not invade the left inset"
            );
            assert!(
                (brand.page.x.0
                    - halo.page.x.0
                    - halo.frame.size.width.0
                    - dimension::TAB_MARK_GAP)
                    .abs()
                    <= 0.5,
                "halo must not invade the brand gap"
            );
        }
    }
}
