#[cfg(target_os = "macos")]
mod model;
#[cfg(target_os = "macos")]
mod runtime;
#[cfg(target_os = "macos")]
mod selection;
#[cfg(target_os = "macos")]
mod tab_activity;
#[cfg(target_os = "macos")]
mod ui;
#[cfg(target_os = "macos")]
mod window;

#[cfg(target_os = "macos")]
pub use ui::app::App;
#[cfg(target_os = "macos")]
pub(crate) fn register_components(components: &nsh_platform_macos::Components) {
    ui::shell::material::register(components);
    octarium_ui_sessions::composer::macos::register(components);
    octarium_ui_terminal::view::register(components);
}

#[cfg(target_os = "macos")]
static PROFILE: std::sync::OnceLock<octarium_daemon_manager::LocalProfile> =
    std::sync::OnceLock::new();

#[cfg(target_os = "macos")]
pub(crate) fn profile() -> octarium_daemon_manager::LocalProfile {
    PROFILE
        .get_or_init(crate::managed_profile_from_environment)
        .clone()
}

#[cfg(target_os = "macos")]
pub fn run() -> std::process::ExitCode {
    use std::{path::PathBuf, process::Termination};

    use nsh_platform_macos as platform;

    let mut profile = crate::managed_profile_from_environment();
    let mut launch_mode = crate::logging::LaunchMode::Managed;
    let mut arguments = std::env::args_os().skip(1);
    while let Some(argument) = arguments.next() {
        if argument == "--help" || argument == "-h" {
            println!(
                "octarium-ui [--socket PATH]\n\nStart the Octarium NSH client. Default startup manages the local daemon through its adjacent daemon and supervisor companions. An explicit --socket is attach-only; failed business operations are never replayed."
            );
            return std::process::ExitCode::SUCCESS;
        }
        if argument == "--socket" {
            let Some(path) = arguments.next() else {
                eprintln!("--socket requires a path");
                return std::process::ExitCode::FAILURE;
            };
            profile = octarium_daemon_manager::LocalProfile::attach(PathBuf::from(path));
            launch_mode = crate::logging::LaunchMode::Attach;
        } else {
            eprintln!(
                "Unknown argument: {}. Use --help.",
                argument.to_string_lossy()
            );
            return std::process::ExitCode::FAILURE;
        }
    }
    let logging = crate::logging::begin(launch_mode, crate::logging::Host::AppKit);
    assert!(
        PROFILE.set(profile).is_ok(),
        "startup profile initialized once"
    );
    platform::set_components(register_components);
    let started = std::time::Instant::now();
    let code = platform::run_app(
        platform::AppSource::Rust(
            platform::Root::of::<ui::app::App>().tokens(octarium_ui_theme::style::tokens()),
        ),
        platform::AppOptions {
            title: "Octarium".into(),
            size: (1180, 780),
            ..Default::default()
        },
    )
    .report();
    crate::logging::finish(logging, started.elapsed(), code)
}

#[cfg(not(target_os = "macos"))]
pub fn run() -> std::process::ExitCode {
    eprintln!(
        "The Octarium NSH UI currently supports macOS only; no legacy UI is started automatically."
    );
    std::process::ExitCode::FAILURE
}
