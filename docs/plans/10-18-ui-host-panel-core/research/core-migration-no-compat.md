# Direct incremental migration — D4

The user instructed during implementation:

> 先不兼容，我们逐渐的把其他的所有页面迁移过来，过程中还没迁移的先不做兼容处理

This supersedes permission in the earlier contract decision and continuation
notes to build Workspace host API/registry/close-request compatibility facades.
The concrete `PanelKey` contract, resource ownership, staged write grants, saved
layout values and retained-state requirements remain unchanged.

The parent has reviewed and updated its PRD/design/implementation plan and the
affected C1 documents before further source changes. No further user approval is
needed: this is the user's explicit implementation direction.

## Execution consequences

1. Finish framework core as an independent public contract. Migrate Session and
   Terminal directly, then File, Subagents and individual Agent/child Stream.
2. Do not wrap the framework behind the old Workspace host API to support pages
   waiting for migration. Undo the main session's provisional registry facade
   from its captured pre-edit source; preserve its actual verification receipts.
3. Original unmigrated implementations may remain temporarily. This exception
   applies to existing source, not construction of another legacy engine. Record
   transitional integration limits; do not claim migrated behavior for old paths.
4. Retire the old registry/restore/presentation/close engine when its last caller
   has migrated. Final integrated acceptance still requires one host engine.
5. Preserve persisted legacy codecs and fixed wire fixtures. “No compatibility”
   changes host API migration strategy; it does not authorize discarding saved
   layouts, drafts, dirty editors, terminal jobs or original close fences.

## Evidence before D4

The provisional framework/Workspace registry delegation compiled and passed
strict scoped Clippy. Its final test command passed 9 framework unit tests,
3 public registry tests and 13 Workspace tests. The first public test run failed
because its fixture used a Tabs root instead of the canonical Stack root; the
fixture was corrected without changing backend validation. Commands, failure
and successful rerun remain in the main-owner recovery packet. Those receipts
are evidence for their exact pre-D4 source, not final framework/core acceptance.
