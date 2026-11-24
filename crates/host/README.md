# octarium-host

[Core index](../../docs/code-index/core/README.md)

Composition of one local host process: `LocalBackendOwner`, `RuntimeDependencies`,
`StartupConfig`, workspace acquisition and admission, execution reservations,
rebind and shutdown. The host composes the state machine in
[`octarium-service`](../service/README.md) and the session cluster in
[`octarium-sessions`](../sessions/README.md) without owning either. Nothing here
knows about GPUI, the desktop, PTYs or Git.

| Entry | Purpose |
| --- | --- |
| [Cargo.toml](Cargo.toml) | Package `octarium-host`; service, sessions and store composition, `test-support` feature |
| [src/lib.rs](src/lib.rs) | `LocalBackendHost`/`LocalBackendOwner` re-exports, `StartupConfig`, `AppServices` and the desktop activation helpers |
| [backend_host](src/backend_host.rs) | One stable local identity, split-store activation, the host worker and shutdown |
| [config](src/config.rs) | Process configuration captured before the window's services are built |
| [services](src/services.rs) | `AppServices` constructed once per window and the shutdown deadline |
| [execution_reservations](src/execution_reservations.rs) | Shared execution claims that survive handle drop and failed startup |

## Module routes

| Source | Responsibility | Contract route |
| --- | --- | --- |
| [backend_host](src/backend_host.rs), [services](src/services.rs), [config](src/config.rs) | Startup configuration, split-store construction and captured runtime policy | [Runtime composition](../../docs/spec/architecture/runtime-dependency-composition-contract.md) |
| [binding](src/backend_host/binding.rs), [runtime_dependencies](src/backend_host/runtime_dependencies.rs) | Staged host replacement/recovery and the lazy injected adapter/offline reader | [Host binding](../../docs/spec/workspace/workspace-switch-contract.md#headless-workspace-host-binding-after-independent-repair-pass), [runtime composition](../../docs/spec/architecture/runtime-dependency-composition-contract.md) |
| [owner](src/backend_host/owner.rs), [reserved forwarding](src/backend_host/owner/provisioning.rs), [execution](src/backend_host/execution.rs) | Application-owned workspace slots, consuming attached/fresh reserved-prompt forwarding and shared execution admission | [Workspace policy/status](../../docs/spec/workspace/workspace-switch-contract.md) |
| [execution_reservations](src/execution_reservations.rs) | Separate reservation seam; its source records that `RuntimeService` start/send paths are not wired to it yet | [Ownership boundaries](../../docs/spec/architecture/directory-structure.md) |

`LocalBackendOwner::project_settings_reader` exposes the captured session-free SDK
reader restricted to registered project roots. Call it off the foreground thread;
it does not acquire a workspace slot, construct a runtime, or register a session.
The UI/desktop caller owns asynchronous request/page identity and publication.
`project_agent_settings_reader` is side-effect-free; `project_agent_selection` is
a separate explicit durable mutation. Workspace-scoped `Query::ProjectAgentSettings`
runs through retained background opening producers, never on the event pump.

The `octarium-local-backend` owner thread is wake-driven: request admission
(every queue sharing the service's `RequestSequence`), runtime events and
shutdown raise one coalescing generation, and the wait is bounded by the
worker's own next deadline (preparation probes, read-registry refresh) or a
50 ms cap. An idle workspace host therefore sleeps instead of pumping every few
milliseconds; admission is notified after the request is already queued, so no
wake can be lost, and a refused admission never notifies.

`LocalBackendOwner::workspace_reservation_preflight` captures the directory’s
bounded cached project settings and static, default-denied product input policy.
Validation never discovers models, spawns a runtime, acquires a workspace or
provides an executor. An owner without an injected directory refuses without SDK
reads or registry mutations. This reservation preflight is distinct from the
existing execution-reservation seam above, which remains unwired to start/send.

`LocalBackendOwner::dispatch_reserved_prompt` consumes a newly won store dispatch
slot and forwards it only through the exact retained acquisition, ready host and
already-attached lease/opening incarnation. It does not acquire, open, start, arm
or retry; failed, missing, retired and transitioning slots refuse without creating
a replacement. The service retains original request custody and completes its
observer only on the matching native Prompt ACK. It returns the service-issued
private proof; downstream daemon execution consumes its original-adapter recorder
and durably commits historical evidence before success. Host forwarding itself
neither writes the ACK nor settles the client draft. `LocalBackendOwner::start_reserved_prompt`
uses the same exact acquisition/host guards and forwards the consuming winner to
the service-owned fresh Pathless continuation instead of requiring an attached
lease. The daemon Execute route uses this fresh forwarding; neither forwarding
method creates an acquisition or owns a second startup state machine. UI Send is
not connected. Admission retirement notifies uncertainty but does not manufacture
semantic settlement or force a stop. Exact release and physical drain remain
separate from that observer result.

## Bounded draining

`BoxedRuntimeAdapter` forwards `AgentRuntimeHost::bounded_poll` unchanged to the
captured adapter. `ReservedRuntime` probes the inner port when a caller acquires
it, refuses absence and a zero fanout, captures the reported
`max_envelopes_per_record`, and then forwards positive source-record quotas.
`poll_with_status(0)` is a local no-op before any inner poll, status read or
claim cleanup and returns the conservative default. A positive call forwards the
inner explicit exhaustion status and releases drained execution claims once,
exactly like the ordinary `poll`, without filtering envelopes by claim, generation
or `can_deliver`. The boxed adapter forwards that status rather than inferring it
from batch shape or emptiness. Availability and fanout are re-read on every acquisition rather
than cached across lifecycle mutations. Bounded service polling remains opt-in;
the port contract lives in the [agent protocol](../agent-protocol/README.md).

Both wrappers also forward `has_pending_cleanup` independently of output or claim
exhaustion. Failed-start child custody can outlive the returned start error, with
no attached session for the caller to inspect. The service keeps retirement and
cleanup polling eligible until that owner reports completion; neither an empty
batch nor `drained: true` releases this responsibility.

The boxed adapter also delegates `accounted_poll` directly. The reserved
adapter captures its fanout independently of the count-only port and returns
the default batch on either zero allowance. On a positive call it forwards
both allowances and the whole result, including any `contract_violation`.
It then releases claims once based on the inner runtime's `NotRunning` status.

## Rules

`octarium-host` must not depend on `octarium-backend`, `octarium-ui-*`, the apps or
GPUI, and it owns no PTY or Git behavior. The host composes scoped file-draft
storage during generation activation/rebind, but does not own composer drafts
or pass a session-draft adapter through replacement candidates. The client shell
injects `octarium_api::SessionDraftPersistence` into its session controller.

The state machine and the session cluster stay in their own crates: the host
composes `octarium-service` and `octarium-sessions` and reaches them through their
public API, never by moving their modules back.

Internal aliases (`pub(crate) use octarium_service as backend;` and friends) keep
moved call sites readable; none of them is a public facade, and consumers outside
this crate import `octarium_service`, `octarium_sessions` or `octarium_store` directly.

A moved module is not re-exported from `crates/backend`. Callers import
`octarium_host::…` directly.

## Tests

| Entry | What to inspect |
| --- | --- |
| [host tests](src/backend_host/tests.rs), [idle](src/backend_host/tests/idle.rs) | Stable local identity, activation and idle retirement |
| [binding tests](src/backend_host/binding/tests.rs) | Staged replacement and rebind through [candidate admission](src/backend_host/binding/tests/candidate_admission.rs), [commit admission](src/backend_host/binding/tests/commit_admission.rs), [controlled runtime](src/backend_host/binding/tests/controlled_runtime.rs), [host switching](src/backend_host/binding/tests/host_switching.rs), [recovery](src/backend_host/binding/tests/recovery.rs), [release retirement](src/backend_host/binding/tests/release_retirement.rs) and [validation lifecycle](src/backend_host/binding/tests/validation_lifecycle.rs) |
| [runtime dependency tests](src/backend_host/binding/tests/runtime_dependencies.rs), [lazy policy](src/backend_host/runtime_dependencies/tests.rs) | Captured adapter/offline-reader policy and its lazy construction |
| [owner tests](src/backend_host/owner/tests.rs), [neutral cases](src/backend_host/owner/tests/neutral.rs), [reserved forwarding](src/backend_host/owner/tests/provisioning.rs) | Workspace slots, exact consuming dispatch admission, native-response custody, explicit release/drain and shutdown polling |
| [execution tests](src/backend_host/execution/tests.rs) | Shared execution admission across retained workspaces |
| [bounded and accounted poll tests](src/backend_host/runtime_dependencies/tests/bounded_poll.rs), [reserved runtime poll tests](src/backend_host/execution/tests/bounded_poll.rs) | Boxed forwarding, fanout capture, zero guard and release parity through the actual wrappers |
| [failed-start cleanup](src/backend_host/runtime_dependencies/tests/cleanup.rs) | Real directory, boxed/reserved wrappers and service retirement across legacy/bounded polling; physical stop and custody drain are independent |
| [reservation tests](src/execution_reservations/tests.rs), [startup](src/execution_reservations/tests/startup.rs) | Claims surviving handle drop and failed startup |
| [services tests](src/services/tests.rs), [configured](src/services/tests/configured.rs), [runtime dependencies](src/services/tests/runtime_dependencies.rs) | Store/service composition and configured runtime capture |
| [test support](src/test_support.rs) | Deterministic `RuntimeAdapter`, event injection and the isolated split store the cases start from |

## Checks

Scoped commands run from the repository root:

```sh
cargo ck -p octarium-host
cargo ckt -p octarium-host
cargo nextest run -p octarium-host
```

The lib suite shares one durable registry inside the process: under plain
`cargo test` it must run serially (`cargo test -p octarium-host --lib -- --
--test-threads=1`). nextest's per-test process isolation needs no extra flag —
that is why the two commands can disagree on the same tree.

Feature and lint gates:

```sh
cargo ck -p octarium-host --features test-support
cargo clippy -p octarium-host --all-targets --all-features --locked --offline -- -D warnings
cargo fmt -p octarium-host
```
