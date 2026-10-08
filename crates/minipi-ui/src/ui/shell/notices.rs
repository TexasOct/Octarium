use crate::i18n::message::{MessageId, UiValue};
use crate::ui::app::AppView;
use crate::ui::shell::close::SessionShutdown;

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::{IconName, StyledExt as _};
use gpui_kit::prelude::FluentBuilder as _;

use gpui_kit::{Context, Div, ParentElement as _, Styled as _, div};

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

impl AppView {
    pub(in crate::ui) fn render_error_banner(&self, cx: &mut Context<Self>) -> Option<Div> {
        let tokens = MaterialTokens::current(cx);
        let saved_error = self.locale.save_error.clone().map(|error| {
            let mut i18n = crate::i18n::I18n::new(self.locale.resolved_locale());
            i18n.tr(
                MessageId::SettingsSaveFailed,
                &[("reason", UiValue::Text(error))],
            )
        });
        let is_settings_error = saved_error.is_some();
        saved_error
            .or_else(|| self.shell.banner.clone())
            .map(|message| {
                notice_bar(tokens)
                    .child(
                        div()
                            .h_flex()
                            .min_w_0()
                            .gap(theme::spacing::SM)
                            .text_color(tokens.error)
                            .child(IconName::CircleX)
                            .child(
                                div()
                                    .v_flex()
                                    .min_w_0()
                                    .gap(theme::spacing::XS)
                                    .text_size(theme::typography::BODY_SMALL.size)
                                    .line_height(theme::typography::BODY_SMALL.line_height)
                                    .when(!is_settings_error, |details| {
                                        details.child(
                                            div()
                                                .font_semibold()
                                                .text_color(tokens.on_surface)
                                                .child({
                                                    let mut i18n = crate::i18n::I18n::new(
                                                        self.locale.resolved_locale(),
                                                    );
                                                    i18n.tr(MessageId::NoticeMetadataRecovered, &[])
                                                }),
                                        )
                                    })
                                    .child(
                                        div().text_color(tokens.on_surface_variant).child(message),
                                    ),
                            ),
                    )
                    .when(
                        self.workspace.pending_project_removal.is_some()
                            && self.workspace.workspace_switch_state.as_ref().is_some_and(
                                |state| {
                                    !self.workspace_switch_committing()
                                        && !state.capture_started
                                        && state.decision.is_none()
                                },
                            ),
                        |banner| {
                            let mut i18n = crate::i18n::I18n::new(self.locale.resolved_locale());
                            banner
                                .child(
                                    crate::ui::components::controls::compact_outline(
                                        "retry-project-removal",
                                    )
                                    .label(i18n.tr(MessageId::NavigatorRetry, &[]))
                                    .on_click(cx.listener(
                                        |view, _, window, cx| {
                                            if view.file_ui.workspace_switch_close_requested {
                                                view.continue_workspace_switch(window, cx);
                                            } else {
                                                view.confirm_workspace_switch(window, cx);
                                            }
                                        },
                                    )),
                                )
                                .child(
                                    crate::ui::components::controls::compact_outline(
                                        "cancel-project-removal",
                                    )
                                    .label(i18n.tr(MessageId::NavigatorCancel, &[]))
                                    .on_click(cx.listener(
                                        |view, _, window, cx| {
                                            view.cancel_workspace_switch(window, cx);
                                        },
                                    )),
                                )
                        },
                    )
                    .when(self.workspace.pending_project_removal.is_none(), |banner| {
                        banner.child(
                            crate::ui::components::controls::compact_outline("dismiss-banner")
                                .label({
                                    let mut i18n =
                                        crate::i18n::I18n::new(self.locale.resolved_locale());
                                    i18n.tr(MessageId::NoticeDismiss, &[])
                                })
                                .on_click(cx.listener(|view, _, _, cx| {
                                    view.shell.banner = None;
                                    view.locale.save_error = None;
                                    cx.notify();
                                })),
                        )
                    })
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
