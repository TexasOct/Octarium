//! One bounded original-operation receipt, retained until its source consumes it.
use std::sync::mpsc::{self, Receiver, SyncSender};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OperationId {
    pub mount: u64,
    pub generation: u64,
    pub epoch: u64,
    pub sequence: u64,
}

pub struct Applied {
    pub id: OperationId,
    pub result: Result<(), String>,
}

pub type AppliedResult = Receiver<Applied>;

pub(super) struct Completion {
    id: OperationId,
    sender: Option<SyncSender<Applied>>,
    pointer: Option<super::pointer::Settlement>,
}

impl Completion {
    pub(super) fn channel(id: OperationId) -> (Self, AppliedResult) {
        let (sender, receiver) = mpsc::sync_channel(1);
        (
            Self {
                id,
                sender: Some(sender),
                pointer: None,
            },
            receiver,
        )
    }

    pub(super) fn with_pointer(mut self, pointer: super::pointer::Settlement) -> Self {
        self.pointer = Some(pointer);
        self
    }

    pub(super) fn finish(mut self, result: Result<(), String>) {
        if let Some(pointer) = self.pointer.take() {
            pointer.finish(&result);
        }
        if let Some(sender) = self.sender.take() {
            let _ = sender.try_send(Applied {
                id: self.id,
                result,
            });
        }
    }
}

impl Drop for Completion {
    fn drop(&mut self) {
        let result = Err(
            "Terminal operation outcome is unknown: worker exited before completion; do not replay"
                .into(),
        );
        if let Some(pointer) = self.pointer.take() {
            pointer.finish(&result);
        }
        if let Some(sender) = self.sender.take() {
            let _ = sender.try_send(Applied {
                id: self.id,
                result,
            });
        }
    }
}

#[cfg(test)]
mod tests;
