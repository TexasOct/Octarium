//! Adoption binding: immutable proposals go out, correlated adoption comes back.
//!
//! One in-flight native transaction retains its complete source and authority.
//! Only a correlated observed snapshot can produce the worker's Bound proof.

use octarium_api::SessionKey;
use octarium_domain::session::DraftMode;
use serde::{Deserialize, Serialize};

use super::protocol::{EditorEvent, EditorRequest, EditorSnapshot, EventKind};

#[cfg(test)]
pub(crate) mod tests;

/// Which draft slot one proposed request belongs to.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Source {
    pub key: Option<SessionKey>,
    #[serde(with = "slot")]
    pub slot: DraftMode,
    pub binding: u64,
    pub restoration: u64,
}

/// One candidate request, with the authority observation it was built from.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Proposal {
    pub request: EditorRequest,
    pub source: Source,
    pub authority_request: u64,
    /// Observed row epoch, not draft identity or runtime command authority.
    /// Epoch-only changes must obtain a fresh native adoption even for equal text.
    #[serde(default)]
    pub observed_context: Option<(Option<u64>, Option<u64>)>,
    /// Native state observed before this transaction; protects intervening edits.
    pub predecessor: Option<(u64, EditorSnapshot)>,
}

/// What one received event produced. `adopted` is the only input-to-worker proof.
#[derive(Default)]
pub struct Effects {
    /// The one correlated adoption: the only input-to-worker proof.
    pub adopted: Option<Proposal>,
    /// A user edit the editor reports with its exact source.
    pub edit: Option<(Source, String)>,
    /// A refusal or mismatch worth surfacing on the model.
    pub error: Option<String>,
    /// Composition (IME) start/end with its source and live text.
    pub composition: Option<(Source, String, bool)>,
}

/// Only a witnessed ordinary same-owner race is an expected local deferral.
/// Missing proof or a lost one-shot action must remain user-visible.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Rejection {
    RetainedInput,
    Unexpected,
}

#[derive(Clone, PartialEq)]
pub struct Binding {
    pub output: EditorRequest,
    proposal: Option<Proposal>,
    adopted: Option<(Proposal, EditorSnapshot)>,
    marked: bool,
    quarantine: Option<String>,
    next_request: u64,
}

impl Binding {
    pub fn new() -> Self {
        Self {
            output: EditorRequest::default(),
            proposal: None,
            adopted: None,
            marked: false,
            quarantine: None,
            next_request: 0,
        }
    }

    pub fn proposal(&self) -> Option<Proposal> {
        self.proposal.clone()
    }

    /// Revocation always starts from confirmed native custody, not an in-flight
    /// proposal that a recoverable stale rejection may already have retired.
    pub fn revocation(&self) -> Option<Proposal> {
        if self.quarantine.is_some() {
            return None;
        }
        self.adopted.as_ref().map(|(confirmed, snapshot)| {
            let mut proposal = confirmed.clone();
            proposal.request.text = snapshot.text.clone();
            proposal.request.selection = Some(snapshot.selection);
            proposal.request.editable = false;
            proposal
        })
    }

    pub fn failure(&self) -> Option<String> {
        self.quarantine.clone()
    }

    pub fn propose(&mut self, mut proposal: Proposal, pending: bool) -> Result<(), String> {
        // Retain the entire current transaction during IME or edit/Bound custody.
        // The state effect re-evaluates the latest whole proposal on settlement.
        if self.quarantine.is_some() || self.marked || pending {
            return Ok(());
        }
        // One native transaction in flight. Superseding it before its real
        // callback would strand the host on an owner the coordinator never saw.
        if self.proposal.as_ref().is_some_and(|proposal| {
            self.adopted
                .as_ref()
                .is_none_or(|(adopted, _)| adopted != proposal)
        }) {
            return Ok(());
        }
        // Changed already witnessed ordinary same-owner typing. After its exact
        // worker ACK, do not send those same bytes back through a fresh native
        // adoption/Bound round trip. Keep the immutable transaction untouched.
        // A source/authority/epoch/property change or explicit selection still
        // requires a new proposal and real correlated adoption.
        if let Some((adopted, snapshot)) = &self.adopted
            && self.proposal.as_ref() == Some(adopted)
            && proposal.request.selection.is_none()
            && proposal.request.completion_precondition.is_none()
            && proposal.request.text == snapshot.text
            && proposal.request.editable == snapshot.editable
        {
            let mut witnessed = adopted.clone();
            witnessed.request.text = snapshot.text.clone();
            witnessed.request.selection = None;
            witnessed.request.completion_precondition = None;
            let mut candidate = proposal.clone();
            candidate.request.request_id = adopted.request.request_id;
            candidate.predecessor = adopted.predecessor.clone();
            if candidate == witnessed {
                return Ok(());
            }
        }
        if self.proposal.as_ref().is_some_and(|current| {
            let mut candidate = proposal.clone();
            candidate.request.request_id = current.request.request_id;
            candidate.predecessor = current.predecessor.clone();
            candidate == *current
                && self.adopted.as_ref().is_some_and(|(_, snapshot)| {
                    snapshot.text == candidate.request.text
                        && snapshot.editable == candidate.request.editable
                })
        }) {
            return Ok(());
        }
        proposal.predecessor = self
            .adopted
            .as_ref()
            .map(|(previous, snapshot)| (previous.request.request_id, snapshot.clone()));
        self.next_request = self
            .next_request
            .checked_add(1)
            .ok_or("Editor request sequence exhausted")?;
        proposal.request.request_id = self.next_request;
        self.output = proposal.request.clone();
        self.proposal = Some(proposal);
        Ok(())
    }

    pub fn propose_completion(
        &mut self,
        mut proposal: Proposal,
        adopted: &(Source, EditorSnapshot, bool),
        guards: bool,
    ) -> Result<Option<u64>, String> {
        if guards
            || !adopted.2
            || self.completion_claim(&adopted.0, &adopted.1).is_none()
            || proposal.source != adopted.0
        {
            return Ok(None);
        }
        let Some((previous, _)) = &self.adopted else {
            return Ok(None);
        };
        if proposal.authority_request != previous.authority_request {
            return Ok(None);
        }
        // Preserve the original observation epoch; insertion grants no new source.
        proposal.observed_context = previous.observed_context;
        let before = self.output.request_id;
        self.propose(proposal, false)?;
        Ok((self.output.request_id != before).then_some(self.output.request_id))
    }

    /// Read-only contextual claim; scheduled/adopting transactions grant nothing.
    pub fn completion_claim(&self, source: &Source, snapshot: &EditorSnapshot) -> Option<u64> {
        if !self.ready(source) || !snapshot.editable {
            return None;
        }
        self.adopted
            .as_ref()
            .filter(|(_, current)| current == snapshot)
            .map(|(proposal, _)| proposal.request.request_id)
    }

    pub fn receive(&mut self, event: &EditorEvent) -> Effects {
        let mut effects = Effects::default();
        if self.quarantine.is_some() {
            return effects;
        }
        let matches = |proposal: &Proposal| {
            event.request_id == Some(proposal.request.request_id)
                && event.source.as_ref() == Some(&proposal.source)
                && event.authority_request == Some(proposal.authority_request)
        };
        match event.kind {
            EventKind::Adopted => {
                let Some(proposal) = self.proposal.as_ref().filter(|proposal| matches(proposal))
                else {
                    return effects;
                };
                let selection = event.current.selection;
                let exact = !event.marked
                    && event.current.text == proposal.request.text
                    && event.current.editable == proposal.request.editable
                    && selection.anchor <= event.current.text.encode_utf16().count()
                    && selection.head <= event.current.text.encode_utf16().count()
                    && proposal
                        .request
                        .selection
                        .is_none_or(|requested| requested == selection);
                if !exact {
                    self.adopted = None;
                    effects.error =
                        Some("Native editor adoption did not match its immutable proposal".into());
                    return effects;
                }
                if self
                    .adopted
                    .as_ref()
                    .is_some_and(|(previous, _)| previous == proposal)
                {
                    return effects;
                }
                self.adopted = Some((proposal.clone(), event.current.clone()));
                self.marked = false;
                effects.adopted = Some(proposal.clone());
            }
            EventKind::Changed => {
                // A committed old-source edit keeps its old adopted transaction,
                // even while a new proposal is awaiting the native host.
                let Some((proposal, snapshot)) = self
                    .adopted
                    .as_mut()
                    .filter(|(proposal, _)| matches(proposal))
                else {
                    return effects;
                };
                if !snapshot.editable {
                    if snapshot.text == event.current.text {
                        *snapshot = event.current.clone();
                    }
                    return effects;
                }
                let was_marked = self.marked;
                self.marked = event.marked;
                if was_marked || event.marked {
                    effects.composition = Some((
                        proposal.source.clone(),
                        event.current.text.clone(),
                        event.marked,
                    ));
                }
                if !event.marked && (was_marked || snapshot.text != event.current.text) {
                    effects.edit = Some((proposal.source.clone(), event.current.text.clone()));
                }
                *snapshot = event.current.clone();
            }
            EventKind::Quarantined => {
                if self.proposal.as_ref().is_some_and(matches) {
                    let error =
                        "Native composer readback failed; input disabled for this mount".to_owned();
                    // Never accept the failed candidate snapshot as old-source
                    // text or a new predecessor. Confirmed custody is retained.
                    self.proposal = None;
                    self.marked = false;
                    self.quarantine = Some(error.clone());
                    effects.error = Some(error);
                }
            }
            EventKind::Rejected => {
                if self.proposal.as_ref().is_some_and(matches) {
                    // Keep the prior adopted owner for its committed callbacks.
                    // Clearing only the rejected transaction permits a fresh
                    // proposal after those edits have settled.
                    let rejection = self.rejection(event);
                    self.proposal = None;
                    if rejection == Rejection::Unexpected {
                        effects.error = Some(
                            "Native editor deferred a stale proposal; retaining its current input"
                                .into(),
                        );
                    }
                }
            }
        }
        effects
    }

    fn rejection(&self, event: &EditorEvent) -> Rejection {
        let (Some(proposal), Some((adopted, snapshot))) = (&self.proposal, &self.adopted) else {
            return Rejection::Unexpected;
        };
        let witnessed_race = proposal.predecessor.as_ref().is_some_and(|(id, before)| {
            *id == adopted.request.request_id
                && before != snapshot
                && before.editable == snapshot.editable
                // Do not hide a lost independent text update. Ordinary retries
                // must only refresh the captured or already-observed input.
                && (proposal.request.text == before.text || proposal.request.text == snapshot.text)
        });
        // macos::apply emits the old owner's Changed before rejecting a raced
        // predecessor. Require that independently correlated observation; never
        // treat the rejected candidate's bytes as an edit or adoption proof.
        // Cross-source/connection/epoch handoffs and one-shot selection requests
        // (notably completion insertion) are deliberately not silent retries.
        let selection = snapshot.selection;
        let len = snapshot.text.encode_utf16().count();
        if witnessed_race
            && proposal.request.request_id != adopted.request.request_id
            && proposal.source == adopted.source
            && proposal.authority_request == adopted.authority_request
            && proposal.observed_context == adopted.observed_context
            && proposal.request.selection.is_none()
            && proposal.request.completion_precondition.is_none()
            && !self.marked
            && !event.marked
            && snapshot.editable
            && selection.anchor <= len
            && selection.head <= len
            && snapshot == &event.current
        {
            Rejection::RetainedInput
        } else {
            Rejection::Unexpected
        }
    }

    /// The source identity for one draft slot of the current row.
    pub fn source(
        &self,
        key: SessionKey,
        slot: DraftMode,
        binding: u64,
        restoration: u64,
    ) -> Source {
        Source {
            key: Some(key),
            slot,
            binding,
            restoration,
        }
    }

    pub(super) fn matches_send(&self, gesture: &EditorEvent) -> bool {
        !gesture.marked
            && !self.marked
            && self.quarantine.is_none()
            && self.adopted.as_ref().is_some_and(|(proposal, snapshot)| {
                gesture.request_id == Some(proposal.request.request_id)
                    && gesture.source.as_ref() == Some(&proposal.source)
                    && gesture.authority_request == Some(proposal.authority_request)
                    && gesture.current.editable
                    && snapshot.editable
                    && gesture.current.text == snapshot.text
            })
    }

    /// A pending props update does not revoke an already observed editable owner.
    pub fn owns_editable_source(&self, source: &Source, authority: u64) -> bool {
        self.quarantine.is_none()
            && self.adopted.as_ref().is_some_and(|(adopted, snapshot)| {
                &adopted.source == source
                    && adopted.authority_request == authority
                    && snapshot.editable
            })
    }

    /// Adopted ownership independent of transient IME composition state.
    pub fn owns_adopted_source(&self, source: &Source) -> bool {
        self.quarantine.is_none()
            && self.adopted.as_ref().is_some_and(|(adopted, _)| {
                &adopted.source == source && self.proposal.as_ref() == Some(adopted)
            })
    }

    /// Ready requires an observed current transaction, never merely scheduled props.
    pub fn ready(&self, source: &Source) -> bool {
        !self.marked && self.owns_adopted_source(source)
    }

    pub fn retire_completion(&mut self, request: u64) {
        if self
            .proposal
            .as_ref()
            .is_some_and(|proposal| proposal.request.request_id == request)
            && self
                .adopted
                .as_ref()
                .is_none_or(|(proposal, _)| proposal.request.request_id != request)
        {
            self.proposal = None;
        }
    }

    pub fn latest_adopted_snapshot(&self) -> Option<(Source, EditorSnapshot, bool)> {
        self.adopted.as_ref().map(|(proposal, snapshot)| {
            (
                proposal.source.clone(),
                snapshot.clone(),
                snapshot.editable && !self.marked && self.quarantine.is_none(),
            )
        })
    }
}

impl Default for Binding {
    fn default() -> Self {
        Self::new()
    }
}

mod slot {
    use super::*;
    pub(super) fn serialize<S: serde::Serializer>(
        value: &DraftMode,
        serializer: S,
    ) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(match value {
            DraftMode::Prompt => "prompt",
            DraftMode::Steer => "steer",
            DraftMode::FollowUp => "follow-up",
        })
    }
    pub(super) fn deserialize<'de, D: serde::Deserializer<'de>>(
        deserializer: D,
    ) -> Result<DraftMode, D::Error> {
        match String::deserialize(deserializer)?.as_str() {
            "prompt" => Ok(DraftMode::Prompt),
            "steer" => Ok(DraftMode::Steer),
            "follow-up" => Ok(DraftMode::FollowUp),
            _ => Err(serde::de::Error::custom("invalid composer slot")),
        }
    }
}
