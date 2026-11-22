//! The retained keyless editor for Local Draft. The client owns the document,
//! restore/reset admission, attachment intake and first-send receipts.

use std::{cell::RefCell, rc::Rc};

use nsh_core::prelude::*;
use octarium_domain::session::DraftMode;

use super::{
    binding::{Binding, Proposal, Source},
    protocol::{AttachmentPaste, EditorMeasure, EditorRequest, Selection},
    view::{SourceEditor, SourceEditorEvent},
};

/// One editor owner per retained Local Draft page. Copying this handle shares
/// its binding; it does not create another native input.
#[derive(Clone, Copy)]
pub struct LocalDraftEditor {
    owner: Signal<Rc<RefCell<Owner>>>,
    measurement: Signal<Option<EditorMeasure>>,
}

struct Owner {
    source: Source,
    binding: Binding,
}

impl Owner {
    fn restore_text(&mut self, text: String, accessibility_label: &str) -> bool {
        let before = self.binding.output.request_id;
        let mut source = self.source.clone();
        source.restoration = source.restoration.saturating_add(1);
        let end = text.encode_utf16().count();
        let proposal = Proposal {
            request: EditorRequest {
                text,
                selection: Some(Selection {
                    anchor: end,
                    head: end,
                }),
                editable: true,
                accessibility_label: accessibility_label.to_string().into(),
                ..EditorRequest::default()
            },
            authority_request: source.restoration,
            source: source.clone(),
            observed_context: None,
            predecessor: None,
        };
        if self.binding.propose(proposal, false).is_err()
            || self.binding.output.request_id == before
        {
            return false;
        }
        self.source = source;
        true
    }

    fn matches_paste(&self, paste: &AttachmentPaste) -> bool {
        self.binding.ready(&self.source)
            && self.binding.proposal().as_ref() == Some(&paste.proposal)
            && self
                .binding
                .latest_adopted_snapshot()
                .is_some_and(|(source, snapshot, editable)| {
                    editable && source == self.source && snapshot == paste.snapshot
                })
    }
}

impl LocalDraftEditor {
    pub fn new(text: String, accessibility_label: &str) -> Self {
        let mut owner = Owner {
            source: Source {
                key: None,
                slot: DraftMode::Prompt,
                binding: 1,
                restoration: 0,
            },
            binding: Binding::new(),
        };
        owner.restore_text(text, accessibility_label);
        Self {
            owner: signal_with(Rc::new(RefCell::new(owner)), SignalEquals::Never),
            measurement: signal(None),
        }
    }

    /// Propose caller-approved restored text (or a reset) on the same mount.
    /// `false` leaves the active transaction alone; nothing is queued behind IME
    /// or in-flight adoption. `true` is only scheduling, not native adoption.
    pub fn restore_text(self, text: String, accessibility_label: &str) -> bool {
        let mut installed = false;
        self.owner.update(|owner| {
            installed = owner.borrow_mut().restore_text(text, accessibility_label);
        });
        installed
    }

    /// True when either the committed draft `body` or the adopted editable
    /// IME snapshot currently holds non-whitespace text.
    pub fn has_sendable_text(self, body: &str) -> bool {
        if !body.trim().is_empty() {
            return true;
        }
        self.owner.with(|owner| {
            let owner = owner.borrow();
            owner.binding.owns_adopted_source(&owner.source)
                && owner.binding.latest_adopted_snapshot().is_some_and(
                    |(source, snapshot, editable)| {
                        editable
                            && source == owner.source
                            && !owner.binding.ready(&owner.source)
                            && !snapshot.text.trim().is_empty()
                    },
                )
        })
    }

    /// The current editable native snapshot must match the caller's body,
    /// or own the adopted editable source while composing in an IME.
    pub fn ready_for_send(self, text: &str) -> bool {
        self.owner.with(|owner| {
            let owner = owner.borrow();
            owner.binding.owns_adopted_source(&owner.source)
                && owner.binding.latest_adopted_snapshot().is_some_and(
                    |(source, snapshot, editable)| {
                        editable
                            && source == owner.source
                            && (!owner.binding.ready(&owner.source) || snapshot.text == text)
                    },
                )
        })
    }

    /// The current editable native snapshot must match the caller's body.
    /// The client combines this with its own first-send admission checks.
    pub fn ready_for_text(self, text: &str) -> bool {
        self.owner.with(|owner| {
            let owner = owner.borrow();
            owner.binding.ready(&owner.source)
                && owner.binding.latest_adopted_snapshot().is_some_and(
                    |(source, snapshot, editable)| {
                        editable && source == owner.source && snapshot.text == text
                    },
                )
        })
    }

    pub fn measurement(self) -> ReadSignal<Option<EditorMeasure>> {
        self.measurement.read_only()
    }

    /// Connect this owner to the shared native host, with no completion policy.
    /// Only correlated observations reach the callbacks. Publish the binding
    /// before effects, and the committed edit before releasing the IME pin.
    pub fn source(
        self,
        on_edit: impl Fn(String) + 'static,
        on_composition: impl Fn(bool) + 'static,
        on_error: impl Fn(String) + 'static,
        on_paste: impl Fn(AttachmentPaste) + 'static,
        on_send: impl Fn() + 'static,
    ) -> SourceEditor {
        SourceEditor {
            proposal: Rc::new(move || self.owner.with(|owner| owner.borrow().binding.proposal())),
            completion: Rc::new(|| None),
            event: Rc::new(move |event| match event {
                SourceEditorEvent::Editor(event) => {
                    let mut effects = Default::default();
                    self.owner
                        .update(|owner| effects = owner.borrow_mut().binding.receive(&event));
                    if let Some(error) = effects.error {
                        on_error(error);
                    }
                    if let Some((_, text)) = effects.edit {
                        on_edit(text);
                    }
                    if let Some((_, _, composing)) = effects.composition {
                        on_composition(composing);
                    }
                }
                SourceEditorEvent::AttachmentPaste(paste) => {
                    if self
                        .owner
                        .with_untracked(|owner| owner.borrow().matches_paste(&paste))
                    {
                        on_paste(*paste);
                    }
                }
                SourceEditorEvent::Measure(measure) => {
                    if measure.valid() && self.measurement.get_untracked() != Some(measure) {
                        self.measurement.set(Some(measure));
                    }
                }
                SourceEditorEvent::Completion(_) => {}
                SourceEditorEvent::Send(gesture) => {
                    if self
                        .owner
                        .with_untracked(|owner| owner.borrow().binding.matches_send(&gesture))
                    {
                        on_send();
                    }
                }
            }),
        }
    }
}

#[cfg(test)]
mod tests;
