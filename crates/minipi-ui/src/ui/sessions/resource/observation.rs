use super::SessionResource;
use minipi_api::{
    BackendError, ErrorCode, SessionKey,
    identity::{EditorTextVersion, EventCursor, ExtensionRequestVersion, RuntimeLease},
    snapshots::SessionSnapshot,
};

#[derive(Debug)]
pub(in crate::ui::sessions) struct TypedObservation {
    pub key: SessionKey,
    pub cursor: EventCursor,
    pub lease: Option<RuntimeLease>,
    pub opening_incarnation: Option<u64>,
    pub extension_version: Option<ExtensionRequestVersion>,
    pub initial_ready: bool,
    editor_version: Option<EditorTextVersion>,
}

impl SessionResource {
    pub(in crate::ui::sessions) fn typed_observation(&self) -> Option<&TypedObservation> {
        self.typed_observation.as_ref()
    }

    pub(in crate::ui::sessions) fn adopt_typed_observation(
        &mut self,
        cursor: EventCursor,
        snapshot: SessionSnapshot,
    ) -> Result<bool, BackendError> {
        cursor.service.validate_workspace(&snapshot.key.workspace)?;
        if let Some(previous) = &self.typed_observation {
            previous.cursor.service.validate_service(&cursor.service)?;
            if previous.key != snapshot.key {
                return Err(BackendError::new(
                    ErrorCode::InvalidInput,
                    "session observation scope changed",
                ));
            }
            if cursor.revision <= previous.cursor.revision {
                return Ok(false);
            }
        }
        let lease = snapshot.generation.map(|generation| RuntimeLease {
            service: cursor.service.clone(),
            session: snapshot.key.clone(),
            generation,
        });
        if let Some(confirmed) = &snapshot.settings.confirmed_lease {
            let current = lease.as_ref().ok_or_else(|| {
                BackendError::new(
                    ErrorCode::StaleGeneration,
                    "confirmed selection has no observed runtime",
                )
            })?;
            confirmed.validate_current(current)?;
        }
        let previous_editor = self
            .typed_observation
            .as_ref()
            .and_then(|previous| previous.editor_version);
        let new_editor = snapshot.editor_text.as_ref().filter(|editor| {
            previous_editor.is_none_or(|previous| editor.version.get() > previous.get())
        });
        if let Some(editor) = snapshot.editor_text.as_ref() {
            let current = lease.as_ref().ok_or_else(|| {
                BackendError::new(
                    ErrorCode::StaleGeneration,
                    "editor observation has no observed runtime",
                )
            })?;
            editor.lease.validate_current(current)?;
        }
        let editor_text = new_editor.map(|editor| (editor.version, editor.text.clone()));
        let initial_ready = self
            .typed_observation
            .as_ref()
            .is_some_and(|previous| previous.initial_ready)
            || (snapshot
                .opening
                .as_ref()
                .is_some_and(|opening| !opening.history_loading)
                && !snapshot.settings.catalog_loading);
        let observed = TypedObservation {
            key: snapshot.key.clone(),
            cursor,
            lease,
            opening_incarnation: snapshot.opening.as_ref().map(|opening| opening.incarnation),
            extension_version: snapshot.extension_request_version,
            initial_ready,
            editor_version: editor_text
                .as_ref()
                .map(|(version, _)| *version)
                .or(previous_editor),
        };
        self.state.adopt_observation(snapshot)?;
        if let Some((_, text)) = editor_text {
            self.state
                .set_draft(crate::domain::session::DraftMode::Prompt, text);
        }
        self.typed_observation = Some(observed);
        Ok(true)
    }
}

#[cfg(test)]
mod tests;
