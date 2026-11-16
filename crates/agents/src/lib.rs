//! Agent directory: which agents exist, their durable session bindings and the
//! project/session-scoped settings a caller may read. Desktop supplies the
//! implementations; callers see descriptors, never concrete adapters.
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    time::Duration,
};

use octarium_agent_protocol::*;
use octarium_api::{BackendError, ErrorCode, WorkspaceKey};
use octarium_domain::{SessionId, workspace::ProjectId};
use octarium_store::workspaces::WorkspaceRegistryAdapter;
use octarium_sync::PoisonExt;

#[cfg(any(test, feature = "test-support"))]
pub mod test_support;

#[cfg(test)]
mod tests;

#[derive(Clone)]
pub struct AgentDirectory {
    registry: Arc<AgentRegistry>,
    legacy: AgentKey,
    scope: Option<(WorkspaceRegistryAdapter, WorkspaceKey)>,
    bindings: Arc<Mutex<HashMap<SessionId, AgentKey>>>,
    storage_override: Option<PathBuf>,
    native_bindings: Arc<Mutex<HashMap<SessionId, (AgentKey, NativeSessionIdentity)>>>,
}
impl AgentDirectory {
    pub fn new(registry: AgentRegistry, legacy: AgentKey) -> Result<Self, RegistryError> {
        registry.registration(&legacy)?;
        for key in registry.keys() {
            registry.catalog(key)?;
        }
        Ok(Self {
            registry: Arc::new(registry),
            legacy,
            scope: None,
            bindings: Default::default(),
            storage_override: None,
            native_bindings: Default::default(),
        })
    }
    pub fn scoped(&self, registry: WorkspaceRegistryAdapter, workspace: WorkspaceKey) -> Self {
        Self {
            registry: self.registry.clone(),
            legacy: self.legacy.clone(),
            scope: Some((registry, workspace)),
            bindings: Default::default(),
            storage_override: self.storage_override.clone(),
            native_bindings: Default::default(),
        }
    }
    pub fn with_storage_override(mut self, root: Option<PathBuf>) -> Self {
        self.storage_override = root;
        self
    }
    pub fn native_identity(&self, id: &SessionId) -> Option<NativeSessionIdentity> {
        if let Some((registry, scope)) = &self.scope {
            return registry
                .session_binding(id)
                .filter(|binding| {
                    binding.workspace_id == scope.workspace
                        && registry.registered(&scope.workspace).is_some()
                })
                .map(|binding| binding.native);
        }
        self.native_bindings
            .lock()
            .ok()?
            .get(id)
            .map(|(_, native)| native.clone())
    }
    fn native_id(&self, id: &SessionId) -> Result<SessionId, AgentCatalogError> {
        self.native_identity(id)
            .map(|native| native.session_id)
            .or_else(|| {
                // Explicit compatibility for injected single-adapter legacy hosts.
                (self.scope.is_none() && self.registry.len() == 1).then(|| id.clone())
            })
            .ok_or_else(|| AgentCatalogError::Conflict {
                detail: "Saved session has no confirmed native binding".into(),
            })
    }
    pub fn bound_catalog(
        &self,
        id: &SessionId,
    ) -> Result<Arc<dyn AgentCatalog>, AgentCatalogError> {
        let key = self.key(id).map_err(|error| AgentCatalogError::Denied {
            detail: error.to_string(),
        })?;
        let epoch = self
            .scope
            .as_ref()
            .map(|(registry, _)| {
                registry
                    .capture_current_authority()
                    .map(|authority| {
                        (
                            id.clone(),
                            authority.session_epochs.get(id).copied().unwrap_or(0),
                        )
                    })
                    .map_err(|error| AgentCatalogError::Denied {
                        detail: error.to_string(),
                    })
            })
            .transpose()?;
        Ok(Arc::new(DirectoryCatalog(self.clone(), Some(key), epoch)))
    }
    fn confirm_native(
        &self,
        id: &SessionId,
        key: &AgentKey,
        native: NativeSessionIdentity,
        revision: Option<u64>,
    ) -> Result<(), BackendError> {
        self.registry
            .catalog(key)
            .map_err(|e| BackendError::new(ErrorCode::Rejected, format!("{e:?}")))?
            .validate_identity(&native)
            .map_err(|e| BackendError::new(ErrorCode::Rejected, e.to_string()))?;
        if let Some((registry, scope)) = &self.scope {
            registry.confirm_session_launch(
                octarium_store::persistence::SessionBinding::new(
                    id.clone(),
                    scope.workspace.clone(),
                    key.clone(),
                    native.clone(),
                ),
                revision.expect("scoped launch authority"),
            )?;
        }
        let mut bindings = self.native_bindings.lock_or_recover();
        if self.scope.is_none()
            && (bindings
                .get(id)
                .is_some_and(|(agent, old)| agent != key || old != &native)
                || bindings.iter().any(|(local, (agent, old))| {
                    local != id && agent == key && old.session_id == native.session_id
                }))
        {
            return Err(BackendError::new(
                ErrorCode::Rejected,
                "Native session identity changed",
            ));
        }
        bindings.insert(id.clone(), (key.clone(), native));
        Ok(())
    }
    pub fn resolution_known(&self, key: &str) -> bool {
        self.registry
            .profile(&AgentKey::new(key))
            .is_ok_and(|profile| !matches!(profile.availability(), AgentAvailability::Unknown))
    }
    pub fn descriptors(&self) -> Vec<octarium_api::snapshots::AgentOption> {
        let mut options = self
            .registry
            .keys()
            .filter_map(|key| self.registry.profile(key).ok())
            .map(|profile| {
                let identity = profile.identity();
                let availability = profile.availability();
                let reason = match &availability {
                    AgentAvailability::Unavailable(unavailable) => Some(
                        unavailable
                            .hint
                            .clone()
                            .unwrap_or_else(|| format!("{:?}", unavailable.reason)),
                    ),
                    _ => None,
                };
                octarium_api::snapshots::AgentOption::new(
                    identity.key.as_str(),
                    identity.display_name,
                    !matches!(availability, AgentAvailability::Unavailable(_)),
                    reason,
                )
            })
            .collect::<Vec<_>>();
        options.sort_by(|a, b| a.key.cmp(&b.key));
        options
    }
    pub fn registration(&self, key: &str) -> Result<AgentRegistration, BackendError> {
        self.registry
            .registration(&AgentKey::new(key))
            .map_err(|_| BackendError::new(ErrorCode::Unsupported, "Agent is not registered"))
    }
    pub fn default_key(&self) -> AgentKey {
        self.legacy.clone()
    }
    pub fn bind(&self, id: &SessionId) -> Result<AgentKey, BackendError> {
        self.bind_selected(id, None)
    }
    /// Resolve provenance and registration before any durable ownership change.
    pub fn candidate_key(
        &self,
        id: &SessionId,
        requested: Option<&str>,
    ) -> Result<AgentKey, BackendError> {
        let cached = self.bindings.lock_or_recover().get(id).cloned();
        let durable = if let Some((registry, workspace)) = &self.scope {
            registry
                .session_agent(&workspace.workspace, id, self.legacy.as_str())?
                .map(AgentKey::new)
        } else {
            None
        };
        let native = self
            .scope
            .is_none()
            .then(|| {
                self.native_bindings
                    .lock_or_recover()
                    .get(id)
                    .map(|(agent, _)| agent.clone())
            })
            .flatten();
        let owner = durable.or(native).or(cached);
        if requested
            .is_some_and(|requested| owner.as_ref().is_some_and(|key| key.as_str() != requested))
        {
            return Err(BackendError::new(
                ErrorCode::Rejected,
                "session agent cannot be changed",
            ));
        }
        let key = match requested.map(AgentKey::new).or(owner) {
            Some(key) => key,
            None => {
                if let Some((registry, workspace)) = &self.scope {
                    let (_, project) =
                        registry.registered(&workspace.workspace).ok_or_else(|| {
                            BackendError::new(ErrorCode::NotFound, "workspace is not registered")
                        })?;
                    AgentKey::new(registry.project_agent(&project.id, self.legacy.as_str())?)
                } else {
                    self.legacy.clone()
                }
            }
        };
        self.registration(key.as_str())?;
        Ok(key)
    }
    pub fn candidate_catalog(
        &self,
        id: &SessionId,
        requested: Option<&str>,
    ) -> Result<Arc<dyn AgentCatalog>, BackendError> {
        self.registration(self.candidate_key(id, requested)?.as_str())?
            .catalog
            .ok_or_else(|| BackendError::new(ErrorCode::Unsupported, "Agent has no catalog"))
    }
    pub fn bind_selected(
        &self,
        id: &SessionId,
        requested: Option<&str>,
    ) -> Result<AgentKey, BackendError> {
        let selected = self.candidate_key(id, requested)?;
        let key = if let Some((registry, workspace)) = &self.scope {
            AgentKey::new(registry.bind_session_agent(
                &workspace.workspace,
                id.clone(),
                Some(selected.as_str()),
                self.legacy.as_str(),
            )?)
        } else {
            selected
        };
        self.registration(key.as_str())?;
        self.bindings
            .lock_or_recover()
            .insert(id.clone(), key.clone());
        Ok(key)
    }
    /// Atomically creates a new immutable owner and selects its project default.
    /// Unlike `bind_selected`, this requires a durable scoped registry.
    pub fn bind_new_with_project_agent(
        &self,
        id: &SessionId,
        agent: &str,
    ) -> Result<AgentKey, BackendError> {
        let selected = self.candidate_key(id, Some(agent))?;
        let (registry, workspace) = self.scope.as_ref().ok_or_else(|| {
            BackendError::new(
                ErrorCode::Unsupported,
                "atomic project agent creation unavailable",
            )
        })?;
        let (agent, _) = registry.bind_new_session_with_project_agent(
            &workspace.workspace,
            id.clone(),
            selected.as_str(),
            self.legacy.as_str(),
        )?;
        // The scoped reader resolves committed ownership from the registry;
        // there is no second fallible publication after the durable commit.
        Ok(AgentKey::new(agent))
    }

    pub fn key(&self, id: &SessionId) -> Result<AgentKey, BackendError> {
        if let Some((registry, workspace)) = &self.scope {
            return registry
                .session_agent(&workspace.workspace, id, self.legacy.as_str())?
                .map(AgentKey::new)
                .ok_or_else(|| {
                    BackendError::new(ErrorCode::NotFound, "session is not registered")
                });
        }
        // Identity and its agent are published atomically in the native map.
        // Prefer that pair over the provisional pre-start routing cache.
        if let Some((agent, _)) = self.native_bindings.lock_or_recover().get(id) {
            return Ok(agent.clone());
        }
        Ok(self
            .bindings
            .lock_or_recover()
            .get(id)
            .cloned()
            .unwrap_or_else(|| self.legacy.clone()))
    }
    pub fn profile(&self, id: &SessionId) -> Option<Arc<dyn AgentProfile>> {
        self.key(id)
            .ok()
            .and_then(|key| self.registry.profile(&key).ok())
    }
    pub fn catalog(&self, id: &SessionId) -> Result<Arc<dyn AgentCatalog>, AgentCatalogError> {
        let key = self.key(id).map_err(|error| AgentCatalogError::Denied {
            detail: error.to_string(),
        })?;
        self.registry
            .catalog(&key)
            .map_err(|error| error.as_catalog_error())
    }
    pub fn session_root(
        &self,
        id: &SessionId,
        workspace: &Path,
    ) -> Result<PathBuf, AgentCatalogError> {
        match &self.storage_override {
            Some(root) => Ok(root.clone()),
            None => self.catalog(id)?.storage_root(workspace),
        }
    }
    pub fn project_catalog(
        &self,
        registry: &WorkspaceRegistryAdapter,
        project: &ProjectId,
    ) -> Result<ModelCatalog, String> {
        let key = registry
            .project_agent(project, self.legacy.as_str())
            .map_err(|error| error.to_string())?;
        self.registration(&key)
            .map_err(|error| error.to_string())?
            .catalog
            .ok_or("Agent has no catalog")?
            .model_catalog(project.as_path())
            .map_err(|error| error.to_string())
    }
    pub fn project_settings(
        &self,
        registry: &WorkspaceRegistryAdapter,
        project: &ProjectId,
        agent: Option<&str>,
    ) -> Result<octarium_api::snapshots::ProjectAgentSettings, String> {
        let selected = registry
            .project_agent(project, self.legacy.as_str())
            .map_err(|e| e.to_string())?;
        let key = agent.unwrap_or(&selected);
        let registration = self.registration(key).map_err(|e| e.to_string())?;
        let session_settings_required = registration.profile.settings_discovery()
            == octarium_agent_protocol::SettingsDiscovery::Session;
        let settings = match registration
            .catalog
            .ok_or("Agent has no catalog")?
            .model_catalog(project.as_path())
        {
            Ok(catalog) => settings_snapshot(&catalog),
            Err(error) => octarium_api::snapshots::SettingsSnapshot {
                catalog_error: Some(error.to_string()),
                ..Default::default()
            },
        };
        Ok(octarium_api::snapshots::ProjectAgentSettings::new(
            self.descriptors(),
            key,
            octarium_api::snapshots::SettingsSnapshot {
                agent: Some(key.into()),
                project_agent: Some(selected.clone()),
                project: Some(project.clone()),
                agents: self.descriptors(),
                session_settings_required,
                ..settings
            },
        ))
    }
    pub fn choose_project(
        &self,
        registry: &WorkspaceRegistryAdapter,
        project: &ProjectId,
        key: &str,
    ) -> Result<(), BackendError> {
        self.registration(key)?;
        registry.set_project_agent(project, key.to_owned(), self.legacy.as_str())?;
        Ok(())
    }
    pub fn host(&self) -> Box<dyn AgentRuntimeHost> {
        Box::new(DirectoryHost {
            directory: self.clone(),
            hosts: HashMap::new(),
            permission_consumer: Default::default(),
            wake: None,
            logger: None,
            identities: HashMap::new(),
        })
    }
    pub fn composite_catalog(&self) -> Arc<dyn AgentCatalog> {
        Arc::new(DirectoryCatalog(self.clone(), None, None))
    }
}

pub fn settings_snapshot(catalog: &ModelCatalog) -> octarium_api::snapshots::SettingsSnapshot {
    use octarium_api::{
        commands::{ModelChoice, ThinkingChoice},
        snapshots::*,
    };
    let models = catalog
        .models
        .iter()
        .map(|model| ModelOption {
            identity: ModelChoice {
                provider: model.provider.clone(),
                id: model.id.clone(),
            },
            name: model.name.clone(),
            reasoning: model.reasoning,
            context_window: model
                .metadata
                .get("contextWindow")
                .and_then(serde_json::Value::as_u64),
            levels: catalog
                .capabilities_of(&model.identity())
                .map(|cap| {
                    cap.levels
                        .iter()
                        .map(|level| ThinkingChoice(level.as_str().into()))
                        .collect()
                })
                .unwrap_or_default(),
        })
        .collect::<Vec<_>>();
    let choice = catalog.default.model.as_ref().map(|model| ModelChoice {
        provider: model.provider.clone(),
        id: model.id.clone(),
    });
    let selected = catalog
        .default
        .model
        .as_ref()
        .and_then(|model| catalog.model(model));
    let local = Selection {
        model: choice.clone(),
        selected_model: selected.map(|model| SelectedModel {
            identity: choice.clone().unwrap(),
            name: model.name.clone(),
            reasoning: model.reasoning,
            context_window: model
                .metadata
                .get("contextWindow")
                .and_then(serde_json::Value::as_u64),
        }),
        thinking: catalog
            .default
            .thinking
            .as_ref()
            .map(|level| ThinkingChoice(level.as_str().into())),
    };
    let levels = catalog
        .default
        .model
        .as_ref()
        .and_then(|model| catalog.capabilities_of(model))
        .map(|cap| {
            cap.levels
                .iter()
                .map(|level| ThinkingChoice(level.as_str().into()))
                .collect()
        })
        .unwrap_or_default();
    SettingsSnapshot {
        local: Some(local),
        models,
        levels_model: choice,
        levels,
        catalog_loaded: true,
        ..Default::default()
    }
}

struct DirectoryHost {
    directory: AgentDirectory,
    hosts: HashMap<AgentKey, Box<dyn AgentRuntimeHost>>,
    permission_consumer: octarium_domain::session::permission::PermissionConsumer,
    wake: Option<AgentWake>,
    logger: Option<octarium_logging::Logger>,
    identities: HashMap<SessionId, octarium_logging::LogContext>,
}
impl DirectoryHost {
    fn selected(
        &mut self,
        id: &SessionId,
    ) -> Result<&mut Box<dyn AgentRuntimeHost>, AgentCommandError> {
        let key = self
            .directory
            .key(id)
            .map_err(|e| AgentCommandError::Rejected {
                code: None,
                message: e.to_string(),
            })?;
        self.hosts
            .get_mut(&key)
            .ok_or_else(|| AgentCommandError::NotRunning {
                session_id: id.clone(),
            })
    }
}
impl AgentRuntimeHost for DirectoryHost {
    fn set_permission_consumer(
        &mut self,
        consumer: octarium_domain::session::permission::PermissionConsumer,
    ) {
        self.permission_consumer = consumer.clone();
        for host in self.hosts.values_mut() {
            host.set_permission_consumer(consumer.clone());
        }
    }
    fn set_logger(&mut self, logger: Option<octarium_logging::Logger>) {
        self.logger = logger.clone();
        for host in self.hosts.values_mut() {
            host.set_logger(logger.clone());
        }
    }
    fn bind_session_identity(&mut self, id: &SessionId, identity: octarium_logging::LogContext) {
        self.identities.insert(id.clone(), identity);
    }
    fn set_event_ready_wake(&mut self, wake: Option<AgentWake>) {
        self.wake = wake.clone();
        for host in self.hosts.values_mut() {
            host.set_event_ready_wake(wake.clone());
        }
    }
    fn status(&self, id: &SessionId) -> AgentStatus {
        self.directory
            .key(id)
            .ok()
            .and_then(|key| self.hosts.get(&key))
            .map_or(AgentStatus::NotRunning, |host| host.status(id))
    }
    fn start(
        &mut self,
        mut request: AgentLaunchRequest,
    ) -> Result<AgentStartResult, AgentStartError> {
        let selected = self
            .directory
            .candidate_key(&request.session, None)
            .map_err(|e| AgentStartError::InvalidResume {
                detail: e.to_string(),
            })?;
        let (key, revision) = if let Some((registry, scope)) = &self.directory.scope {
            let (agent, revision) = registry
                .bind_session_launch(
                    &scope.workspace,
                    request.session.clone(),
                    Some(selected.as_str()),
                    self.directory.legacy.as_str(),
                )
                .map_err(|e| AgentStartError::InvalidResume {
                    detail: e.to_string(),
                })?;
            (AgentKey::new(agent), Some(revision))
        } else {
            (
                self.directory.bind(&request.session).map_err(|e| {
                    AgentStartError::InvalidResume {
                        detail: e.to_string(),
                    }
                })?,
                None,
            )
        };
        if !self.hosts.contains_key(&key) {
            let registration = self.directory.registry.registration(&key).map_err(|e| {
                AgentStartError::Unavailable {
                    reason: format!("{e:?}"),
                    hint: None,
                }
            })?;
            let mut host = registration.factory.host();
            host.set_permission_consumer(self.permission_consumer.clone());
            host.set_logger(self.logger.clone());
            host.set_event_ready_wake(self.wake.clone());
            self.hosts.insert(key.clone(), host);
        }
        if request.storage_root.is_none() {
            request.storage_root = Some(
                self.directory
                    .session_root(&request.session, &request.workspace)
                    .map_err(|e| AgentStartError::InvalidResume {
                        detail: e.to_string(),
                    })?,
            );
        }
        if let Some(native) = self.directory.native_identity(&request.session) {
            self.directory
                .catalog(&request.session)
                .and_then(|catalog| catalog.validate_identity(&native))
                .map_err(|e| AgentStartError::InvalidResume {
                    detail: e.to_string(),
                })?;
            if request
                .resume
                .as_ref()
                .is_some_and(|locator| locator != &native.locator)
            {
                return Err(AgentStartError::InvalidResume {
                    detail: "Native locator conflicts with session binding".into(),
                });
            }
            request.resume = Some(native.locator);
        }
        let id = request.session.clone();
        let host = self.hosts.get_mut(&key).unwrap();
        if let Some(identity) = self.identities.remove(&request.session) {
            host.bind_session_identity(&request.session, identity);
        }
        let started = host.start(request)?;
        if let Err(error) =
            self.directory
                .confirm_native(&id, &key, started.native.clone(), revision)
        {
            let _ = host.stop(&id, Duration::from_secs(1));
            return Err(AgentStartError::InvalidResume {
                detail: error.to_string(),
            });
        }
        Ok(started)
    }
    fn send(
        &mut self,
        id: &SessionId,
        intent: SessionIntent,
    ) -> Result<Receipt, AgentCommandError> {
        self.selected(id)?.send(id, intent)
    }
    fn extension_response_typed(
        &mut self,
        id: &SessionId,
        reply: ExtensionReply,
    ) -> Result<(), AgentCommandError> {
        self.selected(id)?.extension_response_typed(id, reply)
    }
    fn stop(&mut self, id: &SessionId, timeout: Duration) -> AgentStopOutcome {
        match self.selected(id) {
            Ok(host) => host.stop(id, timeout),
            Err(_) => AgentStopOutcome::NotRunning {
                session_id: id.clone(),
            },
        }
    }
    fn poll(&mut self) -> Vec<AgentEnvelope> {
        self.hosts
            .values_mut()
            .flat_map(|host| host.poll())
            .collect()
    }
    fn queue_custody(&mut self) -> Option<&mut dyn QueueCustody> {
        Some(self)
    }
    fn subagents(&mut self) -> Option<&mut dyn SubagentObserver> {
        Some(self)
    }
}
impl QueueCustody for DirectoryHost {
    fn dispatch_policy(
        &mut self,
        id: &SessionId,
        generation: u64,
    ) -> octarium_agent_protocol::QueueDispatchPolicy {
        self.selected(id)
            .ok()
            .and_then(|host| host.queue_custody())
            .map_or(
                octarium_agent_protocol::QueueDispatchPolicy::HostManaged,
                |port| port.dispatch_policy(id, generation),
            )
    }
    fn hold_dispatch(
        &mut self,
        id: &SessionId,
        generation: u64,
    ) -> Option<octarium_agent_protocol::QueueDispatchHold> {
        self.selected(id)
            .ok()?
            .queue_custody()?
            .hold_dispatch(id, generation)
    }
    fn dispatch_gate(
        &mut self,
        id: &SessionId,
        generation: u64,
    ) -> Option<octarium_agent_protocol::QueueDispatchGate> {
        self.selected(id)
            .ok()?
            .queue_custody()?
            .dispatch_gate(id, generation)
    }
    fn replay(
        &mut self,
        id: &SessionId,
        generation: u64,
        original: &Receipt,
        intent: SessionIntent,
    ) -> Result<Receipt, AgentCommandError> {
        self.selected(id)?
            .queue_custody()
            .ok_or(AgentCommandError::InvalidCommand)?
            .replay(id, generation, original, intent)
    }
    fn reserve(&mut self, id: &SessionId, generation: u64) -> bool {
        self.selected(id)
            .ok()
            .and_then(|host| host.queue_custody())
            .is_some_and(|port| port.reserve(id, generation))
    }
    fn drained(&mut self, id: &SessionId, generation: u64) -> bool {
        self.selected(id)
            .ok()
            .and_then(|host| host.queue_custody())
            .is_some_and(|port| port.drained(id, generation))
    }
    fn release(&mut self, id: &SessionId, generation: u64) {
        if let Some(port) = self.selected(id).ok().and_then(|host| host.queue_custody()) {
            port.release(id, generation);
        }
    }
}
impl SubagentObserver for DirectoryHost {
    fn validate(
        &mut self,
        id: &SessionId,
        action: &SubagentAction,
    ) -> Result<(), AgentCommandError> {
        self.selected(id)?
            .subagents()
            .ok_or(AgentCommandError::Unsupported {
                capability: Capability::SubagentControl,
            })?
            .validate(id, action)
    }
    fn discover(&mut self, id: &SessionId) -> Result<Receipt, AgentCommandError> {
        self.selected(id)?
            .subagents()
            .ok_or(AgentCommandError::Unsupported {
                capability: Capability::SubagentControl,
            })?
            .discover(id)
    }
    fn refresh(&mut self, id: &SessionId) -> Result<Receipt, AgentCommandError> {
        self.selected(id)?
            .subagents()
            .ok_or(AgentCommandError::Unsupported {
                capability: Capability::SubagentControl,
            })?
            .refresh(id)
    }
    fn inspect(
        &mut self,
        id: &SessionId,
        request: octarium_domain::session::subagents::SubagentInspectionRequest,
    ) -> Result<Receipt, AgentCommandError> {
        self.selected(id)?
            .subagents()
            .ok_or(AgentCommandError::Unsupported {
                capability: Capability::SubagentControl,
            })?
            .inspect(id, request)
    }
    fn steer(
        &mut self,
        id: &SessionId,
        request: octarium_domain::session::subagents::observation::ObservationSteerRequest,
    ) -> Result<Receipt, AgentCommandError> {
        self.selected(id)?
            .subagents()
            .ok_or(AgentCommandError::Unsupported {
                capability: Capability::SubagentControl,
            })?
            .steer(id, request)
    }
}

struct DirectoryCatalog(AgentDirectory, Option<AgentKey>, Option<(SessionId, u64)>);
impl AgentCatalog for DirectoryCatalog {
    fn open_history_pages(
        &self,
        workspace: &Path,
        identity: &NativeSessionIdentity,
        limits: octarium_agent_protocol::HistoryOpenLimits,
    ) -> Result<
        Box<dyn octarium_agent_protocol::HistoryPageSource>,
        octarium_agent_protocol::HistoryPageError,
    > {
        // Only a catalog captured from an immutable session owner can route this
        // port. Never guess an adapter from an opaque native session ID.
        let owner = self.1.as_ref().ok_or(AgentCatalogError::Unsupported)?;
        let (local, epoch) = self.2.as_ref().ok_or(AgentCatalogError::Unsupported)?;
        {
            let current = self
                .0
                .scope
                .as_ref()
                .and_then(|(registry, _)| registry.capture_current_authority().ok());
            if current
                .as_ref()
                .and_then(|authority| authority.session_epochs.get(local))
                != Some(epoch)
                || self.0.native_identity(local).as_ref() != Some(identity)
                || self.0.key(local).ok().as_ref() != Some(owner)
            {
                return Err(AgentCatalogError::Conflict {
                    detail: "History source no longer matches captured session ownership".into(),
                }
                .into());
            }
        }
        let catalog = self
            .0
            .registry
            .catalog(owner)
            .map_err(|error| error.as_catalog_error())?;
        catalog.validate_identity(identity)?;
        catalog.open_history_pages(workspace, identity, limits)
    }
    fn requires_runtime_history(&self, id: &SessionId) -> bool {
        self.0.catalog(id).is_ok_and(|catalog| {
            let native = self.0.native_identity(id);
            catalog.requires_runtime_history(
                native.as_ref().map_or(id, |identity| &identity.session_id),
            )
        })
    }
    fn retained_history(
        &self,
        entries: &[octarium_domain::session::history::EntryMeta],
        leaf: Option<String>,
    ) -> Result<octarium_domain::session::history::HistoryBatch, AgentCatalogError> {
        // This catalog is captured from the immutable session owner. Never probe
        // other adapters or use the currently selected project agent to decode.
        self.0
            .registry
            .catalog(self.1.as_ref().ok_or(AgentCatalogError::Unsupported)?)
            .map_err(|error| error.as_catalog_error())?
            .retained_history(entries, leaf)
    }
    fn execution_source(
        &self,
        request: &AgentLaunchRequest,
    ) -> Result<Option<octarium_agent_protocol::catalog::ExecutionSource>, AgentCatalogError> {
        if self.0.scope.is_none() && self.0.registry.len() > 1 && request.resume.is_some() {
            return Err(AgentCatalogError::Denied {
                detail: "Saved execution admission requires a workspace-scoped agent directory"
                    .into(),
            });
        }
        let mut native_request = request.clone();
        if let Some(native) = self.0.native_identity(&request.session) {
            self.0
                .catalog(&request.session)?
                .validate_identity(&native)?;
            if request
                .resume
                .as_ref()
                .is_some_and(|locator| locator != &native.locator)
            {
                return Err(AgentCatalogError::Conflict {
                    detail: "Native locator conflicts with session binding".into(),
                });
            }
            native_request.session = native.session_id;
            native_request.resume = Some(native.locator);
        } else if request.resume.is_some() {
            native_request.session = self.0.native_id(&request.session)?;
        } else {
            return Ok(None);
        }
        self.0
            .catalog(&request.session)?
            .execution_source(&native_request)
    }
    fn execution_file(
        &self,
        workspace: &Path,
        storage: &Path,
        expected: &SessionId,
        explicit: Option<&Path>,
    ) -> Result<Option<PathBuf>, AgentCatalogError> {
        if self.0.scope.is_none() && self.0.registry.len() > 1 {
            return Err(AgentCatalogError::Unsupported);
        }
        let bound = self.0.native_identity(expected);
        let explicit = bound
            .as_ref()
            .and_then(|native| native.locator.as_file())
            .or(explicit);
        if explicit.is_none() && bound.is_none() {
            return Ok(None);
        }
        self.0.catalog(expected)?.execution_file(
            workspace,
            storage,
            &self.0.native_id(expected)?,
            explicit,
        )
    }
    fn source_identity_for(
        &self,
        expected: &SessionId,
        prefix: &[u8],
    ) -> Result<octarium_agent_protocol::catalog::SavedSourceIdentity, AgentCatalogError> {
        if self.0.scope.is_none() && self.0.registry.len() > 1 {
            return Err(AgentCatalogError::Unsupported);
        }
        let identity = self
            .0
            .catalog(expected)?
            .source_identity_for(&self.0.native_id(expected)?, prefix)?;
        if identity.session != self.0.native_id(expected)? {
            return Err(AgentCatalogError::Conflict {
                detail: "Native source identity changed".into(),
            });
        }
        Ok(octarium_agent_protocol::catalog::SavedSourceIdentity {
            session: expected.clone(),
            ..identity
        })
    }
    fn storage_root(&self, workspace: &Path) -> Result<PathBuf, AgentCatalogError> {
        self.0
            .registry
            .catalog(self.1.as_ref().unwrap_or(&self.0.legacy))
            .map_err(|e| e.as_catalog_error())?
            .storage_root(workspace)
    }
    fn saved_sessions(
        &self,
        workspace: &Path,
        storage: &Path,
    ) -> Result<Vec<SavedSession>, AgentCatalogError> {
        let mut sessions = vec![];
        let mut ids = std::collections::HashSet::new();
        for key in self.0.registry.keys() {
            let catalog = self
                .0
                .registry
                .catalog(key)
                .map_err(|e| e.as_catalog_error())?;
            let root = match &self.0.storage_override {
                Some(_) => storage.to_path_buf(),
                None => catalog.storage_root(workspace)?,
            };
            for mut saved in catalog.saved_sessions(workspace, &root)? {
                let native = catalog.saved_identity(&saved)?;
                catalog.validate_identity(&native)?;
                let persisted = self.0.scope.as_ref().and_then(|(registry, _)| {
                    registry.find_native_binding(key, &native.session_id)
                });
                if let Some(binding) = &persisted
                    && self
                        .0
                        .scope
                        .as_ref()
                        .is_some_and(|(_, scope)| binding.workspace_id != scope.workspace)
                {
                    continue;
                }
                if !ids.insert((key.clone(), native.session_id.clone())) {
                    return Err(AgentCatalogError::Conflict {
                        detail: "Duplicate native identity in discovery".into(),
                    });
                }
                if persisted
                    .as_ref()
                    .is_some_and(|binding| binding.native != native)
                {
                    return Err(AgentCatalogError::Conflict {
                        detail: "Native locator changed during discovery".into(),
                    });
                }
                let confirmed = self.0.native_bindings.lock_or_recover();
                let local = persisted
                    .map(|binding| binding.session_id)
                    .or_else(|| {
                        confirmed
                            .iter()
                            .find(|(_, (agent, value))| agent == key && value == &native)
                            .map(|(id, _)| id.clone())
                    })
                    .unwrap_or_else(SessionId::new_provisional);
                saved.binding = Some(octarium_agent_protocol::catalog::SavedSessionBinding {
                    agent: key.clone(),
                    native,
                });
                saved.summary.id = local;
                sessions.push(saved);
            }
        }
        Ok(sessions)
    }
    fn admit_sessions(
        &self,
        sessions: Vec<SavedSession>,
    ) -> Result<Vec<SavedSession>, AgentCatalogError> {
        let candidates = sessions
            .iter()
            .map(|saved| {
                let binding =
                    saved
                        .binding
                        .as_ref()
                        .ok_or_else(|| AgentCatalogError::Conflict {
                            detail: "Discovery provenance was lost".into(),
                        })?;
                self.0
                    .registry
                    .catalog(&binding.agent)
                    .map_err(|error| error.as_catalog_error())?
                    .validate_identity(&binding.native)?;
                if saved.native != binding.native.locator {
                    return Err(AgentCatalogError::Conflict {
                        detail: "Discovery locator changed".into(),
                    });
                }
                Ok((
                    saved.summary.id.clone(),
                    binding.agent.clone(),
                    binding.native.clone(),
                ))
            })
            .collect::<Result<Vec<_>, AgentCatalogError>>()?;
        let mut memory = self
            .0
            .scope
            .is_none()
            .then(|| self.0.native_bindings.lock_or_recover());
        let locals = if let Some((registry, scope)) = &self.0.scope {
            registry
                .admit_native_sessions(&scope.workspace, candidates.clone())
                .map_err(|error| AgentCatalogError::Conflict {
                    detail: error.to_string(),
                })?
        } else {
            let mut proposed = memory.as_deref().expect("unscoped bindings").clone();
            let mut seen = std::collections::HashSet::new();
            let mut locals = Vec::with_capacity(candidates.len());
            for (id, agent, native) in &candidates {
                if !seen.insert((agent.clone(), native.session_id.clone())) {
                    return Err(AgentCatalogError::Conflict {
                        detail: "Duplicate native identity in discovery admission".into(),
                    });
                }
                let existing = proposed.iter().find(|(_, (key, value))| {
                    key == agent && value.session_id == native.session_id
                });
                let local = match existing {
                    Some((local, (_, old))) if old == native && local == id => local.clone(),
                    Some(_) => {
                        return Err(AgentCatalogError::Conflict {
                            detail: "Native locator changed during admission".into(),
                        });
                    }
                    None => id.clone(),
                };
                if proposed
                    .get(&local)
                    .is_some_and(|old| old != &(agent.clone(), native.clone()))
                {
                    return Err(AgentCatalogError::Conflict {
                        detail: "Local session binding changed during admission".into(),
                    });
                }
                proposed.insert(local.clone(), (agent.clone(), native.clone()));
                locals.push(local);
            }
            **memory.as_mut().expect("unscoped bindings") = proposed;
            locals
        };
        let unscoped = memory.is_some();
        drop(memory);
        let mut accepted = Vec::with_capacity(sessions.len());
        for ((mut saved, local), (_, agent, native)) in
            sessions.into_iter().zip(locals).zip(candidates)
        {
            saved.summary.id = local.clone();
            self.0
                .bindings
                .lock_or_recover()
                .insert(local.clone(), agent.clone());
            if !unscoped {
                self.0
                    .native_bindings
                    .lock_or_recover()
                    .insert(local, (agent, native));
            }
            accepted.push(saved);
        }
        Ok(accepted)
    }
    fn confirmed_identity(&self, id: &SessionId) -> Option<NativeSessionIdentity> {
        self.0.native_identity(id)
    }
    fn open_saved(
        &self,
        workspace: &Path,
        id: &SessionId,
        native: &NativeSessionRef,
    ) -> Result<SavedOpening, AgentCatalogError> {
        let catalog = self.0.catalog(id)?;
        let bound = self.0.native_identity(id);
        if let Some(identity) = &bound {
            catalog.validate_identity(identity)?;
            if &identity.locator != native {
                return Err(AgentCatalogError::Conflict {
                    detail: "Saved source differs from confirmed native binding".into(),
                });
            }
        }
        let mut opened = if bound.is_none() && self.0.scope.is_some() {
            // An explicit legacy file is evidence of a native identity, never
            // evidence of local ownership. Admission remains fenced by the
            // original retained session and membership epoch below.
            use std::io::Read as _;
            let path = native
                .as_file()
                .filter(|path| path.is_absolute())
                .ok_or(AgentCatalogError::Unsupported)?;
            let mut options = std::fs::OpenOptions::new();
            options.read(true);
            #[cfg(unix)]
            {
                use std::os::unix::fs::OpenOptionsExt as _;
                options.custom_flags(libc::O_NONBLOCK);
            }
            let mut file = options.open(path).map_err(|error| AgentCatalogError::Io {
                detail: error.to_string(),
            })?;
            if !file.metadata().is_ok_and(|metadata| metadata.is_file()) {
                return Err(AgentCatalogError::Corrupt {
                    detail: "Saved source is not a regular file".into(),
                });
            }
            let mut bytes = Vec::new();
            (&mut file)
                .take(16 * 1024 * 1024 + 1)
                .read_to_end(&mut bytes)
                .map_err(|error| AgentCatalogError::Io {
                    detail: error.to_string(),
                })?;
            let prefix = bytes
                .split(|byte| *byte == b'\n')
                .next()
                .unwrap_or_default();
            if bytes.len() > 16 * 1024 * 1024 || prefix.len() > 8192 {
                return Err(AgentCatalogError::Corrupt {
                    detail: "Saved source exceeds capture bound".into(),
                });
            }
            let source = catalog.source_identity(prefix)?;
            let captured = catalog.read_captured(workspace, &source.session, native, &bytes)?;
            let identity = NativeSessionIdentity::new(source.session, native.clone());
            catalog.validate_identity(&identity)?;
            SavedOpening {
                session: id.clone(),
                native: native.clone(),
                history: captured.history,
                binding: Some(SavedSessionBinding {
                    agent: self.0.key(id).map_err(|error| AgentCatalogError::Denied {
                        detail: error.to_string(),
                    })?,
                    native: identity,
                }),
            }
        } else {
            catalog.open_saved(workspace, &self.0.native_id(id)?, native)?
        };
        opened.session = id.clone();
        Ok(opened)
    }
    fn admit_opening(&self, opening: SavedOpening) -> Result<SavedOpening, AgentCatalogError> {
        if let Some(binding) = &opening.binding {
            let key = self
                .0
                .key(&opening.session)
                .map_err(|error| AgentCatalogError::Denied {
                    detail: error.to_string(),
                })?;
            if binding.agent != key || binding.native.locator != opening.native {
                return Err(AgentCatalogError::Conflict {
                    detail: "Saved opening provenance changed".into(),
                });
            }
            let epoch = self
                .2
                .as_ref()
                .filter(|(id, _)| id == &opening.session)
                .map(|(_, epoch)| *epoch)
                .ok_or_else(|| AgentCatalogError::Conflict {
                    detail: "Saved opening has no captured membership authority".into(),
                })?;
            self.0
                .confirm_native(&opening.session, &key, binding.native.clone(), Some(epoch))
                .map_err(|error| AgentCatalogError::Conflict {
                    detail: error.to_string(),
                })?;
        }
        Ok(opening)
    }
    fn model_catalog(&self, workspace: &Path) -> Result<ModelCatalog, AgentCatalogError> {
        self.0
            .registry
            .catalog(self.1.as_ref().unwrap_or(&self.0.legacy))
            .map_err(|e| e.as_catalog_error())?
            .model_catalog(workspace)
    }
    fn read_captured(
        &self,
        workspace: &Path,
        id: &SessionId,
        native: &NativeSessionRef,
        bytes: &[u8],
    ) -> Result<CapturedHistory, AgentCatalogError> {
        let catalog = self.0.catalog(id)?;
        if let Some(identity) = self.0.native_identity(id) {
            catalog.validate_identity(&identity)?;
            if &identity.locator != native {
                return Err(AgentCatalogError::Conflict {
                    detail: "Captured source differs from confirmed native binding".into(),
                });
            }
        }
        catalog.read_captured(workspace, &self.0.native_id(id)?, native, bytes)
    }
    fn native_ref(&self, workspace: &Path, path: &Path) -> Option<NativeSessionRef> {
        if let Some(key) = &self.1 {
            return self
                .0
                .registry
                .catalog(key)
                .ok()?
                .native_ref(workspace, path);
        }
        let mut found = None;
        for key in self.0.registry.keys() {
            if let Some(native) = self
                .0
                .registry
                .catalog(key)
                .ok()?
                .native_ref(workspace, path)
            {
                if found.is_some() {
                    return None;
                }
                found = Some(native);
            }
        }
        found
    }
}
