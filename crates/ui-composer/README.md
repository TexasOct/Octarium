# ui-composer — shared draft surfaces

[Surfaces](../../docs/code-index/surfaces/README.md) · [Code index](../../docs/code-index/README.md)

The Cargo package is **`octarium-ui-composer`**. It owns the product input
presentation: single-line fields, multiline drafts, and the draft composer's
frame, editor metrics, toolbar, attachment rail and round actions. Features
retain their editor entities, drafts, catalogs, validation, import jobs and
command callbacks.

Read here when a field or draft surface must change consistently across the
session composer and the guided workspace draft.

- [Manifest](Cargo.toml)
- [Facade](src/lib.rs)
- [Composer surface](src/composer.rs)
- [Attachment rail](src/attachments.rs)
- [Shared style ownership](../../docs/spec/ui/ui-style-system.md)

## Module groups

| Group / source | Responsibility | Contract route |
| --- | --- | --- |
| [lib.rs](src/lib.rs) | `input`/`textarea` recipes; Kit owns rest/focus/disabled appearance, this crate owns the product radius and editor padding | [Style system](../../docs/spec/ui/ui-style-system.md) |
| [composer.rs](src/composer.rs) | Reading-column ceiling, composer region, gutter/text inset, editor metrics, the composable [`InputArea`](src/composer.rs) builder (attachments, hint, leading controls, trailing actions), round `send`/`stop`/`attach` actions, the model/thinking trigger chrome, and the Enter-submit interaction | [Style system](../../docs/spec/ui/ui-style-system.md), [component foundations](../../docs/spec/ui/ui-component-foundations-contract.md) |
| [attachments.rs](src/attachments.rs) | Attachment tile/rail presentation: shared silhouette, remove affordance, open hook and optional status element; payload, jobs and preview decoding stay with the feature | [Style system](../../docs/spec/ui/ui-style-system.md), [composer transitions](../../docs/spec/sessions/session-composer-transitions-contract.md#pending-images) |

`octarium_component::input` re-exports the two field recipes for existing call
sites; `octarium_ui_message::layout` re-exports the composer geometry for the
transcript's reading-column foundation. Neither copy owns a second value.

## Follow a change

- A field's rest/hover/focus appearance: change the Kit variant first, then the
  product recipe here.
- A draft region, frame, editor padding or toolbar alignment: edit
  `composer.rs` only; the session composer and the workspace draft both build
  `InputArea`, so the bottom input is one component.
- A composable slot (attachments, hint, leading controls, trailing actions) or
  the Enter-submit interaction: extend `InputArea`/`SubmitOnEnter` here rather
  than adding page-local copies.
- Model/thinking adjacency and divider placement: use `InputArea::settings`
  with optional rendered slots. `setting_value` and `setting_value_with_icon`
  own truncation and icon/text metrics; `thinking_label` supplies protocol display
  names. Capability checks and picker entities remain with the hosts.
- A round action, attachment tile/rail or model/thinking trigger: use
  `round_action`, `AttachmentRail` or `setting_trigger`; the retained
  searchable/plain `octarium_component::picker::Picker` composes that trigger, and
  catalog, import queue and command admission stay in the feature.
- Column width, gutter or text inset tokens: continue to
  [ui-theme](../ui-theme/README.md); this crate resolves them against a parent.

## Tests and checks

The [root README](../../README.md) is command authority. Scoped examples:

```sh
cargo check -p octarium-ui-composer --all-targets --locked --offline
cargo test -p octarium-ui-composer --all-targets --locked --offline
```

Composer geometry is pinned by [ui-sessions reading-layout tests](../ui-sessions/src/panel/tests/reading_layout.rs)
and the rendered draft page by [ui-app navigation controls](../ui-app/src/app/tests/selected_controls/navigation_controls.rs).
