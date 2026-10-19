# Panel and Window Hosting Framework

## Goal

Make a new feature page integrate through a project-owned UI crate instead of
requiring knowledge of scattered Dock, panel presentation and window wiring.
This parent task owns the requirements, target ownership/tree and cross-child
acceptance. The user approved the final planning summary with “直接开始” on
2026-10-18. C1 is active; later children follow the reviewed dependency gates.

## Confirmed Intent

- Extract reusable Panel and Window abstractions into an independent crate.
- Feature crates implement the project's integration contract to add pages.
- Develop requirements and an ordered migration plan before changing product code.
- The proposed implementation uses a substantive `minipi-ui-framework` crate;
  its design is subject to the final planning review.

## Confirmed Scope Decisions

- D1 — The user selected Window option A: standardize native Window/Root
  construction and close interfaces, adopt the existing main window, and verify
  secondary window construction through isolated tests. User-facing Open in new
  window, Dock detach/return and multi-window restart restoration are outside
  this delivery. This scope answer is not final implementation approval.
- D2 — The user selected migration option A: all existing Dock page types must
  adopt the common host before task acceptance: Session, Terminal, File,
  Subagents and individual Agent/child Stream. Session and Terminal are the
  first migration stage, not the final delivery scope.
- D3 — The user requires an explicit expected file tree in the execution plan to
  prevent agent drift. The target paths, migration map and stage ownership in
  `implement.md` are part of the reviewable contract.
- D4 — The user subsequently instructed: “先不兼容，我们逐渐的把其他的所有页面迁移过来，过程中还没迁移的先不做兼容处理”.
  Migrate pages directly to the new contract in stages. Do not build legacy host
  API compatibility facades for pages awaiting migration. Their original
  implementations may remain temporarily; all are retired after direct adoption.
  Existing saved-layout and retained-state requirements remain in scope.

## Background

- Existing Panel behavior/presentation come from locked GPUI Kit 0.7.0.
- Workspace hosting already retains a DockArea and a logical-key panel registry:
  `crates/minipi-workspace-ui/src/dock.rs:11` and
  `crates/minipi-workspace-ui/src/registration.rs:20`.
- Logical tab identity currently enumerates business-specific kinds in
  `crates/minipi-domain/src/workspace/identity.rs:202`.
- Existing native assembly and backend-capability extraction are in transition;
  this task must identify overlaps before assigning migration ownership. The
  owning B5 task is `10-04-extract-backend-capabilities`; its fine-grained UI
  plan places Dock in Workspace UI and global lifecycle in Application UI.
- See [source findings](./research/current-hosting-and-overlap.md) for current
  source anchors, overlapping tasks and stale spec-path limitations.

## Requirements

- R1 — A project-owned hosting contract supports adding a page by implementing
  its content and declared host capabilities, then registering it in application
  composition.
- R2 — Shared hosting owns registration, placement, focus routing, activation,
  close orchestration and restoration consistently across supported page types.
- R3 — Feature-specific resource acquisition, dirty-file decisions, runtime
  stop/release and persistence authority retain their canonical owners.
- R4 — Generic hosting must not depend on concrete Session, File, Terminal or
  Subagent UI crates. GPUI remains available for content implementation.
- R5 — Existing resource identity, retained entities, live layout changes and
  asynchronous close/restore correctness must survive migration.
- R6 — Deliver reusable Window hosting to D1's scope while retaining the existing
  main window's behavior and application-owned final shutdown coordination.
- R7 — Preserve existing valid persisted layouts and legacy panel names/payloads.
  Generic registration must admit new page kinds without requiring edits to a
  framework-owned business enum. New kinds must obey the existing persisted
  payload validation rules; an incompatible format change needs a separate
  explicit decision, not an incidental extraction change.
- R8 — Window roots initialize normal Kit/Root facilities in the correct order,
  preserve dialog and popup interaction, and keep platform chrome usable. A
  panel's activation, keyboard focus, mounting and resource lifetime are distinct.
- R9 — Complete D2's production migration and retire superseded generic host
  implementations. Sidebars and Settings remain their existing container types;
  they must remain usable without being forced into Dock Panel implementations.
- R10 — Follow D3's target file tree and owner map. Record source/test moves,
  remove old owners only after caller adoption, and detect duplicate host paths
  and forbidden dependencies. Material ownership changes require a revised plan
  before proceeding.

## Acceptance Criteria

- [ ] AC1 (R1, R4): A new sample page integrates through the public framework
  interface and application registration without editing framework dispatch
  branches for its business type.
- [ ] AC2 (R2, R5): Supported pages retain entity identity and local view state
  across selection and live layout operations; independent split activation and
  keyboard focus behavior remain correct.
- [ ] AC3 (R2, R3, R5): Accepted, cancelled and pending closes follow the
  feature's actual decision/settlement, and a stale close cannot remove a
  replacement instance.
- [ ] AC4 (R2, R5): Restore preserves supported saved layouts, unknown leaves
  and late resource placement without overwriting intervening user movement.
- [ ] AC5 (R6): The existing main window uses the shared construction/root/close
  interface. Isolated TestPlatform roots exercise secondary construction,
  independent focus/overlay state and pending/cancelled/accepted close callbacks
  without introducing user-facing secondary-window controls. These tests do not
  claim actual OS-window acceptance.
- [ ] AC6 (R4): Dependency checks show the generic framework does not depend on
  concrete feature UI implementations or backend/runtime ownership.
- [ ] AC7 (R7): Fixed legacy layout fixtures retain their schema and leaf payload
  values through conversion and restoration. A newly registered kind can save
  and restore through the declared codec; unsupported kinds retain their raw
  saved leaf and an actionable unavailable view.
- [ ] AC8 (R8): Painted normal Root-hosted controls exercise actual focus,
  popup/dialog and close callbacks. Native chrome checks are recorded separately
  by platform; unavailable checks remain explicitly unverified.
- [ ] AC9 (R9): All D2 page types open/select/close/restore through the shared
  registry/host. File dirty decisions, Subagents placement, child view-only close,
  Session drafts and Terminal cleanup retain their existing semantics. Persisted
  legacy codecs are permitted; legacy host API facades are not. Final acceptance
  requires one host engine after all pages have directly migrated (D4).
- [ ] AC10 (R10): Delivered paths and dependencies match the target tree and
  migration map, with every deviation documented. Original behavior tests retain
  assertion meaning; an adding-a-page guide demonstrates one registration path.

## Compatibility and Ownership Constraints

- B1–B4 user-accepted retention, draft, shutdown and storage behavior remains
  protected. Selecting/hiding/removing presentation is not execution shutdown.
- Keep the existing GPUI dependency resolution. The new interface may use GPUI
  types; renderer portability is not a requirement from the current request.
- Backend/domain/Pi remain GPUI-free. Neutral persisted layout values stay with
  their current data owner; the framework adapts live GPUI layout.
- Preserve original scoped backend/workspace bindings, exact instance checks,
  close cancellation, admitted cleanup obligations and shared shutdown deadlines.
- Existing feature state stays feature-owned. Framework factories request
  resources through injected feature/application callbacks; they do not create a
  second runtime, mutable transcript, file policy or persistence writer.
- Keep unknown-leaf JSON, current user placement and active indexes during late
  restore. Invalid input must not install a partial layout.

## Technical Notes and Entry Conditions

- New identity-only page kinds use the existing bounded `kind/id/path` envelope.
  Additional view state remains feature/client-owned. Registered factories may
  claim canonically validated future leaves; they do not confer backend
  authorization. See [codec compatibility](./research/codec-compatibility.md).
- [design.md](./design.md) defines the public contract and dependency direction.
  [implement.md](./implement.md) defines the authoritative target file tree,
  source-to-owner map, child order and verification gates.
- At execution entry, capture the actual dirty integration baseline and classify
  inherited assembly failures. Required host wiring repairs belong to the
  affected child; unrelated B5 service or feature work stays with B5. No green
  source baseline or product test pass is claimed by this planning task.
- All product scope questions are resolved and final-plan approval is recorded.
  The active C1 execution contract preserves the actual baseline and staged
  source ownership; later children start after their prerequisite deliveries.

## Out of Scope

- Dynamic third-party plugin loading and a public external plugin ABI.
- A renderer-independent replacement for GPUI.
- Unrelated visual redesign, remote protocol work or agent runtime changes.
- Incompatible saved-layout migration, new feature-state storage formats, new
  Git/preview functionality, and unrelated repairs or acceptance of the B5 task.
