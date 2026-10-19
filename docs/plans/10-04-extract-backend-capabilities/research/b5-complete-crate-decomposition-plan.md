# B5 complete crate decomposition plan

## 1. Goal, scope and status

This is the source-backed continuation plan for the existing B5 task. The user
requested a complete plan before further crate decomposition. It describes the
remaining implementation; writing this document does not implement or accept it.
B1–B4 remain user-accepted behavior to preserve. The existing task remains
`in_progress`; no new task, branch, commit, push or archive is part of this plan.

Following the user's request for finer UI editing responsibility, the target is
a seventeen-package workspace: retain the current nine and add syntax, Files UI,
Text UI, Terminal UI, Subagents UI, Settings UI, Shell UI and Application UI.
The [fine-grained UI plan](./b5-fine-grained-ui-plan.md) specifies the detailed
module tree, source-to-owner mapping, editing map and retained-state interfaces.
It supersedes the unimplemented eleven-package target and P0–P7 sequence.

Complete the service-facing Files and desktop composition interfaces while
preserving startup commands, resource identities, pending receipts, retained
entities, persisted formats, external resolution and original assertion meanings.
The final GPUI syntax integration belongs to shared UI, with its actual parser
scheduling seam. Application UI owns AppView; Workspace UI owns navigation and
Dock. Settings, Shell, Terminal, Subagents and text have independent owners.
The separate parent logic/multi-Agent package proposal remains planning.

Network transports, daemon lifetime, new execution policy, new persistence
formats, dependency upgrades and a redesign of accepted interactions are outside
this continuation. Existing automated failures remain open and attributable.

## 2. Verified current implementation

Planning input HEAD: `e9843457cb025c9e89810c84e4d2248dd95dac5a`, with substantial
staged and unstaged work. Current filesystem and manifests take precedence over
historical six-package descriptions in the specs and earlier migration reports.
Counts below include test source and are planning measurements, not complexity
or acceptance scores.

| Current owner | Verified implementation | Remaining work |
| --- | --- | --- |
| `apps/minipi-desktop` | Nine-line entry; depends on shared, workspace and Sessions UI | Construct/inject concrete local adapters at the executable boundary |
| `minipi-api` | Typed Backend handle, requests, commands, queries, snapshots and file results; depends on domain | Complete Files parity and file-version observation, without exposing executors |
| `minipi-domain` | Neutral identities, projections, settings and file fingerprint/line-ending values | Own reusable neutral file policy and client-state values needed across the boundary |
| `minipi-pi` | Protocol, native runtime/history and paired offline-settings scripts | Preserve ownership; remove remaining direct UI discovery/default-root/codec calls |
| `minipi-i18n` | Domain-based typed messages and catalogs | Preserve resources and callers |
| `minipi-backend` | API/domain/Pi-based execution, contained file operations, local owner, persistence and PTY implementation | Keep execution/I/O; expose existing behavior through typed results and local adapters |
| `minipi-ui` | Shared theme/components/panel codec; 18 source files, 2,625 lines | Add reusable GPUI syntax integration after scheduling/test ownership is resolved |
| `minipi-sessions-ui` | Real retained feature; 135 source files, 55,573 lines | Preserve opaque handle; extract generic text and refine Stream/composer/message/tool/extension modules |
| `minipi-workspace-ui` | Application, shell, Dock, settings, Files, syntax, Terminal and Subagents | Split feature owners; move sole AppView to app UI; retain narrow navigation/Dock and remove concrete Backend/Pi imports |

Sessions production dependencies already exclude Backend, Pi, workspace UI and
desktop. Its Backend/Pi dev dependencies support actual owner fixtures; they do
not establish a forbidden production edge. Workspace UI still depends directly
on both Backend and Pi. The executable currently does not construct Backend
itself, so desktop integration is substantive remaining work.

Important source anchors:

| Evidence | Current source |
| --- | --- |
| Actual package membership and default executable | [root Cargo.toml](../../../../Cargo.toml) |
| Concrete workspace imports | [workspace lib.rs](../../../../crates/minipi-workspace-ui/src/lib.rs) |
| Startup service construction | [AppView](../../../../crates/minipi-workspace-ui/src/ui/app.rs), [AppServices](../../../../crates/minipi-backend/src/app/services.rs) |
| Files controller/executor/draft coupling | [controller.rs](../../../../crates/minipi-workspace-ui/src/ui/files/editor/controller.rs), [I/O](../../../../crates/minipi-workspace-ui/src/ui/files/editor/controller/io.rs), [drafts](../../../../crates/minipi-workspace-ui/src/ui/files/editor/controller/drafts.rs) |
| Retained editor and backend policy coupling | [editor resource](../../../../crates/minipi-workspace-ui/src/ui/files/editor/resource.rs), [file policy](../../../../crates/minipi-backend/src/files/resource.rs), [tree model](../../../../crates/minipi-backend/src/files/tree.rs) |
| Existing typed Files surface | [queries](../../../../crates/minipi-api/src/queries.rs), [commands](../../../../crates/minipi-api/src/commands.rs), [adapter](../../../../crates/minipi-backend/src/files/api.rs) |
| Existing client draft contract and implementation | [client_drafts.rs](../../../../crates/minipi-backend/src/persistence/client_drafts.rs), [draft values/store](../../../../crates/minipi-backend/src/persistence/drafts.rs) |
| Syntax ownership and test gates | [syntax facade](../../../../crates/minipi-workspace-ui/src/ui/syntax.rs), [parser](../../../../crates/minipi-workspace-ui/src/ui/syntax/parsing.rs), [adapter gate](../../../../crates/minipi-workspace-ui/src/ui/syntax/adapter/test_gate.rs) |
| Concrete application lifetime and writer coupling | [persistence composition](../../../../crates/minipi-workspace-ui/src/ui/shell/persistence.rs), [close coordinator](../../../../crates/minipi-workspace-ui/src/ui/shell/close.rs), [residency](../../../../crates/minipi-workspace-ui/src/ui/workspace/residency.rs) |
| Local terminal runtime use | [terminal panel](../../../../crates/minipi-workspace-ui/src/ui/terminal/panel.rs) |
| Existing feature-handle Subagents integration | [Subagents surface](../../../../crates/minipi-workspace-ui/src/ui/subagents.rs) |

Files currently comprises its facade plus 14 descendant files, 8,663 lines.
Syntax comprises its facade plus seven descendant files, 2,627 lines. These
modules have meaningful state, execution and testing seams; line counts alone
are not the reason for package extraction.

## 3. Final package and module tree

`[new]` denotes a proposed package. The detailed per-owner module tree is in
[the fine-grained UI plan](./b5-fine-grained-ui-plan.md#4-detailed-target-ui-tree).
Unlisted current files and tests remain protected. Interface names below are
design names, not claims that those interfaces already exist.

```text
Cargo.toml                         # seventeen members; desktop remains default
Cargo.lock                         # local package records only
apps/minipi-desktop/                # concrete local adapters and unchanged binary
crates/
├── minipi-domain/                  # neutral values/policy; shared client formats
│   └── src/
│       ├── files.rs
│       ├── files/
│       │   ├── values.rs           # neutral file values/errors
│       │   ├── editor.rs           # one existing pure FileResource policy
│       │   └── drafts.rs           # shared FileDraft/DraftSourceState
│       └── client_state.rs         # shared persisted values; unchanged format
├── minipi-api/                     # typed Backend operations/observations
│   └── src/
│       ├── files.rs                # file revision/result contract
│       ├── commands.rs             # typed SaveFile path
│       └── queries.rs              # resolve/read/stat/current version
├── minipi-pi/                      # native protocol/runtime/history
├── minipi-i18n/                    # typed messages and catalogs
├── minipi-backend/                 # actual execution/I/O/storage/PTY owners
│   └── src/
│       ├── app/                    # real local owner/lifetime operations
│       ├── backend.rs              # typed operation dispatch/publication
│       ├── files/
│       │   ├── api.rs              # actual typed parity/version adaptation
│       │   ├── service.rs          # containment and atomic disk effects
│       │   └── editor/io.rs        # legacy local executor while still used
│       ├── persistence/            # concrete store/migration/writer ownership
│       └── terminal/               # PTY/environment implementation
├── minipi-syntax/                  # [new] resources, registry, incremental parser
│   ├── src/{bundled,registry,parsing,tests}.rs
│   └── resources/syntax/           # grammars/themes and original license material
├── minipi-ui/                      # shared theme/controls/codec/GPUI syntax
├── minipi-text-ui/                 # [new] retained Markdown/plain text/selection
├── minipi-sessions-ui/             # Stream/composer/messages/tools/extensions
├── minipi-files-ui/                # [new] retained Files tree/editor/panel
├── minipi-terminal-ui/             # [new] terminal rendering/input/runtime interface
├── minipi-subagents-ui/            # [new] run tree/details/browser/child surfaces
├── minipi-settings-ui/             # [new] settings pages/local intent/preview
├── minipi-shell-ui/                # [new] chrome/layout/toolbar/toasts/slots
├── minipi-workspace-ui/            # navigation/Dock/neutral panel registration
└── minipi-app-ui/                  # [new] sole AppView and global coordination
    └── src/
        ├── app.rs
        ├── startup.rs
        ├── ports/                 # local startup/workspace/client writer contracts
        ├── bindings/              # typed feature integration
        ├── lifecycle/             # residency/selection/removal/shutdown
        ├── persistence/           # capture/restore/preferences
        ├── dialogs.rs
        ├── background.rs
        └── tests/                 # cross-feature/application cases
```

Keep `foo.rs` plus `foo/`; do not introduce `mod.rs`, duplicate trees, empty
forwarding crates or production `include!`. Keep the existing performance fixture
exception and real resource licenses. Public root exports are intentional API;
implementation descendants remain private.

## 4. Dependency contracts

The table lists permitted direct local production dependencies. An entry is an
allowlist, not a requirement to add an unused dependency.

| Owner | Allowed local production dependencies |
| --- | --- |
| domain | none |
| API | domain |
| Pi | domain |
| i18n | domain |
| Backend | API, domain, Pi |
| syntax | no other MiniPi package initially |
| shared UI | domain, syntax; i18n only for real shared callers |
| Text UI | shared UI |
| Sessions UI | Text UI, shared UI, API, domain, i18n |
| Files UI | shared UI, API, domain, i18n |
| Terminal UI | shared UI, API/domain/i18n as required for scoped runtime values |
| Subagents UI | Sessions UI, Text UI, shared UI, API, domain, i18n |
| Settings UI | shared UI, domain, i18n |
| Shell UI | shared UI, domain, i18n |
| Workspace UI | shared UI, domain, i18n |
| Application UI | all feature/Shell/Workspace UI, shared UI, API, domain, i18n |
| desktop | Application UI, shared UI, Backend; feature interfaces for concrete adapters as needed |

```mermaid
flowchart TD
    desktop --> application[Application UI]
    desktop --> backend[Backend]
    desktop --> shared[Shared UI]
    application --> workspace[Workspace UI]
    application --> shell[Shell UI]
    application --> settings[Settings UI]
    application --> sessions[Sessions UI]
    application --> files[Files UI]
    application --> terminal[Terminal UI]
    application --> subagents[Subagents UI]
    application --> api[API]
    subagents --> sessions
    workspace --> shared
    shell --> shared
    settings --> shared
    terminal --> shared
    sessions --> api
    sessions --> shared
    sessions --> text[Text UI]
    text --> shared
    files --> api
    files --> shared
    shared --> syntax[Syntax]
    backend --> api
    backend --> pi[Pi]
    api --> domain[Domain]
    pi --> domain
    i18n[i18n] --> domain
```

The diagram shows the main dependency direction; the table is the complete
direct-edge allowlist. Retain only edges with real consumers.
Domain/API/Pi/Backend/i18n must remain GPUI-free across normal/build/dev graphs.
Syntax currently consumes GPUI Kit's
`Rope`, `Point` and `RopeExt`; retain that dependency in the first extraction.
This is a UI-side parsing capability, not a claim of a GPUI-free parser. Removing
that dependency would require a separately justified text abstraction change.

Do not expose concrete Backend/Pi types through API aliases or reexport them
through a feature. Headless owners must never depend on a UI package to implement
an adapter. Desktop implements UI-declared local ports using Backend services.
Tests may use real headless fixtures without changing production direction;
feature dev dependencies must not introduce a workspace/desktop cycle.

## 5. Interfaces that must be made real

### 5.1 Files commands, policy and versioning

Reuse `ResolveFile`, `ListDirectory`, `PreviewFile`, `LoadFile`, `StatFile` and
`SaveFile`. UI observes original request completions through `BackendHandle`;
Backend keeps containment, canonical resolution, fingerprint checks, staged
writes and actual disk effects. No feature-owned thread executes a filesystem
operation or reconstructs backend authority.

Move the existing pure `FileResource` policy and its neutral dependencies to
domain, with one implementation. Its instance remains owned by the retained
editor. Move the pure tree presentation model to Files UI. Physically relocate
existing bodies/tests before necessary type adaptations; do not implement a
second state machine. Backend may retain selected neutral compatibility exports
for existing callers, never exports that smuggle execution into a feature.

The following differences are confirmed migration prerequisites:

| Current difference | Required contract before Files activation |
| --- | --- |
| `FileIoExecutor` encodes `request.line_ending`; `LocalBackend::save_file` currently receives `_line_ending` and passes unencoded text | Typed save/recreate must encode once through the existing policy; verify actual LF/CRLF disk bytes and fingerprint parity |
| Editor policy increments operation generations; `FileServiceAdapter` tracks a per-file generation advanced by saves | Keep independent UI operation/incarnation identity and Backend file revision; never pass an editor request sequence as the backend revision |
| Resolve returns a `FileKey`; load/stat require an already-known backend generation | Provide a typed current file-revision/open result for first open, re-open and restoration; preserve existing stale checks and use the revision from the actual owner |
| Old outcomes carry operation-specific rich errors | Map typed codes/conflict fingerprints/limits into the same presentation and decisions; never parse error strings or flatten all failures to unreadable |
| Tree currently handles unsupported names, symlinks and request generations | Preserve skip/error/count semantics and canonical child validation when consuming typed directory entries; an inert/invalid identity must never become openable |

Freeze exact additive result/query shapes in stage S2 against all current
consumers. No persisted file format changes are needed. Read retries may obtain a
fresh version after explicit stale refusal; accepted writes are never blindly
replayed. Confirm whether a saved result advances the retained revision before
allowing the next stat/save, including delayed responses and close/re-open.

### 5.2 Client drafts and preferences

Reuse the existing `FilesClientPersistence` contract and
`GenerationDraftStore` behavior. Move the contract to Files UI, move shared
`FileDraft`/`DraftSourceState` values to domain, and supply a desktop adapter over
the concrete generation store. The feature must not choose a default disk root.
Retain scoped keys, revision-bounded deletion, durable Discard acknowledgement,
late-save protection and the untouched legacy `drafts-v1` rollback input.

Preserve workspace-wide draft enumeration/capture and restoration. If additional
batch operations are needed, extend the same typed port from current call sites;
do not silently lose `load_workspace`, validation warnings or pending captures.
Store implementations stay synchronous/local where they are today, invoked off
the UI thread. They do not become server draft commands or another writer.

Move only shared persisted value definitions needed by both UI and storage into
domain's client-state module. Keep exact serde keys/defaults/versions and compare
old/new serialized bytes. Concrete store paths, migration activation and writer
threads remain in Backend, supplied through desktop adapters. Application UI
owns writer coordination, preference fan-out and combined snapshot capture;
features retain their own UI state and failure presentation as specified in the
fine-grained ownership plan. Preserve independent patches and actual receipts.

### 5.3 Syntax and deterministic asynchronous tests

Core resources/parser move first. GPUI integration moves only after introducing
a real dispatch/reply/cancellation port used by the existing production parser
worker. Preserve its thread-local `Rc<ParsedDocument>`/Syntect state and transfer
only the existing safe display result; do not make parse state `Send` or clone
the worker's state into the UI. Preserve cancellation checks, coalescing,
owner/incarnation/edit/syntax fences and actual close behavior.

The production dispatcher submits actual jobs with their actual identity and
returns real replies. A consumer-local test dispatcher wraps the real execution
and can retain a successful reply before forwarding it. This gives AppView tests
their existing held-reply control without publishing `ReplyGate` or enabling a
dependency's `cfg(test)` through a hidden feature. It must preserve the original
nonblocking mailbox/wake/disconnect and Drop/cancellation obligations.

Keep pure resource-allocation assertions with the core owner and preserve
integration assertions through genuine immutable resource handles used by
production integration. Address-vector generation remains test-local; it never
becomes a persisted identity or production inspection method. The seven core
resource/parser tests, three service/editor tests and three current gate tests
must have an explicit successor map, alongside all settings/Files/AppView cases.

Shared UI ultimately owns `SyntaxResources`, `EditorSyntax` and appearance
adaptation. Application UI supplies the configured global resource directory and
routes Settings UI intents; Files supplies retained editor bindings and release.
Neither syntax nor shared UI acquires AppView, a disk draft store or Backend.

### 5.4 Local desktop composition

Application UI declares startup/workspace/writer ports; feature-specific ports
live with their actual consumer (Files drafts and Terminal runtime). Desktop
implements them for operations already consumed today:

| Port responsibility | Concrete owner retained behind desktop adapter |
| --- | --- |
| Startup load/activation result, configured roots and typed service access | `AppServices`, activation helpers and local owner |
| Acquire/poll/cancel retained workspace scope; exact admission and shutdown | `LocalBackendOwner`, original acquisition/admission tokens and completion polls |
| Client snapshot/preferences/draft patches, revisions, progress and final flush | Existing activated stores/coordinators, one shared writer/deadline |
| Terminal creation/input/resize/scroll/selection/display/change/exit/cleanup | Existing Backend PTY/runtime and its environment capture |

Ports return typed values, original opaque operation ownership and real pending/
terminal outcomes. UI must not gain a raw owner mutex, concrete store, runtime
implementation or split-generation path. The adapter retains exact Backend
tokens until settlement; dropping a view or handle is not cancellation or
successful shutdown. Keep these separate contracts rather than a generic bag of
callbacks. Existing Alacritty display/input behavior must survive the Terminal UI
runtime adapter; no headless Terminal package or remote protocol is introduced.

Move remaining direct `discover_sessions`, default-session-root selection and
Pi `ThinkingLevel` conversions out of workspace UI, reusing Backend discovery,
configured host roots and neutral typed choices. Preserve history provenance and
SDK/default/virtual-model semantics. Subagents already uses Sessions handles and
typed domain observations; keep this direction and its exact target identities.

Desktop constructs these adapters before calling the Application UI entry.
Preserve the `minipi-ui` binary, default-member behavior and launch command.
The current workspace `app::open_app` function moves to Application UI with all
real callers updated. Workspace must not import Application UI to forward it,
which would create a cycle. A downstream requirement to preserve that Rust path
would need a separate acyclic compatibility design; it is not presumed here.
Use explicit injected construction for fixtures and never construct concrete
Backend services inside a UI feature.

## 6. Ordered implementation and gates

Only one source writer and one Cargo owner use this checkout. Each phase records
its source hashes/modes, moves, test mapping, command exits and remaining work
before the next phase. Preserve the existing raw index byte-for-byte. Phase
records are filesystem/recovery checkpoints, not Git commits.

| Phase | Source scope and deliverable | Exit gate |
| --- | --- | --- |
| S0 | Capture source/resources/tests/index; inventory AppView and crossing fixtures | Complete owner/test map and original receipts retained |
| S1 | Extract syntax core and its resource corpus | Core tests pass; all thirteen syntax identities accounted; bytes/licenses/external lock preserved |
| S2 | Establish neutral Files policy/drafts/version/encoding and host contracts | Actual LF/CRLF/save/recreate/re-open/error and serde parity |
| S3 | Activate and extract Files UI; first resolve actual shared syntax scheduling/test interface | Typed execution, retained entities/drafts/close and delayed parser controls |
| S4 | Extract Text UI | Source/Copy/reflow/reference/literal/selection/cache/virtualization controls |
| S5 | Extract Terminal UI | Actual PTY cleanup and retained input/selection/focus behavior |
| S6 | Extract Subagents UI | Exact identities/inspection/control, shared rendering and retained rehosting |
| S7 | Extract Settings UI | Pending intent/hydration, selectors/previews, errors and live application |
| S8 | Extract Shell UI | Same retained child views, geometry/chrome/actions/toasts |
| S9 | Move sole AppView to Application UI; narrow Workspace/Dock; wire desktop adapters | Acyclic graph, actual close/persistence/residency/shutdown, unchanged launch and Dock JSON |
| S10 | Refine private Sessions Stream/composer/message/tool/extension ownership | Original draft/image/queue/extension/anchor/performance assertions preserved |
| S11 | Full target inventory, ownership specs and independent review | All structural and changed-path regression gates; honest full-suite failure reporting |

The [fine-grained sequence](./b5-fine-grained-ui-plan.md#7-implementation-stages)
replaces the unexecuted P0–P7 proposal without dropping its obligations: P0/P1/P2
map to S0/S1/S2, P3–P5 to S3 including its prerequisite scheduling seam, P6 to S9
and feature-local adapters, P7 to S11. S4–S8/S10 add the requested UI locality.
These are real interface/behavior-preservation changes. Keep
independently compilable phase boundaries where possible. Existing failing
fixtures need repair only when necessary to verify the changed seam; record that
as an explicit phase change and preserve the original assertions/failure receipt.
Do not turn this priority into a blanket fixture-cleanup project before S1.

## 7. Test, fixture and resource ownership

| Existing coverage | Target owner and preservation requirement |
| --- | --- |
| Syntax core validation/import/scopes/checkpoints/stale candidates | Syntax crate; retain all seven test bodies and exact Unicode/resource inputs |
| Syntax service/editor and gate behavior | Shared UI and its real dispatcher; retain the six current logical identities and meaningful original checks |
| Pure FileResource state/close/batch-approval policy | Domain file policy tests; same policy, decisions and assertion meaning |
| Files tree presentation and UI/controller/panel behavior | Files UI; retain original cases, manual correlation and entity/input assertions |
| Canonical containment, atomic file I/O, generations, rich errors | Backend/API suites; add service-path parity controls rather than substituting UI mocks |
| Concrete client draft migration/removal and writer behavior | Backend store tests; feature tests consume injected ports |
| Workspace/Dock/settings/syntax/Files/Session composition | Application UI; owner-local runtime/reply fixtures consume public production interfaces |
| Dock layout and navigation presentation | Workspace UI; neutral registered panel views and scoped intents |
| Settings selectors/pages and Shell layout/toasts | Settings/Shell UI respectively; app tests retain cross-feature application/lifetime checks |
| Markdown/plain text source, Copy, selection, reflow and caches | Text UI; original consumer composition checks remain at their actual feature/app owner |
| Subagents tree/detail/child surfaces | Subagents UI; app tests retain placement/restoration controls |
| Terminal native PTY/process cleanup | Backend owner controls plus Terminal UI input/rendering and app retention cases |
| Sessions private controller/panel fixtures | Sessions UI; preserve current feature-owned fixture authority |
| Architecture and shared typography controls | Shared UI test targets; update ownership lookup, preserve assertions and negative controls |

The current `minipi-sessions-ui/test-support` feature is not permission to export
Files/parser private gates. A dependency does not inherit consumer `cfg(test)`.
Every old test must map to one new owner, remain explicitly ignored with its
reason, or have an explained semantic adaptation and an actual executed
successor. Do not delete a test because a visibility error makes it inconvenient.
Do not count moved cases, focused reruns, SDK reruns or harness observations twice.

Move resource bytes, modes and source/license documentation together. Update all
`include_str!`, `CARGO_MANIFEST_DIR`, native example and fixture references against
the new owner. Keep one canonical performance fixture. Rehome the exact current
Syntect version/features without changing registry resolution or Kit versions.

## 8. Validation and acceptance

Use the existing private target and stable temporary roots, one Cargo process at
a time. These are planned final commands, not results of this planning turn:

```sh
export CARGO_TARGET_DIR=/tmp/minipi-b5-target-74z5ai13
export TMPDIR=/tmp TMP=/tmp TEMP=/tmp
cargo metadata --locked --offline --no-deps --format-version 1
cargo check --workspace --all-targets --all-features --locked --offline -j1
cargo clippy --workspace --all-targets --all-features --locked --offline -j1 -- -D warnings
cargo test --workspace --all-targets --all-features --locked --offline -j1 -- --test-threads=1
cargo test --workspace --doc --all-features --locked --offline -j1
cargo test -p minipi-ui --test ui_architecture --locked --offline -j1 -- --test-threads=1
cargo check -p minipi-desktop --example markdown-native-fixture --locked --offline -j1
cargo tree -p minipi-domain -e normal,build,dev --locked --offline
cargo tree -p minipi-api -e normal,build,dev --locked --offline
cargo tree -p minipi-pi -e normal,build,dev --locked --offline
cargo tree -p minipi-backend -e normal,build,dev --locked --offline
cargo tree -p minipi-i18n -e normal,build,dev --locked --offline
node --test crates/minipi-pi/src/offline-settings.test.mjs
```

Run affected owner suites after their phase and complete every target in the
final inventory, even if an earlier Cargo target fails. Preserve the ordinary
full-suite receipt when libtest aborts. Isolated remainder runs recover coverage,
not whole-suite success or cross-case ordering correctness. Use read-only scoped
format/whitespace checks without formatting unrelated dirty files. New/changed
public interfaces must be checked in both ordinary and test consumers. Root
commands without `--workspace` only select desktop and are insufficient.

Final acceptance requires all of the following:

- Seventeen substantive packages with the allowed acyclic production graph and
  GPUI-free headless normal/build/dev graphs.
- Real typed Files execution and desktop injection; no facade hiding concrete
  dependencies, duplicate policy or feature-side backend worker.
- Sole AppView in Application UI; Shell/Settings/Workspace/Terminal/Subagents/Text
  interfaces own their UI state and the detailed editing map has concrete modules.
- Same canonical identities, retained entities, pending request ownership,
  generation/revision fences and actual close/cancellation behavior.
- Unchanged persisted JSON/versions/defaults, reversible source input, contained
  file behavior and LF/CRLF bytes; one actual client writer and original deadline.
- Complete test/assertion/resource mapping; fresh checks include all targets,
  features and `cfg(test)`, with strict project warnings clean.
- Source-bound regression and independent review evidence; original failures and
  acceptance limits remain honest. Passing structure/lint alone cannot close B5.
- Raw Git index and unrelated source remain unchanged; only intended local lock
  package records change during implementation.

## 9. Known failures and phase risks

The [continued-testing record](./b5-continued-testing.md) is the current complete
inventory: Sessions library 420 passed/107 failed/40 ignored; Workspace's aborted
suite plus disjoint remainder covers 330 names, with 264 passed/32 assertion
failures/9 crashes/25 ignored. This is not a green whole-workspace baseline.
Nineteen Workspace failures encounter absent Backend workspace registration.
One additional workset persistence case failed in-suite and passed in isolation.
Newly observed failures have not all been proven to predate the earlier cleanup.

The immediately preceding syntax-only baseline passed 13 cases before any
extraction. It supports S1's relevant comparison, not broad B5 acceptance. The
warning cleanup and full continued-testing logs retain their original source
limits. Do not rerun them without a relevant change or use passing controls to
erase a failed original execution.

| Risk | Required handling |
| --- | --- |
| Parser reply controls cross three owners | Establish real scheduling/reply injection before moving GPUI integration; retain exact successful-job and retirement evidence |
| Typed file path has different version/encoding semantics | Finish S2 parity before activation; exercise first/repeated save and reopening against actual Backend |
| Client metadata does not register a Backend workspace | Integration fixtures must use the actual registration/acquisition owner; keep old failure and verify genuine cleanup |
| Moving all startup/storage code at once obscures lifetime bugs | Adapt separately through typed startup/acquisition/writer/shutdown contracts while retaining original tokens and deadline |
| Terminal uses live Alacritty state and PTY cleanup | Preserve real input/selection/rendering and bounded child cleanup through its local port; do not substitute an inert snapshot |
| Public/internal visibility drifts to satisfy tests | Keep feature handles narrow; migrate fixture ownership or use the real production injection seam |
| Foreign AppView impls or concrete Dock feature enums survive file moves | Establish owned state, scoped intents and neutral registered views; do not expose AppView fields to make crates compile |
| New child views reset retained input/selection/scroll or rebuild large text | Preserve entity/source/cache/job identity; run actual focus/Copy/undo/reflow and bounded-work controls |
| Dirty checkout or competing Cargo/source owners | Capture each phase, stop affected edits on unexpected drift and preserve other changes; never reset/stash/overwrite the index |
| Large historical docs describe old owners | Update live ownership specs at the final delivery; retain historical reports with their original verdicts |

If a phase fails, retain its source and command receipts, diagnose against its
captured input, and repair only that boundary. Recovery is a selective patch
against captured bytes, never a hard reset of the shared checkout. Full B5
acceptance and historical/native product gaps remain separate obligations.

## 10. Deliverables

1. S0–S11 source/test/resource move maps and per-stage actual gate receipts.
2. Eight new substantive packages; fine-grained private UI modules; neutral shared
   values; actual local adapters and desktop/Application/Workspace integration.
3. Updated architecture guards, actual test ownership and manifest/resource paths.
4. Updated directory/UI/syntax and affected persistence/file contracts after
   implementation, preserving historical receipts and accepted B1–B4 semantics.
5. Final full-target inventory and independent review with explicit remaining
   failures; AC-B5 remains open until its acceptance evidence is complete.

This document is the current detailed B5 decomposition plan. The earlier
[B5 ownership research](./b5-ui-capability-extraction.md) retains its history and
constraints; [design](../design.md) and [implementation](../implement.md) link here
for the current remaining sequence.
