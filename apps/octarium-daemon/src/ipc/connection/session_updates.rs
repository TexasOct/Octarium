//! One subscription's delivered baseline; never shared between clients.
use super::*;

#[derive(Default)]
pub(super) struct SessionUpdates {
    pub(super) revision: u64,
    sessions: HashMap<octarium_api::SessionKey, Arc<octarium_api::snapshots::SessionSnapshot>>,
}
#[cfg(test)]
mod tests;

impl SessionUpdates {
    pub(super) fn new(snapshot: &octarium_api::snapshots::BackendSnapshot) -> Self {
        Self {
            revision: snapshot.cursor.revision,
            sessions: snapshot
                .sessions
                .iter()
                .map(|session| (session.key.clone(), session.clone()))
                .collect(),
        }
    }
    pub(super) fn encode(
        &self,
        event: &BackendEvent,
    ) -> Result<WireSubscriptionEventBody, WireBackendError> {
        if let BackendEvent::SessionChanged(next) = event
            && let Some(before) = self.sessions.get(&next.key)
        {
            return Ok(WireSubscriptionEventBody::SessionUpdated {
                update: Box::new(octarium_wire::WireSessionUpdate::between(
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
