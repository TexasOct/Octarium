//! One live Kit area, retained registry and shared close-admission protocol.
mod empty;
pub(crate) mod placeholder;
pub(crate) mod restore;
pub(crate) mod skin;
pub(crate) mod strip;
use std::sync::Arc;

pub use empty::center_placeholder_card;
use gpui_kit::{
    AnyView, App, AppContext as _, Entity, SharedString, Window,
    component::dock::{DockArea, DockAreaState, DockPlacement, InsertTarget, NodeId, PaneRef},
};
use octarium_domain::workspace::DOCK_STATE_VERSION;
use skin::HostedTabRow;
use strip::DockTabStrip;

use crate::{
    CloseRequest, CloseResolution, CloseSink, DockActions, MaterialDockSkin, PanelKey,
    PanelPresentation, PanelRegistration, PanelRegistry, RestoreOutcome, RestoreReport,
    RestoreRequest,
    close::{CloseProtocol, Target},
    panel,
};

/// Resource acquisition, dirty decisions and final settlement stay caller-owned.
pub struct DockHost {
    area: Entity<DockArea>,
    surface: Option<Entity<empty::DockSurface>>,
    registry: PanelRegistry,
    close: Arc<CloseProtocol>,
    unavailable: PanelPresentation,
    restoring: restore::PendingRestores,
    actions: DockActions,
    hosted_row: HostedTabRow,
    tab_strip: Option<Entity<DockTabStrip>>,
}

impl DockHost {
    /// The ordinary host constructor owns Kit construction and Material skin.
    pub fn new<C: gpui_kit::AppContext>(
        id: impl Into<SharedString>,
        registry: PanelRegistry,
        actions: DockActions,
        window: &mut Window,
        cx: &mut C,
    ) -> Self {
        let id = id.into();
        let hosted_row = HostedTabRow::default();
        let skinned_row = hosted_row.clone();
        let area = cx.new(|cx| {
            DockArea::new(id, Some(DOCK_STATE_VERSION), window, cx)
                .with_renderer(MaterialDockSkin::hosting(actions.clone(), skinned_row, cx))
        });
        let surface = cx.new(|cx| empty::DockSurface::new(area.clone(), actions.clone(), cx));
        let mut host = Self::from_area(area, registry).with_hosted_row(hosted_row, actions);
        host.surface = Some(surface);
        host
    }

    /// A host that draws the center root group's tab row itself — in the
    /// window's top band, say — installs it here. The dock then stops painting
    /// that one row and keeps painting every other one; the row itself keeps
    /// the group's own selection, drag, drop, close and zoom behaviour because
    /// it renders from the live group context.
    pub fn tab_strip(&mut self, cx: &mut App) -> Entity<DockTabStrip> {
        if let Some(strip) = &self.tab_strip {
            return strip.clone();
        }
        self.hosted_row.install();
        let strip = cx.new(|cx| DockTabStrip::new(self.area.clone(), self.actions.clone(), cx));
        self.tab_strip = Some(strip.clone());
        self.refresh_presentation(cx);
        strip
    }

    fn with_hosted_row(mut self, hosted_row: HostedTabRow, actions: DockActions) -> Self {
        self.hosted_row = hosted_row;
        self.actions = actions;
        self
    }

    pub fn from_area(area: Entity<DockArea>, mut registry: PanelRegistry) -> Self {
        let close = Arc::new(CloseProtocol::new(&area, registry.scope()));
        let weak = Arc::downgrade(&close);
        let unavailable = PanelPresentation::default();
        let labels = unavailable.clone();
        registry.set_placeholder_builder(move |state, key, cx| {
            let panel = cx.new(|cx| placeholder::PlaceholderPanel {
                state: state.clone(),
                focus_handle: cx.focus_handle(),
            });
            panel::unavailable(
                panel,
                key.cloned(),
                labels.clone(),
                &weak.upgrade().expect("live placeholder host"),
                cx,
            )
        });
        Self {
            area,
            surface: None,
            registry,
            close,
            unavailable,
            restoring: restore::PendingRestores::default(),
            actions: DockActions::default(),
            hosted_row: HostedTabRow::default(),
            tab_strip: None,
        }
    }

    pub fn set_close_sink(&self, sink: Arc<CloseSink>, cx: &mut App) {
        self.close.set_sink(sink);
        self.area.update(cx, |_, cx| cx.notify());
    }

    /// Invalidate presentation after caller-owned locale/title changes.
    pub fn refresh_presentation(&self, cx: &mut App) {
        self.area.update(cx, |_, cx| cx.notify());
    }

    /// The center's single tab group, or its empty root before the first page.
    /// An empty root is a live insertion target only while the center is empty.
    /// A center with multiple groups has no single host-level target.
    pub fn center_target(&self, cx: &App) -> Option<NodeId> {
        let area = self.area.read(cx);
        skin::center_tabs_node(area).or_else(|| {
            area.is_empty(DockPlacement::Center, cx)
                .then(|| {
                    area.layout(DockPlacement::Center)
                        .map(|tree| tree.root().id())
                })
                .flatten()
        })
    }

    /// Resolve a keyboard creation command against the focused center panel.
    /// Outside panel content, prefer the single center group (or empty root),
    /// then the first visible group in a split. Callers still validate admission.
    pub fn creation_target(&self, window: &Window, cx: &App) -> Option<NodeId> {
        let area = self.area.read(cx);
        let tree = area.layout(DockPlacement::Center)?;
        let focused = tree.panels().find(|id| {
            area.panel(*id).is_some_and(|panel| {
                panel.visible(cx) && panel.focus_handle(cx).contains_focused(window, cx)
            })
        });
        focused
            .and_then(|id| tree.find_panel_node(id))
            .or_else(|| self.center_target(cx))
            .or_else(|| {
                tree.panels()
                    .find(|id| area.panel(*id).is_some_and(|panel| panel.visible(cx)))
                    .and_then(|id| tree.find_panel_node(id))
            })
    }

    pub fn registry(&self) -> &PanelRegistry {
        &self.registry
    }

    /// Release an exact detached registration after its original owner settles
    /// resource retirement. Mounted pages must use the close protocol instead.
    /// This operation performs no resource cleanup or shutdown.
    pub fn retire_detached(&mut self, registration: &PanelRegistration, cx: &App) -> bool {
        if !self.registry.get(&registration.key).is_some_and(|view| {
            Arc::ptr_eq(view, &registration.view)
                && self.area.read(cx).panel(view.panel_id(cx)).is_none()
        }) {
            return false;
        }
        self.registry.remove(&registration.key);
        self.prune(cx);
        true
    }
    pub fn unavailable_presentation(&self) -> &PanelPresentation {
        &self.unavailable
    }
    pub fn mount(&self) -> AnyView {
        self.area.clone().into()
    }

    /// Center-only workspace surface, including the empty creation launcher.
    pub fn mount_surface(&self) -> AnyView {
        self.surface.as_ref().map_or_else(
            || self.area.clone().into(),
            |surface| surface.clone().into(),
        )
    }
    pub fn capture(&self, cx: &App) -> DockAreaState {
        self.area.read(cx).dump(cx)
    }

    pub fn select(&self, key: &PanelKey, window: &mut Window, cx: &mut App) -> bool {
        let Some(view) = self.registry.get(key) else {
            return false;
        };
        let id = view.panel_id(cx);
        if !self
            .area
            .read(cx)
            .panel(id)
            .is_some_and(|current| Arc::ptr_eq(current, view))
        {
            return false;
        }
        self.area
            .update(cx, |area, cx| area.select_panel(id, window, cx));
        view.focus_handle(cx).focus(window, cx);
        true
    }

    pub fn open(
        &mut self,
        registration: PanelRegistration,
        window: &mut Window,
        cx: &mut App,
    ) -> Result<bool, String> {
        self.open_target(registration, None, window, cx)
    }

    /// Insert a new page in the original live header target. An already-open
    /// page is selected in its retained location; it is never moved as a duplicate.
    pub fn open_at(
        &mut self,
        registration: PanelRegistration,
        target: NodeId,
        window: &mut Window,
        cx: &mut App,
    ) -> Result<bool, String> {
        self.open_target(registration, Some(target), window, cx)
    }

    /// UI liveness preflight for the caller before its own resource admission.
    /// This does not authorize any backend resource operation.
    pub fn has_target(&self, target: NodeId, cx: &App) -> bool {
        if self.area.read(cx).is_empty(DockPlacement::Center, cx)
            && self.center_target(cx) == Some(target)
        {
            return true;
        }
        let mut found = false;
        if let Some(tree) = self.area.read(cx).layout(DockPlacement::Center) {
            tree.root().walk(&mut |node| {
                found |= node.id() == target && matches!(node.kind(), PaneRef::Tabs { .. })
            });
        }
        found
    }

    fn attach(
        &self,
        view: Arc<dyn gpui_kit::component::dock::BasePanelView>,
        target: Option<NodeId>,
        window: &mut Window,
        cx: &mut App,
    ) {
        self.area.update(cx, |area, cx| {
            // Kit inserts into the first tab group before we move to the
            // captured target. Removing that temporary active tab otherwise
            // selects a neighbour instead of the source's original tab.
            let previous = target.and_then(|target| {
                let tree = area.layout(DockPlacement::Center)?;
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
            let empty_target = area.is_empty(DockPlacement::Center, cx)
                && area
                    .layout(DockPlacement::Center)
                    .is_some_and(|tree| Some(tree.root().id()) == target);
            let id = view.panel_id(cx);
            area.add_panel_view(view, DockPlacement::Center, None, window, cx);
            if let Some(node) = target.filter(|_| !empty_target) {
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
    }

    fn open_target(
        &mut self,
        registration: PanelRegistration,
        target: Option<NodeId>,
        window: &mut Window,
        cx: &mut App,
    ) -> Result<bool, String> {
        let area = self.area.read(cx);
        if area.layout(DockPlacement::Center).is_some_and(|tree| {
            tree.panels().any(|id| {
                area.panel(id)
                    .and_then(|view| panel::target(view, cx))
                    .is_some_and(|target| {
                        target.key.as_ref() == Some(&registration.key)
                            && self.close.is_closing(target.panel)
                    })
            })
        }) {
            return Err("dock admission target is closing".into());
        }
        if let Some(view) = self.registry.get(&registration.key) {
            let retained = view.clone();
            panel::bind(&retained, &self.close, cx)?;
            if self.select(&registration.key, window, cx) {
                return Ok(false);
            }
            if target.is_some_and(|target| !self.has_target(target, cx)) {
                return Err("dock insertion target is retired".into());
            }
            self.prune(cx);
            self.attach(retained, target, window, cx);
            self.select(&registration.key, window, cx);
            return Ok(true);
        }
        if target.is_some_and(|target| !self.has_target(target, cx)) {
            return Err("dock insertion target is retired".into());
        }
        if self
            .registry
            .decode_key(&registration.view.dump(cx))?
            .as_ref()
            != Some(&registration.key)
        {
            return Err("registration identity does not match its leaf".into());
        }
        panel::bind(&registration.view, &self.close, cx)?;
        self.registry.register_in_live_layout(
            registration.key.clone(),
            registration.view.clone(),
            &self.area,
            window,
            cx,
        )?;
        if self
            .area
            .read(cx)
            .panel(registration.view.panel_id(cx))
            .is_none()
        {
            self.attach(registration.view.clone(), target, window, cx);
            self.select(&registration.key, window, cx);
        }
        self.prune(cx);
        Ok(true)
    }

    /// Exact retained registration identity, independent of live placement.
    /// An owner may forget its settlement record only after this registration
    /// is gone; a different registration with the same key remains unrelated.
    pub fn is_retained(&self, registration: &PanelRegistration) -> bool {
        self.registry
            .get(&registration.key)
            .is_some_and(|view| Arc::ptr_eq(view, &registration.view))
    }

    /// Exact registration liveness; absence permits owner-directed retirement,
    /// never implicit resource release.
    pub fn is_mounted(&self, registration: &PanelRegistration, cx: &App) -> bool {
        panel::target(&registration.view, cx).is_some_and(|target| self.current(&target, cx))
    }

    /// Test the original pending slot before admitting feature acquisition.
    /// A pending close keeps this identity alive but temporarily blocks adoption.
    pub fn is_restore_current(&self, request: &RestoreRequest, cx: &App) -> bool {
        request.host == self.close.identity && self.restoring.current(request, &self.area, cx)
    }

    /// Original slot admission including a pending close fence. Callers may
    /// retain a live blocked request and retry it after cancellation.
    pub fn can_complete_restore(&self, request: &RestoreRequest, cx: &App) -> bool {
        self.is_restore_current(request, cx) && !self.close.is_closing(request.target.panel)
    }

    pub fn request_close(
        &self,
        registration: &PanelRegistration,
        cx: &App,
    ) -> Option<CloseRequest> {
        let target = panel::target(&registration.view, cx)?;
        if !self.current(&target, cx) {
            return None;
        }
        self.close.admit(target, cx)
    }

    fn current(&self, target: &Target, cx: &App) -> bool {
        target.current_in(&self.area, cx)
            && (target.unavailable
                || target.key.as_ref().is_some_and(|key| {
                    self.registry
                        .get(key)
                        .is_some_and(|view| Arc::ptr_eq(view, &target.view))
                }))
    }

    /// Revalidate the captured request before dispatching owner side effects.
    pub fn is_close_current(&self, request: &CloseRequest, cx: &App) -> bool {
        self.close.contains(request) && self.current(&request.target, cx)
    }

    pub fn resolve_close(
        &mut self,
        request: &CloseRequest,
        resolution: CloseResolution,
        window: &mut Window,
        cx: &mut App,
    ) -> bool {
        if !self.close.contains(request) {
            return false;
        }
        if !self.current(&request.target, cx) {
            self.close.finish(request);
            return false;
        }
        if resolution == CloseResolution::Pending {
            return true;
        }
        self.close.finish(request);
        if resolution == CloseResolution::Accepted {
            (request.target.remove)(&self.area, window, cx);
            if !request.target.unavailable
                && let Some(key) = request.key()
            {
                self.registry.remove(key);
            }
            self.prune(cx);
        }
        true
    }

    /// Run owner canonical validation and full UI preflight before factories.
    /// Factories are bound to their feature's actual acquisition context.
    pub fn restore<V>(
        &mut self,
        state: &DockAreaState,
        validate: V,
        window: &mut Window,
        cx: &mut App,
    ) -> Result<RestoreReport, String>
    where
        V: FnOnce(&DockAreaState) -> Result<(), String>,
    {
        if state.version != Some(DOCK_STATE_VERSION)
            || state.left_dock.is_some()
            || state.right_dock.is_some()
            || state.bottom_dock.is_some()
        {
            return Err("unsupported dock state".into());
        }
        validate(state)?;
        let layout = self.registry.restore(&state.center, cx)?;
        self.area
            .update(cx, |area, cx| area.set_center(layout, window, cx));
        self.prune(cx);
        let targets = {
            let area = self.area.read(cx);
            area.layout(DockPlacement::Center)
                .ok_or("missing dock center")?
                .panels()
                .filter_map(|id| panel::target(area.panel(id)?, cx))
                .filter(|target| {
                    target.unavailable
                        && target.key.as_ref().is_some_and(|key| {
                            self.registry.get(key).is_none()
                                && self.registry.factory(key.kind()).is_some()
                        })
                })
                .collect::<Vec<_>>()
        };
        let mut report = RestoreReport::default();
        for target in targets {
            let key = target.key.clone().expect("registered factory target");
            if let Err(reason) = self.run_factory(target, &mut report, window, cx) {
                report.admission_errors.push((key, reason));
            }
        }
        Ok(report)
    }

    fn prune(&mut self, cx: &App) {
        self.close.prune(cx);
        self.restoring.prune(&self.area, cx);
    }

    fn run_factory(
        &mut self,
        target: Target,
        report: &mut RestoreReport,
        window: &mut Window,
        cx: &mut App,
    ) -> Result<(), String> {
        self.prune(cx);
        if !target.current_in(&self.area, cx) || target.view.dump(cx) != target.saved {
            return Err("restore target is retired".into());
        }
        if self.close.is_closing(target.panel) {
            return Err("restore target is closing".into());
        }
        let key = target.key.as_ref().ok_or("unregistered restore target")?;
        let factory = self
            .registry
            .factory(key.kind())
            .ok_or("no registered factory")?;
        let request = self.restoring.begin(self.close.identity, target)?;
        match factory(request.clone(), window, cx) {
            RestoreOutcome::Ready(registration) => {
                if let Err(registration) = self.complete_restore(&request, registration, window, cx)
                {
                    report.rejected.push((request, registration));
                }
            }
            RestoreOutcome::Pending => {}
            RestoreOutcome::Unavailable(reason) => {
                self.fail_restore(&request, reason, cx);
            }
        }
        self.prune(cx);
        Ok(())
    }

    /// A rejected result is returned intact so its original owner can settle it.
    /// Pending close temporarily refuses adoption; cancellation permits retrying
    /// the same original completion without launching more feature work.
    pub fn complete_restore(
        &mut self,
        request: &RestoreRequest,
        registration: PanelRegistration,
        window: &mut Window,
        cx: &mut App,
    ) -> Result<(), PanelRegistration> {
        if request.host != self.close.identity
            || !self.restoring.current(request, &self.area, cx)
            || self.close.is_closing(request.target.panel)
            || request.key() != registration.key()
            || self.registry.get(request.key()).is_some()
        {
            return Err(registration);
        }
        let transfer_focus = request.target.view.focus_handle(cx).is_focused(window);
        let focus = registration.view.focus_handle(cx);
        if self.open(registration.clone(), window, cx).is_err() {
            return Err(registration);
        }
        if transfer_focus {
            focus.focus(window, cx);
        }
        self.restoring.finish(request);
        Ok(())
    }

    /// The owner reports settled failure; no cancellation or shutdown is inferred.
    pub fn fail_restore(
        &mut self,
        request: &RestoreRequest,
        reason: impl Into<String>,
        cx: &mut App,
    ) -> bool {
        if request.host != self.close.identity {
            return false;
        }
        let failed = self.restoring.fail(request, reason.into(), &self.area, cx);
        if failed {
            self.refresh_presentation(cx);
        }
        failed
    }

    pub fn restore_failures(&self, cx: &App) -> Vec<(RestoreRequest, String)> {
        self.restoring.failures(&self.area, cx)
    }

    pub fn retry_restore(
        &mut self,
        key: &PanelKey,
        window: &mut Window,
        cx: &mut App,
    ) -> Result<RestoreReport, String> {
        self.prune(cx);
        let target = self.restoring.retry_target(key, &self.area, cx)?;
        let mut report = RestoreReport::default();
        self.run_factory(target, &mut report, window, cx)?;
        Ok(report)
    }

    pub fn rebuild(&mut self, window: &mut Window, cx: &mut App) -> Result<(), String> {
        let layout = self.registry.restore_live(&self.area, cx)?;
        self.area
            .update(cx, |area, cx| area.set_center(layout, window, cx));
        self.prune(cx);
        Ok(())
    }
}
