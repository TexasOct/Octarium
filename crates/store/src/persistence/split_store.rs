//! Split-store lifecycle: activation, migration, runtime coordination and
//! finalization.
//!
//! These modules share the generation directory, the process write lock and the
//! shutdown ordering. Keeping them together prevents metadata, draft and
//! preference domains from depending on lifecycle internals.

pub(crate) mod activation;
pub(crate) mod coordinator;
pub(crate) mod finalization;
pub(crate) mod migration;
