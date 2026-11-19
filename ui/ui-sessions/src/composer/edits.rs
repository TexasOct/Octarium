//! Local edit custody between the native editor and the session worker.
//!
//! A captured edit waits in a FIFO until the worker reports the exact
//! `EditAck` for its version and the observed row has caught up to it. A
//! mailbox admission (a nonzero version) is never application proof. Adopted
//! proofs are retried only after every captured edit has reached the worker.
use octarium_api::SessionKey;
use octarium_domain::session::DraftMode;

use super::{
    binding::{Binding, Effects, Proposal, Source},
    completion::{Completion, Insertion},
    protocol::{EditorEvent, EventKind},
};

/// Successful local application, independent of the currently observed
/// workspace. A mailbox admission or another session's watermark is not this
/// proof.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EditAck {
    pub key: SessionKey,
    pub slot: DraftMode,
    pub binding: u64,
    pub restoration: u64,
    pub version: u64,
}

/// One native edit captured with its exact source, pending worker application.
#[derive(Clone, PartialEq, Eq)]
pub struct LocalEdit {
    key: SessionKey,
    slot: DraftMode,
    binding: u64,
    restoration: u64,
    text: String,
    version: u64,
    source: Source,
    pinned_completion: bool,
}

impl LocalEdit {
    fn capture(source: Source, text: String) -> Option<Self> {
        Some(Self {
            key: source.key.clone()?,
            slot: source.slot,
            binding: source.binding,
            restoration: source.restoration,
            text,
            version: 0,
            source,
            pinned_completion: false,
        })
    }

    fn submit(
        &mut self,
        submit: impl FnOnce(SessionKey, DraftMode, u64, u64, String) -> Result<u64, String>,
    ) -> Result<(), String> {
        self.version = submit(
            self.key.clone(),
            self.slot,
            self.binding,
            self.restoration,
            self.text.clone(),
        )?;
        Ok(())
    }
}

/// The newest pending local text for one exact draft slot and binding, which
/// the editor shows over the observed row until the worker applies it.
pub fn pending_text(
    edits: &[LocalEdit],
    key: &SessionKey,
    slot: DraftMode,
    binding: u64,
) -> Option<String> {
    edits
        .iter()
        .rev()
        .find(|edit| &edit.key == key && edit.slot == slot && edit.binding == binding)
        .map(|edit| edit.text.clone())
}

/// Presentation only: every retained edit belongs to the same ordinary source.
/// This includes mailbox contention, but excludes completion's pinned one-shot.
pub fn ordinary_edits_pending(edits: &[LocalEdit], source: &Source) -> bool {
    !edits.is_empty()
        && edits
            .iter()
            .all(|edit| !edit.pinned_completion && &edit.source == source)
}

/// Submit just the FIFO head. A version is admission, never application proof.
pub fn submit_first_edit(
    edits: &mut [LocalEdit],
    completion: &mut Completion,
    submit: impl FnOnce(SessionKey, DraftMode, u64, u64, String) -> Result<u64, String>,
) -> Result<(), String> {
    if let Some(edit) = edits.first_mut().filter(|edit| edit.version == 0) {
        edit.submit(submit)?;
    }
    if let Some(insert) = &mut completion.insertion
        && let Some(edit) = edits
            .iter()
            .find(|edit| edit.pinned_completion && edit.source == insert.scope.source)
    {
        insert.version = edit.version;
    }
    Ok(())
}

/// `edit_version` reports the observed row's applied edit version for a
/// session, or `None` when that session is not observed.
pub fn confirm_local_edits(
    edits: &mut Vec<LocalEdit>,
    acks: &mut Vec<EditAck>,
    edit_version: impl Fn(&SessionKey) -> Option<u64>,
    completion: &mut Completion,
) {
    retire_applied_edits(edits, acks, edit_version);
    settle_completion(completion, edits);
}

pub fn admit_binding_acks(
    acks: &mut Vec<Proposal>,
    edits: &[LocalEdit],
    mut admit: impl FnMut(&Proposal) -> Result<(), String>,
) -> Result<(), String> {
    if !edits.is_empty() {
        return Ok(());
    }
    while let Some(proof) = acks.first() {
        admit(proof)?;
        acks.remove(0);
    }
    Ok(())
}

pub fn send_gate(handoff: bool, composing: bool, awaiting: bool, sendable: bool) -> bool {
    handoff || composing || awaiting || !sendable
}

pub fn coordination_pending(
    completion: &Completion,
    edits: &[LocalEdit],
    acks: &[Proposal],
) -> bool {
    completion.insertion.is_some() || !edits.is_empty() || !acks.is_empty()
}

pub fn handoff_pending(
    binding: &Binding,
    desired: Option<&Source>,
    completion: &Completion,
    edits: &[LocalEdit],
    acks: &[Proposal],
) -> bool {
    coordination_pending(completion, edits, acks)
        || desired.is_none_or(|source| !binding.ready(source))
}

pub fn propose_ordinary(
    binding: &mut Binding,
    mut proposal: Proposal,
    completion: &Completion,
    edits: &[LocalEdit],
    acks: &[Proposal],
) -> Result<(), String> {
    proposal.request.selection = None;
    proposal.request.completion_precondition = None;
    binding.propose(proposal, coordination_pending(completion, edits, acks))
}

pub fn propose_insertion(
    binding: &mut Binding,
    insertion: &Insertion,
    edits: &[LocalEdit],
    acks: &[Proposal],
) -> Result<Option<u64>, String> {
    let mut request = binding.output.clone();
    request.text = insertion.text.clone();
    request.selection = Some(insertion.selection);
    binding.propose_completion(
        Proposal {
            request,
            source: insertion.scope.source.clone(),
            authority_request: insertion.scope.request,
            observed_context: None,
            predecessor: None,
        },
        &(
            insertion.scope.source.clone(),
            insertion.scope.snapshot.clone(),
            insertion.scope.adopted,
        ),
        !edits.is_empty() || !acks.is_empty(),
    )
}

/// The event coordinator used by the mounted callback; captures real edits and
/// exact Adopted proofs before any worker admission can retire their custody.
pub fn coordinate_native_event(
    binding: &mut Binding,
    event: &EditorEvent,
    completion: &mut Completion,
    edits: &mut Vec<LocalEdit>,
    acks: &mut Vec<Proposal>,
) -> Effects {
    let (effects, edit) = capture_native_event(binding, event);
    if let Some(completed) = completion_adoption(completion, &effects) {
        completion.adopted_scope(
            completed.source.clone(),
            event.current.clone(),
            event.request_id.expect("correlated adoption"),
        );
        enqueue_local_edit(edits, completed);
    }
    if event.kind == EventKind::Rejected
        && completion
            .insertion
            .as_ref()
            .is_some_and(|insert| insert.proposal == event.request_id)
    {
        if let Some(id) = event.request_id {
            binding.retire_completion(id);
        }
        completion.insertion = None;
    }
    if let Some(edit) = edit {
        enqueue_local_edit(edits, edit);
    }
    if let Some(proposal) = &effects.adopted
        && proposal.source.key.is_some()
    {
        acks.push(proposal.clone());
    }
    effects
}

/// The pinned edit can leave the queue only through exact EditAck/model proof.
/// Inactive A needs no selected/current A row to release the accepted handoff.
fn settle_completion(completion: &mut Completion, edits: &[LocalEdit]) {
    if completion.insertion.as_ref().is_some_and(|insert| {
        insert.confirmed
            && insert.version != 0
            && !edits
                .iter()
                .any(|edit| edit.pinned_completion && edit.source == insert.scope.source)
    }) {
        completion.insertion = None;
    }
}

fn enqueue_local_edit(edits: &mut Vec<LocalEdit>, captured: LocalEdit) {
    if !captured.pinned_completion
        && let Some(last) = edits.last_mut().filter(|edit| {
            !edit.pinned_completion && edit.version == 0 && edit.source == captured.source
        })
    {
        *last = captured;
    } else {
        edits.push(captured);
    }
}

/// Actual correlated adoption is the sole input-to-worker transition. Binding
/// already validates the entire proposal before exposing Effects::adopted.
fn completion_adoption(completion: &mut Completion, effects: &Effects) -> Option<LocalEdit> {
    let insertion = completion.insertion.as_mut()?;
    let proposal = effects.adopted.as_ref()?;
    if insertion.confirmed
        || insertion.proposal != Some(proposal.request.request_id)
        || insertion.scope.source != proposal.source
    {
        return None;
    }
    insertion.confirmed = true;
    let mut edit = LocalEdit::capture(proposal.source.clone(), proposal.request.text.clone())?;
    edit.pinned_completion = true;
    Some(edit)
}

/// Retire only the exact edit the worker actually applied. An inactive owner
/// needs no current session row; a visible owner additionally waits for the
/// rebased model before removing the overlay. Unmatched/obsolete ACKs grant
/// nothing, and failed/mailbox-only edits have no success proof to consume.
fn retire_applied_edits(
    edits: &mut Vec<LocalEdit>,
    acks: &mut Vec<EditAck>,
    edit_version: impl Fn(&SessionKey) -> Option<u64>,
) {
    acks.retain(|ack| {
        let Some(index) = edits.iter().position(|edit| {
            edit.version != 0
                && edit.version == ack.version
                && edit.key == ack.key
                && edit.slot == ack.slot
                && edit.binding == ack.binding
                && edit.restoration == ack.restoration
        }) else {
            return false;
        };
        if edit_version(&ack.key).is_some_and(|observed| observed < ack.version) {
            return true;
        }
        edits.remove(index);
        false
    });
}

/// Shared bridge-to-view-state intent seam. Neither model selection nor service
/// observation participates in identifying a locally captured native edit.
fn capture_native_event(
    binding: &mut Binding,
    event: &EditorEvent,
) -> (Effects, Option<LocalEdit>) {
    let mut effects = binding.receive(event);
    let edit = effects
        .edit
        .take()
        .and_then(|(source, text)| LocalEdit::capture(source, text));
    (effects, edit)
}

#[cfg(test)]
mod tests;
