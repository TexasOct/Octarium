//! AppKit lifecycle: wait for the local connection, then keep one restorable window.
use std::{cell::RefCell, rc::Rc};

use nsh_core::{
    desktop::{QuitMode, TrayTitleRun, WindowAttributes},
    element::desktop::{self, MenuItem, WindowRef},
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
        if open {
            let show = self.clone();
            items.push(
                MenuItem::new(tr(MessageId::WindowTrayOpen)).on_select(move || show.show_window()),
            );
        } else {
            let id = match status {
                Status::WorkerUnavailable => MessageId::WindowTrayWorkerUnavailable,
                Status::ObservationUnavailable => MessageId::WindowTrayStartupFailed,
                _ => MessageId::WindowTrayStarting,
            };
            items.push(MenuItem::new(tr(id)).disabled(true));
            if status == Status::ObservationUnavailable {
                let state = self.state.clone();
                items.push(
                    MenuItem::new(tr(MessageId::WindowTrayRetry))
                        .on_select(move || state.reconnect()),
                );
            }
        }
        let quit = self.clone();
        items.push(
            MenuItem::new(tr(MessageId::WindowQuitClient)).on_select(move || quit.request_quit()),
        );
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
            Rc::new(desktop::quit),
            Rc::new(desktop::cancel_quit_request),
        );
        // The existing data-loss guard is rendered in the main window.
        if self.state.window_close.with_untracked(Option::is_some) {
            self.show_window();
        }
    }
}

/// Install this app's menu bar for the GPUI host.
///
/// The GPUI backend draws no tray and leaves it to the app. Its host must live
/// on the app thread, while the app root that publishes the tray is built
/// elsewhere, so this runs from the host entry before the app starts.
pub(crate) fn install_tray() {
    #[cfg(feature = "gpui")]
    tray::Host::install();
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
