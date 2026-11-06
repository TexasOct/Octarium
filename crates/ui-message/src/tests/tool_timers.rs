//! Real transcript synchronization, with test-local traversal counts.
use std::{
    cell::RefCell,
    collections::{BTreeMap, HashSet},
    rc::Rc,
    time::Duration,
};

use gpui_kit::{
    AppContext as _, Context, Entity, IntoElement, ParentElement as _, Render, Styled as _,
    TestAppContext, Window, component::Root, div, px, test::TestWindowExt as _,
};
use octarium_domain::{
    ActivityItem, ConversationPhase, TimelineItem,
    session::{
        activity::{ActivityTiming, ObservedToolTiming},
        message::{ContentBlock, MessageRole, NormalizedMessage},
    },
};
use serde_json::json;

use crate::{
    TOOL_TIMER_SYNC_WORK, TranscriptSync,
    groups::ActivityGroups,
    presentation::Presentation,
    scroller::TranscriptScrollerState,
    stream_owner::TranscriptState,
    tool_time::ToolTimer,
    transcript_input::{TranscriptRead, TranscriptRevision},
};

fn fixture(count: usize) -> Vec<TimelineItem> {
    (0..count)
        .map(|index| {
            TimelineItem::Message(NormalizedMessage::new(
                MessageRole::Assistant,
                vec![ContentBlock::ToolCall {
                    id: format!("tool-{index}"),
                    name: "read".into(),
                    arguments: json!({"path": format!("synthetic-{index}.rs")}),
                    argument_buffer: String::new(),
                }],
                json!({}),
            ))
        })
        .collect()
}

fn state(cx: &mut TestAppContext) -> TranscriptState {
    TranscriptState::new(
        cx.new(|cx| TranscriptScrollerState::new(0, cx)),
        Rc::new(RefCell::new(Presentation::default())),
        Rc::new(RefCell::new(ActivityGroups::default())),
    )
}

fn sync(
    transcript: &mut TranscriptState,
    timeline: &[TimelineItem],
    timings: &BTreeMap<String, ObservedToolTiming>,
    revision: u64,
    active: bool,
    cx: &mut TestAppContext,
) {
    let activities = BTreeMap::<String, ActivityItem>::new();
    let phase = ConversationPhase::Settled;
    let mut read = TranscriptRead::new(
        timeline,
        None,
        false,
        &phase,
        &activities,
        TranscriptRevision::Canonical(revision),
        TranscriptRevision::NoStream,
        None,
        None,
        &[],
        None,
    );
    read.tool_timings = Some(timings);
    let mut expanded = HashSet::new();
    cx.update(|cx| {
        TranscriptSync::new(transcript, read, &mut expanded, active)
            .sync_rows_with_geometry(false, cx);
    });
}

fn work() -> (usize, usize, usize) {
    TOOL_TIMER_SYNC_WORK.with(|work| work.replace((0, 0, 0)))
}

struct TimerHost(Entity<ToolTimer>);

impl Render for TimerHost {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().w(px(200.)).h(px(40.)).child(self.0.clone())
    }
}

fn timers(transcript: &TranscriptState, cx: &TestAppContext) -> Vec<Entity<ToolTimer>> {
    transcript
        .scroller
        .read_with(cx, |state, _| state.tool_timers.values().cloned().collect())
}

#[gpui_kit::test]
fn transcript_timer_sync_skips_stable_inputs_and_visits_changed_rows_once(cx: &mut TestAppContext) {
    let mut transcript = state(cx);
    let timeline = fixture(128);
    let started_at = cx.executor().now();
    let mut timings = (0..128)
        .map(|index| {
            (
                format!("tool-{index}"),
                ObservedToolTiming {
                    tool_name: "read".into(),
                    timing: ActivityTiming::Running { started_at },
                },
            )
        })
        .collect::<BTreeMap<_, _>>();
    work();
    sync(&mut transcript, &timeline, &timings, 1, true, cx);
    let first = work();
    assert_eq!(
        first.0, 1,
        "initial rows need exactly one timer synchronization"
    );
    let rows = transcript.presentation.borrow().rows.len();
    assert_eq!(rows, 128);
    assert_eq!(first.1, rows, "new rows are visited once");
    let identities = timers(&transcript, cx)
        .iter()
        .map(Entity::entity_id)
        .collect::<HashSet<_>>();
    assert_eq!(identities.len(), 128);

    for _ in 0..8 {
        sync(&mut transcript, &timeline, &timings, 1, true, cx);
    }
    assert_eq!(
        work(),
        (0, 0, 0),
        "stable synchronization must skip timer traversal"
    );

    timings.get_mut("tool-0").unwrap().timing = ActivityTiming::Completed {
        elapsed: Duration::from_secs(7),
    };
    sync(&mut transcript, &timeline, &timings, 1, true, cx);
    let changed = work();
    assert_eq!(
        changed.0, 1,
        "a timing change needs only one synchronization"
    );
    assert_eq!(
        changed.1, rows,
        "timer reconciliation must not rescan rows per timer"
    );
    assert_eq!(
        changed.2,
        identities.len(),
        "each retained timer is checked once"
    );
    assert_eq!(
        timers(&transcript, cx)
            .iter()
            .map(Entity::entity_id)
            .collect::<HashSet<_>>(),
        identities,
        "timing-only updates must preserve timer entities"
    );
}

#[gpui_kit::test]
fn transcript_timer_batch_remeasures_changed_groups_with_one_notification(cx: &mut TestAppContext) {
    let mut transcript = state(cx);
    let mut timeline = Vec::new();
    for tool in fixture(3) {
        timeline.push(tool);
        timeline.push(TimelineItem::Message(NormalizedMessage::new(
            MessageRole::Assistant,
            vec![ContentBlock::Text("independent boundary".into())],
            json!({}),
        )));
    }
    let mut timings = (0..3)
        .map(|index| {
            (
                format!("tool-{index}"),
                ObservedToolTiming {
                    tool_name: "read".into(),
                    timing: ActivityTiming::Running {
                        started_at: cx.executor().now(),
                    },
                },
            )
        })
        .collect::<BTreeMap<_, _>>();
    sync(&mut transcript, &timeline, &timings, 1, true, cx);
    let notifications = transcript
        .scroller
        .read_with(cx, |state, _| state.remeasure_notifications);
    for timing in timings.values_mut() {
        timing.timing = ActivityTiming::Completed {
            elapsed: Duration::from_secs(8),
        };
    }
    sync(&mut transcript, &timeline, &timings, 1, true, cx);
    assert_eq!(
        transcript
            .scroller
            .read_with(cx, |state, _| state.remeasure_notifications)
            - notifications,
        1,
        "one transcript update must batch the three changed tool groups"
    );
}

#[gpui_kit::test]
fn transcript_timer_sync_preserves_pause_resume_completion_and_removal(cx: &mut TestAppContext) {
    octarium_test_support::app::init_sessions_app(cx);
    let mut transcript = state(cx);
    let timeline = fixture(1);
    let started_at = cx.executor().now() - Duration::from_secs(5);
    let mut timings = BTreeMap::from([(
        "tool-0".into(),
        ObservedToolTiming {
            tool_name: "read".into(),
            timing: ActivityTiming::Running { started_at },
        },
    )]);
    sync(&mut transcript, &timeline, &timings, 1, true, cx);
    let timer = timers(&transcript, cx).pop().unwrap();
    let child = timer.clone();
    let (_, cx) = cx.add_window_view(move |window, cx| {
        let host = cx.new(|_| TimerHost(child));
        Root::new(host, window, cx)
    });
    cx.update(|window, cx| window.render_frame(cx));
    cx.run_until_parked();
    cx.executor().advance_clock(Duration::from_secs(1));
    cx.run_until_parked();
    assert_eq!(timer.read_with(cx, |timer, _| timer.ticks), 1);
    cx.update(|window, _| {
        assert_eq!(window.find("session-tool-elapsed").label(), Some("6.0s"));
    });

    // No source/timing change: the active transition must bypass the stable
    // guard, cancel the ticker immediately and keep the same retained entity.
    sync(&mut transcript, &timeline, &timings, 1, false, cx);
    cx.update(|window, cx| window.render_frame(cx));
    let paused = timer.read_with(cx, |timer, _| timer.ticks);
    cx.executor().advance_clock(Duration::from_secs(3));
    cx.run_until_parked();
    assert_eq!(timer.read_with(cx, |timer, _| timer.ticks), paused);
    cx.update(|window, _| assert!(window.try_find("session-tool-elapsed").is_none()));
    assert_eq!(timers(&transcript, cx)[0].entity_id(), timer.entity_id());

    sync(&mut transcript, &timeline, &timings, 1, true, cx);
    cx.update(|window, cx| window.render_frame(cx));
    cx.run_until_parked();
    cx.executor().advance_clock(Duration::from_secs(1));
    cx.run_until_parked();
    cx.update(|window, cx| window.render_frame(cx));
    assert_eq!(timer.read_with(cx, |timer, _| timer.ticks), paused + 1);
    cx.update(|window, _| {
        assert_eq!(window.find("session-tool-elapsed").label(), Some("10.0s"));
    });

    // Completion may arrive while the pane is inactive, without a source bump.
    sync(&mut transcript, &timeline, &timings, 1, false, cx);
    timings.get_mut("tool-0").unwrap().timing = ActivityTiming::Completed {
        elapsed: Duration::from_secs(7),
    };
    sync(&mut transcript, &timeline, &timings, 1, false, cx);
    cx.update(|window, cx| window.render_frame(cx));
    cx.update(|window, _| assert!(window.try_find("session-tool-elapsed").is_none()));
    sync(&mut transcript, &timeline, &timings, 1, true, cx);
    cx.update(|window, cx| window.render_frame(cx));
    let completed = timer.read_with(cx, |timer, _| timer.ticks);
    cx.executor().advance_clock(Duration::from_secs(2));
    cx.run_until_parked();
    cx.update(|window, cx| window.render_frame(cx));
    assert_eq!(timer.read_with(cx, |timer, _| timer.ticks), completed);
    cx.update(|window, _| {
        assert_eq!(window.find("session-tool-elapsed").label(), Some("7.0s"));
    });

    sync(&mut transcript, &timeline, &timings, 1, false, cx);
    timings.clear();
    sync(&mut transcript, &timeline, &timings, 1, false, cx);
    assert!(
        timers(&transcript, cx).is_empty(),
        "timing removed while inactive must retire the timer"
    );
    sync(&mut transcript, &timeline, &timings, 1, true, cx);
    assert!(
        timers(&transcript, cx).is_empty(),
        "activation must not revive removed timing"
    );
    timings.insert(
        "tool-0".into(),
        ObservedToolTiming {
            tool_name: "read".into(),
            timing: ActivityTiming::Running { started_at },
        },
    );
    sync(&mut transcript, &timeline, &timings, 1, true, cx);
    assert_eq!(timers(&transcript, cx).len(), 1);
    sync(&mut transcript, &[], &timings, 2, true, cx);
    assert!(
        timers(&transcript, cx).is_empty(),
        "removed rows must retire their timers"
    );
}

#[gpui_kit::test]
fn sub_second_tool_duration_renders_milliseconds_instead_of_a_flat_zero(cx: &mut TestAppContext) {
    octarium_test_support::app::init_sessions_app(cx);
    let mut transcript = state(cx);
    let timeline = fixture(1);
    let timings = BTreeMap::from([(
        "tool-0".into(),
        ObservedToolTiming {
            tool_name: "read".into(),
            timing: ActivityTiming::Reported {
                elapsed: Duration::from_millis(4),
            },
        },
    )]);
    sync(&mut transcript, &timeline, &timings, 1, true, cx);
    let timer = timers(&transcript, cx).pop().unwrap();
    let (_, cx) = cx.add_window_view(move |window, cx| {
        let host = cx.new(|_| TimerHost(timer));
        Root::new(host, window, cx)
    });
    cx.update(|window, cx| window.render_frame(cx));
    cx.update(|window, _| {
        assert_eq!(window.find("session-tool-elapsed").label(), Some("4ms"));
    });
}
