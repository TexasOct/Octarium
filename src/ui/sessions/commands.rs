use crate::ui::app::AppView;
use crate::ui::sessions;
use crate::ui::sessions::sidebar::now_secs;
use gpui_kit::Focusable as _;
use std::rc::Rc;
use std::time::Instant;

use crate::domain::{RuntimeState, SessionId, SessionSummary};
use crate::pi::protocol::PiEvent;

use gpui_kit::component::dock::BasePanel as _;

use gpui_kit::{Context, Window};

use crate::ui::sessions::controller::CommandFeedback;
use crate::ui::sessions::panel::{CloseSink, ExtensionSink, StopSink};

impl AppView {
    pub(in crate::ui) fn session_feedback(
        &mut self,
        id: &SessionId,
        error: CommandFeedback,
        cx: &mut Context<Self>,
    ) {
        if matches!(
            error,
            CommandFeedback::Deferred | CommandFeedback::Starting | CommandFeedback::Busy
        ) {
            return;
        }
        // Session failures are resource diagnostics, not global metadata errors.
        if let Some(resource) = self.session_resource(id) {
            resource.update(cx, |resource, cx| {
                resource
                    .conversation_mut()
                    .apply(PiEvent::Diagnostic(format!(
                        "Pi session command was not delivered: {error:?}"
                    )));
                cx.notify();
            });
        }
    }

    pub(in crate::ui) fn create_session(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.workspace_switch_committing() {
            return;
        }
        if self.is_closing() {
            return;
        }
        let Some(workspace_root) = self.workspace.workspace_root.clone() else {
            self.shell.banner = Some("Select a workspace before starting a session".into());
            cx.notify();
            return;
        };
        let Some(workspace_id) = self.saved.metadata.active_workspace.clone() else {
            return;
        };
        let mut id = SessionId::new_provisional();
        while self.session_ui.catalog.sessions.contains_key(&id)
            || self.saved.metadata.session_owner(&id).is_some()
        {
            id = SessionId::new_provisional();
        }
        let mut candidate = self.saved.metadata.clone();
        if let Err(error) = candidate
            .assign_session(&workspace_id, id.clone())
            .map_err(|error| error.to_string())
            .and_then(|_| self.schedule_candidate_metadata(candidate))
        {
            self.shell.banner = Some(format!("Could not register session: {error}"));
            cx.notify();
            return;
        }
        let summary = SessionSummary {
            id: id.clone(),
            session_file: None,
            workspace_root,
            name: None,
            first_message: None,
            name_display: None,
            last_activity: now_secs(),
            runtime_state: RuntimeState::Dormant,
            unread_activity: false,
        };
        self.session_ui.catalog.insert_new(summary.clone());
        if let Some(controller) = self.session_ui.sessions.clone() {
            if let Some(previous) = controller.borrow().focused().cloned()
                && let Some(panel) = controller.borrow().panel(&previous).cloned()
            {
                panel.update(cx, |panel, cx| panel.set_active(false, window, cx));
            }
            controller.borrow_mut().open_or_focus(summary, window, cx);
            self.bind_session_panel(&id, window, cx);
        }
    }

    pub(in crate::ui) fn select_session(
        &mut self,
        id: SessionId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.workspace_switch_committing() {
            return;
        }
        if self.is_closing() {
            return;
        }
        if self.saved.metadata.session_owner(&id) != self.saved.metadata.active_workspace.as_ref() {
            self.shell.banner =
                Some("Import this session into its own workspace before opening it".into());
            cx.notify();
            return;
        }
        let Some(summary) = self.summary_for(&id, cx) else {
            return;
        };
        if let Some(controller) = self.session_ui.sessions.clone() {
            if let Some(previous) = controller.borrow().focused().cloned()
                && previous != id
                && let Some(panel) = controller.borrow().panel(&previous).cloned()
            {
                panel.update(cx, |panel, cx| panel.set_active(false, window, cx));
            }
            controller.borrow_mut().open_or_focus(summary, window, cx);
            self.bind_session_panel(&id, window, cx);
            // `open_or_focus` updates controller state; release that borrow
            // before panel updates or native focus calls.
            let selected_panel = controller.borrow().panel(&id).cloned();
            if let Some(panel) = selected_panel {
                if let Some(dock) = self.workspace.workspace_dock.as_mut() {
                    let key = crate::domain::workspace::WorkspaceTabKey::session(id.clone());
                    let saved_slot = dock.has_saved_slot(&key);
                    if !dock.is_registered(&key) {
                        dock.add_session(key.clone(), panel.clone(), window, cx);
                    }
                    if !saved_slot {
                        dock.select(&key, window, cx);
                    }
                } else {
                    panel.update(cx, |panel, cx| panel.focus(window, cx));
                }
            }
        }
        self.session_ui.catalog.selected = Some(id.clone());
        if let Some(controller) = &self.session_ui.sessions
            && let Some(panel) = controller.borrow().panel(&id).cloned()
            && let Some(dock) = self.workspace.workspace_dock.as_mut()
        {
            let key = crate::domain::workspace::WorkspaceTabKey::session(id.clone());
            let saved_slot = dock.has_saved_slot(&key);
            if !dock.is_registered(&key) {
                dock.add_session(key.clone(), panel, window, cx);
            }
            if !saved_slot {
                dock.select(&key, window, cx);
            }
        }
        if let Some(summary) = self.summary_for(&id, cx) {
            self.session_ui.rename_input.update(cx, |input, cx| {
                input.set_value(summary.name.unwrap_or_default(), window, cx)
            });
        }
        cx.notify();
    }

    /// Install each panel's command paths once; activation only changes the
    /// retained panel's presentation state, never its scroller or widgets.
    pub(in crate::ui) fn bind_session_panel(
        &mut self,
        id: &SessionId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(controller) = self.session_ui.sessions.clone() else {
            return;
        };
        let Some(panel) = controller.borrow().panel(id).cloned() else {
            return;
        };
        if let Some(sink) = self.session_file_open_sink(id, panel.entity_id(), cx) {
            panel.update(cx, |panel, _| panel.set_file_open_sink(sink));
        }
        if self.session_ui.bound_panels.insert(id.clone()) {
            let submit_owner = Rc::downgrade(&controller);
            let submit: sessions::panel::SubmitSink = Rc::new(move |id, message, cx| {
                submit_owner.upgrade().is_some_and(|owner| {
                    matches!(
                        owner.borrow_mut().submit_prompt(id, &message, cx),
                        Ok(_) | Err(CommandFeedback::Deferred)
                    )
                })
            });
            let extension_owner = Rc::downgrade(&controller);
            let extension: ExtensionSink = Rc::new(move |id, value, cx| {
                extension_owner.upgrade().is_some_and(|owner| {
                    owner
                        .borrow_mut()
                        .respond_to_extension(id, value, Instant::now(), cx)
                        .is_ok()
                })
            });
            let stop_owner = Rc::downgrade(&controller);
            let settings_owner = Rc::downgrade(&controller);
            let settings: sessions::panel::SettingsSink = Rc::new(move |id, intent, cx| {
                if let Some(owner) = settings_owner.upgrade() {
                    owner.borrow_mut().settings_intent(id, intent, cx);
                }
            });
            let stop: StopSink = Rc::new(move |id, _| {
                if let Some(owner) = stop_owner.upgrade() {
                    let _ = owner.borrow_mut().stop_work(id);
                }
            });
            let weak = cx.weak_entity();
            let close: CloseSink = Rc::new(move |id, cx| {
                let weak = weak.clone();
                let id = id.clone();
                cx.spawn(async move |cx| {
                    let _ = weak.update(cx, |view, cx| view.request_session_close(&id, cx));
                })
                .detach();
            });
            panel.update(cx, |panel, _| {
                panel.set_submit_sink(submit);
                panel.set_settings_sink(settings);
                panel.set_extension_sink(extension);
                panel.set_stop_sink(stop);
                panel.set_close_sink(close);
            });
        }
        let locale = self.locale.resolved_locale();
        let key = crate::domain::workspace::WorkspaceTabKey::session(id.clone());
        let saved_slot = self
            .workspace
            .workspace_dock
            .as_ref()
            .is_some_and(|dock| dock.has_saved_slot(&key));
        panel.update(cx, |panel, cx| {
            panel.set_locale(locale, window, cx);
            if !saved_slot {
                panel.set_active(true, window, cx);
            }
        });
        if let Some(dock) = self.workspace.workspace_dock.as_mut() {
            if !dock.is_registered(&key) {
                dock.add_session(key.clone(), panel.clone(), window, cx);
            }
            if !saved_slot {
                dock.select(&key, window, cx);
            }
        } else {
            panel.read(cx).focus_handle(cx).focus(window, cx);
        }
    }
}
