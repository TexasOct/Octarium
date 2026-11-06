//! Explicit connection discovers session-only settings without submitting a draft.
use gpui_kit::{Context, IntoElement as _, component::Disableable as _};
use octarium_api::{Command, CommandResult, ErrorCode, commands::SettingsIntent};

use super::super::SessionPanel;
use crate::{i18n::message::MessageId, resource::ClosePhase};

impl SessionPanel {
    pub(in crate::panel) fn render_settings_connection(
        &self,
        cx: &mut Context<Self>,
    ) -> gpui_kit::AnyElement {
        let resource = self.resource.read(cx);
        let attached = resource.runtime_generation().is_some();
        let settings = resource.settings();
        let failed = settings.and_then(|settings| settings.failure.as_ref());
        let pending = self.settings_connect_pending
            || settings.is_some_and(|settings| settings.pending || settings.operation.is_some())
            || (attached && failed.is_none());
        let disabled = pending
            || if attached {
                self.settings_sink.is_none()
            } else {
                self.completion_backend.is_none()
            }
            || resource.transition_prepared()
            || !matches!(resource.close_phase(), ClosePhase::Open);
        let detail = failed.map_or_else(
            || self.text(MessageId::SessionSettingsConnectHint),
            |error| {
                self.text(match error.code {
                    ErrorCode::SynchronizationFailed => MessageId::SessionSettingsSyncFailed,
                    ErrorCode::UnknownOutcome => MessageId::SessionSettingsUnknownOutcome,
                    ErrorCode::Rejected => MessageId::SessionSettingsRejected,
                    _ => MessageId::SessionSettingsReadFailed,
                })
            },
        );
        octarium_component::controls::quiet_action("session-settings-connect")
            .track_focus(
                self.settings_toolbar
                    .focus(super::toolbar::Control::Connect),
            )
            .compact()
            .label(self.text(if pending {
                MessageId::SessionSettingsConnecting
            } else if attached {
                MessageId::SessionSettingsRetry
            } else {
                MessageId::SessionSettingsConnect
            }))
            .tooltip(detail)
            .disabled(disabled)
            .on_click(cx.listener(|panel, _, _, cx| {
                if panel.resource.read(cx).runtime_generation().is_some() {
                    panel.retry_connected_settings(cx);
                } else {
                    panel.connect_settings(cx);
                }
            }))
            .into_any_element()
    }

    pub(in crate::panel) fn render_settings_failure(
        &self,
        cx: &mut Context<Self>,
    ) -> gpui_kit::AnyElement {
        let resource = self.resource.read(cx);
        let Some(settings) = resource.settings() else {
            return gpui_kit::div().into_any_element();
        };
        if !settings.session_settings_required || settings.confirmed_lease.is_none() {
            return gpui_kit::div().into_any_element();
        }
        let Some(error) = settings.failure.as_ref() else {
            return gpui_kit::div().into_any_element();
        };
        let detail = self.text(match error.code {
            ErrorCode::SynchronizationFailed => MessageId::SessionSettingsSyncFailed,
            ErrorCode::UnknownOutcome => MessageId::SessionSettingsUnknownOutcome,
            ErrorCode::Rejected => MessageId::SessionSettingsRejected,
            _ => MessageId::SessionSettingsReadFailed,
        });
        octarium_component::controls::quiet_action("session-settings-retry")
            .track_focus(self.settings_toolbar.focus(super::toolbar::Control::Retry))
            .compact()
            .label(self.text(MessageId::SessionSettingsRetry))
            .tooltip(detail)
            .disabled(
                settings.operation.is_some()
                    || settings.pending
                    || self.settings_sink.is_none()
                    || resource.transition_prepared()
                    || !matches!(resource.close_phase(), ClosePhase::Open),
            )
            .on_click(cx.listener(|panel, _, _, cx| panel.retry_connected_settings(cx)))
            .into_any_element()
    }

    fn retry_connected_settings(&self, cx: &mut Context<Self>) {
        let resource = self.resource.read(cx);
        if resource.runtime_generation().is_none()
            || resource.transition_prepared()
            || !matches!(resource.close_phase(), ClosePhase::Open)
            || !resource.settings().is_some_and(|settings| {
                settings.session_settings_required
                    && settings.operation.is_none()
                    && !settings.pending
                    && settings.failure.is_some()
            })
        {
            return;
        }
        // Retry is a read, never a replay of the uncertain mutation. The
        // Backend retains uncertainty if this adapter cannot refresh authority.
        self.send_setting_intent(SettingsIntent::Retry, cx);
    }

    fn connect_settings(&mut self, cx: &mut Context<Self>) {
        let resource = self.resource.read(cx);
        if self.settings_connect_pending
            || resource.runtime_generation().is_some()
            || resource.transition_prepared()
            || !matches!(resource.close_phase(), ClosePhase::Open)
            || !resource
                .settings()
                .is_some_and(|settings| settings.session_settings_required)
        {
            return;
        }
        let Some((backend, session)) = self.completion_backend.clone() else {
            return;
        };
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
        // Await the original Backend completion. Dropping this observer never
        // retries startup, cancels ownership or consumes any draft payload.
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
