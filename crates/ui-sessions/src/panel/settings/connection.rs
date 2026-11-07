//! Explicit backend-advertised connection/read actions never consume a draft.
use gpui_kit::{Context, IntoElement as _, component::Disableable as _};
use octarium_api::{
    Command, CommandResult,
    snapshots::{SettingAction, SettingConnection},
};

use super::super::SessionPanel;
use crate::i18n::message::MessageId;

impl SessionPanel {
    pub(in crate::panel) fn render_settings_connection(
        &self,
        cx: &mut Context<Self>,
    ) -> gpui_kit::AnyElement {
        let Some(control) = self
            .resource
            .read(cx)
            .settings()
            .and_then(|settings| settings.controls.connect.clone())
        else {
            return gpui_kit::div().into_any_element();
        };
        let loading = self.settings_connect_pending || control.loading;
        let label = if loading {
            MessageId::SessionSettingsConnecting
        } else if matches!(&control.action, SettingAction::EnsureRuntime { .. }) {
            MessageId::SessionSettingsConnect
        } else {
            MessageId::SessionSettingsRetry
        };
        octarium_component::controls::quiet_action("session-settings-connect")
            .track_focus(
                self.settings_toolbar
                    .focus(super::toolbar::Control::Connect),
            )
            .compact()
            .label(self.text(label))
            .tooltip(
                control
                    .error
                    .clone()
                    .unwrap_or_else(|| self.text(MessageId::SessionSettingsConnectHint)),
            )
            .disabled(!self.connection_enabled(&control, cx))
            .on_click(cx.listener(|panel, _, _, cx| panel.run_connection_action(true, cx)))
            .into_any_element()
    }

    pub(in crate::panel) fn render_settings_failure(
        &self,
        cx: &mut Context<Self>,
    ) -> gpui_kit::AnyElement {
        let Some(control) = self
            .resource
            .read(cx)
            .settings()
            .and_then(|settings| settings.controls.retry.clone())
        else {
            return gpui_kit::div().into_any_element();
        };
        octarium_component::controls::quiet_action("session-settings-retry")
            .track_focus(self.settings_toolbar.focus(super::toolbar::Control::Retry))
            .compact()
            .label(self.text(MessageId::SessionSettingsRetry))
            .tooltip(control.error.clone().unwrap_or_default())
            .disabled(!self.connection_enabled(&control, cx))
            .on_click(cx.listener(|panel, _, _, cx| panel.run_connection_action(false, cx)))
            .into_any_element()
    }

    fn connection_enabled(&self, control: &SettingConnection, cx: &gpui_kit::App) -> bool {
        control.enabled
            && !control.loading
            && !self.settings_connect_pending
            && self.settings_eligible(cx)
            && match &control.action {
                SettingAction::Settings(_) => self.settings_sink.is_some(),
                SettingAction::EnsureRuntime { .. } => self.completion_backend.is_some(),
                _ => false,
            }
    }

    fn run_connection_action(&mut self, connect: bool, cx: &mut Context<Self>) {
        let Some(control) = self.resource.read(cx).settings().and_then(|settings| {
            if connect {
                settings.controls.connect.clone()
            } else {
                settings.controls.retry.clone()
            }
        }) else {
            return;
        };
        if !self.connection_enabled(&control, cx) {
            return;
        }
        let session = match control.action {
            // Retry is the advertised read, never a replay of an uncertain mutation.
            SettingAction::Settings(intent) => {
                self.send_setting_intent(intent, cx);
                return;
            }
            SettingAction::EnsureRuntime { session } => session,
            _ => return,
        };
        let Some((backend, owned_session)) = self.completion_backend.clone() else {
            return;
        };
        if owned_session != session {
            return;
        }
        let service = backend.identity();
        let resource = self.resource.entity_id();
        let handle = match backend.command(Command::EnsureSessionRuntime {
            session: session.clone(),
        }) {
            Ok(handle) => handle,
            Err(error) => {
                self.show_command_failure(error.to_string(), cx);
                return;
            }
        };
        self.settings_connect_pending = true;
        cx.notify();
        // Observe only the original completion; never resubmit after uncertainty.
        cx.spawn(async move |weak, cx| {
            let result = handle.completed().await;
            let _ = weak.update(cx, |panel, cx| {
                let current = panel.resource.entity_id() == resource
                    && panel
                        .completion_backend
                        .as_ref()
                        .is_some_and(|(backend, key)| {
                            backend.identity() == service && key == &session
                        });
                if !current {
                    return;
                }
                panel.settings_connect_pending = false;
                match result {
                    Ok(CommandResult::RuntimeAttached { lease }) if lease.session == session => {}
                    Ok(_) => {
                        panel.show_command_failure("Unexpected connection response".into(), cx)
                    }
                    Err(error) => panel.show_command_failure(error.to_string(), cx),
                }
                cx.notify();
            });
        })
        .detach();
    }
}
