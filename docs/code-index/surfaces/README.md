# Shared UI and work surfaces

[Code index](../README.md) · [Documentation](../../README.md)

[Dock flow](../flows.md#dock-页面接入与恢复) · [Files flow](../flows.md#文件编辑与预览) · [Scoped verification](../verification.md#共享-ui-与本地化)

Read this branch for reusable presentation, retained file/settings/terminal
surfaces, and the framework that hosts pages. Each crate page routes to its
facade, meaningful module groups, behavioral contracts and verification owners.

## Choose an owner

| Task | Crate page | Responsibility |
| --- | --- | --- |
| Change a shared visual role, palette, font resolution or product icon family | [ui-theme](../../../crates/ui-theme/README.md) | Material identity, tokens, theme application, icon family and font inheritance |
| Change repeated controls or retained value selectors | [ui-component](../../../crates/ui-component/README.md) | Shared recipes and selector/selection behavior; package is `octarium-component` |
| Change a field, composer surface, attachment rail or composer action | [ui-composer](../../../crates/ui-composer/README.md) | Shared fields, composer geometry, attachment presentation and round actions; package is `octarium-ui-composer` |
| Register a page, adapt dock snapshots or fence close requests | [ui-framework](../../../crates/ui-framework/README.md) | Retained page registry, live dock and normal Root/window hosting |
| Change file navigation, canonical editor lifetime, save or preview | [ui-files](../../../crates/ui-files/README.md) | Lazy tree, retained buffers, policy ports and Files host adapter |
| Change appearance, font, language or syntax-resource settings | [ui-settings](../../../crates/ui-settings/README.md) | Retained preference state, dialog controls and typed change sink |
| Change grammar/theme resources or background highlighting | [ui-syntax](../../../crates/ui-syntax/README.md) | Validated resource registry, parsing and retained editor adapter |
| Change terminal rendering, input, launch settlement or retirement | [ui-terminal](../../../crates/ui-terminal/README.md) | Runtime-neutral terminal view and retained lifecycle |
| Change literal/Markdown rendering, selection, Copy or preview anchors | [ui-text](../../../crates/ui-text/README.md) | Original-source rendering, retained text geometry and Markdown adapters |

## Boundaries and contracts

The [directory contract](../../spec/architecture/directory-structure.md) and
[UI module guidelines](../../spec/ui/ui-module-guidelines.md) define package
ownership. Features keep commands and resource policy; shared widgets compose
presentation. Framework host identities do not authorize backend operations.

For visual work, start with [DESIGN.md](../../../DESIGN.md) and the
[shared UI style system](../../spec/ui/ui-style-system.md). Follow the
[GPUI Kit skill](../../../.agents/skills/gpui-kit/SKILL.md) for implementation and
[design guides skill](../../../.agents/skills/gpui-kit-design-guides/SKILL.md) for
layout, styling, interaction states and review. This index does not copy them.

## Verification and status

The [root README](../../../README.md) is the command authority. Crate pages show
scoped forms of its serial locked/offline checks and identify relevant test
owners. Architecture tests live in `ui-framework`; native width targets live in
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
