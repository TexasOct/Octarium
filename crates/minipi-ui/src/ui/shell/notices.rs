use crate::i18n::message::{MessageId, UiValue};
use crate::ui::app::AppView;
use crate::ui::components::controls::icon_action;
use crate::ui::shell::close::SessionShutdown;
use crate::ui::shell::layout::{NoticeKind, ShellNotice, ShellState};

use gpui_kit::component::WindowExt as _;
use gpui_kit::component::dialog::DialogButtonProps;
use gpui_kit::component::{IconName, StyledExt as _};

use gpui_kit::{
    AnyElement, Context, Div, InteractiveElement as _, IntoElement as _, ParentElement as _,
    Styled as _, TestSupportExt as _, div, px, relative,
};

use crate::theme::{self, MaterialTokens};
use crate::ui::sessions::controller::CloseDecisionStatus;
use std::{cell::Cell, rc::Rc};

#[derive(Clone, PartialEq)]
enum SessionCloseDecision {
    Removal(crate::ui::workspace::teardown::RemovalDecisionKey),
    RemovalFailure(crate::ui::workspace::teardown::RemovalFailureKey),
    SwitchWait(u64),
    Session {
        id: crate::domain::SessionId,
        workspace: Option<minipi_api::WorkspaceKey>,
        controller: usize,
        resource: gpui_kit::EntityId,
        phase: crate::ui::sessions::resource::ClosePhase,
        intent: Option<crate::ui::sessions::controller::CloseIntentKey>,
        switch: Option<u64>,
        native: Option<std::time::Instant>,
    },
}

pub(in crate::ui) struct SessionCloseDialog {
    key: SessionCloseDecision,
    settled: Rc<Cell<bool>>,
    surface_alive: Rc<Cell<bool>>,
}

// Root drops its builder on programmatic removal, even when another dialog is
// installed immediately. has_active_dialog alone cannot identify our surface.
struct SessionDialogSurface(Rc<Cell<bool>>);

impl Drop for SessionDialogSurface {
    fn drop(&mut self) {
        self.0.set(false);
    }
}

fn notice_bar(tokens: MaterialTokens) -> Div {
    div()
        .h_flex()
        .justify_between()
        .gap(theme::spacing::MD)
        .px(theme::spacing::LG)
        .py(theme::spacing::MD)
        .border_b_1()
        .border_color(tokens.outline_variant)
        .bg(tokens.surface_container_high)
        .text_color(tokens.on_surface)
}

impl ShellState {
    /// Records one error toast. An identical message already on the stack is
    /// left alone, so a retry loop cannot bury the window in copies.
    pub(in crate::ui) fn push_banner(&mut self, message: String) {
        self.push_notice(NoticeKind::Error, message);
    }

    pub(in crate::ui) fn push_notice(&mut self, kind: NoticeKind, message: String) {
        if message.trim().is_empty() {
            return;
        }
        if self
            .notices
            .iter()
            .any(|notice| notice.kind == kind && notice.message == message)
        {
            return;
        }
        self.notice_seq = self.notice_seq.wrapping_add(1);
        let id = self.notice_seq;
        self.notices.push(ShellNotice { id, kind, message });
    }

    /// Drops every toast. Stands in for the old `banner = None` clears.
    pub(in crate::ui) fn clear_banner(&mut self) {
        self.notices.clear();
    }

    pub(in crate::ui) fn dismiss_notice(&mut self, id: u64) {
        self.notices.retain(|notice| notice.id != id);
    }

    /// Newest error message, for tests that still read the shell's last error.
    #[cfg(test)]
    pub(in crate::ui) fn latest_banner(&self) -> Option<&str> {
        self.notices
            .iter()
            .rev()
            .find(|notice| notice.kind == NoticeKind::Error)
            .map(|notice| notice.message.as_str())
    }
}

impl AppView {
    /// Turns a settings persistence failure into a toast, translated where the
    /// locale is still known.
    pub(in crate::ui) fn show_settings_save_error(&mut self, error: String) {
        let message = self.locale.i18n.tr(
            MessageId::SettingsSaveFailed,
            &[("reason", UiValue::Text(error))],
        );
        self.shell.push_banner(message);
    }

    /// Floating stack of shell notices in the window's bottom-right corner.
    ///
    /// The stack is the last child of the app root, so it paints over every
    /// pane; a panel's own `overflow_hidden` cannot clip it. Errors stack
    /// oldest first with the newest nearest the corner.
    pub(in crate::ui) fn render_toasts(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        if self.shell.notices.is_empty() {
            return None;
        }
        let tokens = MaterialTokens::current(cx);
        let children: Vec<AnyElement> = self
            .shell
            .notices
            .iter()
            .map(|notice| self.render_toast(notice, tokens, cx))
            .collect();
        Some(
            div()
                .id("shell-toasts")
                .test_support()
                .absolute()
                .bottom(theme::spacing::LG)
                .right(theme::spacing::LG)
                .v_flex()
                .gap(theme::spacing::SM)
                .w(px(380.))
                .max_w(relative(0.92))
                .children(children)
                .into_any_element(),
        )
    }

    fn render_toast(
        &self,
        notice: &ShellNotice,
        tokens: MaterialTokens,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let (accent, icon) = match notice.kind {
            NoticeKind::Error => (tokens.error, IconName::CircleX),
        };
        let id = notice.id;
        let dismiss =
            crate::i18n::I18n::new(self.locale.resolved_locale()).tr(MessageId::NoticeDismiss, &[]);
        div()
            .id(("shell-toast", id as usize))
            .test_support()
            .h_flex()
            .items_start()
            .gap(theme::spacing::SM)
            .p(theme::spacing::MD)
            .rounded(theme::shape::PANEL)
            .border_1()
            .border_color(tokens.outline_variant)
            .bg(tokens.surface_container_high)
            .text_color(tokens.on_surface)
            .shadow_lg()
            .child(
                div()
                    .flex_shrink_0()
                    .mt(px(1.))
                    .text_color(accent)
                    .child(icon),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .text_size(theme::typography::BODY_SMALL.size)
                    .line_height(theme::typography::BODY_SMALL.line_height)
                    .child(notice.message.clone()),
            )
            .child(
                icon_action(("shell-toast-close", id as usize), IconName::Close, dismiss).on_click(
                    cx.listener(move |view, _, _, cx| {
                        view.shell.dismiss_notice(id);
                        cx.notify();
                    }),
                ),
            )
            .into_any_element()
    }

    /// True while a confirmed project removal waits on the outgoing workspace.
    fn workspace_switch_decision_pending(&self) -> bool {
        self.workspace.pending_project_removal.is_some()
            && self
                .workspace
                .workspace_switch_state
                .as_ref()
                .is_some_and(|state| {
                    !self.workspace_switch_committing()
                        && !state.capture_started
                        && state.decision.is_none()
                })
    }

    pub(in crate::ui) fn render_background_notice(&self, cx: &mut Context<Self>) -> Option<Div> {
        let tokens = MaterialTokens::current(cx);
        // Background extension dialogs remain a shell notice (not an error
        // banner); terminal background activity becomes the resource's unread
        // catalog badge. Both are projections of the owner resource, not a
        // second mutable notification store.
        let notice = self.session_ui.sessions.as_ref().and_then(|controller| {
            let controller = controller.borrow();
            self.session_ui.catalog.active_order.iter().find_map(|id| {
                if self.session_ui.catalog.selected.as_ref() == Some(id) {
                    return None;
                }
                let resource = controller.resource(id)?;
                resource.read_with(cx, |resource, _| {
                    resource
                        .conversation()
                        .pending_extension_request
                        .as_ref()
                        .map(|request| {
                            (
                                id.clone(),
                                request.title.clone().unwrap_or_else(|| {
                                    let mut i18n =
                                        crate::i18n::I18n::new(self.locale.resolved_locale());
                                    i18n.tr(MessageId::NoticePiNeedsInput, &[])
                                }),
                            )
                        })
                })
            })
        });
        notice.map(|(session_id, title)| {
            notice_bar(tokens)
                .child(
                    div()
                        .h_flex()
                        .min_w_0()
                        .gap(theme::spacing::SM)
                        .text_color(tokens.warning)
                        .child(IconName::TriangleAlert)
                        .child(
                            div()
                                .v_flex()
                                .min_w_0()
                                .gap(theme::spacing::XS)
                                .text_size(theme::typography::BODY_SMALL.size)
                                .line_height(theme::typography::BODY_SMALL.line_height)
                                .child(div().font_semibold().text_color(tokens.on_surface).child({
                                    let mut i18n =
                                        crate::i18n::I18n::new(self.locale.resolved_locale());
                                    i18n.tr(MessageId::NoticeInputNeeded, &[])
                                }))
                                .child(div().text_color(tokens.on_surface_variant).child({
                                    let mut i18n =
                                        crate::i18n::I18n::new(self.locale.resolved_locale());
                                    i18n.tr(
                                        MessageId::NoticeBackgroundSessionNeedsInput,
                                        &[("title", UiValue::Text(title))],
                                    )
                                })),
                        ),
                )
                .child(
                    crate::ui::components::controls::compact_outline("open-background-request")
                        .label({
                            let mut i18n = crate::i18n::I18n::new(self.locale.resolved_locale());
                            i18n.tr(MessageId::NoticeOpen, &[])
                        })
                        .on_click(cx.listener(move |view, _, window, cx| {
                            view.select_session(session_id.clone(), window, cx);
                        })),
                )
        })
    }

    fn session_close_decision(&self, cx: &Context<Self>) -> Option<SessionCloseDecision> {
        if let Some(key) = self.removal_failure(cx) {
            return Some(SessionCloseDecision::RemovalFailure(key));
        }
        if let Some(key) = self.removal_decision() {
            return Some(SessionCloseDecision::Removal(key));
        }
        let id = self
            .workspace
            .workspace_switch_state
            .as_ref()
            .and_then(|state| state.decision.clone())
            .or_else(|| match &self.shutdown.session_shutdown {
                SessionShutdown::Stopping {
                    decision: Some(id), ..
                } => Some(id.clone()),
                SessionShutdown::Idle | SessionShutdown::Stopping { decision: None, .. } => {
                    self.shutdown.product_close_decision.clone()
                }
            });
        let Some(id) = id else {
            return self.workspace_switch_decision_pending().then(|| {
                SessionCloseDecision::SwitchWait(
                    self.workspace
                        .workspace_switch_state
                        .as_ref()
                        .unwrap()
                        .token,
                )
            });
        };
        let workspace = self
            .shutdown
            .session_owners
            .get(&id)
            .cloned()
            .or_else(|| self.selected_workspace_key());
        let controller = workspace
            .as_ref()
            .and_then(|key| self.workspace_controller(key))
            .or_else(|| self.session_ui.sessions.clone())?;
        let resource = controller.borrow().resource(&id)?.clone();
        let phase = resource.read_with(cx, |resource, _| resource.close_phase());
        let intent = controller.borrow().backend_close_key(&id);
        Some(SessionCloseDecision::Session {
            id,
            workspace,
            controller: Rc::as_ptr(&controller) as usize,
            resource: resource.entity_id(),
            phase,
            intent,
            switch: self
                .workspace
                .workspace_switch_state
                .as_ref()
                .map(|state| state.token),
            native: match &self.shutdown.session_shutdown {
                SessionShutdown::Stopping { deadline, .. } => Some(*deadline),
                SessionShutdown::Idle => None,
            },
        })
    }

    fn apply_session_close_decision(
        &mut self,
        key: &SessionCloseDecision,
        confirm: bool,
        prepared: Option<&CloseDecisionStatus>,
        window: &mut gpui_kit::Window,
        cx: &mut Context<Self>,
    ) -> bool {
        // Never resolve a callback through a newly selected workspace/controller
        // or a replacement incarnation of the same session ID.
        match key {
            SessionCloseDecision::Removal(key) => self.decide_workspace_removal(key, confirm, cx),
            SessionCloseDecision::RemovalFailure(key) => {
                self.decide_removal_failure(key, confirm, cx)
            }
            SessionCloseDecision::SwitchWait(token) => {
                if !self
                    .workspace
                    .workspace_switch_state
                    .as_ref()
                    .is_some_and(|state| state.token == *token)
                    || !self.workspace_switch_decision_pending()
                {
                    return false;
                }
                if confirm {
                    if self.file_ui.workspace_switch_close_requested {
                        self.continue_workspace_switch(window, cx);
                    } else {
                        self.confirm_workspace_switch(window, cx);
                    }
                } else {
                    self.cancel_workspace_switch(window, cx);
                }
                self.session_close_decision(cx).as_ref() != Some(key)
            }
            SessionCloseDecision::Session {
                id,
                workspace: Some(workspace),
                intent: Some(intent),
                controller: captured,
                resource: captured_resource,
                native,
                ..
            } => {
                let Some(controller) = self.workspace_controller(workspace) else {
                    return false;
                };
                if Rc::as_ptr(&controller) as usize != *captured
                    || controller.borrow().backend_close_key(id).as_ref() != Some(intent)
                    || !controller
                        .borrow()
                        .resource(id)
                        .is_some_and(|resource| resource.entity_id() == *captured_resource)
                    || (native.is_some()
                        && (self.shutdown.session_owners.get(id) != Some(workspace)
                            || !matches!(&self.shutdown.session_shutdown,
                            SessionShutdown::Stopping { decision: Some(current), .. } if current == id)))
                {
                    return false;
                }
                if confirm {
                    if native.is_some() {
                        match self.hold_native_owner_admission(cx) {
                            Ok(None) => {
                                self.defer_native_close(workspace, id, intent, prepared);
                                cx.notify();
                                return false;
                            }
                            Err(reason) => {
                                self.shell.push_banner(reason);
                                cx.notify();
                                return false;
                            }
                            Ok(Some(_)) => {}
                        }
                    }
                    let outcome = match prepared {
                        Some(CloseDecisionStatus::Prepared { token, lease }) => {
                            controller.borrow_mut().commit_prepared_close(
                                intent,
                                token,
                                lease,
                                std::time::Instant::now(),
                                cx,
                            )
                        }
                        Some(CloseDecisionStatus::Refused(_)) => controller
                            .borrow_mut()
                            .commit_close_intent(intent, std::time::Instant::now(), cx),
                        _ => return false,
                    };
                    if let Err(error) = outcome
                        && error != crate::ui::sessions::controller::CommandFeedback::Busy
                    {
                        self.shell.push_banner(format!(
                            "Could not close session in {}: {error:?}",
                            workspace.workspace
                        ));
                    }
                    cx.notify();
                    false // original backend admission, not the queued choice, dismisses Root
                } else {
                    if matches!(
                        controller.borrow().backend_close_status(intent),
                        Some(
                            CloseDecisionStatus::Submitting
                                | CloseDecisionStatus::Admitted
                                | CloseDecisionStatus::Unknown(_)
                        )
                    ) {
                        return false;
                    }
                    self.decide_scoped_session_close(workspace, id, intent, false, window, cx)
                }
            }
            SessionCloseDecision::Session { id, .. } => {
                if self.session_close_decision(cx).as_ref() != Some(key) {
                    return false;
                }
                self.decide_session_close(id, confirm, window, cx);
                // Refused admission leaves the exact decision unchanged.
                self.session_close_decision(cx).as_ref() != Some(key)
            }
        }
    }

    fn captured_close_status(&self, key: &SessionCloseDecision) -> Option<CloseDecisionStatus> {
        let SessionCloseDecision::Session {
            workspace: Some(workspace),
            controller: captured,
            intent: Some(intent),
            ..
        } = key
        else {
            return None;
        };
        let controller = self.workspace_controller(workspace)?;
        if Rc::as_ptr(&controller) as usize != *captured {
            return None;
        }
        controller.borrow().backend_close_status(intent)
    }

    pub(in crate::ui) fn sync_session_close_dialog(
        &mut self,
        window: &mut gpui_kit::Window,
        cx: &mut Context<Self>,
    ) {
        if window
            .root::<gpui_kit::component::Root>()
            .flatten()
            .is_none()
        {
            return;
        }
        if let Some(dialog) = self.shutdown.session_close_dialog.as_ref() {
            if matches!(
                self.captured_close_status(&dialog.key),
                Some(CloseDecisionStatus::Admitted)
            ) {
                dialog.settled.set(true);
                if let SessionCloseDecision::Session { id, .. } = &dialog.key
                    && self.shutdown.product_close_decision.as_ref() == Some(id)
                {
                    self.shutdown.product_close_decision = None;
                }
                if dialog.surface_alive.get() && window.has_active_dialog(cx) {
                    window.close_dialog(cx);
                }
                self.shutdown.session_close_dialog = None;
                self.advance_session_shutdown(window, cx);
                cx.notify();
                return;
            }
            if dialog.surface_alive.get() && window.has_active_dialog(cx) {
                return;
            }
            if dialog.settled.get() && self.session_close_decision(cx).as_ref() == Some(&dialog.key)
            {
                return; // cancellation is still draining its original preparation
            }
            let dialog = self
                .shutdown
                .session_close_dialog
                .take()
                .expect("captured decision");
            if !dialog.settled.replace(true) {
                // Programmatic Root dismissal bypasses all callbacks. Clean only
                // the captured, unapproved preparation before opening another.
                self.apply_session_close_decision(&dialog.key, false, None, window, cx);
                self.shutdown.session_close_dialog = Some(dialog);
                return;
            }
        }
        if window.has_active_dialog(cx) {
            return;
        }
        let Some(key) = self.session_close_decision(cx) else {
            return;
        };
        let id = match &key {
            SessionCloseDecision::Removal(key) => Some(&key.session),
            SessionCloseDecision::Session { id, .. } => Some(id),
            SessionCloseDecision::SwitchWait(_) => None,
            SessionCloseDecision::RemovalFailure(_) => None,
        };
        let name = id
            .and_then(|id| {
                self.summary_for(id, cx).map(|summary| {
                    summary
                        .display_name_or(
                            &crate::i18n::I18n::new(self.locale.resolved_locale())
                                .tr(MessageId::AppNewSessionName, &[]),
                        )
                        .to_owned()
                })
            })
            .unwrap_or_else(|| id.map_or_else(String::new, |id| id.0.clone()));
        let workspace = match &key {
            SessionCloseDecision::Removal(key) => Some(&key.workspace),
            SessionCloseDecision::Session { workspace, .. } => workspace.as_ref(),
            SessionCloseDecision::SwitchWait(_) => None,
            SessionCloseDecision::RemovalFailure(_) => None,
        };
        let name = workspace.map_or(name.clone(), |key| {
            let workspace = self
                .saved
                .metadata
                .workspaces
                .get(&key.workspace)
                .map_or_else(
                    || key.workspace.to_string(),
                    |workspace| workspace.name.clone(),
                );
            format!("{workspace} / {name}")
        });
        let waiting = matches!(
            key,
            SessionCloseDecision::SwitchWait(_) | SessionCloseDecision::RemovalFailure(_)
        );
        let description = if let SessionCloseDecision::RemovalFailure(key) = &key {
            let target = match &key.target {
                crate::ui::workspace::teardown::RemovalTarget::Project(id) => self
                    .saved
                    .metadata
                    .projects
                    .get(id)
                    .map(|project| project.display_name.clone())
                    .unwrap_or_else(|| id.to_string()),
                crate::ui::workspace::teardown::RemovalTarget::Workspace(id) => self
                    .saved
                    .metadata
                    .workspaces
                    .get(id)
                    .map(|workspace| workspace.name.clone())
                    .unwrap_or_else(|| id.to_string()),
            };
            format!(
                "{target}: {}",
                self.removal_failure_reason(key).unwrap_or_default()
            )
        } else if waiting {
            self.locale.i18n.tr(MessageId::WorkspaceWaitForClose, &[])
        } else {
            self.locale.i18n.tr(
                MessageId::NoticeStopActiveWorkAndClose,
                &[("name", UiValue::Text(name))],
            )
        };
        let ok = self.locale.i18n.tr(
            if waiting {
                MessageId::NavigatorRetry
            } else {
                MessageId::NoticeStopAndClose
            },
            &[],
        );
        let cancel = self.locale.i18n.tr(MessageId::NoticeCancel, &[]);
        let settled = Rc::new(Cell::new(false));
        let surface_alive = Rc::new(Cell::new(true));
        let surface = SessionDialogSurface(surface_alive.clone());
        self.shutdown.session_close_dialog = Some(SessionCloseDialog {
            key: key.clone(),
            settled: settled.clone(),
            surface_alive,
        });
        let weak = cx.weak_entity();
        window.open_alert_dialog(cx, move |dialog, _, cx| {
            let _surface = &surface;
            let status = weak
                .upgrade()
                .and_then(|view| view.read(cx).captured_close_status(&key));
            let status_text = match &status {
                Some(CloseDecisionStatus::Preparing | CloseDecisionStatus::Submitting) => {
                    weak.upgrade().map(|view| {
                        crate::i18n::I18n::new(view.read(cx).locale.resolved_locale())
                            .tr(MessageId::WorkspaceLoading, &[])
                    })
                }
                Some(CloseDecisionStatus::Refused(error) | CloseDecisionStatus::Unknown(error)) => {
                    Some(error.to_string())
                }
                _ => {
                    if let SessionCloseDecision::RemovalFailure(key) = &key {
                        weak.upgrade()
                            .and_then(|view| view.read(cx).removal_failure_reason(key))
                    } else {
                        None
                    }
                }
            };
            let ok_key = key.clone();
            let ok_weak = weak.clone();
            let ok_settled = settled.clone();
            let cancel_key = key.clone();
            let cancel_weak = weak.clone();
            let cancel_settled = settled.clone();
            let close_key = key.clone();
            let close_weak = weak.clone();
            let close_settled = settled.clone();
            dialog
                .confirm()
                .description(description.clone())
                .child(status_text.unwrap_or_default())
                .button_props(
                    DialogButtonProps::default()
                        .ok_text(ok.clone())
                        .cancel_text(cancel.clone())
                        .show_cancel(true),
                )
                .on_ok(move |_, window, cx| {
                    if ok_settled.get() {
                        return false;
                    }
                    let admitted = ok_weak
                        .update(cx, |view, cx| {
                            view.apply_session_close_decision(
                                &ok_key,
                                true,
                                status.as_ref(),
                                window,
                                cx,
                            )
                        })
                        .unwrap_or(false);
                    if admitted {
                        ok_settled.set(true);
                    }
                    admitted
                })
                .on_cancel(move |_, window, cx| {
                    if cancel_settled.get() {
                        return true;
                    }
                    let cancelled = cancel_weak
                        .update(cx, |view, cx| {
                            let stale = view.captured_close_status(&cancel_key).is_none()
                                && view.session_close_decision(cx).as_ref() != Some(&cancel_key);
                            stale
                                || view.apply_session_close_decision(
                                    &cancel_key,
                                    false,
                                    None,
                                    window,
                                    cx,
                                )
                        })
                        .unwrap_or(true);
                    if cancelled {
                        cancel_settled.set(true);
                    }
                    cancelled
                })
                .on_close(move |_, window, cx| {
                    // on_close follows accepted OK too; admitted stop ownership
                    // stays with the controller/teardown operation.
                    if !close_settled.replace(true) {
                        let _ = close_weak.update(cx, |view, cx| {
                            view.apply_session_close_decision(&close_key, false, None, window, cx)
                        });
                    }
                })
        });
    }
}
