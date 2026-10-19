# Editor-text observation contract

The parent approved this bounded increment under the existing in_progress task.
The retained planning audit has acceptance:none, producer
759671bd-cee0-48ca-939a-5d7c21acfbca and mapped audit SHA256
38f52cbcb6ff19b0f62d26dfeac04867437bf3f50f493dd913ada01eb71f24cf.
Its copied544 files/9203231bytes have missing[]/drift[]. Original HTTP2/exit1/
missing-output failures and all historical failed gates remain separately retained.

## Frozen shape and ownership

```rust
pub struct EditorTextVersion(std::num::NonZeroU64);
impl EditorTextVersion {
    pub fn new(sequence: std::num::NonZeroU64) -> Self;
    pub fn get(self) -> u64;
}
pub struct EditorTextObservation {
    pub lease: RuntimeLease,
    pub version: EditorTextVersion,
    pub text: String,
}
// SessionSnapshot:
pub editor_text: Option<EditorTextObservation>
```

Version follows existing transparent Serde identity conventions; snapshot DTOs
remain non-Serde observations. One private backend/editor_text.rs authority owns
one checked service-lifetime sequence and one latest observation per session.
Actual service generation routing followed by resource Applied and genuine
current lease/scope/generation/lifecycle/preparation eligibility authorizes capture.
Reuse extension_lifecycle_open; direct reducer calls cannot mint observations.
Preserve exact strings and the existing absent/null/non-string-to-empty codec/raw
behavior. None differs from Some(empty). Every eligible event gets a fresh version,
including identical text. Final u64 is valid; exhausted eligible events clear only
their affected old observation once. Rejected arrivals cannot retire another owner.

## Lifecycle and projection

Retain through unrelated events/settings/history, reads, observer detach and
overflow. Retire on exit/idle detach/replacement/remove/close/retirement and only
successful preparation. Temporary workspace preparation publishes opening state
before fallible capture, so lifecycle reconciliation must not mistake that record
for successful editor invalidation. Successful preparation explicitly clears and
publishes; failed preparation preserves absent an independent lifecycle transition.
Actual retained preparation records refuse arrivals until every guard permits
them. Cancellation restores eligibility without resurrection.

Query::Session, SessionChanged and atomic bootstrap clone the same retained
projection. Editor versions are independent of transcript revision, EventCursor,
dialog versions and changing opening incarnation. First attachment-pump text
survives the later opening-token change. Reads allocate no editor/runtime identity,
start no work, consume no completion and renew no deadline; genuine RequestId
admission remains unchanged. Legacy drafts/reducer/composer remain intact.

## Lease, preservation and gates

Exactly seven Rust paths are leased: crates/minipi-api/src/identity.rs,
crates/minipi-api/src/snapshots.rs, crates/minipi-api/tests/service_semantics.rs,
crates/minipi-backend/src/backend.rs, crates/minipi-backend/src/backend/session.rs,
new crates/minipi-backend/src/backend/editor_text.rs and append-only
crates/minipi-backend/src/backend/tests.rs. Only the original API snapshot literal
adds editor_text: None. Preserve every other original byte/assertion and protected
Cargo/lock/vendor/locale/theme/GPUI0.7.0 and outside-lease source. A cfg(test)
forward-only counter setup may operate only on an isolated empty authority.

Controls use actual queued runtimes and public commands/queries/events/bootstrap.
Cover exact/Unicode/empty/tolerant codec, fresh identical versions, refusal before
allocation, lifecycle and preparation/cancel/failure/multiple owners, attachment
ordering, nonmutating reads/overflow, removal/reopen/retirement and exhaustion.
Compare full projections plus genuine pending handles, sends/starts and deadlines.
Final gates: full Backend lib, API service_semantics, retained pure Pi protocol
and domain_projection controls, strict API/Pi/Backend lib+tests Clippy, seven-path
read-only rustfmt and scoped whitespace. Serial direct locked/offline/j1 Cargo
uses /tmp/mpi-check/target and the approved editor-text-observation-tmp root.

Bounded evidence inventories are not exact compile graphs. Preserve89 staged
paths/473 entries, text SHA256
35d91fefbf08c81b1acc8c5787a2f647bb69723e3721dcd2226e2b13db13aa5a and cached SHA256
799861c97886c3278e84b2274b04ba671ecb46552befeab321b72de2efd981b4;
noStagedFiles=false. Evidence lives under snapshot-completeness-start-Dv4yEy/
editor-text-evidence/{writer,check,docs}. Writer reports have exactly ten supported
keys and reject injected preserveStagedIndex. Independent PASS precedes acceptance
documentation; no acceptance is claimed here.

## Future client rule

Consider (RuntimeLease, EditorTextVersion) once, including discarded observations.
Validate binding/generation, adopt latest valid bootstrap/resync state, flush
textarea edits first and protect later user edits with checked client stamps.
Dirty/nonempty retained Prompt drafts win without trusted consumption state;
clean empty Prompt may adopt. None neither clears drafts nor erases watermark.
Programmatic replacement does not increment user stamps. Preserve Steer/FollowUp.
No client drafts/stamps/acknowledgements/persistence enter Backend. This is a later
UI plan. Typed panel/editor/composer/close/switch, B2-L3/B3/B4/B5, native/SDK/provider/
remote and whole-task acceptance remain open, including prior UI521/18 and fmt1.

## Approved eighth-path exact-stop fixture migration

The scope's explicit follow-up expansion supersedes the earlier seven-path and
sole-original-API-exception wording only for binding/tests.rs and the original
actual_host_commit_waits_for_original_exact_stop_and_retains_lease_progress_without_replay
body. Preserve every original assertion expression in order and all loops,
deadlines, source/target, held-stop lease, original requests and progress. Reuse
unchanged controlled fixture/attach/approved/commit/release/Stepper helpers.

The new full426/1 failure retains a real Releasing Busy refusal, pending original
lease and empty released/failures; no historical lock holder is established.
Physically return queued start/poll work before capture. Registered exact-stop
work runs in an owned thread; observe actual stop entry and Pending while held,
release its channel, join and claim the actual service result. Panic-safe inline
coordination releases and joins before propagating assertion failure. Existing
held-poll and queued-stop deadline controls remain byte-identical; no production
policy, shared helper, generic retry or fabricated completion changes.

Capture pre-expansion bytes/modes/assertions/index, retain both full426/1 failures,
then run focused real controls, one final full Backend gate and affected strict,
eight-path formatting/whitespace/preservation gates on composed inputs. Earlier
API/Pi successes retain their earlier input mapping. Independent review and
PASS-only documentation remain pending; this scope is not product acceptance.

## Retirement repair freeze after independent REWORK

The predecessor507 passing tests remain bound to their original inputs. The
checker source-traced unsafe allocation when admission.try_lock is unavailable;
no executed retirement regression existed in that review. Fresh assertion reds
must precede correction and retain unchanged assertions through the repair.

Allocation requires genuine eligibility and known active admission, checking
both retiring and retired with the actual guard held through mutation. The sole
service seam is pub(crate) fn retirement_started(&self) -> bool returning the
existing self.retiring. Mere contention/poison preserves valid active text while
refusing fresh allocation; genuine retirement invalidates once even when admission
is unavailable. Real queued batches and unchanged test_with_admission_held prove
held retirement, active contention and active/retiring panic poison. No poison
clearing, copied authority, runtime policy or protected body changes are allowed.

Fresh evidence belongs to MiCR9O/editor-text-retirement-repair/{writer,check,docs}.
Only editor_text.rs, append-only tests.rs and the exact service accessor are leased.
Fresh full Backend/API/Pi gates, strict Clippy, nine-path formatting and preserved
inputs/modes/index precede delivery. Independent acceptance remains pending.

## Independent composed editor observation and retirement acceptance

### 1. Scope and trigger

The current mapped `check-recovered-editor-text-retirement.json` parses with exactly
verdict/summary/findings/evidence, PASS and findings[]. It states acceptance:none.
This bounded independent verdict covers the composed semantic editor observation,
the approved exact-stop fixture and the three-path retirement repair. Earlier
pending-review statements above describe their original stages and are superseded
only for this composition. The task remains in_progress; no AC-B or full-task
checkbox closes. Future typed client adoption remains a plan.

Actual mapped reports are under
`/Users/texas/.pi/agent/sessions/--Users-texas-Workspace-minipi-ui--/subagent-artifacts/outputs/591f8b3e-dd63-486b-b166-95353c2e1e0d/backend-capabilities`:

| Artifact | SHA256 |
| --- | --- |
| recovered-editor-text-retirement-delivery.md | `4ca6fd566d910a2d75eab1167d83df6e8acb9ad8cf941893e3a47d706f292f85` |
| check-recovered-editor-text-retirement.json | `f9909a59116514935b0a58cebaa89986cc2cfe03fc23792b20f996f738206931` |

The writer's pending-review language records its delivery stage; the fresh
checker supplies the subsequent product verdict. Recovered runtime report
acceptance is a separate orchestration stage reported by the parent. These
mapped hashes, parsed schemas and disk receipts establish their stated evidence;
disk validation alone does not establish runtime acceptance. The original failed
run remains failed.

### 2. Delivered signatures

```rust
// minipi_api::identity; transparent Serde, zero rejected
pub struct EditorTextVersion(std::num::NonZeroU64);
impl EditorTextVersion {
    pub fn new(sequence: std::num::NonZeroU64) -> Self;
    pub fn get(self) -> u64;
}
// minipi_api::snapshots; Clone/Debug/PartialEq/Eq, no Serde wire schema
pub struct EditorTextObservation {
    pub lease: RuntimeLease,
    pub version: EditorTextVersion,
    pub text: String,
}
// SessionSnapshot:
pub editor_text: Option<EditorTextObservation>
// Private shared constructor in backend.rs:
fn session_snapshot(resource: &SessionResource, key: &SessionKey,
    service: &ServiceId, opening: Option<OpeningSnapshot>,
    extension_request_version: Option<ExtensionRequestVersion>,
    editor_text: Option<EditorTextObservation>) -> SessionSnapshot
// Private LocalBackendWorker<A> methods in backend/editor_text.rs:
fn editor_lease(&self, id: &SessionId) -> Option<RuntimeLease>
pub(super) fn record_editor_text(&mut self, id: &SessionId,
    generation: u64, text: String) -> bool
pub(super) fn reconcile_session_editor_text(&mut self, id: &SessionId) -> bool
pub(super) fn reconcile_editor_text(&mut self) -> Vec<SessionId>
// RuntimeService<A>; sole added production service seam in this repair:
pub(crate) fn retirement_started(&self) -> bool { self.retiring }
```

The boolean mutation results indicate a visible retained observation change,
including one invalidation. They grant no runtime completion, delivery receipt or
client-consumption acknowledgement. Public commands/queries/events, persistence,
dependencies and raw Pi protocol retain their existing shapes.

### 3. Owners, admission and projection

Private EditorTextState owns one checked u64 sequence for the entire ServiceId
lifetime and at most one latest observation per retained session. Close/reopen
does not reset it. Every eligible arrival, including identical text, receives a
fresh nonzero version. Opening incarnation, blocking-dialog version, transcript
source revision and global EventCursor remain independent identities.

Pump captures exact decoded ExtensionEditorText text before moving the event.
Only actual RuntimeService routing followed by SessionResource Applied permits
recording. Direct reducer calls cannot mint observations. The existing codec
converts missing/null/non-string text to empty on this known event and preserves
raw protocol data. None means absent or invalidated; Some(empty) records an
accepted clear. Whitespace and Unicode remain exact.

record_editor_text obtains the actual shared Inner.admission guard with try_lock.
Unavailable admission, retiring and retired all refuse allocation. The successful
guard remains held through genuine lease/resource/scope/generation/lifecycle and
preparation checks and through arrived's sequence/latest mutation, then is dropped.
A check followed by unlocked mutation would not serialize with the retirement
fence. Existing extension_lifecycle_open remains the lifecycle authority; the
sole retirement_started accessor reads RuntimeService's existing retiring flag
without copying authority or changing scheduling, policy, errors or deadlines.

Reconciliation preserves an otherwise valid active observation under admission
contention or poison. Actual RuntimeService retirement invalidates even when
admission is unavailable; known admission retiring/retired and genuine lease or
resource lifecycle loss also invalidate. Removing an existing observation returns
true once, so subsequent pumps publish no repeated editor invalidation. Accepted
runtime events, original requests and cleanup continue to run without replay.
Legacy reducer draft behavior remains intact; the observation adds no draft owner.

Exit, idle detach, quarantine, replacement generation, removal/close/reopen and
retirement retire the observation before affected publication. Successful session
or workspace preparation explicitly invalidates after successful capture; failed
capture preserves valid text despite temporary preparation/opening publications.
Actual retained preparation records refuse arrivals until all guards permit them.
Cancellation restores eligibility without resurrecting text. First attachment-pump
text survives a later opening-token transition.

u64::MAX is valid. Exhaustion never wraps or resets: only an otherwise eligible
arrival clears its affected old observation once, retaining unaffected sessions.
Foreign, stale or refused producers spend no sequence and cannot clear another
owner. Query::Session, SessionChanged and atomic bootstrap/overflow clone the same
retained projection. Observation allocates no editor/runtime identity, starts no
work, consumes no completion, renews no deadline and replays no command. Genuine
query RequestId admission remains separate and unchanged.

### 4. Validation and error matrix

| Condition | Required retained behavior |
| --- | --- |
| Known active admission plus genuine route/resource/current lease and open lifecycle | Fresh checked version and exact latest text |
| Foreign/stale route, rejected resource, wrong scope/generation or actual preparation | No allocation or replacement |
| Active admission WouldBlock or genuine poison | Exact old lease/version/text retained; no editor replacement/invalidation publication |
| Real runtime retirement with held/poisoned admission | No sequence spend; old observation invalidated and published once |
| Known admission retiring/retired | No allocation; invalidate existing observation once |
| Successful close/workspace preparation | Synchronous invalidation and coherent publication |
| Failed capture with temporary preparation records | Preserve old text absent another genuine lifecycle transition |
| Cancel with another preparation owner retained | No resurrection; arrivals remain refused |
| Eligible final sequence / subsequent exhaustion | Mint u64::MAX / affected-only single invalidation; never wrap |
| Repeated query/bootstrap/overflow or observer closure | Retained equality; no execution, cleanup, deadline or draft effects |

These are observation eligibility rules, not new public error variants.

### 5. Good, base and bad cases

Good: a real retained batch arrives while active admission is held. The old
observation stays exact, the sequence does not advance and original requests
still complete. A later genuinely eligible event mints once. Base: an accepted
empty string remains Some(empty) through query/event/bootstrap. Bad: treating
WouldBlock or poison as active permission, or clearing active text merely because
admission is unavailable.

### 6. Controls, receipts and preservation

Fresh independent evidence is under
`/Users/texas/Workspace/.minipi-ui-recovery/continue-backend-e5sgnuun/snapshot-completeness-start-jNz3hC/editor-retirement-http2-recovery/check`.
Complete command/environment/ownership logs, exits, names, before/after inputs,
preservation and semantic review accompany the actual receipts. receipts.json
SHA256 is `8339fbc4d54b4559bfcf99b9b6ec27ad409f67854ec711d5ef55f89bb0fafb84`.

| Fresh independent gate | Result | Raw log SHA256 |
| --- | --- | --- |
| Backend lib | exit0,431/0/0/0 filtered | `909418cfa268ede4ff63054095fd9f530b85989554a7c105f452eb397a4c078a` |
| API service_semantics | exit0,20/0/0/0 | `3570400048ece40b655558b229ca94bcb0ca9ec90fa24bed8ea524b5b84c142f` |
| Pi protocol:: lib | exit0,37/0/0/62 filtered | `1862b0462ed48bc2d19be006758a624dc06452897c6cfdacdc885a92ec721aa9` |
| Pi domain_projection | exit0,23/0/0/0 | `12c22365416b11f2c295208710a41c95d837aa59e0c7518dbf53496885840f9d` |
| Strict API/Pi/Backend lib+tests Clippy | exit0 | `4f27ac380b22e1d975eee20ce727fa8cbc09061177f6253af0777fd4de7b7506` |
| Nine-path read-only rustfmt; tracked/cached whitespace | exit0 each | `e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855` |

Count511 distinct independent cases once. The four retirement controls already
belong to Backend431; writer511 and predecessor507 are separate scopes. Cargo
ran serially with --locked --offline -j1 and --test-threads=1, target
`/tmp/mpi-check/target`, TMPDIR/TMP/TEMP all
`/tmp/mpi-check/snapshot-appearance-themePreset-activeWorkspace-navigator/editor-text-observation-tmp`.
Unrelated target owners were left untouched. Documentation reruns no Cargo or
formatter.

Four append-only controls use genuine queued batches, the unchanged actual
test_with_admission_held helper and panic/unwind poison without clearing it:
editor_retirement_held_admission_refuses_retained_batch_and_invalidates_once,
editor_retirement_active_contention_preserves_observation_and_later_arrival_mints_once,
editor_retirement_active_poison_preserves_observation_without_allocation and
editor_retirement_poison_after_real_fence_invalidates_once_without_allocation.
Preserve sequence, exact projection, once-only publication, actual reducer intake,
original handles, sends/starts and retained hub equality. Post-fence/poison hub
inspection is labeled retained observation because public bootstrap admission is
closed. The existing full editor controls cover identity/codec/attachment,
lifecycle/preparation/overflow/exhaustion and nonmutating reads.

Independent before/after154 bounded byte/mode inputs match. preservation.json has
failures[],148 protected inputs,144 original Backend bodies, a byte-identical
original prefix, unchanged red tokens beyond formatting/trailing commas and the
sole service accessor. Composed reconstruction reverses only API editor_text:None
and the approved host body; all15 original host assertions remain in order. Shared
host helpers, held-poll refusal and deadline controls stay protected. These
inventories are bounded, not exact compile graphs.

All nine composed Rust paths have mode33188 and current accepted SHA256 values:

| Path | SHA256 |
| --- | --- |
| crates/minipi-api/src/identity.rs | `b015c266c909ece032043e5c163269f9f17d3a1ec70976f0d44be4d88ba8fb15` |
| crates/minipi-api/src/snapshots.rs | `d81a8ee616298fd3645a14ffb304c1170288429bab31aa6a2de09c01827fc514` |
| crates/minipi-api/tests/service_semantics.rs | `92915fb53681b596f48a09aa5be6b31444d06d8f71edd174091b58e020de7350` |
| crates/minipi-backend/src/backend.rs | `31f7afbe0cb4a57e86582ab1f013607cee12bb19f8d60626e6e2dcca7a3c7be8` |
| crates/minipi-backend/src/backend/session.rs | `283981cf8142c3c3d68dfcb1186d994d59cc5f3c4622862c91c8fb36f2e880fb` |
| crates/minipi-backend/src/backend/editor_text.rs | `7f8eb0064d93467663ef009cc49f93ae0703f90146e00867c0c39410a873afc6` |
| crates/minipi-backend/src/backend/tests.rs | `ef5f79c4472a980ad496a3259b2f3122bff51db2a98fc79643d65a4409f6ffab` |
| crates/minipi-backend/src/app/backend_host/binding/tests.rs | `ccb89148eb403d3af984ca2152d13f8ab18e844b314bbca430e92cbe14d6a32d` |
| crates/minipi-backend/src/sessions/service.rs | `18e954bcf35d59b80d82a5d0dc8641817fdfb38597ad6c4290df79349010a7d8` |

Branch refactor/backend-capabilities and HEAD
`472d33565dea78274d2b98a61bf62c74c76a27cd` remain protected.89 staged paths/473
entries stay nonempty: noStagedFiles=false. Exact index SHA256 values remain:
text `35d91fefbf08c81b1acc8c5787a2f647bb69723e3721dcd2226e2b13db13aa5a`,
NUL `97144791c8f162c9ff167e5f7abea936259f04e113e26b6fc42961becf582a3d`,
cached `799861c97886c3278e84b2274b04ba671ecb46552befeab321b72de2efd981b4`,
raw `451f1db7d16ffa919175d821b66062302eee430ddb8a8462cf5bf068a8bf3c3d`.
Existing outside-lease presentation changes remain preserved and unaccepted
without attribution. No global recapture loop or historical restore is permitted.

### 7. Wrong versus correct and separate delivery stages

```text
wrong: unavailable admission -> allocate, or active contention -> erase old text
correct: hold known active admission through mutation; preserve active old text
         under contention/poison; invalidate once from genuine retirement owner
```

The predecessor checker remains507/REWORK with acceptance:none. Its source-traced
finding had no executed retirement red. New frozen-production retirement-red is
exit101,0/4 with427 filtered; all four assertions observed sequence2 versus1.
Frozen editor hash is
`73f874a02ec049e400ff39dacd5f4a6717d245d69dbadbf472ebf11f74eb3eaa`.
Red log SHA256 is `4832fd3e9f1668c9e0323aac1c223ae3949d300ee84cdc2b3922a3fe34049b69`.
Unchanged-assertion green is exit0,4/0, log SHA256
`a6b0c1464a81c740f18cca6fd9e90d77e24ddf80fdc25e617ba41b4dd92e1a35`.
Writer final Backend431/API20/protocol37/domain23=511 remains writer evidence;
fresh independent511 establishes its own product verdict. Temporary
format-diagnosis exit1 and both earlier426/1 gates remain failed.

Original writer3dfb6d75-4452-44a6-a2f8-19823c39f511 and
workflowe55cfa54-f391-44d1-9bed-ab1afdbf5fcd failed with Upstream HTTP/2 stream
failed, native exit1, rejected acceptance and Structured acceptance report not
found. No checker/docs launched in that failed run. The retained packet has1265
files/40183845bytes/failures[]. Original disk report SHA256
`eabff38d7db39584fce63837031216c2d6d004b49c01932eea29aeda0dee14b5`
passed ten-key validation and unsupported-key rejection; original runtime LAST
delivery still failed. Recovered report reconciliation/delivery, parent-reported
runtime acceptance and this fresh independent PASS are subsequent separate
stages. None relabels the original failure or predecessor REWORK.

New documentation evidence belongs under
`/Users/texas/Workspace/.minipi-ui-recovery/continue-backend-e5sgnuun/snapshot-completeness-start-jNz3hC/editor-retirement-http2-recovery/docs`.
Node/read-only Git validate current source/modes/index, JSONL, local links/anchors,
whitespace and exactly ten report keys with injected preserveStagedIndex rejection.
Only the ten assigned existing documents/manifests change; no source/test/
dependency/mode/index write, Cargo, formatter, Python, stage/restore/commit/merge/
push/archive, SDK/Pi/provider/network/native/system clipboard operation occurs.

Documentation entry matches all154 accepted byte/mode inputs. Its bounded capture
adds the remaining leased documents and seven presentation paths for168 records.
The final document check resolves60 JSONL entries and97 local links/anchors;
exactly ten leased documents differ,151 protected inputs and all captured modes
stay equal, and presentationDrift[]. Scoped Git whitespace exits0. Existing
presentation changes predate this interval and remain outside acceptance. The
final supported-report receipt rechecks these inputs and preserves the same index.

Future client considered (RuntimeLease, EditorTextVersion), dirty Prompt protection
and checked edit stamps remain the earlier UI plan. None does not clear a client
draft or reset its watermark. Full typed UI/editor/composer/close/switch,
B2-L3/B3/B4/B5, native/SDK/provider/remote and whole-task acceptance remain open,
including UI521/18 and workspace fmt1.
