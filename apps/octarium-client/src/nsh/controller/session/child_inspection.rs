//! Original worker-owned child inspection requests. Dispatch is not history;
//! only exact request/target matches in the original session snapshot are evidence.
use std::{
    collections::{HashMap, HashSet},
    sync::Arc,
};

use octarium_api::{
    BackendHandle, Command, CommandResult, ErrorCode, RequestHandle, RequestPoll, ServiceId,
    SessionKey, identity::RuntimeLease, snapshots::SessionSnapshot,
};
use octarium_domain::session::subagents::{
    SubagentInspectionRequest, SubagentInspectionTarget,
    observation::{ObservationInspectRequest, ObservationInspection, ObservationTarget},
};
use octarium_ui_subagents::{stream::ChildEvidenceCache, subagents::model::inventory_rows};

#[derive(Clone, Debug, PartialEq, Eq)]
pub(in crate::nsh) struct InspectionScope {
    pub(in crate::nsh) connection: u64,
    pub(in crate::nsh) lease: RuntimeLease,
    pub(in crate::nsh) incarnation: u64,
}
impl InspectionScope {
    fn capture(connection: u64, service: &ServiceId, snapshot: &SessionSnapshot) -> Option<Self> {
        let generation = snapshot.generation.filter(|value| *value != 0)?;
        let incarnation = snapshot.opening.as_ref()?.incarnation;
        if incarnation == 0
            || service.epoch == 0
            || service.validate_workspace(&snapshot.key.workspace).is_err()
        {
            return None;
        }
        Some(Self {
            connection,
            lease: RuntimeLease {
                service: service.clone(),
                session: snapshot.key.clone(),
                generation,
            },
            incarnation,
        })
    }
}
#[derive(Clone, PartialEq, Eq)]
pub(in crate::nsh) struct InspectionIntent {
    pub(in crate::nsh) scope: InspectionScope,
    pub(in crate::nsh) target: ObservationTarget,
    pub(in crate::nsh) generation: u64,
}
#[derive(Clone, Default, PartialEq)]
pub(in crate::nsh) struct InspectionView {
    pub(in crate::nsh) scope: Option<InspectionScope>,
    pub(in crate::nsh) generation: u64,
    pub(in crate::nsh) enabled: bool,
    pub(in crate::nsh) target: Option<ObservationTarget>,
    pub(in crate::nsh) status: String,
    pub(in crate::nsh) error: Option<(ObservationTarget, String)>,
    pub(in crate::nsh) evidence: Option<Arc<ChildEvidence>>,
}
#[derive(PartialEq)]
pub(in crate::nsh) struct ChildEvidence {
    pub(in crate::nsh) facts: String,
    pub(in crate::nsh) task: String,
    pub(in crate::nsh) transcript: String,
    pub(in crate::nsh) output: String,
    pub(in crate::nsh) source: String,
}

struct Original {
    scope: InspectionScope,
    generation: u64,
    request: ObservationInspectRequest,
    handle: Option<RequestHandle<CommandResult>>,
    terminal: bool,
    blocked: bool,
    adoptable: bool,
    status: String,
    adopted: Option<Arc<ObservationInspection>>,
    evidence: Option<Arc<ChildEvidence>>,
}
#[derive(Default)]
pub(in crate::nsh) struct ChildInspections {
    originals: Vec<Original>,
    generation: u64,
    errors: HashMap<SessionKey, (InspectionIntent, String)>,
}
impl ChildInspections {
    pub(in crate::nsh) fn feedback(&mut self, intent: InspectionIntent, error: String) {
        self.errors
            .insert(intent.scope.lease.session.clone(), (intent, error));
    }
    pub(in crate::nsh) fn withdraw(&mut self) {
        self.errors.clear();
        for original in &mut self.originals {
            original.adoptable = false;
        }
    }
    pub(in crate::nsh) fn is_settled(&self) -> bool {
        self.originals.iter().all(|original| original.terminal)
    }
    fn latest(&self, session: &SessionKey) -> Option<&Original> {
        self.originals
            .iter()
            .rev()
            .find(|original| &original.scope.lease.session == session)
    }
    pub(in crate::nsh) fn view(
        &self,
        connection: u64,
        service: Option<&ServiceId>,
        snapshot: &SessionSnapshot,
    ) -> InspectionView {
        let scope =
            service.and_then(|service| InspectionScope::capture(connection, service, snapshot));
        let latest = self.latest(&snapshot.key);
        let current =
            latest.filter(|original| original.adoptable && Some(&original.scope) == scope.as_ref());
        // An unresolved original retains custody across opening/runtime replacement.
        let blocked = self.originals.iter().any(|original| {
            original.scope.lease.session == snapshot.key
                && (!original.terminal
                    || original.blocked
                    || (original.adoptable
                        && original.adopted.is_none()
                        && original.handle.is_some()))
        });
        InspectionView {
            enabled: scope.is_some()
                && snapshot.conversation.subagent_observation.connected
                && !blocked,
            scope: scope.clone(),
            generation: latest.map_or(0, |original| original.generation),
            target: current.map(|original| original.request.target.clone()),
            status: current
                .map(|original| original.status.clone())
                .unwrap_or_else(|| {
                    if blocked {
                        "An original inspection still owns admission; no replay.".into()
                    } else {
                        String::new()
                    }
                }),
            error: self
                .errors
                .get(&snapshot.key)
                .filter(|(intent, _)| {
                    Some(&intent.scope) == scope.as_ref()
                        && intent.generation == latest.map_or(0, |original| original.generation)
                })
                .map(|(intent, error)| (intent.target.clone(), error.clone())),
            evidence: current.and_then(|original| original.evidence.clone()),
        }
    }
    pub(in crate::nsh) fn submit(
        &mut self,
        backend: &BackendHandle,
        connection: u64,
        snapshot: &SessionSnapshot,
        intent: InspectionIntent,
    ) -> Result<(), String> {
        let view = self.view(connection, Some(&backend.identity()), snapshot);
        if !view.enabled
            || view.scope.as_ref() != Some(&intent.scope)
            || view.generation != intent.generation
            || !contains(snapshot, &intent.target)
        {
            return Err("Inspection not submitted: source changed or an original request still owns admission.".into());
        }
        // Keep unresolved handles and unknown outcomes; never evict their custody.
        if self.originals.len() >= 256 {
            return Err("Inspection observer capacity reached; no request submitted.".into());
        }
        self.errors.remove(&snapshot.key);
        let generation = self
            .generation
            .checked_add(1)
            .ok_or("Inspection generation exhausted")?;
        let SubagentInspectionRequest::Observation(request) = backend
            .new_subagent_inspection_for(
                &snapshot.key,
                SubagentInspectionTarget::Observation(intent.target.clone()),
                200,
            )
            .map_err(|error| error.to_string())?;
        if request.target != intent.target {
            return Err("Inspection factory returned a foreign target; no dispatch.".into());
        }
        let previous = self
            .latest(&snapshot.key)
            .filter(|original| {
                original.scope == intent.scope && original.request.target == intent.target
            })
            .and_then(|original| original.evidence.clone());
        let result = backend.command(Command::InspectSubagentObservation {
            lease: intent.scope.lease.clone(),
            request: request.clone(),
        });
        let (handle, terminal, blocked, status) = match result {
            Ok(handle) => (
                Some(handle),
                false,
                false,
                "Awaiting original dispatch receipt and correlated child evidence…".into(),
            ),
            Err(error) => (
                None,
                true,
                !preadmission_refusal(error.code),
                format!(
                    "Inspection admission: {error}. {}",
                    if preadmission_refusal(error.code) {
                        "Explicit refresh is available."
                    } else {
                        "Outcome unknown; no replay."
                    }
                ),
            ),
        };
        self.generation = generation;
        self.originals.push(Original {
            scope: intent.scope,
            generation,
            request,
            handle,
            terminal,
            blocked,
            adoptable: true,
            status,
            adopted: None,
            evidence: previous,
        });
        Ok(())
    }
    pub(in crate::nsh) fn reconcile(
        &mut self,
        connection: u64,
        service: Option<&ServiceId>,
        snapshots: &HashMap<SessionKey, Arc<SessionSnapshot>>,
    ) -> bool {
        let mut changed = false;
        for original in &mut self.originals {
            let snapshot = snapshots.get(&original.scope.lease.session);
            let valid = snapshot.is_some_and(|snapshot| {
                service
                    .and_then(|service| InspectionScope::capture(connection, service, snapshot))
                    .as_ref()
                    == Some(&original.scope)
                    && contains(snapshot, &original.request.target)
            });
            if original.adoptable && !valid {
                original.adoptable = false;
                changed = true;
            }
            if !original.adoptable {
                continue;
            }
            let Some(reply) = snapshot.and_then(|snapshot| {
                snapshot
                    .conversation
                    .subagent_observation
                    .inspections
                    .iter()
                    .rev()
                    .find(|inspection| original.request.matches(&inspection.reply))
            }) else {
                continue;
            };
            if original.adopted.as_deref() != Some(reply) {
                original.evidence = Some(Arc::new(project_evidence(reply)));
                original.adopted = Some(Arc::new(reply.clone()));
                original.status = "Correlated bounded/source evidence received; not a complete child conversation.".into();
                changed = true;
            }
        }
        changed
    }
    pub(in crate::nsh) fn tick(&mut self) -> bool {
        let mut changed = false;
        for original in &mut self.originals {
            if original.terminal {
                continue;
            }
            let Some(handle) = &original.handle else {
                continue;
            };
            let result = match handle.try_poll() {
                Ok(RequestPoll::Pending) => continue,
                Err(error) if error.code == ErrorCode::Busy => continue,
                Err(error) => {
                    let status =
                        format!("Original inspection receipt unavailable: {error}. No replay.");
                    changed |= original.status != status;
                    original.status = status;
                    original.blocked = true;
                    continue;
                }
                Ok(RequestPoll::Ready(result)) => result,
            };
            changed = true;
            original.terminal = true;
            let correlated =
                handle.id().service == original.scope.lease.service && handle.id().sequence != 0;
            match result {
                Ok(CommandResult::ObservationInspectionDispatched { lease, request })
                    if correlated
                        && lease == original.scope.lease
                        && request == original.request =>
                {
                    original.blocked = false;
                    if original.adopted.is_none() {
                        original.status = "Dispatched; awaiting correlated child evidence. Receipt is not history.".into();
                    }
                }
                Err(error) if correlated && terminal_refusal(error.code) => {
                    original.blocked = false;
                    original.handle = None;
                    original.status =
                        format!("Inspection refused: {error}. Explicit refresh is available.");
                }
                _ => {
                    original.blocked = true;
                    original.status =
                        "Original inspection outcome unknown or malformed. No replay.".into();
                }
            }
        }
        changed
    }
}
fn preadmission_refusal(code: ErrorCode) -> bool {
    code == ErrorCode::Busy || terminal_refusal(code)
}

// Busy after admission belongs to the original operation, not proof of no effect.
fn terminal_refusal(code: ErrorCode) -> bool {
    matches!(
        code,
        ErrorCode::Rejected
            | ErrorCode::Backpressure
            | ErrorCode::NotFound
            | ErrorCode::StaleGeneration
            | ErrorCode::Unsupported
    )
}
fn contains(snapshot: &SessionSnapshot, target: &ObservationTarget) -> bool {
    let observed = &snapshot.conversation.subagent_observation;
    observed.snapshot.as_ref().is_some_and(|source| {
        source.epoch == target.epoch
            && source.owner_session_uuid == target.identity.owner_session_uuid
    }) && inventory_rows(
        snapshot.conversation.subagents.as_ref(),
        observed.snapshot.as_ref(),
        &HashSet::new(),
    )
    .iter()
    .any(|row| row.observation.as_ref() == Some(target))
}
fn project_evidence(inspection: &ObservationInspection) -> ChildEvidence {
    let reply = &inspection.reply;
    let cache = ChildEvidenceCache::derive(Some(inspection));
    let metadata = reply
        .stream
        .as_ref()
        .and_then(|stream| stream.metadata.as_ref());
    let recorded = octarium_ui_subagents::subagents::model::child_observables(
        &octarium_ui_subagents::subagents::model::adapt_inspection(inspection),
    );
    let unavailable = "Unavailable";
    let history_facts = reply.history.as_ref().map_or_else(
        || "Child history error: Not provided / unknown\nChild history truncation: Not provided / unknown".to_owned(),
        |history| format!(
            "Child history error: {}\nChild history truncation: earlier {} · oversized records {} · malformed records {} · partial records {}",
            history.error.as_deref().unwrap_or("Not provided / unknown"),
            history.truncated.earlier,
            history.truncated.oversized_records,
            history.truncated.malformed_records,
            history.truncated.partial_records,
        ),
    );
    let facts = format!(
        "Model: {}\nProvider: {}\nThinking: {}\nContext tokens / window: {} / {}\nProducer: {:?} · reply revision {}\nFields: task {:?} · transcript {:?} · output {:?}\nTruncated: task {} · messages {} · transcript {} · output {}\nExecution error: {}\nInspection error: {}\nField errors: {:?}\nCanonical history: {} (native full-conversation renderer not compiled)\nUnrecovered content loss: {}\n{}",
        metadata
            .map_or(recorded.model.as_deref(), |value| value.model.as_deref())
            .unwrap_or(unavailable),
        metadata
            .map_or(recorded.provider.as_deref(), |value| value
                .provider
                .as_deref())
            .unwrap_or(unavailable),
        metadata
            .map_or(recorded.thinking.as_deref(), |value| value
                .thinking
                .as_deref())
            .unwrap_or(unavailable),
        metadata
            .map_or(recorded.context_tokens, |value| value.context_tokens)
            .map_or(unavailable.into(), |value| value.to_string()),
        metadata
            .and_then(|value| value.context_window)
            .map_or(unavailable.into(), |value| value.to_string()),
        reply.evidence_producer(),
        reply.revision,
        reply.fields.task,
        reply.fields.transcript,
        reply.fields.output,
        reply.truncated.task,
        reply.truncated.messages,
        reply.truncated.transcript,
        reply.truncated.final_output,
        reply.execution_error.as_deref().unwrap_or("None reported"),
        reply
            .error
            .as_ref()
            .map_or("None reported", |error| error.message.as_str()),
        reply.field_errors,
        if cache.canonical_key.is_empty() {
            "Not hydrated"
        } else {
            "Hydrated; separate from bounded evidence below"
        },
        cache.unrecovered_content_loss,
        history_facts,
    );
    // No canonical renderer is mounted here. Keep the shared unfiltered live
    // projection even when its commit IDs also occur in hydrated history.
    let transcript = if !cache.live.is_empty() {
        cache
            .live
            .iter()
            .map(|message| format!("{} · {:?}\n{}", message.role, message.kind, message.text))
            .collect::<Vec<_>>()
            .join("\n\n")
    } else if !reply.messages.is_empty() {
        reply
            .messages
            .iter()
            .map(|message| format!("{} · {:?}\n{}", message.role, message.kind, message.text))
            .collect::<Vec<_>>()
            .join("\n\n")
    } else {
        reply
            .transcript
            .clone()
            .unwrap_or_else(|| unavailable.into())
    };
    let transcript = format!(
        "{}\n{transcript}",
        match reply.evidence_producer() {
            octarium_domain::session::subagents::observation::InspectProducer::Capture =>
                "Bounded capture evidence (not full history)",
            octarium_domain::session::subagents::observation::InspectProducer::Plugin =>
                "Plugin preview only — not captured conversation evidence",
        }
    );
    ChildEvidence {
        facts,
        task: reply.task.clone().unwrap_or_else(|| unavailable.into()),
        transcript,
        output: reply
            .final_output
            .clone()
            .unwrap_or_else(|| unavailable.into()),
        source: inspection.source.clone(),
    }
}
