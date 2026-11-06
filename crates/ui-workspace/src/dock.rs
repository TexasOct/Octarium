//! Retained neutral Dock ownership. The supplied area keeps its renderer and callbacks.
use std::sync::Arc;

use gpui_kit::{
    AnyView, App, Entity, Window,
    component::dock::{BasePanelView, DockArea, DockAreaState},
};
pub use material::{MaterialCallbacks, MaterialIntent};
use octarium_domain::workspace::WorkspaceTabKey;

use crate::registration::PanelRegistry;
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
    ) -> std::collections::HashMap<octarium_domain::workspace::WorkspaceTerminalId, bool> {
        terminal_slots_from_state(&self.capture(cx))
    }
    /// Checks the current mounted center before opening a retained resource.
    /// Registry entries and previously captured snapshots are not live slots.
    pub fn contains_slot(&self, key: &WorkspaceTabKey, cx: &App) -> bool {
        use gpui_kit::component::dock::{DockPlacement, PanelInfo};
        use octarium_domain::workspace::{DecodedPanelPayload, decode_panel_payload};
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
) -> std::collections::HashMap<octarium_domain::workspace::WorkspaceTerminalId, bool> {
    use std::collections::HashMap;

    use gpui_kit::component::dock::{PanelInfo, PanelState};
    use octarium_domain::workspace::{
        DecodedPanelPayload, TERMINAL_PANEL_NAME, WorkspacePanelPayload, WorkspaceTerminalId,
        decode_panel_payload,
    };
    fn visit(node: &PanelState, active: bool, slots: &mut HashMap<WorkspaceTerminalId, bool>) {
        if let PanelInfo::Panel(payload) = &node.info {
            if node.panel_name == TERMINAL_PANEL_NAME
                && let Ok(DecodedPanelPayload::Known(
                    WorkspacePanelPayload::Terminal(id)
                    | WorkspacePanelPayload::ManagedTerminal { id, .. },
                )) = decode_panel_payload(payload)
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
mod tests;
