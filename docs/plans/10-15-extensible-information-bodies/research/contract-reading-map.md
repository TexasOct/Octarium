# Required contract reading map

## Why this map is injected

The authoritative Pi RPC, UI module and Stream controls specifications currently exceed the configured per-file context injection limit (32,768 bytes). A successful `task.py validate` with truncation warnings does not establish that their later sections reached an implementation/check session.

This small map replaces those oversized manifest entries. It is navigation and mandatory reading guidance, not a replacement specification. Before editing or checking a stage, read the relevant authoritative sections below directly from their real files. Continue bounded reads until the selected section is complete; do not treat an injected prefix or search snippet as full contract coverage. Record which sections govern the changed seam.

## Pi ingestion and domain projection: S1, S3, S4

Read `.trellis/spec/backend/pi-rpc-gui-contract.md`:

- Section 1, Scope / Trigger: owner split and source authority.
- Section 3, JSONL framing and Command lifecycle: tolerant transport, accepted versus completed and actual settlement.
- Section 3, Message projection and Message failure feedback: authoritative ends, tool IDs, explicit abort and retained empty/partial errors.
- Section 3, Session history projection and Detached background activity: entry-ID/leaf/cursor behavior, hidden records, strict versus wrapped reconciliation and structured-only adapters.
- Section 4, Validation & Error Matrix, and Section 6, Tests Required: applicable in-scope fixtures.

Some signatures and descriptions reflect older monolithic ownership or existing raw interpretation. Follow current Cargo manifests and the reviewed task design for target owners; preserve the behavior those contracts require. Do not claim that the proposed relocation is already accepted.

## Presentation and retained reading: S2, S5

Read `.trellis/spec/backend/ui-module-guidelines.md`:

- UI ownership rules: public facades, feature ownership and no private protocol codecs in consumers.
- `Session stream presentation`, including its `Executable projection contract`: common information structure, direct/collapsed defaults, complete source, conservative envelope handling, pairing boundaries, sparse completion, state-only refresh and paused anchors.
- `Accepted borrowed transcript reader`, sections 1-6: actual owner references, snapshot/legacy parity, no additional reducer, source identity/counters and the five production controls.
- Window-bearing callback rules where a changed action opens a dialog or viewer.

The current source owner is `crates/minipi-workspace-ui/src/ui/sessions/`. Historical `minipi-ui/src/ui/sessions/` paths do not authorize recreating old modules. Protocol-extraction descriptions become migration inputs, not reasons to retain Pi parsing in UI.

## Titles, navigation and metadata policy: S1-S5 as affected

Read `.trellis/spec/backend/session-stream-controls-contract.md`:

- Section 1 and the acceptance preamble: virtual-window Rust acceptance and current scope limits.
- Section 3, Display titles and Name metadata: exact title eligibility, normalization and metadata omission.
- Section 3, Navigation and Jump latest, Independent stream activation and Retained bodies: existing source, scroll, mount and Copy owners as affected.
- Any metadata suppression/source-retention clauses governing a changed projection.

## Task-specific review obligations

Read this task's `prd.md`, `design.md`, `implement.md` and `research/source-audit.md` in full. The source audit is bounded and must be refreshed before implementation. Preserve existing native defaults, supported command authority and actual source bytes while moving interpretation into Pi.

`directory-structure.md` and `quality-guidelines.md` remain directly injected because they fit the current limit. Their ownership/acceptance requirements still apply. If they grow past the limit, update the reading map and manifests before dispatch; do not silently accept another truncated context.
