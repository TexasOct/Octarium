# Committed-entry adaptation after session statistics

Status: **bounded implementation verified; not full 10-15 or native-producer acceptance**.
The user authorized appropriate adaptation after reviewing [the session statistics](entry-appended-statistics.md), then asked to continue. This record describes the subsequent implementation; the statistical report remains a historical source snapshot, not a description of the new decoder.

## 1. What changed

### One source entry decoder

`entry_appended` is now a known Pi wire event. A nonblank string entry ID and nonempty string entry type are required before using the shared history decoder. Missing/non-object/malformed entries remain full outer-event Unknown, while well-formed future entry types preserve the inner entry as a history Unknown. No UI layer switches on Pi wire keys.

The normalized `SessionEvent::EntryAppended` carries a neutral `SessionEntry`. Both saved/get_entries records and appended records now pass through `crates/pi/src/history/entry.rs::decode_session_entry`; this does not synthesize MessageEnd, AgentSettled, leaf identity or a request acknowledgement.

### Recent notifications use complete generic content

The source types found by statistics are accepted through the existing generic custom-message path:

- `subagent-notify`
- `subagent-incremental-child-notify`
- `jev-agents`
- `subagent_supervisor_request`
- `subagent_control_notice`
- `pi-crew-subagent-notification`
- `subagent_steering_notice`
- `subagent-compaction-resume`
- `crew-steer` (Crew source)

Visible messages retain their ordered content blocks, exact text/Copy and complete raw/details. `display:false` remains hidden and locally retained. `custom` state such as supervisor replies and Crew receipts remains hidden metadata, not another ordinary message or invented response action. Unknown custom types continue to use generic behavior rather than a closed allow-list.

No new activity adapter aliases were added. Inspection of the currently installed pi-subagents **0.83.0** showed that `subagent-notify.details.runs[]` differs from the old `subagent-notification` schema: run IDs can identify workflows, completed can mean dispatch complete while children remain uncollected/running, paused/stopped do not map cleanly to existing detached states, and important delivery previews can exist only in the message body. The current detached adapter replaces ordinary message content. Applying it here would risk hiding content and inventing lifecycle meaning. Incremental notifications lack sufficient global run identity; supervisor/control details do not confer execution authority. These remain complete generic messages until the neutral representation supports lossless, source-validated richer semantics.

### Context edits are not transcript deletion

For the observed `context_edit` shape, a nonblank string `targetId` and explicit `replacement:null` produce neutral `SessionEntryKind::ContextMetadata`. It is hidden while preserving original entry metadata/raw. The original target message is neither removed nor modified.

Missing/invalid targets, missing replacements, scalar/list replacements and non-null object replacements stay Unknown. Only the observed null form is accepted in this slice; no unsupported replacement schema is silently hidden. Saved history and appended events follow the same rule.

### Cursor-safe reconciliation and retained identity

`ConversationState::apply_appended_entry` reuses history projection, with these separate authorities:

- Deduplicate stable source entry IDs, not equal-looking text. Different entry IDs with identical content remain separate.
- Do **not** advance `last_entry_id` or replace `leaf_id`. Pi can append ordinary messages without emitting this event, so advancing since from it could skip unseen predecessors.
- Retain unconfirmed appended entries in the existing conversation owner and its snapshots. No parallel session store or new persistence file is introduced. `EntryMeta`/`NormalizedMessage` use existing immutable sharing; Pi assigns `source_entry_id` before provisional sharing to avoid a whole-message copy-on-write only for identity.
- An ordered history response confirms those IDs, restores source append order and owns the resulting cursor/leaf. Stale Full/Incremental responses cannot discard newer unconfirmed observations; empty/repeated responses do not multiply hidden custom messages.
- Preserve unrelated live rows around exact-ID anchors. Correct an out-of-order provisional observation when confirmed append order arrives, without leaving a duplicate old anchor. Marker ownership uses complete generated identities, not source-ID prefixes.
- Reuse the existing forward history-to-live payload/marker correspondence. Hidden live messages also retire their matching committed copy. Do not invent reverse echo identity for an independent later MessageEnd lacking a source ID; equal prose is insufficient. Broader source-owned correspondence migration remains open.
- Ordinary tools keep their local call identity available while Full history tool results settle them; detached snapshots retain the existing terminal-history/live-authority merge.

The UI source cache allows a live message to acquire a committed entry ID without changing its display key or prepared reading state. It still distinguishes different nonempty IDs. Matching reuses atoms but adopts the newest source object, avoiding stale live/raw references. This is presentation identity maintenance, not new protocol interpretation.

### Backend ownership

The existing generation/session/close admission fences remain first. Appended SessionInfo effects update the retained name; appended user messages can populate the existing first-message cache and command-display labelling path. Source revision invalidates obsolete transcript positions/completed handoffs without ending the active stream epoch. Parent runtime state, phase, work clocks and settings request custody are unchanged by the observation.

Attached history chooses Full/Incremental from the **original correlated receipt's cursor flag**, not whether a later current cursor exists. The history labelling wrapper retains the existing `conversation_mut()` source-revision invalidation fence; a prepared prompt cannot bypass a changed history source. No settings receipt is completed merely by receiving an append observation.

## 2. Source inspection and compatibility boundary

Read-only source reference:

```text
~/.pi/agent/install/releases/1.4.0/node_modules/@earendil-works/pi-coding-agent/
  docs/json.md
  docs/session-format.md
  dist/core/agent-session.d.ts
  dist/core/agent-session.js
  dist/core/session-manager.js
```

Relevant verified facts in this installed **Pi 1.4.0** candidate:

- The event shape is `{type:"entry_appended", entry:SessionEntry}` with no leafId (`agent-session.d.ts:63–66`).
- Boundary draft commit emits one event per appended custom/custom_message/context_edit/compaction record (`agent-session.js:578–640`). Other emission paths include cache-warm usage and extension custom state.
- Normal message-end handling emits the public message event before persisting; it does not additionally emit entry_appended for every ordinary message (`agent-session.js:751–770`).
- Non-triggering direct custom messages use their own append/start/end path (`agent-session.js:1844–1900`), not a universal second event stream. Live timestamps and entry timestamps are different representations; arbitrary reverse correspondence cannot be proved from them.
- Context replacement changes future model input, not raw history/UI/export/accounting (`docs/session-format.md:139–147`; `session-manager.js:235–277`).

The installed pi-subagents package inspected for notification safety is **0.83.0**, not the older 0.81.0 documented by the separate full-tree compatibility patch. No package was installed or patched here. The app-selected/cached runtime remains unverified; current harness OCTARIUM runtime overrides were unset, which does not establish the running application's captured resolution. No provider request, live Pi process or user session mutation was performed.

## 3. Owners and new regression entry points

| Owner | Change |
| --- | --- |
| `crates/pi/src/protocol/event.rs`, `event/schema.rs` | Typed wire event and neutral conversion, malformed raw fallback |
| `crates/pi/src/history/entry.rs`, `history/wire.rs` | Shared decoder, source identity and guarded null context metadata |
| `crates/domain/src/session/{event,history,message,conversation,projection}.rs` | Neutral committed facts/identity, retained snapshot and shared projection |
| `crates/domain/src/session/projection/appended.rs` | Cursor-independent observation, ordered confirmation and lossless reconciliation |
| `crates/backend/src/sessions/resource/routing.rs` | Retained effect/admission/source revisions without stream settlement |
| `crates/backend/src/backend/session_projection.rs` | Original receipt determines history mode |
| `crates/backend/src/sessions/resource/commands.rs` | Preserve history-source invalidation alongside concurrent command-display labels |
| `crates/ui-message/src/projection.rs` | Stable live-to-committed display identity with up-to-date cached source |
| `crates/pi/tests/domain_projection/entry_appended.rs` | **15** focused decode→domain tests, mounted by existing integration target |
| `crates/backend/src/sessions/resource/tests/routing/entry_appended.rs` | Session/generation rejection, first message/name effects, stream/settings non-interference |
| `crates/backend/src/backend/tests/projection_history/entry_appended.rs` | Composed real history request receipt with newer append and older Full response |
| `crates/ui-message/src/projection/tests.rs` | Display-key preservation and source adoption; different IDs cannot borrow reading state |
| `crates/ui-sessions/src/panel/tests/transcript/entry_appended.rs` | Real decoded event→Backend→snapshot→native transcript, pointer Copy and stable replay |

Existing exact-object fixtures were updated only for new source identity fields. Unknown UI fixtures remain source-less; saved known fixture IDs are explicit. Failure/key/Copy assertions were not weakened.

## 4. Validation receipts

Local logs: `/tmp/octarium-entry-appended-implementation/`. Counts describe the checked dirty working tree, which also contains concurrent changes; growth is not entirely attributed to this slice.

| Gate | Latest checked result |
| --- | --- |
| Initial red regressions | `red.log`: all 7 initial append tests failed against the old Unknown behavior, before implementation |
| Reconciliation edge failures | `edge-red.log` / `receipt-red.log`: hidden duplication, ordinary-tool replay and Full receipt mode reproduced before their fixes |
| Domain | **43 passed** (`delivery-core.log`) |
| Pi unit/all targets | **156 passed, 3 ignored** (`delivery-core.log`) |
| Pi decode→domain integration | **43 passed**, including the 15 append tests (`delivery-core.log`) |
| Backend complete library | **823 passed**, no failures (`delivery-backend.log`) |
| Main Sessions complete library | **538 passed, 28 ignored**, no failures (`delivery-sessions.log`) |
| Shared message | **52 passed** (`delivery-message-child.log`) |
| Child consumers | **82 unit + 1 external + 4 canonical parity** passed (`delivery-message-child.log`) |
| Native committed notice | `native-entry.log`: source display/hidden flags, repeated ID, exact pointer Copy, retained details and stable key after confirmation |
| Workspace compilation | All-target locked/offline check passed (`delivery-workspace-check.log`) |
| Workspace Clippy | All-target/all-feature **`-D warnings` passed** (`delivery-workspace-clippy.log`) |
| UI architecture | **18 passed / 1 failed**; concurrent `ui-syntax/src/bundled.rs` uses an implementation `include!` rejected by `ui_uses_modules_without_implementation_includes` (`delivery-architecture.log`) |
| Workspace formatting | Not fully clean: drift only in concurrent `crates/pi/src/instrumentation.rs` in this attempt (`delivery-format.log`); scoped changed-file formatting has its own check |
| Active LSP | No errors reported; later silent-on-clean probes were inconclusive, not evidence that every requested path was confirmed clean. Workspace compilation/Clippy provide the complete type check |

One earlier Backend run had 820 passes and a registry `try_lock` Busy in an unrelated owner-admission test; the direct retry and latest complete 823-test run passed. No timeout or ownership assertion was bypassed. Earlier source-ID fixture mismatches, cache key reset, hidden duplication and history-revision failures were fixed at their owners and rerun without relaxing the substantive tests.

Commands use `--locked --offline -j1`, tests `--test-threads=1`. Dependency future-incompatibility notices for block/nix remain. Full workspace tests were not run. No real OS clipboard/accessibility/IME/compositor, active app runtime or provider acceptance is claimed. The native test is an in-process GPUI window using real production events and pointer handlers.

## 5. Remaining work

- Rich, lossless notification/workflow/child/supervisor presentation and actual validated reply/control capabilities remain separate. Generic messages do not grant authority.
- Non-null context replacements, upstream producer matrices, live app-selected runtime inspection and true RPC capture remain unaccepted.
- Existing raw wrapper correspondence, usage/outcome/title/tool schema interpretation still needs the source-owned migration tracked by the main plan; this slice does not close those ACs.
- Re-run the independent architecture/whole-workspace-format gates after concurrent syntax/logging work settles. Do not present them as green from older receipts.

No stage-wide AC was marked complete. No staging, commit, reset, stash or session-file write was performed by this task. Existing staged/unstaged concurrent work was preserved; the repository-wide diff is not solely this implementation.
