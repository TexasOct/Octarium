# Shared UI and work surfaces

[Code index](../README.md) · [Documentation](../../README.md)

[Dock flow](../flows.md#dock-页面接入与恢复) · [Files flow](../flows.md#文件编辑与预览) · [Scoped verification](../verification.md#共享-ui-与本地化)

Read this branch for reusable presentation, retained file/settings/terminal
surfaces, and the framework that hosts pages. Each crate page routes to its
facade, meaningful module groups, behavioral contracts and verification owners.

## Choose an owner

| Task | Crate page | Responsibility |
| --- | --- | --- |
| Change a shared visual role, palette, font resolution or product icon family | [ui-theme](../../../ui/ui-theme/README.md) | Material identity, tokens, Quiet palette data, icon family and the reading-family rule |
| Change repeated controls, fields or composer surfaces | [ui-theme/src/style.rs](../../../ui/ui-theme/src/style.rs) | The NSH adapter owns the live recipes; the retired widget kit (`octarium-component`) and composer skin were removed on 2026-11-09 |
| Compose retained Modern Pane tabs, Settings sidebar/page or fenced terminal actions | [client NSH implementation](../../../apps/octarium-client/src/nsh/README.md) | `app/surfaces.rs`, `ui/dock/tabs.rs`, `window/pane/projection.rs`; dock presentation stays separate from `window/closing.rs` receipt custody and `window/persistence.rs` restore; `ui-framework` was [retired](../../../.archive/nsh-client-ui-boundary/README.md) and its legacy GPUI reference sources have been removed (available in Git history) |
| Change file navigation, canonical editor lifetime, save, preview or the Git pane | [ui-files](../../../ui/ui-files/README.md) | Tree actor, retained buffers, Git reader, their I/O seams and NSH panes; Wire adapters in client `ipc/` |
| Change appearance, font, language or syntax-theme settings | [ui-settings](../../../ui/ui-settings/README.md) | Preference state, per-category custody, the coordinator worker and the Settings page |
| Change grammar/theme resources or background highlighting | [ui-syntax](../../../ui/ui-syntax/README.md) | Validated resource registry, parsing, the syntax service and the NSH editor highlighter |
| Change terminal rendering, input, launch settlement or retirement | [ui-terminal](../../../ui/ui-terminal/README.md) | Runtime-neutral terminal view and retained lifecycle |
| Change literal/Markdown rendering, selection, Copy or preview anchors | [ui-text](../../../ui/ui-text/README.md) | Original-source rendering, retained text geometry and Markdown adapters |

## Boundaries and contracts

The [directory contract](../../spec/architecture/directory-structure.md) and
[UI module guidelines](../../spec/ui/ui-module-guidelines.md) define package
ownership. Features keep commands and resource policy; shared widgets compose
presentation. [Dock splitter](../../../ui/ui-surface/src/dock/splitter.rs)
and [drawer resize](../../../ui/ui-surface/src/drawer/resize.rs) interactions
live in `ui-surface`; topology, shell width projection, and layout persistence
stay in the client. Framework host identities do not authorize backend operations.

For visual work, start with [DESIGN.md](../../../DESIGN.md) and the
[shared UI style system](../../spec/ui/ui-style-system.md), then load the relevant
[UI contract](../../spec/ui/README.md) and [NSH boundary](../../../apps/octarium-client/src/nsh/README.md).
Former GPUI skills are not bundled; historical restoration is not a prerequisite
for current layout, styling, interaction-state or review work.

## Verification and status

The [root README](../../../README.md) is the command authority. Crate pages show
scoped forms of its serial locked/offline checks and identify relevant test
owners. Architecture guards live in `apps/octarium-client/tests/architecture.rs`; native width targets live in
`ui-theme`. Neither source navigation nor this documentation edit is a test run.

Contracts are active behavioral references with their own bounded acceptance.
The [plans index](../../plans/README.md) separates active plans, historical
checkpoints and archived deliveries; implementation presence or archive status
alone does not establish complete acceptance. GPUI virtual-window evidence does
not prove desktop compositor pixels, OS accessibility or actual native input.

## Adjacent branches

- [Desktop composition](../desktop/README.md): application injection, shell,
  workspace placement, startup, persistence and final close orchestration.
- [Core services](../core/README.md): domain identities, file containment,
  preferences, concrete PTY services and protocol ownership.
- [Conversation](../conversation/README.md): message rendering consumers,
  session controls and retained Subagents surfaces.
