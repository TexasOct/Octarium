//! The local service's capability advertisement: one declaration shared by the
//! desktop host, the daemon and the tests.

/// Capacities, feature switches and lifetime policy of one local service.
pub fn desktop() -> octarium_api::Capabilities {
    // The queue capacities are non-zero compile-time constants; a `min` fallback
    // keeps this total without an infallible `expect`.
    let nonzero =
        |value: usize| std::num::NonZeroUsize::new(value).unwrap_or(std::num::NonZeroUsize::MIN);
    octarium_api::Capabilities {
        sessions: true,
        settings: true,
        extensions: true,
        files: true,
        file_save: true,
        workspace_registry: true,
        request_capacity: nonzero(crate::REQUEST_CAPACITY),
        subscription_capacity: nonzero(crate::SUBSCRIPTION_CAPACITY),
        lifetime: octarium_api::capabilities::LocalLifetimePolicy::desktop(),
    }
}
