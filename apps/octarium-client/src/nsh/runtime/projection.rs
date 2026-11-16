//! Observation intake, locale reprojection and immutable Model publication.

use crate::nsh::runtime::*;

impl Connection {
    /// Transcript rows are projected strings, so the locale has to reach the
    /// worker that retains them: a change reprojects every live reading.
    pub(crate) fn set_locale(&self, locale: SupportedLocale) {
        if let Ok(mut slot) = self.locale.lock() {
            *slot = locale;
        }
    }
}

impl Worker {
    /// Rows retain projected strings, so a locale switch replaces them in place:
    /// the rest of the row stays the observed state.
    pub(super) fn reproject_readings(&mut self) -> bool {
        let Some(observation) = &self.observation else {
            return false;
        };
        let service = observation.service.clone();
        let mut changed = false;
        for row in &mut self.model.sessions {
            let Some(snapshot) = self.snapshots.get(&row.key) else {
                continue;
            };
            let projected = self.transcripts.project(&service, snapshot);
            if !Arc::ptr_eq(&row.transcript, &projected) {
                row.transcript = projected;
                changed = true;
            }
        }
        changed
    }

    /// Localization is a presentation input, not an observation: a switch
    /// reprojects the retained readings instead of waiting for a new cursor.
    pub(super) fn apply_locale(&mut self) -> bool {
        // A poisoned slot keeps the last applied locale; projection is never
        // worth panicking the worker for.
        let Ok(locale) = self.locale.lock().map(|slot| *slot) else {
            return false;
        };
        if locale == self.locale_applied {
            return false;
        }
        self.locale_applied = locale;
        let mut changed = self.transcripts.set_locale(locale);
        changed |= self.session.set_reading_locale(locale);
        changed |= self.reproject_readings();
        changed
    }

    pub(super) fn events(&mut self) -> Result<bool, Failure> {
        let Some(observation) = &mut self.observation else {
            return Ok(false);
        };
        let mut changed = observation.sessions.poll().needs_frame;
        let state = observation.sessions.workspace_observation();
        if state.released {
            return Err(Failure::new(
                crate::logging::FailureCause::Released,
                "Workspace observation released. Select it again to reacquire.",
            ));
        }
        if state.closed {
            let cause = observation
                .workspace
                .invalidation()
                .map(|failure| {
                    if failure.reason == crate::InvalidationReason::ObservationFailed {
                        crate::logging::FailureCause::Observation(failure.error_code)
                    } else {
                        crate::logging::FailureCause::Link(failure.reason, failure.error_code)
                    }
                })
                .unwrap_or_else(|| {
                    crate::logging::FailureCause::Observation(state.error.map(|error| error.code))
                });
            return Err(Failure::new(
                cause,
                state
                    .error
                    .map(ToString::to_string)
                    .unwrap_or_else(|| "Workspace connection closed. Reconnect explicitly.".into()),
            ));
        }
        if state.refreshing {
            return Ok(changed);
        }
        if let Some(error) = state.error {
            let error = error.to_string();
            changed |= self.model.error.as_ref() != Some(&error);
            self.model.error = Some(error);
        }
        let Some(snapshot) = state.snapshot else {
            return Ok(changed);
        };
        if observation.published_cursor.as_ref() == Some(&snapshot.cursor) {
            return Ok(changed);
        }
        // Immutable publication only. Cursor validation, atomic replacement,
        // session adoption and release membership live in SessionController.
        self.model
            .registry(&observation.service.backend, &snapshot.registry);
        self.session.discover_recoveries(&snapshot.queue_recoveries);
        self.snapshots = snapshot
            .sessions
            .iter()
            .map(|snapshot| (snapshot.key.clone(), snapshot.clone()))
            .collect();
        self.transcripts
            .retain_workspace(observation.workspace.key(), &self.snapshots);
        self.model.sessions = snapshot
            .sessions
            .iter()
            .map(|session| {
                SessionRow::from_snapshot(
                    session,
                    self.transcripts.project(&observation.service, session),
                )
            })
            .collect();
        self.model.session_tabs = snapshot
            .sessions
            .iter()
            .map(|session| {
                (
                    session.key.clone(),
                    crate::nsh::tab_activity::NativeTab::from_snapshot(session),
                )
            })
            .collect();
        observation.published_cursor = Some(snapshot.cursor.clone());
        Ok(true)
    }

    pub(super) fn project_files(&mut self) -> bool {
        let mut view = self
            .files
            .as_ref()
            .and_then(|files| files.take())
            .unwrap_or_else(|| self.model.files.clone());
        // Ordinary tree progress cannot acknowledge a refused command. Merge its
        // separately retained diagnostic after taking the latest actor projection.
        if let Some((scope, error)) = &self.files_admission_error
            && view.scope.as_ref() == Some(scope)
        {
            view.error = Some(error.clone());
        }
        let changed = self.model.files != view;
        self.model.files = view;
        changed
    }

    pub(super) fn project_sessions(&mut self) {
        self.model.watermarks = self.inbox.watermarks();
        let workspaces = &self.model.workspaces;
        let project = |workspace: &WorkspaceKey| {
            workspaces
                .iter()
                .find(|row| &row.key == workspace)
                .map(|row| row.project_id.clone())
        };
        self.inbox.project(
            &self.session,
            &mut self.model.sessions,
            Projection {
                request: self.model.request,
                service: self.model.service.as_ref(),
                owner: self
                    .observation
                    .as_ref()
                    .map(|observation| &observation.sessions),
                snapshots: &self.snapshots,
                project: &project,
            },
        );
    }
}
