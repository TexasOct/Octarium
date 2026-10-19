# Typed observer, catalog discovery and exact-stop scheduling

## 1. Scope and trigger

Fresh stored `check-current-typed-observer-discovery.json` parses as exactly
`verdict/summary/findings/evidence`, with PASS and findings[]. This accepts the
sixteen-path observer/discovery seam, the real existing catalog consumer, raw
session-root configuration continuity and unsubmitted exact-stop scheduling.
The composed checks apply to the immutable reviewer source tree. They grant
no whole-task or native acceptance; the reviewer records `acceptance:none`
separately. The task remains in_progress.

The controlling authority is
`/Users/texas/Workspace/.minipi-ui-recovery/continue-backend-e5sgnuun/typed-observer-discovery-approved-scope.md`.
Its named fourteen-path root-policy and sixteen-path stop expansions supersede
only their earlier exclusions. No API DTO, dependency or release coordinator
change belongs to this increment. The completed five controller paths remain
equal to the accepted dirty component snapshot, rather than HEAD.

## 2. Callable signatures

These are the delivered private controller adapters and public configured host
openers. The existing API types and open/open_published signatures remain intact.

```rust
SessionController<R>::bind_typed_client(&mut self, backend: BackendHandle,
    workspace: WorkspaceKey, wake: Option<Wake>) -> Result<(), BackendError>
SessionController<R>::typed_client_scope(&self)
    -> Option<(&WorkspaceKey, &ServiceId)>
SessionController<R>::detach_typed_client(&mut self)
SessionController<R>::discover_typed_catalog(&mut self, generation: u64)
    -> Result<(), BackendError>
SessionController<R>::poll_typed_catalog(&mut self) -> Option<TypedCatalogOutcome>
TypedCatalogOutcome {
    workspace: WorkspaceKey, service: ServiceId, generation: u64,
    request: RequestId, result: Result<Vec<SessionRecord>, BackendError>,
}
LocalBackendHost::open_with_session_root_override(
    metadata_store: &UiMetadataStore, draft_store: &DraftStore,
    workspace: Option<WorkspaceKey>, session_root_override: Option<PathBuf>,
) -> Result<Self, HostError>
LocalBackendHost::open_published_with_session_root_override(
    metadata_store: &UiMetadataStore, workspace: Option<WorkspaceKey>,
    session_root_override: Option<PathBuf>,
) -> Result<Self, HostError>
RuntimeService<A>::stop_generation_until(&mut self,
    id: SessionId, generation: u64, deadline: Instant)
```

TypedSessionClient privately exposes new, service, workspace, bootstrap, discover
and poll_observation. Bootstrap calls one Backend::snapshot_subscribe; discover
uses Query::DiscoverSessions and retains its actual RequestHandle<QueryResult>.
No generic command bridge or second mutable session map was added.

## 3. Ownership and data contracts

Startup compares the selected workset/project root, actual HostBinding,
host.workspace/service_id/backend_id, handle.identity and restored WorkspaceService
before binding. A genuine unselected host has no scoped service or controller and
uses no cwd. Binding Busy retains a client awaiting bootstrap; other registration
errors reach the startup banner. Detachment drops observation interest without
stop, cancellation, release inference or replay.

The client validates nonzero service epoch and exact workspace identity before
I/O. Atomic bootstrap validates service, nonregressing cursor, registry membership
and summary/key identity before adopting the snapshot/subscription together.
Valid global event cursors advance before resource filtering. Foreign service,
duplicate and regressing cursors refuse adoption. Overflow suspends stale intake
and attempts a fresh atomic pair; Busy leaves resync pending. Closed ends only
observation. Original discovery IDs, handles, deadlines and outcomes survive.

One pending discovery and one unconsumed terminal outcome bound client state.
Conflicting discovery is Busy and preserves the original owner. The shell uses
checked generation addition and advances only on actual admission. Before intake
and publication it rechecks current exact workspace/service, then generation,
nonzero service-bound RequestId and record key/summary agreement. Stale sources
cannot publish an old error or restore a tab. Accepted typed errors use the
existing catalog failure consumer. Legacy discovery is available only before
typed admission when no compatible registration exists. A compatible host whose
registration failed cannot silently start a second discovery path.

The existing consumer retains ownership filtering, unowned rows and explicit
saved-tab restoration through legacy open_retained. Discovery opens no Backend
session. Snapshots/events never reduce into legacy resources or recreate panels,
composers or scrollers. Runtime authority, drafts, focus, selection/disclosure and
scroll state keep their existing owners.

Typed intake shares EVENT_QUOTA and the best-effort drain budget with legacy
events, reserving one discovery completion poll and half the quota for legacy
intake. Bounded lookahead retains actual work for another frame. Empty, Pending
and Busy alone stay parked. Capacity-one SessionFrameWake coalesces worker tokens;
foreground callbacks alone mutate entities. Weak observation interest makes late
wakes harmless. Original query handles have no completion wake registration, so
quiet maintenance polling remains necessary.

StartupMetadataResult retains the raw captured MINIPI_SESSION_DIR policy.
AppServices::open_backend forwards the same Option<PathBuf>. Some(path) is the
exact session directory, with no workspace suffix. None resolves the default
separately for each scoped target, falling back to root/.pi-sessions. No-workspace
composition resolves no default. Preparation, cancellation, recovery and publication
preserve this private process policy; transitions never reread the environment or
persist a resolved default as an override. Host-owned client draft Arc/data remains
retained.

Exact-stop registration keeps one StopOperation and its original absolute deadline
per session/generation. Only the producer accounting mutex's WouldBlock retains
unsubmitted work in a bounded lifecycle queue. No producer ID or physical job
exists at that refusal. Later intake may register and dispatch once. Expiry is
checked before registration, under the runtime mutex, and after actual status
immediately before effect. Submitted or terminal work never reschedules. Pending
semantic obligations keep retirement non-ready; physical running, submission and
unclaimed results remain separate. Existing Backend release completions retain
their authority and are never re-admitted.

## 4. Validation and error matrix

| Condition | Delivered behavior |
| --- | --- |
| Zero epoch, foreign backend/workspace/service | Typed identity refusal before adoption |
| Missing registry workspace or mismatched summary/key | NotFound or InvalidInput; no atomic pair adoption |
| Duplicate/regressing event or bootstrap cursor | StaleRevision |
| Bootstrap/resync Busy | Pending observation; no frame spin or fallback |
| Discovery already pending/outcome retained | Busy; original generation/handle retained |
| Wrong query variant or record identity | InvalidInput through typed catalog error consumer |
| Selected source, host or generation replaced | Detach/reject stale intake and publication |
| Generation exhausted | Banner and no new work; no wrap |
| Observer Closed/drop | Observation ends; no runtime-release claim |
| Exact-stop producer WouldBlock before allocation | Original unsubmitted pending owner/deadline |
| Producer poison/exhaustion | WorkerFailed/Closed terminal error; zero dispatch |
| Deferred expiry or expiry after status | DeadlineExceeded; no late stop effect |
| Replacement runtime or disappearance | StaleGeneration/NotRunning; replacement untouched |
| Foreign/absent/undrained stop outcome | UnknownOutcome; no successful release |

## 5. Good, base and bad cases

Good: an admitted discovery survives overflow and Busy resync, completes once
under its original RequestId, and reaches the actual membership consumer without
opening Backend sessions. Base: a legacy switch constructs an unbound controller
and may use pre-admission discovery fallback. Bad: an admitted typed error starts
legacy discovery, or an observer closure becomes successful tab/runtime release.

Good: held producer accounting leaves exact release pending with zero allocation
or effects. Unlock registers one worker under the original deadline. Base: a
configured None host retains policy until a scoped target is prepared. Bad: use
a resolved workspace A default as workspace B's fixed root, or retry a submitted
stop because it reports Busy.

## 6. Fresh independent checks and preservation

Durable evidence root:
`/Users/texas/Workspace/.minipi-ui-recovery/continue-backend-e5sgnuun/snapshot-completeness-start-eHn5zu/recovery-evidence`.
`check/final-evidence.json` retains complete test names, log hashes and actual
exit receipts. All twelve gates exited0: full Backend410, controller119,
background12, startup6, architecture12, Backend/UI strict lib+tests Clippy, UI
all-target check, sixteen-path read-only rustfmt and three whitespace gates.
The 559 distinct passing tests have no failures, ignored tests, duplicates or
zero-test filters. Overlapping historical/focused counts add nothing. Cargo ran
serially, locked/offline/j1, tests single-threaded, target /tmp/mpi-check/target
and the prescribed isolated typed-observer-discovery-tmp root. Docs rerun no Cargo.
The existing block v0.1.6 future-incompatibility notice remains in the logs.

The judged tree is `reconciliation/reviewer-inputs` under that evidence root.
Its 505-file/mode manifest SHA256 is
`7ac4cba69718236f0b42681ec9cbbc42bea1148f9f5a9051be902aaa221beb26`.
Checker readiness and before/after preservation have missing[]/drift[]. Live
sixteen-path bytes and dependencies match the judged inputs. Seven original test
prefixes plus the services test module, eleven original controller test files,
five completed component hashes/modes and backend/release.rs remain preserved.
Only the approved stepped_fixture policy line is normalized, exactly once in
its actual context. The poll_updates banner exception is an exact line break.
Assertions remain intact; inventories are not exact compile graphs.

Checker `after-preservation.json` separately records later outside-lease live
deltas in UI-module prose, theme.rs, panel/information.rs, information/sections.rs,
rows.rs, tests.rs and tests/transcript.rs. PASS does not accept those later bytes
or their presentation behavior. Docs preserve current concurrent prose and modes.
Current source hashes and docs entry/final comparisons belong in `docs/` under
the durable root, alongside checker producing references and the complete report.

Docs verified all sixteen current source hashes against the judged tree, mode33188
throughout. The full path/hash list is retained in `docs/current-source-hashes.json`.
The principal production hashes are:

| Source | SHA256 |
| --- | --- |
| controller.rs | `e309f0425573ff9d43e52dc0d65cbf6c8c1b7cd4b29b6d55bff642b50e976e51` |
| controller/runtime.rs | `b2902f50a61875f1e81d9be950007177a04fea7abdbe451cf3622d8371d891b9` |
| controller/typed_client.rs | `b5216aaac412d9aca00a8b65f366b382c27976910f4bb96bac2a5116f12765e7` |
| shell/persistence.rs | `eaaa41cf863eb586197087816d2f8da835e259c247597f9750d8f80ffc9c9e8e` |
| shell/background.rs | `170e59f84922146171018240e2cad1bfa768128439191a6dcd9fd224ec74cbd7` |
| app/backend_host.rs | `058c0b584a46a8053b938383f5a02ac91bf898100ec56d66c5b702d2d2c7e6af` |
| app/backend_host/binding.rs | `2bb9fbad4734b79117c74805e00904f9b400092328b1a2bf076f5101705c7959` |
| app/services.rs | `3d6a158473074a3c28bb42539eb5a70a7774a75e0ed1a3e92d3ab9400ebff0c3` |
| sessions/service.rs | `8d1bfa25a9275b6790fcc3a9cc9f304c9391fb5f7518ef7a4cd8acaa0d2e211e` |

Controller/shell paths are under crates/minipi-ui/src/ui; app/service paths are
under crates/minipi-backend/src. Docs entry comparison resolves56 manifest entries
and91 local links/anchors across the ten leased documents, with missing[]/drift[].
All source/test/dependency bytes and modes remain unchanged during that comparison.

Branch remains refactor/backend-capabilities, HEAD
`472d33565dea78274d2b98a61bf62c74c76a27cd`. The nonempty index has89 staged changed
paths/473 entries. Text-index SHA256 is
`35d91fefbf08c81b1acc8c5787a2f647bb69723e3721dcd2226e2b13db13aa5a`;
cached patch SHA256 is
`799861c97886c3278e84b2274b04ba671ecb46552befeab321b72de2efd981b4`.
Raw/text/NUL/cached comparisons stay separate; noStagedFiles=false.

Required retained controls cover atomic handoff, original held discovery,
overflow/Busy, scope/cursor/closure, bounded fair drain, retained resources/drafts/
focus and late wakes. Real isolated JSONL and GPUI TestPlatform controls cover
actual host startup/catalog membership/restoration, typed directory failure,
stale workset/service/generation/records and parked/coalesced frames. Root-policy
controls cover public configured/published opening, AppServices, distinct roots,
None/scoped candidates, cancellation/publication/recovery. Actual held-ledger stop
controls cover zero dispatch, one effect, duplicates, expiry/late unlock,
poison/exhaustion, replacement/foreign completion and release/retirement ownership.

### Separate failure and recovery chronology

Initial component workflow4915c7ad and writer88d65c49 failed HTTP/2, exit1,
rejected acceptance/missing report. Integration/check/docs had not launched.
The completed successor component and original release failure remain separately
durable under snapshot-completeness-start-JgP1jj.

The original full Backend403/1 exit101 remains failed, with unchanged validation
test encountering PartialTeardown/Busy producer accounting before validation.
Its exact diagnostic1/0 exit0 is a separate execution. The historical lock holder
is unknown. Held-ledger reds1/4 and slow-status red0/1, scaffold/UI fixture/lint
failures and predecessor REWORKs retain their actual verdicts and scopes.

Integration writer4f08f2ba/workflowedf6c88e failed Connection error, exit1,
rejected/missing supported final report. Requestd43f56ed timed out without approval;
review/docs never launched. Exact status/resume later returned Async run not found.
Retention has14 copied files and no copied-file drift, but both temporary run
directories and /tmp/mpi-check/typed-observer-integration-edf6 are missing. Original
36 Cargo receipts/raw final logs and frozen-v2/v3 manifests cannot be rehashed.
The older packet's559 claim remains attributed; no missing manifest hash is
certified. Actual recorded tool results have narrower provenance than fresh logs.

Report successor d92b97a6/workflowdb2aace2 subsequently failed HTTP/2, exit1,
rejected/missing runtime structured report despite validated complete disk delivery.
The retained recovered writer report and its resumed delivery remain separate
from that failure. Whole-tree drift exit1 during reconciliation remains failed;
the authorized finite cutoff enabled immutable composed review. Fresh independent
receipts above establish their own inputs and do not reconstruct missing history.

## 7. Wrong versus correct and remaining limits

```text
wrong: overflow/Closed/error -> replay discovery or infer release
correct: fresh atomic observation -> retain original request -> guarded catalog consumer
wrong: producer WouldBlock -> terminal release Busy, or replay a submitted stop
correct: retain only unsubmitted registration -> original expiry -> one dispatch/effect
```

Full typed panel/resources/commands/opening/settings, context-window and semantic
editor-text DTOs, composer/versioned extension UI, close/switch/B3/B4/B5,
native/SDK/provider/remote and whole-task acceptance remain OPEN. Legacy runtime
authority and client drafts/entities/focus remain retained. Historical UI521/18
and workspace fmt1 stay unresolved. No SDK/Pi/provider/network/Tokio/SSH, native
desktop or system clipboard execution supports this PASS. No stage, commit,
push, merge or archive follows from the bounded documentation record.
