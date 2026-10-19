//! Selected-owner presentation cache; session authority and accepted child controls
//! remain in their original SessionsHandle and SubagentsSurface.
use super::SelectedFeatures;
use crate::client::SessionCapture;
use gpui_kit::{App, AppContext as _, Entity, Window};
use minipi_domain::{
    SessionId,
    session::subagents::observation::ObservationIdentity,
    workspace::{DecodedPanelPayload, WorkspacePanelPayload, decode_panel_payload},
};
use minipi_subagents_ui::{
    BrowserActions, ConversationSource, SubagentDockPanel, SubagentPlacement, SubagentsBrowser,
    SubagentsSurface, WorkspaceBrowserActions, WorkspaceBrowserPanel,
};
use minipi_ui_framework::{
    CloseResolution, DockAction, PanelKey, PanelKind, PanelRegistration, PanelRegistry,
    RestoreOutcome, RestoreRequest,
};
use std::{
    cell::RefCell,
    collections::HashMap,
    rc::Rc,
    sync::{Arc, Mutex},
};

enum Intent {
    Place(Rc<()>, SubagentPlacement),
    Close(Rc<()>),
    Hydrate(Rc<()>, Option<SessionId>),
    Agent(SessionId, gpui_kit::EntityId, ObservationIdentity, String),
    LegacyPlace(SessionId, gpui_kit::EntityId, SubagentPlacement),
    LegacyClose(SessionId, gpui_kit::EntityId),
}
struct Hydration {
    lifetime: Rc<()>,
    remaining: Vec<HydrationTarget>,
}
enum HydrationTarget {
    Retained(SessionId, gpui_kit::EntityId),
    Dormant(Box<SessionCapture>),
}
impl HydrationTarget {
    fn id(&self) -> &SessionId {
        match self {
            Self::Retained(id, _) => id,
            Self::Dormant(seed) => &seed.id,
        }
    }
}
struct RetiredOwner {
    _surfaces: Vec<Entity<SubagentsSurface>>,
    _registrations: Vec<PanelRegistration>,
}
/// Restoration can activate the pane before the controller receives a focus
/// command. Use that sole active resource without inventing session ownership.
pub(super) fn chrome_session(
    sessions: &minipi_sessions_ui::SessionsHandle,
    cx: &App,
) -> Option<SessionId> {
    let read = sessions.try_read().ok()?;
    let active: Vec<_> = read
        .open_ids()
        .into_iter()
        .filter(|id| {
            read.observe_resource(id, cx, |resource| resource.is_active())
                .unwrap_or(false)
        })
        .collect();
    if active.len() == 1 {
        active.into_iter().next()
    } else {
        read.focused().cloned()
    }
}
pub(crate) struct SubagentsOwner {
    workspace: minipi_api::WorkspaceKey,
    lifetime: Rc<()>,
    sessions: minipi_sessions_ui::SessionsHandle,
    queue: Rc<RefCell<Vec<Intent>>>,
    restores: Arc<Mutex<Vec<RestoreRequest>>>,
    incarnations: HashMap<SessionId, gpui_kit::EntityId>,
    pub(crate) panels: HashMap<PanelKey, Entity<SubagentDockPanel>>,
    labels: HashMap<PanelKey, String>,
    launcher_label: gpui_kit::SharedString,
    unnamed_title: String,
    retired: Vec<RetiredOwner>,
    hydrations: Vec<Hydration>,
    pub(crate) eligible: HashMap<SessionId, SessionCapture>,
    pub(crate) overviews: HashMap<SessionId, Entity<SubagentsSurface>>,
    pub(crate) children: HashMap<PanelKey, Entity<SubagentsSurface>>,
    pub(crate) browser: Option<Entity<SubagentsBrowser>>,
    pub(crate) sidebar: Option<Entity<SubagentsBrowser>>,
}
/// A single-use presentation capture tied to this exact workspace owner.
/// Browser state remains on the retained entity; this is only mounting intent.
pub(crate) struct SuspendedPresentations {
    lifetime: Rc<()>,
    sidebar: Option<Entity<SubagentsBrowser>>,
}

impl SubagentsOwner {
    pub(crate) fn new(
        sessions: minipi_sessions_ui::SessionsHandle,
        registry: &mut PanelRegistry,
    ) -> Result<Self, String> {
        let workspace = sessions
            .read()
            .typed_client_scope()
            .ok_or("subagents require the selected original workspace")?
            .0
            .clone();
        minipi_subagents_ui::host::register_browser_kind(registry)?;
        minipi_subagents_ui::host::register_subagents_kind(registry)?;
        minipi_subagents_ui::host::register_agent_kind(registry)?;
        let restores = Arc::new(Mutex::new(Vec::new()));
        for kind in ["subagents_browser", "subagents", "agent"] {
            let queue = restores.clone();
            registry.register_factory(&PanelKind::new(kind)?, move |request, _, _| {
                queue.lock().expect("subagents restore queue").push(request);
                RestoreOutcome::Pending
            })?;
        }
        let queue = Rc::new(RefCell::new(Vec::new()));
        let locale = minipi_domain::settings::locale::SupportedLocale::from_candidate(
            &gpui_kit::component::locale(),
        )
        .unwrap_or_default();
        let unnamed_title = minipi_i18n::I18n::new(locale)
            .tr(minipi_i18n::message::MessageId::AppNewSessionName, &[]);
        Ok(Self {
            workspace,
            lifetime: Rc::new(()),
            sessions,
            queue,
            restores,
            incarnations: HashMap::new(),
            panels: HashMap::new(),
            labels: HashMap::new(),
            launcher_label: "Subagents".into(),
            unnamed_title,
            retired: Vec::new(),
            hydrations: Vec::new(),
            eligible: HashMap::new(),
            overviews: HashMap::new(),
            children: HashMap::new(),
            browser: None,
            sidebar: None,
        })
    }
    pub(crate) fn action(&mut self, label: String) -> DockAction {
        // The top-chrome launcher paints the same label the Dock menu shows.
        self.launcher_label = label.clone().into();
        let lifetime = self.lifetime.clone();
        let queue = self.queue.clone();
        DockAction::new(
            "open-subagents",
            label,
            gpui_kit::component::IconName::Bot,
            move |_, _, _| {
                queue
                    .borrow_mut()
                    .push(Intent::Place(lifetime.clone(), SubagentPlacement::Dock))
            },
        )
    }
    /// The launcher forwards this exact request; the queued placement is
    /// validated, ordered and reported by the same pass as the Dock action.
    pub(crate) fn request_placement(&self, placement: SubagentPlacement, _: &App) {
        self.queue
            .borrow_mut()
            .push(Intent::Place(self.lifetime.clone(), placement));
    }
    pub(crate) fn launcher_label(&self) -> gpui_kit::SharedString {
        self.launcher_label.clone()
    }
    /// Re-localize every retained subagent surface in place. The dock panels,
    /// placement controls, drafts and inspection targets stay mounted.
    pub(crate) fn set_locale(
        &mut self,
        locale: minipi_domain::settings::locale::SupportedLocale,
        window: &mut Window,
        cx: &mut App,
    ) {
        self.unnamed_title = minipi_i18n::I18n::new(locale)
            .tr(minipi_i18n::message::MessageId::AppNewSessionName, &[]);
        for surface in self.overviews.values() {
            surface.update(cx, |surface, cx| surface.set_locale(locale, cx));
        }
        for surface in self.children.values() {
            surface.update(cx, |surface, cx| surface.set_locale(locale, cx));
        }
        if let Some(browser) = &self.browser {
            let sources = self.sources(cx);
            browser.update(cx, |browser, cx| {
                browser.set_locale(locale, window, cx);
                browser.update_sources(sources, window, cx);
            });
        }
    }
    fn acquire(
        &mut self,
        id: &SessionId,
        window: &mut Window,
        cx: &mut App,
    ) -> Result<bool, String> {
        if self.sessions.try_read().is_err() {
            return Ok(false);
        }
        if self.sessions.read().typed_client_scope().map(|s| s.0) != Some(&self.workspace) {
            return Err("subagents selected workspace was replaced".into());
        }
        if self.sessions.read().resource(id).is_none() {
            let seed = self
                .eligible
                .get(id)
                .ok_or("subagents owner is not an eligible session in this workspace")?;
            if seed.summary.id != *id {
                return Err("subagents session identity disagrees".into());
            }
            let opened = self.sessions.open_retained(
                seed.summary.clone(),
                Some(minipi_api::commands::SessionInitialState {
                    name: seed.summary.name.clone(),
                    model: seed
                        .displayed
                        .as_ref()
                        .and_then(|s| s.selected_model.as_ref())
                        .map(|model| minipi_api::commands::InitialModel {
                            identity: model.identity.clone(),
                            name: model.name.clone(),
                            reasoning: model.reasoning,
                        }),
                    thinking: seed.displayed.as_ref().and_then(|s| s.thinking.clone()),
                }),
                window,
                cx,
            );
            match opened {
                Ok(_) => {}
                Err(minipi_sessions_ui::CommandFeedback::Busy) => return Ok(false),
                Err(error) => return Err(format!("subagents session acquisition: {error:?}")),
            }
            self.sessions
                .set_draft(
                    id,
                    minipi_domain::session::DraftMode::Prompt,
                    seed.prompt.clone(),
                    cx,
                )
                .map_err(|e| format!("subagents owner draft restore: {e:?}"))?;
        }
        Ok(true)
    }
    fn current(&self, id: &SessionId, incarnation: gpui_kit::EntityId) -> bool {
        self.sessions
            .try_read()
            .ok()
            .and_then(|read| read.resource(id))
            .is_some_and(|resource| resource.entity_id() == incarnation)
    }
    fn workspace_current(&self, lifetime: &Rc<()>) -> bool {
        Rc::ptr_eq(&self.lifetime, lifetime)
            && self.sessions.try_read().is_ok_and(|read| {
                read.typed_client_scope().map(|scope| scope.0) == Some(&self.workspace)
            })
    }
    fn hydration_target(&self, id: SessionId) -> Option<HydrationTarget> {
        if let Some(resource) = self.sessions.read().resource(&id) {
            Some(HydrationTarget::Retained(id, resource.entity_id()))
        } else {
            self.eligible
                .get(&id)
                .cloned()
                .map(|seed| HydrationTarget::Dormant(Box::new(seed)))
        }
    }
    fn hydration_current(&self, target: &HydrationTarget) -> Option<bool> {
        let read = self.sessions.try_read().ok()?;
        Some(match target {
            HydrationTarget::Retained(id, incarnation) => read
                .resource(id)
                .is_some_and(|resource| resource.entity_id() == *incarnation),
            HydrationTarget::Dormant(seed) => {
                read.resource(&seed.id).is_none()
                    && self.eligible.get(&seed.id).is_some_and(|current| {
                        current.summary == seed.summary
                            && current.prompt == seed.prompt
                            && current.displayed == seed.displayed
                    })
            }
        })
    }
    fn browser_actions(&self) -> WorkspaceBrowserActions {
        let hydrate = self.queue.clone();
        let place = self.queue.clone();
        let close = self.queue.clone();
        let h = self.lifetime.clone();
        let p = h.clone();
        let c = h.clone();
        WorkspaceBrowserActions {
            hydrate: Rc::new(move |id, _, _| {
                hydrate.borrow_mut().push(Intent::Hydrate(h.clone(), id))
            }),
            place: Rc::new(move |placement, _, _| {
                place.borrow_mut().push(Intent::Place(p.clone(), placement))
            }),
            close: Rc::new(move |_, _| close.borrow_mut().push(Intent::Close(c.clone()))),
        }
    }
    // Legacy leaves retain session ownership; their callbacks cannot close or
    // move a replacement session incarnation or acquire workspace authority.
    fn actions_for(&self, id: &SessionId) -> BrowserActions {
        let place = self.queue.clone();
        let close = self.queue.clone();
        let incarnation = self.incarnations[id];
        BrowserActions {
            hydrate: Rc::new(|_, _, _| {}),
            place: Rc::new(move |id, placement, _, _| {
                place
                    .borrow_mut()
                    .push(Intent::LegacyPlace(id, incarnation, placement))
            }),
            close: Rc::new(move |id, _, _| {
                close
                    .borrow_mut()
                    .push(Intent::LegacyClose(id.clone(), incarnation))
            }),
        }
    }
    fn sources(&self, cx: &App) -> Vec<ConversationSource> {
        let mut ids = self.eligible.keys().cloned().collect::<Vec<_>>();
        ids.extend(self.sessions.read().open_ids());
        ids.sort_by(|a, b| a.0.cmp(&b.0));
        ids.dedup();
        ids.into_iter()
            .map(|id| ConversationSource {
                title: self
                    .sessions
                    .read()
                    .observe_resource(&id, cx, |r| {
                        r.summary().display_name_or(&self.unnamed_title).to_owned()
                    })
                    .or_else(|| {
                        self.eligible
                            .get(&id)
                            .map(|s| s.summary.display_name_or(&self.unnamed_title).to_owned())
                    })
                    .unwrap_or_else(|| self.unnamed_title.clone()),
                loading: !self.overviews.contains_key(&id),
                surface: self.overviews.get(&id).cloned(),
                id,
            })
            .collect()
    }
    fn browser(
        &mut self,
        initial_scope: Option<SessionId>,
        window: &mut Window,
        cx: &mut App,
    ) -> Result<Entity<SubagentsBrowser>, String> {
        if let Some(browser) = &self.browser {
            return Ok(browser.clone());
        }
        let sources = self.sources(cx);
        let actions = self.browser_actions();
        // The right drawer owns the pane cards around this browser, so its
        // single card is the content itself; nothing here stacks a second menu
        // card on top of the drawer's own.
        let browser =
            cx.new(|cx| SubagentsBrowser::new(initial_scope, actions, sources, window, cx));
        self.browser = Some(browser.clone());
        Ok(browser)
    }
    /// Ordinary navigation suspends mounts without closing the browser or
    /// forgetting where this same workspace had presented it.
    pub(crate) fn suspend_presentations(&mut self, cx: &mut App) -> SuspendedPresentations {
        let sidebar = self.sidebar.clone();
        self.hide_presentations(cx);
        SuspendedPresentations {
            lifetime: self.lifetime.clone(),
            sidebar,
        }
    }

    pub(crate) fn resume_presentations(&mut self, saved: SuspendedPresentations, _: &App) {
        if !self.workspace_current(&saved.lifetime) {
            return;
        }
        let current = self.browser.as_ref().map(|browser| browser.entity_id());
        if let Some(sidebar) = saved.sidebar
            && current == Some(sidebar.entity_id())
        {
            self.sidebar = Some(sidebar);
        }
    }

    pub(crate) fn hide_presentations(&mut self, _: &mut App) {
        self.sidebar = None;
    }
}
impl SelectedFeatures {
    fn retire_subagent_owner(&mut self, id: &SessionId, window: &mut Window, cx: &mut App) -> bool {
        let keys = self
            .registrations
            .keys()
            .filter(|key| match self.subagent_payload(key) {
                Ok(WorkspacePanelPayload::Subagents(owner))
                | Ok(WorkspacePanelPayload::Agent {
                    session_id: owner, ..
                }) => &owner == id,
                _ => false,
            })
            .cloned()
            .collect::<Vec<_>>();
        // Stop reads on the original surfaces without transferring their drafts
        // or accepted controls. Cache/identity occupancy remains until the exact
        // old registrations really leave the host, including a direct close fence.
        for key in &keys {
            if let Some(surface) = self.subagents.children.get(key) {
                surface.update(cx, |surface, cx| surface.retire_presentation(cx));
            }
        }
        if let Some(surface) = self.subagents.overviews.get(id) {
            surface.update(cx, |surface, cx| surface.retire_presentation(cx));
        }
        let originals = keys
            .iter()
            .filter_map(|key| self.registrations.get(key).cloned())
            .collect::<Vec<_>>();
        let mut blocked = false;
        for registration in &originals {
            // Only resolve a request admitted here for this exact instance.
            // An already pending request belongs to its original caller.
            if let Some(request) = self.dock.request_close(registration, cx) {
                self.dock
                    .resolve_close(&request, CloseResolution::Accepted, window, cx);
            }
            self.dock.retire_detached(registration, cx);
            blocked |=
                self.dock.is_mounted(registration, cx) || self.dock.is_retained(registration);
        }
        if blocked {
            // The old incarnation plus its exact mappings are the retry record.
            // Both poll and ensure revisit it; no new same-key cache can publish.
            return false;
        }
        let mut retired = RetiredOwner {
            _surfaces: Vec::new(),
            _registrations: Vec::new(),
        };
        for registration in originals {
            let key = registration.key();
            if self
                .registrations
                .get(key)
                .is_some_and(|current| current.same_instance(&registration))
            {
                self.registrations.remove(key);
                if let Some(surface) = self.subagents.children.remove(key) {
                    retired._surfaces.push(surface);
                }
                self.subagents.panels.remove(key);
                self.subagents.labels.remove(key);
            }
            retired._registrations.push(registration);
        }
        if let Some(surface) = self.subagents.overviews.remove(id) {
            retired._surfaces.push(surface);
        }
        for surface in &retired._surfaces {
            surface.update(cx, |surface, cx| surface.retire_presentation(cx));
        }
        self.subagents.incarnations.remove(id);
        self.subagents.retired.push(retired);
        true
    }
    fn ensure_subagents(
        &mut self,
        id: &SessionId,
        window: &mut Window,
        cx: &mut App,
    ) -> Result<bool, String> {
        if !self.subagents.acquire(id, window, cx)? {
            return Ok(false);
        }
        let observation = self
            .sessions
            .read()
            .resource(id)
            .ok_or("subagents observation unavailable")?;
        let incarnation = observation.entity_id();
        if self
            .subagents
            .incarnations
            .get(id)
            .is_some_and(|old| *old != incarnation)
            && !self.retire_subagent_owner(id, window, cx)
        {
            return Ok(false);
        }
        self.subagents.incarnations.insert(id.clone(), incarnation);
        if !self.subagents.overviews.contains_key(id) {
            let surface = cx.new(|cx| {
                SubagentsSurface::new(id.clone(), observation, self.sessions.downgrade(), cx)
            });
            let queue = self.subagents.queue.clone();
            surface.update(cx, |surface, _| {
                surface.set_open_agent_sink(Rc::new(move |id, identity, label, _, _| {
                    queue.borrow_mut().push(Intent::Agent(
                        id.clone(),
                        incarnation,
                        identity.clone(),
                        label,
                    ))
                }))
            });
            self.subagents.overviews.insert(id.clone(), surface);
        }
        Ok(true)
    }
    fn subagent_payload(&self, key: &PanelKey) -> Result<WorkspacePanelPayload, String> {
        if key.scope() != self.dock.registry().scope() {
            return Err("subagents host scope was replaced".into());
        }
        let state = self.dock.registry().encode_key(key)?;
        let gpui_kit::component::dock::PanelInfo::Panel(value) = state.info else {
            return Err("expected subagents leaf".into());
        };
        match decode_panel_payload(&value).map_err(|e| e.to_string())? {
            DecodedPanelPayload::Known(
                payload @ (WorkspacePanelPayload::SubagentsBrowser
                | WorkspacePanelPayload::Subagents(_)
                | WorkspacePanelPayload::Agent { .. }),
            ) => Ok(payload),
            _ => Err("expected subagents identity".into()),
        }
    }
    fn subagent_registration(
        &mut self,
        key: &PanelKey,
        window: &mut Window,
        cx: &mut App,
    ) -> Result<PanelRegistration, String> {
        // Validate even when the view is retained; a key never replaces workspace authority.
        let payload = self.subagent_payload(key)?;
        if payload == WorkspacePanelPayload::SubagentsBrowser {
            self.subagents.hide_presentations(cx);
            if let Some(browser) = &self.subagents.browser {
                browser.update(cx, |browser, cx| {
                    browser.set_placement(SubagentPlacement::Dock, cx)
                });
            }
            if let Some(registration) = self.registrations.get(key) {
                return Ok(registration.clone());
            }
            let initial_scope = chrome_session(&self.sessions, cx);
            let browser = self.subagents.browser(initial_scope, window, cx)?;
            let panel = cx.new(|cx| WorkspaceBrowserPanel::new(browser, cx));
            let registration = minipi_subagents_ui::host::browser_registration(
                key.scope(),
                panel,
                self.close_label(),
            )?;
            self.registrations.insert(key.clone(), registration.clone());
            return Ok(registration);
        }
        let (id, agent) = match payload {
            WorkspacePanelPayload::Subagents(id) => (id, None),
            WorkspacePanelPayload::Agent {
                session_id,
                identity,
            } => (session_id, Some(identity)),
            _ => unreachable!(),
        };
        if !self.ensure_subagents(&id, window, cx)? {
            return Err("subagents owner is temporarily busy".into());
        }
        if let Some(registration) = self.registrations.get(key) {
            if let Some(identity) = &agent {
                let label = self
                    .subagents
                    .labels
                    .get(key)
                    .cloned()
                    .or_else(|| self.subagents.overviews[&id].read(cx).agent_label(identity))
                    .unwrap_or_else(|| identity.node_id.clone());
                if let Some(panel) = self.subagents.panels.get(key) {
                    panel.update(cx, |panel, cx| panel.set_agent_label(label, cx));
                }
            }
            return Ok(registration.clone());
        }
        let (surface, browser, label) = if let Some(identity) = &agent {
            let surface = if let Some(surface) = self.subagents.children.get(key) {
                surface.clone()
            } else {
                let observation = self
                    .sessions
                    .read()
                    .resource(&id)
                    .ok_or("agent owner unavailable")?;
                let surface = cx.new(|cx| {
                    SubagentsSurface::new_agent(
                        id.clone(),
                        observation,
                        self.sessions.downgrade(),
                        identity.clone(),
                        window,
                        cx,
                    )
                });
                self.subagents.children.insert(key.clone(), surface.clone());
                surface
            };
            (
                surface,
                None,
                Some((
                    identity.clone(),
                    self.subagents
                        .labels
                        .get(key)
                        .cloned()
                        .or_else(|| self.subagents.overviews[&id].read(cx).agent_label(identity))
                        .unwrap_or_else(|| identity.node_id.clone()),
                )),
            )
        } else {
            (self.subagents.overviews[&id].clone(), None, None)
        };
        let actions = self.subagents.actions_for(&id);
        let panel = cx.new(|_| SubagentDockPanel::new(id, surface, actions, browser, label));
        let registration = minipi_subagents_ui::host::subagent_registration(
            key.scope(),
            panel.clone(),
            self.close_label(),
            cx,
        )?;
        if registration.key() != key {
            return Err("subagents original registration identity disagrees".into());
        }
        self.subagents.panels.insert(key.clone(), panel);
        self.registrations.insert(key.clone(), registration.clone());
        Ok(registration)
    }
    /// A pending exact close belongs to its original caller. Keep the browser
    /// in that host until the close settles instead of painting it twice.
    fn detach_workspace_browser(
        &mut self,
        window: &mut Window,
        cx: &mut App,
    ) -> Result<bool, String> {
        let key = minipi_subagents_ui::host::browser_key(self.dock.registry().scope())?;
        if let Some(registration) = self.registrations.get(&key) {
            if let Some(request) = self.dock.request_close(registration, cx) {
                self.dock
                    .resolve_close(&request, CloseResolution::Accepted, window, cx);
            }
            return Ok(!self.dock.is_mounted(registration, cx));
        }
        Ok(true)
    }
    /// Open the workspace browser without acquiring a session resource.
    pub fn open_workspace_subagents(
        &mut self,
        window: &mut Window,
        cx: &mut App,
    ) -> Result<bool, String> {
        let key = minipi_subagents_ui::host::browser_key(self.dock.registry().scope())?;
        let registration = self.subagent_registration(&key, window, cx)?;
        self.dock.open(registration, window, cx)
    }
    pub fn open_subagents(
        &mut self,
        id: &SessionId,
        window: &mut Window,
        cx: &mut App,
    ) -> Result<bool, String> {
        let key = minipi_subagents_ui::host::subagents_key(self.dock.registry().scope(), id)?;
        let registration = self.subagent_registration(&key, window, cx)?;
        self.dock.open(registration, window, cx)
    }
    pub fn open_agent(
        &mut self,
        id: &SessionId,
        identity: &ObservationIdentity,
        window: &mut Window,
        cx: &mut App,
    ) -> Result<bool, String> {
        let key = minipi_subagents_ui::host::agent_key(self.dock.registry().scope(), id, identity)?;
        let registration = self.subagent_registration(&key, window, cx)?;
        self.dock.open(registration, window, cx)
    }
    pub(crate) fn poll_subagents(
        &mut self,
        window: &mut Window,
        cx: &mut App,
    ) -> Result<bool, String> {
        let commands = std::mem::take(&mut *self.subagents.queue.borrow_mut());
        let mut changed = !commands.is_empty();
        for command in commands {
            match command {
                Intent::Agent(id, incarnation, identity, label) => {
                    if !self.subagents.current(&id, incarnation) {
                        continue;
                    }
                    let key = minipi_subagents_ui::host::agent_key(
                        self.dock.registry().scope(),
                        &id,
                        &identity,
                    )?;
                    self.subagents.labels.insert(key, label);
                    self.open_agent(&id, &identity, window, cx)?;
                }
                Intent::LegacyClose(id, incarnation) => {
                    if !self.subagents.current(&id, incarnation) {
                        continue;
                    }
                    let key = minipi_subagents_ui::host::subagents_key(
                        self.dock.registry().scope(),
                        &id,
                    )?;
                    if let Some(registration) = self.registrations.get(&key)
                        && let Some(request) = self.dock.request_close(registration, cx)
                    {
                        self.dock
                            .resolve_close(&request, CloseResolution::Accepted, window, cx);
                    }
                }
                Intent::LegacyPlace(id, incarnation, placement) => {
                    if !self.subagents.current(&id, incarnation) {
                        continue;
                    }
                    self.subagents.browser(Some(id.clone()), window, cx)?;
                    self.subagents
                        .queue
                        .borrow_mut()
                        .push(Intent::LegacyClose(id, incarnation));
                    self.subagents.request_placement(placement, cx);
                }
                Intent::Hydrate(lifetime, id) => {
                    if !self.subagents.workspace_current(&lifetime) {
                        continue;
                    }
                    let mut ids = id.map_or_else(
                        || {
                            let mut ids =
                                self.subagents.eligible.keys().cloned().collect::<Vec<_>>();
                            ids.extend(self.sessions.read().open_ids());
                            ids
                        },
                        |id| vec![id],
                    );
                    ids.sort_by(|a, b| a.0.cmp(&b.0));
                    ids.dedup();
                    self.subagents.hydrations.push(Hydration {
                        lifetime,
                        remaining: ids
                            .into_iter()
                            .filter_map(|id| self.subagents.hydration_target(id))
                            .collect(),
                    });
                }
                Intent::Close(lifetime) => {
                    if !self.subagents.workspace_current(&lifetime) {
                        continue;
                    }
                    self.subagents.hide_presentations(cx);
                    if !self.detach_workspace_browser(window, cx)? {
                        self.subagents
                            .queue
                            .borrow_mut()
                            .push(Intent::Close(lifetime));
                    }
                }
                Intent::Place(lifetime, placement) => {
                    if !self.subagents.workspace_current(&lifetime) {
                        continue;
                    }
                    let initial_scope = chrome_session(&self.sessions, cx);
                    let browser = self.subagents.browser(initial_scope, window, cx)?;
                    if placement != SubagentPlacement::Dock
                        && !self.detach_workspace_browser(window, cx)?
                    {
                        self.subagents
                            .queue
                            .borrow_mut()
                            .push(Intent::Place(lifetime, placement));
                        continue;
                    }
                    self.subagents.hide_presentations(cx);
                    browser.update(cx, |browser, cx| browser.set_placement(placement, cx));
                    match placement {
                        SubagentPlacement::Dock => {
                            self.open_workspace_subagents(window, cx)?;
                        }
                        SubagentPlacement::Sidebar => self.subagents.sidebar = Some(browser),
                    }
                }
            }
        }
        // Observing already-open resources never acquires a backend session.
        // Dormant history is acquired only by explicit scope hydration or a
        // later scoped-discovery arrival, independently of browser placement.
        if let Some(browser) = self.subagents.browser.clone()
            && self.sessions.try_read().is_ok()
        {
            let scope = browser.read(cx).scope().cloned();
            let ids = self.sessions.read().open_ids();
            for id in ids {
                if scope.as_ref().is_none_or(|scope| scope == &id)
                    && !self.subagents.overviews.contains_key(&id)
                {
                    changed |= self.ensure_subagents(&id, window, cx)?;
                }
            }
        }
        let jobs = std::mem::take(&mut self.subagents.hydrations);
        for mut job in jobs {
            if !self.subagents.workspace_current(&job.lifetime) {
                continue;
            }
            let mut pending = Vec::new();
            for target in job.remaining {
                match self.subagents.hydration_current(&target) {
                    Some(false) => continue,
                    None => {
                        pending.push(target);
                        continue;
                    }
                    Some(true) => {}
                }
                if !self.ensure_subagents(target.id(), window, cx)? {
                    pending.push(target);
                } else {
                    changed = true;
                }
            }
            job.remaining = pending;
            if !job.remaining.is_empty() {
                self.subagents.hydrations.push(job);
            }
        }
        let owners = self
            .subagents
            .incarnations
            .iter()
            .map(|(id, inc)| (id.clone(), *inc))
            .collect::<Vec<_>>();
        for (id, incarnation) in owners {
            if self.sessions.try_read().is_ok() && !self.subagents.current(&id, incarnation) {
                self.retire_subagent_owner(&id, window, cx);
                changed = true;
            }
        }
        if self.sessions.try_read().is_ok() {
            let sources = self.subagents.sources(cx);
            if let Some(browser) = &self.subagents.browser {
                browser.update(cx, |browser, cx| {
                    browser.update_sources(sources.clone(), window, cx)
                });
            }
        }
        let requests = std::mem::take(
            &mut *self
                .subagents
                .restores
                .lock()
                .expect("subagents restore queue"),
        );
        let mut pending = Vec::new();
        for request in requests {
            if !self.dock.is_restore_current(&request, cx) {
                continue;
            }
            if !self.dock.can_complete_restore(&request, cx) {
                pending.push(request);
                continue;
            }
            let payload = self.subagent_payload(request.key())?;
            if let WorkspacePanelPayload::Subagents(id)
            | WorkspacePanelPayload::Agent { session_id: id, .. } = payload
                && self.sessions.read().resource(&id).is_none()
                && !self.subagents.eligible.contains_key(&id)
            {
                pending.push(request);
                continue;
            }
            // Restore resolves the current exact-owner observation, rather than
            // replaying a label captured by an earlier open event.
            self.subagents.labels.remove(request.key());
            match self.subagent_registration(request.key(), window, cx) {
                Ok(registration) => {
                    if self
                        .dock
                        .complete_restore(&request, registration, window, cx)
                        .is_err()
                    {
                        pending.push(request);
                    } else {
                        changed = true;
                    }
                }
                Err(error) => {
                    self.dock.fail_restore(&request, error, cx);
                }
            }
        }
        self.subagents
            .restores
            .lock()
            .expect("subagents restore queue")
            .extend(pending);
        Ok(changed)
    }
}

#[cfg(test)]
mod workspace_fence_tests {
    use super::*;
    use gpui_kit::{IntoElement, Render, Styled as _, TestAppContext, div};
    struct ColdBackend(minipi_api::ServiceId);
    impl minipi_api::Backend for ColdBackend {
        fn identity(&self) -> minipi_api::ServiceId {
            self.0.clone()
        }
        fn capabilities(&self) -> minipi_api::Capabilities {
            minipi_api::Capabilities {
                sessions: true,
                settings: true,
                extensions: false,
                files: false,
                file_save: false,
                workspace_registry: false,
                request_capacity: std::num::NonZeroUsize::new(32).unwrap(),
                subscription_capacity: std::num::NonZeroUsize::new(32).unwrap(),
                lifetime: minipi_api::LocalLifetimePolicy::desktop(),
            }
        }
        fn command(
            &self,
            command: minipi_api::Command,
        ) -> Result<minipi_api::RequestHandle<minipi_api::CommandResult>, minipi_api::BackendError>
        {
            panic!("workspace callbacks must not dispatch a command: {command:?}")
        }
        fn query(
            &self,
            _: minipi_api::Query,
        ) -> Result<minipi_api::RequestHandle<minipi_api::QueryResult>, minipi_api::BackendError>
        {
            unreachable!()
        }
        fn snapshot_subscribe(
            &self,
            _: Vec<minipi_api::identity::ResourceKey>,
            _: Option<minipi_api::Wake>,
        ) -> Result<minipi_api::SnapshotSubscription, minipi_api::BackendError> {
            Err(minipi_api::BackendError::new(
                minipi_api::ErrorCode::Busy,
                "cold workspace observer",
            ))
        }
        fn cancel(
            &self,
            _: &minipi_api::RequestId,
        ) -> Result<minipi_api::Cancellation, minipi_api::BackendError> {
            unreachable!()
        }
    }
    struct Empty;
    impl Render for Empty {
        fn render(&mut self, _: &mut Window, _: &mut gpui_kit::Context<Self>) -> impl IntoElement {
            div().size_full()
        }
    }
    #[gpui_kit::test]
    fn browser_sources_use_session_display_titles_and_localized_empty_fallback(
        cx: &mut TestAppContext,
    ) {
        use minipi_domain::{SessionSummary, settings::locale::SupportedLocale};
        let workspace = minipi_api::WorkspaceKey {
            backend: minipi_api::BackendId::parse("browser-titles").unwrap(),
            workspace: minipi_domain::workspace::WorkspaceId::parse("workspace").unwrap(),
        };
        let sessions = minipi_sessions_ui::SessionsHandle::from_backend(
            Arc::new(ColdBackend(minipi_api::ServiceId {
                backend: workspace.backend.clone(),
                epoch: 1,
            })),
            workspace,
            None,
        )
        .unwrap();
        let (_, cx) = cx.add_window_view(|_, _| Empty);
        cx.update(|window, cx| {
            let mut owner = SubagentsOwner::new(sessions, &mut PanelRegistry::default()).unwrap();
            for (id, name, display, first) in [
                (
                    "named",
                    Some("raw\nname"),
                    Some("Readable name"),
                    Some("Earlier prompt"),
                ),
                ("prompt", None, None, Some("Fix workspace deletion")),
                ("empty", None, None, None),
                ("duplicate", None, None, Some("Fix workspace deletion")),
            ] {
                let id = SessionId::new(id);
                owner.eligible.insert(
                    id.clone(),
                    SessionCapture {
                        id: id.clone(),
                        summary: SessionSummary {
                            id,
                            session_file: None,
                            workspace_root: "/fixture".into(),
                            name: name.map(str::to_owned),
                            name_display: display.map(Into::into),
                            first_message: first.map(Into::into),
                            last_activity: 0,
                            runtime_state: Default::default(),
                            unread_activity: false,
                        },
                        prompt: String::new(),
                        displayed: None,
                    },
                );
            }
            owner.set_locale(SupportedLocale::EnUs, window, cx);
            let titles = owner
                .sources(cx)
                .into_iter()
                .map(|s| (s.id.0, s.title))
                .collect::<HashMap<_, _>>();
            assert_eq!(titles["named"], "Readable name");
            assert_eq!(titles["prompt"], "Fix workspace deletion");
            assert_eq!(titles["duplicate"], titles["prompt"]);
            let mut i18n = minipi_i18n::I18n::new(SupportedLocale::EnUs);
            assert_eq!(
                titles["empty"],
                i18n.tr(minipi_i18n::message::MessageId::AppNewSessionName, &[])
            );
            owner.set_locale(SupportedLocale::ZhCn, window, cx);
            i18n.set_locale(SupportedLocale::ZhCn);
            assert_eq!(
                owner
                    .sources(cx)
                    .into_iter()
                    .find(|s| s.id.0 == "empty")
                    .unwrap()
                    .title,
                i18n.tr(minipi_i18n::message::MessageId::AppNewSessionName, &[])
            );
        });
    }
    #[gpui_kit::test]
    fn stale_workspace_browser_callbacks_and_jobs_cannot_adopt_same_workspace_replacement(
        cx: &mut TestAppContext,
    ) {
        let workspace = minipi_api::WorkspaceKey {
            backend: minipi_api::BackendId::parse("workspace-browser-fence").unwrap(),
            workspace: minipi_domain::workspace::WorkspaceId::parse("workspace").unwrap(),
        };
        let backend = Arc::new(ColdBackend(minipi_api::ServiceId {
            backend: workspace.backend.clone(),
            epoch: 1,
        }));
        let sessions =
            minipi_sessions_ui::SessionsHandle::from_backend(backend, workspace, None).unwrap();
        let (_, cx) = cx.add_window_view(|_, _| Empty);
        cx.update(|window, cx| {
            let original =
                SubagentsOwner::new(sessions.clone(), &mut PanelRegistry::default()).unwrap();
            let callbacks = original.browser_actions();
            let replacement = SubagentsOwner::new(sessions, &mut PanelRegistry::default()).unwrap();
            (callbacks.place)(SubagentPlacement::Sidebar, window, cx);
            (callbacks.hydrate)(Some(SessionId::new("late")), window, cx);
            (callbacks.close)(window, cx);
            let commands = std::mem::take(&mut *original.queue.borrow_mut());
            assert_eq!(
                commands.len(),
                3,
                "actual original callbacks kept their original queue"
            );
            for command in commands {
                let lifetime = match command {
                    Intent::Place(lifetime, _)
                    | Intent::Hydrate(lifetime, _)
                    | Intent::Close(lifetime) => lifetime,
                    _ => unreachable!(),
                };
                assert!(
                    !replacement.workspace_current(&lifetime),
                    "same WorkspaceKey cannot replace original owner authority"
                );
            }
            assert!(replacement.queue.borrow().is_empty());
            assert!(replacement.browser.is_none());
            assert!(
                !replacement.workspace_current(&original.lifetime),
                "queued hydration also retains the original lifetime"
            );
        });
    }
    #[gpui_kit::test]
    fn suspended_sidebar_cannot_resume_into_same_key_replacement_owner(cx: &mut TestAppContext) {
        let workspace = minipi_api::WorkspaceKey {
            backend: minipi_api::BackendId::parse("workspace-presentation-fence").unwrap(),
            workspace: minipi_domain::workspace::WorkspaceId::parse("workspace").unwrap(),
        };
        let backend = Arc::new(ColdBackend(minipi_api::ServiceId {
            backend: workspace.backend.clone(),
            epoch: 1,
        }));
        let sessions =
            minipi_sessions_ui::SessionsHandle::from_backend(backend, workspace, None).unwrap();
        let (_, cx) = cx.add_window_view(|_, _| Empty);
        cx.update(|window, cx| {
            let mut original =
                SubagentsOwner::new(sessions.clone(), &mut PanelRegistry::default()).unwrap();
            let browser = original.browser(None, window, cx).unwrap();
            original.sidebar = Some(browser.clone());
            let saved = original.suspend_presentations(cx);
            assert!(original.sidebar.is_none());
            assert_eq!(
                original.browser.as_ref().unwrap().entity_id(),
                browser.entity_id()
            );
            let mut replacement =
                SubagentsOwner::new(sessions, &mut PanelRegistry::default()).unwrap();
            // Even equal workspace and view identities cannot replace the exact
            // original owner lifetime captured by the suspension operation.
            replacement.browser = Some(browser);
            replacement.resume_presentations(saved, cx);
            assert!(replacement.sidebar.is_none());
            assert!(replacement.queue.borrow().is_empty());
        });
    }
}
