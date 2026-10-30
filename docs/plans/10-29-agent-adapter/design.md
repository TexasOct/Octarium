# Design: agent-neutral flow

Desktop selects an `AgentRegistration` from `AgentRegistry` and captures its real
profile, catalog and per-host factory in `RuntimeDependencies`. Pi is the only
shipped implementation. Backend and UI production dependency graphs exclude Pi;
explicit dev dependencies retain deliberate adapter fixtures. The shared fixture
library uses neutral requests and requires an injected catalog.

| Owner | Responsibility |
| --- | --- |
| [agent](../../../crates/agent/README.md) | Semantic identity, capabilities, intents/results, launch, profile/registry/factory and ports |
| [Pi adapter](../../../crates/pi/src/agent.rs) | Native wire/process/storage/version policy and actual registration |
| [desktop](../../../apps/minipi-desktop/src/composition/agent.rs) | Choose and inject the registered implementation |
| [Backend](../../../crates/backend/README.md#agent-dependency-boundary) | Original receipts, exact generations, saved openings, reservations and lifecycle scheduling |
| Domain / API / UI | Normalized product facts, public service requests and retained presentation |

The Rust dependency direction is `Backend -> minipi-agent <- adapter`, with
Desktop selecting and injecting a registration. The logical runtime path is
Backend → agent port → the chosen implementation. Test-only adapter dependencies
remain explicitly permitted; production neutrality does not require deleting
native codec/process integration tests.

## Port contracts

`AgentProfile` is immutable and Send + Sync. Identity/availability reads use only
cached facts: no Node probe on the UI thread. Unprobed is Unknown; incompatible
is a distinct cached refusal from missing installation. Static capabilities
indicate implemented ports/features; active extension commands additionally need
fresh per-session discovery. Approvals remain undeclared because there is no
implemented approval channel. Tool categories remain descriptive and do not
replace existing argument-specific UI rendering.

`AgentCatalog` owns native sources, offline models and history interpretation.
`execution_source` validates adapter ownership and supplies a conflict identity.
Opaque references pass unchanged to `AgentRuntimeHost::start`. Generic reservations
retain cross-host claim exclusion, generations and cleanup; file policies also
retain canonical alias/inode exclusion and validate bounded captured prefixes
through the catalog. Pi alone interprets native session headers. The independent
legacy reservation helper remains file-only and delegates candidate selection to
`execution_file`. Explicit unsupported SavedFile is an error; Pathless alone
selects fresh opening. Catalog opening success does not itself grant execution.

`AgentRuntimeHost` requires `start(AgentLaunchRequest)` and
`send(SessionIntent) -> Receipt`. Boxed/Reserved compositions forward complete
requests/receipts. Typed results preserve independently validated supplemental
identity on malformed responses. Valid typed selection supplies summary name/file
without requiring duplicate metadata, fenced by generation and settings context.
An absent confirmed name clears; an absent file retains prior knowledge.

Backend validates declared optional capabilities before every typed-intent send
and dedicated extension reply. Rename, attached setters and queued-prompt product
admission also refuse unsupported work before startup or payload mutation.
Unsupported remains a typed refusal, never a fabricated startup failure. Hosts
without an injected profile keep legacy adapter-owned refusal and mandatory
model/thinking bootstrap behavior; this is not advertised full support.

A registered agent without ThinkingLevels skips thinking reads and completes
that optional synchronization obligation without a synthetic value. ModelSwitch
or ThinkingLevels still requires effective model confirmation. Dormant model
selection is separate from live ModelSwitch and may use a catalog model without
reasoning metadata. Identity, settings-context and exact-generation fences remain.

Delivered prompt text is outer-whitespace-trimmed by Backend; original drafts and
recovery bytes stay retained. Consumption uses normalized user text/image blocks,
never Pi's native raw JSON. Unrecognized/incomplete content proves nothing.

Domain projection consumes adapter-supplied title eligibility, context usage,
retry numbers, streaming slot indices, direct-command identity and unknown-event
metadata. It never decodes native keys from raw evidence. Ordinary history/live
reconciliation defaults to exact-source equality; only source-authorized saved
wrappers allow normalized semantic matching. Pi owns its wrapper tags and usage
arithmetic, including tolerant absent fields and checked-overflow fallback.

`QueueCustody` and `SubagentObserver` are optional host ports. None never proves
physical drain or allows destructive queue control. Passive subagent facts stay
separate from active inspection/steering and their hidden receipts.

## Delivery and stop

1. An accepted event is drainable before its enqueue wake runs. Every accepted
   event, including any enqueued terminal event, signals the consumer.
2. Production uses one-shot nonwaiting drain; no polling interval or readiness
   future is required by the port.
3. Backpressure uses the existing bounded queue and condition variable. Reaping
   releases blocked producers, with queue-lock synchronization around notification.
4. Stop is bounded, blocking and runs off the foreground thread. It reports the
   physical attempt; successful explicit stop may suppress `Exited`. Neither a
   transport receipt, timeout nor a stop result replaces physical queue-drain
   proof. Exact-generation custody and extracted-batch accounting remain retained.

The prior claim that stop always produces a terminal event was incorrect and is
withdrawn. Experimental public `next_batch` / `EventWaiter` were removed: they had
no Backend production consumer and did not account for silent process exit or
multiple waiting consumers. The queue/backpressure implementation and production
enqueue wake remain intact.

## Future protocols

The user asked to retain the protocol discussion for later while completing this
refactor first. The recorded direction is to keep Pi's native RPC, investigate
Codex App Server as the native Codex integration, and compare Claude Agent SDK
with an ACP adapter for Claude Code. ACP remains a candidate shared integration
layer; native interfaces remain candidates when agent-specific features matter.
This is a deferred implementation direction, not an accepted compatibility matrix.

The earlier comparison overclaimed Codex/Claude process lifetimes, approvals, ACP
steering/compaction and an exact ACP load/resume mapping. Those details were not
independently verified against installed versions in this implementation stage.
A future adapter needs authoritative versioned evidence and an actual protocol
exercise before its capabilities or lifecycle can extend this contract. No new
adapter, async port, approval flow or turn-scoped process model is added here.
