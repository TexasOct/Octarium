//! Offline daemon registrations and explicit, worker-only connection flow.
//!
//! Registrations grant no process-management authority. Local entries are
//! attach-only; remote entries can be saved but cannot connect yet. Runtime
//! receipts and workspace leases never live in the persisted document.
use std::{collections::HashMap, fmt, io, path::PathBuf};

use octarium_api::{BackendId, ServiceId, snapshots::RegistrySnapshot};
use serde::{Deserialize, Serialize};

use crate::ClientControl;

#[cfg(any(feature = "nsh", test))]
pub(crate) mod cli;
mod storage;
#[cfg(test)]
mod tests;

const MAX_PROFILES: usize = 64;

#[derive(Clone, Debug, Eq, PartialEq, Hash, Serialize)]
#[serde(transparent)]
pub struct ProfileId(String);
impl ProfileId {
    pub fn parse(value: impl Into<String>) -> Result<Self, ProfileError> {
        let value = value.into();
        if value.is_empty()
            || value.len() > 64
            || !value
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || c == b'-' || c == b'_')
        {
            return Err(ProfileError::Invalid(
                "profile id must be 1..64 ASCII letters, digits, '-' or '_'",
            ));
        }
        Ok(Self(value))
    }
    pub fn as_str(&self) -> &str {
        &self.0
    }
}
impl<'de> Deserialize<'de> for ProfileId {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        Self::parse(String::deserialize(deserializer)?).map_err(serde::de::Error::custom)
    }
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum ProfileEndpoint {
    Unix {
        socket: PathBuf,
    },
    Remote {
        host: String,
        port: u16,
        server_pin: Option<String>,
    },
}
impl ProfileEndpoint {
    fn validate(&self) -> Result<(), ProfileError> {
        match self {
            Self::Unix { socket } => {
                if !socket.is_absolute()
                    || socket.to_str().is_none()
                    || socket.as_os_str().len() > 4096
                    || socket
                        .components()
                        .any(|c| matches!(c, std::path::Component::ParentDir))
                    || socket.to_string_lossy().chars().any(char::is_control)
                {
                    return Err(ProfileError::Invalid(
                        "socket must be an absolute UTF-8 path without parent traversal",
                    ));
                }
            }
            Self::Remote {
                host,
                port,
                server_pin,
            } => {
                if host.len() > 253
                    || host.trim() != host
                    || host.chars().any(|c| c.is_control() || "/@?#\\".contains(c))
                {
                    return Err(ProfileError::Invalid(
                        "remote host must be a host name or IP, not a URL or credential",
                    ));
                }
                octarium_bootstrap::remote::RemoteEndpoint::new(host, *port)
                    .map_err(|_| ProfileError::Invalid("invalid remote host or port"))?;
                if let Some(pin) = server_pin {
                    octarium_bootstrap::remote::ServerPin::from_hex(pin)
                        .map_err(|_| ProfileError::Invalid("invalid server SPKI pin"))?;
                }
            }
        }
        Ok(())
    }
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProfileDraft {
    pub label: String,
    pub endpoint: ProfileEndpoint,
}
impl ProfileDraft {
    fn validate(&self) -> Result<(), ProfileError> {
        if self.label.trim().is_empty()
            || self.label.len() > 128
            || self.label.chars().any(char::is_control)
        {
            return Err(ProfileError::Invalid(
                "profile label must be nonempty, at most 128 bytes, without control characters",
            ));
        }
        self.endpoint.validate()
    }
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProfileRecord {
    pub id: ProfileId,
    pub revision: u64,
    pub configuration: ProfileDraft,
    pub expected_backend: Option<BackendId>,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProfileCatalog {
    version: u32,
    pub revision: u64,
    pub profiles: Vec<ProfileRecord>,
}
impl Default for ProfileCatalog {
    fn default() -> Self {
        Self {
            version: 1,
            revision: 0,
            profiles: Vec::new(),
        }
    }
}
impl ProfileCatalog {
    pub fn get(&self, id: &ProfileId) -> Option<&ProfileRecord> {
        self.profiles.iter().find(|p| &p.id == id)
    }
    fn validate(&self) -> Result<(), ProfileError> {
        if self.version != 1 {
            return Err(ProfileError::Invalid(
                "unsupported daemon profile document version; original preserved",
            ));
        }
        if self.profiles.len() > MAX_PROFILES {
            return Err(ProfileError::Invalid(
                "at most 64 daemon profiles are allowed",
            ));
        }
        for (i, record) in self.profiles.iter().enumerate() {
            record.configuration.validate()?;
            if record.revision == 0 || record.revision > self.revision {
                return Err(ProfileError::Invalid("invalid profile revision"));
            }
            if self.profiles[..i].iter().any(|p| {
                p.id == record.id || p.configuration.endpoint == record.configuration.endpoint
            }) {
                return Err(ProfileError::Invalid("duplicate profile id or endpoint"));
            }
            if record.expected_backend.as_ref().is_some_and(|backend| {
                self.profiles[..i]
                    .iter()
                    .any(|p| p.expected_backend.as_ref() == Some(backend))
            }) {
                return Err(ProfileError::DuplicateBackend);
            }
        }
        Ok(())
    }
}

pub enum ProfileEdit {
    Add {
        id: ProfileId,
        configuration: ProfileDraft,
    },
    Update {
        id: ProfileId,
        configuration: ProfileDraft,
    },
    Remove {
        id: ProfileId,
    },
}

#[derive(Debug)]
pub enum ProfileError {
    Invalid(&'static str),
    Io(io::Error),
    /// Rename succeeded but directory sync failed: reload before deciding outcome.
    SaveUncertain(io::Error),
    Conflict,
    NotFound,
    Unsupported,
    WrongBackend,
    DuplicateBackend,
    Connection(crate::RemoteError),
}
impl fmt::Display for ProfileError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Invalid(message) => f.write_str(message),
            Self::Io(error) => write!(f, "daemon profile storage: {error}"),
            Self::SaveUncertain(error) => write!(
                f,
                "profile save durability is uncertain; reload before retrying: {error}"
            ),
            Self::Conflict => f.write_str("daemon profiles changed; reload before retrying"),
            Self::NotFound => f.write_str("daemon profile not found"),
            Self::Unsupported => {
                f.write_str("remote profile saved; remote daemon transport is not available yet")
            }
            Self::WrongBackend => f.write_str(
                "endpoint belongs to another backend; registration identity was not changed",
            ),
            Self::DuplicateBackend => f.write_str(
                "backend already belongs to another registration; permissions are not merged",
            ),
            Self::Connection(error) => write!(f, "daemon connection: {error}"),
        }
    }
}
impl std::error::Error for ProfileError {}
impl From<io::Error> for ProfileError {
    fn from(error: io::Error) -> Self {
        Self::Io(error)
    }
}

/// Captured client directory. Each edit reloads under a cross-process lock and
/// compares the catalog revision, so stale writers cannot replace newer edits.
#[derive(Clone)]
pub struct ProfileStore {
    directory: PathBuf,
}
impl ProfileStore {
    pub fn new(directory: PathBuf) -> Result<Self, ProfileError> {
        if !directory.is_absolute()
            || directory
                .components()
                .any(|c| matches!(c, std::path::Component::ParentDir))
        {
            return Err(ProfileError::Invalid(
                "client profile directory must be absolute without parent traversal",
            ));
        }
        Ok(Self { directory })
    }
    pub fn load(&self) -> Result<ProfileCatalog, ProfileError> {
        storage::read(&self.directory)
    }
    /// Resolve only a previously verified registration. `check` must establish
    /// and persist first trust before a profile may become a desktop authority.
    pub fn local_profile(
        &self,
        id: &ProfileId,
    ) -> Result<octarium_daemon_manager::LocalProfile, ProfileError> {
        let catalog = self.load()?;
        let record = catalog.get(id).ok_or(ProfileError::NotFound)?;
        let ProfileEndpoint::Unix { socket } = &record.configuration.endpoint else {
            return Err(ProfileError::Unsupported);
        };
        let backend = record
            .expected_backend
            .as_ref()
            .ok_or(ProfileError::Invalid(
                "registration has not been verified; run daemons check ID first",
            ))?;
        Ok(octarium_daemon_manager::LocalProfile::attach(socket)
            .with_expected_backend(backend.as_str()))
    }
    pub fn edit(
        &self,
        expected_revision: u64,
        edit: ProfileEdit,
    ) -> Result<ProfileCatalog, ProfileError> {
        self.change(expected_revision, |catalog, revision| {
            match edit {
                ProfileEdit::Add { id, configuration } => {
                    if catalog.get(&id).is_some() { return Err(ProfileError::Invalid("profile id already exists")); }
                    catalog.profiles.push(ProfileRecord { id, revision, configuration, expected_backend: None });
                }
                ProfileEdit::Update { id, configuration } => {
                    let record = catalog.profiles.iter_mut().find(|p| p.id == id).ok_or(ProfileError::NotFound)?;
                    if record.expected_backend.is_some() && record.configuration.endpoint != configuration.endpoint {
                        return Err(ProfileError::Invalid("a pinned endpoint cannot be changed; remove and explicitly register a new profile"));
                    }
                    record.configuration = configuration;
                    record.revision = revision;
                }
                ProfileEdit::Remove { id } => {
                    if catalog.get(&id).is_none() { return Err(ProfileError::NotFound); }
                    catalog.profiles.retain(|p| p.id != id);
                }
            }
            Ok(())
        })
    }
    fn bind(
        &self,
        expected_revision: u64,
        id: &ProfileId,
        backend: &BackendId,
    ) -> Result<ProfileCatalog, ProfileError> {
        self.change(expected_revision, |catalog, revision| {
            let record = catalog
                .profiles
                .iter_mut()
                .find(|p| &p.id == id)
                .ok_or(ProfileError::NotFound)?;
            if record
                .expected_backend
                .as_ref()
                .is_some_and(|expected| expected != backend)
            {
                return Err(ProfileError::WrongBackend);
            }
            record.expected_backend = Some(backend.clone());
            record.revision = revision;
            Ok(())
        })
    }
    fn change(
        &self,
        expected_revision: u64,
        change: impl FnOnce(&mut ProfileCatalog, u64) -> Result<(), ProfileError>,
    ) -> Result<ProfileCatalog, ProfileError> {
        let _lock = storage::lock(&self.directory)?;
        let mut catalog = self.load()?;
        if catalog.revision != expected_revision {
            return Err(ProfileError::Conflict);
        }
        let revision = catalog
            .revision
            .checked_add(1)
            .ok_or(ProfileError::Invalid("profile revision exhausted"))?;
        change(&mut catalog, revision)?;
        catalog.revision = revision;
        catalog.validate()?;
        storage::write(&self.directory, &catalog)?;
        Ok(catalog)
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum ProfileStatus {
    Disconnected,
    Connected(ServiceId),
    Failed,
    Unsupported,
}
struct ConnectedProfile {
    revision: u64,
    service: ServiceId,
    control: ClientControl,
}

/// Explicit synchronous flow for a background owner, never a UI callback.
/// Disconnect/remove drops this owner's control, not original receipts or any
/// other profile, and never stops the daemon or deletes backend data.
pub struct ProfileConnections {
    store: ProfileStore,
    connected: HashMap<ProfileId, ConnectedProfile>,
    failed: HashMap<ProfileId, u64>,
}
impl ProfileConnections {
    pub fn new(store: ProfileStore) -> Self {
        Self {
            store,
            connected: HashMap::new(),
            failed: HashMap::new(),
        }
    }
    pub fn disconnect(&mut self, id: &ProfileId) {
        self.connected.remove(id);
        self.failed.remove(id);
    }
    /// Durable edits withdraw this owner's old authority only after save succeeds.
    pub fn edit(
        &mut self,
        expected_revision: u64,
        edit: ProfileEdit,
    ) -> Result<ProfileCatalog, ProfileError> {
        let catalog = self.store.edit(expected_revision, edit)?;
        self.snapshot()?;
        Ok(catalog)
    }
    pub fn snapshot(&mut self) -> Result<Vec<(ProfileRecord, ProfileStatus)>, ProfileError> {
        let catalog = self.store.load()?;
        self.connected.retain(|id, owner| {
            catalog
                .get(id)
                .is_some_and(|p| p.revision == owner.revision)
        });
        self.failed
            .retain(|id, revision| catalog.get(id).is_some_and(|p| p.revision == *revision));
        Ok(catalog
            .profiles
            .into_iter()
            .map(|record| {
                let status = if let Some(owner) = self.connected.get(&record.id) {
                    if owner.control.client().closed_reason().is_some() {
                        ProfileStatus::Failed
                    } else {
                        ProfileStatus::Connected(owner.service.clone())
                    }
                } else if self.failed.contains_key(&record.id) {
                    ProfileStatus::Failed
                } else if matches!(
                    record.configuration.endpoint,
                    ProfileEndpoint::Remote { .. }
                ) {
                    ProfileStatus::Unsupported
                } else {
                    ProfileStatus::Disconnected
                };
                (record, status)
            })
            .collect())
    }
    pub fn connect(&mut self, id: &ProfileId) -> Result<RegistrySnapshot, ProfileError> {
        self.disconnect(id);
        let catalog = self.store.load()?;
        let record = catalog.get(id).ok_or(ProfileError::NotFound)?;
        let result = self.open(&catalog, record);
        if result
            .as_ref()
            .is_err_and(|error| !matches!(error, ProfileError::Unsupported))
        {
            self.failed.insert(id.clone(), record.revision);
        }
        result
    }
    fn open(
        &mut self,
        catalog: &ProfileCatalog,
        record: &ProfileRecord,
    ) -> Result<RegistrySnapshot, ProfileError> {
        let ProfileEndpoint::Unix { socket } = &record.configuration.endpoint else {
            return Err(ProfileError::Unsupported);
        };
        if self.connected.len() >= 8 {
            return Err(ProfileError::Invalid(
                "at most 8 daemon connections may be open",
            ));
        }
        let mut profile = octarium_daemon_manager::LocalProfile::attach(socket);
        if let Some(backend) = &record.expected_backend {
            profile = profile.with_expected_backend(backend.as_str());
        }
        let control =
            ClientControl::connect_profile(profile, "octarium-ui", env!("CARGO_PKG_VERSION"))
                .map_err(ProfileError::Connection)?;
        let service = control
            .daemon_service_id()
            .map_err(ProfileError::Connection)?;
        if record
            .expected_backend
            .as_ref()
            .is_some_and(|id| id != &service.backend)
        {
            return Err(ProfileError::WrongBackend);
        }
        let registry = control
            .registry_snapshot()
            .map_err(ProfileError::Connection)?;
        // Persist first trust before publishing connection authority, and fence
        // edits/removal made while the handshake was in progress.
        let current = if record.expected_backend.is_none() {
            self.store
                .bind(catalog.revision, &record.id, &service.backend)?
        } else {
            self.store.load()?
        };
        let installed = current.get(&record.id).ok_or(ProfileError::Conflict)?;
        if record.expected_backend.is_some() && installed != record {
            return Err(ProfileError::Conflict);
        }
        self.connected.insert(
            record.id.clone(),
            ConnectedProfile {
                revision: installed.revision,
                service,
                control,
            },
        );
        Ok(registry)
    }
    /// A new caller must revalidate the registration before obtaining authority.
    /// Returned clones retain their own original-lane custody across navigation.
    pub fn control(&mut self, id: &ProfileId) -> Result<ClientControl, ProfileError> {
        self.snapshot()?;
        self.connected
            .get(id)
            .filter(|owner| owner.control.client().closed_reason().is_none())
            .map(|owner| owner.control.clone())
            .ok_or(ProfileError::NotFound)
    }
}
