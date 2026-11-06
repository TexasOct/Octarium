//! In-memory session transport for the native-menu owner/store integration test.
//! No executable discovery, user configuration, SDK or provider is consulted.
use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
    time::Duration,
};

use octarium_agent_protocol::{
    AgentCommandError, AgentEnvelope, AgentEvent, AgentLaunchRequest, AgentObservation,
    AgentResponse, AgentRuntimeHost, AgentStartError, AgentStatus, AgentStopOutcome, AgentWake,
    Receipt, ResponsePayload, SessionIntent, SessionSelection, ThinkingLevel,
};
use octarium_domain::{
    SessionId,
    session::{event::SessionEvent, history::HistoryBatch},
};

#[derive(Default)]
pub(super) struct Trace {
    pub prompts: Vec<String>,
    pub starts: Vec<SessionId>,
    pub stops: Vec<SessionId>,
}

struct Session {
    generation: u64,
    streaming: bool,
    name: Option<String>,
}

pub(super) struct MenuRuntime {
    trace: Arc<Mutex<Trace>>,
    sessions: HashMap<SessionId, Session>,
    events: Vec<AgentEnvelope>,
    wake: Option<AgentWake>,
    next_generation: u64,
    next_receipt: u64,
}

impl MenuRuntime {
    pub fn new(trace: Arc<Mutex<Trace>>) -> Self {
        Self {
            trace,
            sessions: HashMap::new(),
            events: Vec::new(),
            wake: None,
            next_generation: 0,
            next_receipt: 0,
        }
    }

    fn enqueue(&mut self, session: &SessionId, kind: AgentEvent) {
        self.events.push(AgentEnvelope {
            session_id: session.clone(),
            generation: self.sessions[session].generation,
            observation: AgentObservation::synthetic(),
            kind,
        });
        if let Some(wake) = &self.wake {
            wake();
        }
    }
}

impl AgentRuntimeHost for MenuRuntime {
    fn set_event_ready_wake(&mut self, wake: Option<AgentWake>) {
        self.wake = wake;
        if !self.events.is_empty()
            && let Some(wake) = &self.wake
        {
            wake();
        }
    }

    fn status(&self, id: &SessionId) -> AgentStatus {
        self.sessions
            .get(id)
            .map_or(AgentStatus::NotRunning, |session| AgentStatus::Running {
                generation: session.generation,
            })
    }

    fn start(
        &mut self,
        request: AgentLaunchRequest,
    ) -> Result<octarium_agent_protocol::AgentStartResult, AgentStartError> {
        assert!(
            request.resume.is_none(),
            "menu fixture creates fresh sessions"
        );
        assert!(!self.sessions.contains_key(&request.session));
        self.next_generation += 1;
        self.trace
            .lock()
            .unwrap()
            .starts
            .push(request.session.clone());
        let native = octarium_agent_protocol::NativeSessionIdentity::new(
            request.session.clone(),
            octarium_agent_protocol::NativeSessionRef::opaque("fixture", request.session.0.clone()),
        );
        self.sessions.insert(
            request.session,
            Session {
                generation: self.next_generation,
                streaming: false,
                name: None,
            },
        );
        Ok(octarium_agent_protocol::AgentStartResult::new(
            self.next_generation,
            native,
        ))
    }

    fn send(
        &mut self,
        id: &SessionId,
        intent: SessionIntent,
    ) -> Result<Receipt, AgentCommandError> {
        let session = self
            .sessions
            .get_mut(id)
            .ok_or_else(|| AgentCommandError::NotRunning {
                session_id: id.clone(),
            })?;
        let mut fact = None;
        let payload = match intent {
            SessionIntent::ReadSelection => ResponsePayload::Selection(Ok(SessionSelection {
                session_id: id.0.clone(),
                session_name: session.name.clone(),
                is_streaming: Some(session.streaming),
                is_compacting: Some(false),
                ..Default::default()
            })),
            SessionIntent::ReadThinkingLevels => {
                ResponsePayload::ThinkingLevels(Ok(vec![ThinkingLevel::Off]))
            }
            SessionIntent::ReadHistory { .. } => ResponsePayload::History(Some(HistoryBatch {
                entries: vec![],
                leaf_id: None,
                usage: None,
                hooks: vec![],
                hook_retention: None,
            })),
            SessionIntent::ReadModels => ResponsePayload::Models(Ok(vec![])),
            SessionIntent::DiscoverCommands => ResponsePayload::Commands(Ok(Default::default())),
            SessionIntent::Prompt {
                text,
                images,
                delivery,
            } => {
                assert!(images.is_empty());
                assert_eq!(delivery, octarium_agent_protocol::PromptDelivery::Now);
                self.trace.lock().unwrap().prompts.push(text);
                session.streaming = true;
                fact = Some(SessionEvent::AgentStart);
                ResponsePayload::Prompt { queued: false }
            }
            SessionIntent::Abort => {
                session.streaming = false;
                fact = Some(SessionEvent::AgentSettled);
                ResponsePayload::Ack
            }
            SessionIntent::RenameSession { name } => {
                session.name = name.clone();
                fact = Some(SessionEvent::SessionInfoChanged { name });
                ResponsePayload::Ack
            }
            other => panic!("unexpected menu fixture intent: {other:?}"),
        };
        self.next_receipt += 1;
        let receipt = Receipt::new(format!("menu-{}", self.next_receipt));
        self.enqueue(
            id,
            AgentEvent::Response(Box::new(AgentResponse {
                id: Some(receipt.0.clone()),
                command: None,
                success: true,
                error: None,
                payload,
                selection_metadata: None,
                output: None,
            })),
        );
        if let Some(fact) = fact {
            self.enqueue(id, AgentEvent::Session(fact));
        }
        Ok(receipt)
    }

    fn extension_response_typed(
        &mut self,
        _: &SessionId,
        _: octarium_agent_protocol::ExtensionReply,
    ) -> Result<(), AgentCommandError> {
        panic!("menu fixture has no extension dialogs")
    }

    fn stop(&mut self, id: &SessionId, _: Duration) -> AgentStopOutcome {
        let Some(session) = self.sessions.remove(id) else {
            return AgentStopOutcome::NotRunning {
                session_id: id.clone(),
            };
        };
        self.trace.lock().unwrap().stops.push(id.clone());
        // Successful explicit stop suppresses Exited, but never erases pending
        // envelopes. The service owns the original stop result and drain.
        AgentStopOutcome::Stopped {
            session_id: id.clone(),
            generation: session.generation,
            code: Some(0),
        }
    }

    fn poll(&mut self) -> Vec<AgentEnvelope> {
        std::mem::take(&mut self.events)
    }
}
