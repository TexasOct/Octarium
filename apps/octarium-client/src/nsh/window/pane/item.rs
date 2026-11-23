//! Canonical pane resource identity. View rendering and selection stay in the
//! dock; window state owns the exact identity used by placement and persistence.
use octarium_domain::workspace::WorkspaceFileId;

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub(crate) enum PaneItem {
    Session(octarium_api::SessionKey),
    File(WorkspaceFileId),
    Terminal(u64),
}

impl PaneItem {
    pub(super) fn is_session(&self) -> bool {
        matches!(self, Self::Session(_))
    }
}
