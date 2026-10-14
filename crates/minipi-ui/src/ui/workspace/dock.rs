use std::collections::{HashMap, HashSet};

use gpui_kit::component::dock::{
    BasePanel, DockArea, DockLayout, DockPlacement, PanelEvent, PanelInfo, PanelState,
};
use gpui_kit::{
    App, AppContext as _, Context, Empty, Entity, EventEmitter, FocusHandle, Focusable,
    IntoElement, Render, Window,
};

use crate::ui::app::AppView;

use crate::domain::workspace::{
    DecodedPanelPayload, WorkspacePanelPayload, WorkspaceTabKey, WorkspaceTerminalId,
    decode_panel_payload,
};
use crate::ui::files::FilePanel;
use crate::ui::sessions::panel::SessionPanel;
use crate::ui::terminal::panel::TerminalPanel;
use crate::ui::workspace::snapshot::{dock_from_gpui, dock_to_gpui};
use crate::workspaces::dock::{DOCK_STATE_VERSION, DockSnapshot};

mod presentation;
mod skin;
use presentation::{CloseTarget, handle};

/// One selected workspace's recursive center dock. Logical identity stays in
/// `WorkspaceTabKey`; GPUI owns all pane and tab placement.
pub(in crate::ui) struct WorkspaceDock {
    area: Entity<DockArea>,
    panels: HashMap<WorkspaceTabKey, DockPanel>,
    // Known saved leaves awaiting an asynchronously opened resource.
    pending: HashMap<WorkspaceTabKey, Entity<PlaceholderPanel>>,
    unavailable: Vec<Entity<PlaceholderPanel>>,
}

impl AppView {
    fn close_workspace_tab(
        &mut self,
        target: CloseTarget,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.workspace_switch_committing() || self.reject_persisted_mutation_while_closing(cx) {
            return;
        }
        match target {
            CloseTarget::Resource(WorkspaceTabKey::Session { session_id }) => {
                self.request_session_close(&session_id, cx);
            }
            CloseTarget::Resource(WorkspaceTabKey::Subagents { session_id }) => {
                self.close_subagent_panel(&session_id, window, cx);
            }
            CloseTarget::Resource(key @ WorkspaceTabKey::Agent { .. }) => {
                self.close_agent_panel(&key, window, cx);
            }
            CloseTarget::Resource(WorkspaceTabKey::File { path }) => {
                let Some(surface) = self.file_ui.files_surface.clone() else {
                    return;
                };
                let result =
                    surface.update(cx, |surface, cx| surface.request_close(&path, window, cx));
                if result != crate::ui::files::CloseRequest::Ready {
                    self.focus_close_file_panel(&surface, &path, window, cx);
                }
                self.remove_closed_file_tabs(&surface, window, cx);
            }
            CloseTarget::Resource(WorkspaceTabKey::Terminal { terminal_id }) => {
                self.close_terminal(&terminal_id, window, cx);
            }
            CloseTarget::Placeholder(placeholder) => {
                let Some(panel) = placeholder.upgrade() else {
                    return;
                };
                let Some(dock) = self.workspace.workspace_dock.as_mut() else {
                    return;
                };
                if !dock
                    .unavailable
                    .iter()
                    .any(|current| current.entity_id() == panel.entity_id())
                {
                    return;
                }
                dock.unavailable
                    .retain(|current| current.entity_id() != panel.entity_id());
                let key = dock.pending.iter().find_map(|(key, pending)| {
                    (pending.entity_id() == panel.entity_id()).then(|| key.clone())
                });
                if let Some(key) = key {
                    dock.pending.remove(&key);
                    match key {
                        WorkspaceTabKey::Session { session_id } => {
                            self.workspace
                                .restore_pending_sessions
                                .retain(|id| id != &session_id);
                        }
                        WorkspaceTabKey::File { path } => {
                            if let Some(surface) = self.file_ui.files_surface.as_ref() {
                                surface.update(cx, |surface, cx| {
                                    surface.cancel_restored_file(&path, window, cx)
                                });
                            }
                        }
                        WorkspaceTabKey::Terminal { .. }
                        | WorkspaceTabKey::Subagents { .. }
                        | WorkspaceTabKey::Agent { .. } => {}
                    }
                }
                dock.area
                    .update(cx, |area, cx| area.remove_panel(panel, window, cx));
                self.persist_workspace_tab_layout(cx);
                cx.notify();
            }
        }
    }

    pub(in crate::ui) fn persist_workspace_tab_layout(&mut self, cx: &mut Context<Self>) {
        let mut candidate = self.saved.metadata.clone();
        let result = self
            .capture_selected_workspace_snapshot(&mut candidate, cx)
            .and_then(|_| {
                if self.workspace_layout_uses_activated_store() {
                    self.schedule_client_workspace_snapshot(&candidate)?;
                    self.saved.metadata = candidate;
                    Ok(())
                } else {
                    self.schedule_candidate_metadata(candidate)
                }
            });
        if let Err(error) = result {
            self.shell
                .push_banner(format!("Could not save GUI metadata: {error}"));
        }
    }
}

#[derive(Clone)]
enum DockPanel {
    Session(Entity<SessionPanel>),
    Subagents(Entity<crate::ui::workspace::subagents::SubagentDockPanel>),
    File(Entity<FilePanel>),
    Terminal(Entity<TerminalPanel>),
}

impl DockPanel {
    fn add_to(
        &self,
        layout: DockLayout,
        owner: gpui_kit::WeakEntity<AppView>,
        key: WorkspaceTabKey,
        cx: &App,
    ) -> DockLayout {
        match self {
            Self::Session(panel) => {
                layout.panel_view(handle(panel.clone(), owner, CloseTarget::Resource(key)), cx)
            }
            Self::Subagents(panel) => {
                layout.panel_view(handle(panel.clone(), owner, CloseTarget::Resource(key)), cx)
            }
            Self::File(panel) => {
                layout.panel_view(handle(panel.clone(), owner, CloseTarget::Resource(key)), cx)
            }
            Self::Terminal(panel) => {
                layout.panel_view(handle(panel.clone(), owner, CloseTarget::Resource(key)), cx)
            }
        }
    }

    fn id(&self) -> gpui_kit::component::dock::PanelId {
        match self {
            Self::Session(panel) => gpui_kit::component::dock::PanelId::from(panel.entity_id()),
            Self::Subagents(panel) => gpui_kit::component::dock::PanelId::from(panel.entity_id()),
            Self::File(panel) => gpui_kit::component::dock::PanelId::from(panel.entity_id()),
            Self::Terminal(panel) => gpui_kit::component::dock::PanelId::from(panel.entity_id()),
        }
    }
}

/// Preserves an unavailable or future panel's original serialized leaf.
struct PlaceholderPanel {
    state: PanelState,
    focus_handle: FocusHandle,
}

impl EventEmitter<PanelEvent> for PlaceholderPanel {}

impl Focusable for PlaceholderPanel {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl BasePanel for PlaceholderPanel {
    fn panel_name(&self) -> &'static str {
        "UnavailableWorkspacePanel"
    }

    fn closable(&self, _: &App) -> bool {
        false
    }

    fn dump(&self, _: &App) -> PanelState {
        self.state.clone()
    }
}

impl gpui_kit::component::dock::Panel for PlaceholderPanel {
    fn title(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let mut i18n =
            crate::i18n::I18n::new(crate::domain::settings::locale::SupportedLocale::EnUs);
        i18n.tr(
            crate::i18n::message::MessageId::WorkspacePanelUnavailable,
            &[(
                "panel",
                crate::i18n::message::UiValue::Text(self.state.panel_name.clone()),
            )],
        )
    }
}

impl Render for PlaceholderPanel {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        Empty
    }
}

/// Decode the saved tree into retained handles. The pending map is built before
/// mutating the dock, so a malformed leaf cannot leave half a layout installed.
fn restore_layout(
    state: &PanelState,
    panels: &HashMap<WorkspaceTabKey, DockPanel>,
    pending: &mut HashMap<WorkspaceTabKey, Entity<PlaceholderPanel>>,
    unavailable: &mut Vec<Entity<PlaceholderPanel>>,
    seen: &mut HashSet<WorkspaceTabKey>,
    owner: gpui_kit::WeakEntity<AppView>,
    cx: &mut App,
) -> Result<DockLayout, String> {
    match &state.info {
        PanelInfo::Stack { sizes, axis } => {
            if state.panel_name != "StackPanel" || sizes.len() != state.children.len() || *axis > 1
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
                    restore_layout(child, panels, pending, unavailable, seen, owner.clone(), cx)?,
                    (*size > gpui_kit::px(0.)).then_some(*size),
                );
            }
            Ok(layout)
        }
        PanelInfo::Tabs { active_index } => {
            if state.panel_name != "TabPanel"
                || (!state.children.is_empty() && *active_index >= state.children.len())
                || (state.children.is_empty() && *active_index != 0)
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
                let decoded = decode_panel_payload(value).map_err(|error| error.to_string())?;
                let key = match decoded {
                    DecodedPanelPayload::Known(payload) => {
                        if child.panel_name != payload.panel_name() {
                            return Err("workspace panel name does not match payload".into());
                        }
                        Some(payload.key())
                    }
                    DecodedPanelPayload::Unknown { .. } => None,
                };
                if key.as_ref().is_some_and(|key| !seen.insert(key.clone())) {
                    return Err("duplicate workspace tab".into());
                }
                if let Some(panel) = key.as_ref().and_then(|key| panels.get(key)) {
                    layout = panel.add_to(
                        layout,
                        owner.clone(),
                        key.clone().expect("registered panel has a key"),
                        cx,
                    );
                } else {
                    let placeholder = cx.new(|cx| PlaceholderPanel {
                        state: child.clone(),
                        focus_handle: cx.focus_handle(),
                    });
                    if let Some(key) = key {
                        pending.insert(key, placeholder.clone());
                    }
                    let target = CloseTarget::Placeholder(placeholder.downgrade());
                    unavailable.push(placeholder.clone());
                    layout = layout.panel_view(handle(placeholder, owner.clone(), target), cx);
                }
            }
            Ok(layout.active_index(*active_index))
        }
        PanelInfo::Panel(_) => Err("workspace layout root must be a container".into()),
    }
}

impl WorkspaceDock {
    pub(in crate::ui) fn new(window: &mut Window, cx: &mut Context<AppView>) -> Self {
        let area = skin::dock_area(window, cx);
        Self {
            area,
            panels: HashMap::new(),
            pending: HashMap::new(),
            unavailable: Vec::new(),
        }
    }

    pub(in crate::ui) fn area(&self) -> Entity<DockArea> {
        self.area.clone()
    }

    pub(in crate::ui) fn dump(&self, cx: &App) -> DockSnapshot {
        dock_from_gpui(&self.live_dump(cx))
    }

    fn live_dump(&self, cx: &App) -> gpui_kit::component::dock::DockAreaState {
        self.area.read(cx).dump(cx)
    }

    pub(in crate::ui) fn center_has_tabs(&self, cx: &App) -> bool {
        fn has_leaf(state: &PanelState) -> bool {
            match state.info {
                PanelInfo::Panel(_) => true,
                PanelInfo::Stack { .. } | PanelInfo::Tabs { .. } => {
                    state.children.iter().any(has_leaf)
                }
            }
        }
        has_leaf(&self.live_dump(cx).center)
    }

    pub(in crate::ui) fn terminal_slots(&self, cx: &App) -> HashMap<WorkspaceTerminalId, bool> {
        fn visit(node: &PanelState, active: bool, slots: &mut HashMap<WorkspaceTerminalId, bool>) {
            if let PanelInfo::Panel(payload) = &node.info {
                if node.panel_name == crate::domain::workspace::TERMINAL_PANEL_NAME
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
        visit(&self.live_dump(cx).center, true, &mut slots);
        slots
    }

    pub(in crate::ui) fn forget_closed_terminal(&mut self, id: &WorkspaceTerminalId) {
        self.panels.remove(&WorkspaceTabKey::terminal(id.clone()));
    }

    /// Install the validated center with workspace-owned retained panel handles.
    /// Existing resources remain entities; unavailable leaves retain their payload.
    pub(in crate::ui) fn load(
        &mut self,
        state: DockSnapshot,
        window: &mut Window,
        cx: &mut Context<AppView>,
    ) -> Result<(), String> {
        if state.version != Some(DOCK_STATE_VERSION)
            || state.left_dock.is_some()
            || state.right_dock.is_some()
            || state.bottom_dock.is_some()
        {
            return Err("unsupported workspace dock state".into());
        }
        let state = dock_to_gpui(&state);
        let mut pending = HashMap::new();
        let mut unavailable = Vec::new();
        let mut seen = HashSet::new();
        let layout = restore_layout(
            &state.center,
            &self.panels,
            &mut pending,
            &mut unavailable,
            &mut seen,
            cx.weak_entity(),
            cx,
        )?;
        self.area
            .update(cx, |area, cx| area.set_center(layout, window, cx));
        self.pending = pending;
        self.unavailable = unavailable;
        self.panels.retain(|key, _| seen.contains(key));
        Ok(())
    }

    fn add_panel(
        &mut self,
        key: WorkspaceTabKey,
        panel: DockPanel,
        window: &mut Window,
        cx: &mut Context<AppView>,
    ) -> bool {
        if self.panels.contains_key(&key) {
            return false;
        }
        if self.pending.contains_key(&key) {
            // Dump the *live* tree: a user may have moved another tab while
            // this resource was loading. Rebuilding saved state would undo it.
            let current = self.live_dump(cx);
            let mut with_panel = self.panels.clone();
            with_panel.insert(key.clone(), panel);
            let mut pending = HashMap::new();
            let mut unavailable = Vec::new();
            if let Ok(layout) = restore_layout(
                &current.center,
                &with_panel,
                &mut pending,
                &mut unavailable,
                &mut HashSet::new(),
                cx.weak_entity(),
                cx,
            ) {
                self.area
                    .update(cx, |area, cx| area.set_center(layout, window, cx));
                self.panels = with_panel;
                self.pending = pending;
                self.unavailable = unavailable;
                return true;
            }
            // Keep the saved placeholder if reconstruction fails.
            return false;
        }
        let handle = match &panel {
            DockPanel::Session(entity) => handle(
                entity.clone(),
                cx.weak_entity(),
                CloseTarget::Resource(key.clone()),
            ),
            DockPanel::Subagents(entity) => handle(
                entity.clone(),
                cx.weak_entity(),
                CloseTarget::Resource(key.clone()),
            ),
            DockPanel::File(entity) => handle(
                entity.clone(),
                cx.weak_entity(),
                CloseTarget::Resource(key.clone()),
            ),
            DockPanel::Terminal(entity) => handle(
                entity.clone(),
                cx.weak_entity(),
                CloseTarget::Resource(key.clone()),
            ),
        };
        self.area.update(cx, |area, cx| {
            area.add_panel_view(handle, DockPlacement::Center, None, window, cx);
        });
        self.panels.insert(key, panel);
        true
    }

    pub(in crate::ui) fn is_registered(&self, key: &WorkspaceTabKey) -> bool {
        self.panels.contains_key(key)
    }

    pub(super) fn file_keys(&self) -> Vec<WorkspaceTabKey> {
        self.panels
            .keys()
            .filter(|key| matches!(key, WorkspaceTabKey::File { .. }))
            .cloned()
            .collect()
    }

    pub(in crate::ui) fn has_saved_slot(&self, key: &WorkspaceTabKey) -> bool {
        self.pending.contains_key(key)
    }
    pub(in crate::ui) fn saved_agent_keys(
        &self,
        id: &crate::domain::SessionId,
    ) -> Vec<WorkspaceTabKey> {
        self.pending
            .keys()
            .filter(
                |key| matches!(key, WorkspaceTabKey::Agent { session_id, .. } if session_id == id),
            )
            .cloned()
            .collect()
    }

    pub(in crate::ui) fn add_session(
        &mut self,
        key: WorkspaceTabKey,
        panel: Entity<SessionPanel>,
        window: &mut Window,
        cx: &mut Context<AppView>,
    ) -> bool {
        self.add_panel(key, DockPanel::Session(panel), window, cx)
    }

    pub(in crate::ui) fn add_subagents(
        &mut self,
        key: WorkspaceTabKey,
        panel: Entity<crate::ui::workspace::subagents::SubagentDockPanel>,
        window: &mut Window,
        cx: &mut Context<AppView>,
    ) -> bool {
        self.add_panel(key, DockPanel::Subagents(panel), window, cx)
    }

    pub(in crate::ui) fn add_file(
        &mut self,
        key: WorkspaceTabKey,
        panel: Entity<FilePanel>,
        window: &mut Window,
        cx: &mut Context<AppView>,
    ) -> bool {
        self.add_panel(key, DockPanel::File(panel), window, cx)
    }

    pub(in crate::ui) fn add_terminal(
        &mut self,
        key: WorkspaceTabKey,
        panel: Entity<TerminalPanel>,
        window: &mut Window,
        cx: &mut Context<AppView>,
    ) -> bool {
        self.add_panel(key, DockPanel::Terminal(panel), window, cx)
    }

    pub(in crate::ui) fn select(
        &self,
        key: &WorkspaceTabKey,
        window: &mut Window,
        cx: &mut Context<AppView>,
    ) -> bool {
        let Some(panel) = self.panels.get(key) else {
            return false;
        };
        let id = panel.id();
        self.area
            .update(cx, |area, cx| area.select_panel(id, window, cx));
        match panel {
            DockPanel::Session(panel) => {
                panel.update(cx, |panel, cx| panel.focus(window, cx));
            }
            DockPanel::Subagents(panel) => {
                panel.read(cx).focus_handle(cx).focus(window, cx);
            }
            DockPanel::File(panel) => {
                panel.update(cx, |panel, cx| panel.focus_panel(window, cx));
            }
            DockPanel::Terminal(panel) => {
                panel.update(cx, |panel, cx| panel.focus_panel(window, cx));
            }
        }
        true
    }

    pub(in crate::ui) fn remove(
        &mut self,
        key: &WorkspaceTabKey,
        window: &mut Window,
        cx: &mut Context<AppView>,
    ) -> bool {
        let Some(panel) = self.panels.remove(key) else {
            return false;
        };
        match panel {
            DockPanel::Session(panel) => self
                .area
                .update(cx, |area, cx| area.remove_panel(panel, window, cx)),
            DockPanel::Subagents(panel) => self
                .area
                .update(cx, |area, cx| area.remove_panel(panel, window, cx)),
            DockPanel::File(panel) => self
                .area
                .update(cx, |area, cx| area.remove_panel(panel, window, cx)),
            DockPanel::Terminal(panel) => self
                .area
                .update(cx, |area, cx| area.remove_panel(panel, window, cx)),
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::{SessionPanel, WorkspaceDock, WorkspaceTabKey};
    use crate::domain::workspace::WorkspacePanelPayload;
    use crate::domain::{RuntimeState, SessionId, SessionSummary};
    use crate::ui::sessions::resource::SessionResource;
    use crate::workspaces::dock::{
        PanelSnapshot, PanelSnapshotInfo, empty_dock_state, encode_panel_snapshot,
    };
    use crate::workspaces::registry::ProjectIdExt as _;
    use gpui_kit::AppContext as _;
    use gpui_kit::TestAppContext;
    use gpui_kit::test::TestWindowExt as _;
    use std::path::PathBuf;

    #[gpui_kit::test]
    fn rendered_placeholder_close_removes_exact_slot_and_persists_live_layout(
        cx: &mut TestAppContext,
    ) {
        // This manually seeded component fixture paints the real Dock directly.
        // AppView correctly hides it while its synthetic restoration is pending.
        struct PendingDockHost(gpui_kit::Entity<crate::ui::app::AppView>);
        impl gpui_kit::Render for PendingDockHost {
            fn render(
                &mut self,
                _: &mut gpui_kit::Window,
                cx: &mut gpui_kit::Context<Self>,
            ) -> impl gpui_kit::IntoElement {
                use gpui_kit::IntoElement as _;
                self.0
                    .read(cx)
                    .workspace
                    .workspace_dock
                    .as_ref()
                    .map(|dock| dock.area().into_any_element())
                    .unwrap_or_else(|| gpui_kit::Empty.into_any_element())
            }
        }
        crate::ui::test_support::app::init_themed_app(cx);
        let directory = tempfile::tempdir().unwrap();
        let captured = std::rc::Rc::new(std::cell::RefCell::new(None));
        let slot = captured.clone();
        let (_, cx) = cx.add_window_view(move |window, cx| {
            let view = cx.new(|cx| crate::ui::test_support::app::new_isolated_app(window, cx));
            *slot.borrow_mut() = Some(view.clone());
            PendingDockHost(view)
        });
        let view = captured.borrow_mut().take().unwrap();
        let session = SessionId::new("unavailable");
        let key = WorkspaceTabKey::session(session.clone());
        let known = encode_panel_snapshot(&WorkspacePanelPayload::Session(session.clone()));
        let unknown = PanelSnapshot {
            panel_name: "FuturePanel".into(),
            children: Vec::new(),
            info: PanelSnapshotInfo::Panel(serde_json::json!({"kind":"future", "id":"preserve"})),
        };
        let mut state = empty_dock_state();
        state.center = tab(vec![known, unknown.clone(), unknown.clone()], 2);
        let (known_id, unknown_id, stale, workspace_id) = view.update_in(cx, |view, window, cx| {
            use crate::domain::workspace::{ProjectId, ProjectMetadata};
            view.saved.startup_metadata_request = None;
            view.saved.metadata_ready = true;
            view.workspace.workspace_root = Some(directory.path().to_path_buf());
            view.workspace.session_root = Some(directory.path().join("sessions"));
            view.saved.metadata = crate::persistence::UiStateV3::default();
            let workspace_id = view
                .saved
                .metadata
                .register_project(ProjectMetadata {
                    id: ProjectId::from_canonical_root(directory.path()).unwrap(),
                    display_name: "Fixture".into(),
                    description: None,
                })
                .unwrap();
            view.saved
                .metadata
                .select_workspace(Some(workspace_id.clone()))
                .unwrap();
            view.saved
                .metadata
                .assign_session(&workspace_id, session.clone())
                .unwrap();
            view.saved.persistence = Some(crate::persistence::PersistenceCoordinator::new(
                crate::persistence::UiMetadataStore::new(directory.path().join("state.json")),
            ));
            let mut dock = WorkspaceDock::new(window, cx);
            dock.load(state, window, cx).unwrap();
            let known = dock.pending.get(&key).unwrap();
            let stale = known.downgrade();
            let known_id = known.entity_id();
            let unknown_id = dock.unavailable[1].entity_id();
            // `AppView::new` parks the real startup load before this fixture
            // overrides metadata, so the developer's persisted workspace can
            // already have queued restore ids. Clear them so the manual seed
            // below is the only pending session and the close assertion is
            // deterministic rather than dependent on the machine's state.
            view.workspace.restore_pending_sessions.clear();
            view.workspace
                .restore_pending_sessions
                .push(session.clone());
            view.workspace.workspace_dock = Some(dock);
            cx.notify();
            (known_id, unknown_id, stale, workspace_id)
        });
        view.read_with(cx, |view, _| {
            assert_eq!(
                view.workspace.restore_pending_sessions,
                vec![session.clone()]
            );
            assert!(!view.initial_workspace_ready());
        });
        cx.update(|window, cx| {
            window.render_frame(cx);
            assert_eq!(
                window.find(("workspace-tab-close", known_id)).label(),
                Some("Close tab")
            );
            window.click(("workspace-tab-close", known_id), cx);
        });
        cx.run_until_parked();
        assert!(stale.upgrade().is_none());
        view.read_with(cx, |view, cx| {
            let dock = view.workspace.workspace_dock.as_ref().unwrap();
            assert!(!dock.has_saved_slot(&key));
            assert!(view.workspace.restore_pending_sessions.is_empty());
            let live = dock.dump(cx);
            assert_eq!(
                live.center.children[0].children,
                vec![unknown.clone(), unknown.clone()]
            );
            assert_eq!(
                live.center.children[0].info,
                PanelSnapshotInfo::Tabs { active_index: 1 }
            );
            assert_eq!(view.saved.metadata.snapshots[&workspace_id].dock, live);
        });
        cx.update(|window, cx| {
            window.render_frame(cx);
            window.click(("workspace-tab-close", unknown_id), cx);
        });
        cx.run_until_parked();
        view.read_with(cx, |view, cx| {
            let live = view.workspace.workspace_dock.as_ref().unwrap().dump(cx);
            assert_eq!(live.center.children[0].children, vec![unknown.clone()]);
            assert_eq!(view.saved.metadata.snapshots[&workspace_id].dock, live);
        });
        std::fs::write(directory.path().join("late.rs"), "late\n").unwrap();
        let file_id = crate::domain::workspace::WorkspaceFileId::new("late.rs").unwrap();
        let (surface, file_placeholder) = view.update_in(cx, |view, window, cx| {
            let service = crate::files::WorkspaceService::new(directory.path()).unwrap();
            let surface = cx.new(|cx| {
                crate::ui::files::FilesSurface::new_manual(service, "Fixture", [], window, cx)
                    .unwrap()
            });
            view.install_files_surface(surface.clone(), window, cx);
            let mut state = empty_dock_state();
            state.center = tab(
                vec![
                    encode_panel_snapshot(&WorkspacePanelPayload::File(file_id.clone())),
                    unknown.clone(),
                ],
                1,
            );
            let dock = view.workspace.workspace_dock.as_mut().unwrap();
            dock.load(state, window, cx).unwrap();
            let panel = dock
                .pending
                .get(&WorkspaceTabKey::file(file_id.clone()))
                .unwrap();
            let placeholder = (panel.entity_id(), panel.downgrade());
            surface.update(cx, |surface, cx| {
                assert!(surface.restore_file(&file_id, window, cx))
            });
            (surface, placeholder)
        });
        cx.update(|window, cx| {
            window.render_frame(cx);
            window.click(("workspace-tab-close", file_placeholder.0), cx);
        });
        cx.run_until_parked();
        surface.update_in(cx, |surface, window, cx| {
            surface.complete_manual_io(window, cx)
        });
        cx.run_until_parked();
        cx.update(|window, cx| window.render_frame(cx));
        assert!(file_placeholder.1.upgrade().is_none());
        assert!(!surface.read_with(cx, |surface, cx| surface.is_open(&file_id, cx)));
        assert!(surface.read_with(cx, |surface, _| surface.panel(&file_id).is_none()));
        view.read_with(cx, |view, cx| {
            let dock = view.workspace.workspace_dock.as_ref().unwrap();
            assert!(!dock.is_registered(&WorkspaceTabKey::file(file_id.clone())));
            let live = dock.dump(cx);
            assert_eq!(live.center.children[0].children, vec![unknown]);
            assert_eq!(view.saved.metadata.snapshots[&workspace_id].dock, live);
        });
        surface.update_in(cx, |surface, window, cx| {
            surface.open_file(&file_id, window, cx);
            surface.complete_manual_io(window, cx);
        });
        cx.run_until_parked();
        assert!(surface.read_with(cx, |surface, cx| surface.is_open(&file_id, cx)));
    }

    fn tab(children: Vec<PanelSnapshot>, active_index: usize) -> PanelSnapshot {
        PanelSnapshot {
            panel_name: "TabPanel".into(),
            children,
            info: PanelSnapshotInfo::Tabs { active_index },
        }
    }

    #[gpui_kit::test]
    fn center_emptiness_counts_nested_and_unavailable_leaves(cx: &mut TestAppContext) {
        crate::ui::test_support::app::init_themed_app(cx);
        let (view, cx) = cx.add_window_view(crate::ui::test_support::app::new_isolated_app);
        let mut dock = view.update_in(cx, |_, window, cx| WorkspaceDock::new(window, cx));
        assert!(!cx.read(|cx| dock.center_has_tabs(cx)));
        let mut state = empty_dock_state();
        state.center.children = vec![tab(vec![], 0)];
        state.center.info = PanelSnapshotInfo::Stack {
            sizes: vec![200.],
            axis: 0,
        };
        view.update_in(cx, |_, window, cx| {
            dock.load(state.clone(), window, cx).unwrap()
        });
        assert!(!cx.read(|cx| dock.center_has_tabs(cx)));
        let leaf = PanelSnapshot {
            panel_name: "FuturePanel".into(),
            children: vec![],
            info: PanelSnapshotInfo::Panel(serde_json::json!({"kind": "future"})),
        };
        state.center.children = vec![tab(vec![leaf], 0)];
        view.update_in(cx, |_, window, cx| dock.load(state, window, cx).unwrap());
        assert!(cx.read(|cx| dock.center_has_tabs(cx)));
        assert!(dock.panels.is_empty());
    }

    #[gpui_kit::test]
    fn invalid_saved_layout_keeps_the_mounted_center(cx: &mut TestAppContext) {
        crate::ui::test_support::app::init_themed_app(cx);
        let (view, cx) = cx.add_window_view(crate::ui::test_support::app::new_isolated_app);
        let mut dock = view.update_in(cx, |_, window, cx| WorkspaceDock::new(window, cx));
        let before = cx.read(|cx| dock.dump(cx));
        let mut invalid = empty_dock_state();
        invalid.center.children.push(tab(Vec::new(), 1));
        invalid.center.info = PanelSnapshotInfo::Stack {
            sizes: vec![300.],
            axis: 0,
        };
        view.update_in(cx, |_, window, cx| {
            assert!(dock.load(invalid, window, cx).is_err());
        });
        assert_eq!(cx.read(|cx| dock.dump(cx)), before);
    }

    #[gpui_kit::test]
    fn recursive_restore_replaces_a_saved_slot_with_the_retained_panel(cx: &mut TestAppContext) {
        crate::ui::test_support::app::init_themed_app(cx);
        let (view, cx) = cx.add_window_view(crate::ui::test_support::app::new_isolated_app);
        let session_id = SessionId::new("restored-session");
        let key = WorkspaceTabKey::session(session_id.clone());
        let saved = encode_panel_snapshot(&WorkspacePanelPayload::Session(session_id.clone()));
        let unknown = PanelSnapshot {
            panel_name: "FuturePanel".into(),
            children: Vec::new(),
            info: PanelSnapshotInfo::Panel(serde_json::json!({"kind": "future", "id": "next"})),
        };
        let mut state = empty_dock_state();
        state.center.children = vec![
            tab(vec![unknown.clone()], 0),
            PanelSnapshot {
                panel_name: "StackPanel".into(),
                children: vec![
                    tab(vec![saved.clone(), unknown.clone()], 1),
                    tab(
                        vec![PanelSnapshot {
                            panel_name: "OtherFuturePanel".into(),
                            children: Vec::new(),
                            info: PanelSnapshotInfo::Panel(
                                serde_json::json!({"kind": "other", "id": "later"}),
                            ),
                        }],
                        0,
                    ),
                ],
                info: PanelSnapshotInfo::Stack {
                    sizes: vec![230., 180.],
                    axis: 1,
                },
            },
        ];
        state.center.info = PanelSnapshotInfo::Stack {
            sizes: vec![280., 540.],
            axis: 0,
        };
        let mut dock = view.update_in(cx, |_, window, cx| WorkspaceDock::new(window, cx));
        view.update_in(cx, |_, window, cx| {
            dock.load(state.clone(), window, cx).unwrap()
        });
        assert!(!dock.is_registered(&key));
        let initial = cx.read(|cx| dock.dump(cx));
        assert_eq!(initial.center.children[0].children[0], unknown);
        assert_eq!(initial.center.children[1].children[0].children[0], saved);
        assert_eq!(
            initial.center.children[1].children[0].info,
            PanelSnapshotInfo::Tabs { active_index: 1 }
        );

        let summary = SessionSummary {
            id: session_id.clone(),
            session_file: None,
            workspace_root: PathBuf::from("/tmp"),
            name: Some("Retained".into()),
            first_message: None,
            name_display: None,
            last_activity: 0,
            runtime_state: RuntimeState::Dormant,
            unread_activity: false,
        };
        let panel = view.update_in(cx, |_, window, cx| {
            let resource = cx.new(|_| SessionResource::new(summary));
            cx.new(|cx| SessionPanel::new(session_id, resource, window, cx))
        });
        view.update_in(cx, |_, window, cx| {
            assert!(dock.add_session(key.clone(), panel.clone(), window, cx));
            assert!(!dock.add_session(key.clone(), panel.clone(), window, cx));
        });
        assert_eq!(
            dock.panels.get(&key).unwrap().id(),
            gpui_kit::component::dock::PanelId::from(panel.entity_id())
        );
        assert!(!dock.pending.contains_key(&key));
        let restored = cx.read(|cx| dock.dump(cx));
        assert_eq!(restored.center.children[0].children[0], unknown);
        assert_eq!(restored.center.children[1].children[0].children[0], saved);
        assert_eq!(
            restored.center.children[1].children[0].info,
            PanelSnapshotInfo::Tabs { active_index: 1 }
        );
        assert_eq!(
            restored.center.children[1].info,
            state.center.children[1].info
        );
    }
}
