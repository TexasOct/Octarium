//! Embedded Pi-only ECMAScript modules. Repository tools consume
//! the same canonical files; installed/runtime asset basenames remain stable.

pub(crate) const OFFLINE_SETTINGS: &str = include_str!("../assets/offline-settings.mjs");

pub(crate) const BRIDGE_ENTRY: &str = "app-bridge.mjs";
pub(crate) const SUBAGENTS_PRELOAD: &str = "subagents_preload.mjs";

/// One inventory drives both materialization and cleanup of the process lease.
/// Keep observer siblings together: the preload resolves them by import.meta.url.
pub(crate) const BRIDGE: &[(&str, &[u8])] = &[
    ("liveness.mjs", include_bytes!("../assets/liveness.mjs")),
    (
        "subagents_bridge.mjs",
        include_bytes!("../assets/subagents_bridge.mjs"),
    ),
    (
        SUBAGENTS_PRELOAD,
        include_bytes!("../assets/subagents_preload.mjs"),
    ),
    (
        "pi-subagents-monitoring.mjs",
        include_bytes!("../assets/pi-subagents-monitoring.mjs"),
    ),
    (
        "patch-pi-subagents-monitoring-current.mjs",
        include_bytes!("../assets/patch-pi-subagents-monitoring-current.mjs"),
    ),
    (
        "pi-subagents-monitoring-current.patch.json",
        include_bytes!("../assets/pi-subagents-monitoring-current.patch.json"),
    ),
    (BRIDGE_ENTRY, include_bytes!("../assets/app-bridge.mjs")),
];
