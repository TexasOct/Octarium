#[cfg(target_os = "macos")]
mod app;
#[cfg(target_os = "macos")]
mod diagnostics;
#[cfg(target_os = "macos")]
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
type PreparedPresentationStore = octarium_store::persistence::client_store::PreparedClientStore;
static PREPARED_PRESENTATION: std::sync::Mutex<Option<Result<PreparedPresentationStore, String>>> =
    std::sync::Mutex::new(None);
static PRESENTATION: std::sync::OnceLock<Result<PresentationStore, String>> =
    std::sync::OnceLock::new();

#[cfg(target_os = "macos")]
fn prepare_presentation_store() {
    let mut slot = PREPARED_PRESENTATION
        .lock()
        .unwrap_or_else(|p| p.into_inner());
    if slot.is_none() && PRESENTATION.get().is_none() {
        *slot = Some(
            PresentationStore::prepare(&crate::preferences::client_directory())
                .map_err(|e| e.to_string()),
        );
    }
}

fn presentation_store() -> Result<PresentationStore, String> {
    PRESENTATION
        .get_or_init(|| {
            let prepared = PREPARED_PRESENTATION
                .lock()
                .unwrap_or_else(|p| p.into_inner())
                .take();
            let runtime = crate::async_runtime::runtime();
            match prepared {
                Some(Ok(prepared)) => prepared.start_on(runtime).map_err(|e| e.to_string()),
                Some(Err(error)) => Err(error),
                None => {
                    PresentationStore::open_on(&crate::preferences::client_directory(), runtime)
                        .map_err(|e| e.to_string())
                }
            }
        })
        .clone()
}

#[cfg(target_os = "macos")]
fn finish_preferences() {
    *PREPARED_PRESENTATION
        .lock()
        .unwrap_or_else(|p| p.into_inner()) = None;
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
    gpui::run()
}

/// Run the NSH app using the GPUI Fast host.
#[cfg(target_os = "macos")]
pub fn run_gpui() -> std::process::ExitCode {
    gpui::run()
}

#[cfg(not(target_os = "macos"))]
pub fn run_gpui() -> std::process::ExitCode {
    eprintln!("The GPUI Fast host currently supports macOS only.");
    std::process::ExitCode::FAILURE
}

#[cfg(not(target_os = "macos"))]
pub fn run() -> std::process::ExitCode {
    eprintln!(
        "The Octarium NSH UI currently supports macOS only; no legacy UI is started automatically."
    );
    std::process::ExitCode::FAILURE
}
