//! Deterministic runtime transport for the canonical Backend fixture.

use std::{
    collections::{HashMap, VecDeque},
    path::Path,
    time::Duration,
};

use serde_json::Value;

use crate::{
    domain::SessionId,
    pi::runtime::{
        EventReadyWake, RuntimeCommandError, RuntimeEvent, RuntimeStatus, RuntimeStopOutcome,
    },
};

#[derive(Clone, Debug)]
pub(super) struct StartAttempt {
    pub session: SessionId,
    pub workspace: std::path::PathBuf,
    pub root: std::path::PathBuf,
    pub source: Option<std::path::PathBuf>,
    pub selection: crate::pi::history::saved::RecordedSelection,
    pub result: Result<u64, String>,
}

/// Records transport effects and returns caller-controlled events and outcomes.
#[derive(Default)]
pub(super) struct FakeRuntime {
    pub(super) running: HashMap<SessionId, u64>,
    pub(super) reserved: HashMap<SessionId, u64>,
    next_generation: u64,
    pub(super) start_calls: usize,
    pub(super) startup_selections: Vec<(SessionId, crate::pi::history::saved::RecordedSelection)>,
    pub(super) start_error: Option<String>,
    pub(super) start_attempts: Vec<StartAttempt>,
    next_request: u64,
    pub(super) commands: Vec<Value>,
    pub(super) command_sessions: Vec<SessionId>,
    pub(super) send_error: Option<RuntimeCommandError>,
    pub(super) disappear_on_prompt: bool,
    poll_batches: VecDeque<VecDeque<RuntimeEvent>>,
    pub(super) event_ready_wake: Option<EventReadyWake>,
    pub(super) stop_outcome: Option<RuntimeStopOutcome>,
    pub(super) stop_calls: Vec<(SessionId, u64)>,
    pub(super) extension_calls: Vec<(SessionId, String, Value)>,
}

impl FakeRuntime {
    pub(super) fn last_command(&self) -> &Value {
        self.commands.last().expect("a command was delivered")
    }

    pub(super) fn command_types(&self) -> Vec<String> {
        self.commands
            .iter()
            .map(|command| {
                command
                    .get("type")
                    .and_then(Value::as_str)
                    .unwrap_or("unknown")
                    .to_owned()
            })
            .collect()
    }

    /// Request id of the most recently delivered command of `kind`.
    pub(super) fn request_id_for(&self, kind: &str) -> String {
        self.commands
            .iter()
            .rev()
            .find(|command| command.get("type").and_then(Value::as_str) == Some(kind))
            .and_then(|command| command.get("id").and_then(Value::as_str))
            .expect("a command of that kind was delivered")
            .to_owned()
    }

    pub(super) fn queue_poll(&mut self, events: Vec<RuntimeEvent>) {
        self.poll_batches.push_back(events.into());
    }

    pub(super) fn enqueue_event(&mut self, event: RuntimeEvent) {
        self.poll_batches
            .back_mut()
            .map(|batch| batch.push_back(event.clone()))
            .unwrap_or_else(|| self.queue_poll(vec![event]));
        self.trigger_event_ready();
    }

    pub(super) fn trigger_event_ready(&self) {
        if let Some(wake) = &self.event_ready_wake {
            wake();
        }
    }

    pub(super) fn start_selected(
        &mut self,
        session_id: SessionId,
        workspace: &Path,
        session_root: &Path,
        session_file: Option<&Path>,
        selection: &crate::pi::history::saved::RecordedSelection,
    ) -> anyhow::Result<u64> {
        self.startup_selections
            .push((session_id.clone(), selection.clone()));
        let result = self.start(session_id.clone(), workspace, session_root, session_file);
        self.start_attempts.push(StartAttempt {
            session: session_id,
            workspace: workspace.to_path_buf(),
            root: session_root.to_path_buf(),
            source: session_file.map(Path::to_path_buf),
            selection: selection.clone(),
            result: result.as_ref().copied().map_err(ToString::to_string),
        });
        result
    }

    pub(super) fn test_pending_events(&self) -> usize {
        self.poll_batches.iter().map(VecDeque::len).sum()
    }

    pub(super) fn set_event_ready_wake(&mut self, wake: Option<EventReadyWake>) {
        self.event_ready_wake = wake;
    }

    pub(super) fn status(&self, session_id: &SessionId) -> RuntimeStatus {
        if let Some(generation) = self.reserved.get(session_id) {
            return RuntimeStatus::Stopping {
                generation: *generation,
            };
        }
        match self.running.get(session_id) {
            Some(generation) => RuntimeStatus::Running {
                generation: *generation,
            },
            None => RuntimeStatus::NotRunning,
        }
    }

    fn start(
        &mut self,
        session_id: SessionId,
        _workspace: &Path,
        _session_root: &Path,
        _session_file: Option<&Path>,
    ) -> anyhow::Result<u64> {
        self.start_calls += 1;
        if let Some(error) = &self.start_error {
            return Err(anyhow::anyhow!(error.clone()));
        }
        if let Some(generation) = self.reserved.get(&session_id) {
            return Err(anyhow::anyhow!(
                "session {session_id} is still stopping generation {generation}"
            ));
        }
        if let Some(generation) = self.running.get(&session_id) {
            return Ok(*generation);
        }
        self.next_generation += 1;
        self.running.insert(session_id, self.next_generation);
        Ok(self.next_generation)
    }

    pub(super) fn send_command(
        &mut self,
        session_id: &SessionId,
        mut command: Value,
    ) -> Result<String, RuntimeCommandError> {
        if command["type"] == "prompt" && self.disappear_on_prompt {
            self.disappear_on_prompt = false;
            self.running.remove(session_id);
            return Err(RuntimeCommandError::NotRunning {
                session_id: session_id.clone(),
            });
        }
        if let Some(error) = self.send_error.clone() {
            return Err(error);
        }
        self.next_request += 1;
        let request = format!("fake-{}", self.next_request);
        if let Some(object) = command.as_object_mut() {
            object.insert("id".into(), Value::String(request.clone()));
        }
        self.commands.push(command);
        self.command_sessions.push(session_id.clone());
        Ok(request)
    }

    pub(super) fn stop(
        &mut self,
        session_id: &SessionId,
        _timeout: Duration,
    ) -> RuntimeStopOutcome {
        let generation = self
            .running
            .get(session_id)
            .or_else(|| self.reserved.get(session_id))
            .copied()
            .unwrap_or(0);
        self.stop_calls.push((session_id.clone(), generation));
        if let Some(outcome) = self.stop_outcome.clone() {
            return outcome;
        }
        self.running.remove(session_id);
        self.reserved.remove(session_id);
        RuntimeStopOutcome::Stopped {
            session_id: session_id.clone(),
            generation,
            code: Some(0),
        }
    }

    pub(super) fn poll(&mut self) -> Vec<RuntimeEvent> {
        self.poll_batches
            .pop_front()
            .map(|batch| batch.into_iter().collect())
            .unwrap_or_default()
    }
}
