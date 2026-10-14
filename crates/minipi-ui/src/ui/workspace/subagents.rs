//! Composition and placement of retained session-scoped Subagents surfaces.
use crate::ui::subagents::browser::{ConversationSource, SubagentsBrowser};
use crate::{
    domain::{
        SessionId,
        workspace::{
            AGENT_PANEL_NAME, SUBAGENTS_PANEL_NAME, WorkspacePanelPayload, WorkspaceTabKey,
        },
    },
    i18n::{I18n, message::MessageId},
    theme,
    ui::{
        app::AppView,
        components::{
            controls::icon_action,
            pane_tabs::{pane_header, pane_tab, pane_tab_icon, pane_tabs},
        },
        subagents::SubagentsSurface,
    },
};
use gpui_kit::component::{
    ActiveTheme as _, Icon, IconName, Selectable as _, StyledExt as _, WindowExt as _,
    button::{ButtonCustomVariant, ButtonVariants as _},
    dock::{BasePanel, Panel, PanelEvent, PanelState},
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    App, AppContext as _, Context, Entity, EventEmitter, FocusHandle, Focusable,
    InteractiveElement as _, IntoElement, ParentElement as _, Render, Styled as _, Subscription,
    TestSupportExt as _, WeakEntity, Window, div, px, relative,
};
use minipi_domain::session::subagents::observation::ObservationIdentity;
use std::{collections::HashMap, rc::Rc};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::ui) enum SubagentPlacement {
    Dock,
    Sidebar,
    Floating,
}

#[derive(Default)]
pub(in crate::ui) struct SubagentUiState {
    pub(in crate::ui) surfaces: HashMap<SessionId, Entity<SubagentsSurface>>,
    pub(in crate::ui) browsers: HashMap<SessionId, Entity<SubagentsBrowser>>,
    pub(in crate::ui) agent_surfaces: HashMap<WorkspaceTabKey, Entity<SubagentsSurface>>,
    observations: HashMap<SessionId, Subscription>,
    workspace: Option<crate::domain::workspace::WorkspaceId>,
    pub(in crate::ui) sidebar_selected: bool,
    sidebar_empty_owner: Option<SessionId>,
    sidebar_session: Option<SessionId>,
    floating: Option<SessionId>,
    automatic_float: bool,
    restore_focus: Option<FocusHandle>,
}

impl AppView {
    fn subagent_sources(&self, cx: &App) -> Vec<ConversationSource> {
        self.saved
            .metadata
            .active_workspace
            .as_ref()
            .and_then(|id| self.saved.metadata.workspaces.get(id))
            .map(|workset| {
                workset
                    .session_ids
                    .iter()
                    .filter(|id| {
                        let key = WorkspaceTabKey::session((*id).clone());
                        self.workspace.workspace_dock.as_ref().is_some_and(|dock| {
                            dock.is_registered(&key) || dock.has_saved_slot(&key)
                        })
                    })
                    .map(|id| {
                        let title = self
                            .summary_for(id, cx)
                            .and_then(|summary| {
                                summary
                                    .name_display
                                    .map(|name| name.to_string())
                                    .or(summary.name)
                                    .or(summary.first_message.map(|text| text.to_string()))
                            })
                            .unwrap_or_else(|| id.0.clone());
                        let loading =
                            self.session_ui.sessions.as_ref().is_some_and(|owner| {
                                owner.borrow().observation_history_loading(id)
                            });
                        ConversationSource {
                            id: id.clone(),
                            title,
                            surface: self.subagent_ui.surfaces.get(id).cloned(),
                            loading,
                        }
                    })
                    .collect()
            })
            .unwrap_or_default()
    }

    fn ensure_subagents_browser(
        &mut self,
        id: &SessionId,
        placement: SubagentPlacement,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Entity<SubagentsBrowser>> {
        if let Some(browser) = self.subagent_ui.browsers.values().next() {
            browser.update(cx, |browser, cx| browser.set_placement(id, placement, cx));
            return Some(browser.clone());
        }
        let workspace = self.saved.metadata.active_workspace.clone()?;
        let sources = self.subagent_sources(cx);
        let owner = cx.weak_entity();
        let browser =
            cx.new(|cx| SubagentsBrowser::new(id.clone(), workspace, owner, sources, window, cx));
        browser.update(cx, |browser, cx| browser.set_placement(id, placement, cx));
        self.subagent_ui
            .browsers
            .insert(id.clone(), browser.clone());
        Some(browser)
    }

    pub(in crate::ui) fn hydrate_subagent_scope(
        &mut self,
        scope: Option<SessionId>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.workspace_switch_committing() || self.is_closing() {
            return;
        }
        let Some(workspace) = self.saved.metadata.active_workspace.clone() else {
            return;
        };
        let sources = self.subagent_sources(cx);
        for id in sources
            .into_iter()
            .map(|source| source.id)
            .filter(|id| scope.as_ref().is_none_or(|selected| selected == id))
        {
            if self.session_resource(&id).is_some() {
                continue;
            }
            let summary = self.summary_for(&id, cx).or_else(|| {
                let record = self
                    .saved
                    .metadata
                    .snapshots
                    .get(&workspace)?
                    .sessions
                    .get(&id)?;
                let session_file = match &record.history {
                    crate::workspaces::dock::SessionHistoryState::Saved(path) => Some(path.clone()),
                    crate::workspaces::dock::SessionHistoryState::Pathless => None,
                    crate::workspaces::dock::SessionHistoryState::Unknown => return None,
                };
                Some(crate::domain::SessionSummary {
                    id: id.clone(),
                    session_file,
                    workspace_root: self.workspace.workspace_root.clone()?,
                    name: record.name.clone(),
                    name_display: None,
                    first_message: None,
                    last_activity: 0,
                    runtime_state: crate::domain::RuntimeState::Dormant,
                    unread_activity: false,
                })
            });
            if let Some(summary) = summary
                && let Some(owner) = self.session_ui.sessions.as_ref()
            {
                // Read saved history through the owning backend; this neither starts Pi nor mounts a Stream.
                owner.borrow_mut().open_retained(summary, window, cx);
            }
        }
        self.reconcile_subagents(window, cx);
        cx.notify();
    }

    pub(in crate::ui) fn open_agent_panel(
        &mut self,
        id: &SessionId,
        identity: ObservationIdentity,
        label: String,
        select: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.workspace_switch_committing() || self.is_closing() {
            return;
        }
        let Some(workspace) = self.saved.metadata.active_workspace.as_ref() else {
            return;
        };
        if self.saved.metadata.session_owner(id) != Some(workspace) {
            return;
        }
        if identity.owner_session_uuid != id.0 {
            return;
        }
        let Some(controller) = self.session_ui.sessions.clone() else {
            return;
        };
        let Some(resource) = controller.borrow().resource(id).cloned() else {
            return;
        };
        let key = WorkspaceTabKey::agent(id.clone(), identity.clone());
        if self
            .workspace
            .workspace_dock
            .as_ref()
            .is_some_and(|dock| dock.is_registered(&key))
        {
            if select && let Some(dock) = self.workspace.workspace_dock.as_ref() {
                dock.select(&key, window, cx);
            }
            return;
        }
        let surface = if let Some(surface) = self.subagent_ui.agent_surfaces.get(&key) {
            surface.clone()
        } else {
            let weak = Rc::downgrade(&controller);
            let surface = cx.new(|cx| {
                SubagentsSurface::new_agent(
                    id.clone(),
                    resource,
                    weak,
                    identity.clone(),
                    window,
                    cx,
                )
            });
            self.subagent_ui
                .agent_surfaces
                .insert(key.clone(), surface.clone());
            surface
        };
        let owner = cx.weak_entity();
        let panel = cx.new(|_| SubagentDockPanel {
            id: id.clone(),
            surface,
            owner,
            browser: None,
            agent: Some((identity, label)),
        });
        if let Some(dock) = self.workspace.workspace_dock.as_mut() {
            dock.add_subagents(key.clone(), panel, window, cx);
            if select {
                dock.select(&key, window, cx);
            }
        }
        if select {
            self.persist_workspace_tab_layout(cx);
        }
        cx.notify();
    }

    pub(in crate::ui) fn close_agent_panel(
        &mut self,
        key: &WorkspaceTabKey,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(dock) = self.workspace.workspace_dock.as_mut() {
            dock.remove(key, window, cx);
        }
        if let Some(surface) = self.subagent_ui.agent_surfaces.get(key) {
            surface.update(cx, |surface, cx| surface.set_agent_active(false, cx));
        }
        self.persist_workspace_tab_layout(cx);
        cx.notify();
    }
    pub(in crate::ui) fn restore_subagent_panel(
        &mut self,
        id: &SessionId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.sync_subagent_workspace(window, cx);
        let agents = self
            .workspace
            .workspace_dock
            .as_ref()
            .map(|dock| dock.saved_agent_keys(id))
            .unwrap_or_default();
        for key in agents {
            if let WorkspaceTabKey::Agent { identity, .. } = key {
                let label = identity.node_id.clone();
                self.open_agent_panel(id, identity, label, false, window, cx);
            }
        }
        let key = WorkspaceTabKey::subagents(id.clone());
        if !self
            .workspace
            .workspace_dock
            .as_ref()
            .is_some_and(|dock| dock.has_saved_slot(&key))
        {
            return;
        }
        let Some(surface) = self.ensure_subagents_surface(id, cx) else {
            return;
        };
        let browser = self.ensure_subagents_browser(id, SubagentPlacement::Dock, window, cx);
        let owner = cx.weak_entity();
        let panel = cx.new(|_| SubagentDockPanel {
            id: id.clone(),
            surface,
            owner,
            browser,
            agent: None,
        });
        if let Some(dock) = self.workspace.workspace_dock.as_mut() {
            dock.add_subagents(key, panel, window, cx);
        }
    }
    pub(in crate::ui) fn prune_subagent_slots(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let owners = self
            .saved
            .metadata
            .active_workspace
            .as_ref()
            .and_then(|id| self.saved.metadata.workspaces.get(id))
            .map(|workset| workset.session_ids.clone())
            .unwrap_or_default();
        if let Some(dock) = self.workspace.workspace_dock.as_mut() {
            let mut state = dock.dump(cx);
            let before = state.clone();
            crate::workspaces::dock::prune_subagent_panels(&mut state, |id| owners.contains(id));
            if state != before {
                let _ = dock.load(state, window, cx);
            }
        }
    }
    pub(in crate::ui) fn ensure_subagents_surface(
        &mut self,
        id: &SessionId,
        cx: &mut Context<Self>,
    ) -> Option<Entity<SubagentsSurface>> {
        if let Some(surface) = self.subagent_ui.surfaces.get(id) {
            return Some(surface.clone());
        }
        let controller = self.session_ui.sessions.as_ref()?.clone();
        let resource = controller.borrow().resource(id)?.clone();
        let weak = Rc::downgrade(&controller);
        let surface = cx.new(|cx| SubagentsSurface::new(id.clone(), resource, weak, cx));
        let owner = cx.weak_entity();
        let workspace = self.saved.metadata.active_workspace.clone();
        surface.update(cx, |surface, _| {
            surface.set_open_agent_sink(Rc::new(move |id, identity, label, window, cx| {
                let _ = owner.update(cx, |view, cx| {
                    if view.saved.metadata.active_workspace == workspace {
                        view.open_agent_panel(id, identity.clone(), label, true, window, cx);
                    }
                });
            }))
        });
        let mut available = surface.read(cx).available();
        let observation = cx.observe(&surface, move |_, surface, cx| {
            let current = surface.read(cx).available();
            if current != available {
                available = current;
                cx.notify();
            }
        });
        self.subagent_ui
            .observations
            .insert(id.clone(), observation);
        self.subagent_ui
            .surfaces
            .insert(id.clone(), surface.clone());
        Some(surface)
    }
    pub(in crate::ui) fn selected_subagents(
        &self,
        cx: &App,
    ) -> Option<(SessionId, Entity<SubagentsSurface>)> {
        let workspace = self.saved.metadata.active_workspace.as_ref()?;
        let id = self
            .session_ui
            .catalog
            .selected
            .as_ref()
            .filter(|id| self.saved.metadata.session_owner(id) == Some(workspace))
            .or_else(|| {
                self.saved
                    .metadata
                    .workspaces
                    .get(workspace)?
                    .session_ids
                    .iter()
                    .find(|id| self.subagent_ui.surfaces.contains_key(*id))
            })?;
        if self.saved.metadata.session_owner(id) != Some(workspace) {
            return None;
        }
        let surface = self.subagent_ui.surfaces.get(id)?.clone();
        let _ = cx;
        Some((id.clone(), surface))
    }
    pub(in crate::ui) fn place_subagents(
        &mut self,
        id: SessionId,
        placement: SubagentPlacement,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.workspace_switch_committing() || self.is_closing() {
            return;
        }
        let Some(workspace) = self.saved.metadata.active_workspace.as_ref() else {
            return;
        };
        if self.saved.metadata.session_owner(&id) != Some(workspace) {
            return;
        }
        self.sync_subagent_workspace(window, cx);
        if placement == SubagentPlacement::Floating
            && self.subagent_ui.floating.is_none()
            && (window.has_active_sheet(cx) || window.has_active_dialog(cx))
        {
            return;
        }
        let Some(surface) = self.ensure_subagents_surface(&id, cx) else {
            return;
        };
        let browser = self.ensure_subagents_browser(&id, placement, window, cx);
        self.dismiss_subagent_float(window, cx);
        if let Some(previous) = self.subagent_ui.sidebar_session.take()
            && previous != id
            && let Some(surface) = self.subagent_ui.surfaces.get(&previous)
        {
            surface.update(cx, |surface, cx| surface.suspend_inspection(cx));
        }
        let key = WorkspaceTabKey::subagents(id.clone());
        if placement != SubagentPlacement::Dock
            && let Some(dock) = self.workspace.workspace_dock.as_mut()
        {
            dock.remove(&key, window, cx);
        }
        match placement {
            SubagentPlacement::Dock => {
                self.subagent_ui.sidebar_selected = false;
                let owner = cx.weak_entity();
                let panel = cx.new(|_| SubagentDockPanel {
                    id: id.clone(),
                    surface,
                    owner,
                    browser,
                    agent: None,
                });
                if let Some(dock) = self.workspace.workspace_dock.as_mut() {
                    dock.add_subagents(key.clone(), panel, window, cx);
                    dock.select(&key, window, cx);
                }
            }
            SubagentPlacement::Sidebar => {
                self.subagent_ui.sidebar_empty_owner = Some(id.clone());
                self.subagent_ui.sidebar_session = Some(id.clone());
                self.session_ui.catalog.selected = Some(id);
                self.subagent_ui.sidebar_selected = true;
                self.shell.shell_panels.workspace_visible = true;
            }
            SubagentPlacement::Floating => {
                self.session_ui.catalog.selected = Some(id.clone());
                self.subagent_ui.sidebar_selected = false;
                self.show_subagent_float(id, false, window, cx);
            }
        }
        self.persist_workspace_tab_layout(cx);
        cx.notify();
    }
    pub(in crate::ui) fn close_subagent_panel(
        &mut self,
        id: &SessionId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.workspace_switch_committing() || self.is_closing() {
            return;
        }
        if self.subagent_ui.floating.as_ref() == Some(id) {
            self.dismiss_subagent_float(window, cx);
        }
        if let Some(dock) = self.workspace.workspace_dock.as_mut() {
            dock.remove(&WorkspaceTabKey::subagents(id.clone()), window, cx);
        }
        if let Some(surface) = self.subagent_ui.surfaces.get(id) {
            surface.update(cx, |surface, cx| surface.suspend_inspection(cx));
        }
        if self.subagent_ui.sidebar_session.as_ref() == Some(id)
            || (self.subagent_ui.sidebar_selected
                && self.session_ui.catalog.selected.as_ref() == Some(id))
        {
            self.subagent_ui.sidebar_selected = false;
            self.subagent_ui.sidebar_empty_owner = None;
        }
        self.persist_workspace_tab_layout(cx);
        cx.notify();
    }
    fn dismiss_subagent_float(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.subagent_ui.floating.take().is_some() {
            window.close_sheet(cx);
            if let Some(focus) = self.subagent_ui.restore_focus.take() {
                focus.focus(window, cx);
            }
        }
        self.subagent_ui.automatic_float = false;
    }
    fn show_subagent_float(
        &mut self,
        id: SessionId,
        automatic: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(surface) = self.subagent_ui.surfaces.get(&id).cloned() else {
            return;
        };
        let browser = self.ensure_subagents_browser(&id, SubagentPlacement::Floating, window, cx);
        if window.has_active_sheet(cx) || window.has_active_dialog(cx) {
            return;
        }
        self.subagent_ui.restore_focus = window.focused(cx);
        self.subagent_ui.floating = Some(id.clone());
        self.subagent_ui.automatic_float = automatic;
        let owner = cx.weak_entity();
        let title = self.locale.i18n.tr(MessageId::SubagentsTitle, &[]);
        window.open_sheet(cx, move |sheet, window, cx| {
            let weak = owner.clone();
            let closing_id = id.clone();
            let toolbar = placement_controls(&id, SubagentPlacement::Floating, owner.clone(), cx);
            sheet
                .title(title.clone())
                .size((window.viewport_size().width - px(16.)).min(px(480.)))
                .resizable(false)
                .p_0()
                .on_close(move |_, window, cx| {
                    let _ = weak.update(cx, |view, cx| {
                        if view.subagent_ui.floating.as_ref() != Some(&closing_id) {
                            return;
                        }
                        view.subagent_ui.floating = None;
                        view.subagent_ui.automatic_float = false;
                        view.subagent_ui.sidebar_selected = false;
                        if let Some(surface) = view.subagent_ui.surfaces.get(&closing_id) {
                            surface.update(cx, |surface, cx| surface.suspend_inspection(cx));
                        }
                        if let Some(focus) = view.subagent_ui.restore_focus.take() {
                            focus.focus(window, cx);
                        }
                        cx.notify();
                    });
                })
                .child(
                    div()
                        .v_flex()
                        .h((window.viewport_size().height - px(120.)).max(px(160.)))
                        .min_w_0()
                        .when(browser.is_none(), |body| {
                            body.child(div().p(theme::spacing::SM).child(toolbar))
                        })
                        .child(div().flex_1().min_h_0().child(browser.clone().map_or_else(
                            || surface.clone().into_any_element(),
                            IntoElement::into_any_element,
                        ))),
                )
        });
    }
    fn sync_subagent_workspace(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.subagent_ui.workspace != self.saved.metadata.active_workspace {
            self.dismiss_subagent_float(window, cx);
            for surface in self.subagent_ui.surfaces.values() {
                surface.update(cx, |surface, cx| surface.suspend_inspection(cx));
            }
            for surface in self.subagent_ui.agent_surfaces.values() {
                surface.update(cx, |surface, cx| surface.set_agent_active(false, cx));
            }
            self.subagent_ui = SubagentUiState {
                workspace: self.saved.metadata.active_workspace.clone(),
                ..Default::default()
            };
        }
    }
    pub(in crate::ui) fn reconcile_subagents(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.sync_subagent_workspace(window, cx);
        let mut owned: Vec<_> = self
            .session_ui
            .sessions
            .as_ref()
            .map(|controller| controller.borrow().open_ids())
            .unwrap_or_default();
        owned.retain(|id| {
            self.saved
                .metadata
                .active_workspace
                .as_ref()
                .is_some_and(|workspace| self.saved.metadata.session_owner(id) == Some(workspace))
        });
        let removed: Vec<_> = self
            .subagent_ui
            .surfaces
            .keys()
            .filter(|id| !owned.contains(id))
            .cloned()
            .collect();
        for id in removed {
            if self.subagent_ui.floating.as_ref() == Some(&id) {
                self.dismiss_subagent_float(window, cx);
            }
            if let Some(dock) = self.workspace.workspace_dock.as_mut() {
                dock.remove(&WorkspaceTabKey::subagents(id.clone()), window, cx);
            }
            self.subagent_ui.surfaces.remove(&id);
            self.subagent_ui.observations.remove(&id);
        }
        for id in owned {
            self.ensure_subagents_surface(&id, cx);
        }
        let sources = self.subagent_sources(cx);
        for browser in self.subagent_ui.browsers.values() {
            browser.update(cx, |browser, cx| {
                browser.update_sources(sources.clone(), window, cx)
            });
        }
        if let Some(id) = self.subagent_ui.floating.clone()
            && self.session_ui.catalog.selected.as_ref() != Some(&id)
        {
            if let Some(surface) = self.subagent_ui.surfaces.get(&id) {
                surface.update(cx, |surface, cx| surface.suspend_inspection(cx));
            }
            self.dismiss_subagent_float(window, cx);
        }
        let available = window.viewport_size().width.as_f32()
            - if self.shell.shell_panels.session_visible {
                self.shell.shell_panels.session_width
            } else {
                0.
            };
        let sidebar_owner = self.selected_subagents(cx).map(|(id, _)| id).filter(|id| {
            !self
                .workspace
                .workspace_dock
                .as_ref()
                .is_some_and(|dock| dock.is_registered(&WorkspaceTabKey::subagents(id.clone())))
        });
        let next_sidebar_session = sidebar_owner.clone().filter(|_| {
            self.subagent_ui.sidebar_selected && self.shell.shell_panels.workspace_visible
        });
        if next_sidebar_session != self.subagent_ui.sidebar_session {
            if let Some(previous) = self.subagent_ui.sidebar_session.take()
                && let Some(surface) = self.subagent_ui.surfaces.get(&previous)
            {
                surface.update(cx, |surface, cx| surface.suspend_inspection(cx));
            }
            self.subagent_ui.sidebar_session = next_sidebar_session;
        }
        if let Some(id) = self.subagent_ui.sidebar_session.clone()
            && self.subagent_ui.floating.is_none()
        {
            self.ensure_subagents_browser(&id, SubagentPlacement::Sidebar, window, cx);
        }
        if self.subagent_ui.automatic_float
            && (available >= 960. || sidebar_owner != self.subagent_ui.floating)
        {
            self.dismiss_subagent_float(window, cx);
        }
        if self.subagent_ui.sidebar_selected
            && available < 960.
            && self.subagent_ui.floating.is_none()
            && self.shell.shell_panels.workspace_visible
            && let Some(id) = sidebar_owner
        {
            self.show_subagent_float(id, true, window, cx);
        }
    }
    pub(in crate::ui) fn render_subagent_sidebar(
        &mut self,
        cx: &mut Context<Self>,
    ) -> Option<gpui_kit::AnyElement> {
        if !self.subagent_ui.sidebar_selected || self.subagent_ui.floating.is_some() {
            return None;
        }
        let (id, surface) = self.selected_subagents(cx)?;
        if self
            .workspace
            .workspace_dock
            .as_ref()
            .is_some_and(|dock| dock.is_registered(&WorkspaceTabKey::subagents(id.clone())))
        {
            return None;
        }
        let controls = placement_controls(&id, SubagentPlacement::Sidebar, cx.weak_entity(), cx);
        let browser = self.subagent_ui.browsers.values().next().cloned();
        let tokens = theme::MaterialTokens::current(cx);
        let has_files = self.file_ui.files_surface.is_some();
        let mut tabs = pane_tabs("subagents-panel-actions");
        if has_files {
            tabs = tabs.child(
                pane_tab("sidebar-files-tab", copy(MessageId::SubagentsFiles), cx)
                    .set_position(1, 2)
                    .flex_shrink_1()
                    .line_height(relative(1.))
                    .on_click(cx.listener(|view, _, _, cx| {
                        view.subagent_ui.sidebar_selected = false;
                        cx.notify();
                    }))
                    .child(pane_tab_icon(gpui_kit::assets::IconName::Files))
                    .child(copy(MessageId::SubagentsFiles)),
            );
        }
        tabs = tabs.child(
            pane_tab("sidebar-subagents-tab", copy(MessageId::SubagentsTitle), cx)
                .selected(true)
                .set_position(if has_files { 2 } else { 1 }, if has_files { 2 } else { 1 })
                .flex_shrink_1()
                .line_height(relative(1.))
                .bg(tokens.primary_container)
                .text_color(tokens.on_primary_container)
                .child(pane_tab_icon(IconName::Bot))
                .child(copy(MessageId::SubagentsTitle)),
        );
        Some(
            div()
                .flex_1()
                .min_h_0()
                .min_w_0()
                .v_flex()
                .p(theme::spacing::SM)
                .gap(theme::spacing::SM)
                .child(
                    pane_header("subagents-panel-heading")
                        .test_support()
                        .h(theme::sizing::PANE_HEADER_HEIGHT - theme::spacing::SM)
                        .py_0()
                        .bg(tokens.surface_container_low)
                        .rounded(theme::shape::PANEL)
                        .child(tabs),
                )
                .child(
                    div()
                        .id("subagents-sidebar-content")
                        .test_support()
                        .v_flex()
                        .flex_1()
                        .w_full()
                        .min_w_0()
                        .min_h_0()
                        .rounded(theme::shape::PANEL)
                        .overflow_hidden()
                        .bg(tokens.surface)
                        .when(browser.is_none(), |body| {
                            body.child(div().p(theme::spacing::SM).child(controls))
                        })
                        .child(div().flex_1().min_h_0().child(browser.map_or_else(
                            || surface.into_any_element(),
                            IntoElement::into_any_element,
                        ))),
                )
                .into_any_element(),
        )
    }
}

fn copy(id: MessageId) -> String {
    let locale = crate::domain::settings::locale::SupportedLocale::from_candidate(
        &gpui_kit::component::locale(),
    )
    .unwrap_or(crate::domain::settings::locale::SupportedLocale::EnUs);
    I18n::new(locale).tr(id, &[])
}
pub(in crate::ui) fn placement_controls(
    id: &SessionId,
    current: SubagentPlacement,
    owner: WeakEntity<AppView>,
    cx: &App,
) -> gpui_kit::Div {
    let mut row = div()
        .h_flex()
        .items_center()
        .flex_shrink_0()
        .gap(theme::spacing::SM);
    for (placement, message, icon) in [
        (
            SubagentPlacement::Dock,
            MessageId::SubagentsDock,
            IconName::LayoutDashboard,
        ),
        (
            SubagentPlacement::Sidebar,
            MessageId::SubagentsSidebar,
            IconName::PanelRight,
        ),
        (
            SubagentPlacement::Floating,
            MessageId::SubagentsFloating,
            IconName::ExternalLink,
        ),
    ] {
        let id = id.clone();
        let owner = owner.clone();
        row = row.child(
            icon_action(message.key(), Icon::new(icon).size(px(14.)), copy(message))
                .custom(
                    ButtonCustomVariant::new(cx)
                        .foreground(if current == placement {
                            cx.theme().primary
                        } else {
                            cx.theme().foreground
                        })
                        .hover(cx.theme().primary.opacity(0.08))
                        .active(cx.theme().primary.opacity(0.12)),
                )
                .size(px(24.))
                .selected(current == placement)
                .on_click(move |_, window, cx| {
                    let _ = owner.update(cx, |view, cx| {
                        view.place_subagents(id.clone(), placement, window, cx)
                    });
                }),
        );
    }
    let id = id.clone();
    row = row.child(
        icon_action(
            "sa-pane-close",
            Icon::new(IconName::Close).size(px(14.)),
            copy(MessageId::WorkspaceCloseTab),
        )
        .size(px(24.))
        .on_click(move |_, window, cx| {
            let _ = owner.update(cx, |view, cx| view.close_subagent_panel(&id, window, cx));
        }),
    );
    row
}

pub(in crate::ui) struct SubagentDockPanel {
    id: SessionId,
    surface: Entity<SubagentsSurface>,
    owner: WeakEntity<AppView>,
    browser: Option<Entity<SubagentsBrowser>>,
    agent: Option<(ObservationIdentity, String)>,
}
impl EventEmitter<PanelEvent> for SubagentDockPanel {}
impl Focusable for SubagentDockPanel {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.surface.read(cx).focus_handle(cx)
    }
}
impl BasePanel for SubagentDockPanel {
    fn panel_name(&self) -> &'static str {
        if self.agent.is_some() {
            AGENT_PANEL_NAME
        } else {
            SUBAGENTS_PANEL_NAME
        }
    }
    fn set_active(&mut self, active: bool, _: &mut Window, cx: &mut Context<Self>) {
        if self.agent.is_some() {
            self.surface
                .update(cx, |surface, cx| surface.set_agent_active(active, cx));
        }
    }
    fn on_removed(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        if self.agent.is_some() {
            self.surface
                .update(cx, |surface, cx| surface.set_agent_active(false, cx));
        }
    }
    fn closable(&self, _: &App) -> bool {
        false
    }
    fn dump(&self, _: &App) -> PanelState {
        crate::ui::workspace::snapshot::encode_panel_state(&self.agent.as_ref().map_or_else(
            || WorkspacePanelPayload::Subagents(self.id.clone()),
            |(identity, _)| WorkspacePanelPayload::Agent {
                session_id: self.id.clone(),
                identity: identity.clone(),
            },
        ))
    }
}
impl Panel for SubagentDockPanel {
    fn title(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .h_flex()
            .items_center()
            .gap(theme::spacing::XS)
            .child(Icon::new(IconName::Bot).size(px(14.)))
            .child(self.agent.as_ref().map_or_else(
                || copy(MessageId::SubagentsTitle),
                |(_, label)| label.clone(),
            ))
    }
}
impl Render for SubagentDockPanel {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .v_flex()
            .size_full()
            .min_h_0()
            .min_w_0()
            .when(self.agent.is_none() && self.browser.is_none(), |body| {
                body.child(div().p(theme::spacing::SM).child(placement_controls(
                    &self.id,
                    SubagentPlacement::Dock,
                    self.owner.clone(),
                    cx,
                )))
            })
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .child(self.browser.clone().map_or_else(
                        || self.surface.clone().into_any_element(),
                        IntoElement::into_any_element,
                    )),
            )
    }
}

#[cfg(test)]
mod tests;
