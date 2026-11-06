//! Neutral retained panel registration at the application/workspace boundary.
use std::{collections::HashMap, sync::Arc};

use gpui_kit::{
    AppContext as _,
    component::dock::{BasePanelView, NodeId},
};
use octarium_domain::workspace::WorkspaceTabKey;
pub(crate) mod placeholder;

/// Requests are interpreted by the application that owns resource lifetimes.
#[derive(Clone)]
pub enum WorkspaceIntent {
    Select(WorkspaceTabKey),
    Place {
        key: WorkspaceTabKey,
        target: Option<NodeId>,
    },
    Close(WorkspaceTabKey),
}

/// Retains views without acquiring, releasing, or classifying their resources.
#[derive(Default)]
pub struct PanelRegistry {
    panels: HashMap<WorkspaceTabKey, Arc<dyn BasePanelView>>,
    placeholders: Option<crate::dock::presentation::PlaceholderPresentation>,
}

impl PanelRegistry {
    pub fn with_placeholder_presentation(
        config: crate::dock::presentation::PlaceholderPresentation,
    ) -> Self {
        Self {
            panels: HashMap::new(),
            placeholders: Some(config),
        }
    }
    /// Replaces a saved placeholder using the live tree, retaining intervening
    /// user placement and active indexes. Failure leaves registration unchanged.
    pub fn register_in_live_layout(
        &mut self,
        key: WorkspaceTabKey,
        view: Arc<dyn BasePanelView>,
        area: &gpui_kit::Entity<gpui_kit::component::dock::DockArea>,
        window: &mut gpui_kit::Window,
        cx: &mut gpui_kit::App,
    ) -> Result<bool, String> {
        if self.panels.contains_key(&key) {
            return Ok(false);
        }
        use gpui_kit::component::dock::PanelInfo;
        use octarium_domain::workspace::{DecodedPanelPayload, decode_panel_payload};
        let state = view.dump(cx);
        let PanelInfo::Panel(value) = &state.info else {
            return Err("invalid replacement panel shape".into());
        };
        if !state.children.is_empty() {
            return Err("invalid replacement panel children".into());
        }
        let DecodedPanelPayload::Known(payload) =
            decode_panel_payload(value).map_err(|e| e.to_string())?
        else {
            return Err("replacement panel must have a known identity".into());
        };
        if payload.key() != key || state.panel_name != payload.panel_name() {
            return Err("replacement panel identity mismatch".into());
        }
        match self.restore_live_scoped(area, Some((&key, &view)), cx) {
            Ok(layout) => {
                area.update(cx, |area, cx| area.set_center(layout, window, cx));
                self.panels.insert(key, view);
                Ok(true)
            }
            Err(error) => Err(error),
        }
    }

    /// Rebuilds the current tree using its exact retained panel handles. Unknown
    /// payloads are never used as identity: even equal leaves keep distinct views.
    pub fn restore_live(
        &self,
        area: &gpui_kit::Entity<gpui_kit::component::dock::DockArea>,
        cx: &gpui_kit::App,
    ) -> Result<gpui_kit::component::dock::DockLayout, String> {
        self.restore_live_scoped(area, None, cx)
    }

    fn restore_live_scoped(
        &self,
        area: &gpui_kit::Entity<gpui_kit::component::dock::DockArea>,
        replacement: Option<(&WorkspaceTabKey, &Arc<dyn BasePanelView>)>,
        cx: &gpui_kit::App,
    ) -> Result<gpui_kit::component::dock::DockLayout, String> {
        use gpui_kit::component::dock::{
            DockArea, DockLayout, DockPlacement, PaneNode, PaneRef, PanelInfo,
        };
        use octarium_domain::workspace::{DecodedPanelPayload, decode_panel_payload};
        fn visit(
            replacement: Option<(&WorkspaceTabKey, &Arc<dyn BasePanelView>)>,
            area: &DockArea,
            node: &PaneNode,
            seen: &mut std::collections::HashSet<WorkspaceTabKey>,
            cx: &gpui_kit::App,
        ) -> Result<DockLayout, String> {
            match node.kind() {
                PaneRef::Split {
                    axis,
                    children,
                    sizes,
                } => {
                    if children.len() != sizes.len() {
                        return Err("invalid workspace split".into());
                    }
                    let mut layout = match axis {
                        gpui_kit::Axis::Horizontal => DockLayout::h_split(),
                        gpui_kit::Axis::Vertical => DockLayout::v_split(),
                    };
                    for (child, size) in children.iter().zip(sizes) {
                        layout = layout.child(visit(replacement, area, child, seen, cx)?, *size);
                    }
                    Ok(layout)
                }
                PaneRef::Tabs { panels, active_ix } => {
                    let mut layout = DockLayout::tabs();
                    for id in panels {
                        let retained = area.panel(*id).ok_or("missing live workspace panel")?;
                        let state = retained.dump(cx);
                        let PanelInfo::Panel(value) = &state.info else {
                            return Err("invalid workspace tab leaf".into());
                        };
                        if !state.children.is_empty() {
                            return Err("invalid workspace panel children".into());
                        }
                        let replacement =
                            match decode_panel_payload(value).map_err(|e| e.to_string())? {
                                DecodedPanelPayload::Known(payload) => {
                                    if state.panel_name != payload.panel_name() {
                                        return Err(
                                            "workspace panel name does not match payload".into()
                                        );
                                    }
                                    let key = payload.key();
                                    if !seen.insert(key.clone()) {
                                        return Err("duplicate workspace tab".into());
                                    }
                                    replacement
                                        .and_then(|(target, view)| (target == &key).then_some(view))
                                }
                                DecodedPanelPayload::Unknown { .. } => None,
                            };
                        layout = layout.panel_view(
                            replacement.cloned().unwrap_or_else(|| retained.clone()),
                            cx,
                        );
                    }
                    Ok(layout.active_index(active_ix))
                }
            }
        }
        let area = area.read(cx);
        let tree = area
            .layout(DockPlacement::Center)
            .ok_or("missing workspace center")?;
        visit(
            replacement,
            area,
            tree.root(),
            &mut std::collections::HashSet::new(),
            cx,
        )
    }

    /// Reconstructs a validated saved layout with the original retained views.
    /// Missing leaves are returned to the caller before any Dock mutation.
    pub fn restore(
        &self,
        state: &gpui_kit::component::dock::PanelState,
        cx: &mut gpui_kit::App,
    ) -> Result<gpui_kit::component::dock::DockLayout, String> {
        use gpui_kit::component::dock::{DockLayout, PanelInfo};
        use octarium_domain::workspace::{DecodedPanelPayload, decode_panel_payload};
        fn visit(
            registry: &PanelRegistry,
            state: &gpui_kit::component::dock::PanelState,
            seen: &mut std::collections::HashSet<WorkspaceTabKey>,
            cx: &mut gpui_kit::App,
        ) -> Result<DockLayout, String> {
            match &state.info {
                PanelInfo::Stack { sizes, axis } => {
                    if state.panel_name != "StackPanel"
                        || sizes.len() != state.children.len()
                        || *axis > 1
                    {
                        return Err("invalid workspace split".into());
                    }
                    let mut layout = if *axis == 0 {
                        DockLayout::h_split()
                    } else {
                        DockLayout::v_split()
                    };
                    for (child, size) in state.children.iter().zip(sizes) {
                        layout = layout.child(
                            visit(registry, child, seen, cx)?,
                            (*size > gpui_kit::px(0.)).then_some(*size),
                        );
                    }
                    Ok(layout)
                }
                PanelInfo::Tabs { active_index } => {
                    if state.panel_name != "TabPanel"
                        || (*active_index >= state.children.len()
                            && !(state.children.is_empty() && *active_index == 0))
                    {
                        return Err("invalid workspace tab index".into());
                    }
                    let mut layout = DockLayout::tabs();
                    for child in &state.children {
                        let PanelInfo::Panel(value) = &child.info else {
                            return Err("invalid workspace tab leaf".into());
                        };
                        if !child.children.is_empty() {
                            return Err("invalid workspace panel children".into());
                        }
                        let key = match decode_panel_payload(value).map_err(|e| e.to_string())? {
                            DecodedPanelPayload::Known(payload) => {
                                if child.panel_name != payload.panel_name() {
                                    return Err(
                                        "workspace panel name does not match payload".into()
                                    );
                                }
                                let key = payload.key();
                                if !seen.insert(key.clone()) {
                                    return Err("duplicate workspace tab".into());
                                }
                                Some(key)
                            }
                            DecodedPanelPayload::Unknown { .. } => None,
                        };
                        if let Some(panel) = key.as_ref().and_then(|key| registry.get(key)) {
                            layout = layout.panel_view(panel.clone(), cx);
                        } else {
                            let panel = cx.new(|cx| placeholder::PlaceholderPanel {
                                state: child.clone(),
                                focus_handle: cx.focus_handle(),
                            });
                            let view = match &registry.placeholders {
                                Some(config) => crate::dock::presentation::unavailable_view(
                                    panel,
                                    key.clone(),
                                    config,
                                ),
                                None => gpui_kit::component::dock::panel_handle(panel),
                            };
                            layout = layout.panel_view(view, cx);
                        }
                    }
                    Ok(layout.active_index(*active_index))
                }
                PanelInfo::Panel(_) => Err("workspace layout root must be a container".into()),
            }
        }
        visit(self, state, &mut std::collections::HashSet::new(), cx)
    }

    /// Duplicate registration preserves the original retained entity.
    pub fn register(&mut self, key: WorkspaceTabKey, view: Arc<dyn BasePanelView>) -> bool {
        match self.panels.entry(key) {
            std::collections::hash_map::Entry::Vacant(entry) => {
                entry.insert(view);
                true
            }
            std::collections::hash_map::Entry::Occupied(_) => false,
        }
    }

    pub fn get(&self, key: &WorkspaceTabKey) -> Option<&Arc<dyn BasePanelView>> {
        self.panels.get(key)
    }

    /// Called after the application accepts closure; requesting closure alone
    /// must not release a retained view or bypass unsaved-change handling.
    pub fn remove(&mut self, key: &WorkspaceTabKey) -> Option<Arc<dyn BasePanelView>> {
        self.panels.remove(key)
    }
}

#[cfg(test)]
mod tests;
