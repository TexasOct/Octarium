//! AppKit lifecycle: wait for the local connection, then keep one restorable window.
use std::{cell::RefCell, rc::Rc};

use nsh_core::{
    desktop::{QuitMode, TrayTitleRun, WindowAttributes},
    element::{
        desktop::{self, MenuItem, WindowRef},
        run_on_main_thread,
    },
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
/// Menu bar for the GPUI host, which draws no tray itself.
#[cfg(feature = "gpui")]
mod tray;

#[derive(Clone)]
pub(super) struct Desktop {
    pub(super) open: Signal<bool>,
    window: Rc<RefCell<Option<WindowRef>>>,
    choice: Signal<bool>,
    /// Content of the tray last published. The backend replaces the menu bar
    /// item on every publish, so a re-run that found nothing new must not.
    tray: Rc<RefCell<Option<String>>>,
    state: ViewState,
    copy: Locale,
}

impl Desktop {
    pub(super) fn install(state: &ViewState, copy: Locale) -> Self {
        desktop::set_quit_mode(QuitMode::Explicit);
        let this = Self {
            open: signal(false),
            window: Rc::default(),
            choice: signal(false),
            tray: Rc::default(),
            state: state.clone(),
            copy,
        };
        let reopen = this.clone();
        desktop::on_reopen(move || reopen.show_window());
        let quit = this.clone();
        desktop::on_quit_request(move || quit.request_quit());
        let tray = this.clone();
        effect(move || tray.update_tray());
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

    fn update_tray(&self) {
        let model = self.state.model;
        let status = model.with(|m| m.status.clone());
        if model.with(ready) && !self.open.get_untracked() {
            self.open.set(true);
        }
        let open = self.open.get_untracked();
        let copy = self.copy.get();
        let mut copy = copy.borrow_mut();
        let mut tr = |id| copy.tr(id, &[]);
        let mut items = Vec::new();
        // Every publish replaces the menu bar item, so the content is built
        // first: a re-run that found nothing new leaves the item alone.
        let mut signature = String::new();
        if open {
            let show = self.clone();
            let label = tr(MessageId::WindowTrayOpen);
            signature.push_str(&label);
            items.push(MenuItem::new(label).on_select(move || show.show_window()));
        } else {
            let id = match status {
                Status::WorkerUnavailable => MessageId::WindowTrayWorkerUnavailable,
                Status::ObservationUnavailable => MessageId::WindowTrayStartupFailed,
                _ => MessageId::WindowTrayStarting,
            };
            let label = tr(id);
            signature.push_str(&label);
            items.push(MenuItem::new(label).disabled(true));
            if status == Status::ObservationUnavailable {
                let state = self.state.clone();
                let label = tr(MessageId::WindowTrayRetry);
                signature.push_str(&label);
                items.push(MenuItem::new(label).on_select(move || state.reconnect()));
            }
        }
        signature.push('\u{1}');
        items.push(MenuItem::separator());
        let quit_service = self.clone();
        let label = tr(MessageId::WindowQuitService);
        signature.push_str(&label);
        items.push(MenuItem::new(label).on_select(move || quit_service.request_quit_service()));
        let quit = self.clone();
        let label = tr(MessageId::WindowQuitClient);
        signature.push_str(&label);
        items.push(MenuItem::new(label).on_select(move || quit.request_quit()));
        signature.push_str(&format!("{open}|{status:?}"));
        if !publish_tray(&self.tray, signature) {
            return;
        }
        desktop::set_tray(
            desktop::tray()
                .title([TrayTitleRun::new("Octarium")])
                .menu(items),
        );
    }

    fn show_window(&self) {
        if let Some(window) = self.window.borrow().clone() {
            window.focus();
        }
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

    pub(super) fn request_quit(&self) {
        batch(|| self.choice.set(false));
        self.state.request_window_close(
            WindowCloseKind::QuitApp,
            Rc::new(quit_client),
            Rc::new(desktop::cancel_quit_request),
        );
        // The existing data-loss guard is rendered in the main window.
        if self.state.window_close.with_untracked(Option::is_some) {
            self.show_window();
        }
    }

    /// Quits the client and stops the local service it launched.
    ///
    /// The request is written only after the data-loss guard agrees: a quit that
    /// ends terminals has to ask the same question as any other close.
    pub(super) fn request_quit_service(&self) {
        batch(|| self.choice.set(false));
        self.state.request_window_close(
            WindowCloseKind::QuitService,
            Rc::new(|| {
                // An attach-only launch owns no process; the profile refuses.
                let _ = octarium_daemon_manager::stop_local(&crate::nsh::profile());
                quit_client();
            }),
            Rc::new(desktop::cancel_quit_request),
        );
        // The existing data-loss guard is rendered in the main window.
        if self.state.window_close.with_untracked(Option::is_some) {
            self.show_window();
        }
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
    drop(run_on_main_thread(|| {
        // SAFETY: `NSApplication` is main-thread only, and so is this closure.
        let Some(mtm) = nsh_platform_macos::objc2::MainThreadMarker::new() else {
            std::process::exit(0);
        };
        nsh_platform_macos::objc2_app_kit::NSApplication::sharedApplication(mtm).terminate(None);
    }));
}

/// The GPUI host owns the native menu-bar item.
#[cfg(feature = "gpui")]
pub(crate) fn tray_host() -> Rc<dyn nsh_platform_gpui::TrayHost> {
    Rc::new(tray::Host)
}

/// Records the tray content last published.
///
/// The GPUI backend replaces the menu bar item on every publish, so a re-run of
/// the tray effect that found nothing new must leave the item alone: rebuilding
/// it is what a reader sees as the icon blinking.
fn publish_tray(cache: &Rc<RefCell<Option<String>>>, content: String) -> bool {
    let mut cache = cache.borrow_mut();
    if cache.as_deref() == Some(content.as_str()) {
        return false;
    }
    *cache = Some(content);
    true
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
        let cache = Rc::default();
        assert!(publish_tray(&cache, "open|Observing".into()));
        assert!(!publish_tray(&cache, "open|Observing".into()));
        assert!(publish_tray(&cache, "open|NoWorkspaces".into()));
        assert!(!publish_tray(&cache, "open|NoWorkspaces".into()));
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
