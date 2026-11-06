use octarium_api::{
    BackendError,
    identity::{EventCursor, ExtensionRequestVersion, RuntimeLease},
    snapshots::SessionSnapshot,
};

use super::SessionResource;

#[derive(Debug)]
pub(crate) struct TypedObservation {
    pub lease: Option<RuntimeLease>,
    pub opening_incarnation: Option<u64>,
    pub extension_version: Option<ExtensionRequestVersion>,
    pub initial_ready: bool,
}

impl SessionResource {
    pub(crate) fn typed_observation(&self) -> Option<&TypedObservation> {
        self.typed_observation.as_ref()
    }

    pub(crate) fn adopt_typed_observation(
        &mut self,
        cursor: EventCursor,
        snapshot: impl Into<std::sync::Arc<SessionSnapshot>>,
    ) -> Result<bool, BackendError> {
        if !self
            .presentation
            .adopt_typed_observation(cursor, snapshot)?
        {
            return Ok(false);
        }
        let snapshot = self.presentation.snapshot().expect("adopted observation");
        let cursor = self.presentation.cursor().expect("adopted cursor").clone();
        self.typed_observation = Some(TypedObservation {
            lease: snapshot.generation.map(|generation| RuntimeLease {
                service: cursor.service.clone(),
                session: snapshot.key.clone(),
                generation,
            }),
            opening_incarnation: snapshot.opening.as_ref().map(|opening| opening.incarnation),
            extension_version: snapshot.extension_request_version,
            initial_ready: self.presentation.initial_ready(),
        });
        Ok(true)
    }
}

#[cfg(test)]
mod tests;
