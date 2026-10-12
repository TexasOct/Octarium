# UI component foundations before consumer migration

## 1. Scope and trigger

Use this contract when reviewing or adopting the six foundations registered by
`.trellis/tasks/10-12-ui-component-foundations`. Their tests verify the new
interfaces. Production consumer migration requires the user's separate
confirmation; native appearance remains a separate acceptance gate.

## 2. Signatures and owners

Paths below are relative to `crates/minipi-ui/src/ui/`.

| Owner | Interface |
| --- | --- |
| `components/pane_tabs.rs` | `pane_header(id) -> Stateful<Div>`, `pane_tabs(id) -> Tabs`, `pane_tab(id, name, &App) -> Tab`, `pane_tab_icon(icon) -> Icon` |
| `components/controls.rs` | `icon_action(id: impl Into<ElementId>, icon: impl Into<Icon>, label: impl Into<SharedString>) -> Button` |
| `sessions/panel/image_tile.rs` | `ImageTile::new(id, Arc<Image>, label, fallback, Presentation)`, `on_open(description, ImageOpenSink) -> Self`, `render(&MaterialTokens) -> ObservedElement<Stateful<Div>>` |
| `sessions/panel/setting_trigger.rs` | `setting_trigger(id, name, expanded, &FocusHandle, control, confirm) -> Stateful<Div>` |
| `sessions/panel/extension_binding.rs` | `ExtensionBinding::sync(Option<&ExtensionRequest>, input: &str, editor: &str) -> Option<DialogValues>`, `answer_eligible(request_id, pending) -> bool`, `answer_result(request_id, accepted)` |
| `sessions/panel/draft_binding.rs` | `DraftBinding::new(DraftSlot, String)`, `save(&str, &mut ConversationDrafts) -> bool`, `rebind(DraftSlot, &str, &mut ConversationDrafts) -> Option<String>`, `resource_changed(...) -> Option<String>`, `refused(DraftSlot, String) -> String`, `accepted(DraftSlot, &str, &str) -> Option<String>` |

Shared controls use `pub(in crate::ui)`. The four Session modules and their
interfaces stay private to the panel hierarchy. There is no public nested UI API
or backend/protocol change.

## 3. Contracts and ownership

- Pane helpers return stock Kit/Base controls. Callers retain selection,
  visible position/count, activation, scrolling and Dock behavior. Header height
  is 40 px, tab height 32 px, gap 4 px and decorative icon size 14 px. Base
  Tab/Tabs keyboard navigation is unchanged by these presentation recipes.
- `icon_action` returns the existing compact ghost Button. One localized label
  supplies its tooltip and accessible name. Callers retain disabled, size,
  variant, selection and click builders. `compact_outline` retains its body.
- Image tiles receive an already cached `Arc<Image>`. Thumbnail uses 120 x 84 px
  and Cover; gallery uses 152 px or single-tile 208 px height and Contain. An open
  callback receives the original allocation and caller-supplied description.
  Gallery layout, decoding cache and viewer state stay with callers.
- Setting triggers retain the caller's focus handle and expanded state, use
  the Popover key context, and consume Confirm once. Pointer behavior, menu/list
  contents, Cancel capture, eligibility and dismissal remain caller-owned.
- Extension binding stores Input and Editor drafts independently by request
  identity. Unchanged identity leaves live widgets alone. Refusal preserves
  drafts; matched acceptance retires their archived values; expiry clears the
  bound request. Local correlation never replaces backend admission/deadlines.
- Draft binding saves pending editor text before changing slots, preserves exact
  whitespace and images, lets newer same-slot input win, and consumes a refusal
  guard for one resource notification. Editor clearing requires submitted slot
  and exact text. Domain payload clearing still requires the caller's
  `ConversationDrafts::replace_if_matches` check on text and images.

Registration before adoption permits only narrowly documented `dead_code`
allowances for these staged interfaces. Remove them as callers migrate. Do not
add fake consumers or weaken the architecture guard to justify registration.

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
| Accepted draft with mismatched slot or text | Editor is not cleared |

## 5. Good, base and bad cases

Good: callers reuse a presentation recipe while retaining feature policy and
authoritative service/domain operations. Base: registered foundations compile
and their own fixtures pass before any production adoption. Bad: modifying
backend admission, production state or accessibility semantics to make a helper
test pass.

## 6. Required tests and assertion points

Run serial locked/offline Cargo checks with one target owner:

```sh
cargo +stable check -p minipi-ui --all-targets --locked --offline -j1
cargo +stable test -p minipi-ui --lib ui::components --locked --offline -j1 -- --test-threads=1
cargo +stable test -p minipi-ui --lib ui::sessions::panel::image_tile --locked --offline -j1 -- --test-threads=1
cargo +stable test -p minipi-ui --lib ui::sessions::panel::setting_trigger --locked --offline -j1 -- --test-threads=1
cargo +stable test -p minipi-ui --lib ui::sessions::panel::extension_binding --locked --offline -j1 -- --test-threads=1
cargo +stable test -p minipi-ui --lib ui::sessions::panel::draft_binding --locked --offline -j1 -- --test-threads=1
cargo +stable test -p minipi-ui --test ui_architecture --locked --offline -j1 -- --test-threads=1
cargo +stable clippy -p minipi-ui --lib --tests --locked --offline -j1 -- -D warnings
```

Use the actual observed bounds, accessible names and callback effects; assert
`Arc::ptr_eq` for image delivery and exact text/slot identity for bindings. Keep
formatting, source hashes, command exits and test counts with each receipt.
Virtual fixtures do not prove native pixels or production migration parity.

## 7. Wrong versus correct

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
`assert!(button.is_selected())` on the configured builder plus rendered bounds;
do not assert `ElementSnapshot::selected()` or invent `aria_selected` metadata.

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
