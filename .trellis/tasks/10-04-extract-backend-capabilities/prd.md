# Extract backend services and UI capabilities

## Goal

Make the workspace's execution and file capabilities usable through a headless service boundary while keeping desktop-local behavior compatible.

## Prerequisites

The delivered source baseline is `main` at
`8c659c50b852fc8458f0c9f180022a932c3ae30b`: six Cargo packages, typed Pi wire
models and generated settings/i18n/theme names. Workspace automated acceptance
passed with 839 tests; the commit gate also passed 36 protocol and 30 Node tests.
The archived predecessor retains unverified AC-W1 native launch and AC-W6
native interactions. Its administrative completion is not full native acceptance.

Implementation requires approval of this refreshed plan and its entry policy:
use the accepted structural/automated baseline, follow the current Rust/GPUI
TestPlatform acceptance contract, and retain the predecessor's native gaps as
unverified. Do not activate another child or rewrite the archived acceptance.

Current source boundaries are recorded in
[the baseline review](./research/main-8c659c5-boundary-review.md).

## Requirements

- B1: Expose typed commands, queries, state snapshots, capabilities, structured errors and subscriptions through a transport-independent service contract. UI callers must not construct or interpret Pi wire payloads.
- B2: Move execution start/poll/stop authority from GPUI controllers to a headless owner without losing generation, queue, receipt, release or dormant-start behavior. Backend work must remain owned when a view subscription disappears.
- B3: Preserve local file/editor and workspace/close semantics through an explicit local lifetime policy.
- B4: Separate desktop preferences/layout/drafts from backend workspace/session records using a reversible metadata migration. Preserve the original valid v3 input and drafts for older-version rollback; never activate a partially written split.
- B5: Scope resource identities by stable backend identity and retain feature-owned GPUI views, state, commands, dialogs and subscriptions.

## Acceptance Criteria

- [ ] AC-B1: A headless harness performs the same service operations exercised by the local desktop, including request acceptance/completion, queue rejection, cancellation and snapshot/subscription handoff.
- [ ] AC-B2: Removing a GPUI panel cannot orphan backend lifecycle work; subscription teardown and explicit stop behave as specified. Stale generations, failed stops and subscription overflow cannot produce false completion or automatic command replay.
- [ ] AC-B3: The prior local regression suite, first-prompt parameters, generation checks and close/switch ordering pass.
- [ ] AC-B4: Existing metadata migrates with appearance/locale/layout/drafts and workspaces/history preserved, with rollback-readable input retained. Interrupted migration, failed writes, repeated startup and unavailable selected workspaces preserve the source and do not partially hydrate state.
- [ ] AC-B5: UI capability crates use the service API rather than concrete transport; the package graph remains acyclic and backend builds exclude GPUI.

## Out of scope

- Network messages/listeners, TLS/QUIC/SSH dependencies and remote retention policy activation.
- Replaying accepted Pi commands, rewriting Pi session JSONL, changing local close decisions, or syncing unsubmitted editor/composer drafts through backend.
- Keeping the old v3 application synchronized with changes made after migration. Rollback preserves the original input snapshot; it is not a bidirectional downgrade protocol.
- Native desktop operations without explicit authorization. Automated TestPlatform evidence and actual OS interaction remain separately identified.

## Technical notes

- Use nonblocking service request handles and bounded subscriptions over the existing standard-library worker/channel model. Backend owns execution and receipts; GPUI owns view projections and subscription adapters. No async runtime dependency is required.
- Preserve the local Stop and Close/Cancel decisions, exact generation acknowledgements, 300 ms persistence coalescing, and the single finalization deadline.
- Keep appearance, locale, layout, ordering, selection pointers and unsubmitted drafts client-owned. Backend owns workspace/project registries, session authority and contained file operations.
- Publish the new client/backend metadata only after both documents are durable, while retaining the original v3 document and draft input. Preserve retired-version, containment and quarantine rules.
- Establish public session/file feature handles before moving their crates. Workspace composes these handles; features do not depend on workspace or desktop.

The service responsibilities and B0 contract are detailed in `design.md`.
The task remains in planning until the refreshed final summary is approved.
