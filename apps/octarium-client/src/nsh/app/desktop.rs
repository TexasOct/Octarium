//! Desktop lifecycle: wait for the local connection, then keep one restorable window.
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    time::Duration,
};

#[cfg(feature = "gpui")]
use nsh_core::element::run_on_main_thread;
use nsh_core::element::{blocking, spawn};
#[cfg(not(feature = "gpui"))]
use nsh_core::{desktop::TrayTitleRun, element::desktop::MenuItem};
use nsh_core::{
    desktop::{QuitMode, WindowAttributes},
    element::desktop::{self, WindowRef},
    prelude::*,
};
use octarium_i18n::message::MessageId;

use super::Locale;
use crate::nsh::window::{
    ViewState,
    closing::policy::WindowCloseKind,
    model::{Model, Status},
};

mod choice;
#[cfg(feature = "gpui")]
pub(crate) mod tray;

const TRAY_TITLE: &str = "Octarium";
/// How long a full quit waits for the supervisor and its worker to leave.
const SHUTDOWN_TIMEOUT: Duration = Duration::from_secs(5);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum TrayAction {
    Open,
    Retry,
    /// Stops the local service and ends the client.
    QuitService,
    /// Ends the window only: the tray, the supervisor and its worker stay.
    CloseClient,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum TrayEntry {
    Item(String, Option<TrayAction>),
    Separator,
}

#[derive(Clone)]
pub(super) struct Desktop {
    pub(super) open: Signal<bool>,
    /// Whether a window was opened once: a close the user asked for is not
    /// reopened by the next model update.
    opened: Rc<Cell<bool>>,
    /// A full quit is under way: its menu accepts no second request.
    quitting: Signal<bool>,
    window: Rc<RefCell<Option<WindowRef>>>,
    choice: Signal<bool>,
    tray: Rc<RefCell<Vec<TrayEntry>>>,
    state: ViewState,
    copy: Locale,
}

impl Desktop {
    pub(super) fn install(state: &ViewState, copy: Locale) -> Self {
        desktop::set_quit_mode(QuitMode::Explicit);
        let this = Self {
            open: signal(false),
            opened: Rc::default(),
            quitting: signal(false),
            window: Rc::default(),
            choice: signal(false),
            tray: Rc::default(),
            state: state.clone(),
            copy,
        };
        let reopen = this.clone();
        desktop::on_reopen(move || reopen.show_window());
        let quit = this.clone();
        // The app's own quit (Cmd+Q, the Dock) ends everything the app started.
        desktop::on_quit_request(move || quit.request_quit_service());
        let desktop = this.clone();
        #[cfg(not(feature = "gpui"))]
        effect(move || {
            if let Some(entries) = desktop.update_tray() {
                desktop.publish_tray(entries);
            }
        });
        #[cfg(feature = "gpui")]
        {
            let (send, mut receive) = tokio::sync::mpsc::unbounded_channel();
            spawn(async move {
                while let Some(action) = receive.recv().await {
                    desktop.activate_tray(action);
                }
            });
            let desktop = this.clone();
            effect(move || {
                if let Some(entries) = desktop.update_tray() {
                    let send = send.clone();
                    // AppKit owns the status item; only menu data crosses threads.
                    drop(run_on_main_thread(move || tray::show(entries, send)));
                }
            });
        }
        this
    }

    pub(super) fn close_choice(&self) -> impl IntoElement + 'static {
        choice::overlay(self.clone())
    }

    pub(super) fn bind_window(&self) {
        let window = desktop::current_window();
        let mut attrs = WindowAttributes::default();
        attrs.close_on_press = Some(false);
        window.set(attrs);
        *self.window.borrow_mut() = Some(window.clone());
        let this = self.clone();
        window.on_close_press(move |_| this.ask_close());
    }

    fn update_tray(&self) -> Option<Vec<TrayEntry>> {
        let model = self.state.model;
        let status = model.with(|m| m.status.clone());
        if model.with(ready) && !self.opened.replace(true) {
            self.open.set(true);
        }
        let open = self.open.get();
        let quitting = self.quitting.get();
        let copy = self.copy.get();
        let mut copy = copy.borrow_mut();
        let mut tr = |id| copy.tr(id, &[]);
        let entries = tray_entries(open, !self.opened.get(), quitting, status, &mut tr);
        tray_update(&self.tray, entries)
    }

    #[cfg(not(feature = "gpui"))]
    fn publish_tray(&self, entries: Vec<TrayEntry>) {
        let items = entries.into_iter().map(|entry| match entry {
            TrayEntry::Item(label, Some(action)) => {
                let this = self.clone();
                MenuItem::new(label).on_select(move || this.activate_tray(action))
            }
            TrayEntry::Item(label, None) => MenuItem::new(label).disabled(true),
            TrayEntry::Separator => MenuItem::separator(),
        });
        desktop::set_tray(
            desktop::tray()
                .title([TrayTitleRun::new(TRAY_TITLE)])
                .menu(items),
        );
    }

    fn activate_tray(&self, action: TrayAction) {
        if self.quitting.get_untracked() {
            return;
        }
        match action {
            TrayAction::Open => self.show_window(),
            TrayAction::Retry => self.state.reconnect(),
            TrayAction::QuitService => self.request_quit_service(),
            TrayAction::CloseClient => self.request_close_client(),
        }
    }

    fn show_window(&self) {
        self.open.set(true);
        if let Some(window) = self.window.borrow().clone()
            && window.state().is_some()
        {
            window.show();
            window.focus();
        }
        // A window opened from a resident app takes the Dock back first.
        #[cfg(feature = "gpui")]
        drop(run_on_main_thread(tray::activate_app));
    }

    fn ask_close(&self) {
        if self.choice.get_untracked() || self.state.window_close.with_untracked(Option::is_some) {
            return;
        }
        batch(|| self.choice.set(true));
    }

    pub(super) fn dismiss_choice(&self) {
        batch(|| self.choice.set(false));
    }

    pub(super) fn hide_window(&self) {
        batch(|| self.choice.set(false));
        if let Some(window) = self.window.borrow().clone() {
            window.hide();
        }
    }

    /// Closes the client's window and leaves the tray resident.
    ///
    /// The local service is untouched: the supervisor and the worker it started
    /// keep running, so reopening the window finds every session where it was.
    /// The app leaves the Dock, as a menu-bar app showing no window should.
    fn close_client(&self) {
        batch(|| {
            self.choice.set(false);
            self.open.set(false);
        });
        #[cfg(feature = "gpui")]
        drop(run_on_main_thread(|| tray::set_background_resident(true)));
    }

    /// Ends the window after the data-loss guard agrees, keeping the service.
    pub(super) fn request_close_client(&self) {
        batch(|| self.choice.set(false));
        let desktop = self.clone();
        self.state.request_window_close(
            WindowCloseKind::QuitApp,
            Rc::new(move || desktop.close_client()),
            Rc::new(|| {}),
        );
        // The guard is rendered in the main window: a closed one shows it.
        if self.state.window_close.with_untracked(Option::is_some) {
            self.show_window();
        }
    }

    /// Quits the client and stops the local service it launched.
    ///
    /// The request is written only after the data-loss guard agrees: a quit that
    /// ends terminals has to ask the same question as any other close. The
    /// supervisor ends its worker before it leaves, so waiting for it is waiting
    /// for both; only then does the client end itself.
    pub(super) fn request_quit_service(&self) {
        if self.quitting.get_untracked() {
            return;
        }
        batch(|| self.choice.set(false));
        let desktop = self.clone();
        self.state.request_window_close(
            WindowCloseKind::QuitService,
            Rc::new(move || desktop.stop_service_and_quit()),
            Rc::new(desktop::cancel_quit_request),
        );
        // The existing data-loss guard is rendered in the main window.
        if self.state.window_close.with_untracked(Option::is_some) {
            self.show_window();
        }
    }

    fn stop_service_and_quit(&self) {
        if self.quitting.get_untracked() {
            return;
        }
        self.quitting.set(true);
        let profile = crate::nsh::profile();
        spawn(async move {
            // An attach-only profile owns no process; it answers at once.
            let _ = blocking(move || {
                octarium_daemon_manager::shutdown_local(&profile, SHUTDOWN_TIMEOUT)
            })
            .await;
            quit_client();
        });
    }
}

/// Ends the client once the data-loss guard agrees, on every host.
///
/// The GPUI host's `quit()` only removes the window it owns and returns: the
/// run loop stays alive for the menu bar (`QuitMode::Explicit`), so the client —
/// which owns that application — finishes the quit itself with AppKit's own
/// `terminate:`. The AppKit host quits through the last-window policy instead.
pub(super) fn quit_client() {
    desktop::quit();
    #[cfg(feature = "gpui")]
    drop(run_on_main_thread(tray::terminate_app));
}

/// The menu for the app's state: startup until a window opened, then the
/// window's own entries.
fn tray_entries(
    open: bool,
    never_opened: bool,
    quitting: bool,
    status: Status,
    tr: &mut impl FnMut(MessageId) -> String,
) -> Vec<TrayEntry> {
    use TrayAction::*;
    use TrayEntry::{Item, Separator};
    if quitting {
        // One disabled line: a quit that stops the service accepts no other
        // request while it waits for it.
        return vec![Item(tr(MessageId::WindowTrayStopping), None)];
    }
    let mut items = Vec::new();
    if never_opened && !open {
        let id = match status {
            Status::WorkerUnavailable => MessageId::WindowTrayWorkerUnavailable,
            Status::ObservationUnavailable => MessageId::WindowTrayStartupFailed,
            _ => MessageId::WindowTrayStarting,
        };
        items.push(Item(tr(id), None));
        if status == Status::ObservationUnavailable {
            items.push(Item(tr(MessageId::WindowTrayRetry), Some(Retry)));
        }
    } else {
        // A window is open, or was: the menu opens it again instead of
        // reporting a startup that already finished.
        items.push(Item(tr(MessageId::WindowTrayOpen), Some(Open)));
    }
    items.extend([
        Separator,
        Item(tr(MessageId::WindowQuitService), Some(QuitService)),
        Item(tr(MessageId::WindowQuitClient), Some(CloseClient)),
    ]);
    items
}

/// Model changes that don't affect the visible menu don't rebuild it.
fn tray_update(cache: &RefCell<Vec<TrayEntry>>, entries: Vec<TrayEntry>) -> Option<Vec<TrayEntry>> {
    let mut cache = cache.borrow_mut();
    if *cache == entries {
        return None;
    }
    cache.clone_from(&entries);
    Some(entries)
}

fn ready(model: &Model) -> bool {
    model.connected
        && model.registry_service.is_some()
        && model.registry_request == Some(model.request)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn identical_tray_content_is_not_published_twice() {
        let cache = RefCell::default();
        let open = |label: &str| vec![TrayEntry::Item(label.into(), Some(TrayAction::Open))];
        assert_eq!(tray_update(&cache, open("Open")), Some(open("Open")));
        assert_eq!(tray_update(&cache, open("Open")), None);
        assert_eq!(tray_update(&cache, open("打开")), Some(open("打开")));
    }

    #[test]
    fn tray_offers_retry_only_after_observation_failure_before_first_open() {
        let actions = |open, never_opened, status| {
            tray_entries(open, never_opened, false, status, &mut |_| String::new())
                .into_iter()
                .filter_map(|entry| match entry {
                    TrayEntry::Item(_, action) => action,
                    TrayEntry::Separator => None,
                })
                .collect::<Vec<_>>()
        };
        use TrayAction::*;
        assert_eq!(
            actions(false, true, Status::WorkerUnavailable),
            [QuitService, CloseClient]
        );
        assert_eq!(
            actions(false, true, Status::ObservationUnavailable),
            [Retry, QuitService, CloseClient]
        );
        assert_eq!(
            actions(true, false, Status::ObservationUnavailable),
            [Open, QuitService, CloseClient]
        );
        // A window the user closed is the menu's to open again.
        assert_eq!(
            actions(false, false, Status::Observing),
            [Open, QuitService, CloseClient]
        );
    }

    #[test]
    fn a_quit_in_progress_offers_nothing_else() {
        let entries = tray_entries(true, false, true, Status::Observing, &mut |_| String::new());
        assert_eq!(entries.len(), 1);
        assert!(matches!(entries[0], TrayEntry::Item(_, None)));
    }

    #[test]
    fn startup_requires_an_accepted_registry_for_the_current_request() {
        let mut model = Model::connecting(2);
        assert!(!ready(&model));
        model.connected = true;
        model.registry_request = Some(2);
        assert!(!ready(&model));
        model.registry_service = Some(octarium_api::ServiceId {
            backend: octarium_api::BackendId::parse("local").unwrap(),
            epoch: 1,
        });
        model.registry_request = Some(1);
        assert!(!ready(&model));
        model.registry_request = Some(2);
        model.status = Status::NoWorkspaces;
        assert!(ready(&model));
    }
}
