# Implementation: agent-neutral flow

This records the integrated source and verification. The combined agent-neutral
refactor and attempt-stream repair passed the full workspace gate; installed
provider and native UI acceptance remain separate. See [final verification](verification.md).

| Scope | Status / source |
| --- | --- |
| Semantic contract and canonical host API | Implemented in [agent](../../../crates/agent-protocol/README.md); required start/send, typed responses, lossless launch/selection provenance |
| Real Pi profile/runtime/catalog/optional ports | Implemented in [Pi adapter](../../../crates/pi/src/agent.rs); native codecs and storage remain in Pi |
| Profile/factory/registry production composition | [Desktop registration](../../../apps/octarium-desktop/src/agents/registration.rs) captures the three real parts; Backend has no concrete default |
| Backend/UI dependency boundary | Pi removed from normal/build dependencies; explicit Pi dev fixtures remain; neutral shared test-support no longer imports Pi |
| Native admission policy | Catalog supplies file/opaque execution identities; generic shared claim/alias/inode/generation authority retained; legacy file scan delegated to Pi |
| Public Pi compatibility entrances | Removed; resources accept AgentEnvelope or local SessionEvent, extension replies use neutral answers |
| Locator and typed-selection rework | Unsupported SavedFile refused before opening/start; typed title/file projection retains stale/clear semantics |
| Architecture + non-Pi proof | [Dependency test](../../../crates/agent-protocol/tests/architecture.rs) and [real Owner flow](../../../crates/backend/src/app/backend_host/owner/tests/neutral.rs) implemented |
| Experimental pull API cleanup | Removed public next_batch/EventWaiter and readiness-only tests; bounded condition-variable backpressure, synchronized reap notification and enqueue wake remain |
| Child capture validation rework | Pi validates original native records before lossy hydration; malformed captures retain last-good history; complete 3502-entry ancestry remains supported |
| Deterministic local test fixtures | Idle/rebind jobs use controlled sequencing; Desktop native-menu keeps real owner/store/watchers with a neutral fake runtime, without external provider inference |
| Full workspace validation | Format, all-targets check, strict all-features Clippy, 2681 tests and 4 doctests passed; 3 existing native-evidence tests ignored |
| Native/provider acceptance | No new agent adapter or real-model/compositor acceptance claimed |

The non-Pi fake exercises registration -> actual Owner -> scoped ReservedRuntime,
saved opaque opening, prompt, shared opaque conflict before adapter start,
physical stop/release and successful retry on another host. It also proves an
unsupported explicit file cannot launch fresh while Pathless can. It sends only
semantic intents/events/results; no Pi wire helpers or transcript JSON are used.

[Typed projection](../../../crates/backend/src/backend/tests/projection_history/neutral_runtime.rs)
checks a response with no supplemental metadata: public title/file adoption,
stale generation/context rejection, explicit unnamed clear and absent-file
retention. Supplemental identity still fences malformed foreign replies.

Existing queue/custody tests retain original exact-generation, physical drain,
late response, deadline and no-port assertions. File admission keeps canonical
alias/inode and shared claim exclusion. Test fixtures convert through the Pi
adapter explicitly where they intentionally exercise native evidence. No wire
codec/helper was moved into agent, and no neutral reexport alias hides one.

## Scoped verification

During this integration, agent + Pi profile/catalog/runtime/resolution and the
architecture filter passed 31 tests. Backend scoped admission/catalog/projection/
instrumentation filters were run; final counts and exact commands are recorded in
`/tmp/octarium-agent-refactor/profile.md` and its check inventory, since the shared
tree continues through a parent final pass. The Desktop native-menu test exposed
a GPUI test-scheduler configuration issue; the Backend idle/rebind test exposed
uncontrolled test-job contention. Both fixtures have been repaired without
changing production watcher or release-validation behavior. Their original exact
tests plus the two controlled Busy regressions passed three concurrent rounds
(12 executions). Compilation includes Backend, Desktop, ui-sessions, ui-app and
shared fixture consumers. Full workspace validation is recorded separately below;
these scoped passes do not substitute for it.

The final strict workspace Clippy command passed with all targets and features
after boxing typed response events and cleaning integration lint. Original
response ownership, identity/correlation and adoption semantics remain covered by
the scoped runtime tests. No blanket lint suppression was added.

Intermediate failures were fixed by preserving legacy malformed-source error
codes, updating obsolete file-only fixture expectations, routing foreign native
liveness through the adapter, and making neutral test context/startup authority
match the real service. Assertion changes describe the intentionally removed
public compatibility entrance; existing receipt/generation/privacy assertions
remain.

The prior P0/P2-only status and unverified future-protocol tables are superseded.
Stop does not guarantee an Exited event, tool categories do not replace UI
rendering, and static subagent support does not bypass fresh command discovery.

## Final integration

The [attempt-stream repair](../../.archive/10-29-subagent-attempt-stream-fix/fix.md) is adapted
through the same neutral catalog and typed child evidence. Its optional exact
execution leaf participates in captured reads and cache identity. Pi validates
original native records before hydration at that leaf; Backend and UI do not
regain Pi codec dependencies. Bounded-live Source/Copy preserves all normalized
message blocks, including text after thinking, until canonical history arrives.

The final gate also includes the deterministic publication/recovery fixture,
real-watcher test scheduler configuration, and the exact syntax resource-table
exception in the architecture guard. Production Busy semantics and rejection of
ordinary implementation includes remain covered. Detailed results and manual
acceptance limits are in [verification.md](verification.md).
