#[cfg(test)]
use std::cell::RefCell;
use std::cell::RefCell as SharedRefCell;
use std::collections::HashSet;
use std::rc::Rc;
use std::sync::mpsc::{self};
use std::time::Duration;

use crate::domain::SessionCatalog;
use crate::i18n::{I18n, message::MessageId};
use crate::persistence::UiStateV3;
use crate::ui::files::{FilesCopy, FilesText};
use gpui_kit::component::input::InputState;
use minipi_backend::app::AppServices;

use gpui_kit::{AppContext as _, Context, Subscription, Task, Window};

use crate::theme::{self, AppearancePreference};

use crate::ui::sessions::catalog::SessionUiState;
use crate::ui::settings::appearance::AppearanceState;
use crate::ui::settings::locale::LocaleUiState;
use crate::ui::shell::background::BackgroundState;
use crate::ui::shell::close::ShutdownState;
use crate::ui::shell::layout::ShellState;
use crate::ui::shell::persistence::SavedUiState;
use crate::ui::workspace::files::FileUiState;
use crate::ui::workspace::switch::WorkspaceUiState;
/// Application composition. Feature groups retain their own state; process and file
/// resources remain in their existing controllers.
pub(in crate::ui) struct AppView {
    #[cfg(test)]
    pub(in crate::ui) opening_controller_factory: Option<
        Box<dyn FnOnce(std::path::PathBuf) -> crate::ui::sessions::controller::SessionController>,
    >,
    pub(in crate::ui) workspace: WorkspaceUiState,
    pub(in crate::ui) session_ui: SessionUiState,
    pub(in crate::ui) file_ui: FileUiState,
    pub(in crate::ui) shutdown: ShutdownState,
    pub(in crate::ui) saved: SavedUiState,
    pub(in crate::ui) background: BackgroundState,
    pub(in crate::ui) appearance: AppearanceState,
    pub(in crate::ui) locale: LocaleUiState,
    pub(in crate::ui) shell: ShellState,
    _window_activation_subscription: Subscription,
    _appearance_subscription: Subscription,
    _startup_metadata_task: Task<()>,
    _poll_task: Task<()>,
    _session_wake_task: Task<()>,
}

impl AppView {
    /// Update retained feature entities in place after the window language changes.
    pub(in crate::ui) fn apply_locale_to_retained(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let locale = self.locale.resolved_locale();
        // Toolkit menus and default dialogs share one process locale in the
        // current single-product-window application.
        gpui_kit::component::set_locale(match locale {
            crate::domain::settings::locale::SupportedLocale::EnUs => "en",
            crate::domain::settings::locale::SupportedLocale::ZhCn => "zh-CN",
        });
        if let Some(controller) = self.session_ui.sessions.as_ref() {
            let panels = {
                let controller = controller.borrow();
                controller
                    .open_ids()
                    .into_iter()
                    .filter_map(|id| controller.panel(&id).cloned())
                    .collect::<Vec<_>>()
            };
            for panel in panels {
                panel.update(cx, |panel, cx| panel.set_locale(locale, window, cx));
            }
        }
        if let Some(surface) = self.file_ui.files_surface.as_ref() {
            let translator = Rc::new(SharedRefCell::new(I18n::new(locale)));
            let copy: FilesCopy = Rc::new(move |text: FilesText| {
                crate::ui::files::copy::translate(&mut translator.borrow_mut(), text)
            });
            surface.update(cx, |surface, cx| surface.set_copy(copy, cx));
        }
        let session_name = self
            .locale
            .i18n
            .tr(MessageId::AppSessionNamePlaceholder, &[]);
        let project_name = self
            .locale
            .i18n
            .tr(MessageId::AppProjectNamePlaceholder, &[]);
        let project_description = self
            .locale
            .i18n
            .tr(MessageId::AppProjectDescriptionPlaceholder, &[]);
        self.session_ui.rename_input.update(cx, |input, cx| {
            input.set_placeholder(session_name, window, cx)
        });
        self.shell.project_name_input.update(cx, |input, cx| {
            input.set_placeholder(project_name, window, cx)
        });
        self.shell
            .project_description_input
            .update(cx, |input, cx| {
                input.set_placeholder(project_description, window, cx)
            });
        cx.notify();
    }

    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        Self::with_services(window, cx, AppServices::from_environment())
    }

    #[cfg(test)]
    pub(in crate::ui) fn test_with_services(
        window: &mut Window,
        cx: &mut Context<Self>,
        services: AppServices,
    ) -> Self {
        Self::with_services(window, cx, services)
    }

    fn with_services(window: &mut Window, cx: &mut Context<Self>, services: AppServices) -> Self {
        let AppServices {
            session_root_override,
            metadata_store,
            persistence,
            draft_store,
        } = services;
        let metadata = UiStateV3::default();
        theme::apply_theme(metadata.theme_preset, metadata.appearance, window, cx);
        let rename_input = cx.new(|cx| InputState::new(window, cx).placeholder("Session name"));
        let project_name_input =
            cx.new(|cx| InputState::new(window, cx).placeholder("Project / workspace name"));
        let project_description_input =
            cx.new(|cx| InputState::new(window, cx).placeholder("Project description"));
        let (background_tx, background_rx) = mpsc::channel();
        let (session_wake, mut wake_receiver) =
            crate::ui::shell::background::session_frame_channel();

        let startup_request_id = 1;
        let startup_store = metadata_store.clone();
        let startup_load = cx.background_executor().spawn(async move {
            crate::ui::shell::persistence::resolve_startup_metadata(
                startup_request_id,
                &startup_store,
                session_root_override,
            )
        });

        let startup_metadata_task = cx.spawn_in(window, async move |this, cx| {
            let result = startup_load.await;
            let _ = this.update_in(cx, |view, window, cx| {
                view.apply_startup_metadata(result, window, cx);
            });
        });

        let appearance_subscription = cx.observe_window_appearance(window, |view, window, cx| {
            if view.saved.metadata.appearance == AppearancePreference::System {
                theme::apply_theme(
                    view.saved.metadata.theme_preset,
                    AppearancePreference::System,
                    window,
                    cx,
                );
                window.refresh();
                cx.notify();
            }
        });

        let window_activation_subscription =
            cx.observe_window_activation(window, |view, window, cx| {
                if window.is_window_active()
                    && let Some(surface) = view.file_ui.files_surface.as_ref()
                {
                    surface.update(cx, |surface, cx| {
                        surface.handle_window_activation(window, cx)
                    });
                }
            });

        let task = cx.spawn_in(window, async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(80))
                    .await;
                let Some(this) = this.upgrade() else {
                    break;
                };
                let _ = this.update_in(cx, |view, window, cx| {
                    if view.poll_updates(window, cx) {
                        cx.notify();
                    }
                });
            }
        });
        let wake_task = cx.spawn_in(window, async move |this, cx| {
            loop {
                // The standard sync_channel has no async recv. Poll its
                // readiness on GPUI's background executor, then cross into
                // the view's window context only on the foreground executor.
                let wait = cx
                    .background_executor()
                    .spawn(async move { (wake_receiver.recv().await, wake_receiver) });
                let (received, receiver) = wait.await;
                wake_receiver = receiver;
                if !received || this.upgrade().is_none() {
                    break;
                }
                if this
                    .update_in(cx, |view, window, cx| {
                        view.schedule_session_frame(window, cx);
                    })
                    .is_err()
                {
                    break;
                }
            }
        });

        Self {
            #[cfg(test)]
            opening_controller_factory: None,
            workspace: WorkspaceUiState {
                workspace_root: None,
                session_root: None,
                workspace_switch_generation: 0,
                pending_workspace_switch: None,
                workspace_switch_state: None,
                restore_pending_sessions: Vec::new(),
                workspace_dock: None,
                rename: None,
                pending_project_removal: None,
            },
            session_ui: SessionUiState {
                catalog: SessionCatalog::default(),
                unowned_sessions: Vec::new(),
                sessions: None,
                bound_panels: HashSet::new(),
                rename_input,
            },
            file_ui: FileUiState {
                files_surface: None,
                _files_expansion_subscription: None,
                _files_panel_open_subscription: None,
                _files_surface_observer: None,
                file_close_requested: false,
                workspace_switch_close_requested: false,
                closing_file_id: None,
                pending_close_focus: None,
            },
            shutdown: crate::ui::shell::close::ShutdownState {
                close_flush: crate::ui::shell::close::CloseFlush::default(),
                session_shutdown: crate::ui::shell::close::SessionShutdown::Idle,
                native_close_cancelled: false,
                product_close_decision: None,
                closing_sessions: HashSet::new(),
                window_remove_scheduled: false,
            },
            saved: crate::ui::shell::persistence::SavedUiState {
                persistence: Some(persistence),
                draft_store,
                metadata,
                metadata_ready: false,
                startup_metadata_request: Some(startup_request_id),
                client_preferences: None,
                client_preference_store: None,
                backend_host: None,
            },
            background: crate::ui::shell::background::BackgroundState {
                session_wake,
                frame_drain_scheduled: false,
                catalog_generation: 0,
                background_tx,
                background_rx,
            },
            appearance: crate::ui::settings::appearance::AppearanceState {
                pending_theme_overrides:
                    crate::ui::settings::appearance::PendingThemeOverrides::default(),
                popover_open: false,
            },
            locale: LocaleUiState::new(),
            shell: crate::ui::shell::layout::ShellState {
                #[cfg(test)]
                shell_renders: std::cell::Cell::new(0),
                #[cfg(test)]
                shell_render_durations: RefCell::new(Vec::new()),
                shell_panels: crate::ui::shell::layout::ShellPanelPreferences::default(),
                main_layout: cx.new(|_| gpui_kit::base::ResizableState::default()),
                divider_held: std::rc::Rc::new(std::cell::Cell::new(false)),
                notices: Vec::new(),
                notice_seq: 0,
                window_drag_armed: false,
                project_name_input,
                project_description_input,
            },
            _window_activation_subscription: window_activation_subscription,
            _appearance_subscription: appearance_subscription,
            _startup_metadata_task: startup_metadata_task,
            _poll_task: task,
            _session_wake_task: wake_task,
        }
    }
}

#[cfg(test)]
mod tests;
