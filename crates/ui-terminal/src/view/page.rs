//! Typed semantic copy requests shared by the body and application shell.
use std::rc::Rc;

use crate::controller::{TerminalReceipt, TerminalState};
#[derive(Clone, Debug)]
pub enum TerminalPageText {
    Title,
    NotStarted,
    Starting,
    Running,
    Exited(Option<u32>),
    Closing,
    Closed,
    CloseFailed,
    Failed,
    Start,
    Attach,
    Resume,
    Close,
    Cancel,
    ConfirmCloseTitle,
    ConfirmCloseDetail,
    IdleDetail,
    AttachDetail,
    StartingDetail,
    EndedDetail,
    Unavailable,
    InputPaused,
    WaitingForInputOwner,
    WaitingForInputOperation,
    Error(String),
    Receipt(TerminalReceipt),
}
pub type TerminalPageCopy = Rc<dyn Fn(TerminalPageText) -> String>;
pub(super) fn state_copy(state: TerminalState, exit: Option<u32>) -> TerminalPageText {
    match state {
        TerminalState::Idle => TerminalPageText::NotStarted,
        TerminalState::Launching => TerminalPageText::Starting,
        TerminalState::Running => TerminalPageText::Running,
        TerminalState::Exited => TerminalPageText::Exited(exit),
        TerminalState::Closing => TerminalPageText::Closing,
        TerminalState::Closed => TerminalPageText::Closed,
        TerminalState::CloseFailed => TerminalPageText::CloseFailed,
        TerminalState::Failed => TerminalPageText::Failed,
    }
}
#[cfg(test)]
mod tests;
