# Shared Window and Root Host

## Goal

Deliver C2/P2 of the [parent plan](../10-18-ui-host-framework/implement.md), using
the confirmed Window scope A. Depends on C1's accepted close/identity interface.

## Requirements

- Follow parent R3/R5/R6/R8/R10 and the authoritative target tree.
- Provide a real shared WindowHost/WindowSpec and normal Kit Root construction.
- Migrate the existing main launch through Application UI with Desktop-injected
  concrete services; preserve platform chrome and current user entry points.
- Keep each root's focus, overlays, pending close and callbacks independent.
- Business shutdown, persistence and physical cleanup remain with original
  application/feature owners under the original deadline.

## Acceptance Criteria

- [ ] C2-A (parent AC5): Actual main launch uses the public window host and
  retains the existing executable command and injected startup dependencies.
- [ ] C2-B (AC5/AC8): Isolated TestPlatform roots exercise painted dialogs/popups,
  independent focus and pending/cancelled/accepted close through real callbacks.
- [ ] C2-C (AC3/AC8): Close does not remove the root before original admitted
  cleanup/decision accepts, and stale callbacks cannot close a replacement host.
- [ ] C2-D (AC6/AC10): Generic window code depends on no AppView/Shell/feature;
  native platform evidence is explicitly separate from virtual behavior.

## Out of Scope

New-window product controls, Dock detach/return, multi-window restart persistence,
converting Settings into a native window, and backend service refactoring.
