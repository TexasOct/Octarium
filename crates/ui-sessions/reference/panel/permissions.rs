//! Explicit permission replies stay separate from editor submission. No default
//! Enter action can approve a tool, and only an exact live lease can answer it.
use gpui_kit::{
    InteractiveElement as _, IntoElement as _, ParentElement as _, StatefulInteractiveElement as _,
    Styled as _, TestSupportExt as _,
    component::{Disableable as _, StyledExt as _},
};
use octarium_api::{
    commands::{Command, CommandResult},
    identity::RuntimeLease,
};
use octarium_domain::session::permission::{PermissionDecision, PermissionOptionKind};

use super::{AnyElement, Context, MaterialTokens, SessionPanel, div, theme};
use crate::{
    i18n::message::{MessageId, UiValue},
    resource::ClosePhase,
};

impl SessionPanel {
    fn observed_permission_lease(&self, cx: &Context<Self>) -> Option<RuntimeLease> {
        let (backend, session) = self.completion_backend.as_ref()?;
        let lease = self.resource.read(cx).typed_observation()?.lease.as_ref()?;
        (lease.service == backend.identity() && &lease.session == session).then(|| lease.clone())
    }
    fn permission_lease(&self, cx: &Context<Self>) -> Option<RuntimeLease> {
        let resource = self.resource.read(cx);
        if resource.is_read_only_history()
            || resource.transition_prepared()
            || !matches!(resource.close_phase(), ClosePhase::Open)
        {
            return None;
        }
        self.observed_permission_lease(cx)
    }
    pub(super) fn observe_permission_timeout(&mut self, cx: &mut Context<Self>) {
        let timeout = self
            .resource
            .read(cx)
            .snapshot()
            .and_then(|snapshot| snapshot.permission_timeout.clone());
        if let Some(timeout) = timeout
            && self.permission_timeout_seen.as_ref() != Some(&timeout)
        {
            self.permission_timeout_seen = Some(timeout);
            self.set_notice(
                Some(super::notices::SessionNotice::warning(
                    crate::i18n::message::UiText::message(MessageId::SessionPermissionTimedOut),
                )),
                cx,
            );
        }
    }
    pub(crate) fn prune_permission_responses(&mut self, cx: &Context<Self>) {
        let owner = self.observed_permission_lease(cx);
        let requests = self.resource.read(cx).permissions();
        let current = |key: &(RuntimeLease, String)| {
            owner.as_ref() == Some(&key.0) && requests.iter().any(|request| request.id == key.1)
        };
        self.permission_pending.retain(current);
        self.permission_uncertain.retain(current);
    }
    pub(super) fn render_permissions(
        &self,
        tokens: &MaterialTokens,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let requests = self.resource.read(cx).permissions();
        if requests.is_empty() {
            return None;
        }
        let lease = self.permission_lease(cx);
        let owner = self.observed_permission_lease(cx);
        let mut shelf = div()
            .id("session-permissions")
            .test_support()
            .aria_label(self.text(MessageId::SessionPermissionTitle))
            .v_flex()
            .flex_shrink_0()
            .min_h_0()
            .max_h(super::layout::COMPOSER_MAX_HEIGHT)
            .overflow_y_scroll()
            .gap(theme::spacing::SM)
            .mx(theme::spacing::LG)
            .mb(theme::spacing::SM);
        for request in requests {
            let key = owner
                .as_ref()
                .map(|lease| (lease.clone(), request.id.clone()));
            let pending = key
                .as_ref()
                .is_some_and(|key| self.permission_pending.contains(key));
            let uncertain = key
                .as_ref()
                .is_some_and(|key| self.permission_uncertain.contains(key));
            let disabled = lease.is_none() || pending || uncertain;
            // Cancel is deliberately first in the tab order; no permission
            // option is primary or implicitly selected.
            let mut controls = div().h_flex().flex_wrap().gap(theme::spacing::XS);
            let id = request.id.clone();
            let captured = lease.clone();
            controls = controls.child(
                octarium_component::controls::action(format!("permission-cancel-{id}"))
                    .outline()
                    .compact()
                    .label(self.text(MessageId::SessionCancel))
                    .disabled(disabled)
                    .on_click(cx.listener(move |panel, _, _, cx| {
                        if let Some(lease) = &captured {
                            panel.decide_permission(
                                lease.clone(),
                                id.clone(),
                                PermissionDecision::Cancel,
                                cx,
                            );
                        }
                    })),
            );
            for option in &request.options {
                let message = match option.kind {
                    PermissionOptionKind::AllowOnce => MessageId::SessionPermissionAllowOnce,
                    PermissionOptionKind::AllowAlways => MessageId::SessionPermissionAllowAlways,
                    PermissionOptionKind::RejectOnce => MessageId::SessionPermissionRejectOnce,
                    PermissionOptionKind::RejectAlways => MessageId::SessionPermissionRejectAlways,
                };
                let label = self
                    .locale
                    .tr(message, &[("name", UiValue::Text(option.label.clone()))]);
                let id = request.id.clone();
                let value = option.id.clone();
                let captured = lease.clone();
                controls = controls.child(
                    octarium_component::controls::action(format!(
                        "permission-option-{}-{id}-{value}",
                        id.len()
                    ))
                    .outline()
                    .compact()
                    .label(label)
                    .disabled(disabled)
                    .on_click(cx.listener(move |panel, _, _, cx| {
                        if let Some(lease) = &captured {
                            panel.decide_permission(
                                lease.clone(),
                                id.clone(),
                                PermissionDecision::Select(value.clone()),
                                cx,
                            );
                        }
                    })),
                );
            }
            let mut card = div()
                .id(format!("session-permission-{}", request.id))
                .test_support()
                .aria_label(format!(
                    "{}: {}",
                    self.text(MessageId::SessionPermissionTitle),
                    request.title
                ))
                .v_flex()
                .flex_shrink_0()
                .min_w_0()
                .gap(theme::spacing::SM)
                .p(theme::spacing::MD)
                .rounded(theme::shape::CONTROL)
                .border_1()
                .border_color(tokens.outline_variant)
                .bg(tokens.surface_container_low)
                .child(
                    div()
                        .text_size(theme::typography::LABEL_MEDIUM.size)
                        .font_semibold()
                        .child(self.text(MessageId::SessionPermissionTitle)),
                )
                .child(
                    div()
                        .text_size(theme::typography::BODY_SMALL.size)
                        .text_color(tokens.on_surface_variant)
                        .child(request.title.clone()),
                )
                .child(
                    div()
                        .text_size(theme::typography::LABEL_SMALL.size)
                        .text_color(tokens.on_surface_variant)
                        .child(request.tool.clone()),
                )
                .child(controls);
            if uncertain {
                card =
                    card.child(div().child(self.text(MessageId::SessionPermissionUnknownOutcome)));
            } else if pending {
                card = card.child(div().child(self.text(MessageId::SessionPermissionPending)));
            }
            shelf = shelf.child(card);
        }
        Some(shelf.into_any_element())
    }
    fn decide_permission(
        &mut self,
        lease: RuntimeLease,
        request: String,
        decision: PermissionDecision,
        cx: &mut Context<Self>,
    ) {
        let resource = self.resource.read(cx);
        if self.permission_lease(cx).as_ref() != Some(&lease)
            || self.permission_pending.len() >= 16
            || self
                .permission_pending
                .contains(&(lease.clone(), request.clone()))
            || self
                .permission_uncertain
                .contains(&(lease.clone(), request.clone()))
            || !resource
                .permissions()
                .iter()
                .any(|p| p.id == request && p.accepts(&decision))
        {
            return;
        }
        let Some((backend, session)) = self.completion_backend.clone() else {
            return;
        };
        let resource_id = self.resource.entity_id();
        let handle = match backend.command(Command::DecidePermission {
            lease: lease.clone(),
            request: request.clone(),
            decision,
        }) {
            Ok(handle) => handle,
            Err(error) => {
                self.show_command_failure(error.to_string(), cx);
                return;
            }
        };
        self.permission_pending
            .push((lease.clone(), request.clone()));
        cx.notify();
        cx.spawn(async move |weak, cx| {
            let result = handle.completed().await;
            let _ = weak.update(cx, |panel, cx| {
                let current = panel.resource.entity_id() == resource_id
                    && panel.completion_backend.as_ref().is_some_and(|(backend, key)| backend.identity() == lease.service && key == &session)
                    && panel.observed_permission_lease(cx).as_ref() == Some(&lease);
                if current {
                    let key = (lease, request);
                    let still_pending = panel.resource.read(cx).permissions().iter().any(|p| p.id == key.1);
                    match result {
                        // Keep suppression until authoritative settlement, even
                        // when its observation arrives after the original Ack.
                        Ok(CommandResult::Applied { .. }) => {},
                        other => {
                            panel.permission_pending.retain(|entry| entry != &key);
                            let uncertain = !matches!(&other, Err(error) if error.code != octarium_api::ErrorCode::UnknownOutcome);
                            if uncertain && still_pending && !panel.permission_uncertain.contains(&key) {
                                panel.permission_uncertain.push(key);
                            }
                            let detail = match other {
                                Err(error) => error.to_string(),
                                _ => panel.text(MessageId::SessionPermissionUnknownOutcome),
                            };
                            panel.show_command_failure(detail, cx);
                        }
                    }
                    panel.prune_permission_responses(cx);
                }
                // The authoritative settlement observation removes the card;
                // observing this original completion never fabricates settlement.
                cx.notify();
            });
        }).detach();
    }
}
