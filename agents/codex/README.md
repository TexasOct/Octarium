# octarium-codex

Native Codex App Server implementation behind `octarium-agent-protocol`. This crate
owns JSONL framing, request correlation, thread/turn/item identities, normalization,
native storage references and subprocess lifetime. It has no Pi or GPUI dependency.

## Integration and acceptance

Desktop registers Pi and Codex together. Backend owns project-default selection,
immutable session-to-agent bindings, model access and runtime dispatch. The UI
selects an agent before one of that agent's models. Changing agent from an existing
session opens a separate tab; it does not reinterpret that session's history.

This wiring is **not complete Codex/Pi parity acceptance**. Current scoped
controls cover hook/message states, live settings and returned execution policy;
see the [verification record](../../docs/plans/10-29-agent-adapter/codex-verification.md)
for batch-specific results. A real installed Codex **0.165.0** process uses an
isolated local Responses peer: native reasoning and text stream into neutral
messages, reconcile with canonical entries once, survive process restart through
public history, and continue in the same thread. The controls also check native
latest/cumulative usage on both live turns and a real command tool's live,
canonical and resumed output. Notification-only observations are not recoverable
from public history; no transcript snapshot is written by this adapter.
The peer scripts model output; it is not an external model-service or native
Desktop acceptance test and does not use real credentials or user configuration.

The actual Backend integration also observes live text, canonical thinking,
completed tool activity, absolute usage, structured plan steps and a summary-less
compaction marker before releasing the fixture's turn. It explicitly
releases the exact runtime and proves a later generation resumes the same
native thread and two-turn history. Settlement alone does not authorize disposal.

## Implemented source scope

- Installed-schema baseline: codex-cli **0.165.0**, `codex app-server --listen
  stdio://`, initialize/initialized, no `jsonrpc` request member.
- Persistent `thread/start`, public `thread/resume`, and bounded paginated
  `thread/turns/list` plus `thread/items/list` hydration before buffered
  notifications are published. Replayed covered items do not restart old turns.
  Active-turn rejoin is not implemented and explicitly refuses startup rather
  than treating partial items as committed history. Status-less history items
  need recorded completion evidence; terminal turn status alone is insufficient.
- Opaque native `(codexHome, threadId)` identity, retained by Backend with the
  immutable local agent/session binding; no adapter-owned transcript descriptor
  or guessed private rollout path. Native claims survive through physical cleanup.
  Resume launches with the captured `CODEX_HOME`, then independently verifies the
  initialized native identity; an ambient home change cannot redirect a session.
  Discovery and reopening use public native catalog/history operations, not the
  current project default or a fabricated file locator.
- Prompt/text, reasoning-summary/content and plan streaming, exact-turn
  interruption, typed observed history and selection. Concurrent native item
  previews share the neutral stream slot without redirecting deltas. Exact
  thread/turn/item/projection identity reconciles live and canonical messages;
  identical text from another turn is not correspondence evidence.
- Known thread/remote-control/account/MCP control notifications remain bounded
  source facts outside the transcript, not Unknown chat rows. Warnings
  become neutral warning notifications; native errors/retries retain their actual
  reason without invented attempt counts. Malformed/future facts remain evidence.
- `thread/tokenUsage/updated` becomes an absolute neutral usage snapshot: latest
  and cumulative input/cache/output/reasoning counts remain separate. Following
  the version-matched native `TokenUsage::tokens_in_context_window`, occupancy is
  `last.totalTokens`, never the cumulative total or a sum of overlapping subsets.
  Observed capacity is tied to the turn's effective model. Counters live outside
  transcript capacity as one bounded live observation. Public history does not
  expose these counts: a fresh host leaves usage unknown until a valid live
  observation arrives. Historical subscription frames cannot reinstate occupancy.
  Same-source observation ordering prevents older history from rolling live usage
  back. UI details remain available when capacity is unknown or the model changed.
  Shared Pi/Codex usage UI formats all displayed token counts with lowercase `k`
  and `m`; stored counters and occupancy calculations remain exact integers.
- `turn/plan/updated` supplies bounded, reported steps to a read-only neutral shelf;
  it is not another assistant reply, and completion never auto-checks steps.
  Native `contextCompaction` start/completion maps to an exact-source compaction
  row and activity, including canonical history without a fabricated summary.
  Deprecated `thread/compacted` is not a completion receipt.
- Message/tool, retry and compaction states are normalized by this adapter.
  Failed/interrupted turns close their own incomplete tools with explicit
  interruption and retained partial output, not invented completion receipts.
  A successful turn can leave a native background command running: its exact
  retained thread/turn/item accepts later output and completion without reopening
  that turn or changing a newer turn. Cross-turn terminal interactions identify
  the original retained command by exact item ID and bound process ID, never
  command text. The polling turn stays separate; stdin creates no new call and
  cannot reopen a completed command. If completion omits a process ID before
  the first interaction, the admitted start binding survives beside the untouched
  native item in byte/count-bounded private evidence. Public history cannot inject
  that binding. Unowned or ambiguous interactions remain refused. A write_stdin error diagnostic alone is not a completion receipt. UI
  consumes state without inferring an outcome from result presence, error flags
  or conversation settlement.
- New threads opt into the version-matched `experimentalRawEvents` subscription.
  An exact `rawResponseItem/completed` function-call output finishes the observed
  command invocation immediately, including when it yields a background process.
  Its thread/turn/call ID must match an already admitted command; output prose
  never supplies success or exit status. The tool's running clock stops on this
  receipt, while its process owner/output buffer remain for native completion,
  reported duration and a possible failed exit. Raw instructions, reasoning and
  response accounting do not create duplicate transcript rows. Polling cannot
  reopen an already returned invocation. Codex 0.165.0 cold `thread/resume` has no
  raw-events option and disables this subscription: those sessions still finish
  on canonical process completion. See the
  [native invocation/exit investigation](../../docs/plans/10-29-agent-adapter/codex-tool-completion.md).
- The Codex adapter consumes exact `preToolUse`, `postToolUse`, `userPromptSubmit`
  and `stop` lifecycle notifications internally:
  no neutral hook, retention, Unknown/raw event or history observation escapes to
  Domain/Backend/UI, including malformed or conflicting payloads. An independent
  diagnostic FIFO retains exact envelopes only inside this crate (128 records,
  512 KiB aggregate, 64 KiB per envelope); eviction/oversize loss stays internal
  and cannot create transcript omission notices. This neither disables native
  hooks nor changes actual tool execution, approval, output or completion.
  Other `hook/started` and `hook/completed` become independent reported observations,
  keyed by exact thread/optional-turn/run identity. Start/completion update one row;
  failures do not imply blocked or failed tools. History views of retained Running
  observations mean last-observed, not confirmed live execution. Public native
  history does not recover hook run outcomes after a host restart. Bounded terminal retention exposes omitted
  observations separately and never evicts active observations to hide loss.
  `hookPrompt` supplies context content without fabricating a tool or hook outcome.
  See [research and evidence limits](../../docs/plans/10-29-agent-adapter/hook-observations.md).
- Session-free model discovery, live model/reasoning configuration and rename paths.
  Live setters use the version-matched experimental `thread/settings/update`
  endpoint, a correlated acknowledgement and fresh effective native selection.
  Same-value setters require a post-acknowledgement public read. No hidden prompt,
  new thread or resume is used to force a settings change. Provider, working
  directory and effective security authority must remain unchanged; a model may
  legitimately report no reasoning effort. See the current verification record
  for lane-specific versus combined acceptance.
- Command/file/MCP/dynamic/web/collaboration/image-view and output-only function
  result normalization, with bounded image-input encoding. The adapter supplies
  neutral tool categories, targets, previews, command input and typed progress;
  UI does not maintain native tool lists or decode native progress. Output-only
  records do not fabricate an invocation or join identity. Command/file output
  accumulates; interrupted tools retain observed output/patch/MCP progress without
  inventing a canonical result. Successful file changes retain observed execution
  output separately from the terminal diff in bounded live evidence; native items
  remain unchanged. Public hydration restores the terminal diff, but cannot recover
  output that only appeared in live file-output notifications. Native history
  cannot inject adapter-owned observations. Capacity refusal retains active evidence for a
  retry. Nonzero exits and native failure facts remain errors. Embedded
  images normalize without fetching remote URLs or reading native filesystem
  paths. Complete tool/image/external-provider acceptance is not established.
- Dedicated extension-reply channel for bounded single-request approval UI. The
  default requests workspace-write/never/user, with explicit read-only opt-out.
  Returned sandbox, approval/reviewer, network and extra writable-root policy is
  checked before startup succeeds; model/thinking mutation preserves the verified
  authority. Workspace-write includes Codex's native temporary-root policy and is
  not unrestricted filesystem access. No automatic approval, user-config mutation
  or hidden policy escalation is introduced. Combined native acceptance remains
  separate from a builder call or individual child-lane test result.
  Native `serverRequest/resolved` withdraws only the exact thread/request owner
  (including numeric versus string ID); it sends no redundant native reply and
  does not settle the turn. Old-turn completions cannot cancel a newer dialog.
  Producer resolution, cancellation and explicit reply clear the matching neutral
  dialog; late local answers are refused. See the version-matched
  [startup and request-lifecycle investigation](../../docs/plans/10-29-agent-adapter/codex-startup-and-server-requests.md).
  `item/tool/requestUserInput` and complete richer approval UI semantics remain
  unsupported; unknown requests are explicitly refused, never automatically approved.

Unknown native data remains inspection evidence. Optional queue steering/follow-up,
queue custody, manual compaction commands, bash entrance and subagents are not
declared supported. Observing native compaction does not imply command support.
Capability declarations do not replace the outstanding acceptance gates above.
No adapter code changes authentication, login or user configuration files.

## Backward history paging

The Codex catalog serves older transcript entries via descending `thread/items/list`
requests against the captured `CODEX_HOME` and thread ID. It returns oldest-first
pages and uses the same entry IDs as live projection, with exact parent links
across page boundaries (including boundaries inside a tool call/result pair).
A reader uses private, bounded continuations; thread or rollout changes reset the
view rather than mixing history from different revisions. The rollout path comes
from the public API and is used only for metadata checks, not to read entries.
Paging is read-only: it does not start or resume a thread. This does not replace
the separately bounded full hydration required for opening or resuming a thread.

## Process and receipt ownership

An async Tokio worker task (running on an injected Tokio runtime handle or a
fallback standalone runtime) owns protocol state, `AsyncFd` pipe I/O, and
`SIGCHLD`/`try_wait` physical exit observation. Accepted requests reserve
bounded terminal capacity and settle once on response/refusal/disconnection.
Startup retains the process handle before waiting for initialization. Stop
closes admission, settles requests, terminates only the owned process group
when needed and retains terminal evidence for poll. Wait errors are not
promoted into observed process exit. No queue-custody drain proof is claimed.
Native identity is never joined by labels, text or timestamps.

## Module routes

| Module | Responsibility |
| --- | --- |
| `src/lib.rs` | Captured configuration and public runtime/catalog mechanisms; product profile/factory/registration live in `apps/octarium-daemon/src/agents/codex.rs` |
| `src/catalog.rs` | Public native discovery/opening, opaque source identity and model catalog |
| `src/storage.rs` | Opaque native identity validation and exclusive native claims |
| `src/protocol.rs`, `src/protocol/` | Native item correspondence, streaming, control notifications and history admission |
| `src/tools.rs`, `src/content.rs` | Tool and content normalization without native-key interpretation in UI |
| `src/runtime.rs` | Host admission, receipt/event queues, wake/drain and stop |
| `src/runtime/worker.rs`, `src/runtime/worker/` | Physical I/O, initialization/resume, returned policy validation and acknowledged live-settings updates |
| `src/protocol/hooks.rs` | Internal hook diagnostics, published hook observations, context items, provenance and bounded retention |
| `tests/app_server.rs` | Deterministic subprocess integration and process controls |
| `tests/backend_registration.rs` | Actual Backend projection and explicit-release/native-resume control |
| `tests/support/app-server.mjs` | Deterministic native peer; not installed-protocol evidence |
| `tests/app_server/installed.rs`, `tests/support/local-provider.py` | Installed App Server stream/restart/continuation with an isolated local Responses peer |

## Checks

```sh
cargo ck -p octarium-codex
cargo ckt -p octarium-codex
cargo nextest run -p octarium-codex --no-fail-fast --locked --offline
# Environment-dependent control, explicitly run when Codex is installed:
cargo nextest run -p octarium-codex --test app_server --run-ignored only \
  -E 'test(installed_codex)'
# Explicit current-provider controls: these send real model requests.
OCTARIUM_CODEX_PATH=/absolute/path/to/codex \
cargo nextest run -p octarium-codex --test backend_registration --run-ignored only \
  -E 'test(installed_codex)'
```

The Backend controls cover immediate success, failure and completion after an
already-settled turn. See the [real App Server completion observations](../../docs/plans/10-29-agent-adapter/codex-tool-completion.md)
for captured ordering, cross-turn identity and the limits of reproducing the
original stuck-tool report. They are separate from the isolated local-provider
controls above; Cargo's `--offline` does not disable model requests.

Protocol reference: https://developers.openai.com/codex/app-server/ . Token semantics:
[Codex 0.165.0 protocol source](https://github.com/openai/codex/blob/rust-v0.165.0/codex-rs/protocol/src/protocol.rs)
(`TokenUsage::tokens_in_context_window`, `TokenUsageInfo`). Generate
version-matched schemas with `codex app-server generate-json-schema --out <dir>`;
these are development evidence, not a build dependency. Initialization is separate
from an authenticated provider turn. See the [verification record](../../docs/plans/10-29-agent-adapter/codex-verification.md)
for historical results and current limitations.
