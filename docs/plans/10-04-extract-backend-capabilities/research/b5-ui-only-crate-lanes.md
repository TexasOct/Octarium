# B5 UI-only crate development lanes

## Authority and execution boundary

The user explicitly authorizes implementation against the fine-grained UI plan,
one subagent per crate, each editing only its own crate and reading all other
crates. The subsequent clarification restricts this concurrent wave to UI-side
work. Backend/API/domain/Pi/i18n receive no writer and remain byte/mode protected.
This overrides earlier sequential implementation scheduling for this wave;
accepted behavior, source/index preservation and exclusive ownership still apply.

This is multi-seam work: twelve independent UI package owners have different
rendering/state/runtime-adapter contracts. Each has an isolated detached worktree
overlaid with the actual dirty entry source, rather than stale HEAD alone.
Only that lane's package is writable. Source moves read the frozen original;
only the original package owner removes retired source. The parent alone owns
root manifests, local lock records, dependency synchronization and integration.
No commit, push, primary branch switch, task creation or archive is authorized.

Canonical live repository: `/Users/texas/Workspace/minipi-ui`.
Entry HEAD: `e9843457cb025c9e89810c84e4d2248dd95dac5a`.
Wave recovery root: `/Users/texas/Workspace/.minipi-ui-recovery/b5-ui-only-crates-754KTP`.
Lane cwd: `<wave>/lanes/<crate-name>`. Writable package paths below are relative
to that lane cwd. Other packages and root configuration are read-only to agents.

## Lane board

| Lane | Writable package | Concrete outcome / independent boundary | Local next gate and handoff |
| --- | --- | --- | --- |
| minipi-syntax | crates/minipi-syntax | Resource corpus, registry and parser core from original Workspace syntax; preserve thread-local parse state | Core tests/resources; selected exports and original test map |
| minipi-ui | crates/minipi-ui | Actual shared syntax service/editor dispatch integration and existing theme/components | Local shared UI checks; scheduler/resource interface for consumers |
| minipi-text-ui | crates/minipi-text-ui | Actual retained Markdown/plain text/source-selection/cache implementation from Sessions | Text-owned tests; stable style/source/open-intent interface |
| minipi-sessions-ui | crates/minipi-sessions-ui | Private Stream/composer/messages/tools/extensions ownership; adopt Text UI interface and narrow Subagents interface | Sessions-owned checks only; original failure/migration map |
| minipi-files-ui | crates/minipi-files-ui | Actual retained file tree/editor, opaque handle and injected client ports | Files-owned checks; backend prerequisites reported without headless edits |
| minipi-terminal-ui | crates/minipi-terminal-ui | Actual terminal UI and narrow runtime contract, retained selection/input/paint | Terminal-owned checks; desktop adapter contract |
| minipi-subagents-ui | crates/minipi-subagents-ui | Actual run tree/detail/browser/child surface with Sessions read/control interface | Subagents-owned checks; exact target/placement intents |
| minipi-settings-ui | crates/minipi-settings-ui | Actual settings retained state/pages/previews and typed preference intents | Settings-owned checks; application preference binding contract |
| minipi-shell-ui | crates/minipi-shell-ui | Actual chrome/layout/toolbar/toast state with retained view slots | Shell-owned checks; typed scoped actions |
| minipi-workspace-ui | crates/minipi-workspace-ui | Navigation/Dock/neutral panel registration; retire old implementation after receiver handoff | Workspace-owned checks; saved layout and close-intent contract |
| minipi-app-ui | crates/minipi-app-ui | Sole AppView, typed feature composition and lifecycle/persistence coordination | App-owned checks only; local host interface for desktop |
| minipi-desktop | apps/minipi-desktop | Concrete existing Backend adapters and unchanged launch/native example | Desktop targets only; actual adapter/entry wiring |

Each lane is an implementation owner, not a new planner. Owners read the current
fine-grained and complete plans plus applicable specs, then implement their own
package. Mixed-source files must be divided by actual state responsibility;
foreign AppView inherent impls cannot simply be copied into feature crates.

## Local closure, interfaces and validation

- Agents implement and fix their own crate, including its manifest, resources and
  meaningful tests. They do not run or repair global/other-crate suites. Root
  registration and global acceptance belong to the parent.
- An owner publishes concrete needed/provided signatures early. Cross-package
  changes are requests to the relevant owner via the parent, never edits to that
  package. The parent synchronizes delivered provider snapshots into a lane only
  at an acknowledged safe boundary; the owner then rechecks its own crate.
- Existing headless interfaces are immutable. If the final UI design depends on
  missing file revision/encoding/policy functionality, preserve existing behavior
  and report the exact prerequisite; do not invent authority, duplicate policy,
  add a forbidden production dependency, or mark final B5 acceptance complete.
- Keep source/resource/test identity and assertion maps. Retain original ignores
  and failures, including the known Sessions/Workspace baseline; deleting failing
  cases, suppressing warnings or hidden test features is not local closure.
- Cargo uses the wave's serialized gate wrapper. Initial cold per-lane targets
  exposed tool timeouts; preserve those incomplete receipts. The corrected
  runner supports background submission, reuses a cloned warm external cache
  and retires all local package artifacts before each gate under the serial
  lease. Submission success is not gate success. Freeze owned inputs while a
  gate runs; other packages are immutable in that lane. The wrapper owns local
  lock updates and rejects external resolution drift.
  Agents may use scoped read-only formatting/LSP separately, never workspace fmt.
- New package bootstrap files in lane snapshots only provision Cargo membership;
  they are not delivery, test evidence or substantive extraction. No empty crate
  is integrated into the live product as a completed feature.

Each handoff reports changed paths, public interfaces, original source/test
mapping, actual local commands/exits, failures, unresolved dependency requests and
next action. The parent checks the edit boundary before integration, reviews the
source-bound candidate and returns local rework to the same owner. Cross-crate
integration tests remain the parent's responsibility. AC-B5 stays open.

## Native run references

Initial workflow: `8d61dcc7-e69e-4ab7-830e-c1a00d025c48`.
Mission: `89592457-0874-4c34-b48f-348ccebbd19e`.
The native child roster and continuation lineage are retained in the mission
and wave recovery. Rework/checkpoint/failed deliveries are not completed
refactors; resume the retained crate owner after preserving its first report.
At first syntax handoff, seven core tests and strict Clippy pass in that owner's
lane; consumer activation and source retirement remain separate integration work.

Continuation workflow: `00ed3ab7-7903-4716-ba96-c64fc714e00f` resumes ten original
owners, including recovery of the terminated Text UI run. The failed initial
Text run and missing required report remain recorded; frozen partial source was
retained rather than replaced with a fresh implementation. Settings continued
through `256cd254-d1b6-4ce1-b8b1-d152c2c5ae43`.
Workflow `6ae8826f-8100-4887-b107-d458aa67d06b` failed validation before any
child launched: keyed resume incorrectly used `runId`. Corrected workflow
`dc647e11-31a8-4307-b424-1e1e39358c3c` used retained workflow/key/latest
selection for Settings widgets and Syntax mode correction. Workspace's next
retained continuation is `49cb7155-e67f-4f21-88c8-e8c8a2381901`.

## Bounded implementation evidence

These are separate owner-local observations, not final feature acceptance or a
workspace pass. Overlapping reruns are not added together.

| Owner | Observed terminal result | Remaining scope |
|---|---|---|
| Syntax | 7 core tests, strict Clippy, 35 resource byte/mode comparisons pass; standalone package integrated | Consumer activation and original source retirement |
| Text UI | 124 tests and strict Clippy pass including exact four-case tool typography/Copy proof; primary still retains the earlier29-file123-case snapshot | Actual Sessions adoption; exact Skill1x/3x private render-work successor remains open |
| Shared UI | 24 tests and strict Clippy pass; actual reply/nonblocking receiver, private captured metadata/getters and held grammar-revision control | Downstream activation, original source retirement and global integration |
| Files UI | 21 tests and strict Clippy pass; actual retained editor consumes typed jobs/poll/wake policy and completion pump | Full surface/editor controls, restore/batch/draft-ack ports; typed API parity prerequisites stay open |
| Terminal UI | 2 input/retained-lifecycle controls and strict Clippy pass | App handle adoption and original composed startup/retirement tests |
| Subagents UI | 17 tests and strict Clippy pass; actual request-factory fixture repair, private constructor and typed placement/close controls | App placement/restoration integration; predecessor failures retained |
| Settings UI | Actual dialog/Fonts/Language/Syntax/preview, 5 tests and strict Clippy pass | Complete original widget assertion/fidelity migration, diagnostics/missing-theme presentation |
| Shell UI | 5 tests and strict Clippy pass; original chrome assertions, toast accessibility/empty-overlay/header allocation | Original mounted composed drag/resize/file-heading geometry cases in App |
| Workspace UI | Neutral recursive Dock registry check passes | Unavailable/future placeholders, actual mounted Dock/navigation, scoped events and tests |
| App UI | Concrete port/lifecycle code check passes | Sole AppView, real host-port consumption, feature binding, persistence/close/startup fixtures |
| Sessions UI | Opaque same-entity observation/typed draft intent, 1 genuine retained integration, 14 content controls and strict Clippy; earlier 7/42/6 scoped suites retained | Actual Text adoption/paired mounted assertions and remaining private state grouping |
| Desktop | 3 adapter tests and strict Clippy pass; real PTY, optional startup owner and paired writers with one deadline | Concrete Files adapter and final AppView/open_app entry activation |

`continuation-preservation.json` records 547 unchanged primary product inputs and
an unchanged raw index before product integration. Initial handoffs,
failed checks, timeout receipts and immutable provider packets are retained in
the recovery wave. App's acknowledged safe boundary received the partial Text,
Terminal, Files and Workspace interfaces in provider packet
`1792253401384771000`; this does not accept incomplete feature implementations.

The initial Syntax comparison found all three core modules normalized-equal
after visibility/include path changes and all 35 resource/license files
byte-equal. The copied 0444 resource permissions came from the peer isolation
mask. The same owner corrected its destination against original baseline modes;
`syntax-mode-correction-verified.json` records zero resource byte/mode differences.
The failed comparison remains retained.

## First primary integration and current continuation

The standalone `minipi-syntax` library is now present in the primary workspace:
41 files exactly match both original successful owner gate input manifests.
The existing Workspace implementation remains until real consumers adopt the
new owner. At this first stage root membership was 10; the subsequent Text
delivery below expands it to 11. The final target remains 17.
No bootstrap-only package was integrated. Its unused workspace dependency alias
is deferred until the first real consumer is integrated.

`integration-primary/syntax/` preserves primary HEAD/branch/index, staged and
unstaged patches, prior root manifest/lock, exact added file hashes/modes and
native locked/offline metadata output. The lock adds only the real local Syntax
package record copied from the resolved lane; all 903 external records remain
unchanged. `verification.json` proves 545 existing product source files unchanged,
41 exact integrated files, unchanged HEAD/raw index and unchanged Desktop default
member. A first admission checker incorrectly prefixed package-relative receipt
keys; it rejected before mutation, was corrected against the actual schema, and
the correction is recorded in `source.json`. No new whole-workspace test pass is
claimed; owner seven-test/Clippy evidence remains byte-bound and scoped.

Two Shared held-reply tests blocked the serial queue: receipts
`1792254058470659000` and `1792255077315231000`. Each retains exact process
identity, targeted test-only SIGTERM and native exit101, separately from later
passes. The root cause was blocking receive on the deterministic GPUI executor;
the actual production await now uses nonblocking receive. Final Shared receipt
`1792257273647707000` has 23 passes; `1792257301563318000` passes strict Clippy.
The interrupted 21-case runs are never full passes.

The coordinator runner now supports a bounded owner-local `--await-receipt`:
actual terminal gate exit is returned; exit75 means pending. This removes the
supervisor-only status relay. Inputs remain frozen until terminal; only genuine
interface/synchronization/hung-job decisions require parent intervention.

Provider packets retained since the initial table include Shared/Syntax→Files
`1792254998385953000`, immutable Shared/Syntax→Settings `1792255150872607000`,
Text→Sessions `1792255378231617000`, Settings→App `1792255565694234000`, final
App/Terminal→Desktop `1792257696565168000`, and Shared/Syntax/Shell→App
`1792257978384309000`. Each copy happened at acknowledged quiescence; incomplete
interfaces remain candidates, not feature acceptance.

Workflow `c2d0c5f2-e5b3-44e0-acdf-b39a010715d6` attempted five retained owners.
Settings alone launched as `8a574b50-ccd2-4c77-b13d-4632367f3e9b`; the other four
failed before launch because source workflow `00ed3ab7-7903-4716-ba96-c64fc714e00f`
was still active and had no durable workflow receipt. The exact error directed
native direct-child-ID resume. Failed step receipts remain unchanged. Completed
process/session-lease records were verified before recovery, and native direct
resumes now identify Shared `53bf5a3d-a810-4829-a33a-8ee28406cc24`, Text
`f984af08-3d08-4b19-b344-4c57a1eaa7b9`, App
`02cd29dd-bbf0-406b-9519-eeec6b92b7b2` and Shell
`d95a0fca-eeae-44dd-aa0d-e4e5794ec790`, with original sessions/cwds retained.
Text must propose an actual retained/rendering boundary preserving
all original mounted invariants without public counters, reverse dependencies,
duplicate test implementations or hidden features. App still owes actual sole
AppView; Settings still owes full localized dialog/pages; Shell still owes parity.
Workspace's placeholder-only follow-up was reviewed and returned to that same
retained owner as `22c284ee-f74a-4640-a037-577c31fd5d54` for actual navigation,
scoped close/cancel controls and late registration. Its current restore API
requires `&mut App`; App's older provider needs a later safe refresh.
Other live UI owners remain exclusive. AC-B5 remains open and task in progress.

The App read-only checkpoint exposed inherited task-history reading as a separate
constraint: metadata previews had not read full mandatory bodies. No further
code was authorized until actual applicable reads. Parent now records explicit
UI-owner scopes in `b5-ui-owner-context-scope.md` and the App-specific
`b5-app-ui-context-scope.md`; task-wide historical JSONL remains unchanged and
no global complete-read claim is made. The owner corrected its 2k reasoning
budget wording: no actual context overflow/provider error was observed.

App's next local candidate fixes the exact publication alias and optional startup
owner, with two tests and strict Clippy9021191597000. Its failed large-error lint
8941932870000 remains. Actual AppView is still undelivered. At acknowledged
read-only boundaries, corrected App was synchronized to Desktop in packet
1792260157576942000, and final Subagents constructor/typed placement callbacks
(17 tests, strict Clippy8613002835000) to App in packet1792260354657797000.
App continues as4bf87656-af21-4241-81e2-52818dfdbc21 after scoped reads.

Settings' actual dialog/Fonts/Language/Syntax/preview candidate executed five
tests (8633492557000), with its prior fixture and immutable-provider lint failures
retained. Full original widget fidelity remains open. At its completed boundary,
final Shared/Syntax was synchronized from immutable packet7978 via packet
1792259190833500000; same owner continues asbee3b150-7c29-427b-b991-107b2a25f5c9.

Text's immutable retained request seam received technical acknowledgement:
`TextDocument` retains genuine source/key identity and forwards the sole existing
renderer. Request equality does not establish downstream cache reuse. Every
original private cache/construction/work assertion remains Text-owned, paired
with genuine mounted invocation/geometry/scroll/Copy assertions in Sessions.
Both halves must execute before original retirement; no public counters or
hidden features are permitted. Sessions' separate retained_sessions integration
receipt8871119092000 now proves one executed case, preserving the old zero-match
receipt; its content controls8922702369000 executed14.

Sessions' predecessor c869 terminal acceptance failed to parse its report
(unexpected trailing content after JSON, position2391/line55). That rejection
does not replace the separate native test results. Failed report/receipt retained;
same owner resumed as4c276d4a-201d-48fb-b7ab-ae02fe261c13 to complete scoped reads,
the actual Text consumer and an honest valid report. Files061 handoff remained
REWORK: real retained editor/change subscription with20 navigator tests, no
whole-surface closure. Its completed boundary received final Shared/Syntax via
packet1792260796573472000; same owner resumes as61da231b-a8a2-4ccd-abeb-1b2ad25162dc
for the real policy/effect/receipt/surface/language/editor-controls delivery.

Desktop's corrected startup/paired-writer adapters now have three executed tests
0536412565000 and strict Clippy0473412579000, both source-stable. Entry remains
the original Workspace launcher until actual AppView/open_app arrives. Files
and Desktop are reconciling the genuine command/effect/poll/wake and opaque
draft-capture contract; canonical FileResource, correlated IO and original
DraftStore policy remain delegated in Desktop. The UI completion pump must run
for retained inactive resources, preserve per-outcome rope comparison and
resolved-identity deduplication, and expose usable receipt operations without
copying a persisted draft schema or doing disk IO on the UI thread.

Workspace22c delivered partial navigation and live-layout registration with two
strict Clippy passes, but still recreates placeholders and lacks full scoped
close/cancel/navigation parity. Same owner continues asea218168-5168-4d58-827d-11f9d5c72052;
no completed feature or original-source retirement is claimed. Common UI source
reads are now explicitly per affected module/test group rather than a 55k-line
whole-package up-front condition; complete normative reads and honest range
coverage remain required, with expansion along changed call/data/lifetime paths.

Sessions identified an explicit lib-filter run with zero matches. That original
native exit0 is no runtime coverage. The coordinator now accepts an owned-package
`--test-target` validated against Cargo metadata and refuses explicit selections
with no proven executed cases (wrapper96/nativeExit0). Parser controls include
real original 7/122/23-case native receipts. This enables the original public
retained-session lifetime test to run as an integration target without exposing
mutable resources or dependency test features.

## Second primary integration: Text

`minipi-text-ui` is now a substantive primary member: 29 files exactly match
the final owner 123-test0596402474000 and strict-Clippy0562103538000 input
manifests, including original renderer/cache/selection code and the immutable
TextDocument request. All delivered file modes are0644. The root adds only that
member and its genuine local lock record; an unused workspace dependency alias
is deferred until a real primary consumer integrates.

`integration-primary/text/` retains HEAD/branch/raw index, staged/unstaged binary
patches, root manifests before edits, exact copied source bytes/modes, and native
locked/offline metadata exit0. Two lease-busy foreground attempts returned75
without launching Cargo; a detached coordinator then waited on the same global
lease and produced the terminal receipt. Verification proves11 members with
Desktop still sole default,903 unchanged external lock records,545 unchanged
existing product files,41 unchanged integrated Syntax files, and the original
HEAD/branch/index. This is metadata plus source-bound owner evidence, not a new
primary workspace test pass. The former Workspace/Sessions renderer sources
remain until actual consumer/paired controls pass. AC-B5 remains open.

Sessions received this Text source at its completed boundary in packet
1792261579007031000 and continues asc8a10b54-ea0f-4d3e-86fb-322f0bc16b9a.
It identified the exact rich-tool typography gap: generic layout controls do
not prove TOOL_TEXT12/secondary colors through the new production request.
Original14/12px and color assertions remain; same Text owner continues
as2e7e112c-1a32-4449-a86b-70959ee24c7b for the exact provider-private successor.

Final Shared24/getters, Shell5/translated dismiss and Settings5/private hydration
APIs were synchronized to completed App in packet1792262366017888000. App now
continues as1ff44845-791e-4640-b967-da642862359b after remaining applicable body
reads. Settings continues as10a2baff-540b-4533-87fe-0ea01c70c0aa for full original
widget fidelity. These are the same retained package owners, not parallel writers.

Files61da's report rejection for missing command evidence is retained separately
from product behavior. Same owner continues as0bc970c5-1254-4732-a59e-c622897d0276.
Its first compiled client boundary1792261794037393000 was corrected after parent
read the original `snapshot_draft`: clean unowned resources return `Ok(None)`
without materialization, so capture must return an optional opaque receipt.
Corrected check1792262301768795000 passes. At both acknowledged frozen boundaries,
the whole compiled candidate was synchronized to Desktop in packet
1792262518077223000; both owners then resumed actual UI/adapter implementation.
Batch restoration/preflight/release and complete FilesSurface remain open.

## Current receiver proof and retained continuations

Text's exact `production_request_tool_text_paints_secondary_to_prose_and_copies_source`
successor executes the original14/12px and primary/secondary color predicates
across400/1200 Light/Dark, using actual TextDocument drawing and full-source
selection Copy. Focused2343532164000 passes1; full2376384015000 passes124;
strict2453824789000 passes. Parent read the actual test body. The one-file
private fixture addition leaves production API/source unchanged; original
primary123 receipts remain their own sealed scope. Text124 and refined Settings5
were captured into completed App in immutable packet1792263319136125000.

Sessions' second exact gap remains: generic chunk bounds do not replace the
original Skill1x/3x sources,20 wheels and private block_render_visits<2x predicate.
Its mounted visible-chunk/source counterpart2311168456000 and strict2735660875000
are genuine but establish a separate half. Same Text owner now continues
ase031af98-2c95-4ddd-8d8b-af496ccdc474 for that private successor; originals stay.

Files' actual retained pump check2570950180000,21-test2601178253000 and
strict2664101843000 pass. Current consumer source was captured into completed App
in packet1792263357310798000. Desktop's genuine initial Files policy/draft
adapter passes strict2694185251000; failed2602656562000 remains separate. Missing
actual restore/draft acknowledgment/batch ports and durable close fencing are
explicitly unfinished; same Files owner continues asb27e5f19-181b-49bb-b41a-4db9c740f1d8
to publish that concrete additive contract to held Desktop before surface polish.

Settings' refined five-test2653374486000/strict2694705522000 passes are separate
from compile failure2462144569000 and source-stability rejection2579998735000
(no gate executed; mutation cause unproven). At its completed boundary, final
Shared24/Syntax from immutable2366 was copied via packet1792263357310924000.
Same owner continues as91376ade-c519-47b1-a468-bc4cd40a4a62.

App's1ff continuation completed additional normative bodies but no source or
gates; its actual AppView remains undelivered. Same owner continues
asc11965a6-c929-40f9-9989-ff55c7f05e3c. Workspaceea's read-only report was rejected
for missing command evidence; no product failure or closure follows. After
reading that report and observing process settlement, same owner continues
asbe5970c0-0e37-4ca5-aace-0c9faf1c3c46. All are native retained sessions; rejected
steers of already-completed Text/Files were followed by status/report review and
supported resume, never a second writer or execution-mode fallback.

At Sessions' explicit no-edit/no-gate boundary after retained_commands3388369103000
(7 passes, including exact file-link path/line12/column3), immutable Text124 was
copied from3319 via packet1792263586056592000. Parent's `text124-proof.json` in
that packet verifies all29 frozen hashes against BOTH full124 and strict input
maps,0644 frozen modes, and exactly one private-test file delta from primary123.
Sessions may adapt only the corresponding paired typography observation after
reading the actual fixture; Skill private-work assertions remain pending.

Files' additive restore design is a reviewed proposal, not yet compiled feature
acceptance: explicitly inject the same Desktop-factory-owned delivery registry
into factory/load adapters. It retains original FileDraft values and returns
metadata plus unique per-load/per-item claim tickets, not revision-only keys.
Claims apply once to the same canonical policy after resource/admission checks;
stale/skipped/cancelled/dropped items release retained payload. No downcasts,
serialized schema copies, global registry or UI disk IO. Desktop stays at the
acknowledged copy boundary until the producer publishes concrete compiled ports.

Workspace's current supervisor request was narrowed to one bounded read-only
preflight: remaining common index/quality/UI guidelines and Dock snapshot
contract. Supplied reasoning budget is not measured context capacity; no model
or execution configuration was changed. The following cohesive implementation
move is existing placeholder identity/focus retention, before broader navigation.

## Further parent source review before integration

Parent read all seven Shell files through EOF. Its local five-test/strict
candidate remains preserved, but public mutable ShellView runtime fields and
the exported notice vector bypass precise feature ownership. Same owner now
continues as56887087-2583-4490-a96c-19b489960df7 for typed host hydration/notice
operations and private retained state. Parent read all seven Terminal files too;
the extracted public `unstarted` widened original pub(super) visibility. Same
Terminal owner continues as57ab2fe8-07fb-4e1e-a5fe-cc34139af077 for the bounded
production-facade/format qualification with original assertions retained.
Neither package was added as an empty/unfinished primary member.

Files' first additive ticket restore port compiles at3645946847000. Parent read
the actual155-line client and restore body and preserved all11 exact gate-input
files in `reviews/files-restore-1792263645946847000/`. That stage is REWORK:
factory-local u64 delivery IDs cannot distinguish two factories with identical
workspace/file/revision metadata. Producer is adding opaque comparable origin
scope before native sync. Desktop confirmed actual factory construction has
service/DraftStore and can inject shared Arc delivery storage; it remains at the
acknowledged no-edit/no-gate copy boundary. Cross-origin rejection must leave
the target registry untouched; dropping a foreign ticket releases only its own
payload. Capture acknowledgment/batch/full surface remain separate obligations.

App'sc119 revival completed UI-guideline and saved-opening bodies without code;
same owner now continues as2abb2e2a-9ccb-40fd-aa24-81921082669d for the finite
remaining workspace-switch/Dock/Pi-RPC/settings contract group. Workspace'sbe597
preflight completed common index/quality/UI and Dock snapshot bodies. Same owner
continues as11dd15a7-1ed5-4166-8f55-a050ecc001e0 for remaining plan/lifecycle
bodies then the single placeholder-identity source/test group. Read checkpoints
remain accurately scoped and do not establish actual AppView or Dock completion.

## Qualified follow-up integration

Primary now has13 members after actual Shell7 and Terminal7 delivery. Their
original source is retained until composed receivers are ready. Parent receipts
`integration-primary/shell/verification.json` and
`integration-primary/terminal/verification.json` prove metadata exit0, Desktop
sole default,903 complete external lock records unchanged,545 existing product
files/full modes unchanged, exact previously integrated files and original
HEAD/branch/raw index. Local owner qualification is Shell5/strict on4130/4143
and Terminal2/strict on4238/4483; composed/native acceptance is still open.

Final private Shell facade was sent to completed App4624167765000. Corrected
Files origin/captureAck/batch22-test/strict/check source was sent to held Desktop
5358736487000 and completed App5358781356000. Final private Terminal source
followed at those same safe boundaries in5395814554000/5395855183000.
Desktop's genuine restore4612 passes6, while strict4660 failed on the producer's
deprecated allocator call; that failure remains. Native capture ACK and durable
retirement are ongoing. UI batch duplicate-membership repair23/strict5432/5454
does not yet cover complete GPUI batch/editor/surface behavior.

Text's owned Skill fixture125 was sealed in `reviews/text125-owned-fixture`;
the original external-fixture review remains intact. A third exact assertion gap
was then found by test names: unchanged count alone hid missing private
root-width/actual-prose-frame equality. Same ownerbd4149a3 added that exact
five-width production-request successor. Final1265192579169000 and strict
5258810477000 share all30 input hashes including the original-byte/0644 fixture.
Parent read actual render/test bodies, verified the three-file delta from
primary123 and synchronized held Sessions in packet1792265564644921000.
Production API/source is unchanged. Sessionsc8 was released to the paired Skill
and canonical ReadingColumn mounted controls; originals stay until exact mapping.

App6c312 completed actual initialization/field-definition reads, with remaining
provider constructors and original lifecycle bodies explicit. Settings32e6892b
continues the actual fixed-footer wheel/geometry group after its complete live
normative reads. Workspace7b8c9328 continues exact target-only live replacement,
late user placement/focus and invalid reconstruction rollback after its genuine
first repeated-future-entity control. Files remains the same exclusive owner;
no headless producer edits, new writers, model changes or global completion claim.

Parent independently parsed Text126's native names: Markdown87 plus retained_text2
is89 combined, not89+2. The other original controls total122 canonical cases;
document identity, Skill work and two layout fixtures add4. Exact native names
and paired body-review receipt are stored in5564/receiver-review.json. All142
current Sessions input files/modes were preserved in
`reviews/sessions-before-text-retirement-1792265773886426000` before the precise
24-file mapped lane-only retirement ACK. Actual mounted root5656 and Skill5773
each pass1; post-retirement mounted/filelink/Copy/scroller/strict gates remain due.

Files23 exact-set source was copied to held Desktop5785172844000 and completed
App5785215509000. Same Files ownercae052 continues actual batch GPUI guards and
existing-editor restore. Desktop's fourteen-file six-test5646/strict5571 candidate
was sealed for parent review. Actual source review found broader-than-original
save cleanup admission lacking captured save-generation/edit-revision checks,
and an automatic-retirement branch opening a close decision. The same Desktop
owner was given REWORK with exact original449–473 body references, plus real
edit-during-save/retirement and cancellation/repeat controls. Passed six cases do
not settle these source findings. App014b continues full background/persistence
bodies; Settings8d938 adds the requested typed closing fence and original guard
controls; Workspacedce8 completes late registration before precise private
Navigator hydration. Current original Workspace app/ui exports and headless
dependencies remain an explicit retirement obligation, not final graph acceptance.

App014b completed actual live background685/persistence926 bodies, including the
background coalescing test; it made no source edits or Cargo claims. Parent read
the report plus current App ports/startup and Desktop startup/persistence adapter
bodies. The next concrete boundary gaps are readable validated startup metadata,
ordinary preference/font/syntax/navigation/workspace snapshot writes and actual
activated-layout eligibility/recovery. Generic associated Snapshot/M alone does
not implement those operations. Same App owner now continues asd6014b53 through
the complete remaining close/layout source group before defining precise UI-owned
nonserialized ports. Desktop retains canonical stores/generations/paired writers;
no headless schema copy or inferred activation is authorized. Sessions was asked
to reuse sufficient immutable observations for saved prompt/selection/history
capture after its current renderer retirement. Both related owners received the
concrete request without interrupting their active Files/retirement work. No
pending supervisor request existed at this continuation's entry; B5 stays open.
