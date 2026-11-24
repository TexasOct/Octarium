# octarium-agent-protocol

[Core index](../../docs/code-index/core/README.md)

Agent-neutral port contract: what Octarium needs from an agent, and nothing about
how a particular agent provides it. Implementations (Pi, native Codex and ACP) sit
below this crate and own their wire format, process model, storage layout and
version gates. The Backend live-session host depends on this vocabulary. Saved opening, captured history and dormant settings also use the neutral catalog.
Active subagent discovery/inspection/steering use the optional host port; passive
facts remain ordinary session events. Desktop injects registrations; Backend's
`AgentDirectory` owns agent access, project defaults and immutable session routing.

| Entry | Purpose |
| --- | --- |
| [Cargo.toml](Cargo.toml) | `octarium-agent-protocol`; headless domain/logging and semantic serde values |
| [src/lib.rs](src/lib.rs) | Module declarations, re-exports and the boundary rules |

## Module routes

| Source | Responsibility | Contract route |
| --- | --- | --- |
| [identity](src/identity.rs) | `AgentKey`, identity/version, `Generation`, opaque `NativeSessionRef` | [Agent adapter contract](../../docs/plans/10-29-agent-adapter/design.md) |
| [capability](src/capability.rs) | `Capability`, `AgentCapabilities` bitset, availability and refusal reasons | [Agent adapter contract](../../docs/plans/10-29-agent-adapter/design.md) |
| [model](src/model.rs) | Model identity, thinking levels, catalog and the product's selection values | [Session settings](../../docs/spec/sessions/session-settings-contract.md) |
| [intent](src/intent.rs) | Shared `SessionIntent`, semantic `operation()` identity, delivery modes, receipts and extension replies | [Queue control](../../docs/spec/sessions/queue-control-contract.md) |
| [event](src/event.rs), [response](src/response.rs), [observation](src/observation.rs) | Normalized events, correlated typed results, immutable producer logging identity | [Replay/projection boundary](../../docs/spec/architecture/pi-rpc-gui-contract.md) |
| [launch](src/launch.rs) | `AgentLaunchRequest`: workspace, captured storage root, resume handle, recorded selection/provenance and exact fresh-membership epoch | [Retained runtime owner](../../docs/spec/sessions/retained-runtime-owner-contract.md) |
| [error](src/error.rs) | Start, command, stop and catalog refusals in product terms | [Typed Backend API](../api/README.md), [service effects](../service/README.md) |
| [profile](src/profile.rs) | `AgentProfile`, capability/availability probe, tool presentation profile | [Agent adapter contract](../../docs/plans/10-29-agent-adapter/design.md) |
| [catalog](src/catalog.rs) | `AgentCatalog`: saved sessions, read-only openings, runtime-required history policy and offline model catalog | [Saved opening](../../docs/spec/sessions/saved-opening-history-contract.md) |
| [history](src/history.rs) | Optional bounded tail/older page source, opaque reader-bound continuations and input/work budgets | [Paging contract and Pi evidence](../../docs/plans/11-14-scroll-memory/pi-history-pages.md) |
| [runtime](src/runtime.rs) | `AgentRuntimeHost`: start/send/stop/poll, status, hidden cleanup responsibility, wake, optional custody and bounded/accounted poll | [Pi boundary](../../docs/spec/architecture/pi-rpc-gui-contract.md) |
| [custody](src/custody.rs) | Optional queue-response custody; absence keeps the conservative barrier | [Queue control](../../docs/spec/sessions/queue-control-contract.md) |
| [subagents](src/subagents.rs) | Optional `SubagentObserver` for agents declaring subagent support | [Subagent observation](../../docs/spec/sessions/subagent-observation-contract.md) |
| [registry](src/registry.rs) | `AgentRegistry`/`AgentFactory`: which implementations this build has | [Runtime composition](../../docs/spec/architecture/runtime-dependency-composition-contract.md) |

## Ports

The required traits carry the whole contract; the optional ports carry features
that must be absent for agents that do not have them.

| Port | State | Callers |
| --- | --- | --- |
| `AgentProfile` | static, `Arc`, `Send + Sync` | captured implementation facts, cached availability, descriptive tool categories |
| `AgentCatalog` | read-only, `Send + Sync`, worker threads | opening saved sessions, session list, model picker |
| `AgentRuntimeHost` | mutable, single writer, `Send` | session service: start/send/stop/poll |
| `BoundedPoll` | optional, reached through the host | opt-in source-record partial drain |
| `AccountedPoll` | optional, reached through the host, independent of `BoundedPoll` | opt-in source-record and source-byte partial drain with exact examined totals |
| `QueueCustody` | optional, reached through the host | queue-control drain proof |
| `SubagentObserver` | optional, reached through the host | fresh typed discovery, exact observation inspection, refresh and steering/probes |

`AgentRuntimeHost::start(AgentLaunchRequest)` and `send(SessionIntent) -> Receipt`
are the required authoritative entrypoints. Compositions forward the full request
and receipt; only the adapter or captured reservation authority may refuse a
native reference. Dialog replies use the dedicated receipt-less method.

`AgentProfile::workspace_reservation_input_policy` defaults to absent. Explicit
static policy supports cached, no-spawn reservation validation, not execution
authority. Product composition supplies Pi’s unbounded-by-this-policy text input
and Codex’s shared raw framed 64 KiB ceiling; it does not infer an image grant.
Images remain Unsupported until model-specific capability is verified. A
successful explicit catalog read is separate required evidence; these facts do
not start a runtime or provide an executor.

`AgentCatalog::requires_runtime_history` defaults to false. Implementations whose
native history load activates a conversation return true: discovery stays read-only,
opening does not load, and explicit reserved runtime admission owns activation and
correlated history bootstrap. An empty unattached history is not evidence of an
empty conversation. Retained history decoding remains adapter-owned.

`AgentCatalog::open_history_pages` optionally opens a bounded, non-activating
`HistoryPageSource`; unsupported adapters refuse rather than hydrate everything
and slice. A source pins one view, accepts opaque reader-bound older continuations,
and distinguishes reset/budget/oversized/unavailable from exhaustion. Domain
entries in a page are not full-history replacements or active-leaf evidence.
Opening and each read have separate validated input budgets; source bytes are not
heap bytes. `open_history_index` is a separate opt-in for worker-owned index
construction with its own source and record budgets; cheap `open_history_pages`
never builds one. Both preserve read-only source ownership. See the
[paging contract](../../docs/plans/11-14-scroll-memory/pi-history-pages.md).

`HistoryPageSource::saved_window` and `read_exact_history` are a separate,
default-refusing capability. They let a dormant saved session keep only a
provable tail resident while exact reads still materialize complete source
bytes; the default answers `Ok(None)`/`Unsupported`, so an adapter that only
offers a page source or an index is unaffected and keeps the full opening read.
The service attempts a window only for an already confirmed binding on an
adapter that supports an index, and treats refusal, budget pressure and
contention as choosing the compatibility path rather than as errors. `Codex`
serves history through public RPC and `ACP` only after an explicit runtime
activation; neither owns a stable offline revision to pin, so both stay on the
compatibility path until they define one.

`HistoryEntryUpdated` replaces source-owned evidence for an exact retained message
identity and parent. It cannot append a new row or advance cursor/leaf. Bounded
pre-bootstrap replacements survive stale history reads until confirmed. Producers
publish final replacements before exit evidence, rather than requiring a new read
after the runtime has stopped.

`AgentRuntimeHost::bounded_poll` is an additive, opt-in partial-drain port.
`BoundedPoll` counts source records examined, not envelopes, bytes, RSS or queue
space. Every examined record consumes the quota, including stale or rejected
records, and each deferred completion is its own record. `max_envelopes_per_record`
is a conservative normalization fanout (Pi: 2, because one tool record also emits
its presentation/output annotation); callers reserve
`max_records.saturating_mul(max_envelopes_per_record())` envelope slots. A batch
contains at most that many envelopes, and an odd spare slot cannot admit another
source record or split a pair. Implementations may not overread, run a hidden
unbounded drain, retain a remainder or truncate output.

`poll(0)` is a strict no-op before reaping, correlation or normalization. A
positive call may return empty when it examined only stale records while valid
records remain queued; that is not ordinary-poll emptiness, exhaustion or custody
proof. Consumers retain readiness and actively continue the bounded drain without
waiting for another wake. `poll_with_status` adds a conservative default for
implementations that have no exhaustion evidence: zero returns a default,
non-draining batch before `poll`, and every positive batch reports
`drained: false` regardless of output shape. `drained: true` means the
implementation observed its current source queues exhausted and its retained
completion output drained at some point during this call; it does not prove
producer join or perpetual quiescence, source commit, or consumer
`QueueCustody`. The required ordinary `poll` keeps its full-drain
contract. `None` means unsupported, never a silent fallback to unbounded poll
while claiming bounded operation. No production caller uses this port yet, and it
provides no byte/RSS limit, backpressure, progress guarantee or whole-queue
custody proof.

`AgentRuntimeHost::accounted_poll` is an independent optional port.
`AccountedPoll` bounds both the source records examined and the source bytes
admitted. Every removed record, including stale or rejected ones, consumes one
record unit and the original admission bytes its producer measured; locally
synthesized completion diagnostics charge the retained string bytes they carry.
A record's whole normalization fanout is returned as one batch within the
declared per-record envelope bound. An allowance smaller than the next record's
charge leaves it pending for a later call. Either zero allowance is a strict
no-op before reaping, correlation or normalization. `drained` requires an
actual empty observation, so refusal or exact depletion alone is insufficient.
`drained` stays a point-in-time observation; the actual producer join and
downstream custody remain separate. The byte charge bounds admitted source bytes
and says nothing about decoded heap size. The examined totals report exactly what
this call removed. Like `BoundedPoll`, `None` means unsupported, never a silent
fallback to unbounded poll, and the port provides no backpressure or progress
guarantee.

Queue custody has one entrypoint, `AgentRuntimeHost::queue_custody`. Pi and ACP
expose `Some`, while hosts without response protection return `None`. Backend requires
an acquired reservation before a destructive queue send; absence cannot admit
that send or prove an old flight drained. Physical producer join plus host poll
drain is separate from the accepted receipt and semantic command completion.
Consumers also account for extracted batches before adopting drain proof.
Host-managed queues additionally provide transaction-scoped dispatch holds and a
revision-bound, default-denied dispatch gate; neither response acknowledgement nor
physical exit alone grants automatic dispatch or proves semantic drain.
`QueueResume`/`ResumeQueue` is optional and distinct from steering or saved-session
resume. Exact `PromptDispatched` receipts identify original queued occurrences.

Optional `SessionSettingsFacts` describe session-discovered availability, input
policy, revision, additional options and primary-selector presentation without
changing command identities or persisted startup defaults. Absent facts preserve
legacy adapter behavior. Typed permission requests and decisions use their own
bounded, consumer-scoped channel, separate from extension dialogs. Live command
inventories carry revision and bounded optional `input_hint` metadata; hints are
presentation, never inserted arguments. Explicit prompt command targets retain
lease/inventory authority through queue and recovery.

## Delivery obligations

Observed from the Pi adapter and therefore required of every implementation.
The pump depends on these; they are not suggestions.

1. **Wake after enqueue.** An accepted event is drainable before the registered
   `AgentWake` runs, and the wake runs for every accepted event, including any
   terminal event that is enqueued. Coalescing is allowed; losing the last signal
   is not.
2. **No interval.** Peers never learn about an event by waiting out a timer. An
   empty `poll` means "nothing was pending", never "ask again later".
3. **`poll` drains, it never waits.**
4. **`stop` is bounded and blocking.** It runs off the UI thread and reports the
   physical stop attempt. Terminal I/O/exit delivery can remain pending for a
   subsequent drain, and a successful explicit stop can suppress `Exited`.
   The stop outcome never substitutes for a queue drain proof; exact-generation
   custody stays with the lifecycle owner.
5. **Reaping releases producers.** Undeliverable output is abandoned instead of
   blocking a reader thread forever.
6. **Start errors do not erase cleanup.** An adapter that spawns before returning
   a start error retains its own process/producer responsibility. A directory that
   rejects a returned generation retains the exact child and private custody until
   physical stop and drain are proven. `has_pending_cleanup` is a nonblocking,
   side-effect-free observation, independent of output exhaustion; wrappers
   forward it and multiplexers aggregate it. Empty or explicitly drained output
   cannot prove that hidden cleanup finished. Missing custody proof stays
   conservative, including across service retirement.

An optional `fresh_membership_epoch` requests a new launch for an existing exact
member, not a resume or a join of an already-running generation. The directory
rejects saved/confirmed source substitution and atomically confirms only a new
native binding for that epoch. A speculative process can exist before final
confirmation, but cannot receive the reserved Prompt before it. Rejection initiates
one bounded stop off the pump and retains cleanup; it does not imply a completed
physical stop.

## Composition and evidence

`AgentRegistry::registration` captures matching profile, catalog and factory.
`RuntimeDependencies::from_registration` requires the catalog needed by the local
product. `RuntimeDependencies::from_registry` captures the full directory;
Backend selects each session's immutable owner, independently of its project's
mutable new-session default. Backend and UI normal/build dependency graphs
exclude Pi and Codex, including the shared fixture library. Explicit Pi dev dependencies
exercise adapter fixtures and remain permitted; removing test-only Pi use is not
a goal of the production dependency contract. Shared fixture values still come
from their actual owners: message/history/activity facts from domain, and model
catalogs, recorded selections and observation metadata from this crate. Do not
route them through a concrete adapter's re-exports. The architecture integration test
checks those graphs. Dependency direction is `Backend -> agent-protocol <- adapter`;
Desktop composes both sides, never an agent-to-concrete-implementation dependency.

Catalog admission interprets native resume references through `execution_source`.
Backend keeps shared claim exclusion and canonical file/inode checks; Pi decodes
its own bounded native prefix through `source_identity`. Opaque sources use a
catalog-supplied conflict identity and pass unchanged to the host. The separate
file-only compatibility admission delegates native candidate selection through
`execution_file`; it does not claim support for opaque references. An explicit
SavedFile that `native_ref` cannot adapt returns Unsupported, never a fresh start.

The non-Pi Owner regression exercises saved opaque opening, shared-key conflict,
prompt, physical stop, reservation release/retry and explicit Pathless fresh
start without a Pi codec. The typed-selection regression exercises summary
projection and stale-context/generation fencing without supplemental metadata.

Tool categories and invocation presentation use domain's `ToolPresentation`.
Concrete adapters own their tool vocabulary, argument summaries, targets, command
input and typed output. The UI maps neutral categories to localized labels/icons;
it does not maintain agent tool-name lists or decode native arguments/results.
Presentation annotations never prove execution, completion or capability support.
Concrete implementations also normalize message and execution states before
publishing events. Domain applies those explicit states; UI renders them without
native-key, tool-name, result-presence or conversation-phase outcome inference.
Hook observations use a distinct neutral state/retention model, not tool completion
or approval authority.
Static capability presence describes an implemented feature/port; active extension
controls still require fresh per-session discovery. Codex's bounded typed approval
channel is separate from execution policy. Codex now requests bounded
workspace-write/never by default, with an explicit read-only opt-out and returned
policy validation. This does not grant automatic approval or unrestricted access;
see the [adapter's current verification limits](../codex/README.md).

Earlier cross-agent protocol tables and ACP recommendations were unverified and
have been withdrawn. The [Codex adapter](../codex/README.md) now supplies a bounded
App Server implementation and actual Backend injection proof, with installed
0.165.0 initialization evidence. Desktop registers both agents and exposes the
agent-first picker. Its exact-release/native-resume Backend control and installed
initialization smoke pass. That wiring is not full second-agent acceptance: real
provider turns, settings/tool/image/approval acceptance and native Desktop behavior
remain separate gates. The [ACP adapter](../acp/README.md) uses these neutral
ports and owns its SDK process, configuration, permissions and known-unsent FIFO;
no ACP wire type or inferred process model enters this crate. Its deterministic
integration evidence is not real-provider or native Desktop acceptance.

## Rules

- Nothing here defines a wire command, event tag, JSONL shape, CLI flag, storage
  path or product version of a specific agent. `SessionIntent::operation()`
  supplies the shared operation identity; `name()` delegates to its stable
  compatibility label. Those labels are not native verbs: each adapter must
  encode its commands and retain native response correlation separately.
- Product values come from `octarium-domain`; this crate adds transport vocabulary
  around them only.
- Declaring a capability is a promise. Absence must be refused with
  `AgentCommandError::Unsupported`, never silently ignored. Backend checks the
  captured profile before optional intents or dedicated extension replies reach
  transport. `ReadThinkingLevels` and `SetThinking` both require `ThinkingLevels`.
  Direct hosts without a profile retain adapter-owned refusal and the historical
  model/thinking bootstrap contract, not a claim of full capability support.
- Prompt text at the Backend-to-host seam is outer-whitespace-trimmed; the
  original draft/recovery value stays with Backend. Adapters preserve delivered
  text and image data/MIME in normalized User/Text/Image blocks. Raw native
  evidence must never be necessary to retire accepted attachment ownership.
- `AgentCatalog` owns storage layout; callers retain its `NativeSessionRef`
  unchanged through discovery, hydration and launch. Explicit pathless opening
  overrides discovered handles. Captured history validates identity/workspace
  against supplied bytes; Backend keeps containment, fingerprints and read budgets.
  Child-history decoding accepts an optional exact ancestry boundary. None keeps
  default selection; unsupported explicit boundaries must return Unsupported,
  never silently follow a later source tail. The boundary grants no read authority.
- No async variant of the live-session port exists. Production uses enqueue wake
  and one-shot nonwaiting drain; it never awaits readiness under the writer lock.

## Scoped checks

```sh
cargo ck -p octarium-agent-protocol
cargo ckt -p octarium-agent-protocol
cargo nextest run -p octarium-agent-protocol --lib
```
