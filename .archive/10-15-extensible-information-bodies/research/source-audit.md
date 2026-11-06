# Source audit for information-body planning

Historical 2026-10-15 inventory. Do not use predecessor paths or version observations as current acceptance. See [2026-10-26 source seams](current-source-seams.md), [recent statistics](recent-session-statistics.md) and [approved design decisions](2026-10-26-decisions.md) for the design refresh; native execution still requires a fresh source/producer audit.

## Evidence scope

Observed on 2026-10-15 in the live working tree. A read-only HEAD observation returned `e9843457cb025c9e89810c84e4d2248dd95dac5a`; this is not a frozen or clean source baseline. The checkout contains extensive pre-existing modifications and concurrent package extraction. This planning delivery changes only its new task artifacts and does not run product tests.

An isolated read-only worker could not start because its provider returned HTTP 429. The source audit continued directly using bounded reads and context-mode derivations. No implementation or independent review is attributed to that failed worker.

Earlier inventory/preview research used Pi 1.1.0. The current harness documentation path names 1.2.0, but neither that path nor old history cases establish the actually selected runtime producer/schema. Pin the actual installed producer and fixtures in execution S0. No claim of latest upstream package behavior is made here.

## Current owners and established seams

| Evidence | Finding |
| --- | --- |
| `Cargo.toml:3` | Eight members now include `octarium-api` and `octarium-workspace-ui`; older six-owner spec prose is stale for directory targeting |
| `crates/pi/Cargo.toml:9` | Pi depends on domain; domain has no reverse Pi dependency |
| `crates/api/src/snapshots.rs:90` | Session snapshots carry domain conversation and transcript provenance; use this seam instead of another information DTO store |
| `crates/pi/src/protocol/event.rs:130` | Structured tool/custom activity preparation already occurs in Pi |
| `crates/pi/src/protocol/event.rs:142` | Pi-to-SessionEvent conversion is an existing normalization seam |
| `crates/pi/src/history/entry.rs:30` | Central saved/history entry decoding already exists and can be shared with appended delivery |
| `crates/pi/src/history/wire.rs:29` | Known entry wire variants omit `context_edit`; usage/custom preserve little typed payload |
| `crates/pi/src/protocol/event/schema.rs:30` | No named `entry_appended` variant in the inspected event schema |
| `crates/workspace-ui/src/ui/sessions/resource/read.rs:8` | Borrowed transcript view unifies snapshot and legacy observations without a second reducer |
| `crates/workspace-ui/src/ui/sessions/panel/presentation.rs:49` | Existing information model/rendering categories are reusable; disclosure capability is still tied to Tool/Terminal/Thinking |

## Protocol interpretation that must move

| Current location | Interpretation | Planned owner / neutral replacement |
| --- | --- | --- |
| `crates/domain/src/session/message.rs:10` | Notification string codec (`from_notify_type`) | Pi codec; domain retains severity enum |
| `crates/domain/src/session/message.rs:178` | `stop_reason == aborted/error` precedence | Pi outcome facts; domain typed outcome queries |
| `crates/domain/src/session/catalog.rs:113` | Raw `content` string/array eligibility for title fallback | Pi supplies validated title-text eligibility/text; catalog retains caching and display precedence |
| `crates/domain/src/session/conversation.rs:62` | Raw top-level `type` selects wrapped-history semantic matching | Pi assigns typed comparison eligibility; domain keeps strict equality/reconciliation |
| `crates/domain/src/session/conversation.rs:137` | Unknown event label reads raw `type` and embeds provider name | Pi source descriptor carries opaque label; UI localizes fallback presentation |
| `crates/domain/src/session/projection.rs:155` | `usage.input/cacheRead/cacheWrite/totalTokens` | Pi typed context-usage fact with existing fallback semantics |
| `crates/domain/src/session/projection.rs:778` | Unknown delta extracts raw `contentIndex` | Pi supplies optional validated block index; domain keeps sparse fallback allocation |
| `crates/domain/src/session/projection.rs:969` | Malformed observation compares `subagent-async` widget key to choose uncertainty | Pi supplies typed invalidation/uncertainty effect; domain applies it |
| `crates/domain/src/session/projection.rs:1018` | Direct bash reads raw `id` | Pi supplies activity identity/fallback facts |
| `crates/backend/src/sessions/runtime/host.rs:163` | User echo `role/content/text/image/data/mimeType` | Pi validated echo payload; backend retains accepted request/image ownership and slot priority |
| `crates/backend/src/backend/session_projection.rs:32` | Settings/history request JSON encoding | Typed Pi request helpers; current backend admission/correlation unchanged |
| `crates/backend/src/backend/session_projection.rs:166` | Raw state `sessionId` decoding | Typed Pi state identity; quarantine decision remains backend-owned |
| `crates/workspace-ui/src/ui/sessions/panel/presentation.rs:218` | Terminal `cancelled/exitCode/details` interpretation | Pi terminal facts; UI maps typed observed state to presentation |
| `crates/workspace-ui/src/ui/sessions/panel/presentation.rs:447` | Tool-name aliases, result header extraction, raw `command` | Pi family/target/summary/terminal-command facts; UI bounds and formats them |
| `crates/workspace-ui/src/ui/sessions/panel/content.rs:142` | Marker fallback reads `provider/modelId/thinkingLevel/detail` | Pi prepares typed display facts/coverage; UI renders complete plain values |
| `crates/workspace-ui/src/ui/sessions/panel/content.rs:247` | Source output identifies `read/Read/functions.read` aliases | Pi supplies operation purpose and target; UI keeps extension-based syntax highlighting |
| `crates/workspace-ui/src/ui/sessions/panel/content.rs:305` | Message envelope and block field correspondence/decomposition | Pi payload-coverage preparation, preserving full-envelope and distinct metadata rules |
| `crates/workspace-ui/src/ui/sessions/panel/tool_summary.rs:54` | Tool name families and `path/filePath/command/task/...` aliases | Pi tool adapter facts; generic scalar preview/truncation stays presentation-owned |

This is a bounded information-ingestion inventory, not a claim of a complete workspace protocol audit. Legacy controller/state/history paths also contain raw handling and must be migrated consistently when their corresponding backend path changes. The broader RPC/client migration remains coordinated with the active backend task. Existing literal custom strings retained as source metadata are not themselves interpretation.

## Compatibility observations

- `crates/domain/src/session/projection.rs:438` projects known history kinds. Usage/custom/label/header are currently hidden; session name updates use an effect. Preserve that baseline.
- `crates/domain/src/session/conversation.rs:58` first accepts exact complete source equality. Only wrapped custom/summary cases have a later semantic equivalence path; do not broaden ordinary messages.
- `crates/domain/src/session/projection.rs:884` handles current compaction start/end. Retry/abort/error/settlement facts already have owners; a new timeline process model must not become another runtime authority.
- `crates/workspace-ui/src/ui/sessions/panel/content.rs:457` removes known wire keys only when source-to-block correspondence is proved. Relocation must preserve its conservative fallback and source completeness.
- `crates/workspace-ui/src/ui/sessions/panel/tool_summary.rs:10` bounds display summaries to 60 Unicode characters after whitespace normalization. Keep this visual rule downstream while moving concrete schema extraction upstream.
- `crates/workspace-ui/src/ui/sessions/resource/read.rs:47` preserves retained legacy reading. Snapshot compatibility does not imply complete typed owning UI adoption.

## Design evidence and related work

- The original `.trellis/previews/workspace-m3-entries.js:33` and `:64` contained 11 entry and 11 custom sample definitions; `:78` explicitly simulated lifecycle. `:111`/`:137` mixed field extraction with per-kind rendering. These are historical source coordinates. The Entries section of the maintained [Quiet preview](../../../docs/previews/index.html) now uses fictional samples and remains design-only until normalized definitions are adopted.
- The prior `workspace-m3-entries-notes.md` has been consolidated into the [design reference](../../../docs/previews/README.md). Historical source cases and receipts are no longer part of the preview; current samples do not replace runtime schema validation.
- `.trellis/tasks/archive/2026-10/09-21-handle-pi-information-stream-events/design.md`: historical decoder/reducer ownership, hidden metadata and raw preservation. Old monolithic paths are not current file owners.
- `.trellis/tasks/10-04-extract-backend-capabilities/prd.md:28`: typed client contracts already require UI callers not to construct/interpret Pi wire payloads. This plan supplies information-specific migration and guards without taking over that task.
- `.trellis/spec/backend/ui-module-guidelines.md:300`: existing information row, tool status, payload and retention contracts. Its raw-field adaptation descriptions must be updated after migration acceptance.
- `.trellis/spec/backend/ui-module-guidelines.md:516`: accepted borrowed transcript reading and source identity/counter controls, with broader typed ownership gates still separate.
- `.trellis/spec/backend/session-stream-controls-contract.md:1` and `.trellis/spec/backend/quality-guidelines.md`: Rust/GPUI TestPlatform acceptance by default; no Python acceptance drivers or actual desktop windows for this task.

## Next evidence gate

Before execution, refresh the source inventory, current package paths, original tests and actual producer fixtures. Planning source inspection does not establish compilation, browser acceptance, native rendering, provider behavior or independent review of the proposed design.
