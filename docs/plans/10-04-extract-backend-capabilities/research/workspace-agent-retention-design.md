# Workspace selection with backend-owned agents

## 1. Scope and source basis

The user requires ordinary workspace selection to leave running agents intact.
Backend owns execution for every retained workspace throughout the desktop
application lifetime. The user approved implementation on 2026-10-12 and added
the workspace loading requirement. The component source boundaries are recorded
in [the implementation scope](./workspace-retention-implementation.md). Approval
does not establish acceptance or change task checkboxes.

The user's later lifetime instruction also applies to retained workspace slots:
once a Session runtime starts, keep it alive until explicit user closure.
Main-turn completion, provider error and quiet time are not automatic disposal
triggers. This supersedes the earlier settled-idle cleanup policy below; the
current implementation boundary is recorded in
[the Session lifetime requirement](./subagent-parent-idle-liveness.md).

The appended interaction requirement moves session teardown confirmations into
the existing dialog component and removes the confirmation strip between the
workspace header and dock. Ordinary selection keeps tasks alive directly; it
does not ask the user to choose keepalive or approve a workspace switch.

The current source still stops outgoing sessions and creates a new legacy
controller during selection. Relevant entry points are:

- `crates/minipi-ui/src/ui/workspace/switch.rs:355`: session preparation;
  `:613`: commitment; `:691`: release progress; `:743`: surface/controller
  removal; `:797`: new `SessionController<RuntimeSupervisor>`.
- `crates/minipi-ui/src/ui/shell/persistence.rs:274` and `:357`: startup creates
  both a backend host and a legacy runtime-owning controller.
- `crates/minipi-backend/src/app/backend_host.rs:109` and `:267`: one workspace,
  worker, file adapter and independently opened registry per composed host.
  The worker already pumps without GPUI frames. `:492` owns bounded shutdown.
- `crates/minipi-ui/src/ui/sessions/controller/typed_client.rs:1`: the accepted
  typed client observes state and discovery; it does not own production session
  commands or reduce their snapshots into the production panels.
- `crates/minipi-ui/src/ui/shell/close.rs:232`: native shutdown currently
  enumerates only the selected controller's open identities.
- `crates/minipi-ui/src/ui/shell/layout.rs:169`: center renders the header,
  background input notice, then `render_session_close_decision` at `:173`,
  followed by dock content at `:177` and `:225`.
- `crates/minipi-ui/src/ui/shell/notices.rs:334`: the confirmation strip chooses
  a session from switch, shutdown or product-close state; Stop and Close/Cancel
  call `decide_session_close` at `:389` and `:401`. `:194` renders a separate
  Retry/Cancel decision for pending project removal in the toast stack.
- `crates/minipi-ui/src/ui/workspace/navigator.rs:645`: existing project-removal
  alert dialog uses `open_alert_dialog`, confirmation buttons and a weak owner
  callback. `crates/minipi-ui/src/ui/sessions/panel/markdown.rs:254` demonstrates
  `open_dialog` with a custom footer; `:276` closes it programmatically.
- `crates/minipi-pi/src/history/index.rs:12` and `:85`: default history roots
  derive from the project path and discovery filters by header cwd. Workspace
  partitions of the same project can therefore discover the same saved session.
  `crates/minipi-backend/src/backend/session.rs:139` deduplicates only inside
  one worker; `crates/minipi-pi/src/process/supervisor.rs:439` validates the
  header identity but provides no cross-host saved-file ownership guard.

The recent `open_retained`/`open_session_panel` and `multi_stream.rs` work retains
multiple panels inside one workspace. Cross-workspace retention requires a
separate execution owner. Historical exact-release and single-slot host PASS
records remain valid for their recorded inputs; they do not accept this design.

Application exit still stops local agents through explicit bounded shutdown.
A daemon surviving application exit, remote retention, new network transports,
automatic command replay and a new background-task dashboard are outside scope.

## 2. Proposed interfaces and ownership

Introduce an application-lifetime `LocalBackendOwner` in `minipi-backend::app`.
The desktop composition root holds it strongly until explicit application
shutdown. UI views receive scoped `BackendHandle` values; dropping a view,
controller projection or handle cannot dispose the owner.

The owner retains workspace execution slots keyed by the full `WorkspaceKey`,
including `BackendId`. Each slot owns one scoped `LocalBackendHost`, service
epoch and worker. Returning to a retained workspace resolves the existing slot.
Selecting `None` unmounts the foreground view and keeps all existing slots alive.

The following is a proposed composition interface, not an existing export or a
frozen source signature. Freeze the token/result types in the first source lease.

```rust
// Desktop composition only; session/file features still consume BackendHandle.
pub fn acquire_workspace(
    &mut self, workspace: WorkspaceKey,
) -> Result<WorkspaceAcquireToken, BackendError>;
pub fn poll_workspace(
    &mut self, token: &WorkspaceAcquireToken,
) -> WorkspaceAcquirePoll;
pub fn workspace_handle(
    &self, workspace: &WorkspaceKey,
) -> Result<BackendHandle, BackendError>;
```

`WorkspaceAcquirePoll` distinguishes pending composition, a ready scoped binding
and a retained error. A ready binding contains the original workspace, actual
`ServiceId` and `BackendHandle`. Tokens have checked, nonwrapping identity and
remain distinct from the UI's selection revision. Acquisition performs no
session release, runtime stop, prompt replay or process startup. Composition and
root validation run off GPUI. Repeated acquisition shares an in-flight slot.

Session commands, queries, atomic bootstrap, request outcomes, extension replies
and release keep their existing `minipi-api` contracts. Explicit workspace
teardown uses the existing prepare/approve/validate/commit/progress protocol on
that slot's handle. The owner retains the slot until exact release and physical
worker retirement/join complete. Shutdown needs nonblocking begin/poll adapters
around those owners; blocking `LocalBackendHost::shutdown` cannot run on GPUI.

The application owner also retains the adopted split generation, stable backend
identity, raw session-root override and captured `RuntimeDependencies` policy.
Opening another workspace reuses these inputs without migrating metadata again.
`None` override derives a root per workspace; `Some(path)` keeps the captured
path. No workspace falls back to the process cwd.

Simply storing today's independently composed hosts in a map would duplicate
mutable registry snapshots and writers. Extract one application-owned registry
authority and serialized backend-state writer; scoped hosts use that shared
authority through the existing registry interface. Registry revision validation
still fences root changes and project removal. The client keeps one
`ClientPreferenceCoordinator` for the adopted client document. Workspace layouts
merge by key through the accepted snapshot persistence seam. Neither document
gets one competing whole-document writer per slot.

The application owner also supplies an execution-reservation authority shared
by all slots. Distinct WorkspaceKeys may resolve to the same project/history
root, especially with a shared session-root override. A canonical saved JSONL
path is exclusive while any slot owns startup, a live runtime, stop or undrained
cleanup for that file. The reservation records BackendId, canonical root/path,
header SessionId and owning workspace/service/lease; header identity changes
invalidate admission and cannot create a second reservation for the same path.
Unsaved session startup reserves canonical session-root plus SessionId and binds
the eventual saved path before making it available to another runtime owner.

Read-only discovery/history in another workspace remains permitted. Any actual
startup or mutation requiring a Pi child must first claim this shared authority,
including incidental rename/settings startup. A competing owner returns scoped
Busy with the owning workspace identified and issues no start or send. This
revision does not alias two WorkspaceKeys onto one command target. Selection and
subscription loss never release the reservation. Natural exit or explicit stop
releases it only after actual process/I/O cleanup; failure retains ownership.
Path canonicalization errors refuse startup rather than bypass exclusivity.

| State | Owner |
| --- | --- |
| Runtime processes, start/poll/stop, leases, receipts, transcript and confirmed settings | Backend workspace slot |
| Registry, execution reservations, adopted generation, backend identity and backend-state writes | Application backend owner |
| Dock/entities, editor/composer drafts, undo/selection/scroll and disclosures | Client workspace view-state registry |
| Selected workspace, appearance, locale and layout writes | Client, using one persistence coordinator |

The client view-state registry keeps visited workspaces' file/editor and session
view state during this change. A hidden editor retains unsaved content and undo
state; file writes already requested by the user continue against their captured
workspace/file identity. UI retention provides presentation continuity. Backend
retention alone provides execution continuity, including when all UI observation
for a workspace is dropped.

## 3. Lifecycle and selection contracts

### Ordinary selection

Selection is direct even when the outgoing workspace has active sessions.
Keepalive follows backend ownership automatically; there is no preference,
per-session checkbox or switch confirmation. Selecting an empty target does not
start Pi. Existing target acquisition and persistence errors still surface under
their owning error policy.

1. Validate the target against the current registry and acquire its scoped slot.
   Until it is ready, retain the outgoing selected view and all its agents.
2. Capture outgoing client layout, drafts and reading state without preparing
   sessions or entering file close batches. Keep dirty editors in client state.
3. Build or restore the target view using a scoped handle and atomic
   snapshot/subscription. Revalidate the latest selection intent before publish.
4. Publish the foreground selection and persist its backend-scoped reference
   through the activated client writer. Retain an unsaved selection intent and
   report a write failure under the existing preference recovery policy.
5. Detach foreground subscriptions as needed. Backend workers for both
   workspaces continue to pump, even without GPUI frames or subscribed panels.

Same-target selection is a no-op. Rapid A → B → A cannot publish an obsolete B
mount or an old A catalog result. Cancelling an uncommitted selection discards
only foreground intent; it cannot cancel an admitted prompt or stop either
workspace. Successfully acquired slots remain owned until explicit teardown.

Ordinary selection must issue none of `PrepareWorkspaceRelease`,
`CommitWorkspaceRelease`, `ReleaseSession`, `StopWork`, host `commit_rebind`,
legacy `commit_workspace_switch` or file `commit_close_batch`. It must not set
the preparation barriers that reject prompt/settings/extension traffic or
invalidate opening and editor observations. The screenshot's Stop and Close
decision remains applicable to an explicit session close, not workspace selection.

### Hidden work and return

A running, starting, streaming or waiting-for-extension agent remains owned and
continues receiving output. The same retained slot keeps its `ServiceId`, runtime
lease, pending original requests, opening incarnation and current observations.
Natural exit may change runtime state while hidden and remains represented
honestly. Settling a turn or becoming quiet does not detach a healthy runtime,
whether foreground or hidden. The runtime stays owned until explicit user
closure; ordinary selection does not authorize stop, abort or disposal.

Hidden extension requests retain backend identity/version/deadline. Returning
shows the current request or its real expiry/error; selection does not answer,
cancel or renew it. Hidden editor observations keep their backend version. The
client applies them under the same dirty-draft and considered-identity policy as
foreground observations. Accepted clear-queue text is restored at most once per
original operation/lease when its client becomes available.

On return, reuse retained client entities and bootstrap a current backend
snapshot. Subscription loss/overflow requires resync and never command replay.
Validate full workspace identity, service epoch and cursor before applying
updates. In-flight request ownership remains independent of subscriptions.
Late hidden-workspace updates may refresh its retained state but cannot move
foreground focus, replace another workspace's composer or resurrect closed tabs.

### Workspace loading

Render the existing loading component in a workspace-sized placeholder within
the center/dock content region while initial content is incomplete. Keep the
workspace header and navigation available. The placeholder applies at startup,
first workspace acquisition/restoration and initial loading of newly opened
sessions. It does not add a persisted Dock panel or change the saved layout.

Readiness includes target acquisition/mount, initial catalog discovery, pending
saved-tab resolution and initial history/opening work for every opened/restored
session in that workspace. Discoverable sessions that have not been opened are
not hydration obligations. Track identities and the selection/restore revision;
a completion for hidden or superseded A cannot clear B's loading state. Missing
saved sessions and failed catalog/history/root loads settle into their existing
error/unavailable representation, with available recovery controls. They do not
leave a permanent spinner or silently become an empty success.

An empty workspace becomes ready when acquisition and its catalog resolve.
A retained ready workspace restores immediately. A hidden workspace whose
initial loads remain pending shows the placeholder on return until they settle.
Running/starting task activity, stream chunks, queued prompts and pending
extension input are independent of initial loading; backend output keeps flowing
while the placeholder is visible. Reuse scoped opening/catalog state and one
readiness owner rather than inferring readiness from a frame, timeout, the
selected session alone or the absence of visible panels.

### Explicit close and shutdown

| Action | Required behavior |
| --- | --- |
| Select another workspace or clear selection | Directly change foreground state and retain every agent, without confirmation |
| Close a session tab with active work | Show the existing dialog with Stop and Close/Cancel; release only that exact session after approval |
| Remove a workspace/project | Reuse the existing removal alert, collect affected owners and decisions through dialogs, validate and explicitly release only affected slots before registry removal |
| Quit the application | Include all retained slots and hidden dirty editors; use dialogs for session stop decisions, flush client state and perform bounded exact teardown |

An explicit workspace close, if exposed later, uses the removal teardown policy.
No new close-workspace command or background-stop UI is required by this revision.
Cancellation before teardown preserves retained owners. Failed teardown retains
the affected slot and original progress/error; it cannot erase backend ownership,
release an unrelated workspace or claim rollback of completed effects.

Application shutdown closes owner admission first at commitment, then settles
all retained workspaces and physical workers under one absolute finalization
deadline. Per-stop deadlines keep the existing bound and use the remaining total
budget; iterating workspaces cannot renew the total. Concurrent cleanup is
permitted but original completions and joins remain owned. Partial failure names
the workspace and resource. Registry removal and slot reuse require exact release
and join; a timed-out/failed/retiring slot is never reused as a healthy binding.

Slot admission is bounded. Capacity pressure rejects new acquisition with Busy
and keeps existing work intact. It never evicts running, starting, waiting,
in-flight or failed-retirement owners to make room. Exact capacity is a technical
configuration to freeze with the implementation; changing retention policy is a
separate product decision. Unvisited workspaces do not eagerly start Pi.

### Dialog routing and dismissal

Use the application's existing GPUI Kit dialog/alert-dialog surface, theme,
localization and focus handling. Remove `render_session_close_decision` from the
center layout and retire its inline renderer after all explicit close owners
route to dialogs. Any remaining project-removal Retry/Cancel decision also uses
a dialog; error toasts remain error reporting. The separate background-session
input notice is not a teardown confirmation. File save/conflict decisions retain
their existing feature-owned contract.

A session-close alert names the workspace and session, explains that its task
will stop, and offers the existing Stop and Close/Cancel actions. Keep current
localized action text and typed translation arguments; add workspace context
through the i18n contract. Explicit project removal retains its existing removal
confirmation and subsequent staged owner decisions. Reuse the current sequential
decision coordinator with one teardown decision dialog active at a time.
Re-rendering pending state must not stack duplicate dialogs.

The dialog is a view of the owning close preparation. Capture the full
WorkspaceKey, ServiceId, session/resource incarnation, optional exact RuntimeLease
and preparation/decision token. Use a weak UI owner and resolve the captured
workspace handle, including for hidden workspaces. A callback must never look up
the session through whichever workspace happens to be selected later. Before
admitting effects, revalidate the original preparation and runtime/resource
identity through the existing teardown authority. A changed or vanished target
invalidates that decision and refreshes current state without stopping a
replacement. Tokens and any private decision revision use checked identities.
Freeze the concrete adapter and token fields in the implementation lease; these
are required relationships, not new public Backend API signatures.

Cancellation is reversible while preparation is still cancellable. Cancel and
Escape cancel only the original close/removal/shutdown intent, release its
preparation barriers and retain sessions, drafts and selection. Match the existing
alert's dismissal policy: backdrop clicks do not dismiss it and no X is shown by
default. If a reusable regular dialog exposes an X or backdrop dismissal, route
that dismissal through the same cancellation action. Restore focus to the
original live owner only if it still belongs to the foreground workspace.

Confirmation submits the captured operation once and consumes the pending UI
decision only after actual admission. Refusal keeps the dialog with a scoped
error or refreshes an invalid preparation. An admitted teardown follows existing
pending progress and exact release/worker-join rules; closing the dialog does not
mark the session released. Repeated clicks and stale callbacks cannot replay
stop or close effects. Once committed, dismissal cannot claim cancellation or
rollback, and partial failure remains retained by the affected owner.

The installed `gpui-kit`, `gpui-component` and `gpui-base` versions are 0.7.0.
Their concrete dismissal behavior matters to this adapter:

- `Dialog`/`AlertDialog` `on_ok` and `on_cancel` return a boolean; `false` keeps
  the dialog open. `on_close` runs after both accepted OK and accepted Cancel,
  so it must not unconditionally cancel a preparation after successful approval.
- Escape dispatches Cancel; a regular dialog's X and closable backdrop also use
  Cancel. Alert dialogs disable backdrop dismissal and hide X by default.
- `window.close_dialog`, `close_all_dialogs` and deferred programmatic closure
  remove Root dialog state without calling these callbacks. Any app-controlled
  removal/replacement of an unapproved teardown dialog must explicitly cancel
  its original owner before removing the surface. After approval, retain the
  admitted operation independently of the surface. Custom footer actions must
  use the same owner adapter rather than treating surface removal as a decision.

Installed source anchors: `gpui-component-0.7.0/src/dialog/dialog.rs:405`, `:416`,
`:427`; `dialog/alert_dialog.rs:79`, `:244`, `:265`, `:276`, `:287`;
`src/root.rs:267`, `:275`, `:283`, `:311`; and
`gpui-base-0.7.0/src/dialog.rs:571`, `:586`, `:627` under
`/Users/texas/.cargo/registry/src/index.crates.io-1949cf8c6b5b557f/`.
No dependency upgrade or registry source patch is needed by this design.

## 4. Validation and error matrix

| Condition | Result |
| --- | --- |
| Foreign backend/workspace or changed root revision | Reject acquisition/publication; outgoing work continues |
| Another slot owns the same saved JSONL or unsaved startup identity | Scoped Busy before process startup/send; retain the existing owner |
| Target unavailable, composition fails or slot limit reached | Report original error; retain outgoing selected view and agents |
| Old target completes after a newer selection | Keep its acquired slot, ignore obsolete foreground publication |
| Snapshot bootstrap Busy or subscription overflow | Retain resync intent; obtain a fresh atomic pair without mutation replay |
| Closed subscription | End observation only; backend execution continues |
| Client layout/draft capture fails before mount | Keep outgoing client resources; backend pumping continues |
| Activated client write fails after selection | Preserve pending intent and report unsaved state; no agent stop |
| Hidden file save returns | Route by full file/workspace identity and edit revision; do not mutate the foreground editor |
| Agent exits naturally while hidden | Retain actual exit/failure/transcript; no automatic restart on return |
| Hidden extension expires | Show retained expiry; reject stale versioned reply |
| Cancel/Escape on an uncommitted teardown dialog | Cancel only its captured preparation; preserve tasks, drafts and foreground selection |
| Dialog callback targets a changed workspace/service/session generation | Invalidate or refresh that decision; issue no stop against a replacement |
| Stop/close admission refuses | Retain the decision/error; do not hide it as successful release |
| Duplicate confirmation or programmatic dialog removal | Admit effects once; explicitly cancel an unapproved owner or retain an already admitted operation |
| Explicit release times out or physical join fails | Retain exact failure and owner; no false release or slot replacement |
| Shutdown requested with hidden active agents | Include them in decisions and teardown under the shared deadline |

## 5. Design decision and examples

Keep one application backend owner with scoped workspace workers. It reuses the
accepted worker/request/release seams and isolates runtime scope. A single new
multi-workspace `LocalBackendWorker` would instead require rewriting scope
validation, request ownership and file routing together. Keeping legacy
runtime-owning controllers alive in a UI map leaves execution dependent on GPUI
pumping. Neither alternative offers the same bounded migration path.

Good: A's prompt streams while B is selected. Backend A receives the remainder
without a panel or UI frame. Returning to A shows the same session and exact text
without a new process, replayed prompt or fabricated receipt.

Base: select an empty B, then clear selection. Existing slots keep their state;
opening B never starts a Pi child merely to render its catalog.

Bad: suppress the banner but still call session preparation, host replacement or
controller destruction. This can stop work or invalidate its pending authority.

## 6. Required acceptance

The following new cases extend AC-B2/AC-B3; none is currently marked passed.

| ID | Required observation |
| --- | --- |
| AC-B2-K1 | Public Backend/Host fixture switches A → B while A streams. Remove A observation and drive no GPUI frames. Real backend intake settles the original operation with complete text, unchanged lease and zero selection-triggered stop/abort/start/release calls. |
| AC-B2-K2 | Starting, deferred-first-prompt, settings/history, queue-control and waiting-extension operations in hidden A retain their real original completion/version/deadline. They settle once; expired/refused work is never replayed. |
| AC-B2-K3 | Returning to A keeps service/session identity while its runtime is live; bootstrap after forced overflow matches direct query. Healthy started runtimes survive settlement and long quiet periods, including hidden notifier/supervisor work. Natural exit is represented honestly without restart. |
| AC-B3-K1 | Rust/GPUI TestPlatform exercises actual workspace navigation and None selection with active work. Selection is direct, issues no confirmation/Stop and Close decision, and shows target panels while A continues. |
| AC-B3-K2 | Actual A → B → A and superseded asynchronous target/catalog completions cannot corrupt selection. Dirty file text, undo, composer draft and reading anchors survive; late callbacks do not affect B. |
| AC-B3-K3 | Target/root/capacity/capture/persistence failures preserve the owning workspace, original requests and client error policy. Multiple workspace snapshots and preferences coexist in the single client writer. |
| AC-B3-K4 | Explicit session close and project removal affect only captured owners. Application shutdown includes hidden active sessions and dirty files, retains cancel/partial-failure behavior and one deadline, and physically joins retained workers. |
| AC-B3-K5 | Two workspace registry mutations cannot lose one another's records. Same-project partitions/shared session-root aliases cannot start two agents for one saved JSONL; competing startup returns Busy without effects and undrained/failed stop keeps the reservation. Slot reuse preserves root policy and stable BackendId, while genuine retirement/reopen allocates a new service epoch. Headless dependency checks exclude GPUI. |
| AC-B3-K6 | Actual Root/TestPlatform opens the existing dialog when closing an active session; no confirmation strip is rendered between header and dock. Painted Stop and Close admits the captured teardown once; Cancel and Escape preserve the task, draft and tab. Backdrop follows the alert policy and focus returns only to a valid foreground owner. Refused admission remains visible; accepted pending work is not labeled Released. Idle close keeps its existing decision-free behavior. |
| AC-B3-K7 | Scoped dialogs cover project removal and application shutdown with hidden active sessions. Replace/change the captured service, runtime, session or preparation before clicking and prove no replacement stop. Repeated confirm, render and programmatic dismissal do not duplicate dialogs/effects or leave an unapproved preparation blocking commands. on_close after OK does not cancel admitted work. Cancel aborts only the pending explicit teardown; committed failures retain original progress and the shared shutdown deadline. |
| AC-B3-K8 | Actual workspace content shows a loading placeholder during delayed catalog/restore/history work. With two restored sessions, finishing one does not reveal the dock; finishing both does. Empty and failed/missing-session cases settle correctly, navigation remains usable, and late A completions cannot clear B's placeholder. Ready retained workspaces and task streaming stay visible without a new loading cycle. The placeholder never enters persisted dock snapshots. |

Use controlled adapters and actual issued requests/receipts at the production
interface. Fake adapter send/stop ledgers establish the absence of lifecycle
effects; counters cannot replace returned text and exact identity assertions.
TestPlatform establishes desktop routing. Native OS interaction and real provider
execution remain separately unverified until exercised with their own authority.

## 7. Selection sequence and rollout

Wrong: prepare outgoing sessions → ask Stop and Close → commit release → wait for
stops → replace host/controller → mount target.

Correct: acquire/reuse target slot → capture client state → validate newest intent
and snapshot → publish target view → retain outgoing backend execution.

Implement in stages: application owner/shared registry first; production typed
session ownership second; retained client view state and selection third; explicit
close/all-workspace shutdown fourth. Keep a single execution authority per session
throughout. Migrate session decision rendering to dialogs with explicit teardown
integration; ordinary selection never enters that decision adapter. Do not
activate the new selection route while panels still drive the
legacy `RuntimeSupervisor`. Do not start replacement agents to transfer an active
runtime. Establish the migration at startup before accepting prompts, or retain
the current legacy lifetime until a reviewed transfer protocol exists.

Freeze concrete source leases, original-test migration inventory and final
signatures after review. Existing exact-release tests remain teardown tests;
selection tests that require stopping must be explicitly migrated with identity
and assertion mappings. Retain all historical failures and bounded PASS receipts.
Rollback is source/startup-policy rollback and cannot recreate stopped processes.
The ordered work and verification commands live in `../implement.md`.
