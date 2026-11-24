//! One subscription's delivered baseline; never shared between clients.
use std::{collections::HashMap, sync::Arc};

use octarium_api::{
    SessionKey,
    events::BackendEvent,
    snapshots::{BackendSnapshot, SessionSnapshot},
};
use octarium_wire::{error::WireBackendError, lifecycle::WireSubscriptionEventBody};

use super::codec::wire_event;

#[derive(Default)]
pub(super) struct SubscriptionPatchState {
    revision: u64,
    sessions: HashMap<SessionKey, Arc<SessionSnapshot>>,
    metadata: bool,
    control_only: bool,
}
#[cfg(test)]
mod tests;

impl SubscriptionPatchState {
    pub(super) fn new(snapshot: &BackendSnapshot) -> Self {
        Self {
            revision: snapshot.cursor.revision,
            metadata: false,
            control_only: false,
            sessions: snapshot
                .sessions
                .iter()
                .map(|session| (session.key.clone(), session.clone()))
                .collect(),
        }
    }
    pub(super) fn metadata(revision: u64) -> Self {
        Self {
            revision,
            metadata: true,
            control_only: false,
            sessions: HashMap::new(),
        }
    }
    pub(super) fn workspace_control(snapshot: &BackendSnapshot) -> Self {
        Self {
            revision: snapshot.cursor.revision,
            control_only: true,
            sessions: snapshot
                .sessions
                .iter()
                .map(|session| (session.key.clone(), Arc::new(session.workspace_control())))
                .collect(),
            ..Self::default()
        }
    }

    pub(super) fn prepare(&self, event: BackendEvent) -> BackendEvent {
        if self.control_only
            && let BackendEvent::SessionChanged(session) = event
        {
            return BackendEvent::SessionChanged(Arc::new(session.workspace_control()));
        }
        event
    }

    /// Omitted metadata-mode events must not advance the delivered baseline.
    pub(super) fn observes(&self, event: &BackendEvent) -> bool {
        !self.metadata
            || matches!(
                event,
                BackendEvent::SessionChanged(_)
                    | BackendEvent::SessionRemoved(_)
                    | BackendEvent::SessionReleased(_)
                    | BackendEvent::WorkspaceReleased(_)
            )
    }
    /// The revision this subscription has delivered; patches never cross it.
    pub(super) const fn revision(&self) -> u64 {
        self.revision
    }
    /// `revision` is the delivered cursor of the event being encoded. It is the
    /// delta's own sequence, so a receiving client can check both ends of the
    /// interval before applying any field.
    pub(super) fn encode(
        &self,
        event: &BackendEvent,
        revision: u64,
    ) -> Result<WireSubscriptionEventBody, WireBackendError> {
        if self.metadata {
            return match event {
                BackendEvent::SessionChanged(next) => {
                    Ok(WireSubscriptionEventBody::SessionMetadataChanged {
                        session: Box::new(octarium_wire::session::WireSessionMetadata::from(
                            next.as_ref(),
                        )),
                    })
                }
                _ if self.observes(event) => wire_event(event.clone()),
                _ => Err(WireBackendError::invalid(
                    "event is not part of metadata observation",
                )),
            };
        }
        if let BackendEvent::SessionChanged(next) = event
            && let Some(before) = self.sessions.get(&next.key)
        {
            return Ok(WireSubscriptionEventBody::SessionUpdated {
                update: Box::new(
                    octarium_wire::session::WireSessionUpdate::between_with_stream_delta(
                        before,
                        next,
                        self.revision,
                        Some(revision),
                    )?,
                ),
            });
        }
        wire_event(event.clone())
    }
    pub(super) fn commit(&mut self, event: BackendEvent, revision: u64) {
        if self.metadata {
            self.revision = revision;
            return;
        }
        match event {
            BackendEvent::SessionChanged(session) => {
                self.sessions.insert(session.key.clone(), session);
            }
            BackendEvent::SessionRemoved(session) => {
                self.sessions.remove(&session);
            }
            BackendEvent::SessionReleased(lease) => {
                self.sessions.remove(&lease.session);
            }
            BackendEvent::WorkspaceReleased(workspace) => {
                self.sessions.retain(|key, _| key.workspace != workspace);
            }
            _ => {}
        }
        self.revision = revision;
    }
}
