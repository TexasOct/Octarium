//! Source-owned arrangements for pure panel presentation tests.
//!
//! The source is never reconstructed from a consumer observation. Mutations use
//! the existing canonical resource and snapshots use the production projector.
//! This fixture has no worker, runtime attachment or transport receipt control.

use gpui_kit::{AppContext, Entity};
use octarium_api::{BackendId, ServiceId, SessionKey, WorkspaceKey, identity::EventCursor};
use octarium_domain::workspace::WorkspaceId;

use super::SessionResource;
use crate::domain::SessionSummary;

pub(crate) struct PresentationSource {
    pub(crate) resource: octarium_sessions::SessionResource,
    key: SessionKey,
    service: ServiceId,
    revision: u64,
    pub(crate) input_capabilities: Option<octarium_api::snapshots::InputCapabilities>,
    pub(crate) session_settings_required: bool,
    pub(crate) agent: Option<String>,
    pub(crate) agents: Vec<octarium_api::snapshots::AgentOption>,
}

impl PresentationSource {
    pub(crate) fn new(summary: SessionSummary) -> Self {
        let backend = BackendId::parse("panel-presentation").unwrap();
        Self {
            key: SessionKey {
                workspace: WorkspaceKey {
                    backend: backend.clone(),
                    workspace: WorkspaceId::parse("panel-presentation").unwrap(),
                },
                session: summary.id.clone(),
            },
            service: ServiceId { backend, epoch: 1 },
            resource: octarium_sessions::SessionResource::new(summary),
            revision: 0,
            // This fixture's historical queue tests model a fully capable agent.
            // Capability-limited tests replace this explicit observation.
            input_capabilities: Some(
                octarium_api::snapshots::InputCapabilities::new(true, true, true)
                    .with_settings(true, true),
            ),
            session_settings_required: false,
            agent: None,
            agents: Vec::new(),
        }
    }

    pub(crate) fn publish(&mut self, target: &Entity<SessionResource>, cx: &mut impl AppContext) {
        self.revision = self.revision.checked_add(1).unwrap();
        let mut snapshot = octarium_service::session_snapshot(
            &self.resource,
            &self.key,
            &self.service,
            None,
            None,
            None,
            false,
        );
        snapshot.input_capabilities = self.input_capabilities;
        snapshot.settings.session_settings_required = self.session_settings_required;
        snapshot.settings.agent = self.agent.clone();
        snapshot.settings.agents = self.agents.clone();
        octarium_service::project_settings_controls(
            &mut snapshot.settings,
            snapshot.input_capabilities,
            Some(self.resource.conversation()),
            &self.key,
            self.resource.runtime_generation().is_some(),
        );
        let cursor = EventCursor {
            service: self.service.clone(),
            revision: self.revision,
        };
        target.update(cx, |target, cx| {
            // A rejected/stale/foreign fixture publication must fail its setup.
            assert!(target.adopt_typed_observation(cursor, snapshot).unwrap());
            cx.notify();
        });
    }
}
