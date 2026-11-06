# octarium-desktop

[Desktop composition](../../docs/code-index/desktop/README.md) · [Code index](../../docs/code-index/README.md)

Owns the `octarium-ui` executable and concrete native adapters for the application
ports. Read this package for process initialization, startup store activation,
native window construction, local files/drafts, scoped discovery and PTY adaptation.
[ui-app](../../crates/ui-app/README.md) owns application coordination;
[host](../../crates/host/README.md) and [service](../../crates/service/README.md)
own local composition and the session state machine, with persistence in
[store](../../crates/store/README.md), retained sessions in
[sessions](../../crates/sessions/README.md) and the terminal lifecycle here in
[workspaces::terminal](src/workspaces/terminal/).

## Entrypoints

- [Cargo manifest](Cargo.toml): package `octarium-desktop`, binary `octarium-ui`.
- [Binary main](src/main.rs) → [composition facade](src/composition.rs) → [bootstrap](src/composition/bootstrap.rs). The terminal hook helper exits before GPUI initialization.
- [Library facade](src/lib.rs): capability modules and compatibility exports for existing consumers. Internal composition uses the owning modules directly.
- [Agent registration](src/agents/registration.rs): registers Pi, native Codex and experimental Codex ACP in one `AgentRegistry`, defaults to Pi, and injects the captured dependencies into Backend startup. Registration performs no agent discovery.
- [Native open](src/windows/native.rs): builds Shell, Settings and AppView through `ui-app::launch::open_app`.

The binary initializes logging, Kit, shortcuts and themes before window creation.
The library exposes the same adapters to composition tests without running `main`.
Each production module uses a matching file name and ordinary `mod` declarations.

## Module groups

| Owner | Implementation and responsibility | Contract routing |
| --- | --- | --- |
| `agents` | [registration](src/agents/registration.rs): concrete Pi, native Codex and experimental Codex ACP dependencies | [Agent protocol](../../crates/agent-protocol/README.md) |
| `app` | [startup](src/app/startup.rs), [persistence](src/app/persistence.rs): captured stores, recovery, selected descriptors and writer/finalizer adaptation | [Dependency composition](../../docs/spec/architecture/runtime-dependency-composition-contract.md), [activated preferences](../../docs/spec/workspace/client-preference-persistence-contract.md) |
| `app::startup` | [navigation](src/app/startup/navigation.rs), [removal](src/app/startup/removal.rs), [request wait](src/app/startup/request_wait.rs), [project validation](src/app/project_validation.rs): concrete navigator operations and bounded observation of original receipts | [Workspace lifecycle](../../docs/spec/workspace/workspace-switch-contract.md) |
| `files` | [editor](src/files/editor.rs), [draft store](src/files/drafts/store.rs), [draft delivery](src/files/drafts/delivery.rs): local editor policies, exact-root directory watching, original draft captures and delivery tickets | [File admission](../../docs/spec/architecture/pi-rpc-gui-contract.md), [draft restoration](../../docs/spec/workspace/workspace-dock-snapshot-contract.md) |
| `files::git` (private) | [Git jobs](src/files/git.rs), [job tests](src/files/git/tests.rs): memory-only admission and blocking exact-root jobs injected into the selected Files owner | [Git GUI slice](../../docs/plans/git-files-ui/README.md) |
| `loader` (private) | [capture](src/loader/capture.rs), [discovery](src/loader/discovery.rs): saved/live dock capture, restore eligibility and scoped session/model discovery. Project model discovery needs no workspace acquisition. | [Dock snapshots](../../docs/spec/workspace/workspace-dock-snapshot-contract.md), [composer settings](../../docs/spec/sessions/session-settings-contract.md) |
| `workspaces` | [owner adapter](src/workspaces.rs), [terminal](src/workspaces/terminal.rs) with [environment](src/workspaces/terminal/environment.rs), [instrumentation](src/workspaces/terminal/instrumentation.rs), [managed](src/workspaces/terminal/managed.rs) and [wait](src/workspaces/terminal/wait.rs): opaque Backend acquisition/retirement tokens, scoped terminal admission, actual PTY cleanup and the terminal agent lifecycle | [Workspace lifecycle](../../docs/spec/workspace/workspace-switch-contract.md), [retained PTYs](../../docs/spec/workspace/workspace-dock-snapshot-contract.md#terminal-tabs-and-retained-ptys) |
| `windows` | [native](src/windows/native.rs): application-port implementations and native root construction | [Launch ownership](../../docs/spec/architecture/directory-structure.md), [window chrome](../../docs/spec/ui/gpui-window-chrome.md) |
| `logging` | [lifetime](src/logging/lifetime.rs), [event inventory](src/instrumentation.rs): take-once process guard and concrete Desktop instrumentation | [Logging](../../crates/logging/README.md) |

The public compatibility exports in `lib.rs` preserve `agent`, `startup`,
`persistence`, `project_validation`, `native`, `logging_lifetime`, `discovery`,
`draft_delivery`, `file_drafts`, `dock_to_gpui` and the terminal adapter types.
They refer to the owning implementation; there are no duplicate source trees.

## Tests and checks

| Behavior | Test entrypoints |
| --- | --- |
| Built-in agent choices | [registration](src/agents/registration/tests.rs) |
| Activation, recovery and original owner/writer admission | [startup](tests/startup.rs), [recovery](tests/recovery.rs) |
| Paired writer finalization, deadlines and client events | [writers](tests/writers.rs), [client events](tests/client_events.rs) |
| Scoped discovery, saved history and persisted geometry capture | [capture](tests/capture.rs), [capture unit tests](src/loader/capture/tests.rs), [project settings](src/loader/discovery/tests/project_settings.rs) |
| Draft restoration, save/discard races, file input, readonly images and structure monitoring | [files](tests/files.rs), [file surface](tests/files_surface.rs), [images](tests/file_images.rs), [tree watch](tests/file_tree_watch.rs), [delivery](src/files/drafts/delivery/tests.rs) |
| Canonical folder identity, menus and removal | [project validation](tests/project_validation.rs), [native menu controls](src/app/startup/navigation/tests/native_menu_controls.rs), [removal](src/app/startup/removal/tests.rs) |
| Bounded retries, PTY cleanup and take-once logging shutdown | [request wait](src/app/startup/request_wait/tests.rs), [terminal](src/workspaces/terminal/tests.rs), [logging lifetime](src/logging/lifetime/tests.rs) |

The [root README](../../README.md) is command authority. Use the package checks
in the edit loop, then run the relevant tests:

```sh
cargo ck -p octarium-desktop --locked --offline
cargo ckt -p octarium-desktop --locked --offline
cargo nextest run -p octarium-desktop --locked --offline
cargo nextest run -p octarium-ui-framework --test ui_architecture --locked --offline
```

Run the root README workspace validation before hand-off. Interactive launch uses
`cargo run --locked --bin octarium-ui`. Offline checks require cached dependencies.
Package tests exercise concrete adapters and virtual UI; native OS interaction
requires separate verification.

## Lifecycle details

Bootstrap creates the only logger guard before GPUI and services. Native close
and bootstrap fallback share its take-once lifetime. Normal root close retains
its original request through business cleanup and a separate bounded logging
phase off the UI thread. No adapter lazily starts a writer. Application-level
OS quit/kill coverage is separate.

Owned Saved and Pathless dock slots seed restoration before discovery. Unknown
provenance stays conservative. Bound opaque Codex history restores from its
persisted agent/native authority even when enumeration fails and the project
default changes. The [cold-start regression](tests/capture/codex.rs) uses the
native App Server fixture.

## Related routes

- [ui-app](../../crates/ui-app/README.md) owns retained feature coordination, publication and close decisions.
- [ui-shell](../../crates/ui-shell/README.md) owns native chrome options; [ui-workspace](../../crates/ui-workspace/README.md) owns mounted layout/navigation.
- [Files](../../crates/ui-files/README.md) and [Terminal](../../crates/ui-terminal/README.md) own feature surfaces.
- [Packaging](../../docs/plans/desktop-distribution/packaging.md) and [macOS release](../../docs/plans/desktop-distribution/macos-release.md) cover distribution and native acceptance.

[Current status](../../docs/plans/current-status.md) records earlier local B1-B5
acceptance. Historical receipts apply to their original source and scope; this
index records no fresh runtime result.

Before GPUI implementation read the [Kit skill](../../.agents/skills/gpui-kit/SKILL.md).
For layout, styling, interaction states or UI review also read the
[design guides skill](../../.agents/skills/gpui-kit-design-guides/SKILL.md).
