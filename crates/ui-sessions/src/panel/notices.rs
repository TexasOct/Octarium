//! Session-scoped feedback banners that expire without changing drafts or focus.
use std::time::Duration;

use gpui_kit::{
    AnyElement, Context, InteractiveElement as _, IntoElement, ParentElement as _,
    StatefulInteractiveElement as _, Styled as _, TestSupportExt as _, div,
};

use super::SessionPanel;
use crate::{
    i18n::message::{MessageId, UiText},
    theme::{self, MaterialTokens},
};

const SESSION_NOTICE_DURATION: Duration = Duration::from_secs(5);

/// Severity of a session-scoped notice shown above the conversation.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum NoticeLevel {
    Warning,
    Error,
}

/// One session-scoped notice: a refused command, a refused extension reply, or
/// a crashed runtime. Kept on the panel so it never leaks into another tab.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct SessionNotice {
    level: NoticeLevel,
    message: UiText,
}

impl SessionNotice {
    pub(in crate::panel) fn warning(message: UiText) -> Self {
        Self {
            level: NoticeLevel::Warning,
            message,
        }
    }

    pub(in crate::panel) fn error(message: UiText) -> Self {
        Self {
            level: NoticeLevel::Error,
            message,
        }
    }
}

impl SessionPanel {
    pub(in crate::panel) fn set_notice(
        &mut self,
        notice: Option<SessionNotice>,
        cx: &mut Context<Self>,
    ) {
        self.notice_dismissal = None;
        self.notice = notice;
        if self.notice.is_some() {
            let timer = cx.background_executor().timer(SESSION_NOTICE_DURATION);
            self.notice_dismissal = Some(cx.spawn(async move |panel, cx| {
                timer.await;
                let _ = panel.update(cx, |panel, cx| {
                    panel.notice = None;
                    panel.notice_dismissal = None;
                    cx.notify();
                });
            }));
        }
        cx.notify();
    }

    /// Admission failures belong to the retained pane, independently of the
    /// Backend conversation and its transcript provenance.
    pub fn show_command_failure(&mut self, detail: String, cx: &mut Context<Self>) {
        self.set_notice(Some(SessionNotice::error(UiText::verbatim(detail))), cx);
    }

    #[cfg(test)]
    pub(crate) fn command_notice_text(&self) -> Option<String> {
        self.notice
            .as_ref()
            .map(|notice| self.locale.render(&notice.message).to_string())
    }

    pub(in crate::panel) fn request_stop(&mut self, cx: &mut Context<Self>) {
        if let Some(sink) = self.stop_sink.clone() {
            sink(&self.session_id, cx);
            self.set_notice(None, cx);
        } else {
            self.set_notice(
                Some(SessionNotice::warning(UiText::message(
                    MessageId::SessionStopDisconnected,
                ))),
                cx,
            );
        }
    }

    pub(super) fn render_notice(&self, tokens: &MaterialTokens) -> Option<AnyElement> {
        let notice = self.notice.clone()?;
        let (foreground, background) = match notice.level {
            NoticeLevel::Warning => (tokens.warning, tokens.warning_container),
            NoticeLevel::Error => (tokens.error, tokens.error_container),
        };
        Some(
            div()
                .id("session-notice")
                .role(gpui_kit::Role::Status)
                .test_support()
                .aria_label(self.locale.render(&notice.message))
                .flex_shrink_0()
                .px(theme::spacing::MD)
                .py(theme::spacing::XS)
                .bg(background)
                .text_color(foreground)
                .text_size(theme::typography::LABEL_SMALL.size)
                .line_height(theme::typography::LABEL_SMALL.line_height)
                .child(self.locale.render(&notice.message))
                .into_any_element(),
        )
    }
}
