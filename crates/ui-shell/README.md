# octarium-ui-shell

[Desktop composition](../../docs/code-index/desktop/README.md) · [Code index](../../docs/code-index/README.md)

Owns the retained shell frame: navigator/center/right-drawer slots, workspace
header controls, pane resizing, platform chrome and dismissible notices. Read
this package for shell layout, drawer selection, native drag/control regions,
host label hydration or pane preference projection.

## Entrypoints and boundaries

- [Cargo manifest](Cargo.toml): Kit, shared components and theme; application policy arrives from the host.
- [Library facade](src/lib.rs): exports platform window options, chrome metrics, `ShellPanelPreferences`, `NoticeKind` and view interfaces.
- [view.rs](src/view.rs): `ShellView`, `ShellSlots`, `ShellLabels`, `ShellAction`, `DrawerPane` and the host launcher projection.

[ui-app](../ui-app/README.md) supplies retained feature views, localized labels and action
handlers. The shell renders them and emits actions; canonical workspace identity,
resource acquisition, persistence workers and close decisions belong to their
application/Backend owners.

## Module groups

| Responsibility | Current source | Contract routing |
| --- | --- | --- |
| Retained slots, label/title hydration and supplied center tabs | [view.rs](src/view.rs) | [UI ownership and presentation](../../docs/spec/ui/ui-module-guidelines.md), [window placement](../../.archive/gpui-widget-kit/window-chrome.md) |
| Drawer choice, host Subagents content and emitted shell actions | [view.rs](src/view.rs) | [Window chrome](../../.archive/gpui-widget-kit/window-chrome.md), [Subagents host semantics](../../docs/spec/sessions/subagent-observation-contract.md) |
| Live resizable columns, divider state and preference adoption/projection | [view.rs](src/view.rs), [geometry.rs](src/geometry.rs) | [Shell drawer widths](../../.archive/gpui-widget-kit/window-chrome.md), [preference persistence ownership](../../docs/spec/workspace/client-preference-persistence-contract.md) |
| Platform window options, traffic-light clearance, titlebar spacer and native controls | [chrome.rs](src/chrome.rs) | [GPUI window chrome](../../.archive/gpui-widget-kit/window-chrome.md) |
| Ordered notice storage, severity, duplicate suppression and dismissal | [notices.rs](src/notices.rs), [view.rs](src/view.rs) | [Floating notice presentation](../../docs/spec/ui/ui-module-guidelines.md) |

`ShellView::set_workspace_context_visible(false)` omits workspace breadcrumbs,
the drawer column and its toggle for unbound creation pages, without mutating
retained titles, drawer selection or pane preferences. Restoring the context
projects the original workspace chrome and visibility again. `files_visible()`
projects the effective Files visibility from context, pane preference, drawer choice
and mounted content. App observes Shell notifications to gate tree listing without
coupling presentation to selected-project monitoring authority.

The Files/Subagents drawer changes the content mounted into one shell region.
Host placement and session authority remain in the feature/application branches.
The current frame also accepts a retained center tab view; tab resource policy
continues through [workspace](../ui-workspace/README.md) and the application close owners.

The Quiet frame has one window-wide native chrome row with the octarium brand,
drawer toggles and host-projected project/workspace breadcrumb. No branch is
shown without a real host fact. `set_git_context` mounts the host's retained
branch/worktree view beside the breadcrumb without moving native drag ownership.
The Files/Git/Subagents choice sits in main's original top control band; content
fills the space below it. Git appears when the host supplies `set_git_drawer`.
Files/Subagents retain main's FileText/Bot icons, sizes, insets and gap; Git uses
the existing product GitBranch asset with the same recipe. The navigator heading
starts below chrome, while the production
Dock keeps its own tab band (an explicitly
supplied retained center tab view uses that same below-chrome position).
The Quiet frame fills each resizable slot with a continuous surface rather than
inset pane cards; resize handles paint a fine boundary without changing their hit
area. The drawer's inset 8/5-radius choice uses stock small Buttons and neutral
raised selection. The 42 px native band, 88 px macOS drag minimum and
navigator/center/drawer minima of 280/480/180 px remain unchanged. Placement,
restore and drag rules still follow the chrome and workspace contracts above.
The navigator owns its own title/search rhythm below chrome, independent of the
Dock band height. The shell-owned fixed Settings footer shares navigator insets,
uses the smaller navigation text/glyph tier and includes a separator plus the
platform Cmd/Ctrl+, hint; application policy owns that shortcut's dispatch.

## Tests and checks

| Concern | Test entrypoints |
| --- | --- |
| Workspace band placement and host action emission | [view/tests/band.rs](src/view/tests/band.rs) |
| Inset drawer choice, retained content switching and restored choice | [view/tests/drawer.rs](src/view/tests/drawer.rs) |
| Continuous pane boundaries, labeled footer ownership and fullscreen native clearance | [view/tests/panes.rs](src/view/tests/panes.rs) |
| Live divider geometry and retained slots | [view/tests/resizing.rs](src/view/tests/resizing.rs), [view/tests/retained_slots.rs](src/view/tests/retained_slots.rs) |
| Platform option strategy and minimum drag spacer | [chrome/tests.rs](src/chrome/tests.rs) |
| Notice ordering, duplicate errors and exact dismissal | [notices/tests.rs](src/notices/tests.rs) |

[view/tests.rs](src/view/tests.rs) declares the virtual
view test groups. The [root README](../../README.md) is command authority;
scoped examples are:

```sh
cargo check -p octarium-ui-shell --all-targets --locked --offline
cargo test -p octarium-ui-shell --all-targets --locked --offline -- --test-threads=1
```

For platform chrome changes also follow the native checks in the
[chrome contract](../../.archive/gpui-widget-kit/window-chrome.md). Virtual geometry and
current-platform option tests do not prove another OS build, native dragging,
traffic-light interaction or compositor output.

## Related routes and status

- [ui-app](../ui-app/README.md): action policy, locale resolution, settings opening and resource lifecycle.
- [ui-workspace](../ui-workspace/README.md): navigator and workspace Dock adapters; [ui-framework](../ui-framework/README.md) owns the production Dock skin.
- [Theme](../ui-theme/README.md) and [shared components](../ui-component/README.md): tokens and reusable controls.
- [Design contract](../../DESIGN.md) and [UI style system](../../docs/spec/ui/ui-style-system.md): current styling authority; [preview guide](../../docs/previews/README.md) explains reference/evidence limits.

This page indexes current source. Historical contract references to former
`ui/shell` paths describe prior ownership layouts; follow the current facade and
[application page](../ui-app/README.md) for close/persistence coordination. Documentation
and virtual fixtures alone do not establish whole-desktop native acceptance.

Before GPUI implementation read the [Kit skill](../../.agents/skills/gpui-kit/SKILL.md);
for layout, styling, interaction states or UI review also read the
[design guides skill](../../.agents/skills/gpui-kit-design-guides/SKILL.md).
