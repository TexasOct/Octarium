//! Backend, session, settings and registry snapshot projections.
mod backend;
mod controls;
mod registry;
mod session;
mod settings;

pub use backend::{
    BackendSnapshot, ReleaseProgress, SessionDetailSubscription, SnapshotSubscription,
    ViewportSource,
};
pub use controls::{
    SettingAction, SettingChoice, SettingConnection, SettingControl, SettingsControls,
};
pub use registry::{RegistrySnapshot, RegistryVersion, SessionRecord};
pub use session::{
    EditorTextObservation, InputCapabilities, OpeningSnapshot, QueueItemSnapshot, ReadingWindow,
    SessionCommandInventory, SessionSnapshot,
};
pub use settings::{
    AgentOption, ModelOption, ProjectAgentSettings, SelectedModel, Selection,
    SessionSettingsAvailability, SettingsProgress, SettingsSnapshot, SettingsStage,
};
