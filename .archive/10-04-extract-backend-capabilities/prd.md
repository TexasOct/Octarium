# Extract backend services and UI capabilities

Status: **accepted / completed**. The user accepted B5 after the Main integration,
contract alignment and final Backend test repairs. B1–B5 are now accepted; see
the [accepted criteria below](#acceptance-criteria). Research artifacts are
excluded from this archive and commit at the user's request; historical research
references remain historical and are not restored.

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
- B5-T: Centralize the eight existing local test-support sources in one dedicated `octarium-test-support` workspace member. Existing feature consumers import it only through dev-dependencies and cfg(test); preserve every fixture assertion, original identity/chronology and the two distinct initialization sequences. Keep private owner test probes local, protect GPUI-free headless graphs and exclude support from production normal/build consumer graphs. See the [source-backed extraction plan](./research/test-support-extraction-plan.md). This scope added support after the seventeen-member checkpoint; current metadata observes19 after concurrent framework registration. Desktop remains the sole default.

## Acceptance Criteria

The user accepted B1–B4 based on long-term product use: "B1、B2、B3、B4目前我们的长期使用下已经完善且无异常，现在开始完成B5". Their checked status records user acceptance. Existing automated receipts, failures and their original source limits remain unchanged; this statement does not relabel old failed commands as passing.

- [x] AC-B1: A headless harness performs the same service operations exercised by the local desktop, including request acceptance/completion, queue rejection, cancellation and snapshot/subscription handoff.
- [x] AC-B2: Removing a GPUI panel cannot orphan backend lifecycle work. During A → B and None selection, A continues starting/streaming/settling with its original identities, requests and complete output without foreground frames. Returning to A restores current state; subscription overflow, natural exit and failed stops cause no false completion or command replay. Cover AC-B2-K1 through AC-B2-K3 in the retention design.
- [x] AC-B3: Actual desktop workspace navigation switches directly and never asks to stop active agents. A → B → A preserves dirty file/editor and composer state, layout and reading anchors; obsolete callbacks and failed target acquisition cannot alter another workspace. Explicit close/removal uses the existing dialog with no confirmation strip between header and dock; Cancel/Escape preserves tasks, while confirmation releases only validated owners. Shutdown includes hidden workspaces and preserves one deadline. The workspace loading placeholder stays until all initial session loads settle, with empty/error/stale-result behavior covered. Prior first-prompt/generation and explicit teardown regressions pass; cover AC-B3-K1 through AC-B3-K8.
- [x] AC-B4: Existing metadata migrates with appearance/locale/layout/drafts and workspaces/history preserved, with rollback-readable input retained. Interrupted migration, failed writes, repeated startup and unavailable selected workspaces preserve the source and do not partially hydrate state.
- [x] AC-B5: UI capability crates use the service API rather than concrete transport; the package graph remains acyclic and backend builds exclude GPUI. Accepted by the user after integration, current-contract alignment and Main Backend regression (747 passed, 0 failed).

## Out of scope

- Network messages/listeners, TLS/QUIC/SSH dependencies and remote retention policy activation.
- A local daemon or agent survival after application exit, a new background-task dashboard, or automatic eviction of running agents to admit a workspace.
- Replaying accepted Pi commands, rewriting Pi session JSONL, changing local close decisions, or syncing unsubmitted editor/composer drafts through backend.
- Keeping the old v3 application synchronized with changes made after migration. Rollback preserves the original input snapshot; it is not a bidirectional downgrade protocol.
- Native desktop operations without explicit authorization. Automated TestPlatform evidence and actual OS interaction remain separately identified.

## Technical notes

- The source-backed B5 decomposition scope, seventeen-package target, interface prerequisites and verification plan are recorded in [the complete crate decomposition plan](./research/b5-complete-crate-decomposition-plan.md). The user's finer UI responsibility request is specified in [the UI ownership and editing plan](./research/b5-fine-grained-ui-plan.md), including feature-owned state, narrow AppView composition and the common-change editing map. These planning checkpoints are superseded for task status by the accepted delivery above; B1–B5 behavior remains protected.
- Use nonblocking service request handles and bounded subscriptions over the existing standard-library worker/channel model. Backend owns execution and receipts for retained workspace scopes; GPUI owns view projections and subscription adapters. No async runtime dependency is required.
- Preserve Stop and Close/Cancel for explicit close, exact generation acknowledgements, 300 ms persistence coalescing, and the single finalization deadline. Ordinary workspace selection has no session preparation or stop decision. Dialog routing and dismissal rules are defined in section 3 of the retention design; component removal alone does not establish backend retention.
- Keep appearance, locale, layout, ordering, selection pointers and unsubmitted drafts client-owned. Backend owns workspace/project registries, session authority and contained file operations.
- Publish the new client/backend metadata only after both documents are durable, while retaining the original v3 document and draft input. Preserve retired-version, containment and quarantine rules.
- Establish narrow feature interfaces before moving their crates. Application UI composes those handles; Workspace UI owns navigation/Dock and accepts neutral panel registrations. Leaf features do not depend on Application UI, Workspace UI or desktop.

The service responsibilities and B0 contract are detailed in `design.md`.
The [2026-10-15 task review](../../docs/plans/maintenance-2026-10-15.md) predates the user's
B1–B4 acceptance above. Its bounded runtime/storage/retention receipts and limits
remain historical evidence. B5 is now accepted under the current typed contracts;
historical failed commands retain their actual outcomes. Further logic/UI crates and multi-Agent
drivers are recorded in [the parent planning supplement](../../docs/plans/10-04-workspace-remote-refactor/research/modular-multi-agent-direction.md);
they do not expand this task's existing implementation authority.
The application-retention design and acceptance mapping are in
[workspace agent retention](./research/workspace-agent-retention-design.md).
The task is completed by user acceptance. The user previously approved the selection/lifetime
and dialog implementation and added the loading requirement on 2026-10-12.
Historical bounded acceptance does not establish these new behaviors. The current
component ownership and delivery plan are in
[the implementation scope](./research/workspace-retention-implementation.md).
