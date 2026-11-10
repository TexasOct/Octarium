//! Initial preflight and late replacement over the actual current Kit tree.
use std::{
    collections::{HashMap, HashSet},
    sync::Arc,
};

use gpui_kit::{
    App, Axis, Entity,
    component::dock::{
        BasePanelView, DockArea, DockLayout, DockPlacement, PaneNode, PaneRef, PanelInfo,
        PanelState,
    },
    px,
};

use crate::{HostScope, PanelKey, PanelRegistration, PanelRegistry, close::Target};

/// Original validated saved-slot correlation. A key alone cannot recreate it.
#[derive(Clone)]
pub struct RestoreRequest {
    pub(crate) host: HostScope,
    pub(crate) sequence: u64,
    pub(crate) target: Target,
}
impl RestoreRequest {
    pub fn key(&self) -> &PanelKey {
        self.target.key.as_ref().expect("registered restore kind")
    }
    pub fn saved_leaf(&self) -> &PanelState {
        &self.target.saved
    }
}

pub enum RestoreOutcome {
    Ready(PanelRegistration),
    Pending,
    /// The owner has settled its acquisition attempt; explicit retry is allowed.
    Unavailable(String),
}

/// Rejected synchronous results remain owned by the caller, including any
/// admitted feature work that must be settled outside the framework.
#[derive(Default)]
#[must_use = "Rejected resource outcomes must be settled by their owner"]
pub struct RestoreReport {
    pub rejected: Vec<(RestoreRequest, PanelRegistration)>,
    pub admission_errors: Vec<(PanelKey, String)>,
}

struct PendingRestore {
    request: RestoreRequest,
    failure: Option<String>,
}

#[derive(Default)]
pub(crate) struct PendingRestores {
    sequence: u64,
    requests: HashMap<PanelKey, PendingRestore>,
}
impl PendingRestores {
    fn same(&self, request: &RestoreRequest) -> bool {
        self.requests.get(request.key()).is_some_and(|pending| {
            pending.request.host == request.host
                && pending.request.sequence == request.sequence
                && Arc::ptr_eq(&pending.request.target.view, &request.target.view)
        })
    }
    fn live(request: &RestoreRequest, area: &Entity<DockArea>, cx: &App) -> bool {
        request.target.current_in(area, cx) && request.target.view.dump(cx) == request.target.saved
    }
    pub fn prune(&mut self, area: &Entity<DockArea>, cx: &App) {
        self.requests
            .retain(|_, pending| Self::live(&pending.request, area, cx));
    }
    pub fn begin(&mut self, host: HostScope, target: Target) -> Result<RestoreRequest, String> {
        let key = target.key.clone().ok_or("unregistered restore target")?;
        if self
            .requests
            .get(&key)
            .is_some_and(|pending| pending.failure.is_none())
        {
            return Err("restore is already pending".into());
        }
        self.sequence = self
            .sequence
            .checked_add(1)
            .ok_or("restore sequence exhausted")?;
        let request = RestoreRequest {
            host,
            sequence: self.sequence,
            target,
        };
        self.requests.insert(
            key,
            PendingRestore {
                request: request.clone(),
                failure: None,
            },
        );
        Ok(request)
    }
    pub fn current(&self, request: &RestoreRequest, area: &Entity<DockArea>, cx: &App) -> bool {
        self.same(request)
            && Self::live(request, area, cx)
            && self
                .requests
                .get(request.key())
                .is_some_and(|pending| pending.failure.is_none())
    }
    pub fn fail(
        &mut self,
        request: &RestoreRequest,
        reason: String,
        area: &Entity<DockArea>,
        cx: &App,
    ) -> bool {
        if !self.current(request, area, cx) {
            return false;
        }
        self.requests
            .get_mut(request.key())
            .expect("matching restore request")
            .failure = Some(reason);
        true
    }
    pub fn retry_target(
        &self,
        key: &PanelKey,
        area: &Entity<DockArea>,
        cx: &App,
    ) -> Result<Target, String> {
        let pending = self.requests.get(key).ok_or("no failed restore")?;
        if pending.failure.is_none() || !Self::live(&pending.request, area, cx) {
            return Err("restore is pending or retired".into());
        }
        Ok(pending.request.target.clone())
    }
    pub fn finish(&mut self, request: &RestoreRequest) {
        if self.same(request) {
            self.requests.remove(request.key());
        }
    }
    pub fn failures(&self, area: &Entity<DockArea>, cx: &App) -> Vec<(RestoreRequest, String)> {
        self.requests
            .values()
            .filter(|pending| Self::live(&pending.request, area, cx))
            .filter_map(|pending| {
                pending
                    .failure
                    .as_ref()
                    .map(|reason| (pending.request.clone(), reason.clone()))
            })
            .collect()
    }
}

type Replacement<'a> = Option<(&'a PanelKey, &'a Arc<dyn BasePanelView>)>;

pub(crate) fn live(
    registry: &PanelRegistry,
    area: &Entity<DockArea>,
    replacement: Replacement<'_>,
    cx: &App,
) -> Result<(DockLayout, bool), String> {
    fn visit(
        registry: &PanelRegistry,
        replacement: Replacement<'_>,
        area: &DockArea,
        live: (&PaneNode, &PanelState),
        seen: &mut HashSet<PanelKey>,
        replaced: &mut bool,
        cx: &App,
    ) -> Result<DockLayout, String> {
        let (node, captured) = live;
        match (node.kind(), &captured.info) {
            (
                PaneRef::Split { axis, children, .. },
                PanelInfo::Stack {
                    sizes,
                    axis: captured_axis,
                },
            ) => {
                if children.len() != sizes.len()
                    || children.len() != captured.children.len()
                    || *captured_axis
                        != match axis {
                            Axis::Horizontal => 0,
                            Axis::Vertical => 1,
                        }
                {
                    return Err("invalid dock split".into());
                }
                let mut layout = match axis {
                    Axis::Horizontal => DockLayout::h_split(),
                    Axis::Vertical => DockLayout::v_split(),
                };
                for ((child, size), captured_child) in
                    children.iter().zip(sizes).zip(&captured.children)
                {
                    layout = layout.child(
                        visit(
                            registry,
                            replacement,
                            area,
                            (child, captured_child),
                            seen,
                            replaced,
                            cx,
                        )?,
                        Some(*size),
                    );
                }
                Ok(layout)
            }
            (PaneRef::Tabs { panels, .. }, PanelInfo::Tabs { active_index }) => {
                if panels.len() != captured.children.len() {
                    return Err("invalid live tab capture".into());
                }
                let mut layout = DockLayout::tabs();
                for (id, captured_leaf) in panels.iter().zip(&captured.children) {
                    let retained = area.panel(*id).ok_or("missing live dock panel")?;
                    let key = registry.decode_key(captured_leaf)?;
                    let selected = if let Some(key) = key {
                        if !seen.insert(key.clone()) {
                            return Err("duplicate dock panel key".into());
                        }
                        replacement.and_then(|(target, view)| (target == &key).then_some(view))
                    } else {
                        None
                    };
                    *replaced |= selected.is_some();
                    layout = layout
                        .panel_view(selected.cloned().unwrap_or_else(|| retained.clone()), cx);
                }
                Ok(layout.active_index(*active_index))
            }
            _ => Err("live dock tree does not match its capture".into()),
        }
    }
    let area = area.read(cx);
    let tree = area
        .layout(DockPlacement::Center)
        .ok_or("missing dock center")?;
    let mut replaced = false;
    // Kit's tree carries declared/last-drag sizes; dump resolves the actual
    // on-screen split sizes. Pair that immutable capture with live PanelIds so
    // rebuilding never resets geometry or substitutes equal unknown instances.
    let captured = area.dump(cx);
    let layout = visit(
        registry,
        replacement,
        area,
        (tree.root(), &captured.center),
        &mut HashSet::new(),
        &mut replaced,
        cx,
    )?;
    Ok((layout, replaced))
}

pub(crate) fn saved(
    registry: &PanelRegistry,
    state: &PanelState,
    cx: &mut App,
) -> Result<DockLayout, String> {
    fn preflight(
        registry: &PanelRegistry,
        state: &PanelState,
        seen: &mut HashSet<PanelKey>,
        depth: usize,
        nodes: &mut usize,
        leaves: &mut usize,
    ) -> Result<(), String> {
        *nodes += 1;
        if depth > 32 || *nodes > 2048 {
            return Err("dock layout exceeds limits".into());
        }
        match &state.info {
            PanelInfo::Stack { sizes, axis } => {
                if state.panel_name != "StackPanel"
                    || sizes.len() != state.children.len()
                    || *axis > 1
                    || sizes
                        .iter()
                        .any(|size| !size.as_f32().is_finite() || *size < px(0.))
                {
                    return Err("invalid dock split".into());
                }
                for child in &state.children {
                    preflight(registry, child, seen, depth + 1, nodes, leaves)?;
                }
            }
            PanelInfo::Tabs { active_index } => {
                if state.panel_name != "TabPanel"
                    || (*active_index >= state.children.len()
                        && !(state.children.is_empty() && *active_index == 0))
                {
                    return Err("invalid dock tab index".into());
                }
                for child in &state.children {
                    *nodes += 1;
                    *leaves += 1;
                    if depth + 1 > 32 || *nodes > 2048 || *leaves > 256 {
                        return Err("dock layout exceeds limits".into());
                    }
                    if let Some(key) = registry.decode_key(child)?
                        && !seen.insert(key)
                    {
                        return Err("duplicate dock panel key".into());
                    }
                }
            }
            PanelInfo::Panel(_) => return Err("dock layout root must be a container".into()),
        }
        Ok(())
    }
    fn build(
        registry: &PanelRegistry,
        state: &PanelState,
        cx: &mut App,
    ) -> Result<DockLayout, String> {
        match &state.info {
            PanelInfo::Stack { sizes, axis } => {
                let mut layout = if *axis == 0 {
                    DockLayout::h_split()
                } else {
                    DockLayout::v_split()
                };
                for (child, size) in state.children.iter().zip(sizes) {
                    layout = layout.child(
                        build(registry, child, cx)?,
                        (*size > px(0.)).then_some(*size),
                    );
                }
                Ok(layout)
            }
            PanelInfo::Tabs { active_index } => {
                let mut layout = DockLayout::tabs();
                for child in &state.children {
                    let key = registry.decode_key(child)?;
                    let view = key
                        .as_ref()
                        .and_then(|key| registry.get(key))
                        .cloned()
                        .unwrap_or_else(|| registry.placeholder(child, key.as_ref(), cx));
                    layout = layout.panel_view(view, cx);
                }
                Ok(layout.active_index(*active_index))
            }
            PanelInfo::Panel(_) => Err("dock layout root must be a container".into()),
        }
    }
    preflight(registry, state, &mut HashSet::new(), 0, &mut 0, &mut 0)?;
    build(registry, state, cx)
}
