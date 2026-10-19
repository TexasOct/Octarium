# Full Existing Dock Page Adoption

## Goal

Deliver C3/P3 of the [parent plan](../10-18-ui-host-framework/implement.md): all
existing Dock pages use the common host. Depends on accepted C1 and C2 deliveries.

## Requirements

- Follow parent R1–R5/R7–R10 and confirmed full adoption D2.
- Adapt File, Subagents and individual Agent/child Stream alongside C1's Session
  and Terminal using feature-owned host.rs registrations.
- Wrap the original retained File editor; preserve real dirty-save/discard/cancel
  policy and file resource authority.
- Preserve exact Agent identity, child independent drafts/steering, view-only
  close and retained Subagents drawer/floating content.
- Finish Workspace configuration and Application registration/restore/close
  routing; retire the old generic host paths in the parent migration table.

## Acceptance Criteria

- [ ] C3-A (parent AC2/AC9): All five page categories use one registry/host,
  deduplicate by correct scoped identity and retain original entities/state.
- [ ] C3-B (AC3/AC8/AC9): Actual file decisions and child view-only closure preserve
  unsaved input/accepted work; stale callbacks and workspace changes target no
  replacement resource.
- [ ] C3-C (AC4/AC7): Mixed legacy layouts, late restores and unavailable/unknown
  pages retain positions and raw values through canonical capture/restore.
- [ ] C3-D (AC6/AC10): Source retirement and dependency checks show no second
  generic host or reverse feature-to-Application/Workspace/Shell dependency.

## Out of Scope

New Git/preview functionality, child-Stream product redesign, execution/service
policy changes, new windows/detach behavior and unrelated B5 acceptance.
