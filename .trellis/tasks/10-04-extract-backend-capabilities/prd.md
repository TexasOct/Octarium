# Extract backend services and UI capabilities

## Goal

Make the workspace's execution and file capabilities usable through a headless
service boundary. Switching the selected workspace must preserve running agents,
with backend ownership independent of GPUI views and subscriptions.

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
- B2: Move execution start/poll/stop authority from GPUI controllers to an application-lifetime backend owner without losing generation, queue, receipt, release or dormant-start behavior. Retain execution for every opened workspace when it becomes hidden, unselected or loses its view subscriptions. Ordinary selection must not stop, abort, release, restart or replay agent work, invalidate pending operations, or depend on foreground frames to drain output.
- B3: Preserve file/editor drafts, layout and reading state across workspace selection. Ordinary selection directly retains resources and running tasks without a confirmation or opt-in keepalive setting. Explicit session close, project/workspace removal and application shutdown keep staged decisions and exact teardown, scoped to affected owners; shutdown includes hidden workspaces under one finalization deadline. Present session teardown confirmations through the existing dialog component and remove the confirmation strip between the workspace header and dock. Dialog cancellation preserves affected sessions; callbacks must identify their original workspace/session and operation.
- B3-L: Display a workspace loading placeholder while its initial session content is loading. Track the selected workspace's catalog/restore work and every session being opened or restored; show the dock only when those initial loads have settled. Loading is independent of ongoing agent output. Empty workspaces do not wait for sessions, failures expose actionable errors rather than an endless spinner, and stale completions cannot clear another workspace's loading state.
- B4: Separate desktop preferences/layout/drafts from backend workspace/session records using a reversible metadata migration. Preserve the original valid v3 input and drafts for older-version rollback; never activate a partially written split.
- B5: Scope resource identities by stable backend identity and retain feature-owned GPUI views, state, commands, dialogs and subscriptions.

## Acceptance Criteria

- [ ] AC-B1: A headless harness performs the same service operations exercised by the local desktop, including request acceptance/completion, queue rejection, cancellation and snapshot/subscription handoff.
- [ ] AC-B2: Removing a GPUI panel cannot orphan backend lifecycle work. During A → B and None selection, A continues starting/streaming/settling with its original identities, requests and complete output without foreground frames. Returning to A restores current state; subscription overflow, natural exit and failed stops cause no false completion or command replay. Cover AC-B2-K1 through AC-B2-K3 in the retention design.
- [ ] AC-B3: Actual desktop workspace navigation switches directly and never asks to stop active agents. A → B → A preserves dirty file/editor and composer state, layout and reading anchors; obsolete callbacks and failed target acquisition cannot alter another workspace. Explicit close/removal uses the existing dialog with no confirmation strip between header and dock; Cancel/Escape preserves tasks, while confirmation releases only validated owners. Shutdown includes hidden workspaces and preserves one deadline. The workspace loading placeholder stays until all initial session loads settle, with empty/error/stale-result behavior covered. Prior first-prompt/generation and explicit teardown regressions pass; cover AC-B3-K1 through AC-B3-K8.
- [ ] AC-B4: Existing metadata migrates with appearance/locale/layout/drafts and workspaces/history preserved, with rollback-readable input retained. Interrupted migration, failed writes, repeated startup and unavailable selected workspaces preserve the source and do not partially hydrate state.
- [ ] AC-B5: UI capability crates use the service API rather than concrete transport; the package graph remains acyclic and backend builds exclude GPUI.

## Out of scope

- Network messages/listeners, TLS/QUIC/SSH dependencies and remote retention policy activation.
- A local daemon or agent survival after application exit, a new background-task dashboard, or automatic eviction of running agents to admit a workspace.
- Replaying accepted Pi commands, rewriting Pi session JSONL, changing local close decisions, or syncing unsubmitted editor/composer drafts through backend.
- Keeping the old v3 application synchronized with changes made after migration. Rollback preserves the original input snapshot; it is not a bidirectional downgrade protocol.
- Native desktop operations without explicit authorization. Automated TestPlatform evidence and actual OS interaction remain separately identified.

## Technical notes

- Use nonblocking service request handles and bounded subscriptions over the existing standard-library worker/channel model. Backend owns execution and receipts for retained workspace scopes; GPUI owns view projections and subscription adapters. No async runtime dependency is required.
- Preserve Stop and Close/Cancel for explicit close, exact generation acknowledgements, 300 ms persistence coalescing, and the single finalization deadline. Ordinary workspace selection has no session preparation or stop decision. Dialog routing and dismissal rules are defined in section 3 of the retention design; component removal alone does not establish backend retention.
- Keep appearance, locale, layout, ordering, selection pointers and unsubmitted drafts client-owned. Backend owns workspace/project registries, session authority and contained file operations.
- Publish the new client/backend metadata only after both documents are durable, while retaining the original v3 document and draft input. Preserve retired-version, containment and quarantine rules.
- Establish public session/file feature handles before moving their crates. Workspace composes these handles; features do not depend on workspace or desktop.

The service responsibilities and B0 contract are detailed in `design.md`.
The application-retention design and acceptance mapping are in
[workspace agent retention](./research/workspace-agent-retention-design.md).
The existing task remains in progress. The user approved the selection/lifetime
and dialog implementation and added the loading requirement on 2026-10-12.
Historical bounded acceptance does not establish these new behaviors. The current
component ownership and delivery plan are in
[the implementation scope](./research/workspace-retention-implementation.md).
