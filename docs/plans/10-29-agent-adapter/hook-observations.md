# Codex hook observations and message-state ownership

## Scope

This note records the investigation prompted by a `preToolUse` observation shown
as raw JSON in the transcript, and the resulting source/UI boundary. Protocol
claims below are pinned to **Codex 0.165.0** where a versioned source exists.
Current online documentation can describe later behavior; it is not automatically
an acceptance receipt for that installed version.

No user hook was executed, disabled, approved or rewritten during the
investigation. Local session inspection extracted record kinds, field shapes,
counts and correspondence metadata, not conversation bodies or credentials. The
production adapter still uses public App Server history, not private rollout
files.

## Findings

### Hook failure is not tool failure

The reported observation contained `eventName: preToolUse`, `status: failed`,
`durationMs: 10001` and an error entry `hook timed out after 10s`. This proves a
reported hook timeout. It does not prove a blocked invocation, a failed tool or
an absent tool result.

In the [versioned PreToolUse implementation](https://github.com/openai/codex/blob/rust-v0.165.0/codex-rs/hooks/src/events/pre_tool_use.rs),
callback errors/timeouts produce failed hook observations without the explicit
blocking decision. Supported denial is a different outcome. The
[versioned tool registry](https://github.com/openai/codex/blob/rust-v0.165.0/codex-rs/core/src/tools/registry.rs)
handles an explicit blocked result before execution; the tool-start notification
comes after the pre-hook continuation path. Therefore a running pre-hook can
precede tool start without establishing that the tool was lost. Current
[official hook documentation](https://developers.openai.com/codex/hooks) likewise
warns that callback errors, timeouts and malformed responses can fail a hook
without blocking a tool.

The structurally matched local native session contained six `exec_command`
function calls and six outputs, while its Octarium cache contained eight ordinary
user/assistant/reasoning items and no tool items. Thus tools did execute in that
sample. That mismatch warrants separate public-history correspondence analysis;
it is not proof that every missing tool row was caused by a hook. No production
reader for the private native format was introduced. A call-like suffix inside a
hook ID is not an authoritative tool join.

### Why the UI showed raw “other activities”

The installed generated schema defines `hook/started` and `hook/completed` with
`{ threadId, turnId?, run }`. `preToolUse` is a run event name, not a notification
method. Before adaptation these notifications fell through to `SessionEvent::Unknown`.
Their full params became separate raw timeline rows, so start/completion could
inflate display-child counts. Such counts were not counts of hook executions.

Unknown rows are conservative tool-pairing boundaries. A raw hook between an
otherwise valid invocation/result could therefore prevent visual pairing. This
only explains an actual sequence with the boundary between those two records;
it cannot establish why an invocation or result was never received.

## Implemented boundary

- **Concrete adapters** decode native records and supply message, tool, retry and
  compaction states. A result's presence, an error flag, missing output or a
  settled conversation is not a UI outcome rule. Failed/interrupted Codex turns
  publish interruption for their own incomplete tools, with retained partial
  output rather than fabricated ToolEnd or canonical results. A command yielded
  into the background can outlive a successful turn; its retained native identity
  continues to accept real output and completion. Settling or cancelling a newer
  turn cannot discard that older command's receipt owner.
- **Domain/protocol** transport and apply explicit neutral facts. An unspecified
  state remains unspecified. Exact source identities and generation/receipt fences
  remain independent of display layout and status.
- **UI** renders supplied state, typed output and invocation presentation. It may
  combine unambiguous exact-ID/name source rows for display, but does not decode
  native outcomes. Result-owned output remains authoritative even when state is
  unknown or Running. Thinking projections retain the supplied message state.

`HookObservation` has its own Running/Completed/Failed/Blocked/Stopped vocabulary,
reported entries/timing, source evidence and live-versus-saved provenance. It is
not a tool invocation, approval, parent outcome or execution join. Codex validates
the known 0.165.0 shape and keys observations by the exact tuple of native thread,
optional native turn and run ID. Missing turn is not borrowed from current state.
Unknown/malformed/future records retain conservative raw evidence.

**Current internal-hook exceptions: `preToolUse`, `postToolUse`, `userPromptSubmit`, `stop`:**
these notifications are consumed entirely by
`crates/codex`, before typed decoding or Unknown fallback. They do not publish
`HookObserved`, `HookRetentionUpdated`, raw transcript events or history hooks.
This includes Running/Completed/Failed/Blocked/Stopped and malformed/future or
conflicting internal payloads. Exact method/params envelopes remain only in an
adapter-private diagnostic FIFO (128 records, 512 KiB total, 64 KiB each); FIFO
omissions stay internal and never create stream retention notices. Foreign-thread
admission remains enforced. No native-name filter, visibility field or special
case was added to Domain, Backend, agent-protocol or UI. Existing already-emitted
rows in a running old host are not retroactively erased by a new binary.

The following standalone-row behavior applies to the remaining hook event names.
Start/completion update one standalone information row by exact identity. The
row exposes localized reported state, details and Source, outside generic action
groups. Valid typed observations/context annotations do not split tool-presentation
pairs; generic unknown events still do. Saved Running means **last observed**, not
confirmed current execution. Status-only updates preserve the row/disclosure
identity. The adapter does not write a transcript cache: public native history
cannot recover hook run outcomes on a fresh host.

The adapter retains at most 128 runs and 512 KiB aggregate hook evidence, with
64 KiB per observation and 128 entries per run. Terminal observations roll out
first. Active saturation does not silently evict active runs or kill ordinary
tool processing: omitted observations are counted explicitly. `HookRetention`
carries source/revision/retained IDs plus this omission count, with one separate
UI notice. Counts describe lost observations, not unique runs or failed tools.
History metadata cannot roll back newer live retention, and an older unversioned
batch cannot resurrect excluded hook IDs. These are in-memory observation and
replay rules, not a claim of durable hook recovery. Superseded descriptor snapshot
restore code and its restore-only tests were removed after the native-identity
migration; live bounds, native injection rejection and stale replay controls remain.

`hookPrompt` is distinct: validated fragments become source-owned context content,
with fragment identities and residual metadata retained in Source. They do not
manufacture a hook outcome, invocation or tool-call relationship.

## Evidence and limits

- [Codex hook decoder tests](../../../crates/codex/src/protocol/tests/hooks.rs):
  exact identities, duplicate/conflicting updates, malformed/future fallback,
  timeout versus tool outcome, retained-history provenance and live capacity.
- [Retention/context tests](../../../crates/codex/src/protocol/tests/hooks/retention.rs):
  terminal rolling, omission evidence and hook-injected context normalization.
- [Domain replay tests](../../../crates/domain/src/session/projection/tests/hooks.rs):
  explicit outcomes, history freshness and independent observations.
- [Backend routing test](../../../crates/backend/src/sessions/resource/tests/routing/hooks.rs):
  generation admission and same-length source invalidation.
- [UI projection tests](../../../crates/ui-message/src/presentation/tests/hooks.rs):
  one same-key observation row and preserved exact tool pairing.
- [Subprocess fixture](../../../crates/codex/tests/app_server/hooks.rs):
  hook timeout followed by a successful tool and public native reopening/resumes.
  It explicitly checks that a new host does not invent unavailable hook outcomes.
  This deterministic peer does not execute a real user hook.

The combined scoped batch passed 1191 tests across the affected neutral,
Pi/Codex and UI packages, including exact hook identity, tool outcomes, effective
settings and policy. Four installed controls passed separately before the next
independent catalog API change; a later rerun was blocked at compilation and is
not a new installed pass. Painted tests cover visible hook state/disclosure in both locales and
light/dark themes. Broader workspace validation remains separately recorded;
previous test counts are not evidence for every later edit. No native
Desktop screenshot, external provider turn or installed real-hook execution is
claimed by the deterministic controls. See the
[verification record](codex-verification.md) for batch-specific results.

Historical evidence below predates internal `preToolUse` suppression. The current
installed control retains the native timeout fixture but asserts no hook/raw stream
events and unchanged successful late tool completion instead of a visible hook row.

The later lifecycle investigation adds a separate installed **0.165.0** control
in `tests/app_server/installed_tools.rs`: a generated PreToolUse command hook
times out after one second, updates one Running observation to Failed, and does
not fail the tool. The actual command yields, then reports its output and
successful completion after `turn/completed`. The fixture trusts only the native
catalog hash of its own generated hook in its disposable `CODEX_HOME`; it does
not approve or rewrite user hooks. A shared UI control checks same-row hook
updates, late output/state refresh and the absence of repeated notifications.
This is distinct from identifying the ten-second timeout source in the user's
screenshots. See the [lifecycle follow-up](codex-startup-and-server-requests.md#第三轮hook-更新与后台命令回执)
for current checks and limits.
