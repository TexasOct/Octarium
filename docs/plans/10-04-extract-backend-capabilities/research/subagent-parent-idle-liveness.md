# Keep a started Session runtime alive until explicit closure

## Authorized behavior

The user explicitly requested implementation after the lifetime analysis, then
specified the simpler policy: once a Session starts, keep its runtime alive
unless the user closes it. This instruction supersedes the earlier proposal
to condition retirement on visible subagent state.

Main-turn completion, provider error and quiet time must never automatically
dispose a healthy started Pi runtime. This covers live descendants, waiting
supervisor work and pending notifier/wake state without inferring liveness
from an incomplete widget. Keep the prior continued-message recovery and
settings-uncertainty protections intact. Unexpected process exits remain
recoverable; the policy does not make an exited process immortal.

## Change boundary

At the entry baseline, production maintenance in ui/shell/background.rs invoked
the legacy controller's automatic tick_idle. Remove the production automatic
retirement scheduling, including the unused grace constant. A minimal
controller cfg/test adjustment may retain the old injected idle-stop recovery
test seam without retaining a production caller. Add behavior regression
coverage through the actual production maintenance/test seam.

Expected source boundary: ui/shell/background.rs, controller/runtime.rs or
projection.rs only if necessary, plus additive controller/shell tests and
minimal test fixture support. Preserve all concurrent bytes outside these
changes. Inspect other automatic release callers and workspace selection to
ensure the claim is honest; contact supervisor if ordinary navigation needs
a larger owning-lifetime refactor.

Do not change public ConversationState::is_idle or typed Backend lifecycle
semantics, alter the widget wire schema or edit installed Pi/extensions. Keep
explicit close, confirmed workspace teardown, quarantine/identity and exact
stop ownership safeguards. Ordinary navigation is not itself a user Session
close; do not claim protection across it without checking the actual owner.
Preserve all other dirty work, index and original assertions. No staging,
unstaging, commit, task archive, app restart or live prompt is authorized here.

## Earlier liveness analysis

Installed pi-subagents 0.77.0 publishes
`pi-subagents.async-status-snapshot` version 1 on `subagent-async`, prefixed by
`PI_SUBAGENT_ASYNC_JSON:`. The decoded neutral model is in
`minipi-domain/src/session/subagents.rs`; the Pi decoder owns wire validation.

`queued` and `running` are live. `complete`, `failed`, `partial`, `paused`,
`stopped` and `rejected` are terminal in this installed extension. Attention
such as `needs_attention` is activity metadata on a running node, not a new
lifecycle enum. Recurse through children even when a workflow parent is
terminal. Host monitor nodes already map their state into the same public
enum. Never infer liveness from labels or prose.

Truncation can hide descendants or entire runs. The persistent runtime policy
does not need to decide whether omitted rows hide live work.

`Snapshot(None)` is widget retraction. Malformed snapshots follow the existing
decoder diagnostic/clear contract. Neither stale/foreign/rejected events nor
history-only data may adopt current-generation liveness or reset another
session's idle timer.

## Runtime and notification ownership

Production maintenance continues draining events, deadlines and startup/retry
work, but it must not schedule stop merely because the parent is quiet. Do not
replace the old five-second grace with a longer timer or a snapshot predicate.
Terminal, empty, missing or malformed status widgets also do not authorize an
automatic stop.

The extension's richer pi-web registry is
`@agegr/pi-web/session-liveness/v1`. MiniPi does not expose that registry in its
RPC host, and private notifier-only queues and accepted wake prompts are not
public snapshot fields. Removing automatic idle disposal avoids requiring that
bridge for lifetime protection. It does not add a new notification/control
implementation or prove native delivery.

## Acceptance and verification

- Actual production maintenance keeps an attached healthy runtime alive after
  settlement/provider error and arbitrarily long quiet periods.
- Running, queued, attention, nested and terminal/empty/missing snapshot states
  do not change this lifetime policy. No snapshot-derived stop gate is added.
- A later prompt reuses the same generation, without an unnecessary restart.
- Explicit user close still performs exact cleanup. Close cancellation,
  workspace/identity safeguards and unexpected exit recovery remain intact.
- Check real additional disposal paths, including workspace selection, before
  claiming all lifetime triggers are covered.
- Preserve every original test. Obtain a compiled behavioral red before the
  production fix, then focused green and full controller/composer/shell/
  architecture, all-target compiler, strict library Clippy and scoped formatting.
- Run locked/offline Cargo serially with -j1 and test-threads=1. Capture complete
  source/build bytes/hashes before and after final independent verification;
  keep source drift and previous failed receipts separate from later passes.

Use the existing task context and
`.trellis/spec/backend/legacy-session-continuation-contract.md`, UI module,
quality, Pi RPC and borrowed transcript guidelines. The overlapping native
subagent panel task may supply fixture/design context; do not modify its task
or accept its separate product/native gates.

## Verified maintenance delivery and next ownership component

The recovered writer and independent reviewer delivered the maintenance delta
under workflow `79cf4041-052f-4cef-b3af-00d8e063f3be`. Production polling now
drains sessions and calls `tick_extension_deadlines`; the former idle policy is
`#[cfg(test)]`. The independent affected-suite cutoff passed 188 distinct cases
and all-target compilation on 356 stable captured inputs. Its strict production
Clippy failure remains a separate historical receipt. The original 29,546-byte
idle test prefix is unchanged, and the scripted-child controls prove long quiet
retention, same-generation exact-once later delivery and explicit physical close.

Parent lint closure subsequently passed strict UI production library Clippy and
Backend/UI all-target compilation, serially on the private live target. Its
347 Rust/Cargo input captures are stable and its exact HEAD/index/staged patch
captures agree before/after. The other nine source/build inputs were sampled
later in `supplemental-nine.json`; concurrent locale changes prevent treating
this as a new stable 356-input behavioral cutoff. Six Rust inputs also differ
from the review cutoff, including separate subagent/image/i18n work and lint
wrappers. Preserve the 188-case receipt on its original source; do not extend it
to those later feature changes. Current cached whitespace checking reports
already staged archived-log EOF whitespace. No staged evidence is rewritten.

Evidence: `/tmp/parent-liveness-evidence/independent-review` and
`/tmp/parent-liveness-evidence/parent-lint-closure`. The original 30-minute timeout,
compiler blocks, fixture failures, zero-test filter and snapshot-only reds/greens
remain recorded separately.

Ordinary workspace navigation still releases the legacy controller. Continue
the already approved workspace retention component order rather than accepting
that exception or adding a competing legacy UI owner map. A fresh isolated
integration baseline is at
`/Users/texas/Workspace/.minipi-ui-recovery/workspace-retention-resident-oajszex_/integration`;
its `../entry.json` records 590 matching copied source paths and exact original
HEAD/branch/index/staging preservation. Backend owner implementation and review
run serially in workflow `98abbcbd-c14e-4b7e-ac43-fabf42e409ef`, using the old
I07PCS owner/registry checkpoint as a read-only candidate. Typed production
session ownership, workspace/dialog/loading integration and composed acceptance
remain subsequent gates. The task stays open; no app restart, installed-extension
delivery or whole-policy acceptance is claimed.
