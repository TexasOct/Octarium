//! Captured connection policy and control authority for exactly one backend.
//!
//! This owner never stores workspace leases, request receipts, drafts or PTY
//! observers. Withdrawing/replacing its control cannot migrate those originals.
//! The runtime still owns foreground selection and publication sequencing.
use std::path::{Path, PathBuf};

use crate::runtime::*;

enum BackendTarget {
    Local(octarium_daemon_manager::LocalProfile),
    Remote {
        host: String,
        port: u16,
        expected_backend: Option<String>,
    },
}

pub(in crate::runtime) struct BackendOwner {
    target: BackendTarget,
    client_directory: PathBuf,
    control: Option<ClientControl>,
    members: Option<crate::ipc::remote::members::Members>,
    next_members: Option<std::time::Instant>,
    activity: session::lane::activity::ActivityLanes,
}

impl BackendOwner {
    pub(in crate::runtime) fn new(
        profile: octarium_daemon_manager::LocalProfile,
        client_directory: PathBuf,
    ) -> Self {
        Self {
            target: BackendTarget::Local(profile),
            client_directory,
            control: None,
            members: None,
            next_members: None,
            activity: Default::default(),
        }
    }

    pub(in crate::runtime) fn new_remote(
        host: String,
        port: u16,
        expected_backend: Option<String>,
        client_directory: PathBuf,
    ) -> Self {
        Self {
            target: BackendTarget::Remote {
                host,
                port,
                expected_backend,
            },
            client_directory,
            control: None,
            members: None,
            next_members: None,
            activity: Default::default(),
        }
    }

    #[cfg(test)]
    pub(in crate::runtime) fn install_test_control(&mut self, control: ClientControl) {
        self.control = Some(control);
    }

    pub(in crate::runtime) fn disconnect(&mut self) {
        self.members = None;
        self.next_members = None;
        self.activity = Default::default();
        self.control = None;
    }

    pub(in crate::runtime) fn connect(
        &mut self,
    ) -> Result<(octarium_api::snapshots::RegistrySnapshot, ServiceId), Failure> {
        self.disconnect();
        let control = match &self.target {
            BackendTarget::Local(profile) => ClientControl::connect_profile(
                profile.clone(),
                "octarium-ui",
                env!("CARGO_PKG_VERSION"),
            )?,
            BackendTarget::Remote {
                host,
                port,
                expected_backend,
            } => ClientControl::connect_remote(
                host.clone(),
                *port,
                expected_backend.clone(),
                "octarium-ui",
                env!("CARGO_PKG_VERSION"),
            )?,
        };
        let registry = control.registry_snapshot()?;
        let service = control.daemon_service_id()?;
        // Install only after validating both catalog and daemon identity. No
        // half-initialized connection becomes a registry/mutation authority.
        self.control = Some(control);
        self.next_members = Some(std::time::Instant::now());
        Ok((registry, service))
    }

    pub(in crate::runtime) fn poll_member_activity(&mut self, model: &mut Snapshot) -> bool {
        use std::time::{Duration, Instant};

        if !model.connected || model.registry_service.is_none() {
            self.members = None;
        } else if let Some(stream) = &mut self.members {
            match stream.poll() {
                Ok(None) => return false,
                Ok(Some(inventory)) => {
                    let activity = self.activity.replace(inventory);
                    if *model.member_activity == activity {
                        return false;
                    }
                    model.member_activity = std::sync::Arc::new(activity);
                    return true;
                }
                Err(()) => {
                    self.members = None;
                    self.next_members = Some(Instant::now() + Duration::from_secs(1));
                }
            }
        } else if let Some(control) = &self.control
            && let Some(service) = &model.registry_service
            && self.next_members.is_some_and(|next| next <= Instant::now())
        {
            let lane = control.client();
            self.next_members = None;
            if lane.closed_reason().is_none() {
                self.members = crate::ipc::remote::members::Members::open(lane, service).ok();
                if self.members.is_none() {
                    self.next_members = Some(Instant::now() + Duration::from_secs(2));
                }
            }
        }
        self.activity = Default::default();
        if model.member_activity.is_empty() {
            return false;
        }
        model.member_activity = Default::default();
        true
    }

    pub(in crate::runtime) fn control(&self) -> Result<&ClientControl, &'static str> {
        self.control.as_ref().ok_or("Connect to the daemon first")
    }

    pub(in crate::runtime) fn local_socket(&self) -> Option<&Path> {
        match &self.target {
            BackendTarget::Local(profile) => Some(profile.socket()),
            BackendTarget::Remote { .. } => None,
        }
    }

    pub(in crate::runtime) fn link_health(&self) -> Option<crate::LinkHealthSnapshot> {
        self.control
            .as_ref()
            .map(|control| control.client().link_health())
    }

    pub(in crate::runtime) fn server_hostname(&self) -> Option<Option<String>> {
        self.control
            .as_ref()
            .and_then(|control| control.server_hostname_snapshot())
    }

    pub(in crate::runtime) fn client_directory(&self) -> &Path {
        &self.client_directory
    }
}

#[cfg(test)]
mod tests;
