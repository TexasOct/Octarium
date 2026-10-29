//! The retained resource owns elapsed time. This tiny view only refreshes the
//! live label; ticking never rebuilds or reformats the transcript.
use std::time::{Duration, Instant};

use gpui_kit::{
    Context, InteractiveElement as _, IntoElement, ParentElement as _, Render,
    StatefulInteractiveElement as _, Styled as _, Task, TestSupportExt as _, Window, div,
};

use super::{MaterialTokens, layout, locale::SessionLocale, rows};
use crate::{
    i18n::message::{MessageId, UiValue},
    theme,
};

/// Formats elapsed time in the largest unit that keeps the value factual:
/// milliseconds below one second, tenths of a second up to one minute, then
/// whole minutes and hours. Reference data reports `durationMs`, so a fast tool
/// keeps its millisecond value instead of reading as a flat `0s`.
pub fn duration_text(elapsed: Duration) -> String {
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
    } else if seconds >= 1 {
        // Tenths are for durations under a minute; a minute and up reads whole.
        format!("{seconds}.{}s", elapsed.subsec_millis() / 100)
    } else {
        format!("{}ms", elapsed.as_millis())
    }
}

pub(crate) fn completed_row(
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

#[non_exhaustive]
pub struct WorkTimer {
    pub(crate) started: Option<Instant>,
    locale: SessionLocale,
    visible: bool,
    ticker: Option<Task<()>>,
    #[cfg(any(test, feature = "test-support"))]
    pub(crate) ticks: usize,
}

impl WorkTimer {
    pub fn new(locale: SessionLocale) -> Self {
        Self {
            started: None,
            locale,
            visible: false,
            ticker: None,
            #[cfg(any(test, feature = "test-support"))]
            ticks: 0,
        }
    }

    pub fn sync(&mut self, started: Option<Instant>, visible: bool, cx: &mut Context<Self>) {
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
                            #[cfg(any(test, feature = "test-support"))]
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

impl WorkTimer {
    pub fn is_started(&self) -> bool {
        self.started.is_some()
    }
    #[cfg(any(test, feature = "test-support"))]
    pub fn ticks(&self) -> usize {
        self.ticks
    }
}
