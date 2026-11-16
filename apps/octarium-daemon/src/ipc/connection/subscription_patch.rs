//! One subscription's delivered baseline; never shared between clients.
use std::{collections::HashMap, sync::Arc};

use octarium_api::{
    SessionKey,
    events::BackendEvent,
    snapshots::{BackendSnapshot, SessionSnapshot},
};
use octarium_wire::{error::WireBackendError, lifecycle::WireSubscriptionEventBody};

use super::subscription::wire_event;

#[derive(Default)]
pub(super) struct SubscriptionPatchState {
    revision: u64,
    sessions: HashMap<SessionKey, Arc<SessionSnapshot>>,
}
#[cfg(test)]
mod tests;

impl SubscriptionPatchState {
    pub(super) fn new(snapshot: &BackendSnapshot) -> Self {
        Self {
            revision: snapshot.cursor.revision,
            sessions: snapshot
                .sessions
                .iter()
                .map(|session| (session.key.clone(), session.clone()))
                .collect(),
        }
    }
    /// The revision this subscription has delivered; patches never cross it.
    pub(super) const fn revision(&self) -> u64 {
        self.revision
    }
    pub(super) fn encode(
        &self,
        event: &BackendEvent,
    ) -> Result<WireSubscriptionEventBody, WireBackendError> {
        if let BackendEvent::SessionChanged(next) = event
            && let Some(before) = self.sessions.get(&next.key)
        {
            return Ok(WireSubscriptionEventBody::SessionUpdated {
                update: Box::new(octarium_wire::session::WireSessionUpdate::between(
                    before,
                    next,
                    self.revision,
                )?),
            });
        }
        wire_event(event.clone())
    }
    pub(super) fn commit(&mut self, event: BackendEvent, revision: u64) {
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
