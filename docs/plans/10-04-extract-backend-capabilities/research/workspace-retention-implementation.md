# Workspace retention implementation scope

## Authorization and delivery

The user approved the prior retention/dialog summary and added initial workspace
loading: "开始进行实行，另外追加当我们的所有session内容没有加载完的时候需要对workspace窗口添加一个loading的占位窗口".
Continue the existing in-progress task without creating or activating another
task. Implement application-lifetime backend retention, direct workspace
selection, standard teardown dialogs and the workspace loading placeholder.
The current requirements are B2, B3 and B3-L with AC-B2-K1..K3/AC-B3-K1..K8.

The latest Session lifetime policy replaces automatic settled-idle cleanup:
after a healthy runtime starts, keep it until explicit user closure. Disable
production automatic idle disposal in retained backend slots as well as the
current legacy maintenance loop. Preserve unexpected-exit recovery, exact
identity quarantine and explicit teardown authority. Ordinary selection still
retains Sessions directly without asking to close them. Read
`research/subagent-parent-idle-liveness.md` for the latest policy and current
legacy maintenance repair boundary; that repair is not cross-workspace
ownership acceptance.

Baseline: refactor/backend-capabilities at
776ae127c80d134ac6c8a0503468be22a57d8925, including the current staged and
unstaged source. Existing source still constructs legacy runtime controllers;
typed observation/discovery alone does not provide production execution ownership.
Capture the actual current bytes and index before work. Main-checkout concurrent
edits are protected inputs, not disposable changes or automatically task-owned.

## Boundaries and component order

This is multi-seam work. Keep components serial in an isolated integration
worktree, with one writer active there. Each component produces a durable
changed-path/patch/hash handoff before the next owner begins. Parent integrates
only this delivery's delta into the original checkout after reviewing source,
tests and concurrent-input compatibility. Do not commit, stage, push or archive.

| Component | Owned source boundary | Required handoff and next gate |
| --- | --- | --- |
| Backend retention | minipi-backend application owner, host composition, shared registry/writer and runtime reservation hooks; narrowly necessary additive minipi-api DTOs/exports only | Callable scoped acquisition/handle/shutdown interfaces, original request/worker ownership, no-frame progression and duplicate-root refusal tests; backend/API checks before typed UI |
| Typed session client | minipi-ui sessions/controller/resource/panel command adapters and their owned tests | Backend-backed production constructor/facades, snapshot projection and original request completion handling, opening/settings/queue/extension/editor/close behavior; session checks before shell activation |
| Workspace integration | minipi-ui app/shell/workspace/file coordination, associated integration tests, minipi-i18n typed keys/catalogs | Retained view-state registry, backend owner startup, direct navigation, scoped teardown/dialogs/loading and hidden-owner shutdown; composed production interaction checks |
| Independent verification | Read-only review of the delivered delta and controlled validation | Findings tied to current source and behavior, actual commands/exits/logs and acceptance mapping; fixes return to the owning seam |

Files may be added within each owned module tree using the existing foo.rs
convention. Backend work must not add GPUI, and UI must not manufacture Pi
events/RPC replies to consume snapshots. Freeze concrete signatures in the
backend handoff before its UI consumer uses them. If a dependency requires a
small source change in another seam, ask the parent to assign ownership rather
than creating overlapping writers. Source ownership is implementation routing;
it does not require further product approval for routine choices within scope.

## Required behavior

Use the full retention design as the authority for runtime identities, shared
registry/client writers, same-history-root exclusivity, direct selection and
explicit exact teardown. Retain the captured RuntimeDependencies/root override
and adopted backend identity. Every session has one execution authority; activate
backend ownership at startup before prompts, with no replacement runtime or
prompt replay to transfer active work.

Client workspaces retain their own dock, file/editor entities, session reader and
composer state. Background completion routes by captured identity and cannot
mutate the selected workspace's unrelated views. The service worker progresses
with no foreground frames or live subscriptions.

Loading covers the selected workspace's initial catalog/restore/opening set and
all opened/restored session histories, with the detailed readiness contract in
section 3 of the retention design. It occupies the center content area, keeps
navigation/header available, settles errors and missing tabs honestly, and never
becomes a saved dock panel. Ongoing task output is independent of this boundary.

Teardown confirmation uses existing dialogs. Bind callbacks to the captured
workspace/service/session/preparation identity. Cancel/Escape retains work;
programmatic Root removal explicitly cleans up an unapproved preparation;
on_close after OK cannot cancel an admitted stop. Explicit close/removal affects
only captured owners. Shutdown includes hidden agents and dirty editors under
one finalization deadline and observes actual cleanup/join.

## Verification and limits

Use controlled RuntimeDependencies, public Backend commands/queries and real
issued receipts. Test no-frame A/B work, retained identities/output, alias
reservations, failures and shutdown. Use stock Root/GPUI TestPlatform for actual
navigation, dialog pointer/key actions and the delayed multi-session loading
placeholder. Preserve existing test assertions; migrate only tests whose old
stop-before-selection expectation conflicts with the approved behavior, recording
the mapping and preserving exact-stop checks on explicit teardown.

Keep one Cargo owner and one private target. Use locked/offline/j1 checks and
test-threads=1. Run targeted component gates first, then backend/API/UI libraries,
UI architecture, i18n coverage, all-target checks and strict Clippy for changed
packages. Save complete logs and actual exits outside the checkout. Read-only
format/whitespace checks cover delivered paths, preserving unrelated formatting.
An existing failure is evidence to classify, not permission to weaken a test or
claim a full PASS. New retention/loading/dialog behavior must have passing controls.

Package extraction, remote transport, daemon survival, new background dashboards,
OS windows/system clipboard/provider execution, external dependency upgrades,
metadata format redesign, commits and task archival are outside this delivery.
The task's broader B1/B4/B5 gates and historical native gaps remain distinct from
acceptance of this requested feature.
