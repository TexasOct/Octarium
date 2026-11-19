//! Inspect only the in-memory original; transient results never undo a receipt.
use octarium_api::files::operations::{FileOperationIntent, FileOperationRecord};
use octarium_ui_files::view::new_file::{OriginalExecution, OriginalReceipt, can_check_original};

use super::*;
use crate::runtime::files::create::{RecoveryProgress, RecoveryTicket};

#[cfg(test)]
mod tests;

#[derive(Clone, Default, PartialEq, Eq)]
pub(in crate::nsh::window) struct Receipts {
    pub(in crate::nsh::window) original: Option<FileOperationIntent>,
    pub(in crate::nsh::window) receipt: Option<Box<FileOperationRecord>>,
    pub(in crate::nsh::window) observation: Option<FileCreateObservation>,
    pub(in crate::nsh::window) checking: bool,
    pub(in crate::nsh::window) error: Option<BackendError>,
}
pub(super) type Query = Rc<std::cell::RefCell<Option<RecoveryTicket>>>;

impl Receipts {
    pub(in crate::nsh::window) fn adopt(
        &mut self,
        progress: &Progress,
    ) -> Result<(), BackendError> {
        if let Some(intent) = &progress.original {
            intent.validate()?;
            if self.original.as_ref().is_some_and(|known| known != intent) {
                return Err(inconsistent(
                    "The receipt names another original submission",
                ));
            }
            self.original = Some(intent.clone());
        }
        if let Some(observation) = &progress.observation {
            if let FileCreateObservation::Record { record } = observation {
                record.validate()?;
                if self.original.as_ref() != Some(&record.intent) {
                    return Err(inconsistent(
                        "The receipt differs from the original submission",
                    ));
                }
                if let Some(previous) = &self.receipt {
                    if record.revision < previous.revision {
                        return Ok(());
                    }
                    if (record.revision == previous.revision || terminal(&previous.status))
                        && record != previous
                    {
                        return Err(inconsistent("The receipt changed its confirmed evidence"));
                    }
                }
                self.receipt = Some(record.clone());
            }
            self.observation = Some(observation.clone());
        }
        Ok(())
    }
}
fn terminal(status: &FileOperationStatus) -> bool {
    !matches!(
        status,
        FileOperationStatus::Prepared | FileOperationStatus::InFlight
    )
}
fn inconsistent(detail: &str) -> BackendError {
    BackendError::new(ErrorCode::Conflict, detail)
}
impl Naming {
    pub(super) fn completed(&self) -> bool {
        self.receipts.with_untracked(|r| {
            r.receipt
                .as_ref()
                .is_some_and(|r| matches!(r.status, FileOperationStatus::Completed { .. }))
        })
    }

    pub(super) fn has_original(&self) -> bool {
        self.receipts.with_untracked(|r| r.original.is_some())
    }
    pub(crate) fn check_visible(&self) -> Memo<bool> {
        let receipts = self.receipts;
        computed(move || receipts.with(|r| r.original.is_some()))
    }
    pub(crate) fn check_enabled(&self) -> Memo<bool> {
        let receipts = self.receipts;
        let report = self.report;
        let composing = self.composing;
        computed(move || {
            receipts.with(|r| {
                can_check_original(
                    composing.get(),
                    r.original.is_some(),
                    r.checking,
                    report.with(|r| r.execution.as_ref().is_some_and(|p| p.finished)),
                )
            })
        })
    }
    pub(super) fn receipt_status(
        &self,
        copy: ShellCopy,
        report: &Report,
    ) -> Option<(String, ColorRole)> {
        self.receipts
            .with(|receipts| receipts.status(copy, report.execution.as_ref()))
    }
}
impl Receipts {
    pub(in crate::nsh::window) fn status(
        &self,
        copy: ShellCopy,
        execution: Option<&Progress>,
    ) -> Option<(String, ColorRole)> {
        OriginalReceipt {
            has_original: self.original.is_some(),
            receipt: self.receipt.as_deref(),
            observation: self.observation.as_ref(),
            checking: self.checking,
            error: self.error.as_ref(),
            execution: execution.map(|p| OriginalExecution {
                finished: p.finished,
                error: p.error.as_ref(),
            }),
        }
        .status(copy)
    }
}
impl ViewState {
    pub(crate) fn check_file_receipt(&self) {
        let Some(file) = self.file_naming.get_untracked() else {
            return;
        };
        if !file.visible.get_untracked()
            || file.composing.get_untracked()
            || self.navigation_blocked()
            || !file.check_enabled().get_untracked()
        {
            return;
        }
        let mut next = file.receipts.get_untracked();
        let Some(original) = &next.original else {
            return;
        };
        let intent = original.clone();
        next.error = None;
        next.checking = true; // Reserve single-flight before mailbox admission.
        file.receipts.set(next);
        let result = self
            .connection
            .as_ref()
            .ok_or_else(|| {
                BackendError::new(ErrorCode::WorkerFailed, "The connection is unavailable")
            })
            .and_then(|connection| connection.inspect_file_create(intent));
        match result {
            Ok(ticket) => {
                *file.query.borrow_mut() = Some(ticket);
            }

            Err(error) => file.receipts.update(|r| {
                r.checking = false;
                r.error = Some(error);
            }),
        }
    }
}
impl Naming {
    pub(super) fn poll_receipts(&self, execution: Option<&Progress>) {
        let mut next = self.receipts.get_untracked();
        if let Some(execution) = execution
            && self
                .report
                .with_untracked(|report| report.execution.as_ref() != Some(execution))
            && let Err(error) = next.adopt(execution)
        {
            next.error = Some(error);
        }
        let progress = self.query.borrow().as_ref().map(RecoveryTicket::progress);
        let mut finished = false;
        match progress {
            Some(RecoveryProgress::Queued) | None => {}
            Some(RecoveryProgress::Refused(error)) => {
                next.error = Some(error);
                finished = true;
            }
            Some(RecoveryProgress::Inspecting(progress)) => {
                match next.adopt(&progress) {
                    Ok(()) => {
                        if let Some(error) = progress.error {
                            next.error = Some(error);
                        }
                    }
                    Err(error) => {
                        next.error = Some(error);
                        finished = true;
                    }
                }
                finished |= progress.finished;
            }
        }
        if finished {
            self.query.borrow_mut().take();
            next.checking = false;
        }
        if self.receipts.get_untracked() != next {
            self.receipts.set(next);
        }
    }
}
