// Included inside session_controller::tests so this fixture exercises the same
// fake runtime, controller drain, retained panels and GPUI render path as unit
// tests. Run: cargo test --release --lib session_performance_fixture -- --nocapture
fn percentile(samples: &[Duration], percentile: usize) -> Duration {
    let mut sorted = samples.to_vec();
    sorted.sort_unstable();
    sorted[(sorted.len() - 1) * percentile / 100]
}

const MIXED_WORKLOAD: &str = "octarium-mixed-transcript-v1";

fn mixed_fixture_message(index: usize) -> octarium_domain::session::message::NormalizedMessage {
    use octarium_domain::session::message::{ContentBlock, MessageRole, NormalizedMessage};

    let text = match index % 8 {
        0 => format!("Short answer {index}: keep the original request identity."),
        1 => format!(
            "## Investigation {index}\n\n{}",
            "A longer paragraph with variable wrapping, an exact receipt, and a retained draft.\n\n"
                .repeat(12)
        ),
        2 => format!(
            "### Code {index}\n\n```rust\nfn correlate(request: u64, receipt: u64) -> bool {{\n    request == receipt\n}}\n```\n\nKeep the receipt after a transport interruption."
        ),
        3 => format!(
            "### Results {index}\n\n| Operation | State |\n| --- | --- |\n| import | committed |\n| acknowledgement | pending |\n\nNo automatic replay."
        ),
        4 => format!(
            "{{\n  \"sequence\": {index},\n  \"status\": \"observed\",\n  \"rows\": [1, 2, 3],\n  \"source\": \"fixture\"\n}}"
        ),
        5 => format!(
            "Image caption {index}\n\nA deterministic one-pixel PNG; not a realistic decode workload."
        ),
        6 => format!(
            "中英文换行 {index}：保留原始输入与重复附件。\n\nUnicode: naïve café, 日本語、한국어.\n\nhttps://example.invalid/very/long/path/without/a/real/network/request/{index}"
        ),
        _ => format!(
            "### Checklist {index}\n\n- Keep the active session\n- Preserve a background draft\n  - Preserve every image occurrence\n\n> A quoted result can span more than one line.\n\n**Complete** is different from *unknown*."
        ),
    };
    let mut blocks = vec![ContentBlock::Text(text)];
    if index % 8 == 5 {
        blocks.push(ContentBlock::Image {
            mime_type: Some("image/png".into()),
            data: Some("iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNkYPhfDwAChwGA60e6kgAAAABJRU5ErkJggg==".into()),
        });
    }
    let tool = index % 8 == 4;
    let mut message = NormalizedMessage::new(
        if tool {
            MessageRole::ToolResult
        } else {
            MessageRole::Assistant
        },
        blocks,
        json!({"role": if tool { "toolResult" } else { "assistant" }}),
    );
    if tool {
        message.tool_name = Some("read".into());
        message.tool_call_id = Some(format!("fixture-read-{index}"));
    }
    message
}

#[test]
fn mixed_performance_workload_is_deterministic_and_contains_every_content_class() {
    use octarium_domain::session::message::{ContentBlock, MessageRole};

    let first: Vec<_> = (0..256).map(mixed_fixture_message).collect();
    let second: Vec<_> = (0..256).map(mixed_fixture_message).collect();
    assert_eq!(first, second);
    assert_eq!(
        first
            .iter()
            .filter(|message| message.role == MessageRole::ToolResult)
            .count(),
        32
    );
    assert_eq!(
        first
            .iter()
            .flat_map(|message| &message.blocks)
            .filter(|block| matches!(block, ContentBlock::Image { .. }))
            .count(),
        32
    );
    for marker in [
        "Short answer",
        "## Investigation",
        "```rust",
        "| Operation |",
        "\"sequence\"",
        "Image caption",
        "中英文换行",
        "### Checklist",
    ] {
        assert!(
            first
                .iter()
                .flat_map(|message| &message.blocks)
                .any(|block| matches!(block, ContentBlock::Text(text) if text.contains(marker))),
            "missing workload class: {marker}"
        );
    }
}

#[gpui_kit::test]
fn session_performance_fixture(cx: &mut TestAppContext) {
    run_session_performance_fixture(cx, false);
}

#[gpui_kit::test]
fn mixed_session_performance_fixture(cx: &mut TestAppContext) {
    run_session_performance_fixture(cx, true);
}

fn run_session_performance_fixture(cx: &mut TestAppContext, mixed: bool) {
    use octarium_domain::session::message::{ContentBlock, MessageRole, NormalizedMessage};

    use crate::panel::SessionPanel;

    let (probe, cx) = probe(cx);
    if mixed {
        cx.simulate_resize(gpui_kit::size(gpui_kit::px(1000.), gpui_kit::px(700.)));
    }
    let backgrounds = [
        SessionId::new("background-a"),
        SessionId::new("background-b"),
    ];
    let active = SessionId::new("foreground");
    for id in backgrounds.iter().chain(std::iter::once(&active)) {
        open(&probe, cx, &id.0);
        attach(&probe, cx, id);
    }
    // One poll batch per background. No timers, subprocesses, or sleeps.
    let mut seeded = Vec::with_capacity(4_000);
    for id in &backgrounds {
        for index in 0..2_000 {
            seeded.push(pi_event(
                id,
                generation(&probe, id),
                PiEvent::MessageEnd {
                    message: if mixed {
                        mixed_fixture_message(index)
                    } else {
                        NormalizedMessage::new(
                            MessageRole::Assistant,
                            vec![ContentBlock::Text(format!("{id} row {index}"))],
                            json!({"role":"assistant"}),
                        )
                    },
                },
            ));
        }
    }
    probe.owner.runtime.lock().unwrap().queue_poll(seeded);
    // Bounded: advance the real Backend worker until both backgrounds adopted
    // every seeded row. No fabricated chronology and no wall-clock sleeps.
    let adopted = |cx: &mut VisualTestContext| {
        backgrounds.iter().all(|id| {
            resource_entity(&probe, id).read_with(cx, |r, _| {
                r.conversation()
                    .is_some_and(|conversation| conversation.timeline.len() == 2_000)
            })
        })
    };
    for _ in 0..(backgrounds.len() * 2_000).div_ceil(EVENT_QUOTA) + 8 {
        drain_all(&probe, cx);
        if adopted(cx) {
            break;
        }
    }
    for id in &backgrounds {
        assert_eq!(
            resource_entity(&probe, id).read_with(cx, |r, _| r
                .conversation()
                .expect("adopted history")
                .timeline
                .len()),
            2_000
        );
    }

    let mut panels = Vec::new();
    for id in backgrounds.iter().chain(std::iter::once(&active)) {
        let resource = resource_entity(&probe, id);
        let panel = probe.root.update_in(cx, |_, window, cx| {
            cx.new(|cx| SessionPanel::new(id.clone(), resource, window, cx))
        });
        panels.push(panel);
    }
    probe.root.update(cx, |root, cx| {
        root.panels = panels.clone();
        cx.notify();
    });
    panels[2].update_in(cx, |panel, window, cx| panel.set_active(true, window, cx));
    cx.update(|window, cx| window.render_frame(cx));
    let background_metrics: Vec<_> = backgrounds
        .iter()
        .map(|id| resource_entity(&probe, id).read_with(cx, |r, _| r.performance()))
        .collect();
    let before: Vec<_> = background_metrics
        .iter()
        .map(|p| {
            (
                p.inactive_renders.get(),
                p.scroller_updates.get(),
                p.row_projections.get(),
            )
        })
        .collect();
    let active_metrics = resource_entity(&probe, &active).read_with(cx, |r, _| r.performance());
    let active_updates = active_metrics.scroller_updates.get();
    let shell_before = probe.root.read_with(cx, |root, _| root.renders.get());
    let batch_start = probe.controller.borrow().performance.batches.len();
    let render_start = active_metrics.render_durations.borrow().len();
    let row_start = active_metrics.row_durations.borrow().len();

    let mut stream = Vec::new();
    for index in 0..256 {
        stream.push(pi_event(
            &active,
            generation(&probe, &active),
            PiEvent::MessageEnd {
                message: if mixed {
                    mixed_fixture_message(index)
                } else {
                    NormalizedMessage::new(
                        MessageRole::Assistant,
                        vec![ContentBlock::Text(format!("stream {index}"))],
                        json!({"role":"assistant"}),
                    )
                },
            },
        ));
    }
    probe.owner.runtime.lock().unwrap().queue_poll(stream);
    // The last seeded poll has a distinct accounting-maintenance turn before
    // another poll may be scheduled. Retire it through the real worker first.
    probe.controller.borrow_mut().tick();
    assert!(probe.controller.borrow_mut().request_poll());
    assert!(run_next_job(&probe));
    let mut stream_drains = 0;
    for _ in 0..32 {
        probe.controller.borrow_mut().tick();
        probe.root.update_in(cx, |_, _, cx| {
            probe.controller.borrow_mut().drain_with_budget(
                Duration::from_secs(10),
                Instant::now,
                cx,
            );
        });
        stream_drains += 1;
        cx.update(|window, cx| window.render_frame(cx));
        if resource_entity(&probe, &active).read_with(cx, |r, _| {
            r.conversation()
                .is_some_and(|conversation| conversation.timeline.len() == 256)
        }) {
            break;
        }
    }
    cx.update(|window, cx| window.render_frame(cx));
    for (metrics, initial) in background_metrics.iter().zip(&before) {
        assert_eq!(
            metrics.inactive_renders.get(),
            initial.0,
            "unrelated inactive panel re-rendered"
        );
        assert_eq!(
            metrics.scroller_updates.get(),
            initial.1,
            "unrelated inactive scroller re-virtualized"
        );
        assert_eq!(
            metrics.row_projections.get(),
            initial.2,
            "inactive rows were painted"
        );
    }
    assert_eq!(
        resource_entity(&probe, &active).read_with(cx, |r, _| r
            .conversation()
            .expect("adopted stream")
            .timeline
            .len()),
        256
    );
    // The observer can be delivered once on update and once on paint in the
    // headless scheduler. Both remain bounded by frames, not event count.
    assert!(
        active_metrics.scroller_updates.get() - active_updates <= stream_drains * 2,
        "scroller updates must remain bounded by observer deliveries per drain/frame"
    );
    assert!(
        active_metrics.scroller_updates.get() - active_updates < 256,
        "scroller updates must be fewer than streamed events"
    );
    assert!(
        active_metrics.row_projections.get() < 256 * 16,
        "virtualization must avoid projecting every row per frame"
    );

    let shell_delta = probe.root.read_with(cx, |root, _| root.renders.get()) - shell_before;
    let perf = &probe.controller.borrow().performance;
    let durations: Vec<_> = perf
        .batches
        .iter()
        .filter(|(size, _)| *size > 0)
        .map(|(_, duration)| *duration)
        .collect();
    let renders = active_metrics.render_durations.borrow();
    let rows = active_metrics.row_durations.borrow();
    assert!(!durations.is_empty() && !renders.is_empty() && !rows.is_empty());
    if mixed {
        let stream_batches: Vec<_> = perf.batches[batch_start..]
            .iter()
            .filter(|(size, _)| *size > 0)
            .map(|(_, duration)| *duration)
            .collect();
        let stream_renders = &renders[render_start..];
        let stream_rows = &rows[row_start..];
        assert!(
            !stream_batches.is_empty() && !stream_renders.is_empty() && !stream_rows.is_empty()
        );
        let timing = |samples: &[Duration]| {
            json!({
                "samples": samples.len(),
                "p50_us": percentile(samples, 50).as_micros(),
                "p95_us": percentile(samples, 95).as_micros(),
            })
        };
        println!(
            "OCTARIUM_PERF_JSON={}",
            json!({
                "schema": 1,
                "dataset": MIXED_WORKLOAD,
                "measurement": "gpui-virtual-window-controller-and-projection",
                "profile": if cfg!(debug_assertions) { "debug" } else { "release" },
                "viewport_logical_px": [1000, 700],
                "background_sessions": 2,
                "background_rows_each": 2000,
                "foreground_message_end_events": 256,
                "content_cycle_rows": 8,
                "image_occurrences": 532,
                "image_fixture": "inline-png-1x1-not-realistic-decode",
                "producer": "one-batched-poll-no-token-rate-or-wall-clock-pacing",
                "timing_phase": "foreground-drain-and-virtual-render-after-seeding",
                "percentile_method": "sorted-floor-index-(n-1)*percent/100",
                "event_batch": timing(&stream_batches),
                "panel_render": timing(stream_renders),
                "row_projection": timing(stream_rows),
                "root_renders_delta": shell_delta,
                "active_scroller_updates_delta": active_metrics.scroller_updates.get() - active_updates,
                "inactive_row_projections_delta": background_metrics.iter().zip(&before)
                    .map(|(metrics, initial)| metrics.row_projections.get() - initial.2).collect::<Vec<_>>(),
                "native_frame_time": null,
                "native_first_screen": null,
                "cpu_utilization": null,
                "process_memory": null,
                "scroll_time": null,
                "history_prepend_time": null,
            })
        );
    }
    println!(
        "fixture profile={} background_sessions=2 rows_each=2000 stream_events=256 event_batches={} event_batch_p50_us={} event_batch_p95_us={} panel_renders={} panel_render_p50_us={} panel_render_p95_us={} row_projection_p50_us={} row_projection_p95_us={} root_renders_delta={} active_renders={} inactive_renders={:?} background_notifications={:?} inactive_renders_delta={:?} inactive_row_projections_delta={:?} active_scroller_updates_delta={} active_row_projections={} peak_ui_queue={} peak_runtime_queue={}",
        if cfg!(debug_assertions) {
            "debug"
        } else {
            "release"
        },
        durations.len(),
        percentile(&durations, 50).as_micros(),
        percentile(&durations, 95).as_micros(),
        renders.len(),
        percentile(&renders, 50).as_micros(),
        percentile(&renders, 95).as_micros(),
        percentile(&rows, 50).as_micros(),
        percentile(&rows, 95).as_micros(),
        shell_delta,
        active_metrics.active_renders.get(),
        background_metrics
            .iter()
            .map(|p| p.inactive_renders.get())
            .collect::<Vec<_>>(),
        background_metrics
            .iter()
            .map(|p| p.notifications.get())
            .collect::<Vec<_>>(),
        background_metrics
            .iter()
            .zip(&before)
            .map(|(p, b)| p.inactive_renders.get() - b.0)
            .collect::<Vec<_>>(),
        background_metrics
            .iter()
            .zip(&before)
            .map(|(p, b)| p.row_projections.get() - b.2)
            .collect::<Vec<_>>(),
        active_metrics.scroller_updates.get() - active_updates,
        active_metrics.row_projections.get(),
        perf.peak_queue,
        probe
            .owner
            .runtime
            .lock()
            .expect("fake runtime")
            .test_pending_events()
    );
}
