//! One subscription's delivered baseline; never shared between clients.
use std::{collections::HashMap, sync::Arc};

use octarium_api::{
    SessionKey,
    events::BackendEvent,
    snapshots::{BackendSnapshot, SessionSnapshot},
};
use octarium_wire::{error::WireBackendError, lifecycle::WireSubscriptionEventBody};

use super::subscription::wire_event;

/// Observation policy owned by the daemon's windowed subscription: a
/// contiguous timeline suffix, never a byte truncation.
pub(super) const OBSERVER_TIMELINE_ITEMS: usize = 300;

#[derive(Default)]
pub(super) struct SubscriptionPatchState {
    revision: u64,
    sessions: HashMap<SessionKey, Arc<SessionSnapshot>>,
    metadata: bool,
    windowed: bool,
    stream_delta: bool,
}
#[cfg(test)]
mod tests;

impl SubscriptionPatchState {
    pub(super) fn new(snapshot: &BackendSnapshot) -> Self {
        Self {
            revision: snapshot.cursor.revision,
            metadata: false,
            windowed: false,
            stream_delta: false,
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
            windowed: false,
            stream_delta: false,
            sessions: HashMap::new(),
        }
    }
    /// Reuse the reply's already-windowed DTOs. Decoding is still required:
    /// wire conversion normalizes previews/times and validates observer state.
    /// No full backend history is retained by this subscription.
    pub(super) fn windowed(
        revision: u64,
        sessions: &[octarium_wire::session::WireSessionSnapshot],
    ) -> Result<Self, WireBackendError> {
        let mut state = Self {
            revision,
            windowed: true,
            ..Self::default()
        };
        for session in sessions {
            let view: SessionSnapshot = session.clone().try_into()?;
            state.sessions.insert(view.key.clone(), Arc::new(view));
        }
        Ok(state)
    }

    pub(super) fn prepare(&self, event: BackendEvent) -> Result<BackendEvent, WireBackendError> {
        if self.windowed
            && let BackendEvent::SessionChanged(session) = event
        {
            let view = octarium_wire::session::WireSessionSnapshot::windowed(
                &session,
                OBSERVER_TIMELINE_ITEMS,
            )?;
            return Ok(BackendEvent::SessionChanged(Arc::new(view.try_into()?)));
        }
        Ok(event)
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
    pub(super) fn enable_stream_delta(&mut self) {
        self.stream_delta = self.windowed;
    }

    #[cfg(test)]
    pub(super) fn encode(
        &self,
        event: &BackendEvent,
    ) -> Result<WireSubscriptionEventBody, WireBackendError> {
        self.encode_at(event, self.revision.saturating_add(1))
    }

    pub(super) fn encode_at(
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
                        self.stream_delta.then_some(revision),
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
