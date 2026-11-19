# Pi RPC GUI Contract

[Architecture contracts](README.md) · [Spec index](../README.md)

## 1. Scope / Trigger

Use this contract whenever code starts Pi, parses Pi RPC or session JSONL, projects agent activity into GUI state, persists GUI-owned session metadata, or reads files for the workspace pane.

The contract keeps these owners separate:

- Pi owns session JSONL and conversation history.
- `crates/pi/src/` owns subprocess I/O and raw protocol decoding.
- `crates/domain/src/session/` owns replayable GUI projections and state transitions.
- `crates/backend/src/files/` owns containment, the tree model, file resource policy and background I/O. The retained GPUI editor lives in `crates/ui/ui-files/src/editor.rs`.
- Feature crates render typed state and dispatch commands: `crates/ui-app/src/` composes the application (`app`, `launch`, `hosting`), while `crates/ui-shell/src/`, `crates/ui-workspace/src/` and `crates/ui/ui-sessions/src/` own their views. Desktop uses `octarium_ui_app::launch::open_app`, the application-owned window seam.

## 2. Signatures

### Process

```text
pi --mode rpc --session <session-file> --session-dir <session-root>
pi --mode rpc --session-dir <session-root>
```

Pass arguments as argv values. Do not build a shell command string.

Opening/parameter selection stays dormant. Actual prompt startup may add separate
`--provider <provider> --model <id> --thinking <level>` arguments captured from
the tab's local or saved active-context selection before flushing that prompt.

### Commands used by the GUI

```json
{"id":"gui-N","type":"get_state"}
{"id":"gui-N","type":"get_entries","since":"optional-entry-id"}
{"id":"gui-N","type":"get_available_models"}
{"id":"gui-N","type":"set_model","provider":"p","modelId":"m"}
{"id":"gui-N","type":"get_available_thinking_levels"}
{"id":"gui-N","type":"set_thinking_level","level":"high"}
{"id":"gui-N","type":"prompt","message":"...","streamingBehavior":"steer|followUp"}
{"id":"gui-N","type":"set_session_name","name":"..."}
{"id":"gui-N","type":"compact","customInstructions":"optional instructions"}
{"id":"gui-N","type":"clear_queue"}
{"id":"gui-N","type":"abort"}
{"type":"extension_ui_response","id":"extension-request-id","value":"..."}
```

### Rust boundaries

```rust
JsonlDecoder::push(&mut self, chunk: &[u8]) -> Vec<FrameResult>
decode_record(raw: serde_json::Value) -> DecodedRecord
decode_history_batch(data: serde_json::Value) -> HistoryBatch
ConversationState::apply(&mut self, event: PiEvent)
ConversationState::apply_history_batch(&mut self, batch: HistoryBatch, mode: HistoryApplyMode) -> Vec<HistoryEffect>
adapt_tool_result(payload: &Value, source_tool_call_id: Option<&str>) -> Option<ToolActivityProjection>
adapt_custom_message(custom_type: Option<&str>, details: Option<&Value>) -> Option<Vec<DetachedActivitySnapshot>>
RuntimeSupervisor::send(&mut self, session: &SessionId, command: Value) -> Result<String>
WorkspaceService::list_dir(&self, relative: impl AsRef<Path>) -> Result<Vec<WorkspaceNode>, WorkspaceError>
WorkspaceService::preview(&self, relative: impl AsRef<Path>) -> PreviewState
WorkspaceService::file_id(&self, relative: impl AsRef<Path>) -> Result<WorkspaceFileId, WorkspaceError>
WorkspaceId::from_canonical_root(root: &Path) -> Result<WorkspaceId, IdentityError>
WorkspaceId::from_persisted_path(path: &Path) -> Result<WorkspaceId, IdentityError>
OpenTabRegistry::open_or_focus(&mut self, key: WorkspaceTabKey, open: impl FnOnce(&WorkspaceTabKey) -> T) -> Result<OpenTabResult<T>, OpenTabRegistryError>
WorkspaceSnapshotAdapter::validate_for_restore(snapshot: &WorkspaceSnapshot, service: &WorkspaceService, session_available: impl Fn(&SessionId) -> bool) -> Result<ValidatedWorkspaceSnapshot, WorkspaceRestoreError>
PersistenceCoordinator::schedule(&mut self, state: UiStateV3) -> Result<u64, String>
PersistenceCoordinator::flush(&self, timeout: Duration) -> Result<u64, String>
PersistenceCoordinator::shutdown(&mut self, timeout: Duration) -> Result<u64, String>
PersistenceCoordinator::finalize(self, timeout: Duration) -> PersistenceFinalizeOutcome
UiMetadataStore::load_workspace_with<R, E>(resolver_for: impl FnOnce(&WorkspaceId) -> Result<R, E>) -> WorkspaceRestoreLoad<R>
  where R: WorkspaceRestoreResolver, E: Display
```

File operations sit behind `crates/backend/src/files.rs`. This facade
exports selected service, tree, resource and background-I/O types to UI; child
implementation modules stay crate-internal. `WorkspaceService` and its
containment/platform-write internals live in `files/service.rs`, the path-indexed
tree model in `files/tree.rs`, the neutral resource state machine in
`files/resource.rs`, and background I/O in `files/editor/io.rs`, all within
backend's `src/`. Retained GPUI input and save-action routing stay in
`crates/ui/ui-files/src/editor.rs` (action in `crates/ui/ui-files/src/save.rs`), and
editor close coordination stays in `crates/ui/ui-files/src/surface.rs`. Do not
widen nested implementation paths instead of adding a selected facade export.

## 3. Contracts

### JSONL framing

- Split stdout only on LF.
- Strip one trailing CR.
- Preserve partial UTF-8 byte chunks between reads.
- Reject records larger than 16 MiB and resume after the next LF.
- Report malformed records without stopping later records.
- Keep stderr separate from stdout.
- Retain at most 64 KiB of original bytes per physical stderr line, counting CR
  and excluding LF. Replace an oversized line with one fixed diagnostic at its
  boundary, including an unterminated line at EOF or pipe shutdown after reap.
- The shared Pi receiver holds up to 256 events and 384 MiB of charged bytes.
  Charge stdout records by their original size, including CR and excluding LF.
  Charge synthetic diagnostics by their emitted string size. Dequeue releases
  the original charge. Decoded allocations and downstream queues have separate
  accounting requirements.
- The native-start handshake has its own 256-event and 384 MiB deferred
  allowance. A matching immediate `get_state` reply is consumed directly.
  Moving any other event to the deferred queue preserves its original charge,
  and a refused head stays pending in the shared receiver.
- The supervisor's raw bounded poll can cap both examined records and charged
  bytes. It charges stale records before filtering and completion diagnostics by
  their retained string length. A refused head stays in its queue. An exhaustion
  observation requires an empty receive and drained completion output.
- Startup identity confirmation has a separate deferred allowance of 256 events
  and 384 MiB. A deferred event carries its original receiver charge until it is
  polled. When the head cannot fit the deferred allowance, it stays in the
  receiver in order. An exact matching `get_state` reply can be consumed
  directly by that handshake.

### Manual compaction

Manual compaction uses the Pi RPC `compact` command, not a `/compact` prompt.
Build it through typed `PiCommand::Compact` and retain the original admitted
completion. Backend admission is limited to the exact attached runtime with no
pending prompt, queued accepted work, settings mutation, queue control or other
native command. The retained panel may hold one local pending `/compact`
intent while work is active; it is not sent until runtime and conversation are
idle, uses the ordinary neutral queued-row presentation, and can be removed.
Abort/new/clear cancel it. This local intent is not a Pi queue item and is not
persisted across an application restart. The response must be correlated by its issued request ID and `command:compact`,
and cannot be accepted as a `prompt` reply. Pi may emit `compaction_start` and
`compaction_end` events around the response; manual completion settles only
through the existing owner, generation and deadline fences. `get_commands`
does not list TUI built-ins such as `/reload` or `/compact`. A queued compact
intent is never sent as a `prompt`.

### Command lifecycle

- Every normal command has a GUI request ID.
- A successful `prompt` response means accepted, not completed.
- `agent_settled` is the terminal signal for automatic retry, compaction retry, and queued continuation.
- Never replay an accepted command after a process crash.
- Scope pending requests and process generations by `SessionId`.

### Quarantine routing fence

- `RuntimeService::route_event` rejects non-Exited data when the captured
  `host.quarantined` equals that event's generation, as well as rejecting stale
  generations. Keep the existing Exited branch first: matching exit uses
  `note_exited`/`Released`, while stale and repeated exit remain rejected.
- Quarantine and resource Crashed presentation are separate guards. Never add a
  resource-state write to a fixture to mask a missing service fence or infer
  stop/reap completion from suppressed output. Preserve registered exact-stop
  receipts, original deadlines and replacement-generation authority.
- Preserve the composed original metadata case in
  `backend/tests/projection_history.rs` and the direct
  `quarantined_generation_rejects_data_but_preserves_exact_exit_delivery` control
  in `sessions/service/tests.rs`. Check real returned dispositions and retained
  metadata/revisions, not only UI visibility. Current full Backend evidence is
  653/0 in the B5 continuation13 quarantine successor; it does not approve the
  separately open unbound enum/diagnostic contracts or typed UI activation.
- On a producer/guard change, retain failed inputs/logs and invalidate old
  whole-production gate reuse. UI-only ownership moves do not require replaying
  an unchanged headless Backend suite.

### Composer selection

Follow [Composer Model and Thinking](../sessions/session-settings-contract.md) for typed selection payloads, per-session single-flight mutations, acknowledgement-before-read synchronization, model-bound thinking levels, and read-only recovery. Runtime confirmation and recorded history markers have separate owners. Accepted setters are never replayed after an uncertain outcome. Settings-only history advances the real append cursor without adding messages; a settings deadline must not discard an outstanding history receipt.

### Normalized projection facts

Native schema interpretation stays in the source adapter. Message normalization
supplies `title_eligible` (real User content rather than summary fallback),
`context_tokens`, and explicit history-reconciliation permission. Typed User
constructors default to eligible actual content; Pi normalization opts out when
its content channel is absent or malformed. Preserve first-turn whitespace and
display-empty behavior; never skip to a later prettier title.

Ordinary messages default to `HistoryReconciliation::ExactSource`. Pi's saved
custom-message, branch-summary and compaction wrappers explicitly opt into
`NormalizedContent`; a native-looking `type` in an ordinary message is not proof.
Raw equality may still be used as opaque exact correspondence. Raw content is
never reparsed by Domain to recover eligibility, usage, wrapper class or identity.

Pi usage conversion keeps the positive unsigned input/cache sum, otherwise the
unsigned total fallback. Invalid/missing parts contribute zero; checked-add
overflow falls back to total or None instead of panic/wrap. This relocation does
not introduce role/visibility filtering or fabricate usage for unknown records.

Retry scheduling carries `RetryInfo` with optional unsigned attempt/maximum/delay;
missing/malformed/negative/fractional/string values remain absent and raw remains
unchanged. Unknown streaming deltas carry an optional checked slot index; generic
projection appends when absent, retaining unplaceable evidence on slot exhaustion.
Direct-command IDs and unknown event/extension-error type labels are supplied by
the adapter; generic fallback labels no longer hard-code Pi.

### Message projection

- Assemble `message_update` by `contentIndex`.
- Treat `message_end.message` as authoritative.
- Replace cumulative tool progress instead of appending it.
- Correlate calls and results by `toolCallId`.
- Preserve unknown events, roles, blocks, and custom types in fallback variants.

### Message failure feedback

1. **Scope/trigger:** Provider failures, partial failed generations, empty tool
   results, terminal compaction errors, and saved failure-message replay.
2. **Signatures:** `MessageWire.error_message: Option<String>` decodes
   `errorMessage` with the tolerant string codec. `NormalizedMessage` retains
   that field and provides `failure_message() -> Option<&str>` and
   `was_failed() -> bool`. `ConversationPhase::is_finished()` includes Settled
   and Failed; `SessionResource::has_finished_turn()` additionally keeps a
   failed turn unavailable to idle controls while runtime work remains.
3. **Contracts:** Preserve original error whitespace, blocks and raw JSON.
   Missing/null/non-string reasons normalize to None; blank reasons do not
   create failures by themselves. `stopReason == "error"`, `isError`, or a
   nonblank reason identify failure; explicit `aborted` remains cancellation.
   Assistant errors set Failed. AgentSettled keeps that outcome while the
   runtime becomes Idle; AgentStart/MessageStart/RetryStart advance the current
   phase normally. History projects the same message-owned error display
   without changing an active conversation's phase or adding synthetic
   diagnostic entries that could duplicate during reconciliation.
4. **Validation/error matrix:**

   | Condition | Required result |
   | --- | --- |
   | Empty/blank Thinking plus failed assistant message | Direct visible MessageError row with error glyph |
   | Partial prose/tool arguments plus failure | Keep original content and append one message-owned error row |
   | Failure without a readable reason | Localized SessionMessageError fallback; no empty invisible row |
   | Live message replaced by matching history | One error row with retained display key |
   | Tool result has only errorMessage | Failed Output with complete readable error; no detached success adoption |
   | Terminal compaction error with readable reason | Direct diagnostic and retained Failed outcome |
   | Compaction retries or is explicitly aborted | Preserve retry/cancellation semantics; no terminal-error diagnostic |
   | Failed generation before AgentSettled | Runtime remains busy; model/thinking changes remain available under settings admission; no fabricated quiet exit |
   | Failed generation after AgentSettled | Idle close and model selection remain usable; healthy runtime is reusable |

5. **Good/base/bad cases:** An HTTP/2 failure remains visible after settlement
   and saved reopening. Successful messages keep their ordinary presentation.
   An interrupted partial tool call has no fabricated execution result; its
   message error explains the interruption. Treating a provider failure as a
   Pi process crash, or hiding its empty message entirely, is incorrect.
6. **Tests required:** Exercise real protocol decoding and MessageEnd followed
   by AgentSettled/new attempt; preserve raw bytes and tolerant reasons. Verify
   live/history reconciliation, empty and partial content, explicit abort,
   tool failure and terminal/retrying/aborted compaction. Mount SessionPanel in
   stock Root at narrow/wide Light/Dark sizes, verify directly visible error
   content, exact virtual Copy and localized missing-reason fallback. Drive
   actual model-picker input after failure; verify controller admission before
   and after settlement, idle close, and settled versus premature runtime exit.
7. **Wrong/correct:** Do not read raw `errorMessage` in row paint or append a
   separate domain diagnostic for each assistant-message replay. Decode once,
   derive the companion from typed message fields in cached Presentation, and
   give it its own source/display key after the original blocks. That metadata
   has no streaming-block handoff. Keep external reasons as literal selectable
   text and derive labels from the current locale.

### Session history projection

- `crates/pi/src/history/saved.rs::read_saved_history` validates the header identity and hydrates saved history off GPUI, independently of runtime/catalog loading. Current files decode once through `decode_history_batch`; legacy normalization uses the installed SDK's in-memory migration function, never `SessionManager.open` or a JSONL write. The SDK's saved leaf is the last non-header entry; follow its parent chain for active settings, including assistant model metadata, instead of taking the last appended model marker. Preserve all append-order entries for projection/cursor semantics.

- Decode every `get_entries` payload through `decode_history_batch`; UI code must not switch on raw entry `type` values.
- Preserve entry `id`, `parentId`, timestamp, append order, and raw payload at the Pi boundary.
- Preserve the message object's `timestamp` as the producer-reported creation instant (Unix milliseconds), distinct from the entry's append timestamp. A consumer may display it but must not derive elapsed work from it; absent or malformed values stay absent.
- Apply full and cursor-based incremental responses through the same reducer. Choose Full/Incremental from the original request's cursor receipt, not a later current cursor. Deduplicate by stable entry ID and always replace `leafId` with the response value.
- Hide persisted system messages, `usage`, extension `custom` state, labels, and `custom_message` values with `display: false` from the normal transcript. The validated `context_edit` shape with a nonblank target and explicit `replacement:null` becomes neutral hidden ContextMetadata: it affects future model context, never deletes raw transcript history. Other replacement shapes remain lossless Unknown until supported.
- Render `model_change` and `thinking_level_change` as typed markers while updating current session state.
- A full history replay may replace matching live projections, but ordinary messages match only when their complete persisted message payload is equal. Semantic matching is limited to top-level entries explicitly authorized by the Pi history adapter as wrappers during normalization, such as `custom_message`, `branch_summary`, and `compaction`; Domain does not inspect raw entry tags.
- Unknown entries retain their raw value in a collapsed fallback and never block later entries.
- `entry_appended.entry` uses the same source entry decoder after validating a nonblank string ID and type. Malformed envelopes stay Unknown with their complete event value. A committed observation is not MessageEnd, AgentSettled or a correlated history response: keep streaming, parent phase/work clocks and settings receipts intact, and never advance `last_entry_id` or invent `leafId` from it.
- Retain unconfirmed appended entries with the existing conversation projection and snapshots. The next ordered history response confirms IDs and restores append order, including ordinary predecessors that never emitted this event. A stale response cannot drop newer observations; repeated hidden messages and metadata do not accumulate. Reconcile by source IDs, not textual similarity, while preserving existing history-to-live correspondence rules. An independent later MessageEnd without source correspondence is not assumed to be an echo.
- When an exact live message acquires a committed entry ID, preserve its display/reading identity and adopt the latest cached source. Different known IDs remain distinct even with equal content. Appended session-info effects use the retained session owner; raw IDs/details never become reply or task-control authority.

### Detached background activity

- A launch tool can finish before the work it created. Do not treat `tool_execution_end` as terminal when the structured result contains a detached background-task or subagent snapshot.
- Background-task snapshots use their task `id`; detached subagents use their `agentId` or notification `id`. Namespace these IDs by activity kind before storing them.
- Accept background-task snapshots from `details.task`, status refreshes from `details.tasks[]`, and terminal `background-task-notification` custom messages.
- Accept detached subagent launches from `details.status == "background"` plus `details.agentId`, and terminal `subagent-notification` messages, including `details.others` for grouped completion.
- Repeated launch, status, and notification snapshots update one activity item. A terminal notification may create the item when launch history is unavailable.
- Parse only validated structured `details`. Do not infer lifecycle state from human-readable tool prose or notification XML.
- If an extension payload does not match a known structured shape, preserve ordinary tool/custom-message behavior and the raw value.

### Extensions

- The composed Backend editor observation and retirement seam has independent
  PASS/findings[] with acceptance:none. Set_editor_text stays fire-and-forget;
  the existing missing/null/non-string-to-empty codec and raw data stay intact.
  EditorTextObservation retains exact RuntimeLease/version/text through shared
  queries/events/bootstrap. Only actual routing/resource Applied plus current
  eligibility and admission held through allocation permits a fresh version.
  Active contention/poison preserves old text without allocation/publication;
  genuine retirement invalidates once using the existing RuntimeService retiring
  owner. Successful preparation clears, failed capture preserves and cancellation
  does not resurrect. Lifetime/identity/exhaustion and nonmutating observation
  rules are in the composed editor record.
  This adds no client draft owner and accepts no production editor/composer flow.
- Bounded Backend reply/version/expiry ordering has independent PASS under
  [Backend Extension Replies](../sessions/extension-reply-contract.md). RespondToExtension
  requires the observed nonzero version and actual RuntimeLease. Identical
  routed replacement requests receive fresh versions. Dedicated typed delivery
  creates no ordinary receipt or fabricated acknowledgement and never replays
  an accepted response. Current identity/method checks precede actual service
  lifecycle/start/queue/lock/status/generation admission; deadline follows those
  checks. Only service-validated matched expiry clears/publishes the diagnostic
  and Streaming/Running state. Guard refusals preserve the exact pending dialog
  even when already expired. This accepts no production typed UI/editor flow.
- `select`, `confirm`, `input`, and `editor` are blocking dialogs.
- `notify`, `setStatus`, `setWidget`, `setTitle`, and `set_editor_text` are fire-and-forget and must not block archive.
- Do not send a dialog response after its timeout expires.
- A background dialog marks only its owner session as waiting and must not steal focus.

### Sessions and metadata

The independently checked typed discovery adapter uses Query::DiscoverSessions
and the actual catalog consumer without opening Backend sessions or duplicating
legacy runtime/resource authority. Original request identity survives overflow/
Busy; typed errors after admission never start legacy discovery. Startup captures
session storage once through `octarium-paths`: explicit `OCTARIUM_SESSION_DIR`,
otherwise `<data>/sessions` with data defaulting to `$HOME/.octarium`.
Configured host opening preserves that exact root through candidates/publication/
recovery. No transition rereads environment or persists a resolved default. See
the observer/discovery contract
for source-bound signatures, guards, frame behavior and limits. Full typed panel,
settings, typed context-window/editor-text consumption and native/Pi/provider
behavior remain separate open gates. The headless editor DTO/retirement contract
has the bounded independent acceptance recorded above.

- Read Pi session JSONL but never migrate or modify it. Header `id` and startup `get_state.sessionId` identify the agent-native session, not the local UI `SessionId`. Fresh Pi starts without `--session-id`; a private correlated `get_state` confirms native ID and `sessionFile` before startup succeeds. Resume uses `--session <path>` and checks the returned native ID/path against the native header and immutable binding. Discovery translates native identities through the application-data `BackendStateV2.session_bindings`, allocating a new local ID only after current discovery admission. Later identity changes quarantine the generation; they never rename a tab or silently replace its binding.
- Rename through `set_session_name`.
- GUI metadata version 3 (`UiStateV3`) stores application preferences, project/workspace definitions and ordering, active workspace and snapshots. Workspace extraction preserves this existing version; it introduces no migration. A workspace snapshot stores a validated, GPUI-neutral `DockSnapshot`, navigator state, and expanded workspace-relative directory paths. [Workspace Dock Snapshot](../workspace/workspace-dock-snapshot-contract.md) defines its compatibility and UI conversion rules.
- Treat version 1 as retired. Quarantine legacy, corrupt, unsupported, or unrestorable metadata before loading defaults; never partially hydrate or overwrite the invalid source. Recovery defaults have `active_workspace = None` and no workspace snapshots; they never adopt the process current directory.
- GPUI owns the live recursive pane layout. Persist its dump as neutral `DockSnapshot` data without introducing a second live layout owner. Persist stable session/file panel payloads, never runtime `PanelId` or `NodeId` values.
- Do not persist unsaved editor text, undo state, live runtime state, loading/error/hover/selection state, or drag state.
- Coalesce ordinary metadata changes for 300 ms. Serialize, write, flush, `sync_all`, and atomically rename only on the persistence worker, not the UI thread.
- `active_workspace: Option<WorkspaceId>` is selection, not a hint derived from the process directory. A valid `None` skips resolver construction, mounts no workspace resources, and renders the no-workspace placeholder. A selected workspace is resolved from that exact ID. Persisted IDs are validated lexically without requiring an available directory; live IDs require a canonical existing directory.
- `load_workspace_with` loads metadata and invokes the resolver factory only for `Some(id)`. `Restored` carries the same validated resolver for mounting. An unavailable selected root retains the metadata and reports availability without falling back to another workspace. A matching resolver that rejects a saved snapshot quarantines the document as `InvalidRestore`. A mismatched resolver must not validate a different workspace.
- On graceful close, finish dirty-file and active-session decisions, freeze persisted metadata changes, schedule one final complete `UiStateV3` snapshot, then consume the coordinator with `finalize` on a background task before removing the window. `finalize` has one total deadline and returns `Persisted { revision }`, `Failed { error }`, or `TimedOut`; neither a missing worker nor a timeout is success. After a timeout, `Drop` must not retry or extend that deadline.
- Perform metadata read, quarantine, workspace canonicalization, and restore filesystem validation on the background executor. Apply only the typed result on the GPUI thread and reject stale startup results.
- Release settled runtimes after the grace period when no queue, dialog, or running activity remains.

### Workspace

The desktop host's bounded headless replacement/recovery lifecycle has fresh
independent PASS under [workspace host binding](../workspace/workspace-switch-contract.md#headless-workspace-host-binding-after-independent-repair-pass).
It retains original release requests and exact stop/drain evidence, private
candidate cleanup and validation workers through genuine join, and immutable
absolute-deadline failures. Recovery requires original successful teardown and
healthy cleanup; it sends no release replay and cannot revive a retired runtime.
Session drafts remain client-shell-owned through
`octarium_api::SessionDraftPersistence`, not owned by `LocalBackendHost` or its
replacement candidates. This accepts no production typed controller, composer,
close/switch callback or native Pi/provider flow.

- Canonicalize the workspace root.
- `crates/domain/src/workspace/restore.rs` owns `WorkspaceRestoreResolver`; `WorkspaceService`
  implements it in `crates/backend/src/files/service.rs`. Restore and persistence code depend
  on the trait, not on the file implementation. Dock wire validation belongs to
  `crates/backend/src/workspaces/dock.rs`.
- Reject absolute paths, parent traversal, and canonical targets outside the root.
- Resolve live file-tab identities through `WorkspaceService::file_id` (`crates/backend/src/files/service.rs`) before registry lookup, registration, focus, or removal. The retained editor controller resolves through the same call in `open_or_focus`, so a symlink alias and its target share one resource. Symlink aliases inside the workspace must converge on one logical tab; symlink escapes are denied.
- Validate persisted panel payloads, duplicate logical tabs, layout depth/count, dock version, navigator bounds, and restored paths before `DockArea::load`.
- Missing but contained file/session resources become unavailable descriptors for later Retry/Remove panels. Invalid or escaping paths invalidate the snapshot.
- The legacy text-preview operation accepts only regular UTF-8 text files up to 1 MiB. Open one file handle, derive metadata from it, and read at most `MAX_PREVIEW_BYTES + 1`; the sentinel byte classifies a growth race as oversized.
- File tabs with PNG/JPEG/WebP/GIF/BMP/TIFF extensions use a separate readonly image load, not an empty editable-text baseline. `WorkspaceService::load_image` reads at most `MAX_IMAGE_BYTES + 1` (32 MiB plus sentinel), validates regular-file/identity/snapshot/containment before returning shared bytes and a fingerprint, and supports the existing explicit-external-file parent scope. The UI decodes those verified bytes off-thread under independent dimension/pixel/allocation limits, presents loading/failure and intrinsic metadata, and fits the image proportionally in the panel. Image resources never materialize text for Save, create drafts, or offer recreate/overwrite; stat/reload, canonical deduplication and ordinary clean close keep their existing identities. An original restored text draft remains a text resource even when its filename has an image extension.
- Directory listing, preview, editable-file load, and file stat must read through a verified handle anchored to the pinned workspace root. On Unix, walk parent components through directory descriptors with no-follow opens and use nonblocking file opens so a swapped FIFO cannot stall the worker. Revalidate the opened handle after bounded reads. Never resolve a pathname and then reopen that absolute path for file content: a symlink swap can escape before a post-open check runs.
- Keep filesystem reads off render methods.
- File fingerprints compare a fixed SHA-256 content digest plus size, modified time, and Unix identity. Compute the digest in background file operations; model-thread comparisons stay constant-size.
- Existing-file saves use a synced temporary file and atomic replacement; confirmed recreation uses exclusive creation. Set up cleanup ownership before entry creation and arm it immediately afterward. Unix saves and recreations sync the file and containing directory before returning success; a Unix directory-sync error is a write error even if replacement already happened. Windows syncs the staged or recreated file but does not sync the directory entry, so this implementation provides no Windows directory-fsync guarantee. Other non-Unix platforms return an explicit unsupported-directory-sync write error.
- On Unix, verify a directory beneath the pinned workspace root before authorizing its dirfd. Moving an authorized directory later does not extend its directory-object capability. Its current absolute pathname is not guaranteed to remain beneath the root.
- On non-Unix, reject traversal, untrusted paths, and symlink escapes. Revalidate parent and destination containment and identity immediately before replacement or creation; observed substitution or ambiguous identity is a typed error. External mutation after the last validation syscall is outside this release's threat boundary.
- Do not let stat completion or overwrite replace an in-flight save. A save result owns the transition from Saving and the new disk baseline.
- Do not remove a file resource while its save is in flight. A Discard close decision during Saving defers removal until the matching completion has updated the baseline or error/conflict state, then closes regardless of the save result. Cancel leaves the write running and cancels only the close request.
- App startup installs the editor keybinding once. A focused file panel calls
  `FileEditorController::register_save_action` during render. GPUI promotes the
  listener from the next frame to the rendered frame, and only bubble-phase
  `SaveActiveFile` dispatch routes to the active resource. Tests cross that
  frame boundary, focus the rendered dispatch path, and dispatch the typed
  action instead of calling the handler method.

### Environment keys

| Key | Meaning |
|---|---|
| `OCTARIUM_SESSION_DIR` | Session storage override; default `<data>/sessions` |
| `OCTARIUM_UI_DATA_DIR` | Owned data root override; default `$HOME/.octarium`, including metadata, client state and `run/` |
| `OCTARIUM_LOG_DIR` | Log root override; default `$HOME/.octarium/logs` |

Old platform data directories are preserved, not moved while an older daemon may
still own them. Native agent configuration and credentials remain in their native
locations. Explicit socket arguments continue to override runtime discovery.

## 4. Validation & Error Matrix

| Condition | Required result |
|---|---|
| malformed stdout record | diagnostic item; continue parsing |
| record exceeds 16 MiB | transport diagnostic; discard until LF |
| unknown protocol type | collapsed raw fallback |
| documented history metadata entry | typed marker, state update, or intentional hidden metadata; never generic unknown |
| system message or `custom_message.display == false` | retained locally; absent from normal transcript |
| duplicate incremental entry ID | skip duplicate projection; keep cursor and later entries valid |
| detached launch tool ends successfully | detached activity remains queued/running |
| background terminal notification arrives | update one item by task ID, or create it if launch history is absent |
| grouped subagent notification arrives | update one item for every structured agent detail |
| detached activity payload lacks ID or has unknown status | reject adapter shape; preserve generic rendering |
| `get_entries` rejects cursor | clear projection cursor and request full entries once |
| `get_state.sessionId` differs | stop runtime and mark session crashed |
| Pi process exits mid-run | mark running activities interrupted; do not replay prompt |
| extension dialog expires | clear pending dialog and reject late UI response |
| GUI metadata is corrupt | move it aside and load defaults; preserve Pi sessions |
| GUI metadata is legacy or unsupported | quarantine it and start version 3 defaults; do not migrate fields |
| selected workspace is temporarily unavailable | keep the selected metadata unchanged, report availability, mount nothing, and do not fall back to the process directory |
| saved workspace fails filesystem/layout validation with a matching available resolver | quarantine the complete source document before creating an unselected default |
| metadata exceeds 1 MiB or grows during read | stop after limit plus one byte; quarantine as corrupt |
| persistence worker is unavailable | `schedule`/`flush`/`shutdown` returns an error; surface it without claiming persistence |
| persistence finalization exceeds its one deadline | report timeout; never mark the pending revision persisted or retry from `Drop` |
| close begins while metadata changes arrive | reject late persisted-state mutations rather than silently dropping a newer revision |
| no coordinator or final snapshot schedule fails during close | report failure and follow the bounded removal policy; never synthesize a persisted revision |
| duplicate restored session/file tab | reject the workspace snapshot before dock load |
| two live file paths resolve to one canonical target | focus the existing logical tab |
| path escapes workspace | `PreviewState::Denied` or `WorkspaceError::Denied` |
| text preview is binary, invalid UTF-8, or over 1 MiB | explicit non-preview state; never read beyond limit plus one byte |
| image is over 32 MiB, corrupt, unsupported, or exceeds decoded limits | visible failure; no text editor/save/draft and no unbounded decode |
| image tab receives a stale load/decode or closes during work | reject the old generation; never replace a newer resource |
| directory/file path changes to an external symlink before open | reject before returning names or content; do not follow the substituted target |
| file path changes to a FIFO before open | reject non-regular input without blocking on an open or leaking a descriptor |

## 5. Good / Base / Bad Cases

- Good: Pi adds a new event type. The decoder produces `PiEvent::Unknown`, the timeline renders a fallback, and later events continue.
- Good: `bg_run` returns a running task snapshot. The launch tool card settles, while the detached task stays running until its notification updates the same task ID.
- Good: `alias/src.rs` and `real/src.rs` resolve to one contained file identity, so the second open focuses the existing tab.
- Good: an appearance change is scheduled, the app closes before the debounce, and the explicit final snapshot reaches disk through one bounded background finalization before window removal.
- Good: startup with a saved workspace B while running from directory A validates and mounts B, not A.
- Base: `active_workspace = None` stays unselected and mounts no workspace service or dock, even if the process directory is valid.
- Base: an empty session returns `get_state` and `get_entries` with no user messages; the UI stays settled and usable.
- Base: no version 3 metadata exists; startup renders defaults immediately and applies the background load result when available.
- Bad: one UI component casts raw JSON fields itself. Move that extraction into `crates/pi/src/protocol.rs` and consume a typed variant.
- Bad: mark a detached task completed because `bg_run` or `Agent` returned successfully. The result confirms launch, not terminal work state.
- Bad: parse `<task-id>` or `Status:` from text. Use the structured `details` payload and fall back without inference when it is absent.
- Bad: a session switch drops another session's runtime. Keep runtimes keyed by session until settled and releasable.
- Bad: the GUI edits a Pi JSONL name entry. Send `set_session_name` instead.
- Bad: accept a lexically normalized file path directly into the open-tab registry. Resolve it through the workspace service first, or symlink aliases can create duplicate buffers.
- Bad: call `fs::read` after checking metadata length. The file can grow or be replaced between calls; read from the opened handle through a limit-plus-one reader.
- Bad: replace a missing selected workspace with the process directory or call `WorkspaceId::from_canonical_root` while deserializing a persisted ID. Preserve the selected identity for an availability error; canonicalize only when opening a live workspace.

## 6. Tests Required

- JSONL fragmentation, CRLF, Unicode separators, malformed records, and oversize recovery.
- Current retry and compaction event field names.
- Dialog versus fire-and-forget extension methods.
- Streaming text, thinking, unknown blocks, and authoritative block/message end.
- Full and incremental history replay with entry-ID deduplication, leaf replacement, and preserved append order.
- System and hidden custom-message visibility, visible custom messages, state markers, and unknown-entry recovery.
- Exact persisted-message reconciliation plus semantic reconciliation for wrapped custom/summary entries.
- Tool progress replacement and `toolCallId` correlation.
- Background-task launch, status refresh, terminal notification, notification-before-launch, and malformed snapshot fallback.
- Detached subagent launch plus individual and grouped completion notifications sharing stable agent IDs.
- Per-session request and process-generation isolation.
- Fast provisional session ID generation without collisions.
- Version 3 metadata round trip, retired-version quarantine, corrupt/unsupported/unrestorable recovery to `active_workspace = None`, bounded reads, debounce coalescing, retry after failure, pre-debounce final snapshot, one-deadline timeout, and final-write errors.
- Restore with selected workspace B and process directory A: verify B's resolver is used and mounted; invalid B paths quarantine; unavailable B retains the selection without fallback. `None` skips the resolver factory and mounts nothing.
- Close tests assert the final revision is on disk before window removal, late theme/tree metadata changes are rejected, missing coordinator and final schedule failures are not successes, and finalization timeout does not trigger a `Drop` retry.
- Workspace/tab identity, live and restored symlink-alias convergence, escape rejection, stable missing-file identity, panel payloads, duplicate tabs, unknown panels, dock/layout bounds, and empty-root restoration.
- Workspace sorting, text/binary/oversized/missing states, traversal, symlink escape, and deterministic limit-plus-one preview reads.
- Directory, preview, editable load, and stat substitution tests use a pre-open hook to replace a parent or final component with an external symlink or FIFO; assert no outside data and no leaked descriptor.
- Live smoke test: Pi RPC `get_state` and `get_entries` return correlated responses without a model request.

Run:

```bash
cargo fmt --all -- --check
cargo check --workspace --all-targets --locked --offline
python3 scripts/test_client_daemon.py -- cargo test --workspace --all-targets --locked --offline -- --test-threads=1
cargo clippy --workspace --all-targets --all-features --locked --offline -- -D warnings
```

## 7. Wrong vs Correct

### Wrong

```rust
let event_type = raw["type"].as_str().unwrap();
if event_type == "tool_execution_update" {
    render(raw["partialResult"].clone());
}
```

This duplicates protocol knowledge in the UI and loses session, generation, and tool-call identity.

### Correct

```rust
match decode_record(raw) {
    DecodedRecord::Event(event) => conversation.apply(event),
    DecodedRecord::Response(response) => supervisor.resolve(response),
    DecodedRecord::Unknown(raw) => conversation.push_unknown(raw),
}
```

Decode once at the transport boundary, then render the typed projection.

### Detached activity

#### Wrong

```rust
PiEvent::ToolEnd { tool_call_id, .. } => {
    activities.get_mut(&tool_call_id).unwrap().state = ActivityState::Succeeded;
}
```

This confuses successful launch with successful completion and prevents later notifications from finding the activity by the extension's stable ID.

#### Correct

```rust
if let Some(projection) = adapt_tool_result(&result, Some(&tool_call_id)) {
    for snapshot in projection.snapshots {
        conversation.upsert_detached_activity(snapshot);
    }
} else {
    conversation.finish_generic_tool(&tool_call_id, result, is_error);
}
```

Structured adapters establish stable activity identity. The reducer owns lifecycle transitions; the renderer consumes typed state.

### Workspace selection and finalization

#### Wrong

```rust
let service = WorkspaceService::new(std::env::current_dir()?)?;
let restored = store.load_workspace_or_recover(&service);
// A valid None still mounts the process directory; selected B may be checked against A.
```

#### Correct

```rust
let restored = store.load_workspace_with(|id| WorkspaceService::new(id.as_path()));
// Mount only the resolver returned by SelectedWorkspaceRestore::Restored.
// SelectedWorkspaceRestore::Unselected mounts no workspace resource.
```

The store selects the identity; the shell only mounts its validated resolver.
Before native window removal, schedule the current snapshot and consume the
coordinator through `finalize` on a background task. Never claim success for a
missing coordinator, failed schedule, or `TimedOut` result.

### Workspace persistence

#### Wrong

```rust
let size = fs::metadata(&path)?.len();
if size <= MAX_PREVIEW_BYTES {
    let bytes = fs::read(&path)?;
}

registry.register(WorkspaceTabKey::file(WorkspaceFileId::new(input)?), panel)?;
store.save(&metadata)?; // UI event handler
```

This has three separate boundary errors: the preview read is unbounded after a race, the live tab key has not been resolved against the canonical workspace, and durable I/O blocks the UI thread.

#### Correct

```rust
let file_id = workspace.file_id(input)?;
let result = registry.open_or_focus(WorkspaceTabKey::file(file_id), build_panel)?;

let preview = workspace.preview(input); // worker/background executor
let revision = persistence.schedule(metadata.clone())?;
```

The file service in `crates/backend/src/files/service.rs` owns containment and canonical file
identity. Preview uses one bounded file handle, and the persistence worker owns
encoding, flush, and atomic replacement.

## Accepted runtime dependency forwarding

The [composition contract](runtime-dependency-composition-contract.md#3-contracts)
preserves all seven RuntimeAdapter methods, including event-ready wake,
dedicated typed extension errors without ordinary receipts, original stop
timeout/outcome, and normalized poll events. RuntimeDependencies captures lazy
policy; host identity, threaded workers, admission, release, validation, cleanup,
recovery and deadlines retain their existing owners. Genuine None invokes
neither boundary. Production legacy controller supervisor ownership and broader
typed owning/UI/native/SDK/provider/remote/task gates remain open.
