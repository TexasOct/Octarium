#[cfg(target_os = "macos")]
mod app;
#[cfg(target_os = "macos")]
mod diagnostics;
#[cfg(all(target_os = "macos", feature = "nsh-gpui"))]
mod gpui;
#[cfg(any(target_os = "macos", test))]
mod launch;
#[cfg(target_os = "macos")]
mod ui;
#[cfg(target_os = "macos")]
mod window;

#[cfg(target_os = "macos")]
pub use app::App;
#[cfg(all(test, target_os = "macos"))]
pub(crate) use ui::shell::sidebar::assert_background_activity_row;
#[cfg(target_os = "macos")]
pub(crate) fn register_components(components: &nsh_platform_macos::Components) {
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
static PREFERENCE_SHUTDOWN: std::sync::Mutex<
    Vec<octarium_ui_settings::preferences::PreferenceShutdown>,
> = std::sync::Mutex::new(Vec::new());

#[cfg(target_os = "macos")]
pub(crate) fn retain_preference_shutdown(
    shutdown: octarium_ui_settings::preferences::PreferenceShutdown,
) {
    PREFERENCE_SHUTDOWN
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .push(shutdown);
}

type PresentationStore = octarium_store::persistence::client_store::ClientStore;
static PRESENTATION: std::sync::OnceLock<Result<PresentationStore, String>> =
    std::sync::OnceLock::new();
fn presentation_store() -> Result<PresentationStore, String> {
    PRESENTATION
        .get_or_init(|| {
            PresentationStore::open(&crate::preferences::client_directory())
                .map_err(|e| e.to_string())
        })
        .clone()
}

#[cfg(target_os = "macos")]
fn finish_preferences() {
    if let Some(Ok(store)) = PRESENTATION.get() {
        use octarium_store::persistence::client_store::FlushOutcome;
        let result = store.flush(std::time::Duration::from_secs(2));
        if !matches!(result, FlushOutcome::Durable { .. }) {
            eprintln!("Workspace layout flush: {result:?}");
        }
    }
    let pending = std::mem::take(
        &mut *PREFERENCE_SHUTDOWN
            .lock()
            .unwrap_or_else(|p| p.into_inner()),
    );
    for shutdown in pending {
        if let Err(error) = shutdown.wait() {
            eprintln!("{error}");
        }
    }
}

#[cfg(target_os = "macos")]
pub fn run() -> std::process::ExitCode {
    use std::process::Termination;

    use nsh_platform_macos as platform;

    let (socket, registered) =
        match launch::parse(std::env::args_os().skip(1), cfg!(feature = "scroll-memory")) {
            Ok(launch::Launch::Help) => {
                println!(
                    "{}
{}",
                    launch::help(cfg!(feature = "scroll-memory")),
                    launch::DAEMON_HELP
                );
                return std::process::ExitCode::SUCCESS;
            }
            Ok(launch::Launch::ScrollMemory(options)) => {
                #[cfg(feature = "scroll-memory")]
                return diagnostics::scroll_memory::run(
                    options,
                    diagnostics::scroll_memory::Host::AppKit,
                );
                #[cfg(not(feature = "scroll-memory"))]
                {
                    let _ = options;
                    unreachable!("parser rejects diagnostics without the scroll-memory feature");
                }
            }
            Ok(launch::Launch::Daemons(command)) => return launch::daemons::run(command),
            Ok(launch::Launch::Registered(id)) => match launch::registered_profile(&id) {
                Ok(profile) => (None, Some(profile)),
                Err(error) => {
                    eprintln!("{error}");
                    return std::process::ExitCode::FAILURE;
                }
            },
            Ok(launch::Launch::Normal { socket }) => (socket, None),
            Err(error) => {
                eprintln!("{error}");
                return std::process::ExitCode::FAILURE;
            }
        };
    let logging = crate::logging::begin(
        if socket.is_some() || registered.is_some() {
            crate::logging::LaunchMode::Attach
        } else {
            crate::logging::LaunchMode::Managed
        },
        crate::logging::Host::AppKit,
    );
    let profile = registered.unwrap_or_else(|| match socket {
        Some(path) => octarium_daemon_manager::LocalProfile::attach(path),
        None => crate::managed_profile_from_environment(),
    });
    assert!(
        PROFILE.set(profile).is_ok(),
        "startup profile initialized once"
    );
    let _ = presentation_store(); // Open the process writer before mounting any window.
    platform::set_components(register_components);
    let started = std::time::Instant::now();
    let code = platform::run_app(
        platform::AppSource::Rust(
            platform::Root::of::<App>().tokens(octarium_ui_theme::style::tokens()),
        ),
        platform::AppOptions {
            title: "Octarium".into(),
            size: (1180, 780),
            ..Default::default()
        },
    )
    .report();
    finish_preferences();
    crate::logging::finish(logging, started.elapsed(), code)
}

/// Run the same NSH app using the opt-in GPUI Fast validation host.
#[cfg(all(target_os = "macos", feature = "nsh-gpui"))]
pub fn run_gpui() -> std::process::ExitCode {
    gpui::run()
}

#[cfg(all(not(target_os = "macos"), feature = "nsh-gpui"))]
pub fn run_gpui() -> std::process::ExitCode {
    eprintln!("The GPUI Fast validation host currently supports macOS only.");
    std::process::ExitCode::FAILURE
}

#[cfg(not(target_os = "macos"))]
pub fn run() -> std::process::ExitCode {
    eprintln!(
        "The Octarium NSH UI currently supports macOS only; no legacy UI is started automatically."
    );
    std::process::ExitCode::FAILURE
}
