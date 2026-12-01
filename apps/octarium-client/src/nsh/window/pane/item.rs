//! Canonical pane resource identity. View rendering and selection stay in the
//! dock; window state owns the exact identity used by placement and persistence.
use octarium_domain::workspace::WorkspaceFileId;
use octarium_ui_surface::window::resource::ResourceKey;

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub(crate) enum PaneItem {
    Session(octarium_api::SessionKey),
    File(WorkspaceFileId),
    Terminal(u64),
}

impl PaneItem {
    pub(crate) fn session(key: octarium_api::SessionKey) -> Self {
        Self::Session(key)
    }

    pub(crate) fn file(file: WorkspaceFileId) -> Self {
        Self::File(file)
    }

    pub(crate) fn terminal(request: u64) -> Self {
        Self::Terminal(request)
    }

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

    /// The session payload, when this is a session item.
    pub(crate) fn as_session(&self) -> Option<&octarium_api::SessionKey> {
        match self {
            Self::Session(key) => Some(key),
            _ => None,
        }
    }

    /// The file payload, when this is a file item.
    pub(crate) fn as_file(&self) -> Option<&WorkspaceFileId> {
        match self {
            Self::File(file) => Some(file),
            _ => None,
        }
    }

    /// The terminal payload, when this is a terminal item.
    pub(crate) fn as_terminal(&self) -> Option<u64> {
        match self {
            Self::Terminal(request) => Some(*request),
            _ => None,
        }
    }

    /// The kind-specific identity, opaque to registries.
    pub(crate) fn resource_key(&self) -> ResourceKey {
        match self {
            Self::Session(key) => ResourceKey::new(
                "session",
                serde_json::to_string(key).expect("session identity is serializable"),
            ),
            Self::File(file) => ResourceKey::new("file", file.as_path().to_string_lossy()),
            Self::Terminal(request) => ResourceKey::new("terminal", request.to_string()),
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

#[cfg(test)]
mod tests {
    use octarium_domain::workspace::WorkspaceFileId;

    use super::*;

    #[test]
    fn resource_keys_are_kind_tagged_and_stable() {
        let first = PaneItem::File(WorkspaceFileId::new("src/a.rs").unwrap());
        let second = PaneItem::File(WorkspaceFileId::new("src/b.rs").unwrap());
        assert_eq!(first.resource_key(), first.resource_key());
        assert_ne!(first.resource_key(), second.resource_key());
        assert_eq!(first.resource_key().kind(), "file");
        assert_eq!(PaneItem::Terminal(7).resource_key().kind(), "terminal");
        assert_ne!(
            PaneItem::Terminal(7).resource_key().key(),
            PaneItem::Terminal(8).resource_key().key()
        );
    }
}
