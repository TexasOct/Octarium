//! Local validation and presentation for one captured file-create operation.
use std::{cell::Cell, time::Instant};

use octarium_api::{
    BackendError,
    files::operations::{FileCreateObservation, FileOperationRecord, FileOperationStatus},
};
use octarium_i18n::message::{MessageId, UiValue};
use octarium_ui_theme::style::ColorRole;

use super::FileCopy;
use crate::{
    TreeProjectionKey,
    browser::{FilesAction, FilesIntent, FilesScope},
};

#[cfg(test)]
mod tests;

pub fn valid_name(name: &str) -> bool {
    !name.is_empty()
        && name != "."
        && name != ".."
        && name.len() <= 255
        && !name
            .chars()
            .any(|c| c.is_control() || c == '/' || c == '\\')
}

pub fn can_edit(confirming: bool, ready_until: Option<Instant>) -> bool {
    !confirming && ready_until.is_some_and(|until| Instant::now() < until)
}

pub fn can_confirm(editable: bool, composing: bool, name: &str) -> bool {
    editable && !composing && valid_name(name)
}

pub fn can_check_original(
    composing: bool,
    has_original: bool,
    checking: bool,
    finished: bool,
) -> bool {
    !composing && has_original && !checking && finished
}

#[derive(Clone, Copy)]
pub enum NewFilePhase {
    Capturing,
    Ready,
    Pending,
    Finished,
}

impl NewFilePhase {
    pub fn status(
        self,
        copy: FileCopy,
        name: &str,
        error: Option<&BackendError>,
    ) -> (String, ColorRole) {
        if let Some(error) = error {
            return (
                copy.with(|i| {
                    i.borrow_mut().tr(
                        MessageId::FileCreateFailed,
                        &[("reason", UiValue::Text(error.to_string()))],
                    )
                }),
                ColorRole::Danger,
            );
        }
        let (id, role) = match self {
            Self::Ready if !name.is_empty() && !valid_name(name) => {
                (MessageId::FileCreateInvalid, ColorRole::Danger)
            }
            Self::Ready => (MessageId::FileCreateReady, ColorRole::Muted),
            Self::Pending => (MessageId::FileCreatePending, ColorRole::Muted),
            Self::Finished => (MessageId::FileCreateUnavailable, ColorRole::Warning),
            Self::Capturing => (MessageId::FileCreateCapturing, ColorRole::Muted),
        };
        (copy.with(|i| i.borrow_mut().tr(id, &[])), role)
    }
}

/// Presentation evidence supplied after the host pairs it with the exact original.
pub struct OriginalReceipt<'a> {
    pub has_original: bool,
    pub receipt: Option<&'a FileOperationRecord>,
    pub observation: Option<&'a FileCreateObservation>,
    pub checking: bool,
    pub error: Option<&'a BackendError>,
    pub execution: Option<OriginalExecution<'a>>,
}

pub struct OriginalExecution<'a> {
    pub finished: bool,
    pub error: Option<&'a BackendError>,
}

fn terminal(status: &FileOperationStatus) -> bool {
    !matches!(
        status,
        FileOperationStatus::Prepared | FileOperationStatus::InFlight
    )
}

impl OriginalReceipt<'_> {
    pub fn status(&self, copy: FileCopy) -> Option<(String, ColorRole)> {
        let execution = self.execution.as_ref();
        if execution.is_none() && !self.has_original {
            return None;
        }
        let tr = |id| copy.with(|i| i.borrow_mut().tr(id, &[]));
        let mut lines = Vec::new();
        let mut role = ColorRole::Muted;
        let status = self.receipt.map(|r| &r.status);
        lines.push(match status {
            Some(FileOperationStatus::Completed { .. }) => tr(MessageId::FileCreateCompleted),
            Some(FileOperationStatus::Refused { detail, .. }) => {
                role = ColorRole::Danger;
                copy.with(|i| {
                    i.borrow_mut().tr(
                        MessageId::FileCreateFailed,
                        &[("reason", UiValue::Text(detail.clone()))],
                    )
                })
            }
            Some(FileOperationStatus::Unknown { .. }) => {
                role = ColorRole::Warning;
                tr(MessageId::FileCreateUnknown)
            }
            _ => {
                if execution.is_none_or(|p| p.finished) {
                    role = ColorRole::Warning;
                    tr(MessageId::FileCreateUnknown)
                } else {
                    tr(MessageId::FileCreatePending)
                }
            }
        });
        // A later transient query never removes a confirmed terminal receipt.
        if let Some(observation) = self.observation {
            let notice = match observation {
                FileCreateObservation::Missing => Some(tr(MessageId::FileCreateMissing)),
                FileCreateObservation::Busy { detail } => {
                    Some(format!("{}\n{detail}", tr(MessageId::FileCreateBusy)))
                }
                // This is the latest observation's detail, not a replacement
                // for the original's strongest confirmed outcome above.
                FileCreateObservation::Unknown { detail } => Some(copy.with(|i| {
                    i.borrow_mut().tr(
                        MessageId::FileCreateFailed,
                        &[("reason", UiValue::Text(detail.clone()))],
                    )
                })),
                FileCreateObservation::Record { .. } => None,
            };
            if let Some(line) = notice {
                if !lines.contains(&line) {
                    lines.push(line);
                }
                if role != ColorRole::Danger {
                    role = ColorRole::Warning;
                }
            }
        }
        if self.checking {
            lines.push(tr(MessageId::FileCreateChecking));
        }
        if let Some(error) = self.error {
            lines.push(copy.with(|i| {
                i.borrow_mut().tr(
                    MessageId::FileCreateCheckFailed,
                    &[("reason", UiValue::Text(error.to_string()))],
                )
            }));
            if role != ColorRole::Danger {
                role = ColorRole::Warning;
            }
        }
        // A transport failure from the original execution is historical once a
        // later query durably confirms its terminal receipt.
        if !status.is_some_and(terminal)
            && let Some(error) = execution.and_then(|p| p.error)
        {
            lines.push(copy.with(|i| {
                i.borrow_mut().tr(
                    MessageId::FileCreateFailed,
                    &[("reason", UiValue::Text(error.to_string()))],
                )
            }));
            role = ColorRole::Warning;
        }
        Some((lines.join("\n"), role))
    }
}

/// A completed original spends the single refresh opportunity, even after navigation.
pub struct RefreshCreatedDirectory {
    intent: FilesIntent,
    spent: Cell<bool>,
}

impl RefreshCreatedDirectory {
    pub fn new(scope: FilesScope, parent: TreeProjectionKey) -> Self {
        Self {
            intent: FilesIntent {
                scope,
                key: parent,
                action: FilesAction::Refresh,
            },
            spent: Cell::new(false),
        }
    }

    pub fn after_completion(
        &self,
        completed: bool,
        is_current: impl FnOnce(&FilesScope) -> bool,
        refresh: impl FnOnce(FilesIntent),
    ) {
        if completed && !self.spent.replace(true) && is_current(&self.intent.scope) {
            refresh(self.intent.clone());
        }
    }
}
