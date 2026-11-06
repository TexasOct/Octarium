//! Application ownership of retained feature handles and exact acquisition tokens.

use std::collections::HashMap;

use octarium_api::{BackendError, BackendHandle, WorkspaceKey};

use crate::ports::{Poll, WorkspacePort};

pub type WorkspacePublication<B> = Result<Poll<(B, BackendHandle)>, BackendError>;

pub struct Resident<T, F> {
    pub token: T,
    pub features: F,
}

pub struct Residency<P: WorkspacePort, F> {
    pub owner: P,
    residents: HashMap<WorkspaceKey, Resident<P::AcquireToken, F>>,
    selected: Option<WorkspaceKey>,
}

impl<P: WorkspacePort, F> Residency<P, F> {
    pub fn new(owner: P) -> Self {
        Self {
            owner,
            residents: HashMap::new(),
            selected: None,
        }
    }

    pub fn selected(&self) -> Option<&WorkspaceKey> {
        self.selected.as_ref()
    }

    pub fn resident(&self, key: &WorkspaceKey) -> Option<&Resident<P::AcquireToken, F>> {
        self.residents.get(key)
    }

    /// Retain the admitted token before waiting for host composition.
    pub fn acquire(&mut self, key: WorkspaceKey, features: F) -> Result<(), BackendError> {
        if self.residents.contains_key(&key) {
            return Ok(());
        }
        let token = self.owner.acquire_workspace(key.clone())?;
        self.residents.insert(key, Resident { token, features });
        Ok(())
    }

    pub fn poll(&mut self, key: &WorkspaceKey) -> Option<WorkspacePublication<P::Binding>> {
        let resident = self.residents.get(key)?;
        Some(self.owner.poll_workspace(&resident.token))
    }

    /// Selection changes only the foreground pointer. Hidden scopes stay owned.
    pub fn select(&mut self, key: Option<WorkspaceKey>) -> bool {
        if key
            .as_ref()
            .is_some_and(|key| !self.residents.contains_key(key))
        {
            return false;
        }
        self.selected = key;
        true
    }
}
