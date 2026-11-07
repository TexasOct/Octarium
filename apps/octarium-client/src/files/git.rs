//! Daemon-backed Git jobs. Local process execution exists only in the migration harness.
mod remote;
pub(crate) use remote::DaemonGit;
#[cfg(feature = "legacy-test-support")]
mod legacy;
#[cfg(feature = "legacy-test-support")]
pub(crate) use legacy::LocalGit;
#[cfg(all(test, feature = "legacy-test-support"))]
mod tests;
