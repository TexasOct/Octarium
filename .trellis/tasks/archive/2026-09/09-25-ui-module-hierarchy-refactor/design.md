# UI module hierarchy design

## Context and current boundaries

`src/main.rs` calls `minipi_ui::ui::open_app(cx)`, making that function the existing public UI boundary. `src/file/mod.rs` demonstrates a suitable module pattern: a small facade, private implementation modules, and narrow `pub(crate)` re-exports.

At planning time, `src/ui.rs` was measured at 6,447 lines. The recovered pre-refactor snapshot used for final verification contains 6,607 lines. It owns app startup, `AppView`, workspace/session selection, persistence and close coordination, background event delivery, theme controls, file surface wiring, window chrome, sidebar rendering, and shell rendering. Its child modules are also oversized: `session_controller.rs` is approximately 7,721 lines and `session_panel.rs` approximately 3,559 lines. Existing boundaries include `session_resource.rs` (UI-neutral retained state), `workspace_dock.rs`, and `workspace_navigator.rs`.

Other layer contracts remain in their current owners: Pi process/protocol in `src/pi/`, replayable projections in `src/domain.rs`, file concepts and panels in `src/file/`, persistence in `src/persistence/`, theme tokens in `src/theme/`, and workspace identity/layout contracts in `src/workspace_state/`. UI modules consume these contracts and must not take over their ownership.

## Target tree (resolved leaf placement)

```text
src/
├── ui.rs                         # facade; declares private ui implementation tree
└── ui/
    ├── app.rs                    # AppView state, construction, render composition
    ├── launch.rs                 # open_app, window options, close-handler registration
    ├── shell/
    │   ├── mod.rs
    │   ├── layout.rs             # outer shell and region composition
    │   ├── chrome.rs             # title-bar placement, drag regions, native controls
    │   ├── background.rs         # event channel, catalog loading, update draining
    │   ├── close.rs              # native close and bounded shutdown/flush sequence
    │   ├── persistence.rs        # snapshot capture, restore coordination, scheduling
    │   └── notices.rs            # global notice and close-decision presentation
    ├── workspace/
    │   ├── mod.rs
    │   ├── navigator.rs          # project/workspace navigation UI
    │   ├── switch.rs             # prepare/commit/cancel workspace transitions
    │   ├── dock.rs               # recursive dock restore and panel registration
    │   └── files.rs              # file surface mounting and workspace file actions
    ├── sessions/
    │   ├── mod.rs
    │   ├── catalog.rs            # catalog projection and session discovery UI data
    │   ├── sidebar.rs            # session list and ordering; uses session status widgets
    │   ├── status.rs             # session-only chips/badges; not a cross-feature component
    │   ├── commands.rs           # shell-to-controller actions and panel sinks
    │   ├── controller.rs         # SessionId command/lifecycle coordinator facade
    │   ├── controller/
    │   │   ├── backend.rs        # injected runtime adapter and worker spawning
    │   │   ├── commands.rs       # command routing and feedback
    │   │   ├── runtime.rs        # runtime polling and generation checks
    │   │   ├── lifecycle.rs      # stop/end/close coordination
    │   │   └── projection.rs     # response/event projection into retained state
    │   ├── resource.rs           # UI-neutral retained per-session state facade
    │   ├── resource/
    │   │   ├── state.rs          # session state and transitions
    │   │   ├── routing.rs        # session/resource identity and event routing
    │   │   └── workspace.rs      # workspace switch preparation/release state
    │   ├── panel.rs              # dock-facing session panel facade
    │   └── panel/
    │       ├── transcript.rs     # transcript composition and row virtualization
    │       ├── rows.rs           # message, marker, diagnostic, streaming rows
    │       ├── composer.rs       # draft, input and submission surface
    │       ├── activity.rs       # status/model/thinking/activity surfaces
    │       └── extensions.rs     # extension dialog and reply interactions
    ├── settings/
    │   ├── mod.rs
    │   └── appearance.rs         # appearance selection and pending overrides
    ├── components/
    │   ├── mod.rs
    │   └── controls.rs           # compact outlined controls reused by shell/workspace/sessions
    └── test_support/
        ├── mod.rs                # shared UI test fixtures under cfg(test)
        ├── app.rs                # app/window and theme fixtures
        ├── pi.rs                 # session summaries reused by controller/resource tests
        └── performance.rs        # GPUI-neutral test counters and render samples
```

The approved tree is a responsibility map, not a requirement to create empty files. All primary branches and controller/resource/panel responsibilities are preserved. Leaf placement was resolved from actual callers:

- `sessions/commands.rs` separates shell actions and sink installation from controller-side delivery. `controller/backend.rs` isolates the injected transport/worker interface without taking process ownership from `pi`.
- Session chips belong in `sessions/status.rs`; both shell notices share a local `notice_bar` in `shell/notices.rs`. Only compact outlined controls have consumers across shell, workspace, and sessions and therefore belong in `components`.
- Shared test support contains app initialization, session summary fixtures, and performance observations. File/close fixtures remain in `app/tests.rs` because their consumers are app integration tests; no empty `test_support/files.rs` is added.
- App, controller, resource and panel tests use ordinary nested Rust modules. The existing performance fixture keeps its exact test-only include, which the architecture guard explicitly checks.

These refinements apply the reviewed ownership/reuse rules without changing user-visible behavior. New child files remain under their feature owner.

## Ownership and dependency direction

- `ui.rs` owns only module declarations and the stable `pub fn open_app(cx: &mut App)` re-export or delegation.
- `app` composes shell, workspace, session, and appearance surfaces. State is grouped into `WorkspaceUiState`, `SessionUiState`, `FileUiState`, `ShutdownState`, `SavedUiState`, `BackgroundState`, `AppearanceState`, and `ShellState`; shell/features access only the groups needed for their transitions.
- `shell` owns window lifecycle, chrome, outer layout, global background events and persistence orchestration. It does not own Pi protocol decoding or domain projection rules.
- `workspace` owns UI coordination of workspace navigation, dock layout and file surface mounting. Workspace IDs and snapshots remain in `workspace_state`.
- `sessions` owns session-specific UI coordination. Runtime process ownership and protocol types remain in `pi`; catalog/domain projection contracts remain in `domain`; retained presentation state stays separated from GPUI rendering.
- `components` is private to `ui`. A component moves here only when it has multiple real call sites across feature areas and a stable presentation contract. Feature-specific widgets remain with their feature. The current shared module contains only `controls.rs`; session status widgets remain in `sessions` and shell notice chrome remains in `shell`.
- `test_support` is compiled only for tests and is not a production API. Share a fixture only when it has consumers in more than one test area; app-only file fixtures remain in `app/tests.rs`.
- Dependencies point from feature modules toward shared UI components and existing domain/service contracts. Shared components do not depend on app or feature modules. Avoid sibling cycles; pass callbacks/sinks or small typed contracts at integration seams.
- Keep modules private by default. Re-export only the UI entry point publicly; use `pub(super)` / `pub(crate)` only where a real caller crosses a boundary.

## Extraction mapping

| Existing responsibility | Destination |
|---|---|
| `AppView`, render composition and shell state | `app.rs`, `shell/layout.rs` |
| Workspace switch state and transitions | `workspace/switch.rs` |
| Session frame wake channel, background events and catalog loading | `shell/background.rs` |
| Startup metadata and snapshot coordination | `shell/persistence.rs` |
| Native close, session shutdown and final flush | `shell/close.rs` |
| `ChromeHeader`, `ChromePlacement`, title-bar and Windows controls | `shell/chrome.rs` |
| File surface mounting, close and expansion | `workspace/files.rs` |
| `workspace_dock.rs` and `workspace_navigator.rs` | `workspace/dock.rs`, `workspace/navigator.rs` |
| App-level session actions, prompt routing, panel sinks and session-open coordination | `sessions/commands.rs` |
| Runtime adapter and test worker contract | `sessions/controller/backend.rs` |
| Status chips and icon badges used only by session navigation/presentation | `sessions/status.rs` |
| Compact outlined actions with shell, workspace and session consumers | `components/controls.rs` |
| Shared test fixtures with multiple test-area consumers | `test_support/{app,pi,performance}.rs`; app-only file fixtures remain in `app/tests.rs` |
| Session drag/sidebar/status/age formatting | `sessions/sidebar.rs` |
| Catalog loading and summary projection | `sessions/catalog.rs` |
| `session_controller.rs` command/runtime/lifecycle/projection blocks | `sessions/controller/*` |
| `session_resource.rs` retained-state groups | `sessions/resource/*` |
| `session_panel.rs` transcript, rows, composer, activity and extension blocks | `sessions/panel/*` |
| Repeated cross-feature presentation widgets | `components/*`, only after confirming multiple consumers; feature-owned status and notice widgets stay in their feature modules |
| Existing tests and common fixtures | `app/tests/`, `sessions/{controller,panel,resource}/tests/`, and dock tests; shared fixtures live in `test_support/{app,pi,performance}.rs` only where reused. App-only file fixtures remain in `app/tests.rs`. The sole `include!` is the existing performance fixture in the inline controller test module. |

Exact method and type placement is finalized from code during implementation; this design avoids assigning ownership based only on current file positions.

## Migration and compatibility

Extract behavior-preserving slices incrementally. Keep the existing public path `crate::ui::open_app(cx)` stable and avoid changing rendered output, event ordering, persistence semantics, window close timing, or runtime lifecycle. Each extraction should compile and pass focused tests before the next boundary moves. Private imports and narrow re-exports may change as modules are introduced. Update tests only to follow moved implementation; do not weaken assertions.

Rollback is file-local: revert the latest extraction commit/change and restore its prior module declarations and imports. No persistence schema or external API migration is planned.
