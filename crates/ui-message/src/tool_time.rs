//! Header-only clock. It holds no transcript or session resource.
use std::{cell::Cell, rc::Rc, time::Duration};

use gpui_kit::{
    Context, InteractiveElement as _, IntoElement, ParentElement as _, Render,
    StatefulInteractiveElement as _, Styled as _, Task, TestSupportExt as _, Window,
    component::ActiveTheme as _, div,
};
use octarium_domain::session::activity::ActivityTiming;

use crate::{theme::MaterialTokens, work_time::duration_text};

pub(crate) struct ToolTimer {
    timing: Option<ActivityTiming>,
    ticker: Option<Task<()>>,
    painted: Rc<Cell<bool>>,
    #[cfg(any(test, feature = "test-support"))]
    pub(crate) ticks: usize,
}

impl ToolTimer {
    pub(crate) fn new() -> Self {
        Self {
            timing: None,
            ticker: None,
            painted: Rc::default(),
            #[cfg(any(test, feature = "test-support"))]
            ticks: 0,
        }
    }

    pub(crate) fn sync(&mut self, timing: Option<ActivityTiming>, cx: &mut Context<Self>) {
        if self.timing == timing {
            return;
        }
        self.timing = timing;
        self.ticker = None;
        self.painted.set(false);
        cx.notify();
    }

    // Called only by a visible header's prepaint. Virtualized/hidden rows do not
    // renew this lease; their next wake stops without notifying any owner.
    fn note_visible(&mut self, cx: &mut Context<Self>) {
        self.painted.set(true);
        if self.ticker.is_some() || !matches!(self.timing, Some(ActivityTiming::Running { .. })) {
            return;
        }
        self.ticker = Some(cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(Duration::from_secs(1)).await;
                let keep = this
                    .update(cx, |timer, cx| {
                        if !timer.painted.replace(false) {
                            timer.ticker = None;
                            return false;
                        }
                        #[cfg(any(test, feature = "test-support"))]
                        {
                            timer.ticks += 1;
                        }
                        cx.notify();
                        true
                    })
                    .unwrap_or(false);
                if !keep {
                    break;
                }
            }
        }));
    }
}

impl Render for ToolTimer {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let elapsed = match self.timing {
            Some(ActivityTiming::Running { started_at }) => cx
                .background_executor()
                .now()
                .saturating_duration_since(started_at),
            Some(ActivityTiming::Completed { elapsed } | ActivityTiming::Reported { elapsed }) => {
                elapsed
            }
            None => return div().into_any_element(),
        };
        let weak = cx.entity().downgrade();
        div()
            .id("session-tool-elapsed")
            .test_support()
            .aria_label(duration_text(elapsed))
            .relative()
            .flex_shrink_0()
            .font_family(cx.theme().mono_font_family.clone())
            .text_color(MaterialTokens::current(cx).on_surface_variant)
            .child(duration_text(elapsed))
            .child(
                gpui_kit::canvas(
                    move |bounds, window, cx| {
                        if bounds.intersects(&window.content_mask().bounds) {
                            let _ = weak.update(cx, |timer, cx| timer.note_visible(cx));
                        }
                    },
                    |_, _, _, _| {},
                )
                .absolute()
                .size_full(),
            )
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use gpui_kit::{AppContext as _, TestAppContext};

    use super::*;

    #[gpui_kit::test]
    fn two_tool_clocks_freeze_remove_and_drop_independently(cx: &mut TestAppContext) {
        let start = cx.executor().now();
        let first = cx.new(|_| ToolTimer::new());
        let second = cx.new(|_| ToolTimer::new());
        first.update(cx, |timer, cx| {
            timer.sync(Some(ActivityTiming::Running { started_at: start }), cx);
            timer.note_visible(cx);
        });
        second.update(cx, |timer, cx| {
            timer.sync(
                Some(ActivityTiming::Running {
                    started_at: start - Duration::from_secs(9),
                }),
                cx,
            );
            timer.note_visible(cx);
        });
        cx.run_until_parked();
        cx.executor().advance_clock(Duration::from_secs(1));
        cx.run_until_parked();
        assert_eq!(first.read_with(cx, |timer, _| timer.ticks), 1);
        assert_eq!(second.read_with(cx, |timer, _| timer.ticks), 1);
        assert_ne!(
            first.read_with(cx, |timer, _| timer.timing),
            second.read_with(cx, |timer, _| timer.timing)
        );
        first.update(cx, |timer, cx| {
            timer.sync(
                Some(ActivityTiming::Completed {
                    elapsed: Duration::from_secs(1),
                }),
                cx,
            )
        });
        assert!(first.read_with(cx, |timer, _| timer.ticker.is_none()));
        second.update(cx, |timer, cx| timer.note_visible(cx));
        cx.run_until_parked();
        cx.executor().advance_clock(Duration::from_secs(1));
        cx.run_until_parked();
        assert_eq!(first.read_with(cx, |timer, _| timer.ticks), 1);
        assert_eq!(second.read_with(cx, |timer, _| timer.ticks), 2);
        // No renewed prepaint lease: at most one pending wake, then no task.
        cx.executor().advance_clock(Duration::from_secs(1));
        cx.run_until_parked();
        assert_eq!(second.read_with(cx, |timer, _| timer.ticks), 2);
        assert!(second.read_with(cx, |timer, _| timer.ticker.is_none()));
        second.update(cx, |timer, cx| timer.note_visible(cx));
        cx.run_until_parked();
        cx.executor().advance_clock(Duration::from_secs(1));
        cx.run_until_parked();
        assert_eq!(second.read_with(cx, |timer, _| timer.ticks), 3);
        second.update(cx, |timer, cx| timer.sync(None, cx));
        assert!(second.read_with(cx, |timer, _| timer.ticker.is_none()));
        let weak = second.downgrade();
        drop(second);
        cx.run_until_parked();
        cx.executor().advance_clock(Duration::from_secs(20));
        cx.run_until_parked();
        assert!(weak.upgrade().is_none());
        assert_eq!(
            first.read_with(cx, |timer, _| timer.timing),
            Some(ActivityTiming::Completed {
                elapsed: Duration::from_secs(1)
            })
        );
    }
}

#[cfg(test)]
mod visibility_tests {
    use std::cell::RefCell;

    use gpui_kit::{
        AppContext as _, TestAppContext, component::Root, px, test::TestWindowExt as _,
    };

    use super::*;

    struct Host {
        timer: Option<gpui_kit::Entity<ToolTimer>>,
        clipped: bool,
    }
    impl Render for Host {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let mut body = div().w(px(200.)).h(px(40.)).overflow_hidden();
            if let Some(timer) = &self.timer {
                body = body.child(
                    div()
                        .mt(if self.clipped { px(100.) } else { px(0.) })
                        .child(timer.clone()),
                );
            }
            body
        }
    }

    #[gpui_kit::test]
    fn actual_prepaint_lease_stops_when_hidden_or_clipped_and_resumes(cx: &mut TestAppContext) {
        octarium_test_support::app::init_sessions_app(cx);
        let timer = cx.new(|_| ToolTimer::new());
        let start = cx.executor().now();
        timer.update(cx, |timer, cx| {
            timer.sync(Some(ActivityTiming::Running { started_at: start }), cx)
        });
        let capture = Rc::new(RefCell::new(None));
        let retained = capture.clone();
        let child = timer.clone();
        let (_, cx) = cx.add_window_view(move |window, cx| {
            let host = cx.new(|_| Host {
                timer: Some(child),
                clipped: false,
            });
            *retained.borrow_mut() = Some(host.clone());
            Root::new(host, window, cx)
        });
        let host = capture.borrow_mut().take().unwrap();
        cx.update(|window, cx| window.render_frame(cx));
        cx.run_until_parked();
        cx.executor().advance_clock(Duration::from_secs(1));
        cx.run_until_parked();
        cx.update(|window, cx| window.draw(cx).clear(cx));
        assert_eq!(timer.read_with(cx, |timer, _| timer.ticks), 1);
        host.update(cx, |host, cx| {
            host.clipped = true;
            cx.notify();
        });
        cx.update(|window, cx| window.render_frame(cx));
        for _ in 0..3 {
            cx.executor().advance_clock(Duration::from_secs(1));
            cx.run_until_parked();
            cx.update(|window, cx| window.draw(cx).clear(cx));
        }
        let stopped = timer.read_with(cx, |timer, _| timer.ticks);
        assert!(timer.read_with(cx, |timer, _| timer.ticker.is_none()));
        host.update(cx, |host, cx| {
            host.clipped = false;
            cx.notify();
        });
        cx.update(|window, cx| window.render_frame(cx));
        cx.run_until_parked();
        cx.executor().advance_clock(Duration::from_secs(1));
        cx.run_until_parked();
        cx.update(|window, cx| window.draw(cx).clear(cx));
        assert_eq!(timer.read_with(cx, |timer, _| timer.ticks), stopped + 1);
        host.update(cx, |host, cx| {
            host.timer = None;
            cx.notify();
        });
        cx.update(|window, cx| window.render_frame(cx));
        for _ in 0..3 {
            cx.executor().advance_clock(Duration::from_secs(1));
            cx.run_until_parked();
            cx.update(|window, cx| window.draw(cx).clear(cx));
        }
        assert!(timer.read_with(cx, |timer, _| timer.ticker.is_none()));
        let weak = timer.downgrade();
        drop(timer);
        cx.run_until_parked();
        assert!(weak.upgrade().is_none());
    }
}
