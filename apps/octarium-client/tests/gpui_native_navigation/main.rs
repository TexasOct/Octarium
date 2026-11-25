//! Isolated native routing regression: no visible window or global input loop.
#[cfg(target_os = "macos")]
#[path = "../../src/nsh/gpui/native/keyboard.rs"]
mod keyboard;

#[cfg(target_os = "macos")]
#[path = "fixture.rs"]
mod fixture;

#[cfg(target_os = "macos")]
mod coverage;
#[cfg(target_os = "macos")]
#[path = "../../src/nsh/gpui/native/coverage.rs"]
mod native_coverage;
#[cfg(target_os = "macos")]
mod terminal;
#[cfg(target_os = "macos")]
#[path = "../support/terminal.rs"]
mod terminal_fixture;

#[cfg(target_os = "macos")]
fn main() {
    coverage::run();
    fixture::run();
    terminal::run();
}

#[cfg(not(target_os = "macos"))]
fn main() {}
