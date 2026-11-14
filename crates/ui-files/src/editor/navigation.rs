//! Single-owner, two-phase navigation. Preparing a buffer never activates it.
//! A ticket owns its receipt until acknowledged/dropped; there is no global drain.
use octarium_sync::PoisonExt;

use super::*;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OpenedFile {
    pub file: WorkspaceFileId,
    pub incarnation: u64,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OpenReceipt {
    pub token: u64,
    pub scope: FilesScope,
    pub requested: WorkspaceFileId,
    pub result: Result<OpenedFile, String>,
}
/// Not Clone: one App intent owns the outcome. Drop cancels navigation only,
/// never a document, shared edits or an admitted source write.
pub struct OpenTicket {
    pub token: u64,
    pub scope: FilesScope,
    pub requested: WorkspaceFileId,
    pub(super) state: Arc<Mutex<TicketState>>,
}
pub(super) struct TicketState {
    pub alive: bool,
    pub receipt: Option<OpenReceipt>,
}
impl OpenTicket {
    pub fn receipt(&self) -> Option<OpenReceipt> {
        self.state.lock_or_recover().receipt.clone()
    }
}
impl Drop for OpenTicket {
    fn drop(&mut self) {
        let mut state = self.state.lock_or_recover();
        state.alive = false;
        state.receipt = None;
    }
}
/// Once activation is admitted it is not replayed or cancelled. Its unique
/// owner observes the actor's exact scope/incarnation decision before publishing
/// placement. The App holds its navigation reservation until this result.
pub(super) type ActivationState = Arc<Mutex<Option<Result<(), String>>>>;
pub struct ActivationTicket(pub(super) ActivationState);
impl ActivationTicket {
    pub fn result(&self) -> Option<Result<(), String>> {
        self.0.lock_or_recover().clone()
    }
}
pub(super) struct PreparedOpen {
    pub token: u64,
    pub scope: FilesScope,
    pub requested: WorkspaceFileId,
    pub state: std::sync::Weak<Mutex<TicketState>>,
}
impl PreparedOpen {
    pub fn complete(self, result: Result<OpenedFile, String>) {
        if let Some(state) = self.state.upgrade() {
            let mut state = state.lock_or_recover();
            if state.alive {
                state.receipt = Some(OpenReceipt {
                    token: self.token,
                    scope: self.scope,
                    requested: self.requested,
                    result,
                });
            }
        }
    }
}
