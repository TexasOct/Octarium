# Backend capability implementation ownership

The user approved the refreshed plan with `开始进行实施`. The existing task is
active on `refactor/backend-capabilities`, based on `main` commit `8c659c5`.
Baseline source/index/task snapshots and the verified bundle are under
`/Users/texas/Workspace/.minipi-ui-recovery/backend-capabilities-start-9ti0v4nl/`.

## Topology

This is multi-seam work: API admission/subscriptions, runtime authority, storage
migration and three UI feature trees have independently testable contracts.
Give each component an exclusive bounded stage and durable handoff. Run stages
serially in `/Users/texas/Workspace/minipi-ui`; at most one writer and one Cargo
process own this checkout at a time. This preserves the reviewed planning
edits without requiring an unapproved checkpoint commit for managed worktrees.
The parent does not edit product files while a stage is active.

| Stage | Exclusive contract / files | Authority | Gate and handoff | Independence |
| --- | --- | --- | --- | --- |
| B0-A | New `crates/minipi-api`; selected neutral domain DTOs if required; root member/local lock registration; API contract note | Working-tree implementation only | Focused API checks plus fresh B0 check; frozen public signatures/schema/feature handle contracts | Establishes the interface all consumers must use |
| B1-E | `minipi-backend` runtime adapter/service/session worker modules and their tests | Working-tree implementation only | Headless lifecycle tests and exact request/generation receipts | Runtime authority without UI handoff or storage activation |
| B1-M | Backend persistence/files/workspaces adapters; desktop client state/migration implementation and tests | Working-tree implementation only | Migration/file/workspace tests; retained input and activation failure proof | Storage authority independent of runtime drivers |
| B2-L | LocalBackend composition, desktop bootstrap and existing UI adapters, shared activation | Integration-only working-tree edits | Existing desktop on the API; dormant startup, receipts and two-phase teardown tests; fresh integrated check | Integrates delivered runtime/storage contracts before moving UI |
| B3-S | Sessions feature tree/test moves and `minipi-sessions-ui`; necessary local registration | Working-tree implementation only | Session view/routing/selection/Markdown/subscription tests and assertion move inventory | Session feature ownership |
| B3-F | Files feature tree/test moves and `minipi-files-ui`; necessary local registration | Working-tree implementation only | File/editor/draft/save/conflict/close tests and assertion move inventory | File feature ownership |
| B4-W | Workspace feature crate, desktop shell/settings composition, common UI/theme registrations and fixture wiring | Integration-only working-tree edits | Acyclic feature handles, focus/dock/switch/close tests and full check | Composes delivered feature handles |
| B5-G | Whole task diff/evidence; live spec contracts | Check/fix working tree, then independent read-only review | Complete workspace/Node checks, source fingerprints, retained original assertions and explicit AC mapping | Establishes task acceptance after integration |

All stages read current task artifacts and applicable specs completely. UI specs
exceeding automatic injection limits must be loaded from their original source.
All prose uses the installed Humanizer skill in embedded mode. Source edits use
`apply_patch`. Children implement/review directly and do not spawn more children.

## Authority and recovery

Stages may modify only their source seam and necessary integration registrations;
consumer or contract changes outside that seam are escalated to the parent.
No staging, commits, pushes, task archival, branch switches or remote protocol
implementation are delegated. User-owned data is not a test fixture; migration
tests use isolated directories. Native OS interaction remains unverified.

Reports and command logs use managed subagent artifacts. Each handoff names the
changed files, frozen contracts, actual command exits, new test identities,
remaining requirements and source/data limits. A failing or incomplete gate
stops downstream execution. Preserve the diff and exact run state before
same-protocol recovery; never replace a failed lane through another CLI mode.
