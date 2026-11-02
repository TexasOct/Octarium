# minipi-desktop

[Desktop composition](../../docs/code-index/desktop/README.md) · [Code index](../../docs/code-index/README.md)

Owns the `minipi-ui` executable and concrete native adapters for the application
ports. Read this package for startup store activation, native window construction,
local files/drafts, scoped session discovery, PTY factories or writer adaptation.
Application coordination continues in [ui-app](../../crates/ui-app/README.md); Backend owns the
underlying persistence, workspace validation and runtime services.

## Entrypoints

- [Cargo manifest](Cargo.toml): package `minipi-desktop`, binary `minipi-ui`.
- [Binary main](src/main.rs) → [composition facade](src/composition.rs) → [bootstrap](src/composition/bootstrap.rs).
- [Library facade](src/lib.rs): concrete adapters registered as crate-root modules whose names match their files.
- [Agent registration](src/agent.rs): selects the real Pi profile/catalog/factory in `AgentRegistry`, then injects one captured registration into Backend startup. No agent discovery occurs during registration.
- [Native open](src/native.rs): builds the real Shell, Settings and AppView through `ui-app::launch::open_app`.

The library keeps adapters at the crate root (`src/startup.rs`, `src/native.rs`,
…) so each module name equals its file name; only the binary's own facade stays
nested at [composition.rs](src/composition.rs) / `src/composition/bootstrap.rs`.
The binary initializes Kit/assets/themes and application search/settings
shortcuts before window creation (and before any future native menu assembly).
The library allows composition tests to exercise the same adapters without
running `main`.

## Module groups

| Responsibility | Current source | Contract routing |
| --- | --- | --- |
| Process initialization and native window/application assembly | [bootstrap.rs](src/composition/bootstrap.rs), [native.rs](src/native.rs) | [Directory/launch ownership](../../docs/spec/architecture/directory-structure.md), [window chrome](../../docs/spec/ui/gpui-window-chrome.md) |
| Background startup, captured dependency/store recovery, selected resource descriptors | [startup.rs](src/startup.rs) | [Runtime dependency composition](../../docs/spec/architecture/runtime-dependency-composition-contract.md), [activated preferences](../../docs/spec/workspace/client-preference-persistence-contract.md) |
| Original request admission/observation with bounded deadlines | [startup/request_wait.rs](src/startup/request_wait.rs) | [Workspace lifecycle](../../docs/spec/workspace/workspace-switch-contract.md) |
| Concrete navigator edits and confirmed project/workspace removal | [startup/navigation.rs](src/startup/navigation.rs), [startup/removal.rs](src/startup/removal.rs), [project_validation.rs](src/project_validation.rs) | [Registration after activation](../../docs/spec/workspace/client-preference-persistence-contract.md), [switch/close sequencing](../../docs/spec/workspace/workspace-switch-contract.md) |
| Session-free creation model discovery via the owner's captured semantic catalog reader; project defaults and exact model capabilities, without workspace acquisition | [discovery.rs](src/discovery.rs), `project_settings_tests` | [Composer settings](../../docs/spec/sessions/session-settings-contract.md) |
| Discovery receipts, saved/live dock capture and restoration eligibility | [discovery.rs](src/discovery.rs), [capture.rs](src/capture.rs) | [Dock snapshot boundary](../../docs/spec/workspace/workspace-dock-snapshot-contract.md) |
| Local editor policy, exact-root directory service and native structure-watch adaptation | [files.rs](src/files.rs) | [File admission](../../docs/spec/architecture/pi-rpc-gui-contract.md), [workspace sequencing](../../docs/spec/workspace/workspace-switch-contract.md) |
| Original draft captures, persistence receipts and factory-local delivery tickets | [file_drafts.rs](src/file_drafts.rs), [draft_delivery.rs](src/draft_delivery.rs) | [Dock/file restoration](../../docs/spec/workspace/workspace-dock-snapshot-contract.md), [persistence](../../docs/spec/workspace/client-preference-persistence-contract.md) |
| Original writer/finalizer and workspace-owner port adapters | [persistence.rs](src/persistence.rs), [workspaces.rs](src/workspaces.rs) | [Activated writer lifecycle](../../docs/spec/workspace/client-preference-persistence-contract.md), [workspace lifecycle](../../docs/spec/workspace/workspace-switch-contract.md) |
| Scoped terminal admission and concrete Backend PTY cleanup | [terminal.rs](src/terminal.rs) | [Terminal tabs and retained PTYs](../../docs/spec/workspace/workspace-dock-snapshot-contract.md) |

## Tests and checks

Start with the integration target matching the concrete boundary:

| Boundary | Test entrypoints |
| --- | --- |
| Activation, recovery and original owner/writer admission | [tests/startup.rs](tests/startup.rs), [tests/recovery.rs](tests/recovery.rs) |
| Real paired writer finalization, deadlines and client events | [tests/writers.rs](tests/writers.rs), [tests/client_events.rs](tests/client_events.rs) |
| Scoped discovery and persisted geometry capture | [tests/capture.rs](tests/capture.rs), [capture unit tests](src/capture/tests.rs) |
| Draft restoration, save/discard races, production file input, readonly images and real project structure monitoring | [tests/files.rs](tests/files.rs), [tests/files_surface.rs](tests/files_surface.rs), [tests/file_images.rs](tests/file_images.rs), [tests/file_tree_watch.rs](tests/file_tree_watch.rs), [delivery tests](src/draft_delivery/tests.rs) |
| Canonical folder identity, menus and removal | [tests/project_validation.rs](tests/project_validation.rs), [native menu controls](src/startup/navigation/tests/native_menu_controls.rs), [removal tests](src/startup/removal/tests.rs) |
| Bounded request retries and actual PTY cleanup | [request wait tests](src/startup/request_wait/tests.rs), [terminal tests](src/terminal/tests.rs) |

The [root README](../../README.md) is command authority. Scoped examples:

```sh
cargo check -p minipi-desktop --all-targets --locked --offline
cargo test -p minipi-desktop --all-targets --locked --offline -- --test-threads=1
```

For interactive launch use the README command `cargo run --locked --bin minipi-ui`.
Offline checks require cached dependencies. Package tests exercise concrete
adapters and virtual UI; they do not establish every native OS interaction.

## Related routes and status

- [ui-app](../../crates/ui-app/README.md) owns retained feature coordination, publication and close decisions.
- [ui-shell](../../crates/ui-shell/README.md) owns native chrome options; [ui-workspace](../../crates/ui-workspace/README.md) owns mounted layout/navigation.
- [Backend](../../crates/backend/README.md) owns canonical services and stores; [Files](../../crates/ui-files/README.md) and [Terminal](../../crates/ui-terminal/README.md) own feature surfaces.
- [Packaging runbook](../../docs/plans/desktop-distribution/packaging.md) and [macOS release](../../docs/plans/desktop-distribution/macos-release.md) route distribution work outside this package.

[Current status](../../docs/plans/current-status.md) records accepted local B1–B5 work.
The composition contract preserves earlier bounded evidence; its historical test
inventory is not a fresh checkout-wide result. Remote plans and native release
acceptance remain separately scoped. This index performs no runtime verification.

Before GPUI implementation read the [Kit skill](../../.agents/skills/gpui-kit/SKILL.md);
for layout, styling, interaction states or UI review also read the
[design guides skill](../../.agents/skills/gpui-kit-design-guides/SKILL.md).

## Logging composition (candidate)

`composition/bootstrap.rs` initializes/owns the only logger guard before GPUI and
services. `logging_lifetime.rs` supplies take-once shutdown shared with the final
native close callback and bootstrap fallback. The normal root close keeps its
original request through business cleanup and a separate bounded off-UI logging
phase. No application-level OS quit/kill coverage is claimed.
`instrumentation.rs` is the Desktop inventory; startup/navigation/removal, saved
restore, explicit file origin/drafts and terminal factories emit/inject at their
actual concrete boundaries. No module lazily starts a writer.
See the [per-event matrix](../../.archive/unified-client-logging/instrumentation.md#12-current-r7-branch-reconciliation--review-pending)
for still-incomplete identities/fields, rather than treating every installed
emitter as a fully accepted catalog row.

Owned captured Saved and Pathless dock slots seed restoration before discovery;
Unknown provenance remains conservative. Bound opaque Codex history restores
from its persisted agent/native authority even when enumeration fails and the
project default changes; [the cold-start regression](tests/capture/codex.rs) uses
the native App Server fixture, not MiniPi transcript descriptors.
