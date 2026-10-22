//! The retained resource owns elapsed time. This tiny view only refreshes the
//! live label; ticking never rebuilds or reformats the transcript.
use super::{MaterialTokens, layout, locale::SessionLocale, rows};
use crate::{
    i18n::message::{MessageId, UiValue},
    theme,
};
use gpui_kit::{
    Context, InteractiveElement as _, IntoElement, ParentElement as _, Render,
    StatefulInteractiveElement as _, Styled as _, Task, TestSupportExt as _, Window, div,
};
use std::time::{Duration, Instant};

pub(super) fn duration_text(elapsed: Duration) -> String {
    let seconds = elapsed.as_secs();
    if seconds >= 3600 {
        format!(
            "{}h {}m {}s",
            seconds / 3600,
            seconds / 60 % 60,
            seconds % 60
        )
    } else if seconds >= 60 {
        format!("{}m {}s", seconds / 60, seconds % 60)
    } else {
        format!("{seconds}s")
    }
}

pub(super) fn completed_row(
    elapsed: Duration,
    tokens: &MaterialTokens,
    locale: &SessionLocale,
) -> impl IntoElement {
    let label = locale.tr(
        MessageId::SessionWorkedFor,
        &[("duration", UiValue::Text(duration_text(elapsed)))],
    );
    div()
        .id("session-work-duration")
        .test_support()
        .aria_label(label.clone())
        .w_full()
        .min_w_0()
        .px(layout::TEXT_INSET)
        .py(theme::spacing::XS)
        .text_size(theme::typography::BODY_SMALL.size)
        .line_height(theme::typography::BODY_SMALL.line_height)
        .text_color(tokens.on_surface_variant)
        .child(label)
}

pub(super) struct WorkTimer {
    pub(super) started: Option<Instant>,
    locale: SessionLocale,
    visible: bool,
    ticker: Option<Task<()>>,
    #[cfg(test)]
    pub(super) ticks: usize,
}

impl WorkTimer {
    pub(super) fn new(locale: SessionLocale) -> Self {
        Self {
            started: None,
            locale,
            visible: false,
            ticker: None,
            #[cfg(test)]
            ticks: 0,
        }
    }

    pub(super) fn sync(&mut self, started: Option<Instant>, visible: bool, cx: &mut Context<Self>) {
        if self.started == started && self.visible == visible {
            return;
        }
        self.started = started;
        self.visible = visible;
        self.ticker = None;
        if visible && started.is_some() {
            self.ticker = Some(cx.spawn(async move |this, cx| {
                loop {
                    cx.background_executor().timer(Duration::from_secs(1)).await;
                    if this
                        .update(cx, |timer, cx| {
                            #[cfg(test)]
                            {
                                timer.ticks += 1;
                            }
                            let _ = timer;
                            cx.notify();
                        })
                        .is_err()
                    {
                        break;
                    }
                }
            }));
        }
        cx.notify();
    }
}

impl super::SessionPanel {
    pub(super) fn sync_work_timer(&mut self, cx: &mut Context<Self>) {
        let started = self
            .resource
            .read(cx)
            .snapshot()
            .and_then(|snapshot| snapshot.conversation.work_started_at);
        self.work_timer
            .update(cx, |timer, cx| timer.sync(started, self.active, cx));
    }
}

impl Render for WorkTimer {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let elapsed = self
            .started
            .map(|started| {
                cx.background_executor()
                    .now()
                    .saturating_duration_since(started)
            })
            .unwrap_or_default();
        let label = self.locale.tr(
            MessageId::SessionWorkingFor,
            &[("duration", UiValue::Text(duration_text(elapsed)))],
        );
        rows::working_row(
            &MaterialTokens::current(cx),
            label.into(),
            "session-working-time",
        )
    }
}
