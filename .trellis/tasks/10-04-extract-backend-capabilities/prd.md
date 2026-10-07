# Extract backend services and UI capabilities

## Goal

Make the workspace's execution and file capabilities usable through a headless service boundary while keeping desktop-local behavior compatible.

## Prerequisites

`10-04-split-cargo-workspace` must pass full acceptance first. Refresh these artifacts against its delivered package paths before this child is reviewed or started.

## Requirements

- B1: Expose commands, queries, state snapshots, capabilities, structured errors and subscriptions through a transport-independent service contract.
- B2: Move execution start/poll/stop authority from GPUI controllers to a headless owner without losing generation, queue, receipt, release or dormant-start behavior.
- B3: Preserve local file/editor and workspace/close semantics through an explicit local lifetime policy.
- B4: Separate desktop preferences/layout/drafts from backend workspace/session records using a reversible metadata migration.
- B5: Scope resource identities by stable backend identity and retain feature-owned GPUI views, state, commands, dialogs and subscriptions.

## Acceptance Criteria

- [ ] AC-B1: A headless harness performs the same service operations exercised by the local desktop.
- [ ] AC-B2: Removing a GPUI panel cannot orphan backend lifecycle work; subscription teardown and explicit stop behave as specified.
- [ ] AC-B3: The prior local regression suite, first-prompt parameters, generation checks and close/switch ordering pass.
- [ ] AC-B4: Existing metadata migrates with appearance/locale/layout/drafts and workspaces/history preserved, with rollback-readable input retained.
- [ ] AC-B5: UI capability crates use the service API rather than concrete transport; the package graph remains acyclic and backend builds exclude GPUI.

## Out of scope

- Network messages/listeners, SSH setup and remote retention policy activation.

## Decisions required before this child's implementation review

- Final async/subscription/cancellation interfaces and ownership of request receipts.
- Versioned client/backend metadata split and rollback policy.
- Exact feature public handles and local lifecycle policy preserving today's behavior.

These decisions await the accepted workspace; this child is not implementation-ready merely because artifacts exist.
