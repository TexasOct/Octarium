# Session opening design

## Boundaries

Keep process and session-file work in `src/pi/`, local/runtime settings state in `src/sessions/resource/settings.rs`, background lifecycle coordination in `src/ui/sessions/controller/`, and rendering in `src/ui/sessions/panel/settings.rs`. Reuse typed `HistoryBatch`, `ModelIdentity`, `AvailableModel`, `ThinkingLevel`, and `SelectionSnapshot` where their meaning applies.

Session opening retains a panel and begins session-free loading. It does not ensure an RPC runtime. The same opening behavior applies to newly created tabs and restored dock tabs. Existing attached processes and retained panels continue to preserve their state. The current shell has no saved-session sidebar.

## Local parameter state

Store dormant selection separately from runtime confirmation. Local choices carry an exact provider/model identity and thinking value. Resolve the model catalog, workspace/global defaults, and supported levels using the installed Pi SDK without constructing `AgentSession`, invoking extensions, or sending provider requests. Use the SDK's capability/default rules rather than model-name inference. Loading runs on workers and reports typed data and explicit errors.

The original Pi 1.0.1 research established the model-runtime boundary; `research/offline-settings.md` retains those declarations as historical evidence. Current SDK1.0.4 execution is recorded in `research/actual-sdk-verification-2026-10-06.md`. Supply memory-backed credentials/model cache adapters and disable model network access. Default auth/catalog storage can write files even during a read, so the helper avoids those default stores. Use Pi AI's `getSupportedThinkingLevels` and `clampThinkingLevel` and the installed model resolver for defaults. Resolve the SDK installation at runtime instead of embedding the developer's package path; unsupported installed APIs produce a catalog error.

Load global settings with `projectTrusted: false`, surface `drainErrors`, and ask the installed noninteractive trust resolver using a read-only nearest-ancestor trust snapshot. The SDK's file-backed trust getter takes a lock, so it is unsuitable for dormant loading. No extension trust hook or UI prompt runs during this read; extension decisions remain with actual runtime startup. After trust resolution, load permitted project settings and surface their diagnostics. An explicit SDK directory wins; otherwise use a valid runtime package override before Pi on PATH, with fallback for runtime-only test launchers.

Capabilities include registered virtual-model facts even for unavailable models; selectable rows still come from the available catalog. New/model-switch thinking defaults use per-model settings before global settings. A saved conversation containing messages and no thinking marker uses the effective global thinking default or `medium`, clamped to its available selected model. If that model is unavailable, leave inferred thinking unset so Pi can select and clamp its actual fallback at startup. Explicit recorded thinking remains a recorded fact.

The panel's displayed selection prefers an attached runtime's confirmed selection, then a current local choice, then recorded history. Dormant model/thinking intents update only the originating resource and its model-bound capabilities. Refresh and Retry use the session-free reader while no runtime is attached. Mutation eligibility still checks settled state, close/workspace transitions, and pending submission. A user choice must survive a later catalog/default response.

On actual submission, capture the current local/history selection and start Pi with explicit `--provider`, `--model`, and `--thinking` argv values. This establishes parameters before the prompt can be consumed, without asynchronous setter races. Attached-runtime changes retain the existing correlated setter acknowledgement and state/levels/history synchronization. Accepted commands are never replayed after an uncertain result.

## Immediate history

Read the saved JSONL independently of catalog loading and runtime startup. Validate the session header against the requested identity, decode through the Pi history boundary, and preserve append order, IDs, active leaf, unknown records, and hidden-entry semantics. Reuse the domain history reducer for transcript projection. Restore model/thinking using Pi's recorded session context, including branch selection where applicable; the active leaf and append cursor are distinct.

Pi's `SessionManager.open` can repair a trailing newline or persist version migrations. Do not use it directly on the user's file for immediate read-only hydration. Normalize buffered records at the Pi boundary, including legacy hook-message and parent-chain behavior where supported. The saved leaf is the final non-header entry; active-context parameters come from its parent chain, including assistant model metadata and virtual-model markers.

Retain the latest physical assistant candidate and its preceding model-change identity. Pi's registered virtual model holds across routed physical replies; removing that virtual registration makes the physical reply the fallback. Reconcile these candidates after catalog loading in either worker completion order. Waiting for opening history/catalog work does not spend supervisor-contention retries or discard a deferred first prompt.

Every opening instance and load gets a monotonically increasing token. Apply completion only to the matching open resource, and reject obsolete results after close/reopen, workspace removal, runtime attachment, or a newer history projection. Catalog refreshes also reject old context results. Preserve current drafts and explicit user choices when applying history or defaults.

The retained scroller already begins following Tail. Initial hydration adds rows to that scroller so the first painted history reaches its latest row. Do not reset a retained scroller when a pane is selected again. Verify the real painted tail and paused-anchor behavior with GPUI tests.

## Composer feedback

Remove the Last Known fallback in `render_settings_status`. Preserve loading, setting, synchronization, failures, and Retry. Runtime confirmation remains an internal correctness distinction; its absence does not require a persistent explanatory footer.

## Compatibility and failure behavior

No application metadata migration or new global default is needed. Setup-only parameters remain transient. Pi JSONL is read-only from the GUI; Pi retains ownership of parameter entries when a real conversation starts. Unavailable catalog/model/capabilities must surface an actionable read/selection error instead of claiming a confirmed value or silently replacing an explicit selection. Rust virtual-window UI and actual SDK checks use isolated agent/session/metadata roots.

## Review and rollback

The user authorized the code change and verification; Goal mode is now inactive. Review the complete change with the Trellis check agent and inspect its actual diff. Roll back only task-owned hunks using the pre-edit snapshot; the shared working tree already contains unrelated staged and unstaged work.

## Production acceptance construction seam

The 2026-10-06 [source research](research/production-opening-research-2026-10-06.md) confirms that ordinary `AppView::new` loads metadata asynchronously and `apply_startup_metadata` constructs the controller before restoring tabs. Existing app fixtures replace that controller afterward, and the controller's test configuration disables the offline reader. Combined opening acceptance needs its isolated runtime/catalog/worker dependencies installed before restoration, while retaining the normal startup, panel binding and frame-drain path.

Use the smallest internal construction seam at the App/controller owners if existing facilities cannot supply these dependencies. Production defaults remain the same, and the ordinary constructor and test constructor share the initialization body. Do not introduce GPUI dependencies in neutral `AppServices`, widen the public application API, or replace the controller after restoration. Any extra source files beyond the new test module and declaration must serve this construction seam or narrow read-only test observation, with their exact necessity recorded before editing.

Saved opening uses normal restored metadata; there is no production saved-session sidebar in the current shell. New-session tests click the existing controls. Dock switching uses actual scoped tab-bar bounds and mouse input. Queued workers may control I/O scheduling while retaining the real history-reader closures and normal receive/drain application. Painted rows are observed on each frame, including the first frame with history, so a later tail frame cannot conceal an earlier incorrect position.

The Rust/no-desktop method permits an isolated logging executable under the production `RuntimeSupervisor`. Use its actual argv construction and serialized prompt writes for the joined Send contract. The research's suggestion of a new process transport is unnecessary solely to avoid desktop windows; a test fixture subprocess does not create a compositor window or contact a real model. Keep the existing exact supervisor argv test as separate layer evidence if an integration case can observe only typed selection.

## Current SDK read-only boundary

The [actual SDK research](research/actual-sdk-research-2026-10-06.md) and inspected 1.0.4 declarations show that `SettingsManager.create` uses `FileSettingsStorage`, which acquires a proper-lockfile lock even when reading an existing settings file. Final file equality alone cannot establish absence of transient locks. The public `SettingsManager.fromStorage(storage, options)` accepts the SDK's `SettingsStorage` interface, so the session-free helper can supply a read-only backend while retaining SDK parsing, migration, deep merge, trust gating and `drainErrors` behavior.

Capture the existing-helper failure in an isolated Rust fixture before changing `src/pi/offline-settings.mjs`. The replacement storage reads the requested scope only when the SDK asks for it, maps an absent file to `undefined`, preserves other read errors, and rejects write callbacks. Keep global/project file paths in helper diagnostics because public `fromStorage` does not attach them. Do not read or parse an untrusted project settings file eagerly. No SDK source, private constructor or private `fromStorageWithPaths` call is needed.

Put the explicit installed-SDK acceptance driver in `examples/pi_offline_acceptance.rs`, using the exact embedded production helper and existing dependencies. Cargo auto-discovers this example without changing its manifest. Run it explicitly against the verified absolute Node/SDK/launcher paths; ordinary unit tests need not require a local SDK installation, return an unreported skip or add ignored cases. Record helper stdout/stderr, source/version fingerprints, complete fixture bytes/mtimes and membership, directory mtimes, child release and both local-provider connection/request counters. The driver validates the embedded helper; existing Rust selection/history tests retain their separate application-layer scope.

The unchanged helper does not load extensions or call `registerVirtualModel`, and JSON provider definitions do not supply executable virtual routes. A separate real-SDK registration case may verify registered-versus-available behavior through public APIs, with zero route/provider calls, but it does not establish virtual registration through the dormant helper. Keep that scope limit explicit. Do not counterfeit registration with a physical `api: "pi-virtual"` record, execute extensions or add a production registration hook as part of this follow-up.
