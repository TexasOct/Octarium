//! Session mailbox wiring, creation receipts and retired observer custody.

use crate::nsh::runtime::*;

impl Connection {
    /// The session mailbox: the composer's `SessionPort`, and focus,
    /// inspection and created-session receipts for the App.
    pub(crate) fn sessions(&self) -> &Rc<SessionMailbox> {
        &self.sessions
    }

    pub(crate) fn close_session(
        &self,
        workspace: WorkspaceKey,
        key: SessionKey,
        incarnation: u64,
        generation: Option<u64>,
        authority: (u64, ServiceId),
    ) -> Result<SessionCloseResult, String> {
        let result = Arc::new(Mutex::new(None));
        self.panes
            .try_send(PaneIntent::CloseSession(
                workspace,
                key,
                incarnation,
                generation,
                authority,
                result.clone(),
            ))
            .map_err(|e| format!("Session close not admitted: {e}"))?;
        Ok(result)
    }

    /// Ask the daemon for one new session in `workspace`. `submission` is the
    /// App's sequence; the outcome is published as `Model::{creating, created}`
    /// and the original request is never replayed.
    pub(crate) fn create_session(
        &self,
        workspace: WorkspaceKey,
        submission: u64,
    ) -> Result<(), String> {
        if self.stop.load(Ordering::Acquire) {
            return Err("The connection worker has stopped".into());
        }
        self.creations
            .try_send((workspace, submission))
            .map_err(|_| "A session is already being created; try again shortly".into())
    }
}

impl Worker {
    pub(super) fn withdraw_sessions(&mut self) {
        if let Some(observation) = &mut self.observation {
            observation.sessions.withdraw_workspace_observation();
        }
    }

    pub(super) fn retire_sessions(&mut self) {
        if let Some(mut observation) = self.observation.take() {
            observation.sessions.withdraw_workspace_observation();
            if observation.sessions.has_permission_receipts() || observation.sessions.has_custody()
            {
                self.retired_sessions.push(observation.sessions);
            }
        }
    }

    pub(super) fn poll_retired_sessions(&mut self) -> bool {
        let mut changed = false;
        for owner in &mut self.retired_sessions {
            let polled = owner.poll();
            for key in polled.dirty_sessions {
                self.inbox.mark_dirty(key);
            }
            changed |= polled.needs_frame;
        }
        // Settled unknown/accepted tombstones still fence a later revisit.
        self.retired_sessions
            .retain(|owner| owner.has_permission_receipts() || owner.has_custody());
        changed
    }

    /// Adopt one session pass's App-level effect.
    fn adopt(&mut self, outcome: Outcome) -> bool {
        let mut changed = outcome.changed;
        if let Some(error) = outcome.error {
            changed |= self.model.error.as_ref() != Some(&error);
            self.model.error = Some(error);
        }
        changed
    }

    pub(super) fn apply_edits(&mut self) -> bool {
        let outcome = self.inbox.apply_edits(&mut self.session);
        self.adopt(outcome)
    }

    pub(super) fn commands(&mut self) -> bool {
        let mut changed = self.pane_commands();
        let workspaces = &self.model.workspaces;
        let project = |workspace: &WorkspaceKey| {
            workspaces
                .iter()
                .find(|row| &row.key == workspace)
                .map(|row| row.project_id.clone())
        };
        let (backend, owner) = match self.observation.as_mut() {
            Some(observation) => (Some(&observation.backend), Some(&mut observation.sessions)),
            None => (None, None),
        };
        let outcome = self.inbox.dispatch(
            &mut self.session,
            Admission {
                request: self.request.load(Ordering::Acquire),
                published: self.model.request,
                backend,
                owner,
                snapshots: &self.snapshots,
                project: &project,
            },
        );
        changed |= self.adopt(outcome);
        changed
    }

    /// Admit at most one explicit creation, and only for the workspace this
    /// worker observes at the App's current request.
    pub(super) fn create_sessions(&mut self) -> bool {
        let Ok((workspace, submission)) = self.creation_intents.try_recv() else {
            return false;
        };
        let result = if self.creation.is_some() {
            Err("A session is already being created".to_owned())
        } else if self.request.load(Ordering::Acquire) != self.model.request
            || self.model.selected.as_ref() != Some(&workspace)
        {
            Err("The workspace changed before the session was requested".to_owned())
        } else {
            match self.observation.as_ref() {
                Some(observation) if observation.workspace.key() == &workspace => observation
                    .backend
                    .command(Command::CreateSession {
                        workspace: workspace.clone(),
                    })
                    .map_err(|error| error.to_string()),
                _ => Err("This workspace is not observed yet".to_owned()),
            }
        };
        match result {
            Ok(handle) => {
                self.model.creating = Some(submission);
                self.creation = Some(Creation {
                    submission,
                    workspace,
                    handle,
                });
            }
            Err(error) => {
                self.model.creation_settled = submission;
                self.model.error = Some(format!("Could not create a session: {error}"));
            }
        }
        true
    }

    /// Settle the original creation once: a correlated receipt names the new
    /// session; any other outcome is reported and never replayed.
    pub(super) fn poll_creation(&mut self) -> bool {
        let Some(creation) = &self.creation else {
            return false;
        };
        let result = match creation.handle.try_poll() {
            Ok(RequestPoll::Pending) => return false,
            Err(error) if error.code == ErrorCode::Busy => return false,
            Err(error) => Err(format!("its outcome could not be observed ({error})")),
            Ok(RequestPoll::Ready(Ok(CommandResult::SessionCreated(session))))
                if session.workspace == creation.workspace =>
            {
                Ok(session)
            }
            Ok(RequestPoll::Ready(Err(error))) => Err(error.to_string()),
            Ok(RequestPoll::Ready(Ok(_))) => Err("the daemon returned an unexpected result".into()),
        };
        let Some(creation) = self.creation.take() else {
            return false;
        };
        self.model.creating = None;
        self.model.creation_settled = creation.submission;
        match result {
            Ok(session) => self.model.created = Some((creation.submission, session)),
            Err(error) => {
                self.model.error = Some(format!(
                    "Could not create a session: {error}. It was not retried."
                ))
            }
        }
        true
    }
}
