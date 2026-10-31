//! Which implementations this build has, keyed by [`AgentKey`].
//!
//! Composition (the desktop app) registers implementations; everything else
//! looks them up. A host is created per session, never shared across sessions.

use std::{collections::HashMap, sync::Arc};

use crate::{AgentCatalog, AgentKey, AgentProfile, AgentRuntimeHost, error::AgentCatalogError};

/// Creates one host instance. Implementations may capture configuration and
/// shared discovery results; they must not capture UI entities.
pub trait AgentFactory: Send + Sync {
    fn host(&self) -> Box<dyn AgentRuntimeHost>;
}

/// One agent implementation: static facts, optional offline catalog, factory.
#[derive(Clone)]
pub struct AgentRegistration {
    pub profile: Arc<dyn AgentProfile>,
    pub catalog: Option<Arc<dyn AgentCatalog>>,
    pub factory: Arc<dyn AgentFactory>,
}

impl AgentRegistration {
    pub fn new(profile: Arc<dyn AgentProfile>, factory: Arc<dyn AgentFactory>) -> Self {
        Self {
            profile,
            catalog: None,
            factory,
        }
    }

    pub fn with_catalog(mut self, catalog: Arc<dyn AgentCatalog>) -> Self {
        self.catalog = Some(catalog);
        self
    }

    pub fn key(&self) -> AgentKey {
        self.profile.identity().key
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RegistryError {
    /// The same key was registered twice.
    Duplicate(AgentKey),
    Unknown(AgentKey),
    /// The agent has no offline catalog.
    NoCatalog(AgentKey),
}

impl RegistryError {
    pub fn as_catalog_error(&self) -> AgentCatalogError {
        match self {
            Self::NoCatalog(key) => AgentCatalogError::Unavailable {
                reason: format!("agent {key} has no offline catalog"),
                hint: None,
            },
            Self::Unknown(key) => AgentCatalogError::Unavailable {
                reason: format!("agent {key} is not registered"),
                hint: None,
            },
            Self::Duplicate(key) => AgentCatalogError::Unavailable {
                reason: format!("agent {key} is registered twice"),
                hint: None,
            },
        }
    }
}

#[derive(Default)]
pub struct AgentRegistry {
    entries: HashMap<AgentKey, AgentRegistration>,
}

impl AgentRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    /// Register an implementation. Keys are stable; re-registering is an error
    /// rather than a silent replacement so composition mistakes surface once.
    pub fn register(&mut self, registration: AgentRegistration) -> Result<(), RegistryError> {
        let key = registration.key();
        if self.entries.contains_key(&key) {
            return Err(RegistryError::Duplicate(key));
        }
        self.entries.insert(key, registration);
        Ok(())
    }

    pub fn contains(&self, key: &AgentKey) -> bool {
        self.entries.contains_key(key)
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn keys(&self) -> impl Iterator<Item = &AgentKey> {
        self.entries.keys()
    }

    /// Capture one coherent implementation for a service lifetime.
    pub fn registration(&self, key: &AgentKey) -> Result<AgentRegistration, RegistryError> {
        self.entries
            .get(key)
            .cloned()
            .ok_or_else(|| RegistryError::Unknown(key.clone()))
    }

    pub fn profile(&self, key: &AgentKey) -> Result<Arc<dyn AgentProfile>, RegistryError> {
        self.entries
            .get(key)
            .map(|registration| Arc::clone(&registration.profile))
            .ok_or_else(|| RegistryError::Unknown(key.clone()))
    }

    pub fn catalog(&self, key: &AgentKey) -> Result<Arc<dyn AgentCatalog>, RegistryError> {
        let registration = self
            .entries
            .get(key)
            .ok_or_else(|| RegistryError::Unknown(key.clone()))?;
        registration
            .catalog
            .as_ref()
            .map(Arc::clone)
            .ok_or_else(|| RegistryError::NoCatalog(key.clone()))
    }

    pub fn host(&self, key: &AgentKey) -> Result<Box<dyn AgentRuntimeHost>, RegistryError> {
        self.entries
            .get(key)
            .map(|registration| registration.factory.host())
            .ok_or_else(|| RegistryError::Unknown(key.clone()))
    }
}
