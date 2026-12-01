//! Client-local persistence namespaces owned by `octarium-client`.
#[allow(
    dead_code,
    reason = "complete client_store contract retained while S3/S4 transitions callers"
)]
pub(crate) mod client_store;
