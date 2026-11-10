use nsh_core::prelude::*;
use serde::{Deserialize, Serialize};

mod host;

/// A caret/selection range in UTF-16 code units, as AppKit reports it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Selection {
    pub(crate) anchor: usize,
    pub(crate) head: usize,
}

impl Selection {
    pub(crate) fn collapsed(self) -> bool {
        self.anchor == self.head
    }
}

/// The observed editor state after an adoption.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct EditorSnapshot {
    pub(crate) text: String,
    pub(crate) selection: Selection,
    pub(crate) editable: bool,
}

/// A completion menu the editor must keep visible across an adoption.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct CompletionPrecondition {
    pub(crate) request_id: u64,
}

/// One immutable request: adopt this text, selection and editability.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct EditorRequest {
    pub(crate) request_id: u64,
    pub(crate) text: String,
    pub(crate) selection: Option<Selection>,
    pub(crate) completion_precondition: Option<CompletionPrecondition>,
    pub(crate) editable: bool,
    pub(crate) status: String,
    #[serde(with = "label")]
    pub(crate) accessibility_label: SharedString,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum EventKind {
    /// The editor adopted the request exactly.
    Adopted,
    /// The user edited the text.
    #[default]
    Changed,
    /// The editor refused the request (mismatch or disabled).
    Rejected,
    /// Setters ran but readback failed: this mount is terminally read-only.
    Quarantined,
}

/// One event from the editor: what it observed, and for which request.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub(crate) struct EditorEvent {
    pub(crate) kind: EventKind,
    pub(crate) request_id: Option<u64>,
    pub(crate) current: EditorSnapshot,
    pub(crate) source: Option<crate::nsh::ui::sessions::composer::binding::Source>,
    pub(crate) authority_request: Option<u64>,
    pub(crate) marked: bool,
}

/// One key the completion menu claims before the editor handles it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum CompletionKey {
    Up,
    Down,
    Accept,
    Dismiss,
    #[default]
    Other,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct CompletionEvent {
    pub(crate) key: CompletionKey,
    pub(crate) policy: CompletionPolicy,
}

/// A current menu's immutable native custody claim, not general key permission.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct CompletionPolicy {
    pub(crate) menu: u64,
    pub(crate) request: u64,
    pub(crate) source: crate::nsh::ui::sessions::composer::binding::Source,
    pub(crate) snapshot: EditorSnapshot,
}

/// Registers the retained app-local NSTextView adapter.
pub(crate) fn register(components: &nsh_platform_macos::Components) {
    host::register(components);
}

mod label {
    use super::*;
    pub(super) fn serialize<S: serde::Serializer>(
        value: &SharedString,
        serializer: S,
    ) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(value.as_ref())
    }
    pub(super) fn deserialize<'de, D: serde::Deserializer<'de>>(
        deserializer: D,
    ) -> Result<SharedString, D::Error> {
        String::deserialize(deserializer).map(Into::into)
    }
}
