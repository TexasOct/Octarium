# UI Hosting Framework — Execution Plan

## Planning Gate

Window scope A, full existing Dock-page adoption and the explicit target-tree
requirement are confirmed (D1–D3). This parent owns the integrated plan; four
children own bounded deliveries below. The user approved the final planning
summary with “直接开始” on 2026-10-18. C1 is active; later children follow their
dependency gates. The parent remains the requirements/integration owner.
The subsequent D4 instruction removes legacy host API compatibility work:
pages migrate directly, awaiting pages keep their original implementation until
their migration stage. See the [migration decision](../10-18-ui-host-panel-core/research/core-migration-no-compat.md).

## Target File Tree

This is the authoritative end-state tree for the touched responsibilities, not a
request to recreate the whole repository. `[new]`, `[move]`, `[adapt]` and `[keep]`
describe expected ownership. Unlisted existing feature internals/tests remain
with their current owners. Source/test files must contain real implementation;
do not add empty modules to make the tree appear complete. Follow `foo.rs` plus
`foo/`; do not add `src/**/mod.rs` or production `include!` fragments.

```text
Cargo.toml                                      [adapt] add substantive framework member
Cargo.lock                                      [adapt] local member records only
crates/
├── minipi-ui-framework/                         [new] generic UI hosting owner
│   ├── Cargo.toml
│   ├── docs/
│   │   └── adding-a-page.md                     [new] actual public registration example
│   ├── src/
│   │   ├── lib.rs                              public facade; selected exports only
│   │   ├── identity.rs                         kind/key, host/instance/request identity
│   │   ├── panel.rs                            registration, content/presentation adaptation
│   │   ├── panel/
│   │   │   ├── handle.rs                       private Kit Panel/PanelHandle bridge
│   │   │   └── presentation.rs                 generic title/menu/close controls
│   │   ├── registry.rs                         kind codecs/factories and retained instances
│   │   ├── close.rs                            generic captured-target close protocol
│   │   ├── dock.rs                             sole retained DockHost over Kit DockArea
│   │   ├── dock/
│   │   │   ├── restore.rs                      validated preflight and live slot replacement
│   │   │   ├── placeholder.rs                  preserved unknown/unavailable leaves
│   │   │   └── skin.rs                         generic Material renderer; injected actions
│   │   ├── snapshot.rs                         neutral layout / Kit wire conversion
│   │   ├── window.rs                           WindowHost/WindowSpec; normal Root construction
│   │   └── window/
│   │       └── close.rs                        window-local admission/interception only
│   └── tests/
│       ├── architecture.rs                     dependency and retired-owner checks
│       ├── public_registration.rs              new-kind page through public contract
│       ├── restore_compatibility.rs            legacy/future wire and live placement
│       ├── host_lifecycle.rs                    activation/focus/stale close/retention
│       ├── presentation_lifecycle.rs           ordinary-page retention, exact painted close and target liveness
│       ├── material_actions.rs                 injected owner actions, localized menus and reentrant lifecycle
│       ├── window_host.rs                      isolated roots and close outcomes
│       └── fixtures/
│           ├── legacy-layout.json              fixed accepted legacy schema fixture
│           └── registered-page-layout.json     bounded future-kind fixture
├── minipi-ui/src/
│   ├── lib.rs                                  [keep] shared UI facade
│   ├── panel.rs                                [keep] legacy payload helper, not a host
│   ├── theme.rs / theme/                       [keep] shared theme ownership
│   └── components.rs / components/             [keep] shared controls
├── minipi-workspace-ui/src/
│   ├── lib.rs                                  [adapt] narrow workspace exports
│   ├── navigation.rs                           [keep] project/workspace navigation
│   └── dock.rs                                 [adapt] workspace scope/configuration/actions
│                                               no independent generic registry/tree
├── minipi-shell-ui/src/
│   ├── lib.rs                                  [adapt] narrow chrome/config export as needed
│   ├── view.rs                                 [adapt] retained shell slots, not window factory
│   ├── chrome.rs                               [keep] platform header/control presentation
│   ├── chrome_tests.rs                         [keep] original platform behavior assertions
│   ├── geometry.rs                             [keep] sidebar geometry/preferences
│   └── notices.rs                              [keep] shell notice presentation
├── minipi-sessions-ui/src/
│   ├── lib.rs                                  [adapt] export feature registration contract
│   ├── host.rs                                 [new] Session identity/title/close/restore adapter
│   ├── panel.rs / panel/                       [adapt] retained Stream/composer; no host engine
│   ├── handle.rs / handle/                     [keep] existing feature ownership
│   └── controller.rs / resource.rs              [keep] existing service/resource policy
├── minipi-terminal-ui/src/
│   ├── lib.rs                                  [adapt] feature registration export
│   ├── host.rs                                 [new] Terminal identity/presentation adapter
│   ├── panel.rs / panel/                       [adapt] existing input/paint retained
│   ├── lifecycle.rs                            [keep] original terminal resource retention
│   ├── runtime.rs / runtime/                   [keep] runtime interface
│   └── settlement.rs                           [keep] admitted cleanup obligations
├── minipi-files-ui/src/
│   ├── lib.rs                                  [adapt] feature registration export
│   ├── host.rs                                 [new] File key/dirty-close/restore adapter
│   ├── panel.rs                                [new] thin Dock view over retained editor
│   ├── surface.rs                              [adapt] retained editor lookup and notifications
│   ├── editor.rs / editor/                     [keep] original editor/policy state
│   └── navigator.rs / navigator/               [keep] sidebar content
├── minipi-subagents-ui/src/
│   ├── lib.rs                                  [adapt] feature registration exports
│   ├── host.rs                                 [new] Subagents and exact Agent/child keys
│   ├── panel.rs                                [adapt] Dock presentation, same retained surface
│   ├── stream.rs                               [keep] child content/input semantics
│   ├── browser.rs                              [keep] browser view
│   └── subagents.rs / subagents/               [keep] tree/detail state and control
├── minipi-settings-ui/src/                      [keep] normal Root-hosted dialog
├── minipi-app-ui/src/
│   ├── lib.rs                                  [adapt] public launch/application facade
│   ├── launch.rs                               [new] app root + framework WindowHost composition
│   ├── app.rs                                  [adapt] sole AppView; feature handles retained
│   ├── app/terminals.rs                        [adapt] resource admission, shared host placement
│   ├── hosting.rs                              [new] application feature registrations/bindings
│   ├── hosting/
│   │   ├── restore.rs                          feature acquisition and capture coordination
│   │   ├── close.rs                            business policy routing to original owners
│   │   └── tests.rs                            cross-feature actual-host integration
│   ├── client.rs                               [adapt] capture and selected-feature contracts
│   ├── lifecycle.rs                            [keep] canonical workspace residency coordination
│   ├── persistence.rs                          [adapt] original writer, shared layout capture
│   └── ports.rs / startup.rs / background.rs   [keep] existing ownership
├── minipi-domain/src/workspace/
│   ├── layout.rs                               [keep] GPUI-free persisted layout values
│   ├── identity.rs                             [keep] legacy typed keys
│   └── dock.rs / dock/payload_wire.rs           [keep] legacy/future validation and wire spellings
└── minipi-backend/src/workspaces/dock.rs         [keep] canonical structure/path/availability policy
apps/minipi-desktop/src/
├── main.rs                                     [keep] executable entry
├── composition.rs                              [adapt] calls application launch
└── composition/
    ├── bootstrap.rs                            [adapt] Kit/themes then app launch, no old host
    ├── capture.rs                              [adapt] shared conversion; original writer authority
    └── startup.rs / workspaces.rs / ...         [keep] concrete adapters and services
.trellis/spec/backend/
├── directory-structure.md                       [adapt] final package/dependency/source owners
├── ui-module-guidelines.md                      [adapt] framework and feature host contracts
├── workspace-dock-snapshot-contract.md          [adapt] actual owner paths; same wire/lifecycle
└── gpui-window-chrome.md                        [adapt] actual construction owner; same chrome
```

### Tree Enforcement and Change Rules

- Framework owns the single generic live Dock registry, restore and close
  protocol. Workspace `dock.rs` may configure scope, labels and per-group create
  controls. This is the final ownership condition; during D4's incremental
  migration the original unmigrated host may remain without a compatibility
  facade. Do not add another legacy engine. Retire that original host when its
  last caller directly migrates.
- `dock/skin.rs` receives per-group toolbar/action builders. It cannot import
  `MaterialIntent::NewSession`, Session/File/Terminal classes or an AppView.
- Feature `host.rs` modules depend on the framework and their own feature/service
  contracts. They cannot import Workspace, Shell, Application or Desktop UI.
- Framework production dependencies are limited to GPUI Kit, shared UI, neutral
  domain layout values and serde_json; headless crates gain no GPUI dependency.
- Source tests may remain beside their implementation; the listed public tests
  are end-state proof targets. Move original tests rather than silently replacing
  them with new shallow assertions. Fixtures retain original values/semantics.
- Before each stage, compare actual paths/dependencies with this tree and record
  the planned source/test moves in that child's receipt. Before its exit, check
  both destination ownership and the required retirements below.
- Each child's receipt lives at `research/delivery.md` under that child task.
  Final parent evidence lives at `research/integrated-acceptance.md`; planning
  validation lives separately at `research/planning-validation.md`. Create
  execution receipts only when actual work/evidence exists.
- A material crate/owner/public-contract change requires updating parent and
  affected child plans and repeating planning review before source changes.
  A small helper split within the same owner may update this tree and the move
  receipt with a rationale; it does not authorize changing behavior or scope.
- Do not build a second legacy tree or add forwarding-only crates to satisfy
  intermediate compilation. Do not recreate removed historical `src/ui/` paths.

### Source-to-Owner Migration and Retirement

| Existing source | Target | Retirement condition |
| --- | --- | --- |
| Workspace `registration.rs` | framework `registry.rs` and `dock/restore.rs` | Remove original after retained registration/restore callers adopt it |
| Workspace `registration/placeholder.rs` | framework `dock/placeholder.rs` | Preserve raw unknown leaf and exact instance behavior, then remove source |
| Workspace `dock/presentation.rs` | framework `panel/presentation.rs` and `close.rs` | Feature policy stays outside; remove original generic presentation after all consumers adopt |
| Workspace `dock/material.rs` | framework `dock/skin.rs`; workspace actions stay in Workspace `dock.rs` | Remove original renderer; new generic renderer has no concrete feature creation intent |
| Workspace generic `dock.rs` implementation | framework `dock.rs` | Narrow retained Workspace file to real scope/config/actions; delete the old registry/layout implementation |
| Workspace `snapshot.rs`, `snapshot/tests.rs` | framework `snapshot.rs`, `tests/restore_compatibility.rs` | Update application/Desktop imports and preserve fixed fixtures before removing original files |
| Session/Terminal panel-specific host wiring | respective feature `host.rs`, framework registration | Original panel/resource entities preserved; only one placement/close registration path remains |
| Retained File editor | Files `panel.rs` and `host.rs` | Reuse exact RetainedEditor; no new editor/policy/store |
| Subagents/Agent Dock wrappers | Subagents `host.rs` and adapted `panel.rs` | Keep drawer/float surfaces and view-only child close; retire only old generic host wiring |
| Bootstrap stale Workspace app path | Application `launch.rs`, Desktop bootstrap | Actual public app facade and unchanged launch command compile through shared window host |
| Application resource-close/capture routing | Application `hosting/close.rs`, `hosting/restore.rs` | Move only cohesive coordination; original owners, tokens and writer retained |

Persisted legacy payload codecs may remain as data translations. Do not maintain
legacy host API, registry or close-request facades for awaiting pages. Original
unmigrated implementations remain only until their direct callers migrate;
duplicated live registry/tree/close engines may not remain at final acceptance.
Record any temporarily incomplete assembly explicitly rather than filling the
gap with compatibility wrappers.

## Child Tasks and Ordering

| Order | Child | Owns | Depends on | Parent acceptance |
| --- | --- | --- | --- | --- |
| C1 | [Panel/Dock core](../10-18-ui-host-panel-core/prd.md) | P0/P1; core tree, codecs, Session/Terminal adoption | Final plan approval and frozen live handoff | AC1–AC4, AC6–AC7 for initial consumers |
| C2 | [Window host](../10-18-ui-host-window/prd.md) | P2; window tree and real main launch | C1 accepted interface | AC5/AC8 window subset |
| C3 | [Full feature adoption](../10-18-ui-host-feature-adoption/prd.md) | P3; Files/Subagents/Agent and final Workspace/App routing | C1/C2 accepted deliveries | AC2–AC4/AC8–AC9 across all pages |
| C4 | [Integrated acceptance](../10-18-ui-host-acceptance/prd.md) | P4; tree/graph/tests and adding-a-page guide | C1/C2/C3 delivery receipts | AC1–AC10 integrated |

Keep changes and Cargo gates serial in the shared checkout. Task creation is not
an instruction to launch parallel agents. Only the child owning the next work
starts after review; parent remains the integration requirement owner.

## Acceptance Evidence Plan

These are required test destinations and behaviors, not existing passing tests.
P0 must map original test identities/assertions before moving their source.

| Parent acceptance | Target proof owner | Observable checks |
| --- | --- | --- |
| AC1 | framework `tests/public_registration.rs` | A sample kind opens, captures and restores through public registration without new business-kind branches |
| AC2 | framework `tests/host_lifecycle.rs`; App `hosting/tests.rs` | Actual pane selection/split activation preserves exact retained view and local draft/editor state |
| AC3 | same lifecycle/App tests; original feature close tests | Real decisions include pending/cancel/refusal/acceptance, duplicate clicks and stale replacement; original cleanup settles |
| AC4/AC7 | framework `tests/restore_compatibility.rs`; App integration | Frozen legacy values, unknown raw leaves, new-kind canonical validation, duplicate preflight and live late placement |
| AC5/AC8 | framework `tests/window_host.rs`; original Shell chrome tests | Main entry uses shared host; painted independent roots/focus/overlays and actual supplied-Window callbacks; native evidence separately qualified |
| AC6 | framework `tests/architecture.rs`; serial CLI dependency trees | No concrete feature/App/Workspace/Shell dependency or business dispatch in framework; no GPUI in headless graph |
| AC9 | App `hosting/tests.rs`; preserved feature behavior tests | All five Dock categories share one host; File dirty choices, Session drafts, child view-only close and Terminal obligations survive |
| AC10 | architecture tests, migration receipts and adding-a-page guide | Delivered paths/retired owners and original assertions accounted for; example uses actual public API |

## P0 — Establish integration inputs and contracts

- [ ] Freeze the live B5/child-Stream input handoff for the paths owned by C1.
  Backend service policy stays with B5; child-Stream product behavior stays with
  its task. This task owns only the host-related adaptations listed above.
- [ ] Read the applicable UI guide completely in bounded file reads before source
  changes. Context validation reports that `ui-module-guidelines.md` exceeds the
  32 KiB injection limit; an injected prefix is not complete guideline coverage.
- [ ] Capture the live dirty baseline, existing index, original tests and source
  destinations without altering unrelated edits.
- [ ] Classify inherited assembly failures through actual checks when execution
  starts. Assign repairs; do not silently absorb the whole B5 task.
- [ ] Implement the reviewed framework contract/dependencies from design.md;
  record concrete Rust types without widening the public surface unnecessarily.
- [ ] Prove the researched legacy/new-kind codec against the actual full validator.

Exit: approved contract and ownership map, requirements-to-tests matrix, and an
attributable assembly baseline. No user-visible Window expansion is assumed.

## P1 — Extract and adopt generic Panel/Dock hosting

Depends on P0.

- [ ] Add the substantive framework crate; reuse locked Kit panel handles and Dock.
- [ ] Extract retained registry, exact-target close presentation and live-tree
  restoration, leaving feature identity/policy adaptation above the framework.
- [ ] Make kind/factory registration extensible without business enum branches in
  the framework; reject duplicate kinds and enforce scoped instance policy.
- [ ] Adapt Session and Terminal through the same public contract as initial real
  consumers, preserving feature resources and all existing close obligations.
- [ ] Add meaningful public-interface regression coverage for the extracted
  behaviors and a simple new-kind page demonstrating admission and restoration.

Exit: AC1–AC4/AC6–AC7 for both real consumers and the new-kind fixture. A test-only
sample demonstrates extension, but does not count as production migration of a
third feature.

## P2 — Standardize native Window hosting

Depends on P0 and P1's lifecycle contract. Window scope A is confirmed (D1).

- [ ] Establish a real window/root construction and close-interception interface.
- [ ] Reuse current chrome configuration and normal Root plugin initialization.
- [ ] Bind focus, overlays, pending close and callbacks to their originating host.
- [ ] Migrate the existing native host and exercise secondary construction with
  isolated TestPlatform fixtures, including independent focus/overlay state and
  pending/cancelled/accepted close callbacks.
- [ ] Preserve existing product entry points and keep new-window opening,
  Dock detach/return and multi-window persistence outside this delivery.
- [ ] Keep application quit coordination, actual persistence and runtime cleanup
  with original application/Desktop owners.

Exit: AC5/AC8 pass at the stated evidence level. TestPlatform roots establish
host behavior, not actual OS-window acceptance; unavailable native evidence
stays open and explicit.

## P3 — Complete the selected production adoption

Depends on P1/P2. Full adoption is confirmed (D2).

- [ ] Migrate File, Subagents and individual Agent/child Stream alongside the
  already adopted Session/Terminal, without duplicating feature view state.
  Preserve sidebars/dialogs through normal host facilities.
- [ ] Update Workspace/Shell/Application integration to consume the public host
  interface; retire superseded host implementations after all callers migrate.
- [ ] Preserve workspace selection/residency, saved slots, drafts, child view-only
  closure and current theme/locale interaction.
- [ ] Map every moved test to its destination with original assertion meaning.

Exit: every page named in D2 uses one canonical host path. All generic source
retirements in the migration table are satisfied; partial migration is not task
completion.

## P4 — Final verification and developer-facing contract

Depends on P1–P3.

- [ ] Write a concise adding-a-page guide with a real public-interface example.
- [ ] Update architecture tests for dependencies and the one canonical Dock owner.
- [ ] Update specs to final source ownership, retaining compatibility contracts.
- [ ] Run serial focused checks, then required full-scope Cargo gates.
- [ ] Review new-kind admission, legacy restore, stale requests, focus and closes
  through actual public paths with current source-bound results.
- [ ] Record unavailable platform/native checks and inherited failures separately.

## Planned Validation Commands — Not Yet Executed

Use one Cargo owner/target at a time. Existing spec paths and test filters must be
resolved to their actual post-migration owners before execution.

```sh
cargo metadata --locked --offline --no-deps --format-version 1
cargo fmt --all -- --check
cargo check --workspace --all-targets --locked --offline -j1
cargo clippy --workspace --all-targets --all-features --locked --offline -j1 -- -D warnings
cargo test --workspace --all-targets --locked --offline -j1 -- --test-threads=1
cargo tree -p minipi-domain -e normal,build,dev --locked --offline
cargo tree -p minipi-api -e normal,build,dev --locked --offline
cargo tree -p minipi-backend -e normal,build,dev --locked --offline
cargo tree -p minipi-pi -e normal,build,dev --locked --offline
```

Focused child commands are specified in child implement.md files. Use
`cargo test -p minipi-ui-framework --all-targets --locked --offline -j1 -- --test-threads=1`
after the crate exists, plus migrated consumer and app integration targets.
Native chrome validation follows `gpui-window-chrome.md`; virtual fixtures alone
cannot establish compositor or platform-native hit-test acceptance.

## Rollback and Risk Points

- Registry/close migration: preserve original registrations and exact instance
  checks; a pending completion cannot target a reopened logical key.
- Detached retained pages need explicit exact-registration retirement after
  owner settlement; mounted pages continue through close admission. Public
  late-slot admission must respect the original placeholder's pending close.
- Restore migration: preserve leaf payloads, active indexes, current movement and
  failure atomicity; never use an old saved snapshot as a second live authority.
- Window integration: keep startup/Root order, feature cleanup joins and original
  shutdown deadline; closing a view must not stop a background child.
- Shared dirty tree: isolate or snapshot task-owned inputs before execution;
  preserve concurrent B5 and child-Stream changes and do not reset/stash them.
