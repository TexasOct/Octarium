# Implementation and acceptance

Status: **partially implemented; overall readiness and acceptance remain open**.
See [design](./design.md) for decisions and [scope](./README.md) for exclusions.
The checkpoint below records implemented slices, not blanket phase acceptance.
Preserve unrelated ACP, Desktop and terminal work in the existing dirty tree.

## Implementation checkpoint

Implemented source paths and deterministic evidence as of this checkpoint:

- **P0/P1/P2, settings:** session-only discovery and explicit no-prompt Connect;
  complete configuration snapshots, grouped selects, negotiated boolean and legacy
  modes; opaque model/reasoning values; exact runtime-lease/config-revision fences;
  original asynchronous setter receipts, read synchronization and truthful Retry.
  Cached discovery cannot resolve an uncertain remote mutation. Legacy mode Ack
  without a matching current-mode observation remains unknown, not confirmed.
- **P0/P3, input:** one capability-aware delivery resolver, no unsupported active
  steering, independent Stop, common image import/send policy and exact 1 MiB
  serialized-content accounting. Backend revalidates before dispatch. Session-only
  first prompts automatically connect and wait for correlated selection/history
  bootstrap, not a separate Connect action or an early unsolicited settings
  notification. Disconnected images can be staged, but only negotiated policy
  authorizes wire admission. Historical first input adopts only its exact one-shot
  owned bootstrap; unrelated history edits and replacements remain stale. Cached
  model/thinking values are not replayed into session-discovered startup.
  Invalid payloads retain draft ownership.
- **P3, commands:** normalized, bounded live inventories share query/event/bootstrap
  authority and retain optional argument hints as display metadata. Colliding
  application/Agent commands retain an explicit execution target through draft,
  admission, queue and recovery; editing invalidates that target. An Agent target
  is revalidated against its current lease/inventory before dispatch. `/compact`
  does not silently become a native Pi command. `@` remains literal path text.
- **P5, permissions:** exact offered decisions through typed API/Backend/runtime;
  inline cards with no editor-Enter approval; SDK responder custody; 16 requests,
  five-minute deadlines, consumer epochs and explicit fail-closed cancellation.
  Reserved cancellation/terminal custody survives ordinary queue saturation.
  Backend retains no-replay records after Ack or unknown outcome until settlement.
  Internal poll-mutex contention retains the original bounded unsent decision,
  owner/lease and absolute deadline; revalidation precedes its single delivery.
  Completed, settled tombstones do not suppress the final idle-settlement origin.
- **P4, follow-up queue:** ACP declares QueueFollowUp/QueueControl/QueueResume,
  never QueueSteering. A separate 16-item/8 MiB known-unsent FIFO admits queued
  receipts without transcript entries. Generation/settings dispatch gates and
  transaction holds protect clear/replay/Stop/release. Exact dispatch receipts
  consume the original occurrence; replay preserves canonical item IDs. Cancel,
  failure or configuration change pauses; explicit head-bound Resume rebuilds
  and revalidates known-unsent inputs under current confirmed settings. Ordinary
  appends do not supersede queued input, but full history replacement does.
- **P1/P2, metadata and context:** primary selectors retain advertised labels,
  groups and descriptions; secondary options of the same category remain
  accessible. Every generic option requires an inline session-only decision with
  Cancel focused by default, original lease/revision revalidation and no editor
  submission while pending. Typed absolute session usage preserves actual used /
  size without inventing model identity or consumption counters. Changed effective
  configuration retires old occupancy until a fresh observation; equal snapshots
  do not retire it.
- **P3/P5/P6, presentation:** invalid retained input has a persistent localized
  status explanation and matching accessible Send label. Permission expiry
  survives snapshot coalescing and is announced once without changing focus or
  drafts. Agent → Connect/Model → Thinking → additional options → Retry share one
  inline, capability-driven settings viewport. Live availability supersedes static
  model/thinking support; unsupported placeholders are absent. Bounded horizontal
  overflow and focused-trigger reveal keep Stop/Send independent at narrow widths.
  Context preserves the original ring/Info glyphs and hover tooltip, with no new
  control when usage is absent and no click inspector. The current painted layout
  and visibility regressions cover English/Chinese, light/dark, 560/1120 px and
  16/20 px text, retained editor/draft identity and blocked pending mutations.
- **ACP corrective ownership/compatibility:** public `AcpHost` routes fresh local
  sessions to independent process leaves; equal permission tokens and generation
  numbers do not share authority. Physical Stop of A leaves B usable. Drained
  leaves release heavy state while retaining a lightweight identity fence; an
  explicit restore may use only the exact captured native locator with a new
  generation, never silently replace the old conversation. Known-tool terminal metadata without a content
  Terminal reference is accepted as tool-local output; truly unknown tools remain
  refused. See the dated correction checkpoint in [verification](verification.md).
- **Historical sessions:** bounded initialize/list-only discovery retains native
  identity and captured process/storage authority. Opening stays dormant; explicit
  reserved runtime admission performs exact load and correlated history bootstrap.
  Private SQLite-backed replay/cold history preserves chronology, source IDs,
  tool states and absolute usage without cumulative session-history caps. Each
  store has a 1 MiB page cache; 1 MiB notification and 8 MiB individual
  message/tool limits remain. Explicit full-history responses may allocate their
  requested result. Late retained replacements survive bootstrap races and
  same-batch physical exit. Production completion drains one producer at a time
  before its original receipt; genuine storage failure reports once and still
  retires exact previews without erasing other readable cold records.
  No fresh-session fallback or accepted-prompt replay is permitted. Internal
  poll-mutex contention defers only known-unsent settings reads under the original
  lease/context/deadline; a fenced settings setter waits out only a short internal
  runtime-lock turn before any receipt (250 ms) and never replays an agent refusal.
  Actual refusals are not retried. See the historical-session
  checkpoint in [verification](verification.md) for current checks.
- **Thinking and action-chain correction:** ACP chunks keep per-message state
  unspecified until the matching prompt terminal. Tool completion or another
  thought is not a message-completion signal. Activity chains split at truly
  hidden source records, not completion-ordered index jumps already represented
  elsewhere in the visible chain. Original Agent/context styling is unchanged.
- **P6 remains open:** no current real-provider, native IME/window acceptance or
  complete all-input/full-workspace PASS receipt.

The [verification record](verification.md) keeps separate historical and current
receipts. At the earlier broad checkpoint, format, workspace check, all-feature
Clippy with `-D warnings`, whitespace and affected doctest checks passed. That
complete no-fail-fast workspace run finished with **3,115 passed, 11 failed and
11 ignored** across 69 result summaries; it is not latest-source acceptance. ACP
passed 65 tests and Backend passed 969 library plus 26 integration tests;
Pi/native Codex deterministic regressions also passed in that historical run.

The Agent-picker failure exposed an unintended presentation change: Agent had
been moved to a supplemental row, and a later test edit had accepted that change.
The user's review rejected it. Agent is now restored before Model on the original
row, the original geometry expectation is reinstated, and switching/receipt/draft/
persistence assertions still pass. A 17-test presentation regression run passed,
including restored context visibility and full ACP narrow/large-text layout.
The later correction checkpoint adds the requested single-row capability-driven
layout, independent fresh ACP sessions and known-tool terminal compatibility.
Fresh format/check/all-feature Clippy pass; Backend passes 1,001 tests and ACP
passes 71 with two installed-provider controls ignored. The root-README serial
workspace test command passes ACP and Backend but stops at the recorded Desktop
navigation assertion. A separately completed UI run passes 712 tests and retains
four known App/transcript failures. See [verification](verification.md#current-correction-checkpoint--2026-11-03)
for exact receipts; this is not complete workspace acceptance. Remaining Desktop
persistence, observed Subagent ownership/ordering, transcript presentation and
text-selection failures are recorded individually, not waived or claimed to be
proven baseline failures. No unrelated production fixes were made to obtain a
green result. Real-provider and native acceptance remain open.

## Delivery order

Phases are dependency slices, not permission to report a half-connected input as
ready. Land small owner-scoped changes, their behavioral tests and corresponding
contract amendments together. Keep static capability promises conservative until
the whole execution path exists.

### P0 — Shared facts and admission policy

**Owners:** `octarium-agent-protocol`, `octarium-api`, Backend settings/input owners,
`octarium-ui-sessions` controller and retained draft binding.

- Specify the minimum neutral session-controls/configuration facts, provenance
  and availability. Reuse the existing settings operation and outcome owner.
- Design generic option/permission commands and exact lease/revision fencing;
  preserve query/event/bootstrap snapshot sharing.
- Add one pure running-delivery resolver consumed by submit, draft-slot binding,
  Send text and enabled state. Backend revalidates independently.
- Before any queue capability is enabled, specify a transaction-scoped dispatch
  hold through clear/replay/abort/custody; define follow-up-only priority behavior.
- Amend only the relevant contracts listed in design section 10. Avoid ACP types
  in neutral ports and no adapter-name branches in the UI.

**Gate:** pure matrix covers idle, starting, active, stopping, disconnected and
uncertain settings with every supported delivery combination. Model-less Agent,
Pi and native Codex behavior is preserved. A denied action has no runtime effect,
retains the draft and explains why. Old lease/revision cannot admit an action.

### P1 — ACP configuration transport and canonical owner

**Owners:** `octarium-acp` driver, connection and a new session-controls module.

- Retain initialize capabilities and the complete new-session response; queue
  same-session startup notifications without losing early updates.
- Add SDK-based nonblocking config/mode mutations and actual remote outcomes.
  Keep the event loop responsive to cancel and permission decisions.
- Normalize select, groups, negotiated boolean, semantic categories and opaque
  values; apply complete snapshots atomically and retire removed options.
- Project selected-model-dependent reasoning, command inventory and supported
  attributable usage through neutral facts. Do not invent missing capacity.
- Settle pending operations once on timeout/disconnect. Preserve unknown outcome
  when no side-effect-free authoritative refresh is available.

**Gate:** deterministic peer tests exercise real SDK request/response encoding,
not only direct reducer calls. Tests cover startup notification order, unsolicited
updates, full-snapshot replacement, remote refusal, duplicate/late outcomes,
model-dependent reasoning reset, reconnect generation and close while pending.
No SDK/schema upgrade and no untyped legacy model setter are required.

### P2 — Connect, selectors and session settings UI

**Owners:** Backend opening/settings guards, typed API, `octarium-ui-sessions`,
`octarium-ui-composer` presentation slots and `octarium-i18n`.

- Add explicit Connect for session-only discovery; it creates no prompt or model
  request. Keep offline catalog and render paths side-effect-free.
- Bind model/thinking pickers and extra session settings to the same canonical
  facts and operation state. Support boolean controls and grouped/custom selects.
- Preserve effective values while applying. Reflect readonly, unsupported,
  failed and unknown separately. Valid opaque reasoning values remain selectable.
- Revalidate stale popup entries and model-bound reasoning at confirmation.
- Keep settings setters live according to the existing contract; do not quietly
  queue, abort or restart to apply a change. Surface explicit peer Busy/refusal.
- Preserve Agent switching's original project-default receipt, distinct-session
  opening, source draft ownership and failure recovery.

**Gate:** controller and painted tests prove all states, Enter/Escape/focus,
identity-safe async results, no premature optimistic value and no provider fallback.
A settings connection still passes native-identity persistence and first-prompt
barriers. All new copy exists in Chinese and English.

### P3 — Payload, draft and command correctness

**Owners:** import/resource/controller/completion paths in `octarium-ui-sessions`,
ACP prompt validation and typed command discovery.

- Use one picker/paste/drop admission policy with image support and cumulative
  exact content-size validation. Preserve bounded import workers and draft owners.
- Revalidate on text edits, capability changes and send; retain existing images
  when they become invalid and allow removal. Never strip/resize silently.
- Expose agent command updates and explicit application/Agent routing targets.
  Preserve target ownership through draft edits, queueing and recovery.
- Capability-route `/compact`; unsupported execution leaves draft intact.
- Keep `@` as a literal workspace path and label the paperclip “Attach images”.
- Preserve Enter/Shift+Enter, IME, completion acceptance, multiline editor growth,
  original-request recovery and newer edits.

**Gate:** all input paths yield identical admitted payloads. Test below/at/above
1 MiB serialized content, multiple images, image-only and text-later-overflow,
unknown image capability, stale imports and removal while loading. Commands test
name collisions, changed prefixes, arguments, Unicode cursor and nonlocal images.
No accepted-unknown prompt is automatically replayed.

### P4 — ACP follow-up queue, custody and Stop

**Owners:** ACP single-writer runtime and queue module; neutral queue-control
owner/conformance tests; Backend queue eligibility; UI queue actions.

- Implement bounded FIFO and exact queued receipts before enabling QueueFollowUp
  and QueueControl. Do not enable QueueSteering.
- Keep accepted payloads outside transcript until actual dispatch. Preserve image
  multiplicity and independent requests with identical text.
- Integrate the P0 transaction hold so clear/replay/abort cannot race auto-dequeue.
- Implement delete/edit/follow-up priority with exact inventory, rejection,
  unknown-outcome and late-reply behavior under existing operation deadlines.
- Auto-dispatch only from explicit matching successful terminal evidence; pause
  on cancelled/failed turns. An explicit “Resume queued messages” action routes
  through the same owner, revalidates eligibility and resumes only known-unsent
  items; it neither submits the current draft nor retries uncertain work.
- Extend queue custody across release, producer join and drained semantic output.
  Preserve the independent nonqueueing Abort control path.

**Gate:** deterministic interleavings prove no prompt starts between StopWork
clear and abort, no accepted item is lost/recovered twice and no uncertain item
is replayed. Cover a turn finishing before/during/after enqueue/clear, control
pressure, pending item transaction then Stop, close/replacement, duplicate replies
and deadline expiry. Full FIFO or payload budget refusal preserves the new draft.
Pi/native Codex queue and Stop behavior stays unchanged.

### P5 — User permission decisions

**Owners:** neutral typed approval channel, ACP driver responder custody,
Backend lifecycle, retained inline approval surface and i18n.

- Keep exact SDK responders in the driver with bounded tokenized pending records.
- Present real tool context and offered decisions, distinguishing one-shot and
  persistent approval. No default approve or editor-Enter approval.
- Revalidate token, option, lease and unsettled state; decide at most once.
- Cancel on Stop, close, expiry, pressure or detached ownership. Keep cancel
  responsive while other settings/prompt requests wait.
- Declare Approvals only after both user decisions and fail-closed cancellation
  are implemented end to end.

**Gate:** allow-once, advertised persistent option, reject, no-options, duplicate,
foreign/stale request, simultaneous requests, timeout and teardown tests. A native
flow proves an actual approval-required tool continues after explicit approval
and does not run after rejection. The draft survives every decision path.

### P6 — Real integration, UI acceptance and handoff

**Owners:** Desktop composition, ACP integration tests, UI acceptance and docs.

- Run the cross-layer matrix below. Record the binary actually resolved by
  Desktop, package/initialization versions, capabilities and current options.
- Use a real authenticated peer for model, reasoning, supported extra settings,
  image prompt, command, queued follow-up, approval and cancellation smoke tests.
- Conduct native UI checks at the existing minimum pane width, normal window and
  larger text in both languages, including keyboard and IME.
- Run full workspace validation only after code slices are complete. Attach
  command exit status and distinguish deterministic, provider and native evidence.
- Update owner READMEs, scope contracts and plan status without converting earlier
  historical evidence into PASS for this feature.

**Gate:** every applicable input promise has evidence; peers that genuinely lack
an operation show a verified truthful unsupported state. Missing Octarium wiring
for an operation supported by the chosen baseline peer blocks acceptance.

## Acceptance matrix

| Area | Required cases | Minimum evidence |
| --- | --- | --- |
| Text | Empty, whitespace, multiline, text-only, image-only, Enter, Shift+Enter, IME marked text | Pure + GPUI + native IME |
| Connection | Explicit Connect, first-send connection, repeat click, auth failure, close during open | Fake peer + Backend + native |
| Agent | Same-agent no-op, other-agent opens separate session, refusal preserves original draft | Controller + native |
| Model | Session-discovered list, unknown current ID, grouped options, real switch, refusal, no model metadata | Fake peer + controller + real peer |
| Reasoning | Opaque valid value, no adjustable levels, model resets choices, stale popup, active setter | Fake peer + painted + real peer |
| Extra settings | Mode descriptions, select groups, boolean negotiation, permission-broadening decision | Fake peer + UI + real peer |
| Correlation | Before-response update, conflicting update, complete replacement, timeout, old generation | Deterministic ordering tests |
| Images | Picker/paste/drop parity, MIME/size errors, aggregate serialized cap, import cancel/remove/session switch | Unit + controller + native + real peer |
| `/` | Advertised inventory, updates, arguments, collision targets, edited target invalidation, `/compact` routing | Unit + controller + real peer |
| `@` | File/directory, relative text, Unicode cursor, stale results, no upload/read claim | Unit + controller + native |
| Send | Exact payload, matching clear/recovery, later user edit, known refusal versus unknown result | Backend + controller + fake peer |
| Active input | After-current-turn FIFO, no native steer claim, visible queue, settings uncertainty blocks dispatch | Runtime + UI + real peer |
| Queue actions | Independent identical items, image multiplicity, edit/delete/priority, hold/clear/replay/custody | Runtime interleavings + conformance |
| Stop | Before start, streaming, approval wait, after clear, late notifications, explicit terminal | Runtime + Backend + real peer |
| Permissions | Explicit allow/reject, no default approve, duplicate/stale/expiry, multiple, Stop/close | Fake peer + UI + real tool |
| Context | Used/capacity real, used-only, unknown, stale model/lease, no invented percentage | Unit + painted + real peer if advertised |
| Recovery | Draft retained, no auto resend, connection lost mid-setter/prompt, explicit new-session alternative | Backend + controller + native |
| Layout | Narrow pane, long names, multiple images, queue scroll, loading/error, Chinese/English | Painted + native screenshots |
| Keyboard | Tab order, accessible names, Enter accepts completion only, Escape topmost, trigger/editor focus | GPUI + native |
| Other Agents | Pi/native Codex selection, live settings, queues, Stop and first-prompt guards | Scoped regression + final workspace |

## Check cadence and evidence

Follow root [AGENTS.md](../../../AGENTS.md) and [README.md](../../../README.md).
After an implementation edit, check only affected packages:

```sh
cargo ck -p <affected-crate>
cargo ckt -p <affected-crate>                  # if its tests changed
cargo nextest run -p <affected-crate> --lib
cargo test -p <affected-crate> --doc           # where doctests apply
```

Probe diagnostics on changed paths. Do not use `--all-targets`, whole-workspace
clippy/tests, clean or release builds in the inner loop. Before code handoff,
run the root README's full workspace validation, not after every edit. Do not
start real provider work merely to render a settings picker or discover a catalog.
Real-provider acceptance must use an authorized authenticated setup and record
which actions can spend tokens; do not include secrets in evidence.

The original documentation-only design pass ran no Cargo checks or Agent calls.
The implementation checkpoint above includes Cargo and private SDK-peer tests,
not real-provider or native acceptance. Documentation diagnostics/link checks
remain separate from functional verification.

## Completion checklist

- [ ] Neutral controls/approval/queue hold contracts are small, owner-scoped and implemented.
- [ ] All visible controls execute or accurately explain a verified peer limitation.
- [ ] Effective model/thinking/options come from the active session, not cached intent.
- [ ] Enter, Send, imports, draft binding and Backend share compatible admission rules.
- [ ] No draft loss, duplicate replay, queue/Stop race or accidental permission grant.
- [ ] All applicable deterministic, real-peer and native matrix evidence is recorded.
- [ ] Pi/native Codex regressions and full workspace validation pass.
- [ ] Current owner docs and plan status distinguish shipped behavior from future work.
