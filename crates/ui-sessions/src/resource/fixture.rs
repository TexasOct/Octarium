//! Source-owned arrangements for pure panel presentation tests.
//!
//! The source is never reconstructed from a consumer observation. Mutations use
//! the existing canonical resource and snapshots use the production projector.
//! This fixture has no worker, runtime attachment or transport receipt control.

use gpui_kit::{AppContext, Entity};
use minipi_api::{BackendId, ServiceId, SessionKey, WorkspaceKey, identity::EventCursor};
use minipi_domain::workspace::WorkspaceId;

use super::SessionResource;
use crate::domain::SessionSummary;

pub(crate) struct PresentationSource {
    pub(crate) resource: minipi_backend::sessions::SessionResource,
    key: SessionKey,
    service: ServiceId,
    revision: u64,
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
            resource: minipi_backend::sessions::SessionResource::new(summary),
            revision: 0,
        }
    }

    pub(crate) fn publish(&mut self, target: &Entity<SessionResource>, cx: &mut impl AppContext) {
        self.revision = self.revision.checked_add(1).unwrap();
        let snapshot = minipi_backend::backend::session_snapshot(
            &self.resource,
            &self.key,
            &self.service,
            None,
            None,
            None,
            false,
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
