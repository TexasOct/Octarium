//! Client-owned presentation only. No resource authority or legacy document paths.
mod document;
mod layout;
mod writer;

#[cfg(test)]
pub use document::{Navigation, SettingsPatch, WindowId};
pub use document::{
    Patch, ProjectKey, ProjectListOrderIntent, ProjectOrderIntent, Revision, Selector, Versioned,
};
#[cfg(test)]
pub use layout::DockEdge;
pub use layout::{
    InspectorPage, LayoutEpoch, LayoutRecord, PaneId, PaneTree, RegionId, SplitAxis, SplitId, Tab,
    TabContent, TabId, WorkspaceLayout,
};
pub use writer::{ClientStore, FlushOutcome, PreparedClientStore};

#[cfg(test)]
mod tests;
