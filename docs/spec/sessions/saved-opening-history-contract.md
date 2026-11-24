# Backend saved opening and retained history

[Session contracts](README.md) · [Spec index](../README.md)

## 1. Scope and trigger

Apply this contract to private `crates/service/src/opening.rs`,
session dispatch in `crates/service/src/session.rs`, and admission/pump in
`crates/service/src/lib.rs`.
Independent `recheck-opening-workspace-preparation.json` records PASS for this
bounded opening/history increment after the preserved workspace-guard REWORK.
First-prompt/deferred receipts are subsequently independently accepted under
[their delivery contract](first-prompt-delivery-contract.md). Exact release has
separate bounded independent evidence in
[workspace switching](../workspace/workspace-switch-contract.md). StopWork/ClearQueue,
production desktop ownership and full B2-L/L3/B3/B4/B5 remain open.
Opening evidence and the historical next-prompt proposal
are in the acceptance record.

## 2. Signatures

Existing private worker methods and approved service helpers:

```rust
pub(super) fn defer_opening_command(&mut self, command: &Command,
    completion: CommandCompletion) -> bool
pub(super) fn defer_opening_query(&mut self, query: &Query,
    completion: QueryCompletion) -> bool
pub(super) fn register_opening(&mut self, key: &SessionKey)
pub(super) fn start_opening_catalog(&mut self, key: &SessionKey)
    -> Result<CommandResult, BackendError>
pub(super) fn receive_opening(&mut self, changed: &mut Vec<SessionId>)
pub(super) fn invalidate_opening_transitions(&mut self)
pub(super) fn opening_workspace_prepared(&self, workspace: &WorkspaceKey) -> bool
pub(super) fn ensure_opening_workspace(&self, workspace: &WorkspaceKey)
    -> Result<(), BackendError>
pub(super) fn invalidate_workspace_opening(&mut self, workspace: &WorkspaceKey)
pub(super) fn session_history(&mut self, session: SessionKey, since: Option<String>)
    -> Result<QueryResult, BackendError>
pub(crate) fn session_root(&self) -> &Path // RuntimeService
pub(crate) fn opening_workers(&self) -> WorkerSpawner // RuntimeService
```

Public inputs include `Command::OpenSession { session }`,
`Command::OpenSessionAt` and `Command::OpenSessionInitialized` with explicit
`SessionOpenSource::{Pathless, SavedFile, Discovered}`,
`Command::Settings { session, intent: Refresh | Retry }`,
`Query::DiscoverSessions { workspace }` and `Query::History { session, since }`.
Preparation uses actual `Command::PrepareWorkspaceRelease { workspace }` and
`Command::CancelWorkspaceRelease { token }`. No public raw Pi bridge was added.

## 3. Ownership, completion and adoption contracts

Discovery uses the registered workspace root and configured runtime session root
on the existing WorkerSpawner. Adapter summaries initially carry agent-native
identity. OpeningState stages complete provenance in memory, preserving a stable
local `SessionId` across rediscovery by `(agent, native session ID)` only when the
complete native identity/locator agrees. Discovery never writes membership or
confirmed routing caches; a catalog may exceed the 512 retained-session cap.
Preserve native locator, workspace root, titles and first-message facts. A header
ID alone never proves local workspace ownership. Actual retention claims only
its selected candidate's exact local ID, membership, agent and native binding
atomically, after source/agent preflight and before routing or worker publication.
Conflicting local IDs, native locators, foreign ownership and capacity refusal
leave the durable registry unchanged. CreateSession remains provisional and
pathless. Discovery populates rows without reopening a closed tab. A confirmed
native binding can reopen without enumeration; an owned captured Pathless dock
slot is seeded before discovery, while Unknown provenance remains conservative.
An explicit Pathless source without a confirmed binding stays fresh, never
adopting a staged saved source or stale cached native locator. In contrast,
`Discovered(expected_summary)` requires the exact currently staged candidate for
that identity and workspace; missing/changed provenance or an incompatible
initial agent is rejected before claiming anything, never retried as fresh.
This distinct public source intent preserves initialized name/model/thinking
inputs without weakening explicit Pathless or Create semantics. The retained UI
controller selects it only from its own successful scoped discovery records,
before presentation normalizes titles, and preserves that source across admission
retries. New generations, failed results, workspace release and binding replacement
clear eligibility for new selections. Matching only an opaque/pathless ID is
insufficient. Native-cache
updates occur only after source/agent preflight and durable admission succeed;
failed explicit sources/admission preserve the prior cache and publish no resource.
Retention is idempotent. Opening only requests conversational runtime admission
for adapters that opt in to saved-open resume (currently ACP). Opening does not
submit an input, setter or rename. Codex catalog reads use a bounded catalog-only
App Server connection, never thread/start or resume.

Bindings live beside membership and `session_agents` in activated
`BackendStateV2`, not in workspace sidecars. An explicit legacy Pi source without
a binding is captured read-only, checked by its adapter, and admitted only after
the original opening incarnation/source fences and membership epoch still match.
Pre-v3 history requiring native migration is refused. Codex locators encode the
captured CODEX_HOME and thread ID; no Octarium descriptor or snapshot is created.

OpeningState owns actual admitted command/query completions. Pending discovery,
dormant catalog commands and history queries retain `Pending(Executing)` outcomes;
pump completes their handles and records typed terminal outcomes. Dropping an
observer does not cancel their jobs or replay a command. SessionOpened means
retention (after discovery when needed); saved-history hydration and catalog adoption can still
be pending. A History query waits for the matching pending hydration.

Separate guards are discovery supersession, per-session open epoch/incarnation,
catalog token, catalog settings context and transcript source revision. Outcomes
carry `Discovery(token, result)`, `History(key, incarnation, revision, opening, catalog)` or
`Catalog(key, incarnation, token, result)`. Catalog refresh cannot replace history's
incarnation. Adoption checks workspace, retained identity, open lifecycle, actual
service-owned preparation, no start reservation/attached generation and source
revision; catalog also checks its own token/context/loading state.

Pump drains runtime outcomes, synchronizes generations and routes correlated
responses, synchronizes again, ticks settings, invalidates opening transitions,
receives opening outcomes, publishes changed sessions, then executes admissions.
PrepareWorkspaceRelease inserts `workspace_releases` and immediately calls
invalidate_workspace_opening within execution. This retires discovery/open epochs,
assigns fresh retained incarnations, stops pending hydration and terminates held
OpenSession/DiscoverSessions/catalog commands/History queries with Rejected.
Interrupted dormant reads retain a Read failure; existing conversation entries,
source revision, explicit local choices and attached receipts remain owned.
Cancel removes the preparation barrier without restoring old tokens. Fresh
OpenSession/Refresh/Retry supplies recovery. Already-retained OpenSession remains
idempotent; new retention, discovery and catalog work are blocked while prepared.

SavedHistory.batch uses the full reducer, first-message cache and title effects.
SavedHistory.selection follows active ancestry separately from append order.
Derive local selection only after current successful catalog and history inputs
settle; preserve explicit choices in either order. A failed or still-loading
catalog cannot reuse an old default as success. History failure preserves the
independent pending catalog operation. Existing OfflineSettings policy retains
registered virtual candidates, physical fallback and saved-message continuation
thinking. Attached confirmation and accepted correlation retain their prior owner.

History queries use the registered agent's retained-history decoder. Preserve
native entry IDs, parents, append order, hidden/future raw entries and actual
leaf. The reducer owns deduplication and last_entry_id as append cursor; leaf_id
remains independent. Query dispatch does not reread the saved file.

### Runtime-required history

`AgentCatalog::requires_runtime_history` defaults to false. An adapter whose native
load activates a conversation returns true. Its discovery may start a bounded
initialize/list-only process. Offline history queries and dormant history Retry
do not invoke native load or invent a read failure. `resume_saved_on_open` is a
separate, default-off policy: ACP opts in on first retention via an explicit open
of a confirmed saved binding, including a selected tab restored from the Dock.
It uses the same execution reservation as Connect, followed by exact native load
and correlated history bootstrap. `SessionOpened` does not wait for or certify
that attachment. Duplicate opens, draft creation and discovery do not authorize
a start. Neither a missing load capability nor a failed native restore permits a
fresh conversation fallback or replay of an accepted prompt.

An unattached resource without retained history returns session-scoped NotRunning,
`History requires an attached runtime`, rather than successful empty history.
History already retained before release remains queryable through its adapter's
decoder, including absolute usage. Opening alone is not history-ready evidence.
ACP startup replay and cold retained history use owner-private temporary SQLite
backing with a 1 MiB page cache per store, not cumulative session-history
count/byte limits. Per-notification and individual message/tool limits remain.
Explicit full-history responses may allocate their requested result; private
backing is not a claim of constant-memory end-to-end hydration.

`HistoryEntryUpdated` carries a source-owned exact message replacement before
terminal exit evidence. Generation/owner fences precede adoption. ID, parent,
role, producer and tool identity must agree; no row, append cursor or leaf is
advanced. Bounded pending replacements may precede bootstrap and survive stale
captured reads until the exact replacement is confirmed. This path does not
weaken ordinary append deduplication or require a new query after exit.

A genuine ACP retained-history storage failure latches one diagnostic and stops
the source. Later entries in the same drain do not repeat the fault. Preserve
the original prompt's terminal receipt and preview settlement; do not substitute
a new prompt, discard custody or return successful truncated history even if the
underlying storage becomes readable again.

### Dormant tail windows

An already confirmed saved Pi source with no runtime, start or retirement in
flight may open as a bounded tail window instead of a complete reducer state.
The window carries `ReadingWindow` offsets, and the same pinned reader answers
strict pages, exact `Query::History` reads, unread counts and bookmark
boundaries. The window is reading scope only: it is never applied as a full
replay, never replaces branch evidence and never authorizes a runtime start.
`prompt`, runtime intents and settings setters first promote the pinned revision
to a complete reducer state; a failed read stays retryable instead of becoming a
partial bootstrap. An append or replacement under the pin drops the window and
requires a Retry, and retirement clears pins before reader cleanup. Unbound
imports, discovered-but-unconfirmed sources, live sessions and adapters without
an index keep the complete read.

## 4. Validation and error matrix

| Condition | Delivered result |
| --- | --- |
| Foreign backend/workspace or absent retained history resource | Existing scope error or NotOpen |
| Exact native file absent from a completely enumerated available parent | Session-scoped SourceMissing; retained Read diagnostic, not a generic unknown-session verdict |
| Saved read fails: unavailable parent, unreadable file, wrong header, invalid record, cyclic/missing ancestor | Session-scoped ReadFailed; retained Read diagnostic |
| History is loading for matching incarnation | Retain query completion until hydration settles |
| History error with unchanged source revision and no attached generation | Return retained typed history error; advanced authoritative history stays queryable |
| Runtime-required history, unattached and no retained entries | Session-scoped NotRunning, exact detail `History requires an attached runtime` |
| Runtime-required history retained before release | Retained batch remains queryable without activating native load |
| since = None | Full retained append-order batch with current leaf |
| Known since ID | Entries strictly after that ID, including settings-only entries, with current leaf |
| Unknown since ID | Session-scoped Rejected, exact detail `History cursor is unavailable; request full history` |
| Superseded discovery/catalog or replaced incarnation | Reject owning completion or ignore retired outcome; no stale adoption |
| Active actual workspace preparation | Workspace-scoped Busy for new discovery/retention/catalog work |
| Work admitted before actual preparation | Terminal Rejected and retained outcome; old worker completion cannot mutate authority |
| Prepare then Cancel before another pump | Old tokens remain retired; explicit fresh recovery required |
| Start/attachment, close/reopen or advanced sources | Refuse stale saved adoption; preserve current authority |
| Recorded/selected model unavailable after settled catalog/history | Read failure requiring an available explicit choice |

Attached cursor rejection still permits one full replay under the separately
accepted serialized history-receipt contract. The dormant unknown-cursor error
does not silently return full or empty incremental success.

## 5. Good, base and bad cases

Good: Prepare and Cancel execute while saved workers are held; completing either
worker order cannot adopt old history or defaults. Retry reloads unchanged saved
bytes under fresh tokens. Base: opening a new pathless session reads catalogs
without starting Pi. Bad: test only resource.prepare_workspace_switch and infer
that actual service preparation invalidates opening ownership.

## 6. Executed checks and required assertions

Independent `/tmp/mpi-check/opening-recheck-89136/` records backend 49 passed,
0 failed, 0 ignored, 223 filtered; sessions 64/0/0, 208 filtered; Pi history
10/0/0, 88 filtered. Each actual exit is 0. Strict backend lib/tests Clippy,
scoped edition-2024 rustfmt with skip_children=true and five-path whitespace
checks also exit 0. These are prior independent receipts; documentation runs
no Rust/Cargo checks. All 308 inputs matched before/after those checks.

Preserve all 47 pre-repair bodies and 329 assertion expressions. Against the
original 37 identities/195 assertions, 36 bodies match and the sole documented
startup_selection borrow extraction leaves assertions unchanged. The two added
controls are `api_workspace_prepare_invalidates_held_opening_before_and_after_cancel`
and `api_workspace_prepare_preserves_authority_and_settles_discovery_with_recovery`.
They use actual Backend admissions, held workers, both history/catalog orders,
completion during preparation and after cancellation, terminal retained outcomes,
explicit Retry/Refresh, authoritative history/selection, query/event agreement,
complete unchanged JSONL bytes and zero actual starts/commands.

Retain the ten delivered opening controls for exact paths/titles/header identity,
worker ordering, independent tabs, supersession, close/reopen, source advancement,
start reservations, correlated attached confirmation, virtual/physical policy,
read errors, repaired Retry, raw data and leaf/cursor separation. A direct retained
leaf test alone does not establish production branch switching. Headless fixtures
do not establish installed SDK, actual Pi/provider execution or native interaction.

## 7. Wrong versus correct

```text
wrong: insert service preparation -> check only resource-local flag -> adopt old result
correct: insert service preparation -> retire tokens synchronously -> cancel leaves them retired
```

Preserve original REWORK reports and failed exit receipts. A scoped PASS closes
this opening/history repair only; exact terminal release and whole-task acceptance
require their separate gates.

## Producer admission and refusal

### 1. Scope and trigger

Apply this ordering to all four private opening owners when producer accounting
refuses admission. The independently consumed two-file candidate is accepted only
at tree `85eadcd9e15c2ecf13f3c561e354d668d514b1f3`. See the
bounded acceptance record.

### 2. Actual signatures

```rust
fn discover_opening(&mut self, workspace: &WorkspaceKey, pending: Pending)
    -> Result<(), BackendError>
pub(super) fn register_opening(&mut self, key: &SessionKey)
fn retry_opening_history(&mut self, key: &SessionKey)
pub(super) fn start_opening_catalog(&mut self, key: &SessionKey)
    -> Result<CommandResult, BackendError>
fn opening_history_refused(&mut self, key: &SessionKey, error: BackendError)
```

Public wire commands, queries and result signatures are unchanged.

### 3. Owner contracts

`discover_opening` validates workspace/preparation/root and registers its producer
before allocating its discovery token, inserting pending work or superseding an
earlier discovery. Refusal completes the original command/query handle and keeps
its terminal outcome queryable repeatedly without replay.

`register_opening` retains saved identity, incarnation and source revision with
history loading false. Successful hydration admission enables loading; refusal
records a session-scoped typed history error and a settings Read diagnostic.
It still attempts independent catalog admission. SessionOpened means retention.

`retry_opening_history` registers before changing source revision, loading or
clearing error. `opening_history_refused` clears unregistered hydration loading
and preserves an issued independent catalog's loading flag, operation and original
absolute deadline across `settings.fail`; it does not renew that deadline.

`start_opening_catalog` gathers validated inputs and attempts independent history
retry before catalog registration. Registration precedes replacing catalog token,
settings context, loading/error and pending ownership. Dispatch precedes fallible
`publish_session`. Refused replacement preserves earlier registered work and its
observers. Exact incarnation/source/catalog/context and preparation guards still
decide adoption; another session retains its own authority.

### 4. Validation and error matrix

| Condition | Result and retained ownership |
| --- | --- |
| Producer ledger held (`WouldBlock`) | Busy; no newly registered job or pending obligation |
| Ledger poisoned | WorkerFailed; preserve truthful terminal error |
| Checked producer sequence exhausted | Closed at admission; broken accounting reports WorkerFailed at retirement |
| Saved hydration refused | Retain saved path/identity; History returns scoped refusal, loading false |
| Catalog replacement refused | Preserve old token/context/operation/deadline and registered observers |
| Publication fails after catalog admission | Real catalog job already dispatched |
| Registered work still running or unclaimed | Retirement remains unready until actual completion/claim |

### 5. Good, base and bad cases

Good: a Busy replacement leaves the first real discovery/catalog job adoptable
and its original completion settles. Base: saved retention succeeds while refused
hydration remains a truthful History error. Bad: setting loading or replacing a
catalog context before producer admission invents work and loses old ownership.

### 6. Real tests and assertion points

The seven `backend::tests::opening_producer_` controls cover discover/open Busy,
saved identity and scoped hydration error, failed-history Refresh/Retry with both
worker orders, refused catalog replacement with another session, preserved first
discovery, and distinct poison/exhaustion errors. Assert repeated original
RequestOutcome values, unchanged context/operation/deadline and job count, exact
saved bytes, zero runtime starts/commands and truthful retirement readiness.
All seven overlap the independent Backend438 total; API20 makes458 distinct cases.

The individually `cfg(test)` held-ledger callback exercises actual admission.
The one-shot saved-registration hook wraps actual `open_session` only after a
real discovery outcome has been claimed and validated. It does not fabricate
loading/source/error state. Release the guard before pump/claim, job execution or
retirement; the post-claimed hook holds it only around saved registration.

### 7. Wrong versus correct ordering

```text
wrong: replace token/context/loading -> register -> refuse -> lose earlier owner
correct: validate -> register -> replace ownership -> dispatch -> publish
wrong: hydration refusal -> clear independent catalog operation
correct: hydration refusal -> retain scoped error and original catalog deadline
```

This acceptance covers dispatch/adoption/accounting. Detached physical joins,
periodic expiry, typed owning UI and whole-task acceptance remain open.
