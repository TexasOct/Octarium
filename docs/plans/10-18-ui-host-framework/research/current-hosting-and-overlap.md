# Current Hosting and Task Overlap

## Evidence Status

Inspected live source and planning/spec documents on 2026-10-18.
HEAD: `e9843457cb025c9e89810c84e4d2248dd95dac5a`. There are substantial existing
staged/unstaged edits; HEAD alone does not describe the planning input. No Cargo
checks or desktop execution were performed for this planning task.

The repository graph cache reports stale commit/coverage and was not used as
authoritative evidence. The isolated research helper failed before inspection
because its configured model is unavailable; findings below come from direct
local reads, not a successful independent review.

## Existing Implementations

| Concern | Source | Finding |
| --- | --- | --- |
| Package layout | `Cargo.toml:3` | Seventeen live workspace members; historical six-package specs lag the working tree |
| Panel payload helper | `crates/minipi-ui/src/panel.rs:7` | Only converts domain payload into Kit leaf state; no project-owned host interface |
| Logical kinds/keys | `crates/minipi-domain/src/workspace/identity.rs:202`, `crates/minipi-domain/src/workspace/dock.rs:25` | Closed business enums; generic runtime registration alone does not make persistence extensible |
| Live Dock | `crates/minipi-workspace-ui/src/dock.rs:11` | Retains exact DockArea and registry; public capture/select/insert/register/restore and accepted-removal methods |
| Registered instances | `crates/minipi-workspace-ui/src/registration.rs:22` | Maps WorkspaceTabKey to Arc<BasePanelView>; register-in-live-layout validates the replacement |
| Late adoption | `crates/minipi-workspace-ui/src/registration.rs:86` | Rebuilds from live retained handles, preserving intervening layout and unknown instances |
| Close targeting | `crates/minipi-workspace-ui/src/dock/presentation.rs:118` | Captures original logical target, entity and exact Arc registration; removal revalidates identity |
| Appearance | `crates/minipi-workspace-ui/src/dock/material.rs:67` | Project renderer over stock Dock behavior; contains application-specific creation intents |
| Neutral snapshots | `crates/minipi-domain/src/workspace/layout.rs:8`, `crates/minipi-workspace-ui/src/snapshot.rs:10` | Persisted data remains GPUI-free; UI owns conversion |
| Shell slots | `crates/minipi-shell-ui/src/view.rs:26` | Injected AnyView slots and retained shell entity; shell is not a resource owner |
| Platform chrome | `crates/minipi-shell-ui/src/chrome.rs:153` | Existing app_window_options; movement/control presentation still belongs to shell |
| Session lifecycle | `crates/minipi-sessions-ui/src/panel.rs:672` | set_active/on_removed govern presentation; product close owns runtime decisions |
| Terminal lifecycle | `crates/minipi-terminal-ui/src/panel.rs:190`, `crates/minipi-app-ui/src/app/terminals.rs:19` | Feature panel/runtime interface and application retained mounting/settlement obligations |
| Files | `crates/minipi-files-ui/src/surface.rs:19` | Retained FilesSurface; source currently does not provide a new feature Dock FilePanel implementation |
| Application retention | `crates/minipi-app-ui/src/lifecycle.rs:14` | Residency retains original workspace acquisition tokens; selection changes a pointer |
| Bootstrap | `apps/minipi-desktop/src/composition/bootstrap.rs:7`, `crates/minipi-workspace-ui/src/lib.rs:3` | Bootstrap references workspace app module, but current lib exports only dock/navigation/registration/snapshot; observed incomplete wiring, not a compiler receipt |

## Dependency Evidence

Installed GPUI Kit 0.7.0 was read locally during the preceding architecture
discussion. Base owns Panel behavior and object-safe PanelView; Component adds
Panel presentation and PanelHandle, reexported through Kit. Existing Kit handles
already erase heterogeneous Entity types. Reuse this engine rather than copying
its layout tree or mirroring every toolkit method.

## Related Work and Ownership

### B5 UI/backend extraction — in progress

`.trellis/tasks/10-04-extract-backend-capabilities/prd.md:28` defines B1–B5.
B1–B4 are user-accepted; B5 is open (`prd.md:43`). Its fine-grained ownership
plan assigns shared UI foundations, feature-owned retained entities, Workspace
navigation/Dock, Shell chrome, Application lifecycle and Desktop concrete adapters.

Important source-backed clauses in
`research/b5-fine-grained-ui-plan.md` under that task:

- Lines 66–87: package responsibility and feature-owned retained state.
- Lines 275–295: neutral Dock registration/close intents, scoped callbacks, existing
  Kit behavior and unchanged saved JSON.
- Lines 327–350: source-to-owner map and prohibition on moving mixed files intact
  or exposing AppView state to bypass ownership.
- Lines 352–377: staged extraction, S9 application/desktop integration and retained
  temporary host until coherent adoption.

This new task proposes a further generic host owner below Workspace/Shell. It
must not silently transfer ongoing B5 implementation or acceptance. Phase P0
must map overlapping paths and settle the actual baseline before changes.

### Child Stream page — in progress

`.trellis/tasks/10-16-subagent-stream-window/prd.md` asks for a child conversation
in the current workspace Dock. Despite the task name, it does not require a new
native window. Its explicit close policy is view-only: no child stop and no
cancellation of an accepted steer. Preserve this policy during host migration.

### Planned feature pages

`10-12-file-preview-rendering` plans shared-draft source/preview switching.
`10-12-git-readonly-tracking` plans Git views. They motivate a new-page contract,
but their product implementation does not become part of this framework task.

## Applicable Specs and Limits

- `backend/ui-module-guidelines.md`: dependency direction, feature state,
  meaningful shared consumers, normal Root/plugin construction, supplied-Window
  callbacks and retained interaction tests.
- `backend/gpui-window-chrome.md`: platform window options, traffic-light/control
  placement, dedicated drag regions and OS-specific evidence.
- `backend/workspace-dock-snapshot-contract.md`: neutral wire preservation, unknown
  leaves, live layout adoption and staged close/persistence behavior.
- `backend/directory-structure.md`: headless dependency graph, no forwarding-only
  crates, locked dependency resolution, serial Cargo and original assertion mapping.
- `backend/quality-guidelines.md`: real painted actions/focus, frame boundaries,
  virtual-vs-native evidence and scoped resource settlement.

Some paths and package counts in these specs describe earlier source ownership.
Apply the behavioral constraints to actual live owners; do not recreate removed
paths just to match older trees. Update ownership documentation only after the
new implementation is accepted.

## Planning Artifact Checks

Parent context validation passed for six implementation and seven check entries;
all four planning children also passed their curated context validation. The
live UI module guide exceeds the 32 KiB injection limit. Execution requires
complete bounded reads; an injected prefix is insufficient. Task-local links
and referenced context paths resolved. Product decisions are converged; fresh
final-summary approval remains pending. No product compilation or behavior check
has run for this planning task. See
[planning validation](./planning-validation.md) for the current artifact checks.
