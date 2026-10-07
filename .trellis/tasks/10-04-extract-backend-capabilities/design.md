# Headless services and UI capabilities

## Boundary

Introduce `minipi-api` with no GPUI/network dependency. Backend implements LocalBackend and owns authoritative session execution, file operations and workspace services. UI controllers adapt snapshots/events and own view entities/tasks/subscriptions. Use bounded queues and explicit receipt/result/cancellation semantics.

```text
crates/
├── minipi-api/
│   ├── Cargo.toml
│   └── src/
│       ├── lib.rs
│       ├── backend.rs
│       ├── commands.rs
│       ├── queries.rs
│       ├── events.rs
│       ├── snapshots.rs
│       ├── capabilities.rs
│       └── error.rs
├── minipi-backend/
│   └── src/
│       ├── backend.rs
│       ├── sessions.rs
│       ├── sessions/
│       ├── files.rs
│       ├── files/
│       ├── workspaces.rs
│       ├── workspaces/
│       ├── persistence.rs
│       └── persistence/
├── minipi-sessions-ui/
├── minipi-files-ui/
├── minipi-workspace-ui/
└── minipi-ui/                      # only actual shared components/theme
```

The [parent target tree](../10-04-workspace-remote-refactor/design.md#later-target-tree) expands each UI capability's module entries and the desktop shell. All added members own manifests/tests.

## State and lifetime

Backend holds runtime generations, reservations, queues and process drains independent of panel lifetime. A local policy preserves current idle release/close behavior. Do not apply the future remote disconnect-retains-execution policy to local users implicitly.

Keep desktop appearance/locale/dock/tabs/focus/scroll/connection profiles and unsubmitted edits client-owned. Backend stores execution and workspace/file authority. Introduce stable BackendId and client keys `(BackendId, WorkspaceId, SessionId/FileId)`. Migrate `UiStateV3` once through versioned readers and retain rollback-readable original data.

Workspace UI composes file/session handles; those capabilities do not depend back on workspace or shell. Application shell composes features with little feature logic. Preserve GPUI weak-reference, task/subscription and event/frame contracts during extraction.

## Rollout and pending design

Deliver LocalBackend before any remote adapter, prove existing behavior with the same tests, then narrow UI feature interfaces and move crates. Resolve async API, metadata schema/rollback and feature-handle choices during this child's review from the accepted workspace. No HTTP/QUIC/SSH dependency is needed here.
