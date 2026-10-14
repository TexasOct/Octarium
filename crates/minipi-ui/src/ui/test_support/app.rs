use crate::ui::app::AppView;
use gpui_kit::{Context, TestAppContext, Window};
use minipi_backend::app::{AppServices, LocalBackendOwner, OwnerShutdownPoll, StartupConfig};
use std::sync::{Arc, Mutex};

/// Storage belongs to the actual startup task and each owner composed from it.
/// Cleanup joins the owners before TempDir can remove their activated files.
pub(in crate::ui) struct FixtureStorage {
    owners: Mutex<Vec<Arc<Mutex<LocalBackendOwner>>>>,
    directory: tempfile::TempDir,
}

impl FixtureStorage {
    pub(in crate::ui) fn retain_owner(&self, owner: &Arc<Mutex<LocalBackendOwner>>) {
        if !owner
            .lock()
            .unwrap()
            .paths()
            .activation_path()
            .starts_with(self.directory.path())
        {
            return;
        }
        let mut owners = self.owners.lock().unwrap();
        if !owners.iter().any(|saved| Arc::ptr_eq(saved, owner)) {
            owners.push(owner.clone());
        }
    }
}

impl Drop for FixtureStorage {
    fn drop(&mut self) {
        for owner in self.owners.get_mut().unwrap() {
            let mut owner = owner.lock().unwrap();
            owner
                .begin_shutdown(std::time::Duration::from_secs(2))
                .unwrap();
            loop {
                match owner.poll_shutdown().unwrap() {
                    OwnerShutdownPoll::Pending => std::thread::yield_now(),
                    OwnerShutdownPoll::Complete => break,
                    OwnerShutdownPoll::Failed(error) => {
                        panic!("isolated fixture owner did not join: {error}")
                    }
                }
            }
        }
    }
}

/// Explicit fresh storage, with normal backend activation and declared runtime
/// dependencies. Manual unit fixtures cannot inherit a developer's catalog.
pub(in crate::ui) fn new_isolated_app(window: &mut Window, cx: &mut Context<AppView>) -> AppView {
    let storage = Arc::new(FixtureStorage {
        owners: Mutex::new(Vec::new()),
        directory: tempfile::tempdir().unwrap(),
    });
    let services = AppServices::from_config(StartupConfig {
        metadata_path: storage.directory.path().join("ui-state.json"),
        session_root_override: Some(storage.directory.path().join("sessions")),
    });
    services.metadata_store.save(&Default::default()).unwrap();
    minipi_backend::app::activate_for_desktop(&services.metadata_store, &services.draft_store)
        .unwrap();
    AppView::test_with_fixture_storage(window, cx, services, storage)
}

/// Initializes the test app in the same order as `main`.
///
/// `AppView::new` applies a project theme while it constructs the view, so
/// the MiniPi Material themes must be registered first or the lookup of the
/// light and dark presets panics.
pub(in crate::ui) fn init_themed_app(cx: &mut TestAppContext) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        crate::ui::settings::dialog::init(cx);
        crate::theme::register_themes(cx);
        crate::ui::settings::register_locale_selection_guard(cx);
    });
}
