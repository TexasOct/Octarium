//! Client-owned presentation only. No resource authority or legacy document paths.
mod document;
mod layout;
mod writer;

pub use document::{
    Navigation, Patch, ProjectKey, ProjectListOrder, ProjectListOrderIntent, ProjectOrder,
    ProjectOrderIntent, Revision, Selector, Settings, SettingsPatch, Versioned, WindowId,
};
pub use layout::{
    DockEdge, InspectorPage, LayoutEpoch, LayoutRecord, PaneId, PaneTree, Region, RegionId,
    SplitAxis, SplitId, Tab, TabContent, TabId, WorkspaceLayout,
};
pub use writer::{
    ClientStore, FlushOutcome, PreparedClientStore, SaveStatus, SaveTicket, Watch, WriteFailure,
};

#[cfg(test)]
mod tests;
