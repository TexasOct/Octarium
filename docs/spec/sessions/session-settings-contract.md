# Composer agent, model and thinking contract

[Session contracts](README.md) · [Spec index](../README.md)

## 1. Scope and trigger

Use this contract when changing session model or thinking controls, selection RPC decoding, retained selection state, or request recovery. It supplements [Pi RPC GUI Contract](../architecture/pi-rpc-gui-contract.md) and [UI Module Guidelines](../ui/ui-module-guidelines.md).

Pi owns effective selection, supported levels, defaults, and session JSONL.
`crates/pi/src/protocol/settings.rs` decodes typed payloads;
`crates/pi/src/offline.rs` runs the embedded session-free SDK helper with
read-only settings/model snapshots, memory-backed catalogs, native credential
storage and Pi extension/provider discovery.
`crates/backend/src/sessions/resource/settings.rs` owns transient local
choices, recorded ancestry settings and runtime confirmation separately;
`crates/backend/src/sessions/runtime/host.rs` owns accepted receipts and
unsent work. Under `crates/ui-sessions/src/`, `controller/opening.rs`
loads history and catalogs independently, `controller/settings.rs` coordinates
local intents and attached-runtime requests, `panel/settings.rs` renders the
retained controls, and `resource.rs` remains a compatibility facade.

## 2. Signatures

Normal requests carry a correlated GUI ID:

```json
{"id":"gui-N","type":"get_available_models"}
{"id":"gui-N","type":"set_model","provider":"p","modelId":"m"}
{"id":"gui-N","type":"get_state"}
{"id":"gui-N","type":"get_available_thinking_levels"}
{"id":"gui-N","type":"set_thinking_level","level":"high"}
{"id":"gui-N","type":"get_entries","since":"optional-entry-id"}
```

Typed protocol functions take `serde_json::Value`:

```rust
decode_payload<T: serde::de::DeserializeOwned>(data: Value) -> Result<T, String>
decode_model(data: Value) -> Result<AvailableModel, String>
decode_models(data: Value) -> Result<Vec<AvailableModel>, String>
decode_levels(data: Value) -> Result<Vec<ThinkingLevel>, String>
decode_selection(data: Value) -> Result<SelectionSnapshot, String>
AvailableModel::identity(&self) -> ModelIdentity
ThinkingLevel::as_str(&self) -> &str
ThinkingLevel::is_known(&self) -> bool
```

The compatibility decoders share `decode_payload` and its Serde error
translation. `ModelCatalog { models }` and `ThinkingLevels { levels }` are
exported typed envelopes. Thinking levels serialize as plain strings; known
names derive from their variant spellings, and unknown strings remain verbatim.

The controller accepts `settings_intent<C: AppContext>(&mut self, id: &SessionId, intent: SettingsIntent, cx: &mut C)`. Clients return the exact backend-advertised `SettingAction`, preserving opaque identities and any settings fence; they never reconstruct actions from labels, current values or provider names. The panel sink receives its originating `SessionId`; it never resolves a target from later sidebar or dock selection.

## 3. Contracts

### Project agent selection and immutable session ownership

Backend-owned `SettingsControls` describes the fixed agent/model/thinking/options slots and connect/refresh/retry entrances. It carries displayed values, labels, enabled/loading/error states, ordered choices, accessibility metadata and exact submission actions. The composer renders those descriptions in the agreed slot order; it does not infer availability or provider policy. Unsupported slots are absent, not fabricated placeholders.

Bootstrap snapshots may arrive before the dock creates a session resource. Retain each immutable snapshot with its original service cursor and adopt it through the same identity/revision checks when opening the tab. Full resnapshots replace that cache; matching release, observation closure and successful tab retirement invalidate cached authority.
Desktop injects all concrete registrations through `RuntimeDependencies::from_registry`;
Backend's `AgentDirectory` owns lookup, catalog conversion, per-session capabilities,
native source policy and runtime dispatch. `octarium-agent-protocol` is only the
neutral vocabulary/ports crate, not the access service. UI and Desktop never
reinterpret native messages to select an implementation.

`BackendStateV1.project_agents` stores a mutable new-session default keyed by
canonical `ProjectId`. `session_agents` stores immutable ownership separately.
Missing old bindings resolve through the explicitly injected legacy key, never
through today's project default. Changing a default freezes legacy ownership
before publishing the new value; unknown registered-agent keys are refused.
The additive fields default empty when reading existing version-1 state.

`session_bindings` stores local session/workspace/agent plus agent-native ID,
locator and optional authority atomically in the same backend document. Local
IDs route UI, drafts, dock and resources only; Pi creates its own native ID and
Codex creates a thread ID. Native bindings require registered ownership, a valid
agent/locator/authority, and uniqueness of both local ID and `(agent, native ID)`.
Existing bindings are immutable. Deleting membership prunes its binding, agent
and membership epoch together; native agent stores remain untouched. Epochs
fence delayed startup/opening/snapshot adoption against delete-and-recreate.
Codex validates the complete opaque locator against its recorded authority.

Project catalog reads are side-effect-free and run off the foreground/Backend
pump. Explicit preference writes have a separate completion. Dropping a page or
observer does not undo an admitted preference write. Page/project/request fences
prevent late catalogs from replacing another selection. Model and thinking
choices are cleared while a different agent's catalog is loading. Failed model
discovery preserves the agent chooser and offers Retry rather than Pi fallback.

A new session carries `SessionInitialState.agent` together with its selected
model/thinking. Desktop requests `CreateSessionInitialized` asynchronously;
Backend persists membership and agent ownership before the UI adopts metadata,
mounts the tab or delivers the first prompt. A rejected source adaptation cannot
claim ownership. Existing sessions ignore replacement initial settings.

Choosing another agent from an existing session submits one
`CreateSessionWithProjectAgent { workspace, agent }` intent. Backend validates the
candidate before one durable transaction changes the project default and creates
fresh membership, immutable agent ownership and a membership epoch. It freezes
legacy ownership in that same transaction. Ordinary `CreateSessionInitialized`
does not change the project default. There is no preliminary `SetProjectAgent`
write, split fallback or compensating rollback after uncertain commit.

Only the original successful `SessionCreated` result permits a distinct session
in the source Dock group. This path never rebinds, restarts, closes, or clears the
source session/history/draft, and creation itself does not start the new runtime.
Failure or uncertain completion opens no new tab. Publication rechecks the exact
source entity, open/unprepared state, mounted registration, group, workspace owner
and navigation serial. Creation-page admission has its own cancellation token;
late results after navigation cannot resurrect an abandoned draft page.

Discovery aggregates each adapter's own catalog/root (or the explicit captured
storage override), skips sessions already owned by another workspace, and
rejects visible duplicate IDs or conflicting provenance atomically. Discovery
alone admits no membership. Retention commits its discovered agent with membership.
History previews, settings, prefix validation, optional queue/subagent ports and
runtime continuation use the exact session owner, not a global default.

### Agent-neutral capability seam

The wire shapes below describe Pi only. Backend consumes `octarium-agent-protocol` intents,
selection values and registered capabilities; it does not require every agent
to expose Pi's optional reasoning controls. A registered implementation without
`ThinkingLevels` supplies no synthetic thinking value, receives no thinking-level
read, and satisfies that optional synchronization obligation while state/history
keep their original receipts and fences. Effective model confirmation remains
required for implementations declaring ModelSwitch or ThinkingLevels. Minimal
fixed/model-less implementations may omit both values.

Dormant startup model choice is not live model switching: an available catalog
model can be selected without ModelSwitch or reasoning metadata. Attached model
setters require ModelSwitch; reasoning changes require ThinkingLevels. Static
refusals precede startup/mutation after existing identity/lifecycle/single-flight
guards. A direct host lacking a profile retains the historical mandatory model/
thinking bootstrap and adapter-owned refusals; it does not advertise full support.
Pi's registered profile declares these features, so its confirmation sequence and
validation remain unchanged. Test-only Pi codec/process dependencies are permitted.

### Session-discovered settings authority

An adapter may supply optional `SessionSettingsFacts` with a configuration
revision, effective feature availability, model/reasoning choices, input policy,
additional options and uncertainty-resolution authority. Static capabilities
promise implemented ports, not that every session exposes every selector. When
these facts are absent, the existing Pi/native Codex requirements remain intact.
When present, the complete current snapshot decides whether model and reasoning
confirmation are required. Missing controls never manufacture a model or `off`.

Keep opaque option/value identities separate from advertised labels, descriptions
and groups. Preserve server order and primary-selector metadata. Reasoning rows
are single-line, with advertised descriptions exposed only on hover; absent or
blank descriptions create neither supporting text nor a tooltip. Model and
additional-option inline details are unchanged. Only the actual
primary model/reasoning selectors are excluded from additional options; another
option of the same category remains accessible. Valid advertised opaque reasoning
values are selectable for session-discovered controls; Pi's disabled unknown-level
rule below still applies to its legacy catalog contract. Complete replacement
retires removed options and choices, rather than merging them back.

Explicit Connect uses the existing runtime-intent owner and sends zero prompts.
Render, popup opening and offline catalog reads do not create a process. Attached
bootstrap accounts for correlated selection, applicable levels and history before
first delivery; an early settings observation is not bootstrap completion and
cannot replace the native-identity persistence barrier.

Internal runtime-mutex contention may retain a known-unsent selection or levels
read under its original lease, selection context, lifecycle and absolute operation
deadline. History has separate deferred custody with its own lease, lifecycle and
absolute 30-second admission deadline; settings completion, failure or a new
selection context cannot discard it. Its captured context only gates attachment
synchronization, not history validity. Retrying local pre-send admission neither
resets the budget nor repeats an accepted RPC. Bootstrap gets a receipt only after actual
transport acceptance. An adapter refusal (including Busy or backpressure) remains
a failure; it is not reclassified as lock contention. Setters and accepted reads
are never replayed by this mechanism.

Session-discovered mutations capture the original runtime lease and configuration
revision and revalidate advertised membership before transport and confirmation.
All generic options, including legacy modes and booleans, require a visible
session-only decision. Cancel has initial focus; Escape cancels; editor submission
cannot apply the decision. Apply retains the original fence, never rebases it.
Stale authority, deactivation or closing dismisses it without a setter. This
uniform rule does not infer safety from untrusted labels or categories.

A successful enqueue is not remote confirmation. Config mutations use their
actual correlated outcomes and complete returned snapshot; legacy mode success
also needs a matching authoritative mode observation. Failure/timeout retains an
unknown outcome when effect cannot be excluded. Cached reads cannot resolve that
uncertainty, and Retry never replays a setter. These facts are session-only, not
project defaults, persisted launch preferences or another settings engine.

### Codex live-settings authority

Codex normalizes its own installed-version protocol rather than translating Pi
wire verbs. For App Server 0.165.0, live model/reasoning mutation uses the
experimental `thread/settings/update` endpoint; initialization declares that API
capability. Its empty acknowledgement alone does not confirm effective selection.
Admit one settled-session mutation at a time, correlate its request receipt, then
validate fresh `thread/settings/updated` authority and the actual selection. A
same-value mutation requires a post-acknowledgement `thread/read` of the same
persistent thread even if an earlier matching event was observed. Do not resume,
rebind, start a hidden turn or invent local confirmation to force a setter through.

Preserve initialized provider, canonical workspace, complete sandbox policy,
approval policy/reviewer and permission profile. Default workspace-write and
explicit read-only sessions retain their respective effective policy through
settings changes and public resume. SetModel may confirm a model whose effective
reasoning effort is null; SetThinking still requires the requested known level
and unchanged model. Native settings notifications have no mutation ID, so these
checks do not claim attribution against independent concurrent native writers.
Errors, missing acknowledgements, stale/foreign facts or changed authority cannot
publish requested values as confirmed success. See the
[Codex verification record](../../plans/10-29-agent-adapter/codex-verification.md)
for the installed/deterministic evidence boundary.

### Payloads and identity

`get_available_models.data` is `{ "models": [...] }`. Each typed model requires string `provider`, `id`, and `name`, plus boolean `reasoning`; unrecognized metadata survives in `AvailableModel.metadata`. Identity is the exact provider/ID pair. Supplied names, provider IDs, and model IDs remain verbatim.

`set_model.data` is the selected model directly. It does not contain the resulting thinking level. Successful `set_thinking_level` may omit `data` and may clamp or make no effective change. Neither acknowledgement proves the complete selection. `get_state` decodes required session identity, optional model/thinking, and optional streaming/compaction flags. Existing session-identity quarantine still runs for a stale selection context with a correlated receipt. For Pi (and other implementations declaring the corresponding capabilities), a synchronizing response without required effective model or thinking is a synchronization failure.

`get_available_thinking_levels.data` is `{ "levels": [...] }`. Known values are `off`, `minimal`, `low`, `medium`, `high`, `xhigh`, and `max`. Preserve future strings as `ThinkingLevel::Unknown`; label them explicitly as unknown and disable their menu choices. Query Pi instead of inferring support from model names or copying provider algorithms. A non-reasoning model exposing only `off` has a disabled thinking control with a localized explanation.

### Confirmation and ordering

`SessionSettings.confirmed` holds the attached runtime's snapshot independently of recorded history markers. `runtime_confirmed` indicates whether that snapshot still belongs to an attached runtime. The toolbar prefers attached confirmation, then transient local selection, then recorded history. Local selection never sets `runtime_confirmed`. After release, retain the effective selection transiently and invalidate generation-bound levels. Startup fallback/clamping can disagree with history; history must not replace runtime confirmation. The composer has no Last Known footer.

Opening or restoring a tab never starts Pi RPC. Dormant Refresh/Retry loads SDK catalogs; model/thinking intents validate against SDK-supplied per-model capabilities and update only the originating resource. Explicit local choices survive late catalog/default and history results. For Agents with offline settings discovery, capture selection at actual prompt startup and pass separate `--provider`, `--model`, and `--thinking` argv values before flushing any prompt. Session-discovered Agents instead launch without replaying cached provider/model/thinking choices; those retained values are display evidence only until the connected session reports its effective configuration. Its first input can own connection and correlated bootstrap without a separate Connect action. Opening/load tokens reject closed/reopened resources, superseded catalogs, runtime attachment, and advanced history. History failures must not finish the independent catalog operation. Tests inject catalogs instead of reading developer stores.

Resolve project trust before applying project settings, using Pi's noninteractive resolver and read-only trust snapshots. Do not create trust locks. Dormant catalogs execute extension factories through native Pi services, including asynchronous provider and virtual-model registration; they do not create an AgentSession or emit session lifecycle events. Surface settings and extension loading/registration diagnostics through read failure and Retry. Individual live provider refresh failures are nonfatal: retain the SDK's available catalog and log each provider diagnostic to stderr. Virtual selection uses registered catalog facts, including unavailable models: a registered virtual marker holds across physical replies, while a removed registration falls back to the physical answer. For saved messages without a thinking marker, use global/`medium` continuation thinking, independently of new/model-switch per-model defaults. Avoid inferring fallback thinking from an unavailable model. Pending opening reads do not consume supervisor-contention retries or lose the first deferred prompt.

After successful new runtime attachment, `LocalBackendWorker::sync_session_runtimes(&mut self) -> Vec<SessionId>` starts the existing attached Refresh sequence. Begin `Synchronizing` and stamp the current selection context before issuing `get_state`; confirm the current model, its thinking levels and serialized history through existing correlated receipts. Repeated synchronization of the same generation must not start another operation. A metadata-only runtime attachment (such as persistent rename) has no turn-completion event: a correlated, current `get_state` explicitly reporting both `isStreaming: false` and `isCompacting: false` may retire `Starting` to `Idle` when the conversation is already finished. Missing flags, failed/stale reads and work already moved beyond `Starting` must not clear activity. Opening a model popup is not required to obtain current-runtime thinking choices. Preserve first-prompt ownership, captured startup arguments and the once-only delivery/history chain. See [Session Composer Transitions](session-composer-transitions-contract.md) for the executable attachment and draft contracts.

Allow one mutation per session until synchronization finishes. Both model and thinking changes can occur during Streaming, Retrying or Compacting. The backend projects supported choices, catalog/loading state, uncertain outcomes and operation eligibility into the control inventory. The panel adds only local lifecycle/focus/pending guards and rechecks that the exact action remains advertised and enabled. The backend independently validates every mutation, including model-bound thinking choices and exact live-settings lease/revision fences. A run beginning after the model popup opens does not invalidate confirmation; recheck the remaining eligibility gates and target the originating session. Do not queue, abort or restart the run for a settings change. Pi applies the updated selection to subsequent request preparation; an already prepared or in-flight provider request keeps its captured selection.

The attached typed Backend setter path uses single-flight, runtime-start and transport admission without requiring a settled turn. Dormant typed choices retain their separate active-work/deferred-prompt and SDK-capability checks. Automatic attachment initialization preserves these paths; this policy does not establish complete direct typed-setter eligibility enforcement.

Ordinary settings flow is setter acknowledgement, `get_state`, then model-bound thinking levels. It neither requests nor waits for `get_entries`; model/thinking confirmation and history are independent async chains. Do not send the confirming read alongside an awaiting setter: Pi handles input lines concurrently. An operation has `Loading`, `Setting`, or `Synchronizing` stage and a 30-second deadline. Only initial attachment/first-prompt bootstrap additionally requires its correlated history fence. Model changes may apply Pi's per-model/global thinking default before clamping.

Accepted receipts carry selection context and deadline; process routing also checks session and generation. Reject replies from earlier contexts, including old startup snapshots and old-model capability lists. `levels_model` must match the confirmed model before a thinking mutation is allowed.

Serialize/coalesce explicit history reads, including attachment bootstrap, compaction refresh and cursor recovery. Preserve outstanding `get_entries` receipts during a settings timeout so a late reply remains correlated. An explicit history refresh waits behind that receipt and requests its refresh after it settles. A rejected cursor triggers one full replay. History refusal/failure must release recovery custody and cannot fail unrelated settings; only the current attachment's required history fence can fail its synchronization. Settings-only entries advance the actual append cursor and leaf without adding messages. The cursor is distinct from the active leaf.

`thinking_level_changed` is live feedback with no request or entry ID. Decode it once, update typed current state, and reconcile through fresh state reads independently of history. Do not invent a marker ID or move the history cursor from that event.

### Recovery and persistence

Only unsent runtime intents may survive prompt-driven startup. Dormant parameter choices are resource state, not queued setters. Protect pending attached-runtime settings from idle release. Accepted setters must never be replayed after timeout, process exit, or failed post-ack synchronization. Attached-runtime `Retry` re-reads effective state/capabilities without initiating history; attachment bootstrap retains its separate history requirement; dormant Retry reads saved history and SDK catalogs. Keep read failure, rejection, synchronization failure, unknown accepted outcome, and busy feedback distinct.

Do not add settings to `UiMetadata`, change global defaults, or patch Pi JSONL. Existing flushed runtimes append setting entries. Setup-only local selections need not survive exit. Reopening first displays saved active-context selection without a runtime; a later attached confirmation owns fallback/clamping outcomes.

### Installed SDK discovery

`crates/pi/assets/offline-settings.mjs` owns SDK discovery for both dormant catalogs and legacy history normalization. Explicit `OCTARIUM_PI_SDK_PATH` and `PI_PACKAGE_DIR` overrides remain authoritative: a bad explicit SDK directory fails rather than selecting another installation.

A selected `OCTARIUM_PI_PATH` or PATH executable may be a package-owned binary or a managed shell launcher. Follow the launcher's real path and read its sibling `../install/current-version`; the SDK package is `install/releases/<version>/node_modules/@earendil-works/pi-coding-agent`. Walking executable parents alone cannot discover managed releases. Also support `PI_MANAGED_INSTALL_ROOT`. Preserve workspace Node package resolution ahead of the default `~/.pi/agent/install` fallback so an unrelated home installation cannot replace a working local package.

Read the active version on every helper invocation. Accept only one release-directory name using letters, digits, `.`, `_`, `+`, and `-`; reject empty names, `.` and `..`, path separators, and whitespace. Confirm the SDK manifest's package name before importing. Missing or unusable automatic candidates may fall through to other candidates. Never scan for a highest release or execute a launcher to discover a package.

| Environment key | Boundary meaning |
| --- | --- |
| `OCTARIUM_PI_SDK_PATH` | Explicit SDK package directory; highest priority |
| `PI_PACKAGE_DIR` | Pi package-directory override |
| `OCTARIUM_PI_PATH` | Selected Pi executable; resolve its own package or managed installation |
| `PI_MANAGED_INSTALL_ROOT` | Automatic managed-install root containing `current-version` and `releases/` |
| `PI_CODING_AGENT_DIR` | Pi configuration directory, independent of the installation root |
| `OCTARIUM_NODE_PATH` | Node executable used by the Rust helper boundary and its regression suite |

### Retained interaction

The model popup retains its list entity and consumes backend-supplied labels, groups, selection and accessibility metadata. Model rows expose `Role::ListBoxOption`, the advertised accessibility label, selected state, and an explicit check icon. Search uses the advertised row metadata. Thinking descriptions remain hover-only, and selected values come from the backend inventory.

Confirmation returns focus to the textarea. Escape returns to the trigger without mutation. Outside click preserves its destination. Popup Enter must not submit the composer. Clear search on closure; close stale menus on panel deactivation and locale changes while retaining input, list, and Prompt/Steer/FollowUp drafts. Window-bearing callbacks use their supplied `Window` with `WeakEntity::update`.

Keep truncated model triggers with full tooltips, viewport-bounded popups, toolbar wrapping, and visible Send/Stop/End actions. Application text uses typed English/Chinese `MessageId` values. Runtime values remain untranslated.

## 4. Validation and error matrix

| Condition | Required result |
| --- | --- |
| malformed model/state/level payload | read or synchronization failure; no false confirmation |
| successful thinking setter without `data` | confirm effective state, even with no event or entry |
| missing model or authentication rejection | session-scoped rejection; retain last confirmation |
| setter accepted, later confirming read fails | synchronization failure; retry reads only |
| accepted setter acknowledgement times out | unknown outcome; never resend automatically |
| runtime exits or is replaced | invalidate generation-bound confirmation/capabilities; no replay |
| startup/read reply belongs to old context | ignore its selection; preserve identity quarantine |
| history receipt outlives settings deadline | retain receipt; correlate late response and coalesce retry |
| duplicate settings mutation | reject/coalesce without overlapping setters |
| dormant choice during active work or deferred prompt | refuse without starting Pi or sending a setter |
| run begins while a popup is open | permit a valid model/thinking choice; preserve run and drafts |
| unknown thinking value | explicit unknown label; disabled choice; raw value preserved |
| non-reasoning model with only `off` | explain unavailable adjustment |
| empty catalog, no search match, or catalog error | distinct empty/no-match/error presentation and retry |
| managed launcher has no SDK manifest among its parents | resolve the active release from installation metadata |
| managed version changes | next helper invocation reads the new active release |
| automatic managed candidate is missing, malformed, or incomplete | fall through when possible; otherwise report the SDK/load error |
| explicit SDK override is invalid | report that failure; do not silently use another installation |

## 5. Good, base, and bad cases

Good: switching from extended-capability model A to restricted model B confirms B's model and Pi-selected thinking, refreshes B's levels, and advances history once. Session C's selection and draft remain unchanged.

Good: a setter times out after delivery. The UI reports unknown outcome and retries with reads. A surviving history receipt still resolves before the coalesced refresh.

Base: a same-level thinking setter acknowledges without payload, event, or entry. State and capability reads confirm the unchanged effective value.

Base: a setup-only session exits before its first message. Reopening follows Pi's defaults; GUI metadata contains no alternative durability record.

Bad: use display names or filtered row indices as selection identity, infer levels from a provider name, treat history as runtime confirmation, or resend a setter to repair an uncertain outcome.

## 6. Required tests and assertion points

- Protocol: direct model payload versus wrapped payload; omitted setter data; malformed lists; optional state fields; unknown metadata/levels; live thinking feedback adds no marker or cursor.
- Domain/resource: settings-only cursor/leaf advancement and deduplication; complete three-part synchronization; honest failure on runtime invalidation.
- Controller (`controller/tests/settings.rs`): acknowledgement-before-read, clamp/no-op confirmation, read-only recovery, stale startup/state/levels, startup/deferred work, busy/delivery/timeout/exit, idle protection, dormant last-known versus runtime no-op, serialized history and one-shot cursor recovery. `settings_timeout_preserves_history_receipt_for_late_reply_and_retry` asserts the late receipt remains correlated and retry never overlaps history reads.
- Backend (`backend/tests/attached_initialization.rs`): usable dormant reasoning catalog, actual first Prompt startup/delivery, automatic current-generation state/model-bound levels/history reads, stale/duplicate replies, thinking setter, and timeout/retry behind the original outstanding history receipt. Controlled host fixtures must answer the new initialization reads while preserving their original stop/join deadlines.
- Rendered panel (`panel/tests/settings.rs`): actual pointer opening/search/click and arrow/Enter paths, originating session, settings-operation recheck, active-work model/thinking changes, unchanged drafts, confirmation focus, Escape, outside-click destination, locale/entity retention, checked thinking interaction, explicit unknown label, and all three draft slots.
- Native review: final binary with isolated metadata/session roots; searchable provider groups, checked levels, accessible options, long/narrow/short layouts, both locales/themes, pointer/keyboard and focus behavior. Compare UI results with fixture RPC logs. Actual bundled Pi contract checks use dummy local providers and record zero provider requests.
- SDK discovery (`crates/pi/tests/node/offline-settings.test.mjs`, also run by `octarium_pi::offline` Cargo tests): invoke the complete embedded helper with isolated SDK/history fixtures. Cover default home and custom managed roots, direct/symlinked launchers, explicit override precedence, legacy package executables, workspace package resolution, active-version changes, malformed/missing metadata, and failure/fallback behavior. Assert the imported fixture identity and that no launcher ran. A real installed-SDK catalog smoke test must preserve configuration file contents and modification times.

Run formatter, locked all-target check/test, strict Clippy, exact Fluent catalog tests, and UI architecture tests. Source/test evidence does not substitute for native popup behavior or actual Pi persistence evidence.

Run the focused discovery suite with `node --test crates/pi/tests/node/offline-settings.test.mjs` and the locked workspace gates in [Directory Structure](../architecture/directory-structure.md).

## 7. Wrong versus correct

Wrong:

```text
send(set_model)
send(get_state)             // Can sample the old selection before the setter finishes.
on_timeout: send(set_model) // Can repeat an already accepted change.
```

Correct:

```text
send(set_model)
on_correlated_ack: send(get_state)
on_confirmed_state: request_model_bound_levels
on_attachment_bootstrap: additionally_request_correlated_history
on_unknown_outcome_or_sync_failure: retry_confirming_reads_only
```

Wrong: set the toolbar from a late `model_change` history marker after startup selected a fallback. Correct: retain the marker as a recorded fact and render the confirmed runtime snapshot while attached; after release, use transient local/recorded selection without claiming runtime confirmation.

Wrong: treat a managed `bin/pi` launcher as an npm package entrypoint and only walk its parents for `package.json`. Correct: follow its real path, read `install/current-version`, and validate the nested SDK package in that selected release. An ordinary npm package-owned executable still uses the parent walk.

## Verified local backend attached-settings projection

The subsequent composed capacity increment has independent PASS with436 distinct
Backend/API tests. ModelOption and SelectedModel each carry context_window:
Option<u64>, copied from their own AvailableModel by the shared constructors.
The sole private conversion reads contextWindow with Value::as_u64: zero,
positive integers and u64::MAX survive; missing/null/negative/fractional/float/
string/bool/oversized values remain None. Selected capacity is independent of
catalog membership and same-identity catalog capacity; recorded selected_model
stays None. Actual correlated get_state, explicit local refresh, retained used
context_tokens123 and Session/Settings query/event/bootstrap/overflow agreement
are checked without changing work/send/start/completion/deadlines. No fallback,
percentage arithmetic, new runtime/UI authority or persistence/wire change occurs.
See the executable capacity and fixture record
for the seven-section contract, current hashes and separate failure chronology.
This scope accepts no production typed UI/editor/composer/close or whole task.

### 1. Scope and trigger

Apply this section to attached settings in `LocalBackendWorker`, its private
`backend/session_projection.rs`, and typed settings queries/events. This increment
has independent headless acceptance. Dormant local selection is separately accepted below;
saved opening/history is now independently accepted under
[its backend contract](saved-opening-history-contract.md). First-prompt receipts
are subsequently accepted under [their delivery contract](first-prompt-delivery-contract.md);
exact release and production UI ownership remain open.
The controller contract above still describes the required broader behavior.

### 2. Signatures

Existing internal signatures, read from the delivered source:

```rust
LocalBackendWorker::pump(&mut self) -> usize
LocalBackendWorker::project_session_response(
    &mut self, id: &SessionId, generation: u64, response: RpcResponse,
) -> bool
LocalBackendWorker::refresh_attached_settings(
    &mut self, key: &SessionKey,
) -> Result<CommandResult, BackendError>
RuntimeService::correlate(
    &mut self, id: &SessionId, request_id: &str,
) -> Option<PendingCommand>
RuntimeService::set_settings_context(&mut self, id: &SessionId, context: u64)
RuntimeService::history_pending(&self, id: &SessionId) -> bool
```

The two last helpers are `pub(crate)` and were approved as a narrow service
lease expansion. Projection is `pub(super)` in a private module. `RpcResponse`
remains internal; no raw response bridge was added to `octarium-api`.

### 3. Receipts and publication

The runtime host owns `pending: HashMap<String, PendingCommand>`. Only transport
acceptance inserts an issued ID with `kind`, `cursor`, `context` and `deadline`.
Correlation removes it once. The context helper updates the existing host before
issuance; `history_pending` inspects outstanding `get_entries` without consuming
anything. Backend coalescing/recovery sets coordinate reads, not duplicate receipts.

Pump uses `RuntimeService::drain`, synchronizes retained generations, and routes
service/resource events before projection. It synchronizes again and ticks settings
deadlines before publishing changed snapshots. `SessionChanged` and settings queries
use the same projection. Settings-only publication advances the event cursor
independently of transcript revision; a full history reducer call may change that
revision. `confirmed_lease` carries actual service, session and attached generation
only while runtime confirmation is valid. Transport admission alone confirms nothing.

### 4. Failure and lease matrix

| Condition | Delivered behavior |
| --- | --- |
| Unknown/duplicate issued ID | No projected settings mutation or extra confirming read |
| Foreign session/generation event | Routing rejects before consuming the owning receipt |
| Correlated foreign `get_state.sessionId`, even at stale context | Quarantine and stop the actual generation; clear runtime confirmation |
| Stale selection context with matching identity | Consume the receipt once; ignore selection and issue no levels read |
| Successful setter acknowledgement | Start `get_state`; thinking acknowledgement may omit data |
| Effective state decoded with model and thinking | Confirm actual lease, then request model-bound levels and serialized history |
| State, levels or history still pending | Keep synchronization pending until all three complete |
| Setting rejection / confirming read failure | `Rejected` / `SynchronizationFailed` in query and event |
| Loading / Setting / Synchronizing deadline or exit | `ReadFailed` / `UnknownOutcome` / `SynchronizationFailed`; no accepted setter replay |
| Read transport contention | `Busy`; other read delivery refusal reports synchronization failure |
| History receipt survives settings timeout | Retain correlation; Retry coalesces behind it; stale selection cannot confirm |
| Cursor rejected | One full read; preserve raw entries, actual append cursor and independent leaf |
| Exit or generation replacement | Invalidate confirmation and generation-bound capabilities; no replay |

These outcomes use existing `SettingsFailureKind` mapping and session-scoped
`BackendError`. They do not establish terminal completion for unrelated commands.

### 5. Good, base and bad cases

Good: a thinking setter acknowledges without data, state confirms Pi's clamp,
and levels plus history finish synchronization under the same live lease.
Base: Pi confirms the unchanged effective value with no event or new entry.
Bad: use setter admission as confirmation, consume a receipt before generation
routing, or publish a generation captured before final synchronization.

### 6. Executed checks and assertion points

The independent receipt `/tmp/mpi-check/settings-independent-75296/` records
backend integration 34 passed, 0 failed, 0 ignored (223 filtered), and sessions
64 passed, 0 failed, 0 ignored (193 filtered). Strict backend lib/tests Clippy,
scoped rustfmt and scoped diff whitespace all exited 0. Its 291 input hashes
match before/after and all 29 original backend test bodies match the composed
baseline. The implementation receipt separately captured 142 stable inputs;
these inventories have different scopes. No Cargo command was rerun to document them.

Preserve the five added backend controls for acknowledgement ordering/clamp/no-op,
query/event rejection, retained late history and serialized Retry, stale state,
and identity quarantine/exit. Their queued runtime uses actual issued IDs and
production `decode_record`, poll, drain and routing. Keep original test identities
and assertions, including the three-part synchronization/exit resource control.
Complete fingerprints, logs, failure provenance and next gates are recorded in
the active task's `research/recovered-attached-settings-contract.md`.

### 7. Wrong versus correct

Wrong: an isolated target proves stable source, or a queued runtime proves actual
Pi/provider/native execution. Correct: compare compiled inputs before/after,
retain full logs and terminal exits, and label headless evidence by its scope.
The original interrupted control remains exit 101 with 29 passed, 4 failed,
0 ignored; original UI 521/18 and workspace fmt exit 1 remain unresolved.

## Verified backend dormant local selection

### 1. Scope and trigger

Only dormant-local-selection is accepted by the independent recheck. Apply this
contract to `crates/service/src/session.rs` and `crates/service/src/tests.rs`.
Saved opening/history has a subsequent independent PASS under
[its backend contract](saved-opening-history-contract.md). First-prompt/deferred
receipts are subsequently accepted under [their delivery contract](first-prompt-delivery-contract.md).
Exact release and full B2-L/L3/B3/B4/B5 remain open. Preserve the
accepted attached-settings and activated-preference contracts.

### 2. Signatures

Existing worker methods, with receiver and argument types preserved:

```rust
pub(super) fn settings(&mut self, session: SessionKey, intent: SettingsIntent)
    -> Result<CommandResult, BackendError>
fn apply_local_choice(&mut self, session: &SessionKey, intent: SettingsIntent)
    -> Result<CommandResult, BackendError>
fn refresh_settings_catalog(&mut self, session: &SessionKey)
    -> Result<CommandResult, BackendError>
pub(super) fn session_settings(&mut self, session: SessionKey)
    -> Result<QueryResult, BackendError>
pub(super) fn publish_session(&mut self, id: &SessionId)
    -> Result<(), BackendError>
```

### 3. Selection and recovery contract

Without an attached generation or start reservation, Model/Thinking changes
validate local SDK facts and return `Applied { revision: 0 }`. Exact provider/ID
identity selects both the model and its capability record. Model changes require
a known `default_thinking` present in that record's levels. Thinking changes
require a known level in both the current levels and capabilities, with
`levels_model` matching the local model. Success sets `local_explicit = true`,
leaves `runtime_confirmed = false`, clears the ordinary failure and publishes.
It issues no runtime start or setter and supplies no confirmed lease.

Dormant Refresh/Retry reads the offline catalog. Unless the choice is explicit,
`OfflineSettings::selection` resolves models/capabilities/default/recorded facts
for this session. Explicit choices survive refreshed defaults; `sync_local_levels`
rebinds levels to that model.
The original synchronous catalog receipt does not establish late asynchronous
opening adoption. Current refresh_settings_catalog delegates to
start_opening_catalog; asynchronous completion/adoption is governed by the
separately accepted [opening/history contract](saved-opening-history-contract.md).

If an accepted setter leaves `Sync` or `UnknownOutcome` after exit, every local
Model/Thinking refusal preserves the complete original settings snapshot,
including failure detail/context and confirmation. This guard runs before
dormant lifecycle/choice checks can overwrite the failure. It publishes the
unchanged projection and returns session-scoped Busy. Only explicit Refresh/Retry
can recover; a second choice must not clear the failure or bypass recovery.

#### B5-37 prompt policy completion (pending independent acceptance)

The earlier contract above explicitly guarded local Model/Thinking choices.
This paragraph completes the Prompt policy to preserve the original B5-37
unsent-payload protection requirement; it is not a claim that prior documentation
already specified Prompt refusal.

An actual settled `Sync` or `UnknownOutcome` failure also refuses a new Prompt
and terminates a still-unsent retained Prompt owned by the same session with
`Busy`, with an explicit “Refresh or retry settings before submitting” diagnostic.
Keep the original settings failure, detail, context and confirmation visible;
the prompt's Busy feedback must not replace that provenance. Restore the owning
UI payload exactly once to its original draft slot, preserving images and later
edits. Successful explicit Refresh/Retry permits a new submission with a new
RequestId; it never replays the refused original.

Refresh/Retry admission does not discharge this protection. The authoritative
settings owner retains the original uncertain failure while recovery is pending
or fails, and arms only the explicit operation's current context. Attached
recovery succeeds only after matched state, levels and history complete; dormant
recovery requires successful matched catalog adoption. Background synchronization
or unrelated/new contexts cannot clear that failure. Ordinary initial
synchronization, without an earlier uncertain outcome, remains permitted.

Ordinary in-flight `Synchronizing` is not a settled failure. Read failures retain
their existing `ReadFailed` behavior. Existing source/lease/generation invalidation,
close and quarantine refusals keep their precedence; an unrelated or stale owner
must not be relabelled Busy. Stop, close and explicit Refresh/Retry remain available.
In particular, new quarantined admission is Stopping before settings Busy. An
already admitted unsent prompt whose quarantined physical stop is still held
retains its original deadline; uncertain settings must not turn that retained
owner into early Busy or renew it. Definitive source/generation/close invalidation
still takes precedence over waiting for that deadline.
Already accepted native input or queue entries cannot be revoked or sent again by
this policy. See the [first-prompt contract](first-prompt-delivery-contract.md)
for the unsent observer and delivery-order boundary. Implementation candidates
and unexecuted fixtures do not establish independent acceptance.

### 4. Validation and error matrix

| Condition | Delivered result |
| --- | --- |
| Wrong backend/workspace; absent retained session | Scope validation error; `NotOpen` respectively |
| Existing settings operation | `Busy`; retain the in-flight operation |
| Start reservation without generation | `Starting`; no local mutation |
| Dormant accepted-outcome Sync/UnknownOutcome | `Busy`; preserve failure/context/confirmation across repeated refusals |
| Closing/workspace preparation, active work, catalog loading or deferred prompt | `Busy`; no start/setter |
| Unknown model/provider, missing SDK default/capabilities, unknown or unsupported thinking, mismatched levels_model | `Rejected`, visible through settings query/event |
| Successful local choice | `Applied { revision: 0 }`; local explicit choice, no runtime confirmation/lease |
| Successful dormant Refresh/Retry | SDK facts/default adoption; preserve explicit choice; no accepted setter replay |
| Offline catalog failure | `ReadFailed`; retained Read failure/catalog diagnostic |
| Attached generation | Existing acknowledgement-before-read contract remains in force |

### 5. Good, base and bad cases

Good: two dormant tabs independently select A/low and B/off while Refresh/Retry
changes the workspace default for an untouched third tab. Base: a valid model
choice adopts its SDK default without starting Pi. Bad: replacing UnknownOutcome
with generic Busy on the first refusal, then accepting the second choice.

### 6. Executed tests and evidence

Preserve `dormant_local_choices_are_independent_validated_and_refresh_preserves_explicit_selection`,
`dormant_settings_refuse_overlapping_operations_and_workspace_transition_without_starting`
and `dormant_choices_preserve_accepted_setter_failure_until_explicit_recovery`.
The recovery regression uses actual issued setter/read IDs and production exit
routing for unacknowledged setter exit and post-ack confirming-read failure then
exit. Three refused choices retain complete query/event snapshots; actual start
and setter counts stay unchanged through explicit Retry/Refresh and later choices.
Timeout-to-dormant composition is source-traced, with unchanged attached timeout
controls; no separate dormant timeout fixture was added or run.

Independent `/tmp/mpi-check/dormant-recheck-kzff57qi/` receipts record backend
37/0/0 (223 filtered), sessions 64/0/0 (196 filtered), strict Clippy, scoped rustfmt
and diff-check exit 0. All 298 compiled inputs match before/after and the live
documentation-start checkout. Detailed hashes, original REWORK and assertion
inventory are in the task's `research/verified-dormant-selection-and-next-opening.md`.
No Cargo checks were rerun for this documentation update.

### 7. Wrong versus correct

```text
wrong: uncertain failure -> choice refusal replaces failure -> next choice succeeds
correct: uncertain failure -> repeated Busy with unchanged failure -> explicit Refresh/Retry
```

The independent PASS closes only this increment. Original full UI 521/18 and
workspace fmt exit 1 remain unresolved; native and installed-SDK acceptance
remain unverified.

## Session-free SDK read-only storage contract

### 1. Scope and trigger

Apply this contract when changing the embedded helper's settings storage or its installed-SDK acceptance driver. SDK 1.0.4 file-backed `SettingsManager.create` takes transient locks on populated settings reads. Session-free reads use the public storage interface to preserve SDK interpretation without those locks.

### 2. Signatures

Use `SettingsManager.fromStorage(storage, { projectTrusted: false })`, where `storage.withLock(scope, callback)` receives `global` or `project` and calls `callback(currentTextOrUndefined)`. The storage interface name does not require a filesystem lock. `setProjectTrusted` and `drainErrors` remain SDK operations.

### 3. Data and ownership

Read only the scope requested by the SDK, from `<agent>/settings.json` or `<cwd>/.pi/settings.json`. Pass the original UTF-8 string to the callback. ENOENT supplies `undefined`; preserve other read errors. Reject every non-undefined callback result as an attempted write. SDK parsing, BOM handling, migration, deep merge and trust gating stay in the SDK. Do not eagerly read or parse an untrusted project file. Diagnostics use the SDK error path when present and the exact known scope path otherwise.

Keep model stores in memory and noninteractive trust resolution backed by a read-only nearest-ancestor snapshot. Credentials use native ReadOnlyAuthStorage until an OAuth refresh requires native AuthStorage locking and persistence. Catalog reads load native Pi services and may contact extension-owned discovery endpoints as specified below. History normalization remains network-disabled and does not load extensions. The earlier standalone `registerVirtualModel` fixture remains historical evidence; current helper extension registration has its own installed-SDK controls.

### 4. Validation and errors

| Condition | Required result |
| --- | --- |
| Missing settings file | Supply undefined to the SDK callback; do not create a file |
| Read failure other than ENOENT | Preserve the failure for SDK diagnostics |
| Malformed global or trusted project JSON | Fail with the exact scope/file diagnostic |
| Malformed untrusted project JSON | Trust gating prevents its parsing |
| Callback returns a write value | Reject the write; preserve the filesystem |
| Successful JSON with nonzero child exit | Acceptance fails regardless of decoded values |
| Child timeout or output overflow | Fail, kill/reap as needed, and retain the attempt |

### 5. Good, base and bad cases

Good: conflicting global/project defaults resolve under the SDK trust decision while complete file and directory inventories remain equal. Base: an absent settings file reaches the SDK as undefined. Bad: parse settings in the storage adapter, call a private SDK constructor, or equate final lock absence with proof that no transient lock occurred.

### 6. Required executed checks

The earlier acceptance driver used `cargo run --locked --offline --example pi_offline_acceptance -- NODE SDK PI_LAUNCHER CURRENT_VERSION RECEIPT_DIR` with verified absolute inputs. That example is absent from the accepted workspace baseline; this is a historical receipt contract, not a runnable current target or authority to recreate it. Each driver child clears its environment and supplies isolated HOME, USERPROFILE, agent, workspace, XDG and temporary roots. Record executable/SDK/source fingerprints, raw stdout/stderr/exits, complete file bytes and exact file/directory mtimes, membership, provider connections and HTTP requests, child reap and reader/provider joins. The driver checks seventeen production-helper cases and one separately labeled public-SDK virtual-registration case. It validates the embedded helper; it does not establish inherited environment behavior of Rust `run_helper`. Current workspace discovery tests retain their own narrower evidence scope.

Preserve the unsuccessful seventeen-case pre-repair receipt and its thirteen directory-mtime failures. Discovery stubs and synthetic application capabilities retain their own evidence scope. A wrapper or stub negative control checks driver rejection only and must not count as real SDK acceptance.

### 7. Wrong versus correct

Wrong: accept a decoded success response without requiring exit zero, use file-backed settings reads for strict lock-free acceptance, or present separate virtual registration as helper registration. Correct: require both successful exit and expected behavior, use the public lazy read-only storage callback, and exercise extension registration through the actual helper.

## Native dormant model discovery

### 1. Scope and trigger

Apply this contract to `offline-settings.mjs` and its Node/Cargo regression
suite. A bare ModelRuntime omits extension registrations, even when the same
installed SDK supplies those models to Pi. Opening a tab must discover them
before the first prompt without constructing an AgentSession.

### 2. Signatures

Use the installed SDK's `createAgentSessionServices({ cwd, agentDir,
settingsManager, modelRuntime, resourceLoaderOptions })`, then
`modelRuntime.refresh({ providers, allowNetwork: true, signal })` for
`getRegisteredProviderIds()` and `await modelRuntime.getAvailable(undefined,
{ signal })`. Model selection and thinking remain SDK-owned.

### 3. Contracts

Pass the existing read-only SettingsManager and ModelRuntime to native
services. Supply the installed CLI's `builtInExtensions` as extension factories
so native providers such as llama.cpp are also registered. Native resource
loading owns global/project extension paths, configured packages, disabled
resources, async factories and legacy/native provider plus virtual-model
registration. Keep unrelated skills, prompts,
themes and context-file loading disabled. Existing noninteractive trust
resolution gates project settings and extensions.

Allow extension factories to perform their own discovery requests. Explicit
network refresh targets registered extension providers only; built-in catalog
startup stays on installed/cached data. Treat `refresh().errors` as per-provider
diagnostics on stderr, then continue through the SDK's availability and default
selection. One unreachable provider must not block other usable models or
discard its own SDK-retained registered/cached fallback models. Do not invent
fallback models in Octarium or change the typed JSON result for diagnostics.
Share a 15-second AbortSignal between
the explicit refresh and availability read. Preserve the Rust helper's outer
25-second process deadline. Providers must honor `allowNetwork` and `signal`;
Pi also invokes their refresh hook to restore cached state without network.

Reserve stdout for one JSON result and forward extension stdout to stderr.
Flush the result before exiting so extension timers cannot retain the helper.
Flush failure diagnostics and exit nonzero even when an extension left timers
running. Helper-owned storage must not write settings, trust, model stores or
session history. Read credentials through native ReadOnlyAuthStorage. Lazily
delegate credential modification to native AuthStorage so OAuth refresh locks,
reloads and persists rotated tokens without losing unrelated providers. Do not
refresh rotating tokens into a disposable in-memory snapshot. Ordinary reads
must preserve credential bytes and mtimes. Extension factories remain ordinary
trusted Pi code and can have their own side effects; discovery emits no
session_start.

### 4. Validation and error matrix

| Condition | Required result |
| --- | --- |
| Async factory registers a provider or virtual model | Include its exact identity and SDK capabilities before selecting defaults |
| Provider belongs to a configured Pi package | Discover through native resource loading |
| Native CLI built-in provider supplies models | Use the CLI's own factories and include its available chat models |
| Project trust is false | Exclude project extensions and settings |
| Factory or provider registration fails | Report its extension path and diagnostic; no successful partial catalog |
| Individual live provider refresh fails | Log provider context on stderr; return other available models and any SDK-retained fallback models |
| Shared discovery deadline aborts | Fail with timeout; allow existing UI Retry |
| Catalog discovery refreshes expired OAuth | Persist the rotated credential through native locking; preserve other providers |
| Extension logs or retains a timer | Valid complete JSON on stdout and prompt process exit |
| Discovery completes without OAuth refresh | No AgentSession, prompt, session lifecycle emission or helper-owned store writes |

### 5. Good, base and bad cases

Good: an installed package asynchronously supplies models, and a live provider
publishes a catalog before the default model is resolved. A sibling provider's
`fetch failed` leaves that catalog/default usable and preserves any registered
fallback such as `auto`. Base: a virtual router appears with its declared
thinking levels without running its route. Bad: read a bare runtime snapshot,
manually copy models.json into the picker, load an extension but omit its queued
provider registrations, or throw away the entire catalog for one refresh error.

### 6. Tests required

Run `OCTARIUM_PI_SDK_PATH=/absolute/sdk/package node --test
crates/pi/tests/node/offline-settings.test.mjs`. The twelve installed-SDK controls
cover async ordinary/virtual registration and default/capability projection,
local package loading, native CLI provider discovery, trusted/untrusted
projects, stdout/timer isolation,
factory errors, live factory and refreshModels discovery, isolated live refresh
failures with and without a registered fallback, and persisted OAuth rotation
with unrelated-provider retention. Both refresh-failure controls assert the
other providers' exact identities, usable default/thinking capabilities, retained
stderr diagnostic and uncorrupted success JSON.
Loopback HTTP assertions distinguish model GETs from inference; isolated
settings/auth/trust/model store bytes and mtimes remain equal except for the
explicit OAuth control's expected credential update. No session directory
appears. Without the explicit SDK path these controls report
skips; the thirty SDK-location fixtures still run. The Cargo
`installed_sdk_discovery_regressions` test runs the same suite and inherits the
SDK path. These helper controls do not establish native desktop interaction.

### 7. Wrong versus correct

Wrong: `ModelRuntime.create()` followed immediately by
`getAvailableSnapshot()` silently hides extension models. Correct: create native
Pi services using that runtime, validate extension diagnostics, refresh the
registered providers and await availability before projecting models/defaults.

Wrong: `if (refreshed.errors.size) throw ...` turns one unavailable provider into
a global model-picker failure. Correct: log each provider error, then project
the SDK's remaining available models and retained fallbacks normally.
