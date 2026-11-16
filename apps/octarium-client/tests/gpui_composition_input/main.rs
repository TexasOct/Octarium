//! Real GPUI composition-input regression in a hidden, unfocused window.
//! No global events, activation, clipboard changes, or user-window interaction.
//! Opt-in only: even a hidden real GPUI process can trigger macOS crash reports.
#[cfg(target_os = "macos")]
#[path = "../../src/nsh/gpui"]
mod nsh {
    mod native;
    #[path = "../../../tests/gpui_composition_input/nsh_probe.rs"]
    mod nsh_probe;
    mod presentation;
    #[path = "../../../tests/gpui_composition_input/probe.rs"]
    mod probe;
    pub(super) fn run(mode: &str) {
        match mode {
            "basic" => probe::run(),
            "nsh" => nsh_probe::run(),
            _ => unreachable!(),
        }
    }
}
#[cfg(target_os = "macos")]
fn main() {
    if std::env::var("OCTARIUM_TEST_REAL_GPUI_WINDOWS").as_deref() != Ok("1") {
        println!(
            "skipped real GPUI window regression; requires explicit OCTARIUM_TEST_REAL_GPUI_WINDOWS=1 opt-in"
        );
        return;
    }
    if let Some(mode) = std::env::args().nth(1) {
        nsh::run(&mode);
    } else {
        for mode in ["basic", "nsh"] {
            let status = std::process::Command::new(std::env::current_exe().unwrap())
                .arg(mode)
                .status()
                .unwrap();
            assert!(
                status.success(),
                "{mode} composition regression failed: {status}"
            );
        }
    }
}
#[cfg(not(target_os = "macos"))]
fn main() {}
