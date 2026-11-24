//! Multi-daemon connection pool, host-scoped registry projection and keepalive health.
//!
//! Each daemon keeps its own `BackendOwner`, `ServiceId`, `ReconnectState`,
//! `LinkHealthSnapshot`, and host-scoped projects/workspaces. Projects on
//! different daemons never merge even when paths or titles match.
use std::sync::mpsc::SyncSender;

use octarium_api::{BackendId, ServiceId, snapshots::RegistrySnapshot};

use crate::{
    LinkHealth, LinkHealthSnapshot,
    daemon::{ProfileEndpoint, ProfileError, ProfileId, ProfileRecord, ProfileStore},
    runtime::*,
};

/// Three consecutive unanswered `Ping` probes with zero inbound frames and no
/// writer congestion means the physical link is dead and must be recovered.
pub(super) const DEAD_LINK_MISSES: u32 = 3;
const MAX_OPEN_DAEMONS: usize = 8;

#[allow(dead_code)]
pub(in crate::runtime) enum Command {
    Connect {
        id: ProfileId,
        result: SyncSender<Result<(), String>>,
    },
    AddUrlAndConnect {
        id: ProfileId,
        label: String,
        url: String,
        result: SyncSender<Result<(), String>>,
    },
    Disconnect {
        id: ProfileId,
    },
    Reload,
}

#[derive(Default)]
struct CachedRegistry {
    service: Option<ServiceId>,
    version: Option<octarium_api::snapshots::RegistryVersion>,
    projects: Vec<snapshot::ProjectRow>,
    workspaces: Vec<snapshot::WorkspaceRow>,
}

impl CachedRegistry {
    fn set(&mut self, service: ServiceId, registry: &RegistrySnapshot) {
        self.version = registry.version.clone();
        let (projects, workspaces) = snapshot::project_registry_rows(&service.backend, registry);
        self.service = Some(service);
        self.projects = projects;
        self.workspaces = workspaces;
    }

    fn clear_authority(&mut self) {
        self.service = None;
    }
}

pub(super) struct SecondaryDaemon {
    record: ProfileRecord,
    owner: Option<BackendOwner>,
    cached: CachedRegistry,
    hostname: Option<String>,
    connected: bool,
    link_health: Option<LinkHealthSnapshot>,
    reconnect: ReconnectState,
    error: Option<String>,
    explicitly_disconnected: bool,
}

impl SecondaryDaemon {
    fn from_record(record: ProfileRecord, client_directory: &std::path::Path) -> Self {
        let expected = record
            .expected_backend
            .as_ref()
            .map(|backend| backend.as_str().to_owned());
        let owner = match &record.configuration.endpoint {
            ProfileEndpoint::Unix { socket } => {
                let mut profile = octarium_daemon_manager::LocalProfile::attach(socket);
                if let Some(backend) = &expected {
                    profile = profile.with_expected_backend(backend.as_str());
                }
                Some(BackendOwner::new(profile, client_directory.to_path_buf()))
            }
            endpoint if endpoint.remote_tcp().is_some() => {
                let (_, host, port) = endpoint.remote_tcp().expect("checked above");
                Some(BackendOwner::new_remote(
                    host,
                    port,
                    expected,
                    client_directory.to_path_buf(),
                ))
            }
            _ => None,
        };
        let error = if record.configuration.endpoint.is_unsupported() {
            Some(ProfileError::Unsupported.to_string())
        } else if record.expected_backend.is_none() {
            Some(
                "Registration has not been verified; run daemons check or connect explicitly"
                    .into(),
            )
        } else {
            None
        };
        Self {
            record,
            owner,
            cached: CachedRegistry::default(),
            hostname: None,
            connected: false,
            link_health: None,
            reconnect: ReconnectState::default(),
            error,
            explicitly_disconnected: false,
        }
    }

    fn backend_id(&self) -> Option<&BackendId> {
        self.cached
            .service
            .as_ref()
            .map(|service| &service.backend)
            .or(self.record.expected_backend.as_ref())
    }

    fn to_row(&self) -> snapshot::DaemonRow {
        let endpoint = match &self.record.configuration.endpoint {
            ProfileEndpoint::Unix { socket } => snapshot::DaemonEndpointSummary::Unix {
                socket: socket.clone(),
            },
            ProfileEndpoint::Remote { host, port, .. } => snapshot::DaemonEndpointSummary::Remote {
                host: host.clone(),
                port: *port,
            },
            endpoint @ ProfileEndpoint::Url { .. } => {
                let (_, host, port) = endpoint
                    .remote_tcp()
                    .unwrap_or_else(|| ("tcp".into(), String::new(), 0));
                snapshot::DaemonEndpointSummary::Remote { host, port }
            }
        };
        snapshot::DaemonRow {
            id: Some(self.record.id.clone()),
            key: self.record.id.as_str().to_owned(),
            label: self.record.configuration.label.clone(),
            primary: false,
            endpoint,
            service: self.cached.service.clone(),
            hostname: self.hostname.clone(),
            connected: self.connected,
            link_health: self.link_health,
            reconnect: self.reconnect.snapshot(),
            error: self.error.clone(),
            registry_version: self.cached.version.clone(),
            projects: self.cached.projects.clone(),
            workspaces: self.cached.workspaces.clone(),
        }
    }

    fn disconnect(&mut self, explicit: bool) {
        if let Some(owner) = &mut self.owner {
            owner.disconnect();
        }
        self.connected = false;
        self.link_health = None;
        self.cached.clear_authority();
        self.reconnect.clear();
        self.explicitly_disconnected = explicit;
    }

    fn mark_link_lost(&mut self, reason: String) {
        if let Some(owner) = &mut self.owner {
            owner.disconnect();
        }
        self.connected = false;
        self.link_health = Some(LinkHealthSnapshot {
            health: LinkHealth::Closed,
            consecutive_misses: self.link_health.map_or(0, |h| h.consecutive_misses),
            last_round_trip: self.link_health.and_then(|h| h.last_round_trip),
        });
        self.error = Some(reason);
        if self.cached.service.is_some() && !self.explicitly_disconnected {
            self.reconnect.schedule(Instant::now());
        }
    }
}

#[derive(Default)]
pub(super) struct PollReport {
    pub(super) changed: bool,
    pub(super) primary_dead_link: Option<String>,
    pub(super) lost_secondary: Vec<(BackendId, String)>,
    pub(super) reconnected_secondary: Vec<BackendId>,
}

/// Manages primary daemon projection metadata and any registered secondary daemons.
#[derive(Default)]
pub(super) struct DaemonPool {
    primary_cached: CachedRegistry,
    primary_hostname: Option<String>,
    primary_link_health: Option<LinkHealthSnapshot>,
    primary_error: Option<String>,
    primary_reconnect: snapshot::ReconnectSnapshot,
    secondary: Vec<SecondaryDaemon>,
    dirty: bool,
}

impl DaemonPool {
    pub(super) fn set_primary_connected(
        &mut self,
        service: ServiceId,
        registry: &RegistrySnapshot,
        hostname: Option<String>,
    ) {
        self.primary_cached.set(service, registry);
        self.primary_hostname = hostname;
        self.primary_error = None;
        self.dirty = true;
    }

    pub(super) fn set_primary_error(&mut self, error: Option<String>) {
        if self.primary_error != error {
            self.primary_error = error;
            self.dirty = true;
        }
    }

    pub(super) fn clear_primary_authority(&mut self) {
        self.primary_cached.clear_authority();
        self.primary_link_health = None;
        self.dirty = true;
    }

    pub(super) fn primary_backend(&self) -> Option<&BackendId> {
        self.primary_cached
            .service
            .as_ref()
            .map(|service| &service.backend)
    }

    pub(super) fn owns_backend(&self, backend: &BackendId) -> bool {
        self.secondary
            .iter()
            .any(|sec| sec.backend_id() == Some(backend))
    }

    pub(super) fn mark_secondary_link_lost(&mut self, backend: &BackendId, reason: String) {
        if let Some(sec) = self
            .secondary
            .iter_mut()
            .find(|sec| sec.backend_id() == Some(backend))
        {
            sec.mark_link_lost(reason);
            self.dirty = true;
        }
    }

    pub(super) fn apply_primary_to_model(&self, model: &mut Snapshot) -> bool {
        let Some(service) = &self.primary_cached.service else {
            return false;
        };
        if model.registry_service.as_ref() == Some(service) {
            return false;
        }
        model.registry_service = Some(service.clone());
        model.registry_version = self.primary_cached.version.clone();
        model.projects = self.primary_cached.projects.clone();
        model.workspaces = self.primary_cached.workspaces.clone();
        model.server_hostname = self.primary_hostname.clone();
        model.link_health = self.primary_link_health;
        true
    }

    pub(super) fn update_registry_for(&mut self, backend: &BackendId, registry: &RegistrySnapshot) {
        if let Some(service) = self.primary_cached.service.clone()
            && &service.backend == backend
        {
            self.primary_cached.set(service, registry);
            self.dirty = true;
            return;
        }
        if let Some(sec) = self.secondary.iter_mut().find(|sec| {
            sec.cached
                .service
                .as_ref()
                .is_some_and(|s| &s.backend == backend)
        }) && let Some(service) = sec.cached.service.clone()
        {
            sec.cached.set(service, registry);
            self.dirty = true;
        }
    }

    pub(super) fn sync_catalog(&mut self, primary: &BackendOwner) {
        let Ok(store) = ProfileStore::new(primary.client_directory().to_path_buf()) else {
            return;
        };
        let Ok(catalog) = store.load() else {
            return;
        };
        let primary_socket = primary.local_socket();
        let mut next = Vec::with_capacity(catalog.profiles.len());
        for record in catalog.profiles {
            if matches!(
                (&record.configuration.endpoint, primary_socket),
                (ProfileEndpoint::Unix { socket }, Some(primary_socket)) if socket.as_path() == primary_socket
            ) {
                continue;
            }
            if let Some(pos) = self
                .secondary
                .iter()
                .position(|existing| existing.record.id == record.id)
            {
                let mut existing = self.secondary.remove(pos);
                if existing.record.revision == record.revision && existing.record == record {
                    next.push(existing);
                    continue;
                }
                existing.disconnect(false);
            }
            next.push(SecondaryDaemon::from_record(
                record,
                primary.client_directory(),
            ));
        }
        for mut removed in self.secondary.drain(..) {
            removed.disconnect(true);
        }
        self.secondary = next;
        self.dirty = true;

        let ids: Vec<ProfileId> = self
            .secondary
            .iter()
            .filter(|sec| {
                !sec.connected
                    && !sec.explicitly_disconnected
                    && sec.record.expected_backend.is_some()
                    && !sec.record.configuration.endpoint.is_unsupported()
            })
            .map(|sec| sec.record.id.clone())
            .collect();
        for id in ids {
            let _ = self.connect_secondary(&id, primary, false);
        }
    }

    pub(super) fn handle_command(&mut self, command: Command, primary: &BackendOwner) {
        match command {
            Command::Connect { id, result } => {
                let outcome = self.connect_secondary(&id, primary, true);
                let _ = result.try_send(outcome);
            }
            Command::AddUrlAndConnect {
                id,
                label,
                url,
                result,
            } => {
                let outcome = self.add_url_and_connect(&id, label, &url, primary);
                let _ = result.try_send(outcome);
            }
            Command::Disconnect { id } => {
                if let Some(sec) = self.secondary.iter_mut().find(|s| s.record.id == id) {
                    sec.disconnect(true);
                    sec.error = None;
                    self.dirty = true;
                }
            }
            Command::Reload => {
                self.sync_catalog(primary);
            }
        }
    }

    fn add_url_and_connect(
        &mut self,
        id: &ProfileId,
        label: String,
        url: &str,
        primary: &BackendOwner,
    ) -> Result<(), String> {
        let draft = crate::daemon::ProfileDraft::from_url(label, url).map_err(|e| e.to_string())?;
        let store = ProfileStore::new(primary.client_directory().to_path_buf())
            .map_err(|e| e.to_string())?;
        let catalog = store.load().map_err(|e| e.to_string())?;
        let edit = if catalog.get(id).is_some() {
            crate::daemon::ProfileEdit::Update {
                id: id.clone(),
                configuration: draft,
            }
        } else {
            crate::daemon::ProfileEdit::Add {
                id: id.clone(),
                configuration: draft,
            }
        };
        store
            .edit(catalog.revision, edit)
            .map_err(|e| e.to_string())?;
        self.sync_catalog(primary);
        self.connect_secondary(id, primary, true)
    }

    fn active_backend_used_by_other(&self, backend: &BackendId, profile_id: &ProfileId) -> bool {
        if self
            .primary_cached
            .service
            .as_ref()
            .is_some_and(|s| &s.backend == backend)
        {
            return true;
        }
        self.secondary
            .iter()
            .filter(|sec| &sec.record.id != profile_id)
            .any(|sec| {
                sec.connected
                    && sec
                        .cached
                        .service
                        .as_ref()
                        .is_some_and(|s| &s.backend == backend)
            })
    }

    fn open_connections(&self) -> usize {
        1 + self.secondary.iter().filter(|sec| sec.connected).count()
    }

    fn connect_secondary(
        &mut self,
        id: &ProfileId,
        primary: &BackendOwner,
        allow_first_trust: bool,
    ) -> Result<(), String> {
        // Reload catalog in case profile was just created before the command arrived.
        let index = match self.secondary.iter().position(|sec| &sec.record.id == id) {
            Some(index) => index,
            None => {
                self.sync_catalog(primary);
                self.secondary
                    .iter()
                    .position(|sec| &sec.record.id == id)
                    .ok_or_else(|| ProfileError::NotFound.to_string())?
            }
        };
        if !self.secondary[index].connected && self.open_connections() >= MAX_OPEN_DAEMONS {
            let message = "At most 8 daemon connections may be open".to_owned();
            self.secondary[index].error = Some(message.clone());
            self.dirty = true;
            return Err(message);
        }
        if !allow_first_trust && self.secondary[index].record.expected_backend.is_none() {
            return Err(
                "Registration has not been verified; run daemons check or connect explicitly"
                    .into(),
            );
        }
        let endpoint = self.secondary[index].record.configuration.endpoint.clone();
        let expected_backend = self.secondary[index]
            .record
            .expected_backend
            .as_ref()
            .map(|b| b.as_str().to_owned());
        let mut owner = match &endpoint {
            ProfileEndpoint::Unix { socket } => {
                if primary
                    .local_socket()
                    .is_some_and(|p| p == socket.as_path())
                {
                    let message = ProfileError::DuplicateBackend.to_string();
                    self.secondary[index].error = Some(message.clone());
                    self.dirty = true;
                    return Err(message);
                }
                let mut profile = octarium_daemon_manager::LocalProfile::attach(socket);
                if let Some(backend) = &expected_backend {
                    profile = profile.with_expected_backend(backend.as_str());
                }
                BackendOwner::new(profile, primary.client_directory().to_path_buf())
            }
            _ if endpoint.remote_tcp().is_some() => {
                let (_, host, port) = endpoint.remote_tcp().expect("checked above");
                BackendOwner::new_remote(
                    host,
                    port,
                    expected_backend,
                    primary.client_directory().to_path_buf(),
                )
            }
            _ => {
                let message = ProfileError::Unsupported.to_string();
                self.secondary[index].error = Some(message.clone());
                self.dirty = true;
                return Err(message);
            }
        };
        let (registry, service) = match owner.connect() {
            Ok(ok) => ok,
            Err(error) => {
                self.secondary[index].disconnect(false);
                self.secondary[index].error = Some(error.detail.clone());
                self.dirty = true;
                return Err(error.detail);
            }
        };
        if self.active_backend_used_by_other(&service.backend, id) {
            owner.disconnect();
            let message = ProfileError::DuplicateBackend.to_string();
            self.secondary[index].disconnect(false);
            self.secondary[index].error = Some(message.clone());
            self.dirty = true;
            return Err(message);
        }
        if self.secondary[index].record.expected_backend.is_none() {
            let store = ProfileStore::new(primary.client_directory().to_path_buf())
                .map_err(|e| e.to_string())?;
            let catalog = store.load().map_err(|e| e.to_string())?;
            let updated = store
                .bind(catalog.revision, id, &service.backend)
                .map_err(|e| e.to_string())?;
            if let Some(bound) = updated.get(id) {
                self.secondary[index].record = bound.clone();
            }
        }
        let hostname = owner.server_hostname().flatten();
        let link_health = owner.link_health();
        let sec = &mut self.secondary[index];
        sec.owner = Some(owner);
        sec.cached.set(service, &registry);
        sec.hostname = hostname;
        sec.connected = true;
        sec.link_health = link_health;
        sec.reconnect.clear();
        sec.error = None;
        sec.explicitly_disconnected = false;
        self.dirty = true;
        Ok(())
    }

    pub(super) fn poll(
        &mut self,
        primary: &mut BackendOwner,
        primary_connected: bool,
        primary_reconnect: &ReconnectState,
        active_backend: Option<&BackendId>,
        model: &mut Snapshot,
    ) -> PollReport {
        let mut report = PollReport::default();
        let now = Instant::now();

        let primary_health = primary.link_health();
        if is_dead_link(primary_health)
            && let Ok(control) = primary.control()
        {
            let reason = "Heartbeat probe timed out after 3 consecutive misses";
            control.client().disconnect(reason);
            report.primary_dead_link = Some(reason.to_owned());
        }
        if self.primary_link_health != primary_health {
            self.primary_link_health = primary_health;
            self.dirty = true;
        }
        let reconnect_snap = primary_reconnect.snapshot();
        if self.primary_reconnect != reconnect_snap {
            self.primary_reconnect = reconnect_snap;
            self.dirty = true;
        }
        if self.primary_hostname != model.server_hostname
            && active_backend
                == self
                    .primary_cached
                    .service
                    .as_ref()
                    .map(|service| &service.backend)
        {
            self.primary_hostname = model.server_hostname.clone();
            self.dirty = true;
        }

        let mut reconnect_ids = Vec::new();
        for sec in &mut self.secondary {
            if sec.connected {
                let closed = sec
                    .owner
                    .as_ref()
                    .and_then(|owner| owner.control().ok())
                    .and_then(|control| control.client().closed_reason());
                if let Some(reason) = closed {
                    let backend = sec.backend_id().cloned();
                    sec.mark_link_lost(reason);
                    self.dirty = true;
                    if let Some(backend) = backend {
                        report
                            .lost_secondary
                            .push((backend, sec.error.clone().unwrap_or_default()));
                    }
                    continue;
                }
                let health = sec.owner.as_ref().and_then(|owner| owner.link_health());
                if is_dead_link(health)
                    && let Some(owner) = &sec.owner
                    && let Ok(control) = owner.control()
                {
                    let reason = "Heartbeat probe timed out after 3 consecutive misses".to_owned();
                    control.client().disconnect(&reason);
                    let backend = sec.backend_id().cloned();
                    sec.mark_link_lost(reason.clone());
                    self.dirty = true;
                    if let Some(backend) = backend {
                        report.lost_secondary.push((backend, reason));
                    }
                    continue;
                }
                if sec.link_health != health {
                    sec.link_health = health;
                    self.dirty = true;
                }
                if let Some(owner) = &sec.owner
                    && let Some(hostname) = owner.server_hostname()
                    && sec.hostname != hostname
                {
                    sec.hostname = hostname;
                    self.dirty = true;
                }
            } else if sec.reconnect.take_due(now) {
                reconnect_ids.push(sec.record.id.clone());
                self.dirty = true;
            }
        }

        for id in reconnect_ids {
            match self.connect_secondary(&id, primary, false) {
                Ok(()) => {
                    if let Some(sec) = self.secondary.iter().find(|s| s.record.id == id)
                        && let Some(service) = &sec.cached.service
                    {
                        report.reconnected_secondary.push(service.backend.clone());
                    }
                }
                Err(error) => {
                    if let Some(sec) = self.secondary.iter_mut().find(|s| s.record.id == id) {
                        sec.error = Some(error);
                        sec.reconnect.schedule(Instant::now());
                        self.dirty = true;
                    }
                }
            }
        }

        // Sync active link_health & reconnect into top-level Snapshot.
        let active_health = if let Some(backend) = active_backend {
            if self
                .primary_cached
                .service
                .as_ref()
                .is_some_and(|s| &s.backend == backend)
            {
                self.primary_link_health
            } else {
                self.secondary
                    .iter()
                    .find(|sec| sec.backend_id() == Some(backend))
                    .and_then(|sec| sec.link_health)
                    .or(self.primary_link_health)
            }
        } else {
            self.primary_link_health
        };
        if model.link_health != active_health {
            model.link_health = active_health;
            report.changed = true;
        }

        if self.dirty || model.daemons.is_empty() {
            model.daemons = self.build_rows(primary, primary_connected);
            self.dirty = false;
            report.changed = true;
        }
        report
    }

    fn build_rows(
        &self,
        primary: &BackendOwner,
        primary_connected: bool,
    ) -> Vec<snapshot::DaemonRow> {
        let primary_row = snapshot::DaemonRow {
            id: None,
            key: "primary".to_owned(),
            label: self
                .primary_hostname
                .clone()
                .unwrap_or_else(|| "Local".to_owned()),
            primary: true,
            endpoint: snapshot::DaemonEndpointSummary::Unix {
                socket: primary
                    .local_socket()
                    .map(std::path::Path::to_path_buf)
                    .unwrap_or_default(),
            },
            service: self.primary_cached.service.clone(),
            hostname: self.primary_hostname.clone(),
            connected: primary_connected,
            link_health: self.primary_link_health,
            reconnect: self.primary_reconnect,
            error: self.primary_error.clone(),
            registry_version: self.primary_cached.version.clone(),
            projects: self.primary_cached.projects.clone(),
            workspaces: self.primary_cached.workspaces.clone(),
        };
        let mut rows = Vec::with_capacity(1 + self.secondary.len());
        rows.push(primary_row);
        for sec in &self.secondary {
            rows.push(sec.to_row());
        }
        rows
    }

    pub(super) fn control_for_backend<'a>(
        &'a self,
        primary: &'a BackendOwner,
        backend: &BackendId,
    ) -> Result<&'a ClientControl, &'static str> {
        if let Some(sec) = self.secondary.iter().find(|sec| {
            sec.connected
                && sec
                    .cached
                    .service
                    .as_ref()
                    .is_some_and(|service| &service.backend == backend)
        }) {
            return sec
                .owner
                .as_ref()
                .ok_or("Daemon connection unavailable")?
                .control();
        }
        primary.control()
    }

    pub(super) fn control_for_service<'a>(
        &'a self,
        primary: &'a BackendOwner,
        service: &ServiceId,
    ) -> Result<&'a ClientControl, &'static str> {
        if let Some(sec) = self
            .secondary
            .iter()
            .find(|sec| sec.connected && sec.cached.service.as_ref() == Some(service))
        {
            return sec
                .owner
                .as_ref()
                .ok_or("Daemon connection unavailable")?
                .control();
        }
        primary.control()
    }

    pub(super) fn has_connected_service(&self, service: &ServiceId) -> bool {
        self.secondary
            .iter()
            .any(|sec| sec.connected && sec.cached.service.as_ref() == Some(service))
    }

    pub(super) fn projects_for_backend<'a>(
        &'a self,
        backend: &BackendId,
        fallback: &'a [snapshot::ProjectRow],
    ) -> &'a [snapshot::ProjectRow] {
        if let Some(sec) = self.secondary.iter().find(|sec| {
            sec.cached
                .service
                .as_ref()
                .is_some_and(|s| &s.backend == backend)
        }) {
            return &sec.cached.projects;
        }
        fallback
    }

    pub(super) fn workspaces_for_backend<'a>(
        &'a self,
        backend: &BackendId,
        fallback: &'a [snapshot::WorkspaceRow],
    ) -> &'a [snapshot::WorkspaceRow] {
        if let Some(sec) = self.secondary.iter().find(|sec| {
            sec.cached
                .service
                .as_ref()
                .is_some_and(|s| &s.backend == backend)
        }) {
            return &sec.cached.workspaces;
        }
        fallback
    }

    pub(super) fn apply_secondary_to_model(
        &self,
        backend: &BackendId,
        model: &mut Snapshot,
    ) -> bool {
        let Some(sec) = self.secondary.iter().find(|sec| {
            sec.connected
                && sec
                    .cached
                    .service
                    .as_ref()
                    .is_some_and(|s| &s.backend == backend)
        }) else {
            return false;
        };
        let Some(service) = &sec.cached.service else {
            return false;
        };
        model.registry_service = Some(service.clone());
        model.registry_version = sec.cached.version.clone();
        model.projects = sec.cached.projects.clone();
        model.workspaces = sec.cached.workspaces.clone();
        model.server_hostname = sec.hostname.clone();
        model.link_health = sec.link_health;
        true
    }

    pub(super) fn next_deadline(&self) -> Option<Instant> {
        self.secondary
            .iter()
            .filter_map(|sec| sec.reconnect.next_at)
            .min()
    }

    pub(super) fn disconnect_all(&mut self) {
        for sec in &mut self.secondary {
            sec.disconnect(true);
        }
    }
}

pub(super) fn is_dead_link(health: Option<LinkHealthSnapshot>) -> bool {
    health.is_some_and(|snapshot| {
        snapshot.health == LinkHealth::Suspect && snapshot.consecutive_misses >= DEAD_LINK_MISSES
    })
}

#[cfg(test)]
mod tests;
