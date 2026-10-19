//! Retained neutral Dock ownership. The supplied area keeps its renderer and callbacks.
use crate::registration::PanelRegistry;
use gpui_kit::component::dock::{BasePanelView, DockArea, DockAreaState};
use gpui_kit::{AnyView, App, Entity, Window};
pub use material::{MaterialCallbacks, MaterialIntent};
use minipi_domain::workspace::WorkspaceTabKey;
use std::sync::Arc;
pub mod material;
pub mod presentation;

pub struct WorkspaceDockHandle {
    area: Entity<DockArea>,
    registry: PanelRegistry,
}

impl WorkspaceDockHandle {
    /// UI identity preflight before host close admission. Movement does not
    /// revoke the original target; replacement/removal does.
    pub fn is_current_request(&self, request: &presentation::CloseRequest, cx: &App) -> bool {
        request.is_current_in(&self.area, cx)
            && match request.key.as_ref() {
                Some(key) => self
                    .registry
                    .get(key)
                    .is_some_and(|view| request.matches(view)),
                None => request.is_unavailable(),
            }
    }
    /// Configure unavailable views before the first restore. This constructor
    /// adopts the exact area without replacing any already mounted entities.
    pub fn from_area_with_placeholders(
        area: Entity<DockArea>,
        config: presentation::PlaceholderPresentation,
    ) -> Self {
        Self {
            area,
            registry: PanelRegistry::with_placeholder_presentation(config),
        }
    }

    /// Called only after host acceptance. Equal saved payloads are not identity.
    pub fn remove_accepted_unavailable(
        &mut self,
        request: &presentation::CloseRequest,
        window: &mut Window,
        cx: &mut App,
    ) -> bool {
        request.remove_unavailable_from(&self.area, window, cx)
    }
    pub fn new_with_close_targets<C: gpui_kit::AppContext>(
        callbacks: MaterialCallbacks,
        targets: presentation::MaterialCloseTargets,
        window: &mut Window,
        cx: &mut C,
    ) -> Self {
        Self::from_area(material::material_area_with_close_targets(
            callbacks, targets, window, cx,
        ))
    }
    pub fn new<C: gpui_kit::AppContext>(
        callbacks: MaterialCallbacks,
        window: &mut Window,
        cx: &mut C,
    ) -> Self {
        Self::from_area(material::material_area(callbacks, window, cx))
    }
    /// Adopts the exact area, retaining its existing renderer and callbacks.
    pub fn from_area(area: Entity<DockArea>) -> Self {
        Self {
            area,
            registry: PanelRegistry::default(),
        }
    }
    pub fn mount(&self) -> AnyView {
        self.area.clone().into()
    }
    pub fn capture(&self, cx: &App) -> DockAreaState {
        self.area.read(cx).dump(cx)
    }
    /// Select the registered live panel without inserting or restoring a slot.
    pub fn select(&self, key: &WorkspaceTabKey, window: &mut Window, cx: &mut App) -> bool {
        let Some(panel) = self.registry.get(key) else {
            return false;
        };
        let id = panel.panel_id(cx);
        if self.area.read(cx).panel(id).is_none() {
            return false;
        }
        self.area
            .update(cx, |area, cx| area.select_panel(id, window, cx));
        panel.focus_handle(cx).focus(window, cx);
        true
    }
    /// Current center terminal slots, with the original restore-selection flag.
    /// True means active at every enclosing tab level, not OS keyboard focus.
    /// Duplicate IDs retain the last depth-first occurrence, as in the original.
    pub fn terminal_slots(
        &self,
        cx: &App,
    ) -> std::collections::HashMap<minipi_domain::workspace::WorkspaceTerminalId, bool> {
        terminal_slots_from_state(&self.capture(cx))
    }
    /// Checks the current mounted center before opening a retained resource.
    /// Registry entries and previously captured snapshots are not live slots.
    pub fn contains_slot(&self, key: &WorkspaceTabKey, cx: &App) -> bool {
        use gpui_kit::component::dock::{DockPlacement, PanelInfo};
        use minipi_domain::workspace::{DecodedPanelPayload, decode_panel_payload};
        let area = self.area.read(cx);
        area.layout(DockPlacement::Center).is_some_and(|tree| {
            tree.panels().any(|id| {
                let Some(view) = area.panel(id) else { return false; };
                let state = view.dump(cx);
                let PanelInfo::Panel(value) = &state.info else { return false; };
                state.children.is_empty() && matches!(decode_panel_payload(value),
                    Ok(DecodedPanelPayload::Known(payload)) if payload.key() == *key && state.panel_name == payload.panel_name())
            })
        })
    }
    pub fn register(
        &mut self,
        key: WorkspaceTabKey,
        view: Arc<dyn BasePanelView>,
        window: &mut Window,
        cx: &mut App,
    ) -> Result<bool, String> {
        self.registry
            .register_in_live_layout(key, view, &self.area, window, cx)
    }

    /// Opens a new resource, or fills its existing saved slot without moving it.
    /// A vanished captured destination falls back to stock center insertion.
    pub fn insert(
        &mut self,
        key: WorkspaceTabKey,
        view: Arc<dyn BasePanelView>,
        target: Option<gpui_kit::component::dock::NodeId>,
        window: &mut Window,
        cx: &mut App,
    ) -> Result<bool, String> {
        use gpui_kit::component::dock::{DockPlacement, InsertTarget, PaneRef};
        let id = view.panel_id(cx);
        let remount = if let Some(retained) = self.registry.get(&key) {
            if retained.panel_id(cx) != id {
                return Err("registered workspace panel identity mismatch".into());
            }
            if self.area.read(cx).panel(id).is_some() {
                return Ok(false);
            }
            // A retained resource can be remounted after an explicit host-only
            // layout replacement. Reuse the original registered view.
            Some(retained.clone())
        } else {
            None
        };
        let previous = target.and_then(|target| {
            let tree = self.area.read(cx).layout(DockPlacement::Center)?;
            tree.node_ids()
                .into_iter()
                .find_map(|node| match tree.find_node(node)?.kind() {
                    PaneRef::Tabs { panels, active_ix } => {
                        Some((node, panels.get(active_ix).copied()))
                    }
                    _ => None,
                })
                .and_then(|(node, panel)| (node != target).then_some(panel).flatten())
        });
        if remount.is_none() && !self.register(key, view.clone(), window, cx)? {
            return Ok(false);
        }
        if self.area.read(cx).panel(id).is_some() {
            return Ok(true);
        }
        self.area.update(cx, |area, cx| {
            area.add_panel_view(
                remount.unwrap_or(view),
                DockPlacement::Center,
                None,
                window,
                cx,
            );
            if let Some(node) = target {
                area.move_panel(
                    id,
                    InsertTarget::Tabs {
                        node,
                        ix: None,
                        activate: true,
                    },
                    window,
                    cx,
                );
                if area
                    .layout(DockPlacement::Center)
                    .is_some_and(|tree| tree.find_panel_node(id) == Some(node))
                    && let Some(previous) = previous
                {
                    area.select_panel(previous, window, cx);
                }
            }
        });
        Ok(true)
    }

    /// After host canonical acceptance, remove the exact captured registration.
    /// Revalidates live area and registry identity after an asynchronous wait;
    /// movement preserves acceptance, replacement/removal invalidates it.
    pub fn remove_accepted_registered(
        &mut self,
        request: &presentation::CloseRequest,
        window: &mut Window,
        cx: &mut App,
    ) -> bool {
        let Some(key) = request.key.as_ref() else {
            return false;
        };
        if !self.is_current_request(request, cx)
            || !request.remove_registered_from(&self.area, window, cx)
        {
            return false;
        }
        self.registry.remove(key);
        true
    }

    /// Compatibility path for hosts that already retain the typed entity.
    pub fn remove_accepted_request<P: gpui_kit::component::dock::Panel>(
        &mut self,
        request: &presentation::CloseRequest,
        panel: Entity<P>,
        window: &mut Window,
        cx: &mut App,
    ) -> bool {
        let Some(key) = request.key.as_ref() else {
            return false;
        };
        if request.panel != panel.entity_id().into()
            || !self
                .registry
                .get(key)
                .is_some_and(|view| request.matches(view))
        {
            return false;
        }
        self.remove_accepted(key, panel, window, cx)
    }

    pub fn remove_accepted<P: gpui_kit::component::dock::Panel>(
        &mut self,
        key: &WorkspaceTabKey,
        panel: Entity<P>,
        window: &mut Window,
        cx: &mut App,
    ) -> bool {
        let id = panel.entity_id().into();
        if !self
            .registry
            .get(key)
            .is_some_and(|view| view.panel_id(cx) == id)
        {
            return false;
        }
        self.area
            .update(cx, |area, cx| area.remove_panel(panel, window, cx));
        self.registry.remove(key);
        true
    }
    pub fn rebuild(&self, window: &mut Window, cx: &mut App) -> Result<(), String> {
        let layout = self.registry.restore_live(&self.area, cx)?;
        self.area
            .update(cx, |area, cx| area.set_center(layout, window, cx));
        Ok(())
    }
    /// Initial saved restoration; use rebuild for mounted state.
    pub fn restore(
        &self,
        state: &DockAreaState,
        window: &mut Window,
        cx: &mut App,
    ) -> Result<(), String> {
        if state.version != Some(1)
            || state.left_dock.is_some()
            || state.right_dock.is_some()
            || state.bottom_dock.is_some()
        {
            return Err("unsupported workspace dock state".into());
        }
        let layout = self.registry.restore(&state.center, cx)?;
        self.area
            .update(cx, |area, cx| area.set_center(layout, window, cx));
        Ok(())
    }
}

fn terminal_slots_from_state(
    state: &DockAreaState,
) -> std::collections::HashMap<minipi_domain::workspace::WorkspaceTerminalId, bool> {
    use gpui_kit::component::dock::{PanelInfo, PanelState};
    use minipi_domain::workspace::{
        DecodedPanelPayload, TERMINAL_PANEL_NAME, WorkspacePanelPayload, WorkspaceTerminalId,
        decode_panel_payload,
    };
    use std::collections::HashMap;
    fn visit(node: &PanelState, active: bool, slots: &mut HashMap<WorkspaceTerminalId, bool>) {
        if let PanelInfo::Panel(payload) = &node.info {
            if node.panel_name == TERMINAL_PANEL_NAME
                && let Ok(DecodedPanelPayload::Known(WorkspacePanelPayload::Terminal(id))) =
                    decode_panel_payload(payload)
            {
                slots.insert(id, active);
            }
            return;
        }
        for (index, child) in node.children.iter().enumerate() {
            let selected = match node.info {
                PanelInfo::Tabs { active_index } => active_index == index,
                _ => true,
            };
            visit(child, active && selected, slots);
        }
    }
    let mut slots = HashMap::new();
    visit(&state.center, true, &mut slots);
    slots
}

#[cfg(test)]
mod tests {
    use super::WorkspaceDockHandle;
    use gpui_kit::{
        TestAppContext,
        component::dock::{DockArea, PanelInfo, PanelState},
    };

    struct ResourcePanel {
        state: PanelState,
        focus: gpui_kit::FocusHandle,
    }
    impl gpui_kit::EventEmitter<gpui_kit::component::dock::PanelEvent> for ResourcePanel {}
    impl gpui_kit::Focusable for ResourcePanel {
        fn focus_handle(&self, _: &gpui_kit::App) -> gpui_kit::FocusHandle {
            self.focus.clone()
        }
    }
    impl gpui_kit::component::dock::BasePanel for ResourcePanel {
        fn panel_name(&self) -> &'static str {
            "MiniPiSessionPanel"
        }
        fn dump(&self, _: &gpui_kit::App) -> PanelState {
            self.state.clone()
        }
    }
    impl gpui_kit::component::dock::Panel for ResourcePanel {
        fn title(
            &mut self,
            _: &mut gpui_kit::Window,
            _: &mut gpui_kit::Context<Self>,
        ) -> impl gpui_kit::IntoElement {
            "Resource"
        }
    }
    impl gpui_kit::Render for ResourcePanel {
        fn render(
            &mut self,
            _: &mut gpui_kit::Window,
            _: &mut gpui_kit::Context<Self>,
        ) -> impl gpui_kit::IntoElement {
            gpui_kit::Empty
        }
    }

    #[gpui_kit::test]
    fn terminal_slots_read_live_center_and_original_restore_flags(cx: &mut TestAppContext) {
        use gpui_kit::{
            component::dock::{DockPlacement, DockState},
            test::TestWindowExt as _,
        };
        use minipi_domain::workspace::{WorkspacePanelPayload, WorkspaceTerminalId};
        cx.update(gpui_kit::init);
        let (area, cx) = cx.add_window_view(|window, cx| {
            DockArea::new("terminal-slots", Some(1), window, cx)
                .with_renderer(gpui_kit::component::dock::DockSkin::new(cx))
        });
        let dock = WorkspaceDockHandle::from_area(area.clone());
        let ids: Vec<_> = ["a", "b", "c", "d"]
            .into_iter()
            .map(|id| WorkspaceTerminalId::parse(id).unwrap())
            .collect();
        let leaves: Vec<_> = ids
            .iter()
            .map(|id| {
                minipi_ui::panel::encode_panel_state(&WorkspacePanelPayload::Terminal(id.clone()))
            })
            .collect();
        let future = PanelState {
            panel_name: "FutureTerminal".into(),
            children: vec![],
            info: PanelInfo::Panel(
                serde_json::json!({"kind":"future-v99","id":"raw-中文","path":"future/raw"}),
            ),
        };
        let tabs = |children, active_index| PanelState {
            panel_name: "TabPanel".into(),
            children,
            info: PanelInfo::Tabs { active_index },
        };
        cx.update(|window, cx| {
            let mut state = dock.capture(cx);
            state.center = PanelState {
                panel_name: "StackPanel".into(),
                children: vec![
                    tabs(
                        vec![leaves[0].clone(), leaves[1].clone(), future.clone()],
                        1,
                    ),
                    tabs(vec![leaves[2].clone(), leaves[3].clone()], 0),
                ],
                info: PanelInfo::Stack {
                    sizes: vec![gpui_kit::px(300.), gpui_kit::px(400.)],
                    axis: 0,
                },
            };
            dock.restore(&state, window, cx).unwrap();
            window.render_frame(cx);
            let expected = std::collections::HashMap::from([
                (ids[0].clone(), false),
                (ids[1].clone(), true),
                (ids[2].clone(), true),
                (ids[3].clone(), false),
            ]);
            assert_eq!(dock.terminal_slots(cx), expected);
            let saved = dock.capture(cx);
            assert_eq!(saved.center.children[0].children[2], future);
            dock.restore(&saved, window, cx).unwrap();
            window.render_frame(cx);
            assert_eq!(dock.terminal_slots(cx), expected);
            assert_eq!(dock.capture(cx).center.children[0].children[2], future);
            let first = area
                .read(cx)
                .layout(DockPlacement::Center)
                .unwrap()
                .panels()
                .next()
                .unwrap();
            area.update(cx, |area, cx| area.select_panel(first, window, cx));
            assert_eq!(
                dock.terminal_slots(cx),
                std::collections::HashMap::from([
                    (ids[0].clone(), true),
                    (ids[1].clone(), false),
                    (ids[2].clone(), true),
                    (ids[3].clone(), false)
                ])
            );

            // The original readback accepts arbitrary captured wire states;
            // strict restore separately rejects duplicates and side layouts.
            let mut wire = saved;
            wire.center.children[1].children[1] = leaves[1].clone();
            wire.left_dock = Some(DockState::new(
                tabs(vec![leaves[3].clone()], 0),
                DockPlacement::Left,
                gpui_kit::px(100.),
                true,
            ));
            let slots = super::terminal_slots_from_state(&wire);
            assert_eq!(slots.get(&ids[1]), Some(&false)); // last occurrence wins
            assert!(!slots.contains_key(&ids[3])); // sides ignored
            // Active status propagates through every enclosing tab node.
            wire.center = tabs(vec![wire.center, tabs(vec![future], 0)], 1);
            assert!(
                super::terminal_slots_from_state(&wire)
                    .values()
                    .all(|active| !active)
            );
        });
    }

    #[gpui_kit::test]
    fn mounted_labels_and_cancel_keep_exact_panel_and_close_scope(cx: &mut TestAppContext) {
        use gpui_kit::{AppContext as _, test::TestWindowExt as _};
        use std::sync::{Arc, Mutex};
        cx.update(|cx| {
            gpui_kit::init(cx);
            crate::theme::register_themes(cx);
        });
        let events = Arc::new(Mutex::new(Vec::new()));
        let sink = events.clone();
        let labels = super::presentation::PresentationLabels::new(
            "Close".into(),
            Some("Unavailable".into()),
        );
        let captured = std::rc::Rc::new(std::cell::RefCell::new(None));
        let slot = captured.clone();
        let targets = super::presentation::MaterialCloseTargets::default();
        let (_, cx) = cx.add_window_view(|window, cx| {
            let area = super::material::material_area_with_close_targets(
                super::MaterialCallbacks(std::rc::Rc::new(|_, _, _| {})),
                targets.clone(),
                window,
                cx,
            );
            *slot.borrow_mut() = Some(area.clone());
            gpui_kit::component::Root::new(area, window, cx)
        });
        let area = captured.borrow_mut().take().unwrap();
        let (payload, panel, focus, view, mut dock) = cx.update(|window, cx| {
            let payload = minipi_domain::workspace::WorkspacePanelPayload::Session(
                minipi_domain::SessionId::new("labels"),
            );
            let panel = cx.new(|cx| ResourcePanel {
                state: minipi_ui::panel::encode_panel_state(&payload),
                focus: cx.focus_handle(),
            });
            let focus = panel.read(cx).focus.clone();
            let view = super::presentation::panel_view_with_menu(
                panel.clone(),
                Some(payload.key()),
                labels.clone(),
                Arc::new(move |request, _, _| sink.lock().unwrap().push(request)),
                &targets,
            );
            let mut dock = WorkspaceDockHandle::from_area(area.clone());
            dock.insert(payload.key(), view.clone(), None, window, cx)
                .unwrap();
            (payload, panel, focus, view, dock)
        });
        cx.run_until_parked();
        cx.update(|window, cx| {
            window.render_frame(cx);
            let button = ("workspace-tab-close", panel.entity_id());
            assert_eq!(window.find(button).label(), Some("Close"));
            labels.update("Fermer".into(), Some("Indisponible".into()));
            window.render_frame(cx);
            assert_eq!(window.find(button).label(), Some("Fermer"));
            window.click(button, cx);
            let requests = events.lock().unwrap();
            assert_eq!(requests.len(), 1);
            assert_eq!(requests[0].key, Some(payload.key()));
            assert_eq!(requests[0].panel, panel.entity_id().into());
            assert!(requests[0].group.is_some());
            drop(requests);
            window.click("menu", cx);
        });
        cx.run_until_parked();
        cx.update(|window, cx| {
            window.render_frame(cx);
            let mut menu = window.within("popup-menu");
            let close = (0..5)
                .find(|ix| {
                    menu.try_find(*ix)
                        .is_some_and(|item| item.label() == Some("Close tab"))
                })
                .expect("typed close menu item");
            menu.click(close, cx);
        });
        cx.run_until_parked();
        cx.update(|window, cx| {
            assert_eq!(events.lock().unwrap().len(), 2);
            // Cancellation is an application decision: no acceptance is sent.
            assert!(Arc::ptr_eq(
                &view,
                area.read(cx).panel(panel.entity_id().into()).unwrap()
            ));
            assert_eq!(focus, view.focus_handle(cx));
            window.click("menu", cx);
        });
        cx.run_until_parked();
        cx.update(|window, cx| {
            window.render_frame(cx);
            let _close = {
                let menu = window.within("popup-menu");
                (0..5)
                    .find(|ix| {
                        menu.try_find(*ix)
                            .is_some_and(|item| item.label() == Some("Close tab"))
                    })
                    .expect("old open close menu")
            };
            let request = events.lock().unwrap()[1].clone();
            let original_callback = targets
                .action(request.panel, request.group.unwrap(), cx)
                .expect("original production menu callback");
            assert!(dock.remove_accepted_request(&request, panel.clone(), window, cx));
            let rewrapped = super::presentation::panel_view_with_menu(
                panel.clone(),
                Some(payload.key()),
                labels.clone(),
                Arc::new(|_, _, _| {}),
                &targets,
            );
            dock.insert(payload.key(), rewrapped.clone(), None, window, cx)
                .unwrap();
            // Even the same key, resource entity and slot cannot revive an
            // acceptance captured from a retired wrapper registration.
            assert!(!dock.remove_accepted_request(&request, panel.clone(), window, cx));
            assert!(Arc::ptr_eq(
                &rewrapped,
                area.read(cx).panel(panel.entity_id().into()).unwrap()
            ));
            // Kit dismisses the old popup during retirement. Invoke its exact
            // retained production action, not a new pointer-tree lookup.
            original_callback(window, cx);
            assert_eq!(events.lock().unwrap().len(), 2);
            assert!(dock.remove_accepted(&payload.key(), panel.clone(), window, cx));
            let replacement = cx.new(|cx| ResourcePanel {
                state: minipi_ui::panel::encode_panel_state(&payload),
                focus: cx.focus_handle(),
            });
            let replacement_view = gpui_kit::component::dock::panel_handle(replacement.clone());
            dock.insert(payload.key(), replacement_view.clone(), None, window, cx)
                .unwrap();
            assert!(!dock.remove_accepted(&payload.key(), panel, window, cx));
            assert!(Arc::ptr_eq(
                &replacement_view,
                area.read(cx).panel(replacement.entity_id().into()).unwrap()
            ));
        });
    }

    #[gpui_kit::test]
    fn opaque_registered_acceptance_moves_and_refuses_retired_wrappers(cx: &mut TestAppContext) {
        use gpui_kit::{
            AppContext as _,
            component::dock::{DockLayout, DockPlacement, InsertTarget, PaneRef},
            test::TestWindowExt as _,
        };
        use std::sync::{Arc, Mutex};
        cx.update(gpui_kit::init);
        let events = Arc::new(Mutex::new(Vec::new()));
        let captured = std::rc::Rc::new(std::cell::RefCell::new(None));
        let slot = captured.clone();
        let (_, cx) = cx.add_window_view(|window, cx| {
            let area = super::material::material_area(
                super::MaterialCallbacks(std::rc::Rc::new(|_, _, _| {})),
                window,
                cx,
            );
            *slot.borrow_mut() = Some(area.clone());
            gpui_kit::component::Root::new(area, window, cx)
        });
        let area = captured.borrow_mut().take().unwrap();
        let mut dock = WorkspaceDockHandle::from_area(area.clone());
        let payload = minipi_domain::workspace::WorkspacePanelPayload::Session(
            minipi_domain::SessionId::new("opaque"),
        );
        let panel = cx.update(|_, cx| {
            cx.new(|cx| ResourcePanel {
                state: minipi_ui::panel::encode_panel_state(&payload),
                focus: cx.focus_handle(),
            })
        });
        let sink = events.clone();
        let view = super::presentation::panel_view(
            panel.clone(),
            Some(payload.key()),
            "Close".into(),
            Arc::new(move |request, _, _| sink.lock().unwrap().push(request)),
        );
        cx.update(|window, cx| {
            dock.insert(payload.key(), view.clone(), None, window, cx)
                .unwrap();
            let peer_payload = minipi_domain::workspace::WorkspacePanelPayload::Session(
                minipi_domain::SessionId::new("opaque-peer"),
            );
            let peer = cx.new(|cx| ResourcePanel {
                state: minipi_ui::panel::encode_panel_state(&peer_payload),
                focus: cx.focus_handle(),
            });
            let peer = gpui_kit::component::dock::panel_handle(peer);
            dock.insert(peer_payload.key(), peer.clone(), None, window, cx)
                .unwrap();
            area.update(cx, |area, cx| {
                area.set_center(
                    DockLayout::h_split()
                        .child(DockLayout::tabs().panel_view(view.clone(), cx), None)
                        .child(DockLayout::tabs().panel_view(peer, cx), None),
                    window,
                    cx,
                )
            });
        });
        cx.run_until_parked();
        cx.update(|window, cx| {
            window.render_frame(cx);
            window.click(("workspace-tab-close", panel.entity_id()), cx);
        });
        let request = events.lock().unwrap()[0].clone();
        cx.update(|window, cx| {
            assert!(dock.is_current_request(&request, cx));
            let origin = request.group.expect("actual mounted origin group");
            assert_eq!(
                area.read(cx)
                    .layout(DockPlacement::Center)
                    .unwrap()
                    .find_panel_node(request.panel),
                Some(origin)
            );
            let destination = {
                let tree = area.read(cx).layout(DockPlacement::Center).unwrap();
                tree.node_ids()
                    .into_iter()
                    .find(|node| {
                        *node != origin
                            && matches!(tree.find_node(*node).unwrap().kind(), PaneRef::Tabs { .. })
                    })
                    .unwrap()
            };
            area.update(cx, |area, cx| {
                area.move_panel(
                    request.panel,
                    InsertTarget::Tabs {
                        node: destination,
                        ix: None,
                        activate: true,
                    },
                    window,
                    cx,
                );
            });
            assert_ne!(origin, destination);
            assert_eq!(
                area.read(cx)
                    .layout(DockPlacement::Center)
                    .unwrap()
                    .find_panel_node(request.panel),
                Some(destination)
            );
            assert!(dock.is_current_request(&request, cx));
            assert!(Arc::ptr_eq(
                &view,
                area.read(cx).panel(request.panel).unwrap()
            ));
            assert!(dock.remove_accepted_registered(&request, window, cx));
            assert!(area.read(cx).panel(request.panel).is_none());
            assert!(dock.registry.get(&payload.key()).is_none());
            assert!(!dock.remove_accepted_registered(&request, window, cx));
            let rewrapped = super::presentation::panel_view(
                panel.clone(),
                Some(payload.key()),
                "Close".into(),
                Arc::new(|_, _, _| {}),
            );
            dock.insert(payload.key(), rewrapped.clone(), None, window, cx)
                .unwrap();
            let before = serde_json::to_value(dock.capture(cx)).unwrap();
            assert!(!dock.is_current_request(&request, cx));
            assert!(!dock.remove_accepted_registered(&request, window, cx));
            assert_eq!(before, serde_json::to_value(dock.capture(cx)).unwrap());
            assert!(Arc::ptr_eq(
                &rewrapped,
                area.read(cx).panel(request.panel).unwrap()
            ));
            assert!(Arc::ptr_eq(
                &rewrapped,
                dock.registry.get(&payload.key()).unwrap()
            ));
            assert!(dock.remove_accepted(&payload.key(), panel, window, cx));
            let replacement = cx.new(|cx| ResourcePanel {
                state: minipi_ui::panel::encode_panel_state(&payload),
                focus: cx.focus_handle(),
            });
            let replacement = gpui_kit::component::dock::panel_handle(replacement);
            dock.insert(payload.key(), replacement.clone(), None, window, cx)
                .unwrap();
            assert!(!dock.remove_accepted_registered(&request, window, cx));
            assert!(Arc::ptr_eq(
                &replacement,
                dock.registry.get(&payload.key()).unwrap()
            ));
            assert!(Arc::ptr_eq(
                &replacement,
                area.read(cx).panel(replacement.panel_id(cx)).unwrap()
            ));
        });
    }

    #[gpui_kit::test]
    fn unavailable_saved_keys_per_name_locale_and_identity_preflight(cx: &mut TestAppContext) {
        use super::presentation::{PlaceholderPresentation, PresentationLabels};
        use gpui_kit::{
            component::dock::{DockPlacement, InsertTarget, PaneRef, PanelInfo},
            test::TestWindowExt as _,
        };
        use std::sync::{Arc, Mutex};
        fn formatter(
            locale: crate::domain::settings::locale::SupportedLocale,
        ) -> Arc<super::presentation::UnavailableTitleFormatter> {
            Arc::new(move |name| {
                crate::i18n::I18n::new(locale)
                    .tr(
                        crate::i18n::message::MessageId::WorkspacePanelUnavailable,
                        &[("panel", crate::i18n::message::UiValue::Text(name.into()))],
                    )
                    .into()
            })
        }
        cx.update(|cx| {
            gpui_kit::init(cx);
            crate::theme::register_themes(cx);
        });
        let labels = PresentationLabels::new("Close".into(), None);
        labels.update_formatter(
            "Close".into(),
            formatter(crate::domain::settings::locale::SupportedLocale::EnUs),
        );
        let targets = super::presentation::MaterialCloseTargets::default();
        let requests = Arc::new(Mutex::new(Vec::new()));
        let sink = requests.clone();
        let config = PlaceholderPresentation {
            labels: labels.clone(),
            close_targets: targets.clone(),
            sink: Arc::new(move |request, _, _| sink.lock().unwrap().push(request)),
        };
        let captured = std::rc::Rc::new(std::cell::RefCell::new(None));
        let slot = captured.clone();
        let (_, cx) = cx.add_window_view(|window, cx| {
            let area = super::material::material_area_with_close_targets(
                super::MaterialCallbacks(std::rc::Rc::new(|_, _, _| {})),
                targets,
                window,
                cx,
            );
            *slot.borrow_mut() = Some(area.clone());
            gpui_kit::component::Root::new(area, window, cx)
        });
        let area = captured.borrow_mut().take().unwrap();
        let mut dock = WorkspaceDockHandle::from_area_with_placeholders(area.clone(), config);
        let session = minipi_domain::workspace::WorkspacePanelPayload::Session(
            minipi_domain::SessionId::new("pending"),
        );
        let file = minipi_domain::workspace::WorkspacePanelPayload::File(
            minipi_domain::workspace::WorkspaceFileId::new("pending.rs").unwrap(),
        );
        let future = |name: &str| PanelState {
            panel_name: name.into(),
            children: vec![],
            info: PanelInfo::Panel(
                serde_json::json!({"kind":"future-v99","id":"未来 中文","path":"future/raw"}),
            ),
        };
        let leaves = vec![
            minipi_ui::panel::encode_panel_state(&session),
            minipi_ui::panel::encode_panel_state(&file),
            future("First 中文"),
            future("Second 😀"),
        ];
        let mut saved = cx.read(|cx| dock.capture(cx));
        saved.center = PanelState {
            panel_name: "StackPanel".into(),
            children: leaves
                .chunks(2)
                .map(|children| PanelState {
                    panel_name: "TabPanel".into(),
                    children: children.to_vec(),
                    info: PanelInfo::Tabs { active_index: 0 },
                })
                .collect(),
            info: PanelInfo::Stack {
                sizes: vec![gpui_kit::px(400.), gpui_kit::px(500.)],
                axis: 0,
            },
        };
        cx.update(|window, cx| dock.restore(&saved, window, cx).unwrap());
        cx.run_until_parked();
        let views = cx.read(|cx| {
            let area = area.read(cx);
            area.layout(DockPlacement::Center)
                .unwrap()
                .panels()
                .map(|id| area.panel(id).unwrap().clone())
                .collect::<Vec<_>>()
        });
        let focuses = cx.read(|cx| {
            views
                .iter()
                .map(|view| view.focus_handle(cx))
                .collect::<Vec<_>>()
        });
        cx.update(|window, cx| {
            window.render_frame(cx);
            for (view, leaf) in views.iter().zip(&leaves) {
                assert_eq!(
                    window
                        .find(("workspace-unavailable-title", view.view().entity_id()))
                        .value(),
                    Some(format!("Unavailable: {}", leaf.panel_name).as_str())
                );
            }
            labels.update_formatter(
                "关闭".into(),
                formatter(crate::domain::settings::locale::SupportedLocale::ZhCn),
            );
            window.render_frame(cx);
            for (view, leaf) in views.iter().zip(&leaves) {
                assert_eq!(
                    window
                        .find(("workspace-unavailable-title", view.view().entity_id()))
                        .value(),
                    Some(format!("不可用：{}", leaf.panel_name).as_str())
                );
                assert_eq!(view.dump(cx), *leaf);
                window.click(("workspace-tab-close", view.view().entity_id()), cx);
            }
        });
        cx.run_until_parked();
        let requests = requests.lock().unwrap().clone();
        assert_eq!(requests.len(), 4);
        assert_eq!(
            requests
                .iter()
                .map(|request| request.unavailable_saved_key().cloned())
                .collect::<Vec<_>>(),
            vec![Some(session.key()), Some(file.key()), None, None]
        );
        cx.update(|window, cx| {
            for (ix, request) in requests.iter().enumerate() {
                assert!(request.key.is_none() && request.is_unavailable());
                assert!(dock.is_current_request(request, cx));
                assert_eq!(focuses[ix], views[ix].focus_handle(cx));
            }
            let destination = area
                .read(cx)
                .layout(DockPlacement::Center)
                .unwrap()
                .node_ids()
                .into_iter()
                .find(|node| {
                    matches!(
                        area.read(cx)
                            .layout(DockPlacement::Center)
                            .unwrap()
                            .find_node(*node)
                            .unwrap()
                            .kind(),
                        PaneRef::Tabs { .. }
                    )
                })
                .unwrap();
            area.update(cx, |area, cx| {
                area.move_panel(
                    requests[2].panel,
                    InsertTarget::Tabs {
                        node: destination,
                        ix: None,
                        activate: false,
                    },
                    window,
                    cx,
                );
            });
            assert!(dock.is_current_request(&requests[2], cx));
            assert!(dock.remove_accepted_unavailable(&requests[0], window, cx));
            assert!(!dock.is_current_request(&requests[0], cx));
            dock.restore(&saved, window, cx).unwrap();
            for request in &requests {
                assert!(!dock.is_current_request(request, cx));
            }
        });
    }

    #[gpui_kit::test]
    fn restored_duplicate_unavailable_close_preserves_exact_target(cx: &mut TestAppContext) {
        use gpui_kit::{
            component::dock::{DockPlacement, PanelInfo},
            test::TestWindowExt as _,
        };
        use std::sync::{Arc, Mutex};
        cx.update(|cx| {
            gpui_kit::init(cx);
            crate::theme::register_themes(cx);
        });
        let targets = super::presentation::MaterialCloseTargets::default();
        let labels = super::presentation::PresentationLabels::new(
            "Close".into(),
            Some("Unavailable Future 中文".into()),
        );
        let requests = Arc::new(Mutex::new(Vec::new()));
        let sink = requests.clone();
        let scopes = Arc::new(Mutex::new(Vec::new()));
        let captured_scopes = scopes.clone();
        let acquired_scope = "workspace/acquisition-1";
        let config = super::presentation::PlaceholderPresentation {
            labels: labels.clone(),
            close_targets: targets.clone(),
            sink: Arc::new(move |request, _, _| {
                captured_scopes.lock().unwrap().push(acquired_scope);
                sink.lock().unwrap().push(request);
            }),
        };
        let captured = std::rc::Rc::new(std::cell::RefCell::new(None));
        let slot = captured.clone();
        let (_, cx) = cx.add_window_view(|window, cx| {
            let area = super::material::material_area_with_close_targets(
                super::MaterialCallbacks(std::rc::Rc::new(|_, _, _| {})),
                targets,
                window,
                cx,
            );
            *slot.borrow_mut() = Some(area.clone());
            gpui_kit::component::Root::new(area, window, cx)
        });
        let area = captured.borrow_mut().take().unwrap();
        let mut dock = WorkspaceDockHandle::from_area_with_placeholders(area.clone(), config);
        let mut saved = cx.read(|cx| dock.capture(cx));
        let future = PanelState {
            panel_name: "Future 中文".into(),
            children: vec![],
            info: PanelInfo::Panel(
                serde_json::json!({"kind":"future-v99","id":"重复 中文","path":"future/raw"}),
            ),
        };
        saved.center = PanelState {
            panel_name: "TabPanel".into(),
            children: vec![future.clone(), future],
            info: PanelInfo::Tabs { active_index: 1 },
        };
        cx.update(|window, cx| dock.restore(&saved, window, cx).unwrap());
        cx.run_until_parked();
        let (first, second, focus, original) = cx.read(|cx| {
            let tree = area.read(cx).layout(DockPlacement::Center).unwrap();
            let ids: Vec<_> = tree.panels().collect();
            assert_ne!(ids[0], ids[1]);
            let first = area.read(cx).panel(ids[0]).unwrap().clone();
            (
                first.clone(),
                area.read(cx).panel(ids[1]).unwrap().clone(),
                first.focus_handle(cx),
                dock.capture(cx),
            )
        });
        cx.update(|window, cx| {
            window.render_frame(cx);
            let id = first.view().entity_id();
            assert_eq!(
                window.find(("workspace-unavailable-title", id)).value(),
                Some("Unavailable Future 中文")
            );
            labels.update("Fermer".into(), Some("Indisponible 中文".into()));
            window.render_frame(cx);
            assert_eq!(
                window.find(("workspace-unavailable-title", id)).value(),
                Some("Indisponible 中文")
            );
            assert_eq!(
                window.find(("workspace-tab-close", id)).label(),
                Some("Fermer")
            );
            window.click(("workspace-tab-close", id), cx);
        });
        cx.run_until_parked();
        let request = requests.lock().unwrap()[0].clone();
        assert_eq!(*scopes.lock().unwrap(), vec!["workspace/acquisition-1"]);
        assert!(request.key.is_none());
        assert!(request.group.is_some());
        cx.update(|window, cx| {
            assert_eq!(request.panel, first.panel_id(cx));
            assert!(Arc::ptr_eq(
                &first,
                area.read(cx).panel(request.panel).unwrap()
            ));
            assert_eq!(focus, first.focus_handle(cx));
            assert_eq!(
                serde_json::to_vec(&original).unwrap(),
                serde_json::to_vec(&dock.capture(cx)).unwrap()
            );
            assert!(dock.remove_accepted_unavailable(&request, window, cx));
            assert!(area.read(cx).panel(first.panel_id(cx)).is_none());
            assert!(Arc::ptr_eq(
                &second,
                area.read(cx).panel(second.panel_id(cx)).unwrap()
            ));
            assert!(!dock.remove_accepted_unavailable(&request, window, cx));
            dock.restore(&saved, window, cx).unwrap();
            assert!(!dock.remove_accepted_unavailable(&request, window, cx));
            window.render_frame(cx);
            assert_eq!(
                serde_json::to_vec(&original).unwrap(),
                serde_json::to_vec(&dock.capture(cx)).unwrap()
            );
        });
    }

    #[gpui_kit::test]
    fn slot_query_tracks_live_moved_placeholder_not_registry(cx: &mut TestAppContext) {
        use gpui_kit::{
            AppContext as _,
            component::dock::{DockLayout, DockPlacement, InsertTarget, PaneRef, PanelInfo},
        };
        cx.update(gpui_kit::init);
        let (area, cx) =
            cx.add_window_view(|window, cx| DockArea::new("slots", Some(1), window, cx));
        let mut dock = WorkspaceDockHandle::from_area(area.clone());
        cx.update(|window, cx| {
            let payload = minipi_domain::workspace::WorkspacePanelPayload::Session(
                minipi_domain::SessionId::new("saved"),
            );
            let key = payload.key();
            let state = minipi_ui::panel::encode_panel_state(&payload);
            let resource = cx.new(|cx| ResourcePanel {
                state: state.clone(),
                focus: cx.focus_handle(),
            });
            dock.insert(
                key.clone(),
                gpui_kit::component::dock::panel_handle(resource),
                None,
                window,
                cx,
            )
            .unwrap();
            assert!(dock.contains_slot(&key, cx));
            area.update(cx, |area, cx| {
                area.set_center(DockLayout::h_split(), window, cx)
            });
            assert!(!dock.contains_slot(&key, cx));
            // Restore with an empty registry: this is a saved placeholder, not
            // the resource retained by the first handle's registry.
            let fresh = WorkspaceDockHandle::from_area(area.clone());
            let mut saved = fresh.capture(cx);
            let future = PanelState {
                panel_name: "Future".into(),
                children: vec![],
                info: PanelInfo::Panel(
                    serde_json::json!({"kind":"future-v99","id":"exact-future-中文","path":"future/raw"}),
                ),
            };
            saved.center = PanelState {
                panel_name: "StackPanel".into(),
                children: vec![
                    PanelState {
                        panel_name: "TabPanel".into(),
                        children: vec![state],
                        info: PanelInfo::Tabs { active_index: 0 },
                    },
                    PanelState {
                        panel_name: "TabPanel".into(),
                        children: vec![future.clone()],
                        info: PanelInfo::Tabs { active_index: 0 },
                    },
                ],
                info: PanelInfo::Stack {
                    sizes: vec![gpui_kit::px(300.), gpui_kit::px(400.)],
                    axis: 0,
                },
            };
            fresh.restore(&saved, window, cx).unwrap();
            assert!(dock.contains_slot(&key, cx));
            let (id, destination) = {
                let area = area.read(cx);
                let tree = area.layout(DockPlacement::Center).unwrap();
                let nodes: Vec<_> = tree
                    .node_ids()
                    .into_iter()
                    .filter(|node| {
                        matches!(tree.find_node(*node).unwrap().kind(), PaneRef::Tabs { .. })
                    })
                    .collect();
                (tree.panels().next().unwrap(), nodes[1])
            };
            area.update(cx, |area, cx| {
                area.move_panel(
                    id,
                    InsertTarget::Tabs {
                        node: destination,
                        ix: None,
                        activate: true,
                    },
                    window,
                    cx,
                );
            });
            assert!(dock.contains_slot(&key, cx));
            let moved = fresh.capture(cx);
            assert!(
                moved
                    .center
                    .children
                    .iter()
                    .flat_map(|tabs| &tabs.children)
                    .any(|leaf| leaf == &future)
            );
            area.update(cx, |area, cx| {
                area.set_center(DockLayout::h_split(), window, cx)
            });
            assert!(!dock.contains_slot(&key, cx));
        });
    }

    #[gpui_kit::test]
    fn insertion_mounts_once_and_duplicate_retains_entity(cx: &mut TestAppContext) {
        use gpui_kit::AppContext as _;
        cx.update(gpui_kit::init);
        let (area, cx) =
            cx.add_window_view(|window, cx| DockArea::new("insert", Some(1), window, cx));
        let mut handle = WorkspaceDockHandle::from_area(area.clone());
        cx.update(|window, cx| {
            let payload = minipi_domain::workspace::WorkspacePanelPayload::Session(
                minipi_domain::SessionId::new("new"),
            );
            let panel = cx.new(|cx| ResourcePanel {
                state: minipi_ui::panel::encode_panel_state(&payload),
                focus: cx.focus_handle(),
            });
            let id = panel.entity_id().into();
            let view = gpui_kit::component::dock::panel_handle(panel.clone());
            assert!(
                handle
                    .insert(payload.key(), view.clone(), None, window, cx)
                    .unwrap()
            );
            assert!(
                !handle
                    .insert(payload.key(), view.clone(), None, window, cx)
                    .unwrap()
            );
            assert!(area.read(cx).panel(id).is_some());
            assert_eq!(handle.capture(cx).center.children[0].children.len(), 1);
            area.update(cx, |area, cx| {
                area.set_center(gpui_kit::component::dock::DockLayout::h_split(), window, cx)
            });
            assert!(
                handle
                    .insert(payload.key(), view.clone(), None, window, cx)
                    .unwrap()
            );
            assert!(std::sync::Arc::ptr_eq(
                &view,
                area.read(cx).panel(id).unwrap()
            ));
            assert!(handle.remove_accepted(&payload.key(), panel.clone(), window, cx));
            assert!(area.read(cx).panel(id).is_none());
            assert!(!handle.remove_accepted(&payload.key(), panel, window, cx));
            assert!(
                handle
                    .insert(payload.key(), view, None, window, cx)
                    .unwrap()
            );
        });
    }

    #[gpui_kit::test]
    fn material_constructor_emits_captured_group(cx: &mut TestAppContext) {
        use gpui_kit::test::TestWindowExt as _;
        use std::{cell::RefCell, rc::Rc};
        cx.update(gpui_kit::init);
        let events = Rc::new(RefCell::new(Vec::new()));
        let sink = events.clone();
        let callbacks =
            super::MaterialCallbacks(Rc::new(move |intent, _, _| sink.borrow_mut().push(intent)));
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
            let payload = minipi_domain::workspace::WorkspacePanelPayload::Session(
                minipi_domain::SessionId::new("material"),
            );
            let panel = cx.new(|cx| ResourcePanel {
                state: minipi_ui::panel::encode_panel_state(&payload),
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
            Some(super::MaterialIntent::NewSession { .. })
        ));
    }

    #[gpui_kit::test]
    fn retained_capture_rebuild_and_invalid_restore(cx: &mut TestAppContext) {
        cx.update(gpui_kit::init);
        let (area, cx) =
            cx.add_window_view(|window, cx| DockArea::new("handle-test", Some(1), window, cx));
        let handle = WorkspaceDockHandle::from_area(area.clone());
        cx.update(|window, cx| {
            let mut saved = handle.capture(cx);
            saved.center = PanelState {
                panel_name: "TabPanel".into(),
                children: vec![PanelState {
                    panel_name: "FuturePanel".into(),
                    children: vec![],
                    info: PanelInfo::Panel(serde_json::json!({"kind":"future","id":"exact"})),
                }],
                info: PanelInfo::Tabs { active_index: 0 },
            };
            handle.restore(&saved, window, cx).unwrap();
            let before = handle.capture(cx);
            let id = area
                .read(cx)
                .layout(gpui_kit::component::dock::DockPlacement::Center)
                .unwrap()
                .panels()
                .next()
                .unwrap();
            let focus = area.read(cx).panel(id).unwrap().focus_handle(cx);
            handle.rebuild(window, cx).unwrap();
            assert_eq!(focus, area.read(cx).panel(id).unwrap().focus_handle(cx));
            assert_eq!(
                serde_json::to_value(&before).unwrap(),
                serde_json::to_value(handle.capture(cx)).unwrap()
            );
            saved.version = Some(99);
            assert!(handle.restore(&saved, window, cx).is_err());
            assert_eq!(
                serde_json::to_value(before).unwrap(),
                serde_json::to_value(handle.capture(cx)).unwrap()
            );
            let _mounted = handle.mount();
        });
    }
}
