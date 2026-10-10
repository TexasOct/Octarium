use crate::i18n::message::{MessageId, UiValue};
use crate::ui::app::AppView;
use crate::ui::shell::close::SessionShutdown;
use crate::ui::shell::layout::{NoticeKind, ShellNotice, ShellState};

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::{IconName, StyledExt as _};

use gpui_kit::{
    AnyElement, Context, Div, InteractiveElement as _, IntoElement as _, ParentElement as _,
    Styled as _, TestSupportExt as _, div, px, relative,
};

use crate::theme::{self, MaterialTokens};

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
    /// oldest first with the newest nearest the corner, and an outstanding
    /// project-removal decision rides at the bottom where it stays visible.
    pub(in crate::ui) fn render_toasts(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let decision = self.workspace_switch_decision_pending();
        if self.shell.notices.is_empty() && !decision {
            return None;
        }
        let tokens = MaterialTokens::current(cx);
        let mut children: Vec<AnyElement> = self
            .shell
            .notices
            .iter()
            .map(|notice| self.render_toast(notice, tokens, cx))
            .collect();
        if decision {
            children.push(self.render_workspace_switch_decision(tokens, cx));
        }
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
                Button::new(("shell-toast-close", id as usize))
                    .ghost()
                    .compact()
                    .icon(IconName::Close)
                    .accessibility_label(dismiss)
                    .on_click(cx.listener(move |view, _, _, cx| {
                        view.shell.dismiss_notice(id);
                        cx.notify();
                    })),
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

    /// Retry/Cancel card for a waiting project removal. It is a decision, not
    /// an error, but it shares the toast stack so it cannot be scrolled away.
    fn render_workspace_switch_decision(
        &self,
        tokens: MaterialTokens,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let mut i18n = crate::i18n::I18n::new(self.locale.resolved_locale());
        let message = i18n.tr(MessageId::WorkspaceWaitForClose, &[]);
        let retry = i18n.tr(MessageId::NavigatorRetry, &[]);
        let cancel = i18n.tr(MessageId::NavigatorCancel, &[]);
        div()
            .id("shell-switch-decision")
            .test_support()
            .v_flex()
            .gap(theme::spacing::SM)
            .p(theme::spacing::MD)
            .rounded(theme::shape::PANEL)
            .border_1()
            .border_color(tokens.outline_variant)
            .bg(tokens.warning_container)
            .text_color(tokens.on_surface)
            .shadow_lg()
            .child(
                div()
                    .h_flex()
                    .items_start()
                    .gap(theme::spacing::SM)
                    .child(
                        div()
                            .flex_shrink_0()
                            .mt(px(1.))
                            .text_color(tokens.warning)
                            .child(IconName::TriangleAlert),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .text_size(theme::typography::BODY_SMALL.size)
                            .line_height(theme::typography::BODY_SMALL.line_height)
                            .child(message),
                    ),
            )
            .child(
                div()
                    .h_flex()
                    .justify_end()
                    .gap(theme::spacing::SM)
                    .child(
                        crate::ui::components::controls::compact_outline("retry-project-removal")
                            .label(retry)
                            .on_click(cx.listener(|view, _, window, cx| {
                                if view.file_ui.workspace_switch_close_requested {
                                    view.continue_workspace_switch(window, cx);
                                } else {
                                    view.confirm_workspace_switch(window, cx);
                                }
                            })),
                    )
                    .child(
                        crate::ui::components::controls::compact_outline("cancel-project-removal")
                            .label(cancel)
                            .on_click(cx.listener(|view, _, window, cx| {
                                view.cancel_workspace_switch(window, cx);
                            })),
                    ),
            )
            .into_any_element()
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

    pub(in crate::ui) fn render_session_close_decision(
        &self,
        cx: &mut Context<Self>,
    ) -> Option<Div> {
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
            })?;
        let tokens = MaterialTokens::current(cx);
        let name = self
            .summary_for(&id, cx)
            .map(|summary| {
                summary
                    .display_name_or(
                        &crate::i18n::I18n::new(self.locale.resolved_locale())
                            .tr(MessageId::AppNewSessionName, &[]),
                    )
                    .to_owned()
            })
            .unwrap_or_else(|| id.0.clone());
        let confirm_id = id.clone();
        Some(
            div()
                .h_flex()
                .items_center()
                .justify_between()
                .gap(theme::spacing::SM)
                .p(theme::spacing::MD)
                .bg(tokens.warning_container)
                .text_color(tokens.on_surface)
                .child({
                    let mut i18n = crate::i18n::I18n::new(self.locale.resolved_locale());
                    i18n.tr(
                        MessageId::NoticeStopActiveWorkAndClose,
                        &[("name", UiValue::Text(name))],
                    )
                })
                .child(
                    Button::new("session-stop-and-close")
                        .danger()
                        .compact()
                        .label({
                            let mut i18n = crate::i18n::I18n::new(self.locale.resolved_locale());
                            i18n.tr(MessageId::NoticeStopAndClose, &[])
                        })
                        .on_click(cx.listener(move |view, _, window, cx| {
                            view.decide_session_close(&confirm_id, true, window, cx);
                        })),
                )
                .child(
                    Button::new("session-close-cancel")
                        .outline()
                        .compact()
                        .label({
                            let mut i18n = crate::i18n::I18n::new(self.locale.resolved_locale());
                            i18n.tr(MessageId::NoticeCancel, &[])
                        })
                        .on_click(cx.listener(move |view, _, window, cx| {
                            view.decide_session_close(&id, false, window, cx);
                        })),
                ),
        )
    }
}
