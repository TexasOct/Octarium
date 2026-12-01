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

    /// The registered kind id for this identity.
    pub(crate) fn kind(&self) -> &'static str {
        match self {
            Self::Session(_) => "session",
            Self::File(_) => "file",
            Self::Terminal(_) => "terminal",
        }
    }

    /// The kind-specific identity, opaque to registries.
    pub(crate) fn identity(&self) -> &dyn std::any::Any {
        match self {
            Self::Session(key) => key,
            Self::File(file) => file,
            Self::Terminal(request) => request,
        }
    }
}
