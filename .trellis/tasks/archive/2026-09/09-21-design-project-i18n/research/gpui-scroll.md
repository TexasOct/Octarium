# GPUI scroll-position behavior under rerender

## Scope and dependency baseline

This note is based on the versions resolved by this repository, not on the
current upstream branch:

- `Cargo.toml:7` declares `gpui-kit = "0.6"`.
- `Cargo.lock:2332-2335` resolves `gpui-kit` to `0.6.4`.
- `Cargo.lock:2276-2279` resolves `gpui-component` to `0.6.4`.
- `Cargo.lock:2238-2241` resolves `gpui-base` to `0.6.4`.
- `Cargo.lock:2361-2364` resolves the GPUI implementation crate
  `gpui-pre` to `0.3.5`.
- `gpui-kit-0.6.4/Cargo.toml:354-356` names the dependency `gpui` while
  sourcing package `gpui-pre` version `0.3.5`.
- `gpui-kit-0.6.4/src/lib.rs:95` re-exports `gpui::*`, so the application-facing
  type is `gpui_kit::ScrollHandle` even though its implementation is in
  `gpui-pre`.

The published crate metadata identifies the source repository as
`https://github.com/longbridge/gpui-kit`. The inspected local sources are:

```text
$CARGO_HOME/registry/src/<registry>/gpui-kit-0.6.4/
$CARGO_HOME/registry/src/<registry>/gpui-component-0.6.4/
$CARGO_HOME/registry/src/<registry>/gpui-base-0.6.4/
$CARGO_HOME/registry/src/<registry>/gpui-pre-0.3.5/
```

## Direct answer

For the current `AppView::render_conversation` call site, a normal
`cx.notify()` rerender preserves the vertical pixel offset as long as the
scrollable is rendered in consecutive frames and the wrapper ID/call site does
not change.

The reason is specific to GPUI Component 0.6.4:

1. `ScrollableElement::overflow_y_scrollbar()` returns a `Scrollable<Self>`
   wrapper (`gpui-component-0.6.4/src/scroll/scrollable.rs:60-62`).
2. `Scrollable::new` gives that wrapper an `ElementId` derived from the
   caller's code location (`scrollable.rs:78-83`, `:214-217`). An explicit
   `.id(...)` may replace it (`:86-92`).
3. During rendering, the wrapper calls `scroll_handle_for` (`:132-134`). That
   helper stores a `ScrollHandle` in `Window::use_keyed_state` and clones the
   stored handle (`:220-224`).
4. `Window::use_keyed_state` documents that its state exists while the element
   is rendered in consecutive frames (`gpui-pre-0.3.5/src/window.rs:4031-4052`).
5. `cx.notify()` invalidates the view and causes another render; it does not
   replace this keyed element state.

The current conversation timeline is created at `src/app.rs:1042-1050`; its
`.overflow_y_scrollbar()` is always at the same source location
(`src/app.rs:1047`). `AppView` calls `render_conversation` on each render at
`src/app.rs:1722`. The 80 ms Pi-event polling loop calls `cx.notify()` when it
applies updates (`src/app.rs:120-130`). Therefore streamed updates and a locale
switch implemented as presentation-state mutation plus `cx.notify()` do not,
by themselves, reset this scroll position to zero.

This is not an unconditional persistence guarantee:

- The keyed state only survives consecutive rendered frames. If the scrollable
  disappears for a frame, the next appearance may initialize a new handle.
- Moving the call to a different source location changes the default
  `ElementId`. An explicit `.id(...)` avoids that dependency.
- Several scrollables created from one call site need distinct explicit IDs;
  the `Scrollable::id` documentation calls out this case (`scrollable.rs:86-92`).
- The current implicit handle is private to the wrapper. `AppView` cannot read,
  assert, transfer, or deliberately reset it.
- Because every selected conversation uses the same call site, the implicit
  state is one pane-level offset, not one offset per `SessionId`. Switching
  from session A to B and back does not restore independent A/B positions.
- GPUI clamps the retained offset after layout if the translated content is
  shorter or the viewport is larger. The clamp is implemented at
  `gpui-pre-0.3.5/src/elements/div.rs:2472-2480`. This is expected: preserving
  an out-of-range offset would display blank space.
- Retention is a raw pixel-offset guarantee. Translation can change wrapping
  and row heights, so the same pixel offset may place a different textual line
  at the top. Keeping a semantic item anchored would require a separate policy.

## Exact explicit state API

`gpui_kit::ScrollHandle` is the stable state object to retain in `AppView`.
Its implementation is at
`gpui-pre-0.3.5/src/elements/div.rs:4245-4400`:

```rust
#[derive(Clone, Debug)]
pub struct ScrollHandle(Rc<RefCell<ScrollHandleState>>);

impl Default for ScrollHandle {
    fn default() -> Self { Self::new() }
}

impl ScrollHandle {
    pub fn new() -> Self;
    pub fn offset(&self) -> Point<Pixels>;
    pub fn max_offset(&self) -> Point<Pixels>;
    pub fn scroll_to_bottom(&self);
    pub fn set_offset(&self, position: Point<Pixels>);
    pub fn logical_scroll_top(&self) -> (usize, Pixels);
}
```

The tuple field and `ScrollHandleState` are private. `Clone` is intentionally
cheap and shares the same `Rc<RefCell<...>>`; cloning a handle does not copy or
reset its offset. `set_offset` uses GPUI's convention that scrolling down makes
`position.y` negative. On the next layout/prepaint, GPUI constrains the offset
to `[-max_offset.y, 0]`.

The GPUI binding API is the `StatefulInteractiveElement` fluent method:

```rust
fn track_scroll(self, scroll_handle: &ScrollHandle) -> Self;
```

Its implementation clones the handle into the element
(`gpui-pre-0.3.5/src/elements/div.rs:1545-1548`). The base scroll behavior is
enabled with `.overflow_y_scroll()`. To retain the GPUI Component scrollbar,
use `gpui_kit::component::scroll::ScrollableElement::vertical_scrollbar` with
the same handle. This is preferable to `.overflow_y_scrollbar()` when the
application needs direct ownership of the state because the latter always uses
its own internal keyed handle.

## Recommended ownership for `AppView`

Use one handle per conversation when the product requirement means that each
session must regain its own position after switching sessions. Keep a separate
handle for the no-selection/empty pane. If only locale-switch preservation is
required, a single `conversation_scroll: ScrollHandle` field is sufficient,
but it preserves the current pane-level sharing across sessions.

The handle itself is the saved state. Do not snapshot and reconstruct it on
every rerender. A cloned handle passed into the element and the handle stored in
`AppView` refer to the same offset.

Implementation-oriented pseudocode (not a product-code change in this task):

```rust
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::*;

pub struct AppView {
    // Existing fields...
    conversation_scrolls: HashMap<SessionId, ScrollHandle>,
    empty_conversation_scroll: ScrollHandle,
}

impl AppView {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        // Existing setup...
        Self {
            // Existing fields...
            conversation_scrolls: HashMap::new(),
            empty_conversation_scroll: ScrollHandle::new(),
        }
    }

    fn conversation_scroll(&mut self, selected: Option<&SessionId>) -> ScrollHandle {
        match selected {
            Some(id) => self
                .conversation_scrolls
                .entry(id.clone())
                .or_insert_with(ScrollHandle::new)
                .clone(),
            None => self.empty_conversation_scroll.clone(),
        }
    }

    fn render_conversation(&mut self, cx: &mut Context<Self>) -> Div {
        let selected = self.catalog.selected.clone();
        let scroll = self.conversation_scroll(selected.as_ref());
        let state = selected
            .as_ref()
            .and_then(|id| self.conversations.get(id))
            .cloned()
            .unwrap_or_default();

        // Build the scrolling element with an explicit test/identity ID and
        // bind the same application-owned handle on every render.
        let mut timeline = div()
            .id("conversation-timeline")
            .v_flex()
            .gap_2()
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .track_scroll(&scroll)
            .px_4()
            .py_3();

        // Add empty state, timeline items, and streaming message exactly as
        // render_conversation currently does.
        timeline = add_conversation_children(timeline, &state, cx);

        // Add the overlay last so later content children do not paint over it.
        let timeline = timeline.vertical_scrollbar(&scroll);

        // Continue assembling the pane and return Div as today.
        assemble_conversation_pane(timeline, state, cx)
    }

    fn apply_locale(&mut self, locale: SupportedLocale, cx: &mut Context<Self>) {
        self.i18n.set_locale(locale);
        // Do not replace conversation_scrolls or empty_conversation_scroll.
        // Their shared offsets survive this rerender.
        cx.notify();
    }
}
```

The literal `"conversation-timeline"` is stable because only one selected
timeline is rendered at a time. A composite ID such as
`("conversation-timeline", session_id_string)` is also valid and makes the
render identity match the per-session state explicitly.

### Explicit transfer or restoration

Normal rerenders should reuse the same handle and need no call to `set_offset`.
If an implementation deliberately replaces a handle, the supported transfer is:

```rust
let saved: Point<Pixels> = old_handle.offset();
let replacement = ScrollHandle::new();
replacement.set_offset(saved);
// Store replacement in AppView and bind it with track_scroll.
```

The next render clamps `saved` to the new content range. Store a
`Point<Pixels>` only for a deliberate transfer or persistence boundary; keeping
both a long-lived handle and a separately updated pixel field creates two
sources of truth.

`logical_scroll_top()` can observe a top child index plus its pixel displacement,
but this version has no symmetric public `set_logical_scroll_top` API. It does
provide `scroll_to_top_of_item(index)`, but combining that deferred operation
with an exact within-item displacement would require another rendered frame and
custom coordination. Do not claim that GPUI 0.3.5 provides a semantic-anchor
restore API.

## Source and example evidence

The following locked-source examples confirm the intended explicit pattern:

- `gpui-kit-0.6.4/tests/interactions.rs:104-143` stores
  `scroll: ScrollHandle` in a rendered struct, constructs it with
  `ScrollHandle::new()`, clones it into the view, binds it using
  `.overflow_y_scroll().track_scroll(&self.scroll)`, sends a real scroll event,
  and asserts that `scroll.offset().y < px(0.)`.
- `gpui-component-0.6.4/src/dock/tab_panel.rs:187-198` stores a
  `ScrollHandle` in durable component state and constructs it with
  `ScrollHandle::default()`; `:467` binds it with `.track_scroll(...)`.
- `gpui-component-0.6.4/src/tab/tab_bar.rs:932-961` sets a nonzero offset,
  mutates rendered data, calls `cx.notify()`, draws again, and asserts that the
  offset is still `-100px`.
- `tab_bar.rs:989-1014` performs the same preservation check while changing
  labels, which is the closest locked-source analogue to an i18n rerender.
- `tab_bar.rs:1017-1048` verifies that moving the rendered bar and notifying
  also preserves the same explicit handle offset.

## Test strategy

### GPUI Kit automated UI test support exists

GPUI Kit 0.6.4 does have an automated integration-test API; it must not be
described as unavailable. It is behind the `test-support` feature:

- `gpui-kit-0.6.4/Cargo.toml:56-60` defines `test-support` and forwards it to
  GPUI, platform, base, and component layers.
- `gpui-kit-0.6.4/src/lib.rs:95` re-exports GPUI's `test` macro through the Kit
  root, and `:104` exposes the Kit test-helper module, when `test-support` is
  enabled.
- `gpui-kit-0.6.4/src/test.rs:25-46` defines `TestWindowExt`, including
  `find`, `try_find`, pointer operations, and
  `scroll(id, ScrollDelta, cx)`.
- `gpui-kit-0.6.4/tests/interactions.rs:129` is a working scroll test using
  `#[gpui_kit::test]`, `TestAppContext`, `window.render_frame(cx)`,
  `window.scroll(...)`, element visibility checks, and `ScrollHandle::offset()`.

The current repository does not enable `gpui-kit/test-support`; its only direct
declaration is `gpui-kit = "0.6"` and its dev dependencies contain only
`tempfile`. A follow-up implementation may enable `test-support` for test
builds, but this design task must not change the manifest.

Recommended integration test shape after that feature is enabled:

1. Render a small harness or `AppView` with enough fixed-height conversation
   rows that both `en-US` and `zh-CN` layouts remain scrollable.
2. Give the scrolling element a stable ID and call
   `window.scroll("conversation-timeline", ScrollDelta::Pixels(...), cx)`.
3. Render a frame and capture `let before = handle.offset()`; assert that
   `before.y < px(0.)`.
4. Update locale state through the same application path, call `cx.notify()`,
   render another frame, and assert `handle.offset() == before` when the new
   layout still permits that offset.
5. Repeat while applying a simulated streamed conversation update followed by
   `cx.notify()`.
6. For per-session ownership, scroll session A, switch to B and scroll it to a
   different offset, then switch back to A. Assert that the two handles retain
   their independent offsets.
7. Add a shrink case: remove enough content that the old offset exceeds the new
   maximum and assert the documented clamp rather than exact equality.

This test should verify handle offset directly. Element visibility is a useful
secondary assertion, but translated text can legitimately change row height and
which line occupies the top pixel.

### Model tests that do not require the UI harness

Even without enabling `test-support`, focused model tests can verify the
application-owned policy:

- the same `SessionId` returns clones of the same logical handle;
- distinct sessions receive distinct handles;
- setting different offsets on A and B does not cross-contaminate them;
- locale mutation does not clear or replace the handle map;
- archiving/removing a session removes its handle if that cleanup policy is
  chosen.

`ScrollHandle::new`, `clone`, `set_offset`, and `offset` are available without
the test-support feature. These tests do not prove element binding or frame
retention, so they complement rather than replace the GPUI integration test.

### Manual checks

1. Open a long conversation, scroll to the middle, and let several streamed
   updates trigger the existing 80 ms polling notifications. The pane must not
   jump to the top.
2. While still in the middle, switch `en-US` to `zh-CN` and back. The scrollbar
   content offset must not reset to the top, except for legal clamping caused
   by changed content height. The thumb's geometric position or size may change
   because translation changes the total scroll extent.
3. Scroll session A and session B to visibly different locations, switch between
   them, and confirm each location is restored when per-session handles are
   implemented.
4. Test a conversation whose translated layout becomes shorter than the saved
   offset; confirm it clamps to the end without blank space.
5. Exercise no selection, empty conversation, session archive, and selected
   session removal to confirm stale handles are not accidentally assigned to a
   different session.

## Design conclusion for i18n

The i18n design may state that a locale change followed by `cx.notify()` keeps
the current `overflow_y_scrollbar()` offset under the locked implementation.
For an implementation-ready and testable guarantee, however, `AppView` should
own stable `ScrollHandle` state and bind it explicitly. Per-session handles are
the correct choice if "preserve scroll position" includes switching away from a
conversation and returning to it; a single handle is sufficient only for
rerendering the currently visible pane.
