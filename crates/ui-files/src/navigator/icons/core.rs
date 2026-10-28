//! Embedded fallback artwork for the Files tree.
//!
//! These seven SVGs are the only icons tracked by git. They come from the same
//! Atom Material Icons artwork and keep the tree readable when the generated,
//! untracked theme directory has not been installed on this machine.

/// The minimum icon set the tree can render without the on-disk theme.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub(super) enum CoreIcon {
    File,
    Folder,
    FolderOpen,
    Link,
    Loading,
    Warning,
    Error,
}

impl CoreIcon {
    #[cfg(test)]
    pub(super) const ALL: [Self; 7] = [
        Self::File,
        Self::Folder,
        Self::FolderOpen,
        Self::Link,
        Self::Loading,
        Self::Warning,
        Self::Error,
    ];

    pub(super) fn id(self) -> &'static str {
        match self {
            Self::File => "core/file",
            Self::Folder => "core/folder",
            Self::FolderOpen => "core/folder-open",
            Self::Link => "core/link",
            Self::Loading => "core/loading",
            Self::Warning => "core/warning",
            Self::Error => "core/error",
        }
    }

    pub(super) fn bytes(self) -> &'static [u8] {
        match self {
            Self::File => include_bytes!("../../../resources/atom-material-icons/core/file.svg"),
            Self::Folder => {
                include_bytes!("../../../resources/atom-material-icons/core/folder.svg")
            }
            Self::FolderOpen => {
                include_bytes!("../../../resources/atom-material-icons/core/folder-open.svg")
            }
            Self::Link => include_bytes!("../../../resources/atom-material-icons/core/link.svg"),
            Self::Loading => {
                include_bytes!("../../../resources/atom-material-icons/core/loading.svg")
            }
            Self::Warning => {
                include_bytes!("../../../resources/atom-material-icons/core/warning.svg")
            }
            Self::Error => include_bytes!("../../../resources/atom-material-icons/core/error.svg"),
        }
    }
}
