# Desktop host binding increment

The supervisor froze this bounded headless increment through intercom before
Rust edits. LocalBackendHost remains the desktop slot. This work establishes
callable composition and lifecycle control; production UI still owns its legacy
RuntimeSupervisor sessions. It cannot accept native close, typed UI or full B2-L3.

## Frozen interface and ownership

Added LocalBackendHost methods are binding, prepare_rebind, poll_rebind,
approve_rebind, cancel_rebind and commit_rebind. HostBinding and HostTransition
have private checked nonzero identities and no public constructors. Binding
includes the backend, workspace (including None), service and revision. Prepared
and Approved expose the actual optional ReleasePreparation for explicit approval.

Preparation validates the adopted activation/pair and target root/registry on a
background caller, composes a private candidate in the same paths/generation,
then retains the original PrepareWorkspaceRelease request. Explicit approval
retains the original ApproveWorkspaceRelease request. Commit retains the original
ValidateWorkspaceRelease query, validates the target again immediately before
actual CommitWorkspaceRelease admission, and retains that original completion.
Pending and partial failure retain outgoing authority and progress. No public
receipt can authorize replacement. None has no scoped service and never uses cwd.

After actual terminal commit success, fence outgoing admission and drain every
admitted request and semantic completion. Observe worker retirement without
blocking poll. One absolute deadline applies; timeout/panic remains failure on
later observations. Validate the candidate again in owned background work before
publication. A post-teardown failure retains outgoing identity and accepted
effects; it does not fabricate rollback or replay release. Cancel before commit
uses the original CancelWorkspaceRelease request and retires the private candidate.
Terminal observations are retained for one transition; a subsequent transition
supersedes that token. Stale mutating calls refuse before another send.

Backend retirement serializes admission and completion registration under one
try-lock fence. Retired commands/subscriptions refuse Closed. RequestOutcome
queries use the same service-bound RequestSequence and bounded retained outcomes.
Original request handles remain readable. Existing subscriptions drain final
events and then observe the actual EventHub Closed state after worker retirement.
Service epochs use one shared checked allocation authority, including the legacy
public allocator wrapper; cancellation never returns an epoch to the allocator.

Preserve adopted backend/generation/paths, the session draft Arc, preference
writer target and original/client/backend/manifest/draft bytes. Replace scoped
file draft access only when publishing. No transient UI state enters Backend.

## Exclusive lease and checks

The enumerated eight Rust paths govern: app/backend_host.rs,
app/backend_host/tests.rs, app.rs, backend.rs, backend/tests.rs (additive only),
new app/backend_host/binding.rs, app/backend_host/binding/tests.rs and
backend/retirement.rs, all under crates/minipi-backend/src. backend.rs changes
only admission/retirement coordination, private registration and the shared
checked allocator. No original body/assertion migration is authorized.

Channel-controlled shutdown timeout/second-call and panic controls run red on
frozen production before repair. Private runtime/offline-reader/spawner injection
uses actual Host, LocalBackend worker, RuntimeService, release, files and registry
coordination without SDK/Pi/provider execution. Required fresh gates are full
Backend lib, API service_semantics, retained Pi extension serialization, strict
API/Pi/Backend lib+tests Clippy, scoped read-only rustfmt and whitespace. One
Cargo owner uses locked/offline/j1 and test-threads=1. Keep raw failures, exact
bytes/modes/index/cached snapshots and original-test preservation evidence outside
checkout at /tmp/mpi-check/workspace-host-binding. Fresh independent PASS precedes
acceptance documentation. No stage/restore/commit/merge/push/archive is authorized.

## Approved owner readiness expansion

The supervisor subsequently approved sessions/service.rs and backend/opening.rs,
bringing the Rust lease to ten enumerated paths. Read-only predicates alone
cannot distinguish invalidated opening producers or physical stop after timeout.
Owner-local checked producer identities therefore retain separate physical and
unclaimed-result obligations. Actual launch and receive paths wrap their own
messages; stale owned results discharge accounting, arbitrary unowned records
cannot. Panic without an owned result remains an obligation under the original
host deadline. RuntimeService begin_retirement prevents new periodic polls and
independent idle releases while existing accepted cleanup progresses. No result,
deadline or resource authority changes. Fresh before bytes/modes/index are in
owner-expansion-before, including the partial host implementation and real reds.

## Frozen post-teardown recovery

The supervisor approved recover_rebind(failed, target, retirement_timeout) on
LocalBackendHost. It requires the exact retained Failed token, original genuine
successful release/progress, successful outgoing join, and successful cleanup of
the old candidate and validation worker. Timeout/panic/partial teardown cannot
recover into success. A new checked transition retains the original release
proof without new release commands, validates a fresh candidate, and publishes
only after final background validation. Keep one flat predecessor failure for
read-only polling; predecessor mutation refuses and oldest-token eviction bounds
retention. The parent's correction explicitly keeps MemorySessionDrafts solely
in the client host, shared across candidates/publication; LocalBackendConfig has
no client draft field and gains none. No acceptance is implied by this freeze.

The supervisor also approved four individually cfg(test) owner helpers for
forward-only isolated producer sequence setup and zero-id unowned result
injection. Setters assert clean, unlocked accounting and never clear obligations
or sticky failures. Injectors only send an unscheduled empty poll/Discovery
envelope through the real sender; receive paths remain unchanged. Tests live in
the leased backend/tests.rs. Pre-edit bytes/modes/index are retained in
helper-expansion-before. No public/test feature bridge is added.

The delivered recovery target clarification supersedes only the earlier
same-target restriction: recover_rebind may use any currently valid registered
key for the same adopted Backend, or None, including the former outgoing
workspace and outgoing-None -> None. Ordinary prepare retains its same-target
refusal. Recovery creates a fresh service/revision or genuine no-worker binding;
it never revives a retired handle, generation, lease or command. All release,
successful join, validation/candidate cleanup and sticky failure requirements
still apply. Recovery-target-before retains the actual pre-edit source/index.

The delivered missing-submission decision supersedes OpeningState's boolean
readiness: retirement_ready returns Result<bool, BackendError>. Both guards
record actual successful submission separately from physical execution and
unclaimed results. Missing submission, unwinding and accounting mismatch retain
a sticky failure. Both owners' existing physical running sets must be observed
before a terminal failure propagates; received results and original requests
retain their actual semantics. The two approved read-only physical queries are
RuntimeService::retirement_producers_running and
OpeningState::retirement_producers_running, each returning Result<bool,
BackendError>. No result consumption or scheduling occurs in these queries.
Missing-submission-before retains source bytes/modes/index before this change.

## Failed commitment proof and bounded fixture continuation

The supervisor approved a host-only correction after the retained full Backend
380/1 failure. A non-PartialTeardown Commit error cannot prove zero effects:
release.rs returns Busy when an already-committed preparation reaches observer
capacity. The host keeps commitment uncertainty after admission. Only one newly
owned ValidateWorkspaceRelease query may establish cancellability after an
original terminal error, excluding PartialTeardown, successful release and
post-release failures. It must return the exact original token and lease vector
from the unchanged source binding and service. Pending, rejected, full or failed
proof retains commitment; failed admission is cached without re-admission.
Original failure detail, progress and request outcomes remain retained.

The actual cancellation command still decides whether cancellation is legal.
A competing commitment after positive validation makes that cancellation fail.
Terminal Commit refusal finishes its existing progress observation; a captured
pending lease vector cannot cause endless fresh progress requests that hide the
original error.

The additive recovery fixture permits at most three distinct transactions under
one absolute deadline. Each terminal typed Busy before effects requires unchanged
source ownership, released=false, positive owner proof where Commit was admitted,
actual Cancel Applied and completed candidate/validation cleanup. Other failures
surface immediately. It logs refused transaction and original request identities;
the successful transaction performs one original Commit and one actual stop.
This fixture does not change production retry policy or replace old results.

Controlled tests use a real LocalBackend worker in an owned stepping thread and
the existing queued RuntimeService spawner. They cover pending/exact proof, actual
cancellation and fresh preparation, committed observer-capacity Busy, cached
proof failure, full admission and a competing commitment. Negative predicate
controls reject changed token, revision, service and leases without publishing
those constructed values as owner results. Writer checks and independent review
remain separate; no broader acceptance is recorded here.

The final allocator audit required a further approved correction in backend.rs.
Private checked_service_prefix(SystemTime, u32) returns Result<u64, BackendError>.
Private allocate_service_epoch uses the same checked counter and a
OnceLock<Result<u64, BackendError>>. It caches prefix initialization success or
failure before spending a sequence. Closed errors distinguish a clock preceding
the UNIX epoch, a nanosecond prefix exceeding u64 and a zero clock/process XOR
prefix. Production initialization has no truncation, default, retry or reset.
The public allocator retains its compatibility panic on failure; fallible host
callers propagate errors. Cross-process prefix separation remains probabilistic.
The original supplied-zero-prefix sequence control remains unchanged; additive
controls cover fixed conversion, boundary conversion and cached failure without
spending or resetting an isolated counter. No production static is reset.

## Authorized repair of the independent host findings

The independent checker returned REWORK with three semantic findings despite
407 passing tests. Its verdict and receipts remain separate from the repair.
The complete external approved-expansion record governs this ten-path increment,
including admission callback correction 020c6fc4-fdea-4aab-94e2-43d3e3b69ffd.

Every composed candidate enters a single private host-owned cleanup slot before
outgoing Prepare admission. Refusal returns the actual error without a transition
or invented request. Cleanup retains its worker, original two-second deadline
and sticky failure until actual join. Successful cleanup permits a later explicit
prepare; failure keeps replacement refused after late join. Shutdown observes the
slot under its existing deadline and retains failure.

Validation remains owned while unfinished and checks the original retirement or
recovery deadline. First timeout, panic, clock or result failure remains immutable.
Late result/physical completion and actual join finish cleanup without publication
or recovery eligibility. Cancellation and explicit validation joining follow the
same rule. Failed cancellation cannot issue another Cancel on repeated polling.
The original failed-Commit proof-to-Cancel path remains separate.

The single individually cfg(test) admission helper is
test_with_admission_held(&self, held: impl FnOnce(Self)) -> Result<(), BackendError>.
It truthfully try-locks admission and supplies the same Arc<Inner> owner once under
that guard. The fixture installs that owner before observing the host and restores
the original if acquisition refuses. Normal panic poison remains intact. The
single cfg(test) ValidationHook executes in the actual validation thread before
unchanged pair/root reads. Its captured test gate can hold the thread after the
real result send; the actual completion clock follows capture disposal. Tests
never supply a validation result or timestamp.

actual_publication_failure accepts only the intended Publishing failure and
reports other terminal states/errors immediately. actual_recovery proves exact
retained failure, original Applied/progress, outgoing join, target/provenance and
absence of sticky errors before polling owned cleanup under an unchanged deadline.
It invokes recovery once after join. Invalid-target negative controls use the
same helper and assert unchanged successor sequence and original handles. No
generic retry follows from the separate three-transaction Commit-Busy policy.

Fresh repaired checks and preservation are required before delivery. Independent
PASS with empty findings precedes acceptance documentation. The HTTP/2 interruption,
scaffold failures, behavioral reds and predecessor REWORK remain historical facts.

## Independent HTTP/2 recovery acceptance

Fresh `check-http2-recovered-host-lifecycle.json` has exactly
`verdict/summary/findings/evidence`, verdict PASS and findings[]. This docs-only
stage parsed that report before editing. It accepts the ten-path headless host
seam and all three source-traced REWORK repairs. Callable signatures, phase/error
matrix, release/candidate/validation/recovery ownership and required controls are
in [the executable contract](../../../spec/backend/workspace-switch-contract.md#headless-workspace-host-binding-after-independent-repair-pass).
Earlier proposal/pending-review statements in this file remain historical and
are superseded only for this bounded seam. Full task acceptance stays open.

### Actual delivery, review and retained authority

The complete current writer delivery is
`/Users/texas/.pi/agent/sessions/--Users-texas-Workspace-minipi-ui--/subagent-artifacts/outputs/8318b24f-5d33-4534-8546-d8411691e745/backend-capabilities/workspace-host-binding-delivery.md`,
SHA-256 `5f3821d589a3a320fe3c47f782517044510787d3dc2bbebc362464c00a58acab`.
The fresh read-only checker is
`/Users/texas/.pi/agent/sessions/--Users-texas-Workspace-minipi-ui--/subagent-artifacts/outputs/76605c14-8501-44e2-bc80-458d1f8ba155/backend-capabilities/check-http2-recovered-host-lifecycle.json`,
SHA-256 `b2275939f276ea37545e07d9bbd3bb0f0f70f7c3dd6c2b7e9a2b7f6e1fc26c0c`.
These are the actual stored output mappings; the parent retains producing-run
metadata and owns `recover-checked-subagent-report`. The earlier writer's pending
review statement describes its delivery time and does not override the later PASS.

The whole final authority is
`/Users/texas/Workspace/.minipi-ui-recovery/continue-backend-e5sgnuun/workspace-host-binding-approved-expansion.md`,
including all three repairs, native admission callback correction
`020c6fc4-fdea-4aab-94e2-43d3e3b69ffd` and HTTP/2 interruption note. Predecessor
writer/checker reports remain in
`snapshot-completeness-start-cfQrp3/predecessor-host-rework/reports` under that
recovery parent. Its checker `6ff3bcbd-8da1-4902-b7df-04efd5c6e573` remains REWORK
despite 407 independent passes (Backend388/API18/Pi1), strict checks and stable
source/mode/index/assertion receipts. Its docs stage did not launch.

### Fresh independent gates

Complete raw logs and actual exits are under
`/tmp/mpi-check/workspace-host-binding-rework/http2`.

| Scope | Receipt stem | Exit and executed count |
| --- | --- | --- |
| Full Backend library | independent-http2-backend | 0; 401 passed, 0 failed/ignored/filtered |
| API service_semantics | independent-http2-api | 0; 18 passed, 0 failed/ignored/filtered |
| Pi extension_responses_have_flat_shapes | independent-http2-pi | 0; 1 passed, 0 failed/ignored, 98 filtered |
| Strict API/Pi/Backend lib+tests Clippy | independent-http2-clippy | 0 |
| Ten leased paths, read-only rustfmt | independent-http2-rustfmt | 0; edition 2024, skip_children=true |
| Tracked whitespace | independent-http2-whitespace | 0; empty diagnostics |
| Three added Rust whitespace commands | independent-http2-added-binding/-tests/-retirement | Raw 1 each; empty diagnostics |
| Preservation | independent-http2-preservation | 0; failures[] |

These are 420 distinct fresh independent tests. Full Backend includes the 13
REWORK controls and all overlapping focused subsets. Writer Backend401/API18/Pi1,
predecessor407 and historical suites remain separate evidence and are not added.
Cargo ran directly and serially with `--locked --offline -j1` and tests with
`--test-threads=1`, target `/tmp/mpi-check/target`, stable TMPDIR/TMP/TEMP all
`/tmp/mpi-check/snapshot-appearance-themePreset-activeWorkspace-navigator/workspace-host-binding-rework-http2-tmp`.
Target ownership was inspected; unrelated processes were left alone. This
documentation stage reruns no Cargo, Rust tests or formatter.

| Independent log | SHA-256 |
| --- | --- |
| Backend | `1373cd51ee72cd08957187182a51000e2ee63bf032127d3f73220959e50d6a8c` |
| API | `82e6a256c182782f72cd40a79efc305493f9fc8ac64921eb419ddb7abcc3a198` |
| Pi | `5452494a82673619ec3870dc249b99f64c3dce5421327fb94145a003a9e8b11a` |
| Clippy | `2bc683fb4e4f4f21ee9ee39e2b8ecce2efe20d3b1be57bda5316aa519ab3d30a` |
| Empty rustfmt/whitespace | `e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855` |
| Preservation log | `b6ad2142dcd690275a5841791a2ec937e0cd068aeb6681739b6f993e29028570` |

### Source, assertions and index preservation

Independent before/after capture contains 503 byte/mode inputs, with failures[]
and final current-byte drift[]. The documentation entry also matches all source
bytes/modes in that checker capture. These inventories describe recorded
repository/validation inputs, not an exact compile graph. All ten leased Rust
paths have mode33188 and these accepted SHA-256 values:

| Path under crates/minipi-backend/src/ | SHA-256 |
| --- | --- |
| app/backend_host.rs | `58fa8ed37f1a91398a54b08eee3da717994d84c140d36594c4b2ce2a2bdeee8e` |
| app/backend_host/tests.rs | `6754886127411b17a98e9ce610e9c47ed2f7679fa476507c0b69ec7f5e092a30` |
| app.rs | `185f9938eeaa7e328fec7ac07dac1b252b2f481ff66d16268a1647b74cf94503` |
| backend.rs | `03bbccc4fa5e72ab4f9b7fa2cfc90a74474be1b84d9f130481a63351efb6785f` |
| backend/tests.rs | `b81c8148fd458e0b281ba2aa3d303b7324d2e48750fe5bff7c280ee91a55d924` |
| app/backend_host/binding.rs | `231572dc3b19925969a701cfbf6f545154f6adb20241e535a76775e7f3a06664` |
| app/backend_host/binding/tests.rs | `f80148e895daab72e42e4f6a18af730c945ff686d4300daba241d409387aaa12` |
| backend/retirement.rs | `e2127cf797b834968d78c9990de31638b986ed3733c77d35a295149db2bbfc6c` |
| sessions/service.rs | `115033afa377adb89caf3b0655a32e5495e532b1f7442e76ed2dd0c176d89906` |
| backend/opening.rs | `6e3174ad14fe4a81389f18e7ea849585b71f80d80ad1f11e2517fcbd1c8e6205` |

The repair changed four Rust paths and appended three task documents; the
independent reviewer changed no repository files. Preservation retains 379
original bodies/2,408 assertions, 414 predecessor bodies/2,770 assertions
including 35 prior additions, and 418 interrupted bodies/2,802 assertions
including four interrupted controls. Nine further tests are additive. Nine
manifest/lock inputs and compared modes remain unchanged. The only authorized
existing helper corrections are actual_publication_failure and actual_recovery;
caller assertions remain protected. Producer physical/submitted/unclaimed
obligations, original release handles and positive failed-Commit cancellation
proof retain their actual outcomes and are never replayed.

Branch stays `refactor/backend-capabilities`, HEAD
`472d33565dea78274d2b98a61bf62c74c76a27cd`. Raw index, text entries and cached
binary patch remain unchanged, with 89 staged changed paths: noStagedFiles=false.
Text-index SHA-256 is
`35d91fefbf08c81b1acc8c5787a2f647bb69723e3721dcd2226e2b13db13aa5a`;
cached-patch SHA-256 is
`799861c97886c3278e84b2274b04ba671ecb46552befeab321b72de2efd981b4`.
No old source/index restoration, staging, commit, push, merge or archive occurs.

### Failure chronology remains separate

The original 7200000 ms writer timeout/missing delivery remains failed. Original
Backend370/1 and380/1 exit101, shutdown/producer/compile/lint/focused failures,
raw preservation-1 and added-file no-index1 keep their actual receipt scopes.
Predecessor407/REWORK and its full stable-input/strict receipts remain unchanged.

Writer `9391ba9d-6d6c-4937-b15d-00aeaa29948a` failed at
`2026-10-10T02:12:40.782Z` with Upstream HTTP/2 stream failed, exit1 and
acceptance rejection `Structured acceptance report not found.` Workflow
`c2929fed-40a8-4b15-b7dd-14961fa237bd` failed at
`2026-10-10T02:12:41.038Z`; no reviewer/docs launched in that failed run.
The retained OHAHo8 capture at `2026-10-10T02:13:24.581Z` has 503 files/modes
with no capture drift. Its failed-host-rework-http2 retention contains 544 files,
19021474 bytes, missing[]/drift[], with copied hashes/modes verified. It is
partial implementation preservation, not tested-final evidence. Recovery used
the stored `openai/gpt-6.1-sol` Agent/tool/model contract without fallback.

Interrupted behavioral-red is exit101, 0 passed/4 failed/388 filtered; it exposes
second candidates after actual Busy/QueueFull, repeated ineligible successor
issuance and unfinished validation past deadline. Interrupted repair-1 is exit0,
4 passed/0 failed/388 filtered. Scaffold-compile and scaffold-compile-2 are
exit101 compile failures, not behavioral reds. Their four raw receipts remain
unchanged in `/tmp/mpi-check/workspace-host-binding-rework`.

Recovered controls-1 is exit101, 11 passed/1 failed/388 filtered: Failed polling
re-admitted Cancel after original Applied and validation timeout. Final full401
follows its authorized source repair. The automatic-formatting launch comparison
and two no-index diffs remain exit1 with their before/input/source provenance;
live formatting bytes were preserved. Final validation-ready/after match, and
no test body/assertion was weakened. Raw added-whitespace commands stay exit1
with empty diagnostics; the separate validator passes exit0. No unsuccessful
receipt is relabeled or counted as a new passing product control.

### Documentation and next integration boundaries

This stage changes only existing design/implement/host research/manifests and
matching workspace-switch/Pi RPC/quality/index sections. Node checks local links,
JSONL entries, source/mode and exact raw/text/cached staging, report schemas and
unsupported-key rejection; receipts belong in
`/tmp/mpi-check/workspace-host-binding-rework/http2/docs-lifecycle`.
The final docs output uses exactly the ten supported writer keys with nonempty
actual command evidence and noStagedFiles=false. Reviewer output remains exactly
four verdict fields. The complete delivery stays bound to the authoritative
runtime destination; it is not replaced by an ancestor or a short attestation.

Next assign typed controller/subscription, then composer, then shell/close/switch
integration leases. Preserve retained entity/draft/focus state, BackendHandle/
WorkspaceKey/service epoch, atomic bootstrap, overflow resync without replay,
versioned extension guards and once-per-operation clear-text restoration. See
[the UI integration proposal](./verified-stop-work-and-next-ui.md#proposed-next-serial-increments).
Legacy SessionController<RuntimeSupervisor>, UI521/18, workspace fmt1, native
desktop/clipboard, installed SDK, actual Pi/provider, remote, B2-L3/B3/B4/B5 and
whole-task acceptance remain open. No broader implementation or completion
follows from this scoped PASS.

Final docs validation resolves 54 manifest entries and 83 local links, including
the new host anchors. Exactly nine existing documents/manifests changed across
503 captured paths; all source/test/dependency bytes, modes and raw/text/cached
staging remain unchanged. Tracked whitespace exits0 and direct document scans
find no trailing whitespace. Both stored reports retain their hashes, the fresh
four-field checker parses PASS/findings[], and the supported ten-key report
validator rejects an injected preserveStagedIndex key. Task status remains
in_progress with 89 staged changed paths. Node receipts and before/after captures
are in docs-lifecycle; no Cargo, source formatter, staging or archive ran here.
