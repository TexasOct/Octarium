//! Preserve opaque Backend operation ownership across application polling.
mod owner;
mod registry;
mod terminal;
use std::time::Instant;

use octarium_api::{BackendError, BackendHandle, WorkspaceKey};
use octarium_ui_app::ports::{Poll, WorkspacePort};
pub use owner::{
    AcquirePoll as WorkspaceAcquirePoll, AcquireToken as WorkspaceAcquireToken,
    AdmissionToken as OwnerAdmissionToken, Binding as HostBinding, Owner,
};
pub use registry::Registry;
#[cfg(feature = "legacy-test-support")]
pub use terminal::LocalTerminalFactory;
pub use terminal::{LocalTerminalRuntime, ScopedTerminalFactory};

use crate::OwnerShutdownPoll;

pub struct LocalWorkspaces(pub Owner);
fn shutdown_poll(poll: OwnerShutdownPoll) -> Poll<()> {
    match poll {
        OwnerShutdownPoll::Pending => Poll::Pending,
        OwnerShutdownPoll::Complete => Poll::Ready(()),
        OwnerShutdownPoll::Failed(error) => Poll::Failed(error),
    }
}
impl WorkspacePort for LocalWorkspaces {
    type AcquireToken = WorkspaceAcquireToken;
    type AdmissionToken = OwnerAdmissionToken;
    type Binding = HostBinding;
    fn acquire_workspace(
        &mut self,
        workspace: WorkspaceKey,
    ) -> Result<Self::AcquireToken, BackendError> {
        self.0.acquire_workspace(workspace)
    }
    fn poll_workspace(
        &mut self,
        token: &Self::AcquireToken,
    ) -> Result<Poll<(Self::Binding, BackendHandle)>, BackendError> {
        self.0.poll_workspace(token).map(|poll| match poll {
            WorkspaceAcquirePoll::Pending => Poll::Pending,
            WorkspaceAcquirePoll::Ready { binding, handle } => Poll::Ready((binding, handle)),
            WorkspaceAcquirePoll::Failed(error) => Poll::Failed(error),
        })
    }
    fn workspace_tokens(&self) -> Vec<Self::AcquireToken> {
        self.0.workspace_tokens()
    }
    fn hold_shutdown_admission(
        &mut self,
        deadline: Instant,
    ) -> Result<Self::AdmissionToken, BackendError> {
        self.0.hold_shutdown_admission(deadline)
    }
    fn cancel_shutdown_admission(&mut self, token: &Self::AdmissionToken) -> bool {
        self.0.cancel_shutdown_admission(token)
    }
    fn begin_workspace_retirement(
        &mut self,
        token: &Self::AcquireToken,
        deadline: Instant,
    ) -> Result<(), BackendError> {
        self.0.begin_workspace_retirement(token, deadline)
    }
    fn poll_workspace_retirement(
        &mut self,
        token: &Self::AcquireToken,
    ) -> Result<Poll<()>, BackendError> {
        self.0.poll_workspace_retirement(token).map(shutdown_poll)
    }
    fn begin_shutdown_until(&mut self, deadline: Instant) -> Result<(), BackendError> {
        self.0.begin_shutdown_until(deadline)
    }
    fn poll_shutdown(&mut self) -> Result<Poll<()>, BackendError> {
        self.0.poll_shutdown().map(shutdown_poll)
    }
    fn shutdown_workers_pending(&self) -> bool {
        self.0.shutdown_workers_pending()
    }
}
