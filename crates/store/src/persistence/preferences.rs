//! Client-owned preference document and its detached daemon-backed projection.

pub(super) mod client_store;

pub use self::client_store::{
    CapturedClientWorkspaceRemoval, ClientNavigation, ClientPreferenceError, ClientPreferenceStore,
    ClientPreferences, ClientRemovalFailure, ClientWorkspaceRemoval, FileLanguagePatch,
};
