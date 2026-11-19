//! Captured connection policy and control authority for exactly one backend.
//!
//! This owner never stores workspace leases, request receipts, drafts or PTY
//! observers. Withdrawing/replacing its control cannot migrate those originals.
//! The runtime still owns foreground selection and publication sequencing.
use std::path::{Path, PathBuf};

use crate::runtime::*;

pub(in crate::runtime) struct BackendOwner {
    profile: octarium_daemon_manager::LocalProfile,
    client_directory: PathBuf,
    control: Option<ClientControl>,
}

impl BackendOwner {
    pub(in crate::runtime) fn new(
        profile: octarium_daemon_manager::LocalProfile,
        client_directory: PathBuf,
    ) -> Self {
        Self {
            profile,
            client_directory,
            control: None,
        }
    }

    #[cfg(test)]
    pub(in crate::runtime) fn install_test_control(&mut self, control: ClientControl) {
        self.control = Some(control);
    }

    pub(in crate::runtime) fn disconnect(&mut self) {
        self.control = None;
    }

    pub(in crate::runtime) fn connect(
        &mut self,
    ) -> Result<(octarium_api::snapshots::RegistrySnapshot, ServiceId), Failure> {
        self.disconnect();
        let control = ClientControl::connect_profile(
            self.profile.clone(),
            "octarium-ui",
            env!("CARGO_PKG_VERSION"),
        )?;
        let registry = control.registry_snapshot()?;
        let service = control.daemon_service_id()?;
        // Install only after validating both catalog and daemon identity. No
        // half-initialized connection becomes a registry/mutation authority.
        self.control = Some(control);
        Ok((registry, service))
    }

    pub(in crate::runtime) fn control(&self) -> Result<&ClientControl, &'static str> {
        self.control.as_ref().ok_or("Connect to the daemon first")
    }

    pub(in crate::runtime) fn client_directory(&self) -> &Path {
        &self.client_directory
    }
}

#[cfg(test)]
mod tests;
