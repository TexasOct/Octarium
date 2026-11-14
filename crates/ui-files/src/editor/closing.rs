//! Exact close receipts survive editor detachment and document retirement.
#[cfg(test)]
mod tests;
use std::sync::{Arc, Mutex};

use octarium_sync::PoisonExt;

use super::{Editor, EditorAction};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CloseStatus {
    Pending,
    DecisionRequired,
    Closed,
    Cancelled,
    Failed(String),
}

#[derive(Clone)]
pub struct FileClose(pub(super) Arc<Mutex<CloseStatus>>);
impl FileClose {
    pub fn status(&self) -> CloseStatus {
        self.0.lock_or_recover().clone()
    }
    pub fn decide(&self, editor: &Editor, action: EditorAction) -> Result<(), String> {
        if !matches!(
            action,
            EditorAction::SaveAndClose | EditorAction::DiscardAndClose | EditorAction::CancelClose
        ) {
            return Err("Not a file close decision".into());
        }
        let mut status = self.0.lock_or_recover();
        if *status != CloseStatus::DecisionRequired {
            return Err("File is not awaiting a close decision".into());
        }
        editor.send(super::Command::CloseDecision(self.clone(), action))?;
        *status = CloseStatus::Pending;
        Ok(())
    }
    pub(super) fn set(&self, status: CloseStatus) {
        *self.0.lock_or_recover() = status;
    }
}

pub(super) struct TrackedClose {
    pub file: octarium_domain::workspace::WorkspaceFileId,
    pub incarnation: u64,
    pub scope: crate::browser::FilesScope,
    pub execute: super::Execute,
    pub receipt: FileClose,
    pub decision_submitted: bool,
}
