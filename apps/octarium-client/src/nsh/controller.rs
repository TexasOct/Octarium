//! Client coordination on the worker: connection, drafts, original requests and
//! transcript projection. No native views or reactive UI state live here.
//!
//! Grouped by responsibility: `connection` (worker-owned link and observation
//! intake), `draft` (session-local custody and delivery), `editor` (retained
//! workspace file buffers), `queue` (control and returned
//! work), `session` (projection transport), `agent` (selection), plus the
//! single-file `completion`, `permissions`, `preferences` and `files` owners.
//! `connection` composes these owners and publishes their immutable views.

pub(super) mod agent;
pub(super) mod completion;
pub(super) mod connection;
pub(super) mod draft;
pub(super) mod editor;
pub(super) mod files;
pub(super) mod git;
pub(super) mod permissions;
pub(super) mod preferences;
pub(super) mod queue;
pub(super) mod session;
