# Native subagent panel design

## Change boundary

Pi wire decoding and observational command construction belong to `minipi-pi`. Recursive snapshot/reply DTOs and replayable conversation state belong to `minipi-domain`. Neutral Dock restore validation belongs to `minipi-backend`. Retained GPUI view state, placement and adapters belong to `minipi-ui`; typed labels and catalogs belong to `minipi-i18n`.

Do not decode extension JSON in GPUI rendering. Reuse existing session resources and command transport. Keep recognized inspection payloads out of ordinary extension widgets. Buffer bounded replies so emit/retract in a single poll cannot erase a result. The UI correlates session/request/run/child identity and invalidates outstanding requests on selection or inspector closure. A valid reply is never proof the live snapshot is current.

## Data and inspection flow

`setWidget` -> Pi typed event -> domain conversation -> existing resource notification -> retained Subagents surface. The status key is `subagent-async`, prefix `PI_SUBAGENT_ASYNC_JSON:`, kind `pi-subagents.async-status-snapshot`, version 1. Inspection uses `/subagents-inspect-rpc <requestId> <asyncId> [childId] [--lines N]` and `subagent-inspect` / `PI_SUBAGENT_INSPECT_JSON:` / `pi-subagents.inspect-reply`, version 1.

Inspect through a narrow SessionController method beside `send`, requiring an already attached usable runtime and valid session admission. Do not call `submit_prompt`, `deliver_prompt` or `ensure_runtime_inner`: those can start Pi and mutate composer state. Request IDs must remain unique across panel recreation; validate/encode identifiers according to the extension's actual command parser. Host-step nodes do not use this RPC.

Node keys include the ancestor path. Repeated sole same-name/same-state steps fold visually without adding counters or changing source data. Unknown fields remain compatible. Explicit caps, omitted counts and truncated markers are displayed without inferring totals/dependencies from visible nodes.

## View and placement

A retained Subagents surface belongs to its session resource. It owns disclosure, selection, detail tab, inspection request, rendered source and scroll handles. A thin native Dock adapter wraps the surface; the shared right sidebar selects Files or Subagents. Transfer one retained surface between hosts rather than showing the same entity twice.

Add a logical `Subagents(SessionId)` workspace identity and payload with its own panel-name discriminator. Persist only that logical identity through the existing Dock pipeline; old payloads remain unchanged. Missing owners are pruned rather than restored as a Subagents placeholder. Do not add support for currently unsupported native side-dock wire snapshots just to implement the shell sidebar.

Resolve floating access from available window/workspace geometry with a real native overlay API from the pinned kit. Keep explicit open/close state independent of resize. Restore focus on dismissal; use existing keyboard/focus mechanisms. Keep Files' existing geometry and avoid a duplicate empty header band.

Sidebar visibility requires a mounted content source. Remove unavailable agent tabs and fall back to Files, or hide the right pane if neither source exists. A deliberately opened Dock panel for an owned session with no runs has a localized empty message. When the owning session/workspace is removed, remove the auxiliary view and cancel inspection. Closing only the auxiliary view must not retire the session.

## Compatibility and preservation

Baseline HEAD: `776ae127c80d134ac6c8a0503468be22a57d8925`, branch `refactor/backend-capabilities`. Preserve the existing staged index and all unrelated dirty edits. Recovery bundle: `/var/folders/z1/x_q902n155vc8_nypm6nw_sc0000gn/T/minipi-native-subagents.Rtukab`. No git add, reset, checkout, commit or merge in child stages. No dependency upgrade.

## Topology and handoffs

Continue directly in the parent session. The user's instruction is “继续，不再使用subagent来开发，当前保活存在缺陷”; do not resume the historical delegated stages or launch new development/review subagents.

Keep the protocol, retained surface and workspace integration seams separate in source and handoff records. Review their combined behavior against the PRD and preserve the original independent protocol REWORK finding with its correction. Run Cargo serially, with source hashes before and after each command. A passing mixed-source run is diagnostic evidence and cannot satisfy acceptance.

The existing Material 3 preview remains the visual reference. Native rows use a two-line name/activity layout, lifecycle icons and theme colors, a subtle selected background, compact icon controls and rounded painted surfaces. Files and Subagents share the card's title row; do not add another switching band above Files. Test selection and geometry with the retained entities and report desktop compositor evidence separately.

## Additional all-type observation design

[All-subagent tracking](../10-12-all-subagent-tracking/prd.md) is a separate planning follow-up requested on 2026-10-12. Its [design](../10-12-all-subagent-tracking/design.md) extends coverage to foreground, detached foreground, delegated and nested execution, with a proposed producer observation interface and artifact-backed history. This follow-up does not change this task's status or satisfy its open native acceptance criteria.
