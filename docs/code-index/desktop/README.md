# Desktop composition

[Code index](../README.md) · [Documentation](../../README.md)

[Startup flow](../flows.md#启动与依赖注入) · [Workspace flow](../flows.md#工作区选择与显式关闭) · [Scoped verification](../verification.md#启动与工作区)

This branch follows desktop launch into the retained application, shell and
workspace views. Read the package that owns the change, then follow its contract
and test links; this index adds no behavioral requirements.

## Choose an owner

| Task trigger | Start here | Boundary |
| --- | --- | --- |
| Process launch, concrete local Backend adapters, startup stores, native resource construction | [octarium-desktop](../../../apps/octarium-desktop/README.md) | Executable and concrete infrastructure composition |
| Startup publication, retained workspace selection, cross-feature callbacks, native close or paired writer retirement | [ui-app](../../../crates/ui-app/README.md) | Application policy and retained feature ownership |
| Pane chrome, drawer selection, resize behavior, floating notices or native titlebar options | [ui-shell](../../../crates/ui-shell/README.md) | Host-supplied views, labels and emitted actions |
| Navigator rows, dock insertion/restore, Material tabs or exact mounted close targets | [ui-workspace](../../../crates/ui-workspace/README.md) | Neutral retained layout and navigation presentation |

## Follow the composition path

1. [Desktop main](../../../apps/octarium-desktop/src/main.rs) enters
   [bootstrap](../../../apps/octarium-desktop/src/composition/bootstrap.rs), which
   initializes Kit and themes before opening the window.
2. [Native composition](../../../apps/octarium-desktop/src/windows/native.rs)
   captures [agent registration](../../../apps/octarium-desktop/src/agents/registration.rs) and supplies concrete resources to the [application launch seam](../../../crates/ui-app/src/launch.rs).
3. [AppView](../../../crates/ui-app/src/app.rs) retains Shell and Settings, adopts
   startup resources, and coordinates selected and resident workspace features.
4. [ShellView](../../../crates/ui-shell/src/view.rs) mounts supplied slots;
   [workspace navigation](../../../crates/ui-workspace/src/navigation.rs) emits
   intents and [dock hosting](../../../crates/ui-workspace/src/dock.rs) retains views.

For generic window/panel hosting use the [framework facade](../../../crates/ui-framework/src/lib.rs).
Feature internals continue through the [conversation](../conversation/README.md),
[surfaces](../surfaces/README.md) and [core](../core/README.md) branches.

## Authority and verification

[Directory structure](../../spec/architecture/directory-structure.md) and
[UI module guidelines](../../spec/ui/ui-module-guidelines.md) govern ownership.
Some contracts retain earlier module names and historical verification receipts;
the package pages link the current source entrypoints. The
[current status](../../plans/current-status.md) records local B1–B5 acceptance;
historical open gates describe their original increments. Remote plans and native
OS acceptance retain their separate scopes.

The [root README](../../../README.md) is command authority. Package pages give
scoped forms and test entrypoints, not new test results. For GPUI implementation
read the [GPUI Kit skill](../../../.agents/skills/gpui-kit/SKILL.md); for layout,
styling, interaction states or UI review also read the
[design guides skill](../../../.agents/skills/gpui-kit-design-guides/SKILL.md).
