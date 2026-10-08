# Split the desktop into a Cargo workspace

## Goal

Deliver a six-package Cargo workspace that preserves the current desktop's local behavior and makes existing headless capabilities independently buildable and testable.

## Scope and prerequisites

This is the first implementation child of `10-04-workspace-remote-refactor`. No later child starts until this child's full acceptance passes. Obtain a fresh dirty-source/test baseline and approval of these artifacts before implementation.

## Requirements

- W1: Keep the desktop binary named `minipi-ui`, root launch usable, and dependencies resolved as in the current accepted baseline.
- W2: Establish the six owners described in `design.md`, with no GPUI dependency in domain/Pi/backend/i18n, including test/build edges.
- W3: Replace owned module entry files with `foo.rs`/`foo/` without changing module behavior.
- W4: Preserve local session startup, model/thinking selection, command/event order, retained state, release generations, workspace and native close policies.
- W5: Preserve file containment/save conflicts/drafts, metadata version and enum wire values, neutral dock data, i18n catalog contracts, and rendered Markdown/selection behavior.
- W6: Retain all source/resources/test assertions, including Node discovery and deferred rename compatibility coverage, at valid member paths.
- W7: Preserve unrelated work and avoid dependency upgrades or restoration of absent historical vendor files.

## Acceptance Criteria

- [ ] AC-W1: Metadata reports exactly six members and the expected binary/example; root launch and all-target checks succeed.
- [x] AC-W2: Headless dependency inventories exclude GPUI, and selected headless compile/tests succeed.
- [x] AC-W3: No owned `src/**/mod.rs` remains, and every prior source/test/resource has a destination without duplicates or missing module declarations.
- [x] AC-W4: Current local session, file, workspace/close, dock, Markdown and i18n assertions remain covered and pass against the baseline.
- [x] AC-W5: Node discovery runs with its declared prerequisite, normal/UI test builds resolve the test-only rename seam, and the native example compiles after relocation.
- [ ] AC-W6: Native launch/chrome/dock/dialog/editor/session checks have evidence; unavailable checks remain explicitly unverified.
- [x] AC-W7: Current lock resolution, version policies and unrelated staged/unstaged/untracked content are preserved.

Evidence and remaining gaps are recorded in [verification](./verification.md).
AC-W1's metadata, target configuration, root build and all-target compilation
passed; actual launch remains unverified alongside AC-W6. These unchecked native
items keep full child acceptance open.

## Out of scope

- Runtime-ownership changes, new Backend service contract, server/protocol/transport/SSH packages, and UI capability-crate extraction.
- Fixing unrelated behavior or changing current persistence format.

## Planning readiness

The current structural scope has no unresolved product choice. Fresh source/baseline verification and user review still precede `task.py start`. Backend/remote policy questions belong to later children.
