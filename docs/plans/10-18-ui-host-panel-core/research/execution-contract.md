# C1 Execution Contract — 2026-10-18

## Authorization and Inputs

The user approved the latest final planning summary with “直接开始”. C1 is now
`in_progress`; C2–C4 remain queued planning children. Use the parent target tree,
design and migration map as authoritative. No further scope confirmation is
needed for the reviewed C1 work.

Repository: `/Users/texas/Workspace/minipi-ui`.
Branch: `feat/file-language-resources`.
HEAD: `e9843457cb025c9e89810c84e4d2248dd95dac5a`.
The actual baseline includes 662 dirty status entries and 1,004 captured file
entries. HEAD alone is not the implementation input.

Recovery packet:
`/var/folders/z1/x_q902n155vc8_nypm6nw_sc0000gn/T/minipi-ui-host-c1-0ppnwvef`.
It contains `source.tar.gz`, `baseline.json` (path hashes/modes), original raw
index, staged/unstaged binary patches and status. Raw index remained identical
through capture. Baseline Cargo.lock SHA256:
`a9f647b2067a03549f1378c2c854fec69b2aad5934ce5fc26581feb171d7c90f`.

Trellis activation initially degraded because it did not pick up PI_SESSION_ID.
Binding TRELLIS_CONTEXT_ID to that existing session ID persisted the C1 pointer
on the second invocation. Dispatches carry the exact active task path directly.
The recorded branch equals base_branch; no branch switch, PR or archive is
authorized by this implementation dispatch.

## Behavior Gap and Location

Generic retained Dock/registry/restore/close code currently lives in Workspace UI
and is tied to WorkspaceTabKey. A new page cannot use one independent generic
registration contract. The real seam is Workspace's `dock.rs`, `registration.rs`,
`dock/presentation.rs`, `dock/material.rs`, placeholder and snapshot code—not a
new wrapper around Application state. Source inspection shows their shared key,
exact registration and live-tree operations must migrate coherently.

## Topology and Resource Board

C1 is multi-seam: generic host extraction and feature adoption have separately
testable public contracts. Execute the following owners serially; there is one
writer per cwd and no managed clean-HEAD worktree over the dirty baseline.
Separate fresh contexts and durable handoffs provide staged ownership, not hard
filesystem isolation. No child may delegate further.

| Stage | Granted writes | Gate and durable handoff | Dependency |
| --- | --- | --- | --- |
| core | Framework core/fixtures/tests excluding Window; root Cargo manifests; Workspace generic host sources and necessary narrow facade exports | Framework/Workspace checks and original assertion mapping; `research/core-delivery.md` | Approved plan and baseline |
| consumers | Session/Terminal host.rs, necessary panel/lib exports, minimum App registration integration and integration tests | Focused real consumer behavior and checks; `research/consumer-delivery.md` | Reviewed core interface/handoff |
| integration | Only integration/import/manifest fixes needed to combine accepted outputs; no new feature behavior | Full C1 gates and `research/delivery.md` | Both component handoffs |
| check | Fresh Trellis review of the exact combined candidate; fixes only with explicit exclusive write handoff | Findings and actual verification receipts | Writer settled |

The user's later D4 instruction supersedes the original compatibility allowance:
do not build or maintain Workspace host API or request facades for awaiting
pages. Features directly adopt the concrete framework contract; original
unmigrated source may remain until its adoption stage, with final retirement
required. Persisted legacy payload codecs remain data translations. See
[the migration decision](./core-migration-no-compat.md).
Framework production code must not classify concrete feature kinds. Minor helper
splits inside an owner require a documented tree update; material contract/owner
changes return to the main session before code changes.

The main session owns acceptance and coordination records, captures evidence and
performs read-only preparation while a writer is active. It does not edit source
or run competing Cargo checks. The child owning validation is the sole Cargo
owner; inspect automatic analyzer jobs before gates without stopping unrelated
processes. Do not restore, stage, commit, push, switch branches or stash inputs.

## Reading and Validation

Each writer loads the curated C1 context and all parent/child artifacts. Read the
complete 88,353-byte UI guideline in bounded reads plus applicable quality,
directory, snapshot and shared thinking guides before product edits. Record full
read coverage. The failed pi-worker/docs helper's retired model is not evidence;
use available local source and locked dependency declarations.

Before core mutation, run attributable focused baseline checks (serial,
locked/offline, one Cargo owner) and retain original logs outside product source.
Do not broaden to unrelated B5 repairs. All listed parent/child behavior and
compatibility criteria remain required; a partial component is not C1 completion.

## Runtime Mapping and Escalation

Use native asynchronous `trellis-implement` children in fresh contexts; the
effective model currently inherits `openai/gpt-6.1-sol`. Native completion wakes
the main session; do not poll or spawn a replacement while status is unknown.
The main controller retains run IDs and answers native supervisor requests.
Relative bound output artifacts live in the native run store; task-local final
handoffs are approved durable evidence. Prompt scopes do not enforce sandboxing
or notification filtering. No additional manager agent is needed for serial C1.

Escalate an actual public-contract/ownership conflict, unavailable native tool,
unattributable concurrent source changes or beyond-scope baseline repair. Ordinary
implementation/test failures are repaired by their current owner. Before any
handoff retain exact changed paths, original test mapping, commands/exits/logs,
unresolved criteria and the next dependency. No native desktop acceptance is
inferred from virtual tests.
