# octarium-ui-app

[Desktop composition](../../docs/code-index/desktop/README.md) · [Code index](../../docs/code-index/README.md)

Owns the retained `AppView` and application policy across Shell, Settings,
workspace navigation, Sessions, Files, Subagents and Terminals. Read this package
when a feature interaction crosses owners, startup resources arrive asynchronously,
a workspace becomes selected/resident, or a window/tab close must retain exact
requests through decisions and cleanup.

## Entrypoints and boundaries

- [Cargo manifest](Cargo.toml): typed API/domain plus UI dependencies; concrete Backend is composed by Desktop.
- [Library facade](src/lib.rs): `AppView`, `RootStartupResources`, application shortcut `init`, public port/client modules, locale and shell-label helpers.
- [AppView](src/app.rs): retained window root and startup adoption; `init` delegates all application key registration to `octarium_component::shortcuts`.
- [launch.rs](src/launch.rs): `open_app` delegates normal Root/window hosting to the framework.
- [ports.rs](src/ports.rs) and [client.rs](src/client.rs): resource/writer/selected-binding contracts implemented by native composition.

The crate coordinates existing feature owners through typed interfaces. Concrete
filesystem, metadata generation and Backend owner adaptation belong in
[octarium-desktop](../../apps/octarium-desktop/README.md), not in a new application service facade.

## Module groups

| Responsibility | Current source | Contract routing |
| --- | --- | --- |
| Retained root, startup adoption, locale/settings propagation | [app.rs](src/app.rs), [startup.rs](src/startup.rs) | [UI ownership](../../docs/spec/ui/ui-module-guidelines.md), [dependency composition](../../docs/spec/architecture/runtime-dependency-composition-contract.md) |
| Window launch with platform options and the original close sink | [launch.rs](src/launch.rs) | [Directory/launch contract](../../docs/spec/architecture/directory-structure.md), [window chrome](../../.archive/gpui-widget-kit/window-chrome.md) |
| Typed resource ports, readable startup values, captures and client writer events | [ports.rs](src/ports.rs), [client.rs](src/client.rs) | [Activated preferences](../../docs/spec/workspace/client-preference-persistence-contract.md), [dock snapshots](../../docs/spec/workspace/workspace-dock-snapshot-contract.md) |
| Acquisition tokens and resident feature bookkeeping | [lifecycle.rs](src/lifecycle.rs) | [Workspace lifecycle and historical selection policy](../../docs/spec/workspace/workspace-switch-contract.md) |
| Navigator hydration, foreground selection, active-only Files watch authority, retained residents and drawer/focus restoration | [app/navigation.rs](src/app/navigation.rs) | [Workspace switching](../../docs/spec/workspace/workspace-switch-contract.md), [UI callbacks](../../docs/spec/ui/ui-module-guidelines.md) |
| Guided new-workspace page: first prompt names and registers the row, then opens the session with the page's model/thinking choice (shared trigger chrome and picker) and hands the prompt and images to that session's composer, so admission, refusal and draft restoration use ordinary session semantics | [app/creation.rs](src/app/creation.rs) | [Workspace switching](../../docs/spec/workspace/workspace-switch-contract.md), [first prompt delivery](../../docs/spec/sessions/first-prompt-delivery-contract.md) |
| Cmd/Ctrl+K palette, registered-workspace and mounted session/file-tab filtering, retained target activation | [app/search.rs](src/app/search.rs) | [UI ownership](../../docs/spec/ui/ui-module-guidelines.md), [workspace selection](../../docs/spec/workspace/workspace-switch-contract.md) |
| Confirmed project/workspace removal and original bundle settlement | [app/removal.rs](src/app/removal.rs) | [Activated registration/removal](../../docs/spec/workspace/client-preference-persistence-contract.md), [close sequencing](../../docs/spec/workspace/workspace-switch-contract.md) |
| Native-window close, final capture, decisions and paired writer retirement | [app/native.rs](src/app/native.rs), [persistence.rs](src/persistence.rs) | [Persistence close deadline](../../docs/spec/workspace/client-preference-persistence-contract.md), [dock/native close](../../docs/spec/workspace/workspace-dock-snapshot-contract.md) |
| Selected feature registration and original session close requests | [hosting.rs](src/hosting.rs), [app/host_close.rs](src/app/host_close.rs) | [Session stream controls](../../docs/spec/sessions/session-stream-controls-contract.md), [retained runtime identity](../../docs/spec/sessions/retained-runtime-owner-contract.md) |
| Owning-window file links, preview events, editor reuse and file close routing | [app/host_files.rs](src/app/host_files.rs) | [File admission](../../docs/spec/architecture/pi-rpc-gui-contract.md), [workspace/dock close](../../docs/spec/workspace/workspace-switch-contract.md) |
| Selected-owner Subagents browser, child panel placement, restoration and finished-view release | [hosting/subagents.rs](src/hosting/subagents.rs) | [Subagent observation](../../docs/spec/sessions/subagent-observation-contract.md), [dock restoration](../../docs/spec/workspace/workspace-dock-snapshot-contract.md) |
| Terminal launch/restore and exact start/close settlement | [app/terminals.rs](src/app/terminals.rs) | [Retained PTYs](../../docs/spec/workspace/workspace-dock-snapshot-contract.md) |
| One syntax resource service for Settings and retained Files | [app/syntax.rs](src/app/syntax.rs) | [Syntax binding](../../docs/spec/ui/syntax-resource-binding-contract.md) |
| Coalesced worker-to-foreground frame wake channel | [background.rs](src/background.rs) | [Async/testing conventions](../../docs/spec/engineering/quality-guidelines.md) |

Captured-commit pages use the existing selected workspace Dock. App validates
the original Files request, keys reuse by Dock scope and full commit OID, and
admits at most eight commit pages per workspace host. Accepted close retires
only the matching page and cancels its pending read; secondary native inspection
remains Files-owned. Saved commit identities restore as unavailable placeholders,
not reconstructed live Git pages or implicit repository reads.

Search is frontend-only: it includes registered workspaces plus actually mounted
session/file tabs in selected and retained visited workspaces, not an all-history
session or filesystem index. Results display project/workspace context, use
stable workspace/panel identities, and reuse normal navigation/selection without
opening a second session. The retained shared `PopupSearch` input filters the
items supplied to a stock non-searchable Command; it owns no duplicate result
navigation. Escape closes the palette and restores prior focus;
Cmd/Ctrl+, opens the same retained Settings surface as the footer.

Selected Files monitoring is independent of drawer visibility. App observes
Shell's effective `files_visible()` projection and defers directory listing/tree
projection while Files is hidden or Subagents is selected. The selected project
keeps its native subscription; resident projects do not. Candidate construction
starts neither monitoring nor directory listing before selection publication.

The creation page has no foreground workspace: the previous selection becomes a
resident, its drawer is detached, and the navigator shows no selected row. Cancel
or ordinary navigation restores retained features through the same mount path.
Adding a project folder registers only that project row and continues into the
same page with the project chosen; its first prompt registers the workspace, so
no implicit default workspace is written when a project is added.
Submission registers the destination before opening its first session; a failed
session start retains that destination for retry without registering another row.
Creation consumes exact per-model thinking capabilities from a session-free project
catalog, keeps unavailable/loading controls visible but disabled, and uses the same
Composer settings group and value presentation as the session page. The Shell omits
workspace breadcrumbs, the complete right drawer and its chrome toggle during
creation; this presentation gate never changes saved pane visibility/width or the
resident workspace's drawer choice.
The project picker lists registered projects without selecting a workspace. Changing
projects retains the draft/images and starts that project's read through the captured
`SessionDiscovery::project_agent_settings_reader` capability on the background executor.
The agent picker precedes the model; explicit project-default mutation has a
separate `project_agent_selection` completion. Catalog reads never write preferences.
Only the current page/project/request may adopt its result (including A → B → A);
leaving/replacing the page cancels adoption. Read failures and empty catalogs offer
Retry; submission waits for an in-flight read but never opens a workspace/session
for setup. Embedders without this optional reader retain the observed-catalog
fallback. Submission carries the chosen project ID and initial model/thinking to
the newly registered workspace's actual initialized session admission. Desktop
requests Backend `CreateSessionInitialized` asynchronously; only its original
successful result permits metadata adoption, tab mounting and first-prompt delivery.
Source/page/navigation guards reject late publication without undoing already
admitted Backend effects. Existing-session agent selection uses the separate
`SessionRegistration::begin_register_agent_session` port and one
`CreateSessionWithProjectAgent` command. Its default implementation refuses
unsupported atomic creation. The original successful receipt must still pass
source entity, group, workspace/service and navigation fences before publication;
a late committed result cannot reopen a moved source or consume its draft.
Once registration succeeds, session-start retries lock the destination project. The heading uses the shared
rem-scaled `PAGE_TITLE` role.

`app/host_close.rs` and `app/host_files.rs` are children of `app.rs`, so their
paths and module names agree; `hosting/subagents.rs` is a child of `hosting.rs`.
Follow declarations rather than assuming directory nesting is the Rust module
boundary.

## Tests and checks

| Concern | Test entrypoints |
| --- | --- |
| Real root launch, stale startup, retained locale/settings and original resource retirement | [launch/tests.rs](src/launch/tests.rs), [startup/tests.rs](src/startup/tests.rs), [app/tests.rs](src/app/tests.rs), [startup_controls.rs](src/app/tests/startup_controls.rs) |
| Material create/close controls, exact session/terminal registrations and Subagents restoration | [selected_controls.rs](src/app/tests/selected_controls.rs) |
| Atomic agent creation, refusal and late receipts after the source moves | [agent_selection.rs](src/app/tests/selected_controls/agent_selection.rs), [late.rs](src/app/tests/selected_controls/agent_selection/late.rs) |
| Guided workspace creation registers only after the first prompt, including model/attachment pre-session controls, session-start retry without duplicate rows, cancel and stale-startup replacement | [navigation_controls.rs](src/app/tests/selected_controls/navigation_controls.rs) |
| Creation chrome omission/restoration, held project catalog reads, stale A → B → A results, Retry and page-drop cancellation | [creation_chrome.rs](src/app/tests/selected_controls/navigation_controls/creation_chrome.rs) |
| Retained navigation, menus, rename/removal, stale selection and drawer round trips | [navigation_controls.rs](src/app/tests/selected_controls/navigation_controls.rs) |
| Active-only Files watches, creation-page suspension, startup replacement and changed-root cancellation | [file_watch_controls.rs](src/app/tests/selected_controls/navigation_controls/file_watch_controls.rs) |
| Search trigger/shortcuts, filtering, Escape focus restoration and cross-workspace tab identity | [search_controls.rs](src/app/tests/selected_controls/navigation_controls/search_controls.rs) |
| Owning-window file links, previews, syntax binding and clear/new-session interactions | [file_controls.rs](src/app/tests/selected_controls/file_controls.rs) |
| Subagents source labels, stale same-key owner callbacks and finished-view release | [hosting/subagents/tests.rs](src/hosting/subagents/tests.rs), [selected_controls.rs](src/app/tests/selected_controls.rs) |
| Shared writer deadline, physical thread retirement and wake coalescing | [persistence/tests.rs](src/persistence/tests.rs), [background/tests.rs](src/background/tests.rs) |

The [root README](../../README.md) is command authority. Scoped examples:

```sh
cargo check -p octarium-ui-app --all-targets --locked --offline
cargo test -p octarium-ui-app --all-targets --locked --offline -- --test-threads=1
```

Concrete writer/store/PTY adaptation also needs the relevant
[Desktop tests](../../apps/octarium-desktop/README.md). For dependency/facade changes consult the
[architecture tests](../ui-framework/tests/ui_architecture.rs).
Virtual controls establish their exercised GPUI paths; native compositor,
system input and installed-provider behavior need separate evidence.

## Related routes and status

[Shell](../ui-shell/README.md) presents supplied slots/actions. [Workspace](../ui-workspace/README.md)
owns neutral navigation and dock presentation. Feature semantics continue in
[Sessions](../ui-sessions/README.md), [Subagents](../ui-subagents/README.md),
[Files](../ui-files/README.md), [Settings](../ui-settings/README.md) and
[Terminal](../ui-terminal/README.md); generic hosting is [Framework](../ui-framework/README.md).

[Current status](../../docs/plans/current-status.md) records accepted local B1–B5 work.
Older contracts retain legacy module names, intermediate typed-integration gates
and bounded verification. Use the live sources above for ownership and those
documents for their stated behavior/evidence scope; this index neither reopens
accepted local work nor accepts planned remote or unverified native work.

Before GPUI implementation read the [Kit skill](../../.agents/skills/gpui-kit/SKILL.md);
for layout, styling, interaction states or UI review also read the
[design guides skill](../../.agents/skills/gpui-kit-design-guides/SKILL.md).

## Logging and final close

`instrumentation.rs` owns foreground startup/navigation/close and diagnostic
snapshot schemas. Explicit logger injection and `start_logging_diagnostic` are
nonpersistent control seams; ordinary/environment diagnosis is captured at foreground ticks and owner-ready
publication with generation/readiness/selection dedup. `start_logging_diagnostic_with_snapshot`
is a compatibility immediate-capture seam,not the only production entry. Already
retained feature/session facts are read without Backend queries or filesystem work.
Unknown backend pending/measurement fields remain unknown, not zero/dumps.
`logging_shutdown.rs` owns the final logging-only worker phase, not business
cleanup. The Desktop callback is taken once after business close evidence; its
500ms phase deadline is independent of callback responsiveness. Completed,
incomplete, timed-out, unspawnable and disconnected outcomes remain distinct;
none reverses successful business close. Real-root `logging_*` controls assert
actual window removal, UI responsiveness, timeout and cancel/refuse bypass.

### Milestone A diagnostic controls (r5 candidate)

Diagnostic capture deduplicates generation/readiness/navigation publication and
exact selected workspace/service owner, so a later selected owner supplements an
active capture without inventing Backend queries. File ownership and admitted I/O
knownness are separate from the root-owned terminal registry: unavailable file
owners omit counts, while running/closing/cleanup-pending terminals remain distinct.
Service-scoped selected/session references preserve the common diagnostic operation.

[diagnostic_composition.rs](src/app/tests/selected_controls/diagnostic_composition.rs)
is a consumer-local `cfg(test)` composition with real LocalBackend/RuntimeService,
FileResource/FileIoExecutor and ClientPreferenceCoordinator under AppView/WindowHost.
Its Backend `test-support` dev dependency does not reverse production composition.
Controlled runtime/terminal chronology holds pending work; the fixture supports the
exercised load path only, not all file editing or real PTY failure semantics. Tests
use ordinary diagnosis/pumps, not manually emitted snapshots or the immediate
snapshot compatibility API. Navigation controls assert later-owner supplements and
requested-target acquire failure; startup controls assert degraded/superseded/dead
view outcomes. Native close controls retain selected features through decline,
classified preparation/refusal and postcommit failure, including once-only original
operation/duration assertions. `client::CloseFailure` carries finite phase/reason
beside unchanged UI error text; opaque legacy adapters retain explicit unknowns.
`CloseFlushOutcome::Failed` retains typed timeout/finalization reason through the
paired writer boundary. Concrete Desktop retirement is covered by `writers` tests.
These virtual controls do not establish provider or native OS behavior. The r5 B
wire/PTY/original-request source repairs and C evidence limits are recorded in the
[current branch reconciliation](../../.archive/unified-client-logging/instrumentation.md#12-current-r7-branch-reconciliation--review-pending),
not implied complete by these controls.

Logger admission remains nonblocking/best effort: control or delivery contention can
lose an original capture attempt, and unchanged polls do not replay it. Environment
and held-startup positive controls allow at most three **fresh real routes**, record
per-attempt health and require an actually recorded full positive result. Missing
records alone never pass. This is bounded sampling, not deterministic admission;
logger-internal forced-contention tests separately prove visible loss counters.
Historical missing-record failures and full-suite limitations stay in the r5 report.
