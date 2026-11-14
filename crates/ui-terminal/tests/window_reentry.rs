//! Main-thread, offscreen NativeGrid -> NSH Core -> Host -> synthetic PTY loop.
//! Owned never-shown windows exercise manual notifications only; no activation,
//! system/user input, daemon or child process. Assertions escape NSH shielding.
#[cfg(target_os = "macos")]
#[path = "window_reentry/native.rs"]
mod native;

fn main() {
    #[cfg(target_os = "macos")]
    native::run();
    #[cfg(not(target_os = "macos"))]
    println!("window_reentry: skipped (AppKit requires macOS)");
}
