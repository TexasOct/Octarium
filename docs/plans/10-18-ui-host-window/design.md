# C2 Design

Use the [parent design](../10-18-ui-host-framework/design.md) and
[target tree](../10-18-ui-host-framework/implement.md#target-file-tree).

Own framework `window.rs`, `window/close.rs` and `tests/window_host.rs`;
Application `launch.rs` and selected facade exports; Desktop bootstrap launch
call; narrow Shell chrome/config exports needed for launch. C1 supplies the
identity and captured-close protocol. Shared `close.rs` remains generic.

WindowHost installs normal Root facilities after Kit/plugin initialization.
Application provides content, chrome options and a closure bound to original
shutdown authority. Repeated OS close requests use one pending obligation;
Cancel restores a usable window, and acceptance removes only its current host.
Application shutdown is never replaced by a window-local finalizer.

Shell retains header geometry, native controls and drag presentation. Desktop
retains concrete adapters and startup resources. Fix the observed old Workspace
launch reference as part of this host integration, without broad B5 repair.

TestPlatform multi-root tests establish state/routing and teardown order. Actual
OS hit testing, compositor rendering and window movement require separate native
evidence; this child does not silently operate the real desktop.
