# minipi-codex

Native Codex App Server implementation behind `minipi-agent-protocol`. This crate
owns JSONL framing, request correlation, thread/turn/item identities, normalization,
native storage references and subprocess lifetime. It has no Pi or GPUI dependency.

## Integration and acceptance

Desktop registers Pi and Codex together. Backend owns project-default selection,
immutable session-to-agent bindings, model access and runtime dispatch. The UI
selects an agent before one of that agent's models. Changing agent from an existing
session opens a separate tab; it does not reinterpret that session's history.

This wiring is **not practical Codex/Pi parity acceptance**. The latest explicit
Codex suite ran **14 tests: all passed, none skipped**, including the installed
read-only persistent-thread initialization smoke (no model turn). The Backend
integration now waits for completed synchronization, explicitly releases the exact
runtime, and proves a later generation resumes the same descriptor and two-turn
history. The former five-second disposal assumption contradicted the application
lifetime contract; settlement can arrive while settings reads are still pending,
which deliberately does not arm automatic disposal. Real provider turns and
native Desktop acceptance remain open.

## Implemented source scope

- Installed-schema baseline: codex-cli **0.165.0**, `codex app-server --listen
  stdio://`, initialize/initialized, no `jsonrpc` request member.
- Persistent `thread/start`, public `thread/resume`, and bounded paginated
  `thread/items/list` hydration before buffered notifications are published.
- MiniPi-owned `<session>.codex.jsonl` descriptors/snapshots; no guessed private
  rollout paths. Atomic private writes, size/identity checks and separate descriptor
  and native `(codexHome, threadId)` claims survive through physical cleanup.
- Prompt/text deltas, exact-turn interruption, typed observed history and selection.
  Interrupted partials remain live evidence, not fabricated committed entries.
- Session-free model discovery, model/reasoning configuration and rename paths.
  Actual installed-server setting mutation still needs behavioral acceptance.
- Tool lifecycle/history normalization and bounded image-input encoding. These
  paths compile, but complete tool/image/provider acceptance is not established.
- Dedicated extension-reply channel for bounded single-request approval UI. Default
  Desktop policy remains read-only/never. Workspace-write policy negotiation and
  effective-policy validation are not finished; do not use the builder as proof
  of write/approval support. There is no automatic acceptance or policy escalation.

Unknown native data remains inspection evidence. Optional queue steering/follow-up,
queue custody, compaction, bash entrance and subagents are not declared supported.
Capability declarations do not replace the outstanding acceptance gates above.
No adapter code changes authentication, login or user configuration files.

## Process and receipt ownership

A readiness-driven worker owns protocol state and writes; a separate reaper owns
physical exit. Accepted requests reserve bounded terminal capacity and settle once
on response/refusal/disconnection. Startup retains the process handle before
waiting for initialization. Stop closes admission, settles requests, terminates
only the owned process group when needed and retains terminal evidence for poll.
Wait errors are not promoted into observed process exit. No queue-custody drain
proof is claimed. Native identity is never joined by labels, text or timestamps.

## Module routes

| Module | Responsibility |
| --- | --- |
| `src/lib.rs` | Captured configuration, profile, factory and registration |
| `src/catalog.rs` | Descriptor discovery/opening, source identity and model catalog |
| `src/storage.rs` | Descriptor validation, bounded snapshots and native claims |
| `src/protocol.rs`, `src/tools.rs` | Native items/events/history normalization |
| `src/runtime.rs` | Host admission, receipt/event queues, wake/drain and stop |
| `src/runtime/worker.rs` | Physical I/O, initialization/resume and native requests |
| `tests/app_server.rs` | Deterministic subprocess integration and process controls |
| `tests/backend_registration.rs` | Actual Backend projection and explicit-release/native-resume control |
| `tests/support/app-server.mjs` | Deterministic native peer; not provider evidence |

## Checks

```sh
cargo ck -p minipi-codex
cargo ckt -p minipi-codex
cargo nextest run -p minipi-codex --no-fail-fast --locked --offline
# Environment-dependent control, explicitly run when Codex is installed:
cargo nextest run -p minipi-codex --test app_server --run-ignored only \
  -E 'test(installed_codex_initializes_a_read_only_persistent_thread)'
```

Protocol reference: https://developers.openai.com/codex/app-server/ . Generate
version-matched schemas with `codex app-server generate-json-schema --out <dir>`;
these are development evidence, not a build dependency. Initialization is separate
from an authenticated provider turn. See the [verification record](../../docs/plans/10-29-agent-adapter/codex-verification.md)
for historical results and current limitations.
