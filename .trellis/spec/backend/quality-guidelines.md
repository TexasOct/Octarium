# Quality Guidelines

> Code quality standards for backend development.

---

## Overview

<!--
Document your project's quality standards here.

Questions to answer:
- What patterns are forbidden?
- What linting rules do you enforce?
- What are your testing requirements?
- What code review standards apply?
-->

(To be filled by the team)

---

## Forbidden Patterns

<!-- Patterns that should never be used and why -->

(To be filled by the team)

---

## Required Patterns

<!-- Patterns that must always be used -->

(To be filled by the team)

### Isolate GPUI's `test` attribute macro

`gpui_kit::*` re-exports a procedural attribute named `test`. A child test
module that imports its parent with `use super::*` can therefore shadow Rust's
built-in `#[test]`. The GPUI macro emits another function carrying `#[test]`,
which recursively invokes the same macro until the compiler thread exhausts
its stack. On macOS this can terminate `rustc` with `SIGBUS` while the backtrace
repeats `gpui_macros::test`, `generate_test_function`, and `syn` parsing frames.

Test modules below a GPUI wildcard import must use explicit parent imports:

```rust
// Wrong: may import gpui_kit::test into the child module.
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn behavior() {}
}

// Correct: Rust's built-in #[test] remains unshadowed.
#[cfg(test)]
mod tests {
    use super::{ChromeHeader, ChromePlacement, app_window_options};

    #[test]
    fn behavior() {}
}
```

When a test intentionally needs the GPUI harness, import or invoke the GPUI
attribute explicitly under an unambiguous name instead of relying on a glob.

### Follow GPUI frame and entity-update boundaries in rendered tests

GPUI action listeners attached to elements are installed during paint. A
render method must return the listener through the element tree instead of
calling `Window::on_action` while GPUI is still requesting layout.

```rust
// Wrong: this can panic because registration occurs during layout.
impl Render for FilePanel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        window.on_action(cx.listener(Self::save));
        div()
    }
}

// Correct: the listener is installed when GPUI paints the element.
div()
    .track_focus(&focus_handle)
    .on_action(|_: &SaveActiveFile, window, cx| save(window, cx))
```

Rendered action tests must draw enough frames for the element listener to be
installed, focus the rendered element, then dispatch the typed action. Calling
the handler directly does not verify action routing or focus behavior.

Dialog confirmation travels through an action dispatcher before Root removes
the active dialog. In async UI tests, await its observable dismissal with
`gpui_kit::test::TestAppContextExt::wait_for(AnyWindowHandle, Duration, predicate)`.
`VisualContext::window_handle()` supplies the handle from a VisualTestContext.
Keep the actual menu/button click and all resulting metadata/persistence
assertions. One immediate `render_frame` after the click can precede dismissal.

```rust
let handle = cx.window_handle();
cx.wait_for(handle, Duration::from_secs(1), |window, cx| {
    !window.has_active_dialog(cx)
})
.await;
```

An entity cannot render or otherwise re-enter itself while held by
`Entity::update` or `Entity::update_in`. Window-level rendering, clicks, and
keyboard dispatch belong in a separate `VisualTestContext::update` call.

GPUI emitted events are delivered after the enclosing application update
returns. Tests that edit a buffer and then save it must use separate update
rounds so change subscribers can mark the resource dirty before save begins.

### Scope workspace-shell tests by product regions

The outer resizable group and the recursive Dock both emit numeric
`("resizable-panel", index)` test identifiers. A recursive search by that ID
can match multiple panels. Give application regions stable named scopes such
as `workspace-project-list` and `workspace-session-list`, and search inside
those scopes. Do not add an extra production panel to satisfy an old numeric
scope in a test.

Scroll decorators may replace an element's observed identity. Put an observed
region around the decorated scroll container when tests need both the region
and its descendants. Verify rendered bounds and controls as well as model
state.

Mount a retained FilePanel in a Dock or a focused panel test host when testing
editor prompts and keyboard input. FilesSurface renders the sidebar tree; it
must not grow a second editor merely to satisfy a stale fixture.

For background validation tests, drive the foreground executor until the
expected result arrives, with a bounded deadline. `run_until_parked` is not
proof that real background filesystem work has completed. Keep metadata and
Pi process fixtures isolated from the user's default stores and executables.

Publish readiness/request-correlation files only after their complete content
is written. `Path.write_text` and opening a file for writing create an observable
empty file before the write finishes; waiting for path existence can therefore
read an empty request ID. Write a sibling temporary file, close it, then rename
it to the marker path atomically. Keep the consumer's exact ID, response
correlation and command-order assertions intact.

Detached verification runners must use a temporary directory whose lifetime
extends through their subprocesses. Set `TMPDIR`, `TMP` and `TEMP` to a stable
system directory on macOS; a tool sandbox's temporary directory may disappear
as soon as its launcher returns. Current acceptance uses Cargo/Rust, without
Python drivers or actual desktop windows. Normalize existing macOS `/var` and
`/private/var` fixture paths with Rust's `std::fs::canonicalize` when comparing
their identities.

Thread-completion tests must control completion when they assert that restart is
still rejected. Reaping a process does not guarantee that its pipe readers remain
unfinished: production backpressure may discard an undeliverable tail and finish
those readers. A test can join one real reader behind a release channel, then
forward its original result or panic. Retain the original reader count, restart,
record/truncation and exit-order assertions. Release before polling; sender drop
must unblock the proxy on test panic. Do not lengthen sleeps or alter production
reaping behavior to satisfy a timing assumption.

Keep primary snapshots and verification logs outside a shared worktree before
archiving them into task research. Restore a missing task only from a verified
backup, preserve any new nonconflicting artifacts, and compare staged entries.
An index stat-cache change is separate from a changed staged blob; never restore
an older index over concurrent staging. Do not attribute a disappearance from
timing alone.

An isolated fixture needs rebuilt desktop and UI package artifacts. A shared
Cargo target can reuse the normal application despite source-copy hooks. Clone
dependency artifacts into a private target and invalidate the exact
`minipi-desktop` and `minipi-ui` package artifacts there, including their own
`debug/build/` directories when present. Check the fixture switch in the resulting
binary before native capture. Keep the normal product target intact. Build
success alone does not establish which source ran. Package and target ownership
follow [Directory Structure](./directory-structure.md).

### Keep filesystem capability tests portable

`#[cfg(unix)]` does not mean the mounted filesystem accepts arbitrary byte
names. For example, APFS can reject a non-UTF-8 filename with `EILSEQ`.

Model and view tests should construct the normalized `WorkspaceNode` shape
directly when they need an unsupported filename. The filesystem service keeps
a separate capability-probe test: assert raw-name behavior when the host stores
the entry, and return an explicit skip path when it does not.

---

## Testing Requirements

### Rust acceptance without desktop windows

Use Rust unit tests and `#[gpui_kit::test]` production integration tests as the
default acceptance method. `TestAppContext`/`VisualTestContext` use the installed
test platform's virtual windows and clipboard. Run Cargo directly; do not use
Python acceptance drivers, launch a desktop fixture, activate user windows or
modify the system clipboard. Keep actual OS event/accessibility and FPS evidence
separate when explicitly requested.

Use `VisualTestContext` returned from `TestAppContext`, which retains TestPlatform.
Do not substitute `VisualTestAppContext`: that separate type uses actual
platform/compositor windows. Element snapshots expose registered layout and
accessibility properties; they do not establish an OS accessibility tree or
pixel output.

For UI commands, mount the actual production component in stock Root with
ordinary application initialization. Send simulated pointer/wheel/keyboard
events and dispatch ordinary typed actions after their handlers are painted.
Assert complete source bytes, current bounds, focus containment, retained
resource/entity identities and isolated persistence outcomes. Artificial Host
bindings, manufactured selection, handler calls and assigned list offsets do
not establish the corresponding production interaction. Narrow helper tests
remain useful for their own contracts.

Use `--locked --offline -j1` and serialize global-sensitive tests with
`--test-threads=1`. Keep one Cargo owner in a shared checkout/target. Save actual
exit codes, completed test counts and complete logs. Zero tests, a turn limit,
timeout or a stalled event/frame provide no passing verdict. Work counters can
establish bounded traversal or cache reuse; they do not measure native FPS or
input latency. Snapshot labels alone do not prove painted glyphs/backgrounds.

An explicitly preserved dependency failure remains a raw failure. Retain its
original tests, exact failure names and raw unsuccessful suite result, even
when a scoped acceptance record recognizes that exact exception. A method
change cannot close an unresolved product contract.

---

## Code Review Checklist

<!-- What reviewers should check -->

(To be filled by the team)
