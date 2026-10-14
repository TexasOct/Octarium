use std::{cell::RefCell, rc::Rc};

use gpui_kit::component::{
    Root,
    dock::{
        BasePanel, DockArea, DockLayout, Panel, PanelEvent, PanelInfo, PanelState, ToggleZoom,
        panel_handle,
    },
};
use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{
    App, AppContext as _, Context, Entity, EventEmitter, FocusHandle, Focusable,
    InteractiveElement as _, IntoElement, Render, Styled as _, TestAppContext, VisualTestContext,
    Window, div, px, size,
};

use crate::ui::app::AppView;

struct Probe {
    name: &'static str,
    focus: FocusHandle,
}

impl BasePanel for Probe {
    fn panel_name(&self) -> &'static str {
        self.name
    }

    fn dump(&self, _: &App) -> PanelState {
        PanelState::new(self.name)
    }
}

impl Panel for Probe {
    fn title(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        self.name
    }
}

impl EventEmitter<PanelEvent> for Probe {}

impl Focusable for Probe {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Render for Probe {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().size_full().track_focus(&self.focus)
    }
}

fn setup(cx: &mut TestAppContext) -> (Entity<DockArea>, &mut VisualTestContext) {
    crate::ui::test_support::app::init_themed_app(cx);
    gpui_kit::component::set_locale("en");
    let captured = Rc::new(RefCell::new(None));
    let capture = captured.clone();
    let (_, cx) = cx.add_window_view(move |window, cx| {
        // The dock's tab-bar session button needs an owning view, so the
        // fixture mounts a real AppView behind the isolated dock area.
        let view = cx.new(|cx| crate::ui::test_support::app::new_isolated_app(window, cx));
        let area = view.update(cx, |_, cx| super::dock_area(window, cx));
        let a = cx.new(|cx| Probe {
            name: "A",
            focus: cx.focus_handle(),
        });
        let b = cx.new(|cx| Probe {
            name: "B",
            focus: cx.focus_handle(),
        });
        area.update(cx, |area, cx| {
            area.set_center(
                DockLayout::tabs()
                    .panel_view(panel_handle(a), cx)
                    .panel_view(panel_handle(b), cx),
                window,
                cx,
            );
        });
        *capture.borrow_mut() = Some(area.clone());
        Root::new(area, window, cx)
    });
    cx.simulate_resize(size(px(800.), px(600.)));
    cx.run_until_parked();
    cx.update(|window, cx| window.render_frame(cx));
    let area = captured.borrow_mut().take().unwrap();
    (area, cx)
}

#[gpui_kit::test]
fn material_tabs_select_and_drag_through_the_live_dock(cx: &mut TestAppContext) {
    let (area, cx) = setup(cx);
    cx.update(|window, cx| window.within("tab-bar").click(1usize, cx));
    cx.run_until_parked();
    let state = cx.read(|cx| area.read(cx).dump(cx));
    assert_eq!(
        state.center.children[0].info,
        PanelInfo::Tabs { active_index: 1 }
    );

    let (from, to) = cx.update(|window, cx| {
        window.render_frame(cx);
        let bar = window.within("tab-bar");
        (
            bar.find(0usize).bounds().center(),
            bar.find("tab-bar-empty-space").bounds().center(),
        )
    });
    cx.update(|window, cx| window.drag(from, to, cx));
    cx.run_until_parked();
    let state = cx.read(|cx| area.read(cx).dump(cx));
    let names: Vec<_> = state.center.children[0]
        .children
        .iter()
        .map(|panel| panel.panel_name.as_str())
        .collect();
    assert_eq!(names, ["B", "A"]);
}

#[gpui_kit::test]
fn material_panel_maximizes_and_restores_through_the_skin(cx: &mut TestAppContext) {
    let (area, cx) = setup(cx);
    // A real tab click is what focuses the newly displayed panel, which is how
    // the stock skin's keybinding reaches its `ToggleZoom` handler.
    cx.update(|window, cx| window.within("tab-bar").click(1usize, cx));
    cx.run_until_parked();
    assert!(!cx.read(|cx| area.read(cx).is_zoomed()));

    cx.dispatch_action(ToggleZoom);
    cx.run_until_parked();
    assert!(
        cx.read(|cx| area.read(cx).is_zoomed()),
        "the skin's frame is what carries the ToggleZoom handler"
    );
    cx.update(|window, cx| {
        window.render_frame(cx);
        assert_eq!(window.find("zoom").label(), Some("Restore panel"));
        window.click("zoom", cx);
    });
    cx.run_until_parked();
    assert!(!cx.read(|cx| area.read(cx).is_zoomed()));
    cx.update(|window, cx| {
        window.render_frame(cx);
        assert!(window.try_find("zoom").is_none());
    });

    // The panel menu offers the same action. Its zoom entry is the first
    // labelled item, so a real menu click must zoom the group again.
    cx.update(|window, cx| {
        window.click("menu", cx);
    });
    cx.run_until_parked();
    cx.update(|window, cx| {
        window.render_frame(cx);
        let zoom_ix = {
            let menu = window.within("popup-menu");
            (0..3).find(|ix| {
                menu.find(*ix)
                    .label()
                    .is_some_and(|label| label == "Maximize panel")
            })
        };
        let Some(zoom_ix) = zoom_ix else {
            panic!("the panel menu exposes the localized zoom entry");
        };
        window.within("popup-menu").click(zoom_ix, cx);
    });
    cx.run_until_parked();
    assert!(
        cx.read(|cx| area.read(cx).is_zoomed()),
        "the panel menu's zoom entry must reach the tab group's ToggleZoom handler"
    );
}

#[gpui_kit::test]
fn session_tab_status_tracks_hidden_sessions_and_reduced_motion(cx: &mut TestAppContext) {
    use crate::domain::settings::locale::SupportedLocale;
    use crate::domain::workspace::WorkspaceTabKey;
    use crate::domain::{ConversationPhase, RuntimeState};
    use crate::i18n::{I18n, message::MessageId};
    use crate::ui::sessions::{panel::SessionPanel, resource::SessionResource};
    use crate::ui::workspace::dock::presentation::{CloseTarget, handle};
    use minipi_backend::app::{AppServices, StartupConfig};

    crate::ui::test_support::app::init_themed_app(cx);
    gpui_kit::component::set_locale("en");
    let directory = tempfile::tempdir().unwrap();
    let services = AppServices::from_config(StartupConfig {
        metadata_path: directory.path().join("metadata.json"),
        session_root_override: Some(directory.path().join("sessions")),
    });
    let captured = Rc::new(RefCell::new(None));
    let capture = captured.clone();
    let (_, cx) = cx.add_window_view(move |window, cx| {
        let owner = cx.new(|cx| AppView::test_with_services(window, cx, services));
        let area = owner.update(cx, |_, cx| super::dock_area(window, cx));
        let resources = ["background", "foreground"].map(|name| {
            cx.new(|_| SessionResource::new(crate::ui::test_support::pi::session_summary(name)))
        });
        let panels = resources.each_ref().map(|resource| {
            cx.new(|cx| {
                SessionPanel::new(
                    resource.read(cx).session_id().clone(),
                    resource.clone(),
                    window,
                    cx,
                )
            })
        });
        area.update(cx, |area, cx| {
            let mut tabs = DockLayout::tabs();
            for (panel, resource) in panels.into_iter().zip(&resources) {
                let target = CloseTarget::Resource(WorkspaceTabKey::session(
                    resource.read(cx).session_id().clone(),
                ));
                tabs = tabs.panel_view(handle(panel, owner.downgrade(), target), cx);
            }
            area.set_center(tabs.active_index(1), window, cx);
        });
        *capture.borrow_mut() = Some((owner, area.clone(), resources));
        Root::new(area, window, cx)
    });
    let (_owner, area, resources) = captured.borrow_mut().take().unwrap();
    let status_id = ("session-tab-status", resources[0].entity_id());
    cx.update(|_, cx| cx.set_reduce_motion(true));
    let mut i18n = I18n::new(SupportedLocale::EnUs);
    cx.simulate_resize(size(px(480.), px(600.)));
    for (runtime, phase, message) in [
        (RuntimeState::Dormant, ConversationPhase::Settled, None),
        (RuntimeState::Idle, ConversationPhase::Settled, None),
        (
            RuntimeState::Starting,
            ConversationPhase::Settled,
            Some(MessageId::SessionRuntimeStarting),
        ),
        (
            RuntimeState::Running,
            ConversationPhase::Settled,
            Some(MessageId::SessionRuntimeRunning),
        ),
        (
            RuntimeState::Idle,
            ConversationPhase::Queued,
            Some(MessageId::SessionPhaseQueued),
        ),
        (
            RuntimeState::Running,
            ConversationPhase::Streaming,
            Some(MessageId::SessionPhaseStreaming),
        ),
        (
            RuntimeState::WaitingForInput,
            ConversationPhase::WaitingForInput,
            Some(MessageId::SessionPhaseWaiting),
        ),
        (
            RuntimeState::Retrying,
            ConversationPhase::Retrying,
            Some(MessageId::SessionPhaseRetrying),
        ),
        (
            RuntimeState::Compacting,
            ConversationPhase::Compacting,
            Some(MessageId::SessionPhaseCompacting),
        ),
        (
            RuntimeState::Stopping,
            ConversationPhase::Streaming,
            Some(MessageId::SessionRuntimeStopping),
        ),
        (
            RuntimeState::Crashed {
                reason: "fixture failure".into(),
            },
            ConversationPhase::Streaming,
            Some(MessageId::SessionRuntimeCrashed),
        ),
        (
            RuntimeState::Idle,
            ConversationPhase::Failed,
            Some(MessageId::SessionPhaseFailed),
        ),
        (RuntimeState::Idle, ConversationPhase::Aborted, None),
    ] {
        resources[0].update(cx, |resource, cx| {
            resource.set_runtime_state(runtime);
            resource.conversation_mut().phase = phase;
            cx.notify();
        });
        for _ in 0..3 {
            cx.run_until_parked();
            cx.update(|window, cx| window.render_frame(cx));
        }
        cx.update(|window, _| {
            let mut bar_scope = window.within("tab-bar");
            let tab = bar_scope.within(0usize);
            if let Some(message) = message {
                let dot = tab.find(status_id);
                let label = i18n.tr(message, &[]);
                assert_eq!(dot.label(), Some(label.as_str()));
                assert!(dot.visible());
            } else {
                assert!(tab.try_find(status_id).is_none());
            }
        });
        assert!(!resources[0].read_with(cx, |resource, _| resource.mounts_conversation()));
        assert_eq!(
            cx.read(|cx| area.read(cx).dump(cx)).center.children[0].info,
            PanelInfo::Tabs { active_index: 1 }
        );
    }
    resources[0].update(cx, |resource, cx| {
        resource.set_runtime_state(RuntimeState::Running);
        resource.conversation_mut().phase = ConversationPhase::Settled;
        cx.notify();
    });
    cx.update(|_, cx| cx.set_reduce_motion(false));
    cx.update(|window, cx| window.render_frame(cx));
    assert!(cx.update(|window, cx| window.simulate_next_frame(cx)) > 0);
    cx.update(|_, cx| cx.set_reduce_motion(true));
    cx.update(|window, cx| window.render_frame(cx));
    cx.update(|window, cx| window.simulate_next_frame(cx));
    assert_eq!(cx.update(|window, cx| window.simulate_next_frame(cx)), 0);
    cx.update(|window, _| assert!(window.try_find(status_id).is_some()));
    cx.update(|_, cx| cx.set_reduce_motion(false));
    resources[0].update(cx, |resource, cx| {
        resource.set_runtime_state(RuntimeState::Idle);
        cx.notify();
    });
    cx.run_until_parked();
    cx.update(|window, cx| window.render_frame(cx));
    cx.update(|window, cx| window.simulate_next_frame(cx));
    assert_eq!(cx.update(|window, cx| window.simulate_next_frame(cx)), 0);
}
