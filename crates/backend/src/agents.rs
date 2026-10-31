//! Backend-owned agent access. Desktop supplies implementations; callers see
//! descriptors and project/session-scoped settings, never concrete adapters.
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    time::Duration,
};

use minipi_agent_protocol::*;
use minipi_api::{BackendError, ErrorCode, WorkspaceKey};
use minipi_domain::{SessionId, workspace::ProjectId};

use crate::workspaces::api::WorkspaceRegistryAdapter;

#[cfg(test)]
mod tests;

#[derive(Clone)]
pub struct AgentDirectory {
    registry: Arc<AgentRegistry>,
    legacy: AgentKey,
    scope: Option<(WorkspaceRegistryAdapter, WorkspaceKey)>,
    bindings: Arc<Mutex<HashMap<SessionId, AgentKey>>>,
    storage_override: Option<PathBuf>,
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
        })
    }
    pub(crate) fn scoped(
        &self,
        registry: WorkspaceRegistryAdapter,
        workspace: WorkspaceKey,
    ) -> Self {
        Self {
            registry: self.registry.clone(),
            legacy: self.legacy.clone(),
            scope: Some((registry, workspace)),
            bindings: Default::default(),
            storage_override: self.storage_override.clone(),
        }
    }
    pub(crate) fn with_storage_override(mut self, root: Option<PathBuf>) -> Self {
        self.storage_override = root;
        self
    }
    pub(crate) fn resolution_known(&self, key: &str) -> bool {
        self.registry
            .profile(&AgentKey::new(key))
            .is_ok_and(|profile| !matches!(profile.availability(), AgentAvailability::Unknown))
    }
    pub fn descriptors(&self) -> Vec<minipi_api::snapshots::AgentOption> {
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
                minipi_api::snapshots::AgentOption::new(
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
    pub(crate) fn registration(&self, key: &str) -> Result<AgentRegistration, BackendError> {
        self.registry
            .registration(&AgentKey::new(key))
            .map_err(|_| BackendError::new(ErrorCode::Unsupported, "Agent is not registered"))
    }
    pub(crate) fn default_key(&self) -> AgentKey {
        self.legacy.clone()
    }
    pub(crate) fn bind(&self, id: &SessionId) -> Result<AgentKey, BackendError> {
        self.bind_selected(id, None)
    }
    /// Resolve provenance and registration before any durable ownership change.
    pub(crate) fn candidate_key(
        &self,
        id: &SessionId,
        requested: Option<&str>,
    ) -> Result<AgentKey, BackendError> {
        let cached = self.bindings.lock().unwrap().get(id).cloned();
        let durable = if let Some((registry, workspace)) = &self.scope {
            registry
                .session_agent(&workspace.workspace, id, self.legacy.as_str())?
                .map(AgentKey::new)
        } else {
            None
        };
        let owner = durable.or(cached);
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
    pub(crate) fn candidate_catalog(
        &self,
        id: &SessionId,
        requested: Option<&str>,
    ) -> Result<Arc<dyn AgentCatalog>, BackendError> {
        self.registration(self.candidate_key(id, requested)?.as_str())?
            .catalog
            .ok_or_else(|| BackendError::new(ErrorCode::Unsupported, "Agent has no catalog"))
    }
    pub(crate) fn bind_selected(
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
            .lock()
            .unwrap()
            .insert(id.clone(), key.clone());
        Ok(key)
    }
    pub(crate) fn key(&self, id: &SessionId) -> Result<AgentKey, BackendError> {
        if let Some(key) = self.bindings.lock().unwrap().get(id).cloned() {
            return Ok(key);
        }
        if let Some((registry, workspace)) = &self.scope
            && let Some(key) =
                registry.session_agent(&workspace.workspace, id, self.legacy.as_str())?
        {
            return Ok(AgentKey::new(key));
        }
        Ok(self.legacy.clone())
    }
    pub(crate) fn profile(&self, id: &SessionId) -> Option<Arc<dyn AgentProfile>> {
        self.key(id)
            .ok()
            .and_then(|key| self.registry.profile(&key).ok())
    }
    pub(crate) fn catalog(
        &self,
        id: &SessionId,
    ) -> Result<Arc<dyn AgentCatalog>, AgentCatalogError> {
        let key = self.key(id).map_err(|error| AgentCatalogError::Denied {
            detail: error.to_string(),
        })?;
        self.registry
            .catalog(&key)
            .map_err(|error| error.as_catalog_error())
    }
    pub(crate) fn session_root(
        &self,
        id: &SessionId,
        workspace: &Path,
    ) -> Result<PathBuf, AgentCatalogError> {
        match &self.storage_override {
            Some(root) => Ok(root.clone()),
            None => self.catalog(id)?.storage_root(workspace),
        }
    }
    pub(crate) fn project_catalog(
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
    pub(crate) fn project_settings(
        &self,
        registry: &WorkspaceRegistryAdapter,
        project: &ProjectId,
        agent: Option<&str>,
    ) -> Result<minipi_api::snapshots::ProjectAgentSettings, String> {
        let selected = registry
            .project_agent(project, self.legacy.as_str())
            .map_err(|e| e.to_string())?;
        let key = agent.unwrap_or(&selected);
        let registration = self.registration(key).map_err(|e| e.to_string())?;
        let settings = match registration
            .catalog
            .ok_or("Agent has no catalog")?
            .model_catalog(project.as_path())
        {
            Ok(catalog) => settings_snapshot(&catalog),
            Err(error) => minipi_api::snapshots::SettingsSnapshot {
                catalog_error: Some(error.to_string()),
                ..Default::default()
            },
        };
        Ok(minipi_api::snapshots::ProjectAgentSettings::new(
            self.descriptors(),
            key,
            minipi_api::snapshots::SettingsSnapshot {
                agent: Some(key.into()),
                project_agent: Some(selected.clone()),
                project: Some(project.clone()),
                agents: self.descriptors(),
                ..settings
            },
        ))
    }
    pub(crate) fn choose_project(
        &self,
        registry: &WorkspaceRegistryAdapter,
        project: &ProjectId,
        key: &str,
    ) -> Result<(), BackendError> {
        self.registration(key)?;
        registry.set_project_agent(project, key.to_owned(), self.legacy.as_str())?;
        Ok(())
    }
    pub(crate) fn host(&self) -> Box<dyn AgentRuntimeHost> {
        Box::new(DirectoryHost {
            directory: self.clone(),
            hosts: HashMap::new(),
            wake: None,
            logger: None,
            identities: HashMap::new(),
        })
    }
    pub(crate) fn composite_catalog(&self) -> Arc<dyn AgentCatalog> {
        Arc::new(DirectoryCatalog(self.clone()))
    }
}

pub fn settings_snapshot(catalog: &ModelCatalog) -> minipi_api::snapshots::SettingsSnapshot {
    use minipi_api::{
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
    wake: Option<AgentWake>,
    logger: Option<minipi_logging::Logger>,
    identities: HashMap<SessionId, minipi_logging::LogContext>,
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
    fn set_logger(&mut self, logger: Option<minipi_logging::Logger>) {
        self.logger = logger.clone();
        for host in self.hosts.values_mut() {
            host.set_logger(logger.clone());
        }
    }
    fn bind_session_identity(&mut self, id: &SessionId, identity: minipi_logging::LogContext) {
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
    fn start(&mut self, mut request: AgentLaunchRequest) -> Result<Generation, AgentStartError> {
        let key =
            self.directory
                .bind(&request.session)
                .map_err(|e| AgentStartError::Unavailable {
                    reason: e.to_string(),
                    hint: None,
                })?;
        if !self.hosts.contains_key(&key) {
            let registration = self.directory.registry.registration(&key).map_err(|e| {
                AgentStartError::Unavailable {
                    reason: format!("{e:?}"),
                    hint: None,
                }
            })?;
            let mut host = registration.factory.host();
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
        let host = self.hosts.get_mut(&key).unwrap();
        if let Some(identity) = self.identities.remove(&request.session) {
            host.bind_session_identity(&request.session, identity);
        }
        host.start(request)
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
        request: minipi_domain::session::subagents::SubagentInspectionRequest,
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
        request: minipi_domain::session::subagents::observation::ObservationSteerRequest,
    ) -> Result<Receipt, AgentCommandError> {
        self.selected(id)?
            .subagents()
            .ok_or(AgentCommandError::Unsupported {
                capability: Capability::SubagentControl,
            })?
            .steer(id, request)
    }
}

struct DirectoryCatalog(AgentDirectory);
impl AgentCatalog for DirectoryCatalog {
    fn execution_source(
        &self,
        request: &AgentLaunchRequest,
    ) -> Result<Option<minipi_agent_protocol::catalog::ExecutionSource>, AgentCatalogError> {
        if self.0.scope.is_none() && self.0.registry.len() > 1 && request.resume.is_some() {
            return Err(AgentCatalogError::Denied {
                detail: "Saved execution admission requires a workspace-scoped agent directory"
                    .into(),
            });
        }
        self.0.catalog(&request.session)?.execution_source(request)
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
        self.0
            .catalog(expected)?
            .execution_file(workspace, storage, expected, explicit)
    }
    fn source_identity_for(
        &self,
        expected: &SessionId,
        prefix: &[u8],
    ) -> Result<minipi_agent_protocol::catalog::SavedSourceIdentity, AgentCatalogError> {
        if self.0.scope.is_none() && self.0.registry.len() > 1 {
            return Err(AgentCatalogError::Unsupported);
        }
        self.0
            .catalog(expected)?
            .source_identity_for(expected, prefix)
    }
    fn storage_root(&self, workspace: &Path) -> Result<PathBuf, AgentCatalogError> {
        self.0
            .registry
            .catalog(&self.0.legacy)
            .map_err(|e| e.as_catalog_error())?
            .storage_root(workspace)
    }
    fn saved_sessions(
        &self,
        workspace: &Path,
        storage: &Path,
    ) -> Result<Vec<SavedSession>, AgentCatalogError> {
        let mut sessions = vec![];
        let mut discovered = HashMap::new();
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
            for saved in catalog.saved_sessions(workspace, &root)? {
                if let Some((registry, scope)) = &self.0.scope
                    && registry.snapshot().workspaces.iter().any(|owner| {
                        owner.id != scope.workspace && owner.session_ids.contains(&saved.summary.id)
                    })
                {
                    continue;
                }
                if !ids.insert(saved.summary.id.clone()) {
                    return Err(AgentCatalogError::Conflict {
                        detail: "Multiple agents reported the same session identity".into(),
                    });
                }
                if let Some((registry, scope)) = &self.0.scope {
                    registry
                        .validate_discovered_agent(
                            &scope.workspace,
                            &saved.summary.id,
                            key.as_str(),
                            self.0.legacy.as_str(),
                        )
                        .map_err(|e| AgentCatalogError::Conflict {
                            detail: e.to_string(),
                        })?;
                }
                discovered.insert(saved.summary.id.clone(), key.clone());
                sessions.push(saved);
            }
        }
        let mut bindings = self.0.bindings.lock().unwrap();
        if discovered
            .iter()
            .any(|(id, key)| bindings.get(id).is_some_and(|current| current != key))
        {
            return Err(AgentCatalogError::Conflict {
                detail: "Discovered agent changed a retained session".into(),
            });
        }
        bindings.extend(discovered);
        Ok(sessions)
    }
    fn open_saved(
        &self,
        workspace: &Path,
        id: &SessionId,
        native: &NativeSessionRef,
    ) -> Result<SavedOpening, AgentCatalogError> {
        self.0.catalog(id)?.open_saved(workspace, id, native)
    }
    fn model_catalog(&self, workspace: &Path) -> Result<ModelCatalog, AgentCatalogError> {
        self.0
            .registry
            .catalog(&self.0.legacy)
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
        self.0
            .catalog(id)?
            .read_captured(workspace, id, native, bytes)
    }
    fn native_ref(&self, workspace: &Path, path: &Path) -> Option<NativeSessionRef> {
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
