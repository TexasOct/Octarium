# UI component foundations and production adoption（已退役）

> **2026-11-09 退役**：本文约束的 `octarium-component` 已删除。规则本身（何时提炼共享 widget、
> 谁拥有 feature 内部样式、控件边界）仍然适用，但**没有**现行共享 widget owner：
> 新控件先留在功能 crate，等出现第二个真实调用方再讨论归属，不要重建这个包。

[UI contracts](../../docs/spec/ui/README.md) · [Spec index](../README.md)

## 1. Scope and trigger

Use this contract when reviewing or adopting the six foundations registered by
the archived `10-12-ui-component-foundations` task and the retained value selectors
subsequently adopted across settings, Files and Subagents. Their tests verify the new
interfaces. Production consumer migration requires the user's separate
confirmation; native appearance remains a separate acceptance gate.

The user confirmed adoption with “开始替换”. The current migration uses the
owners below; completed migration receipts are separate from foundation fixtures.

The current shared visual target is [Quiet](../../docs/spec/ui/ui-style-system.md), not Material 3.
Theme roles are implemented and shared recipe adoption is staged; this does not
accept all page overrides, page redesign or native appearance. The style system
owns the compatibility API, preset, font and zoom preservation rules.

## 2. Signatures and owners

The shared component paths below are relative to `crates/ui-component/src/`; the
retained session-panel helper paths are relative to `crates/ui-sessions/src/panel/`.

| Owner | Interface |
| --- | --- |
| `pane_tabs.rs` | `pane_header(id) -> Stateful<Div>`, `pane_tabs(id) -> Tabs`, `pane_tab(id, name, &App) -> Tab`, `pane_tab_icon(icon) -> Icon` |
| `pane_tabs.rs` | `dock_tabs(id) -> Tabs`, compatible `dock_tab(id, selected, &MaterialTokens) -> Tab`; Framework/Workspace use `themed_dock_tab(id, selected, disabled, &MaterialTokens, &App) -> Tab` for exact raised selection, with caller-owned Dock behavior |
| `overlay.rs` | `framed_popover(id, &App) -> Popover`; model popup uses a themed hairline without shadow; raw `popover(id).appearance(false)` stays unframed; no-context Popover/HoverCard keep Kit ring/shadow |
| `dialog.rs` | `actions() -> Div`; trailing decision layout, with caller-owned wrapping, alignment, callbacks and focus |
| `controls.rs` | `icon_action(id: impl Into<ElementId>, icon: impl Into<Icon>, label: impl Into<SharedString>) -> Button` |
| `controls.rs` | `action(id) -> Button`, `quiet_action(id) -> Button`, `selection_tile(id, selected, &MaterialTokens, &App) -> Button`; toolbar density and choice-surface presentation with caller-owned state |
| `selector.rs` | `Choice<V>::new(id, value, label)`, `Selector<V>::sync(choices, selected, searchable, choose, window, cx) -> Entity<SelectState<Choices<V>>>`, `select(id, state, label, &App) -> Select<D>`, `dismiss_before_input(window, cx)` |
| `settings.rs` | `value_select(id, state, label, &App) -> Select<D>`; settings-only presentation over `selector::select`, with caller-owned retained state |
| `sessions/panel/image_tile.rs` | `ImageTile::new(id, Arc<Image>, label, fallback, Presentation)`, `on_open(description, ImageOpenSink) -> Self`, `inherit_fallback_tone() -> Self`, `render(&MaterialTokens) -> ObservedElement<Stateful<Div>>` |
| `sessions/panel/setting_trigger.rs` | `setting_trigger(id, name, expanded, &FocusHandle, control, confirm) -> Stateful<Div>` |
| `sessions/panel/extension_binding.rs` | `ExtensionBinding::sync(Option<&ExtensionRequest>, input: &str, editor: &str) -> Option<DialogValues>`, `answer_eligible(request_id, pending) -> bool`, `answer_result(request_id, accepted)` |
| `sessions/panel/draft_binding.rs` | `DraftBinding::new(DraftSlot, String)`, `save(&str, &mut ConversationDrafts) -> bool`, `rebind(DraftSlot, &str, &mut ConversationDrafts) -> Option<String>`, `resource_changed(DraftSlot, &str, &mut ConversationDrafts, synchronize: bool) -> ResourceChange`, `refused(DraftSlot, String) -> String`, `accepted(DraftSlot, &str, &str) -> Option<String>` |

Shared controls are public modules in `octarium-component`; feature crates depend
on that shared boundary directly. The Session modules and their interfaces stay
private to the panel hierarchy. This introduces no backend/protocol change.

## 3. Contracts and ownership

- Pane helpers return stock Kit/Base controls. Callers retain selection,
  visible position/count, activation, scrolling and Dock behavior. Existing
  header/menu/tab density remains distinct from Quiet radius roles. Nested
  choices target `SEGMENTED_CONTAINER` / `SEGMENTED_ITEM` (8 / 5); ordinary Dock
  controls use `CONTROL` (6). Dock selected fill must be neutral raised with
  on-surface text, separate from hover and accent selection. These are staged
  presentation rules, not evidence that the unused pane helpers have adopters.
  Base Tab/Tabs keyboard navigation stays with Kit.
- `icon_action` returns the existing compact ghost Button. One localized label
  supplies its tooltip and accessible name. Callers retain disabled, size,
  variant, selection and click builders. `compact_outline` retains its body.
- Image tiles receive an already cached `Arc<Image>`. Thumbnail uses 120 x 84 px
  and Cover; gallery uses 152 px or single-tile 208 px height and Contain. An open
  callback receives the original allocation and caller-supplied description.
  Gallery layout, decoding cache and viewer state stay with callers.
  Prose galleries call `inherit_fallback_tone()` to preserve their surrounding
  foreground; thumbnail fallbacks retain the secondary foreground.
- Setting triggers retain the caller's focus handle and expanded state, use
  the Popover key context, and consume Confirm once. Pointer behavior, menu/list
  contents, Cancel capture, eligibility and dismissal remain caller-owned.
  Composer Model/Thinking deliberately use their original compact tinted Buttons
  with a provider-grouped searchable Popover/List and a checked PopupMenu. The user
  explicitly excluded these input controls from shared Select adoption.
- Value selectors use the pinned Kit `Select` and retain one `SelectState` per
  control. Callers provide authoritative values, accessible names, commands,
  option eligibility and loading/retry presentation. Programmatic `sync`
  never emits a command. Catalog/eligibility changes retain the active query.
  Selection reprojection waits for dismissal unless the authoritative value or
  the Kit's committed value changed. Track the last projected value separately:
  an unavailable authoritative value must not cause synchronization every frame.
  Feature owners keep their existing persistence and command paths.
- A compact Select needs a sized parent (`div().w(px(140.)).h(px(28.))`), because
  the Kit's semantic root fills its parent independently of trigger styling.
  Input destinations capture presses with `dismiss_before_input` so the Kit's
  outside-dismiss handler cannot consume the destination's first focus press.
  The registry is scoped by window and keeps weak state/focus handles. Close
  through synchronous `FocusHandle::dispatch_action(Cancel)` at the Select root;
  deferred `Window::dispatch_action` can leave the old popup handling that press.
  Locale additionally retains its per-window Root selection guard for trigger,
  option and padding presses, cancelled releases, and outside focus routing.
- Extension binding stores Input and Editor drafts independently by request
  identity. Unchanged identity leaves live widgets alone. Refusal preserves
  drafts; matched acceptance retires their archived values; expiry clears the
  bound request. Local correlation never replaces backend admission/deadlines.
- Draft binding saves pending editor text before changing slots, preserves exact
  whitespace and images, lets newer same-slot input win, and consumes a refusal
  guard for one resource notification. Editor clearing requires submitted slot
  and exact text. Domain payload clearing still requires the caller's
  `ConversationDrafts::replace_if_matches` check on text and images.
  `ResourceChange { preserved, replacement }` distinguishes the guarded observer
  early return from ordinary unchanged text. The caller supplies eligibility:
  active and either composer/panel focused or runtime slot changed. Consume the
  guard before testing eligibility, including inactive/unfocused notifications;
  false eligibility must neither save pending input nor change the bound slot.

Registration before adoption permits only narrowly documented `dead_code`
allowances for these staged interfaces. Remove them as callers migrate. Do not
add fake consumers or weaken the architecture guard to justify registration.

The control, image and binding owners have real production consumers.
The sidebar `pane_header`/`pane_tabs`/`pane_tab`/`pane_tab_icon` recipes currently
have no production callers; their fixtures do not establish migration.
Framework and Workspace do consume the separate `dock_tab`/`dock_tabs` recipes.
Compatible icon-only component Buttons use
`icon_action`, information thumbnails/galleries use ImageTile, Model/Thinking use
setting_trigger, and SessionPanel retains the two bindings plus its existing
widgets. Distinct labelled/base controls and the Dock engine keep their own
contracts. Existing constructor defaults, resource/sink authority, attachment
slot capture, Cancel handling and selected styling remain caller-owned.

Shared Select presentation consumers are UI fonts, locale and light/dark syntax themes.
The existing Subagents conversation Select uses the same
presentation recipe. Segmented controls, theme swatches and action menus retain
their existing interaction forms.

Files' `LanguageChooser` reuses `Choice` values but constructs its own compact
Select with a feature-owned delegate, query retention and applied/manual policy.
It is not an adopter of `selector::select` presentation. See the
[production inventory](archive-note.md) for current usage and counting
rules; shared definitions and internal calls are not additional business controls.

Updated theme roles do not establish feature migration. Apply the
[Quiet surface and shape rules](../../docs/spec/ui/ui-style-system.md), preserving
legacy panel consumers. The [Kit/input boundaries](../../docs/spec/ui/ui-style-system.md)
record retained internal visuals and the no-`cx` input background limitation;
these are not completed adoption or reasons to patch dependencies.

Fonts, locale and syntax-theme fields share `settings::value_select` for their
neutral container fill and focused/open border without an outer ring. The base
`selector::select` reads `sizing::VALUE_CONTROL_HEIGHT` and `spacing::MD` for its
frame and inset; compact consumers retain their overrides. Shell icon commands
also consume `controls::icon_action`. See the [UI style system](../../docs/spec/ui/ui-style-system.md)
for shared visual roles and the source entry points for future changes.

The composer retains `ModelList` in `sessions/panel/settings/model_list.rs` and a
per-open Thinking menu. Catalog changes refilter the existing model query, and
confirmation rechecks current eligibility, model identity or known available
Thinking level before invoking the originating session's sink. Draft and focus
ownership stay with SessionPanel.

## 4. Validation and error matrix

| Condition | Required observation |
| --- | --- |
| Enabled icon action | Pointer, real Tab focus, Enter and Space invoke the supplied callback |
| Disabled icon action | Pointer and keyboard do not invoke callbacks |
| Button `.selected(true)` | `Selectable::is_selected()` is true; Button styling does not imply `aria_selected` |
| Corrupt image | A bounded virtual wait observes the readable fallback in each presentation |
| Missing open callback | Pointer remains inert |
| Extension A/B/A switch | Independent unsent Input/Editor bytes round-trip |
| Foreign completion or refused extension answer | Bound request and its drafts remain intact |
| Accepted extension followed directly by another request | Completed widget text is not archived again |
| Same-slot late resource update with pending input | Pending editor input wins |
| Refused draft then resource notification | Submitted slot/text survive that notification |
| Inactive/unfocused resource notification | Consume refusal once, without saving/rebinding when ineligible |
| Accepted draft with mismatched slot or text | Editor is not cleared |
| Accepted sink introduces a newer resource draft | Exact newer bytes survive domain clearing and visible rebinding |
| Catalog refresh during model search | Query survives; new nonmatching models stay hidden; confirmation still targets the matching model |
| Session starts work before model confirmation | Valid model choice is delivered to the originating session; run and drafts survive |
| Another settings operation begins before model confirmation | No overlapping setter is delivered; current model and drafts survive |
| Unknown Thinking or unavailable theme/model | Original value and readable fallback remain available without a command or repeated synchronization |
| Outside selector press on an input | The same press closes the popup and permits destination focus/input |
| Locale item press released on another item | Locale and selected text remain unchanged |
| File language choice and workspace reopening | Canonical per-workspace preference changes while retained editor text/history survive |

## 5. Good, base and bad cases

Good: callers reuse a presentation recipe while retaining feature policy and
authoritative service/domain operations. Base: registered foundations compile
and their own fixtures pass before any production adoption. Bad: modifying
backend admission, production state or accessibility semantics to make a helper
test pass.

## 6. Required tests and assertion points

Run serial locked/offline Cargo checks with one target owner:

```sh
cargo +stable check --workspace --all-targets --locked --offline
cargo +stable test -p octarium-component --lib --locked --offline -- --test-threads=1
cargo +stable test -p octarium-component --lib controls --locked --offline -- --test-threads=1
cargo +stable test -p octarium-component --lib pane_tabs --locked --offline -- --test-threads=1
cargo +stable test -p octarium-ui-sessions --lib panel::tests --locked --offline -- --test-threads=1
cargo +stable test -p octarium-ui-framework --test ui_architecture --locked --offline -- --test-threads=1
cargo +stable clippy --workspace --all-targets --all-features --locked --offline -- -D warnings
```

For value selector changes, also run each adopter's serial `--lib` tests:
`octarium-ui-app` (`app::tests`), `octarium-ui-settings` (`view::tests`),
`octarium-ui-sessions` (`panel::tests`), `octarium-ui-files` and
`octarium-ui-subagents`.
Assert rendered option IDs, actual pointer/search/keyboard actions, exact drafts,
originating command effects, dynamic filtering, retained entities and focus.

Use actual pointer/keyboard input, accessible names and callback effects; assert
`Arc::ptr_eq` for image delivery and exact text/slot identity for bindings. Keep
formatting, source hashes, command exits and test counts with each receipt.
Virtual fixtures do not prove native pixels or production migration parity.
The user's behavior-focused test policy no longer pins decorative header/tab
heights, icon dimensions or gaps here. Production presentation values above
remain design guidance. Keep observed bounds when needed to locate a real
control or prove functional containment, rather than copying those design
values into assertions.

The confirmed adoption is recorded in
migration acceptance.
All 351 panel regressions and five shared component cases passed in the fixed
787-case UI execution; the full suite still failed four cases. Exact controls
restoring only the 25 migrated files reproduce all four failures with every
outside input held constant. Keep that qualified scope and the original failed
suite: architecture12/check/strict Clippy/format pass does not make the full UI
suite green. Native appearance and OS accessibility remain separate.

## 7. Wrong versus correct

```rust
// Wrong for a catalog-only refresh: the Kit setter clears an active search.
state.set_items(choices, window, cx);
state.set_selected_value(&current, window, cx);

// Correct: retain the query and reproject selection at the appropriate boundary.
selector.sync(choices, Some(current), true, choose, window, cx);
```

```rust
// Wrong: pointer activation does not establish a focused Root scope for Tab.
window.click(button_id.clone(), cx);
window.press("tab", cx);

// Correct: retain a fixture focus handle, paint it under stock Root, focus the
// scope, paint again, then send actual Tab/Enter/Space and check callback effects.
scope_focus.focus(window, cx);
```

Keep focus and rendering in separate virtual context updates. The Button
deliberately prevents mouse-down focus. For caller-selected styling, use
`assert!(button.is_selected())` on the configured builder and retain the rendered
accessible name/role;
assert `ElementSnapshot::selected()` or invent `aria_selected` metadata.

`Element::write_a11y_info` writes accessibility properties but does not select
the node's role. Read `a11y_role()` from the rendered element before constructing
an AccessKit node, matching the pinned GPUI paint path:

```rust
let element = pane_tabs("visible-tabs").render(window, cx).into_element();
let mut node = accesskit::Node::new(element.a11y_role().expect("collection role"));
element.write_a11y_info(&mut node);
assert_eq!(node.role(), Role::TabList);
```

Seeding `Node::new(Role::TabList)` and then asserting that same role does not
verify the element. Pinned Base Tabs does not register its own observed snapshot;
use this element-level role seam and painted child Tab snapshots for their
respective assertions.

Resource notification eligibility remains with the panel. Do not keep the
refusal guard alive merely because the current tab cannot synchronize:

```rust
// Wrong: inactive notifications never consume the one-notification guard.
if active {
    binding.resource_changed(slot, editor, drafts, true);
}

// Correct: invoke for every notification and supply caller-owned eligibility.
let change = binding.resource_changed(slot, editor, drafts, eligible);
if change.preserved {
    return; // Retains the original observer's early-return scope.
}
if let Some(text) = change.replacement {
    // Install exact text in the existing textarea; do not recreate its entity.
}
```
