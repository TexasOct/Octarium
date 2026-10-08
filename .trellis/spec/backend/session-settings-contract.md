# Composer model and thinking contract

## 1. Scope and trigger

Use this contract when changing session model or thinking controls, selection RPC decoding, retained selection state, or request recovery. It supplements [Pi RPC GUI Contract](./pi-rpc-gui-contract.md) and [UI Module Guidelines](./ui-module-guidelines.md).

Pi owns effective selection, supported levels, defaults, and session JSONL.
`crates/minipi-pi/src/protocol/settings.rs` decodes typed payloads;
`crates/minipi-pi/src/offline.rs` runs the embedded session-free SDK helper with
read-only file snapshots and memory-backed credential/catalog stores.
`crates/minipi-backend/src/sessions/resource/settings.rs` owns transient local
choices, recorded ancestry settings and runtime confirmation separately;
`crates/minipi-backend/src/sessions/runtime/host.rs` owns accepted receipts and
unsent work. Under `crates/minipi-ui/src/ui/sessions/`, `controller/opening.rs`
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

The controller accepts `settings_intent<C: AppContext>(&mut self, id: &SessionId, intent: SettingsIntent, cx: &mut C)`. Intents are `Refresh`, `Model(ModelIdentity)`, `Thinking(ThinkingLevel)`, and `Retry`. The panel sink receives its originating `SessionId`; it never resolves a target from later sidebar or dock selection.

## 3. Contracts

### Payloads and identity

`get_available_models.data` is `{ "models": [...] }`. Each typed model requires string `provider`, `id`, and `name`, plus boolean `reasoning`; unrecognized metadata survives in `AvailableModel.metadata`. Identity is the exact provider/ID pair. Supplied names, provider IDs, and model IDs remain verbatim.

`set_model.data` is the selected model directly. It does not contain the resulting thinking level. Successful `set_thinking_level` may omit `data` and may clamp or make no effective change. Neither acknowledgement proves the complete selection. `get_state` decodes required session identity, optional model/thinking, and optional streaming/compaction flags. Existing session-identity quarantine still runs for a stale selection context with a correlated receipt. A synchronizing response without effective model or thinking is a synchronization failure.

`get_available_thinking_levels.data` is `{ "levels": [...] }`. Known values are `off`, `minimal`, `low`, `medium`, `high`, `xhigh`, and `max`. Preserve future strings as `ThinkingLevel::Unknown`; label them explicitly as unknown and disable their menu choices. Query Pi instead of inferring support from model names or copying provider algorithms. A non-reasoning model exposing only `off` has a disabled thinking control with a localized explanation.

### Confirmation and ordering

`SessionSettings.confirmed` holds the attached runtime's snapshot independently of recorded history markers. `runtime_confirmed` indicates whether that snapshot still belongs to an attached runtime. The toolbar prefers attached confirmation, then transient local selection, then recorded history. Local selection never sets `runtime_confirmed`. After release, retain the effective selection transiently and invalidate generation-bound levels. Startup fallback/clamping can disagree with history; history must not replace runtime confirmation. The composer has no Last Known footer.

Opening or restoring a tab never starts Pi RPC. Dormant Refresh/Retry loads SDK catalogs; model/thinking intents validate against SDK-supplied per-model capabilities and update only the originating resource. Explicit local choices survive late catalog/default and history results. Capture selection at actual prompt startup and pass separate `--provider`, `--model`, and `--thinking` argv values before flushing any prompt. Opening/load tokens reject closed/reopened resources, superseded catalogs, runtime attachment, and advanced history. History failures must not finish the independent catalog operation. Tests inject catalogs instead of reading developer stores.

Resolve project trust before applying project settings, using Pi's noninteractive resolver and read-only trust snapshots. Do not create trust locks or invoke extension hooks during dormant loading. Surface settings diagnostics through read failure and Retry. Virtual selection uses registered catalog facts, including unavailable models: a registered virtual marker holds across physical replies, while a removed registration falls back to the physical answer. For saved messages without a thinking marker, use global/`medium` continuation thinking, independently of new/model-switch per-model defaults. Avoid inferring fallback thinking from an unavailable model. Pending opening reads do not consume supervisor-contention retries or lose the first deferred prompt.

Allow one mutation per session until synchronization finishes. Recheck open lifecycle, workspace transition, settled conversation, pending prompt, supported choice, and operation state before dispatch. Streaming, retrying, and compacting sessions can browse models but cannot change settings. Reject confirmation if a run begins after a popup opens; do not queue or abort the run.

The flow is setter acknowledgement, `get_state`, model-bound thinking levels, and incremental `get_entries`. Do not send the confirming read alongside an awaiting setter: Pi handles input lines concurrently. An operation has `Loading`, `Setting`, or `Synchronizing` stage and a 30-second deadline. Synchronization accounts for state, levels, and history before finishing. Model changes may apply Pi's per-model/global thinking default before clamping.

Accepted receipts carry selection context and deadline; process routing also checks session and generation. Reject replies from earlier contexts, including old startup snapshots and old-model capability lists. `levels_model` must match the confirmed model before a thinking mutation is allowed.

Serialize/coalesce history reads, including startup, settings refresh, and cursor recovery. Preserve outstanding `get_entries` receipts during a settings timeout so a late reply remains correlated. A retry waits behind that receipt and requests the needed refresh after it settles. A rejected cursor triggers one full replay; retain that result as part of synchronization. Settings-only entries advance the actual append cursor and leaf without adding messages. The cursor is distinct from the active leaf.

`thinking_level_changed` is live feedback with no request or entry ID. Decode it once, update typed current state, and reconcile through fresh state/history reads. Do not invent a marker ID or move the history cursor from that event.

### Recovery and persistence

Only unsent runtime intents may survive prompt-driven startup. Dormant parameter choices are resource state, not queued setters. Protect pending attached-runtime settings from idle release. Accepted setters must never be replayed after timeout, process exit, or failed post-ack synchronization. Attached-runtime `Retry` re-reads effective state/capabilities/history; dormant Retry reads saved history and SDK catalogs. Keep read failure, rejection, synchronization failure, unknown accepted outcome, and busy feedback distinct.

Do not add settings to `UiMetadata`, change global defaults, or patch Pi JSONL. Existing flushed runtimes append setting entries. Setup-only local selections need not survive exit. Reopening first displays saved active-context selection without a runtime; a later attached confirmation owns fallback/clamping outcomes.

### Installed SDK discovery

`crates/minipi-pi/src/offline-settings.mjs` owns SDK discovery for both dormant catalogs and legacy history normalization. Explicit `MINIPI_PI_SDK_PATH` and `PI_PACKAGE_DIR` overrides remain authoritative: a bad explicit SDK directory fails rather than selecting another installation.

A selected `MINIPI_PI_PATH` or PATH executable may be a package-owned binary or a managed shell launcher. Follow the launcher's real path and read its sibling `../install/current-version`; the SDK package is `install/releases/<version>/node_modules/@earendil-works/pi-coding-agent`. Walking executable parents alone cannot discover managed releases. Also support `PI_MANAGED_INSTALL_ROOT`. Preserve workspace Node package resolution ahead of the default `~/.pi/agent/install` fallback so an unrelated home installation cannot replace a working local package.

Read the active version on every helper invocation. Accept only one release-directory name using letters, digits, `.`, `_`, `+`, and `-`; reject empty names, `.` and `..`, path separators, and whitespace. Confirm the SDK manifest's package name before importing. Missing or unusable automatic candidates may fall through to other candidates. Never scan for a highest release or execute a launcher to discover a package.

| Environment key | Boundary meaning |
| --- | --- |
| `MINIPI_PI_SDK_PATH` | Explicit SDK package directory; highest priority |
| `PI_PACKAGE_DIR` | Pi package-directory override |
| `MINIPI_PI_PATH` | Selected Pi executable; resolve its own package or managed installation |
| `PI_MANAGED_INSTALL_ROOT` | Automatic managed-install root containing `current-version` and `releases/` |
| `PI_CODING_AGENT_DIR` | Pi configuration directory, independent of the installation root |
| `MINIPI_NODE_PATH` | Node executable used by the Rust helper boundary and its regression suite |

### Retained interaction

The model popup retains its list entity, groups by provider, and searches provider, ID, and name. Model rows expose `Role::ListBoxOption`, a provider/name/ID accessibility label, selected state, and an explicit check icon. The thinking menu checks the displayed runtime or dormant local level.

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
| duplicate mutation or pending prompt | reject/coalesce without overlapping setters |
| run begins while a popup is open | reject stale confirmation; preserve run and drafts |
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
- Rendered panel (`panel/tests/settings.rs`): actual pointer opening/search/click and arrow/Enter paths, originating session, busy recheck, unchanged drafts, confirmation focus, Escape, outside-click destination, locale/entity retention, checked thinking interaction, explicit unknown label, and all three draft slots.
- Native review: final binary with isolated metadata/session roots; searchable provider groups, checked levels, accessible options, long/narrow/short layouts, both locales/themes, pointer/keyboard and focus behavior. Compare UI results with fixture RPC logs. Actual bundled Pi contract checks use dummy local providers and record zero provider requests.
- SDK discovery (`crates/minipi-pi/src/offline-settings.test.mjs`, also run by `minipi_pi::offline` Cargo tests): invoke the complete embedded helper with isolated SDK/history fixtures. Cover default home and custom managed roots, direct/symlinked launchers, explicit override precedence, legacy package executables, workspace package resolution, active-version changes, malformed/missing metadata, and failure/fallback behavior. Assert the imported fixture identity and that no launcher ran. A real installed-SDK catalog smoke test must preserve configuration file contents and modification times.

Run formatter, locked all-target check/test, strict Clippy, exact Fluent catalog tests, and UI architecture tests. Source/test evidence does not substitute for native popup behavior or actual Pi persistence evidence.

Run the focused discovery suite with `node --test crates/minipi-pi/src/offline-settings.test.mjs` and the locked workspace gates in [Directory Structure](./directory-structure.md).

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
on_confirmed_state: request_model_bound_levels_and_serialized_history
on_unknown_outcome_or_sync_failure: retry_confirming_reads_only
```

Wrong: set the toolbar from a late `model_change` history marker after startup selected a fallback. Correct: retain the marker as a recorded fact and render the confirmed runtime snapshot while attached; after release, use transient local/recorded selection without claiming runtime confirmation.

Wrong: treat a managed `bin/pi` launcher as an npm package entrypoint and only walk its parents for `package.json`. Correct: follow its real path, read `install/current-version`, and validate the nested SDK package in that selected release. An ordinary npm package-owned executable still uses the parent walk.

## Session-free SDK read-only storage contract

### 1. Scope and trigger

Apply this contract when changing the embedded helper's settings storage or its installed-SDK acceptance driver. SDK 1.0.4 file-backed `SettingsManager.create` takes transient locks on populated settings reads. Session-free reads use the public storage interface to preserve SDK interpretation without those locks.

### 2. Signatures

Use `SettingsManager.fromStorage(storage, { projectTrusted: false })`, where `storage.withLock(scope, callback)` receives `global` or `project` and calls `callback(currentTextOrUndefined)`. The storage interface name does not require a filesystem lock. `setProjectTrusted` and `drainErrors` remain SDK operations.

### 3. Data and ownership

Read only the scope requested by the SDK, from `<agent>/settings.json` or `<cwd>/.pi/settings.json`. Pass the original UTF-8 string to the callback. ENOENT supplies `undefined`; preserve other read errors. Reject every non-undefined callback result as an attempted write. SDK parsing, BOM handling, migration, deep merge and trust gating stay in the SDK. Do not eagerly read or parse an untrusted project file. Diagnostics use the SDK error path when present and the exact known scope path otherwise.

Keep credential/model stores in memory, model network access disabled and noninteractive trust resolution backed by a read-only nearest-ancestor snapshot. The helper does not load extensions or register virtual routes. Registered virtual-model behavior verified through a separate `registerVirtualModel` fixture does not establish registration through this helper.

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

The earlier acceptance driver used `cargo run --locked --offline -j1 --example pi_offline_acceptance -- NODE SDK PI_LAUNCHER CURRENT_VERSION RECEIPT_DIR` with verified absolute inputs. That example is absent from the accepted workspace baseline; this is a historical receipt contract, not a runnable current target or authority to recreate it. Each driver child clears its environment and supplies isolated HOME, USERPROFILE, agent, workspace, XDG and temporary roots. Record executable/SDK/source fingerprints, raw stdout/stderr/exits, complete file bytes and exact file/directory mtimes, membership, provider connections and HTTP requests, child reap and reader/provider joins. The driver checks seventeen production-helper cases and one separately labeled public-SDK virtual-registration case. It validates the embedded helper; it does not establish inherited environment behavior of Rust `run_helper`. Current workspace discovery tests retain their own narrower evidence scope.

Preserve the unsuccessful seventeen-case pre-repair receipt and its thirteen directory-mtime failures. Discovery stubs and synthetic application capabilities retain their own evidence scope. A wrapper or stub negative control checks driver rejection only and must not count as real SDK acceptance.

### 7. Wrong versus correct

Wrong: accept a decoded success response without requiring exit zero, use file-backed settings reads for strict lock-free acceptance, or present separate virtual registration as helper registration. Correct: require both successful exit and expected behavior, use the public lazy read-only storage callback, and report the unresolved helper registration boundary explicitly.
