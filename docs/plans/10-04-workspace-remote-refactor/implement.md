# Parent execution and integration plan

## Planning state

The parent remains `planning` as the roadmap/integration owner. The structural
child is archived with qualified acceptance and native gaps; Backend extraction
is `completed` by user acceptance of B1–B5; see the
[archived PRD](../../../.archive/10-04-extract-backend-capabilities/prd.md#acceptance-criteria).
Four remote children remain planning. Do not restart the
delivered structural migration or create a duplicate Backend task.

The [2026-10-15 supplement](research/modular-multi-agent-direction.md) records the
proposed logic/UI extraction and multi-Agent seam. Review the second-Agent choice,
neutral contracts, ownership and migration gates before changing implementation
scope. The wave/checklist tables below preserve the original roadmap; unchecked
historical planning steps are not evidence that their delivered child is absent.
Parent AC1–AC8 remain open, including inherited native and final remote acceptance.

## Ordered deliverables

| Order | Child | Start condition | Parent acceptance |
| --- | --- | --- | --- |
| 1 | `10-04-split-cargo-workspace` | Fresh baseline, first-stage review, curated contexts | R1-R4/R9 and AC1-AC2 |
| 2 | `10-04-extract-backend-capabilities` | Child 1 accepted; API/lifetime choices reviewed | R2/R4/R5/R7 and AC3 |
| 3 | `10-04-define-remote-protocol` | Child 2 accepted; wire/auth/recovery decisions resolved | R5-R8 and protocol portion of AC4-AC5 |
| 4 | `10-04-implement-remote-tcp-host` | Children 2-3 accepted | R5-R7 and TCP portion of AC4-AC5 |
| 5 | `10-04-add-quic-recovery` | Child 4 accepted | QUIC/recovery portion of AC4-AC5 |
| 6 | `10-04-ssh-host-bootstrap` | Child 4's distributable binary/readiness contract accepted | R8 and AC6 |

Child 6 may proceed alongside child 5 once their shared identity/readiness contract is fixed. Parent/child links do not enforce dependencies; these start conditions are repeated in each child.

## Delivery waves and dispatch units

The tables in each child's `implement.md` are the dependency map. Each row has a unique package ID, immediate prerequisites, a write owner and an observable gate. A prerequisite means integrated and checked against accepted inputs, not merely that a worker has returned. `I` is the integration owner; other role names designate scoped workers and are assigned at dispatch time. All roles currently report to task assignee TexasOct.

| Wave | Ready work packages | Parallel combination | Integration/acceptance condition |
| --- | --- | --- | --- |
| W0 | A0-S, then A0-M / A0-T | Source/resource inventory and baseline test inventory after the live snapshot | I accepts A0-G after both inventories and overlapping-task handoff |
| W1 | A1-R, then A2-D | Serial workspace root and domain/theme identity preparation | Compiling temporary desktop and accepted domain seam |
| W2 | A2-P / A3-L; then A3-B | Pi and i18n move concurrently; backend may start when Pi passes even if i18n is still running | I serializes root/facade changes; A4-U waits for both backend and i18n |
| W3 | A4-U, then A5-C / A5-N | UI relocation is serial; read-only static and native reviews can overlap using separate snapshots | A5-G accepts the complete six-package workspace |
| W4 | B0-A, then B1-E / B1-M, then B2-L | Execution owner and metadata/storage implementation after the API/local-policy contract | Local adapter, migration activation and UI lifecycle handoff integrated by I |
| W5 | B3-S / B3-F, then B4-W | Sessions UI and files UI after accepted local adapter/feature handles | Workspace/dock/shell follows both; B5-G accepts all backend/UI capabilities |
| W6 | P0-C, then P1-S / P1-F / P1-C | Session/recovery schema, file/workspace schema and framing/codec | P2-I integrates mappings/fixtures; P3-G accepts the whole protocol |
| W7 | T0-C, then T1-T / T1-S / T1-C | TCP adapter, server and RemoteBackend using accepted seams and scoped doubles | T2-I joins real transport/desktop; T3-G accepts TCP plus distributable/readiness contract |
| W8-Q | Q0-C, then Q1-T / Q1-H, then Q2-I | QUIC adapter and conformance harness after QUIC decisions | Q3-G accepts both transports; shared registration changes are serialized by I |
| W8-S | S0-C, then S1-H / S1-I, then S2-E, then S3-I | SSH trust/probe and installer after deployment decisions; W8-S overlaps W8-Q | S4-G accepts SSH TCP setup independently of QUIC |
| W9 | F0-G | Parent integration after Q3-G and S4-G | Combined local/TCP/QUIC/SSH acceptance, including direct QUIC after setup |

Each child start still requires its own reviewed plan and approval. The wave table gives eligibility, not automatic authorization. Later public API, protocol, trust, retention and deployment choices stay unresolved until their documented review gates. Do not implement later children while A5-G is incomplete.

### Parent work package

| ID | Depends on | Owner and write scope | Gate |
| --- | --- | --- | --- |
| F0-G | Q3-G, S4-G | I: final registration corrections, live specs, parent acceptance evidence | All AC1-AC8; full integrated local and remote suites, SSH setup followed by direct QUIC, native checks and unavailable-platform accounting |

## Shared files, dispatch and merge order

Follow [parallel ownership contract](research/parallel-work-map.md) before dispatch. I serializes workspace/member manifests, Cargo.lock, public facade registrations, accepted API/wire changes and shared shell/profile/lifecycle wiring. A worker owns both source and destination paths during a move; relinquish them only after integration. Lease existing Markdown/session-opening writers' paths before A0-G and recheck the lease before moving their trees.

Within a parallel set, accept and integrate the first ready package when its own prerequisites pass. Register its exports/dependencies under I before validating; start a dependent package immediately when its inputs are stable. Only a row that consumes all branches waits for all of them. Root-wide build/fmt/check/review uses a frozen assembled snapshot. No checker mutates sources while implement workers write them.

Merge order is A1-R, A2-D, ready A2-P/A3-L, A3-B, A4-U, A5-G; then B0-A, ready B1-E/B1-M, B2-L, ready B3-S/B3-F, B4-W, B5-G; then P0-C, ready P1 packages, P2-I, P3-G; then T0-C, ready T1 packages, T2-I, T3-G. Q and S packages follow their independent tables; I serializes Q2-I/S3-I shared registrations and rechecks the composed tree before F0-G. Do not wait for a slower independent branch merely to match the table's display order.

If a public seam changes, pause its consumers, revise the owning design and context, and rebase/check every affected package before resuming. Failed packages block only their dependents; completed independent work remains available for integration. Rollback removes exact task-owned edits from the accepted live snapshot. Preserve concurrent staging, user data and active executions; any partial runtime teardown remains an observable failure.

## Checklist

- [ ] Confirm the first child meets planning convergence and receives implementation approval.
- [ ] Assign I and scoped worker roles, accept exact path leases and record input snapshots for each dispatched package.
- [ ] Recheck overlapping Markdown/session work and preserve the actual dirty baseline.
- [ ] Implement child 1 through compiling checkpoints, then review its complete scope.
- [ ] Update source-backed specs and prepare only child-owned commits after verification.
- [ ] Refresh child 2 artifacts from the delivered workspace before implementation review.
- [ ] Resolve the named later-stage decisions when their prerequisite evidence exists.
- [ ] Deliver each later child with its own tests and review; do not substitute the roadmap for implementation evidence.
- [ ] Run cross-transport and desktop/server integration acceptance after all applicable children pass.
- [ ] Verify the work-package DAG and every branch gate before accepting AC8; preserve failure and rollback evidence.
- [ ] Archive children independently only when their acceptance is complete; archive this parent after final integration evidence.

## Final integration evidence

Collect local-regression evidence, member/target/dependency inventories, headless server checks, TCP/QUIC conformance, authentication and trust rejection, replay/resync/unknown-outcome behavior, file-save conflict handling, shutdown/lifetime tests, SSH install/upgrade rollback, and native desktop interaction evidence.

Each execution log records source revision, environment, command, exit status, and unavailable checks. The planning delivery runs task/artifact validation only; commands listed in children are planned future checks.
