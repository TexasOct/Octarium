//! Workspace observation ownership. In-process composition is a migration-test fixture only.
#[cfg(feature = "legacy-test-support")]
mod legacy;
#[cfg(feature = "legacy-test-support")]
pub use legacy::*;
#[cfg(not(feature = "legacy-test-support"))]
mod remote;
#[cfg(not(feature = "legacy-test-support"))]
pub use remote::*;
