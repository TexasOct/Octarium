# Native subagent panels in Dock and shared Files sidebar

## Goal

Implement live native subagent trees and correlated task/transcript/output inspection in a Dock panel and the shared Files sidebar, with responsive floating access, retained state and empty-placeholder cleanup.

## Requirements

- Implement the existing subagent preview behavior in native MiniPi. The user explicitly requests both an independent workspace Dock pane and the right sidebar shared with Files.
- Show live recursive subagent/workflow/step/host-step status, with distinct lifecycle states, activity metadata, hierarchy disclosure, duplicate single-step folding and bounded-snapshot notices.
- Load attributable task, transcript and output on demand through the installed pi-subagents inspection command; provide refresh, close, raw data and exact-source Copy. Host monitor rows use supplied metadata.
- Preserve selection, disclosure, active detail tab and scroll when moving a session's view between Dock and sidebar. Changing sessions must not expose another session's inspection data.
- Support floating access when the available workspace is narrow; closed panels must stay closed across resize.
- Clean up empty placement: no unmounted Files card, unavailable-agent sidebar tab, orphaned subagent Dock placeholder, or leftover divider. Explicitly opened panels with an owned session but no runs show a short localized empty state.
- Use the existing Material theme, 8px pane inset, 16px panel radius and compact headers; localize application labels in both shipping catalogs.
- Preserve existing session, file and terminal Dock persistence and existing dirty working-tree/index content.

## Acceptance Criteria

- [ ] Valid version-1 snapshots and inspection replies decode at the Pi boundary; unknown fields remain compatible, malformed/unsupported payloads have an observable fallback, and recognized inspection widgets never appear as ordinary Stream cards.
- [ ] Emit-then-retract inspection replies survive event batching. Only the matching session/request/run/child can update the inspector; late replies, closed inspectors and removed owners are ignored.
- [ ] Inspection does not start dormant Pi, clear/change composer drafts, create a model turn or add a user transcript prompt.
- [ ] Native trees show all advertised node/state kinds, scoped child identities, bounded omission information and correct same-name single-step folding.
- [ ] Task/transcript/output/raw views, exact Copy, refresh and close work with honest loading, absent attribution, truncated, stale and failed states.
- [ ] Dock pane and shared Files/Subagents sidebar can both be reached, and transferring placement retains the session view state.
- [ ] Narrow floating access and close/reopen work without duplicate mounted content, resize reopening or lost focus.
- [ ] Closing a subagent pane leaves its owning session running; closing/removing the owner cleans up its subagent views. Workspace/session changes and restore do not leave blank cards, invalid sidebar selection or orphaned Dock placeholders.
- [ ] Old session/file/terminal snapshots still load, and subagent panel identities round-trip without persisting runtime data or inspector contents.
- [ ] Focused Rust/GPUI tests, affected package checks and appropriate regression tests pass. Runtime visual evidence is reported separately from virtual-window evidence.

## Notes

- Scope excludes modifying the installed extension, adding subagent execution/control features, replacing the existing backend architecture, or committing unrelated work.
- The earlier HTML demonstration is complete. This task owns native implementation.
- Authorization is the user's request: “现在我要求都实现，可以在dock栏也可以和files在同一个右侧栏，记得处理空占位问题。” No further choice between the two placements is required.
