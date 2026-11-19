//! Disposable NSH capability probe. Never selected by the production reader.
//! Real projected message rows; no native selection, paint or accessibility claim.
use std::{
    collections::HashMap,
    sync::{Arc, Mutex, mpsc},
};

use nsh_core::{ApproxTextEngine, EventKind, EventPayload, ListViewport, MountBatch, NodeId};
use nsh_engine::{Engine, EngineConfig, MountSink, Root};
use octarium_domain::{TimelineItem, session::message::ContentBlock};
use octarium_ui_message::{
    rows::RowId,
    view::{Reading, RowStyle},
};

use super::*;

#[derive(Debug)]
enum Observation {
    Target(NodeId),
    Row(usize, RowId, NodeId),
    Clicked(RowId),
    Committed(u64),
    Stage(usize),
    Width(usize, f32),
    Anchor(usize, RowId, u32, f32, f32),
    Growth(usize, f32),
    Remaining(usize, f32),
    EndGeometry(usize, f32),
    Error(String),
}

#[derive(Default, Debug)]
struct Owners {
    live: usize,
    peak: usize,
    mounted: usize,
    disposed: usize,
    min_height: Option<f32>,
    max_height: f32,
}

enum HostCommand {
    To(NodeId, Point<Points>),
    By(NodeId, Point<Points>),
    Fence(mpsc::Sender<()>),
    DropCompensation,
}

struct Sink(mpsc::Sender<Observation>, mpsc::Sender<HostCommand>);
impl MountSink for Sink {
    fn submit(&self, batch: MountBatch) {
        for item in batch.items {
            let command = match item {
                nsh_core::MountItem::Command {
                    id,
                    command: nsh_core::Command::ScrollTo { x, y, .. },
                } => Some(HostCommand::To(id, Point::new(x, y))),
                nsh_core::MountItem::ScrollBy { id, dx, dy } => {
                    Some(HostCommand::By(id, Point::new(dx, dy)))
                }
                _ => None,
            };
            if let Some(command) = command {
                let _ = self.1.send(command);
            }
        }
    }
    fn handled(&self, n: u64) {
        let _ = self.0.send(Observation::Committed(n));
    }
    fn report_error(&self, error: &str) {
        let _ = self.0.send(Observation::Error(error.into()));
    }
}

#[derive(Clone)]
struct Input {
    tx: mpsc::Sender<Observation>,
    owners: Arc<Mutex<Owners>>,
    ids: Arc<Mutex<Vec<RowId>>>,
    messages: usize,
}
thread_local! { static INPUT: RefCell<Option<Input>> = const { RefCell::new(None) }; }

#[component]
fn WindowingRoot() -> impl IntoElement {
    let Input {
        tx,
        owners,
        ids,
        messages,
    } = INPUT.with(|i| i.borrow_mut().take()).unwrap();
    nsh_core::element::set_tokens(style::tokens());
    let mut fixture = fixture::build(messages + 12).unwrap();
    // Heterogeneous, content-sized rows rather than fixed-height placeholders.
    for (i, entry) in fixture
        .snapshot
        .conversation
        .timeline
        .iter_mut()
        .enumerate()
    {
        if let TimelineItem::HistoryMessage(message) = entry {
            let text = format!(
                "Fixture row {i}. {}",
                "A varying length paragraph. ".repeat(1 + (i % 7) * 8)
            );
            message.blocks = vec![ContentBlock::Text(text.clone())];
            message.raw["content"] = serde_json::Value::String(text);
        }
    }
    let projected = Transcripts::default().project(&fixture.service, &fixture.snapshot);
    // Keep ten real, uniquely identified rows outside the initial list so that
    // the prepend mutation preserves every existing row identity.
    let prefix = projected[..10].to_vec();
    let initial = projected[10..messages + 10].to_vec();
    let tail = projected[messages + 10..].to_vec();
    *ids.lock().unwrap() = initial.iter().map(|r| r.id).collect();
    let rows = signal(initial);
    let current = computed(move || rows.get());
    let reading = Reading::new(current);
    let disclosures = signal(HashMap::new());
    let copy = signal_with(
        Rc::new(RefCell::new(octarium_i18n::I18n::new(
            SupportedLocale::EnUs,
        ))),
        SignalEquals::Never,
    );
    let scroll_ref = element_ref();
    let list_ref = element_ref();
    let button_ref = element_ref();
    let stage = signal(0_usize);
    let grow_id = signal(None::<RowId>);
    let growth = signal(false);
    let references = Rc::new(RefCell::new(HashMap::<RowId, ElementRef>::new()));
    let anchor_refs = references.clone();
    let target = tx.clone();
    let action = tx.clone();
    let width = tx.clone();
    let anchor = tx.clone();
    let control = view()
        .element_ref(&button_ref)
        .w(px(30.))
        .h(px(30.))
        .flex_shrink(0.)
        .on_layout(move |_: &Bounds<Points>| {
            if let Some(node) = button_ref.node() {
                let _ = target.send(Observation::Target(node));
            }
        })
        .on_press(move || {
            let next = stage.get_untracked() + 1;
            stage.set(next);
            let _ = action.send(Observation::Stage(next));
            match next {
                1 => scroll_ref.scroll_to_end(false),
                2 => scroll_ref.scroll_to(Point::default(), false),
                3 => rows.update(|rows| rows.reverse()),
                5 => {
                    list_ref.scroll_to_index((messages / 2) as u32, percentage(0.), px(-24.), false)
                }
                6 | 8 | 10 | 12 => {
                    let anchor = anchor.clone();
                    let anchor_refs = anchor_refs.clone();
                    spawn(async move {
                        if let Some(position) = list_ref.measure_scroll_position().await {
                            let id = rows.with_untracked(|r| r[position.index as usize].id);
                            if next == 6 {
                                grow_id.set(rows.with_untracked(|r| {
                                    r.get(position.index as usize - 1).map(|r| r.id)
                                }));
                            }
                            let row_ref = anchor_refs
                                .borrow()
                                .get(&id)
                                .copied()
                                .expect("anchor must be mounted");
                            let row_measure = row_ref.measure();
                            let viewport_measure = scroll_ref.measure();
                            let (Some(row), Some(viewport)) =
                                (row_measure.await, viewport_measure.await)
                            else {
                                panic!("anchor geometry unavailable")
                            };
                            let _ = anchor.send(Observation::Anchor(
                                next,
                                id,
                                position.index,
                                position.offset.0,
                                row.page.y.0 - viewport.page.y.0,
                            ));
                        }
                    });
                }
                7 => rows.update(|r| r.splice(0..0, prefix.iter().cloned()).for_each(drop)),
                9 => growth.set(true),
                11 => rows.update(|r| r.extend(tail.iter().cloned())),
                13 => scroll_ref.scroll_to_end(false),
                14 | 16 | 17 => {
                    let anchor = anchor.clone();
                    spawn(async move {
                        // Queue both requests before yielding: one layout commit,
                        // independent of the earlier scroll callback's dimensions.
                        let list = list_ref.measure();
                        let viewport = scroll_ref.measure();
                        if let (Some(list), Some(viewport)) = (list.await, viewport.await) {
                            let remaining = list.page.y.0 + list.frame.size.height.0
                                - viewport.page.y.0
                                - viewport.frame.size.height.0;
                            let _ = anchor.send(Observation::EndGeometry(next, remaining));
                        }
                    });
                }
                15 => list_ref.scroll_to_end(false),
                18 => rows.set(Vec::new()),
                _ => {}
            }
        });
    let remaining = tx.clone();
    view().flex_col().w_full().h_full().child(control).child(
        scroll()
            .element_ref(&scroll_ref)
            .on_scroll(move |event: &ScrollEvent| {
                let distance = event.content_size.height.0 - event.size.height.0 - event.offset.y.0;
                let _ = remaining.send(Observation::Remaining(stage.get_untracked(), distance));
            })
            .flex_1()
            .min_h(px(0.))
            .child(
                view()
                    .w(move || px(if stage.get() >= 4 { 360. } else { 700. }))
                    .on_layout(move |bounds: &Bounds<Points>| {
                        let _ = width.send(Observation::Width(
                            stage.get_untracked(),
                            bounds.size.width.0,
                        ));
                    })
                    .child(
                        virtual_list(
                            move || current.with(Vec::len),
                            move |at| {
                                let bound = computed(move || {
                                    current.with(|rows| rows.get(at.index()).cloned())
                                });
                                let tx = tx.clone();
                                let owners = owners.clone();
                                let references = references.clone();
                                // A recycled Position is NOT a message identity. Rebuild
                                // message-local captured callbacks under its full RowId.
                                each(
                                    move || bound.get().into_iter().collect::<Vec<_>>(),
                                    |row| row.id,
                                    move |row, _| {
                                        let id = row.get_untracked().id;
                                        {
                                            let mut state = owners.lock().unwrap();
                                            state.live += 1;
                                            state.mounted += 1;
                                            state.peak = state.peak.max(state.live);
                                        }
                                        let disposal = owners.clone();
                                        cleanup(move || {
                                            let mut s = disposal.lock().unwrap();
                                            s.live -= 1;
                                            s.disposed += 1;
                                        });
                                        let reference = element_ref();
                                        references.borrow_mut().insert(id, reference);
                                        let retired = references.clone();
                                        cleanup(move || {
                                            retired.borrow_mut().remove(&id);
                                        });
                                        let laid_out = tx.clone();
                                        let measurements = owners.clone();
                                        let clicked = tx.clone();
                                        let expanded = tx.clone();
                                        view()
                                            .flex_col()
                                            .element_ref(&reference)
                                            .w_full()
                                            .on_layout(move |bounds: &Bounds<Points>| {
                                                let height = bounds.size.height.0;
                                                if height > 0. {
                                                    let mut s = measurements.lock().unwrap();
                                                    s.min_height = Some(
                                                        s.min_height
                                                            .map_or(height, |h| h.min(height)),
                                                    );
                                                    s.max_height = s.max_height.max(height);
                                                }
                                                if let Some(node) = reference.node() {
                                                    let _ = laid_out.send(Observation::Row(
                                                        stage.get_untracked(),
                                                        id,
                                                        node,
                                                    ));
                                                }
                                            })
                                            .on_press(move || {
                                                let _ = clicked.send(Observation::Clicked(
                                                    row.get_untracked().id,
                                                ));
                                            })
                                            .child(reading.message_row(
                                                row,
                                                disclosures,
                                                RowStyle::Session,
                                                copy.read_only(),
                                            ))
                                            // A diagnostic-only measured expansion entirely
                                            // above the paused anchor, not a fake row size.
                                            .child(
                                                view()
                                                    .w_full()
                                                    .h(move || {
                                                        px(
                                                            if growth.get()
                                                                && grow_id.get() == Some(id)
                                                            {
                                                                300.
                                                            } else {
                                                                0.
                                                            },
                                                        )
                                                    })
                                                    .on_layout(move |bounds: &Bounds<Points>| {
                                                        if bounds.size.height.0 > 0. {
                                                            let _ =
                                                                expanded.send(Observation::Growth(
                                                                    stage.get_untracked(),
                                                                    bounds.size.height.0,
                                                                ));
                                                        }
                                                    }),
                                            )
                                    },
                                )
                            },
                        )
                        .element_ref(&list_ref)
                        .keys(move || current.with(|r| r.iter().map(|r| r.id).collect::<Vec<_>>()))
                        .viewport(ListViewport::Parent)
                        .estimated_item_size(px(180.))
                        .row_gap(px(16.)),
                    ),
            ),
    )
}

fn wait_for(
    rx: &mpsc::Receiver<Observation>,
    deadline: Instant,
    mut matches: impl FnMut(&Observation) -> bool,
) -> Observation {
    loop {
        let item = rx
            .recv_timeout(deadline.saturating_duration_since(Instant::now()))
            .expect("capability deadline: no correlated layout/commit");
        eprintln!("windowing-observation {item:?}");
        if let Observation::Error(error) = &item {
            panic!("engine: {error}");
        }
        if matches(&item) {
            return item;
        }
    }
}

#[test]
#[ignore = "opt-in capability spike, not production virtualization or native acceptance"]
fn parent_viewport_recycles_real_variable_height_messages() {
    let (tx, rx) = mpsc::channel();
    let owners = Arc::new(Mutex::new(Owners::default()));
    let ids = Arc::new(Mutex::new(Vec::new()));
    let messages: usize =
        std::env::var("OCTARIUM_WINDOWING_MESSAGES").map_or(100, |s| s.parse().unwrap());
    assert!((100..=1000).contains(&messages));
    let input = Input {
        tx: tx.clone(),
        owners: owners.clone(),
        ids: ids.clone(),
        messages,
    };
    let mut config = EngineConfig::new(Root::new::<WindowingRoot>(move || {
        INPUT.with(|i| *i.borrow_mut() = Some(input.clone()))
    }));
    config.viewport = Size::new(Points(780.), Points(600.));
    config.ui_sets = vec![nsh_base::registry()];
    let (scroll_tx, scroll_rx) = mpsc::channel();
    let host_tx = scroll_tx.clone();
    let engine = Engine::start(config, || ApproxTextEngine, Sink(tx, scroll_tx)).unwrap();
    let control = engine.control();
    let host_control = control.clone();
    // Explicit simulated host, ordered To and By application; not native ACKs.
    let negative_control = std::env::var_os("OCTARIUM_WINDOWING_DROP_SCROLL_BY").is_some();
    let host = std::thread::spawn(move || {
        let mut state = HashMap::<NodeId, (u32, Point<Points>)>::new();
        let mut drop_by = false;
        while let Ok(command) = scroll_rx.recv() {
            let (id, value, relative) = match command {
                HostCommand::To(id, point) => (id, point, false),
                HostCommand::By(id, point) if !drop_by => (id, point, true),
                HostCommand::By(_, _) => continue,
                HostCommand::DropCompensation => {
                    drop_by = true;
                    continue;
                }
                HostCommand::Fence(done) => {
                    let _ = done.send(());
                    continue;
                }
            };
            let (count, offset) = state.entry(id).or_default();
            *count += 1;
            *offset = if relative {
                Point::new(offset.x + value.x, offset.y + value.y)
            } else {
                value
            };
            host_control.scroll(id, *offset, *count);
        }
    });
    // The next dispatched event follows every host report queued before this
    // fence; paired page measurements additionally reject unapplied pending math.
    let fence = || {
        let (tx, rx) = mpsc::channel();
        host_tx.send(HostCommand::Fence(tx)).unwrap();
        rx.recv_timeout(Duration::from_secs(5)).unwrap();
    };
    let deadline = Instant::now() + Duration::from_secs(20);
    let Observation::Target(target) =
        wait_for(&rx, deadline, |o| matches!(o, Observation::Target(_)))
    else {
        unreachable!()
    };
    let identities = ids.lock().unwrap().clone();
    let first = identities[0];
    let last = *identities.last().unwrap();
    wait_for(
        &rx,
        deadline,
        |o| matches!(o, Observation::Row(0, id, _) if *id == first),
    );
    assert!(
        owners.lock().unwrap().live < 50,
        "must not mount all 100 source rows"
    );
    control.dispatch_event(target, EventKind::Press, EventPayload::None);
    let Observation::Row(_, _, last_node) = wait_for(
        &rx,
        deadline,
        |o| matches!(o, Observation::Row(1, id, _) if *id == last),
    ) else {
        unreachable!()
    };
    control.dispatch_event(last_node, EventKind::Press, EventPayload::None);
    wait_for(
        &rx,
        deadline,
        |o| matches!(o, Observation::Clicked(id) if *id == last),
    );
    control.dispatch_event(target, EventKind::Press, EventPayload::None);
    wait_for(
        &rx,
        deadline,
        |o| matches!(o, Observation::Row(2, id, _) if *id == first),
    );
    control.dispatch_event(target, EventKind::Press, EventPayload::None);
    let Observation::Row(_, _, rebound_node) = wait_for(
        &rx,
        deadline,
        |o| matches!(o, Observation::Row(3, id, _) if *id == last),
    ) else {
        unreachable!()
    };
    control.dispatch_event(rebound_node, EventKind::Press, EventPayload::None);
    wait_for(
        &rx,
        deadline,
        |o| matches!(o, Observation::Clicked(id) if *id == last),
    );
    control.dispatch_event(target, EventKind::Press, EventPayload::None);
    wait_for(
        &rx,
        deadline,
        |o| matches!(o, Observation::Width(4, width) if (*width - 360.).abs() < 0.01),
    );
    control.dispatch_event(target, EventKind::Press, EventPayload::None);
    wait_for(&rx, deadline, |o| matches!(o, Observation::Row(5, _, _)));
    wait_for(&rx, deadline, |o| matches!(o, Observation::Committed(_)));
    fence();
    control.dispatch_event(target, EventKind::Press, EventPayload::None);
    let Observation::Anchor(6, anchor, index, offset, page) = wait_for(&rx, deadline, |o| {
        matches!(o, Observation::Anchor(6, _, _, _, _))
    }) else {
        unreachable!()
    };
    assert_eq!(index as usize, messages / 2);
    assert_eq!(anchor, identities[messages - 1 - index as usize]);
    assert!((offset - 24.).abs() < 1.);
    assert!(
        (page + 24.).abs() < 1.,
        "baseline page position disagrees with applied scroll"
    );
    if negative_control {
        host_tx.send(HostCommand::DropCompensation).unwrap();
    }
    control.dispatch_event(target, EventKind::Press, EventPayload::None);
    wait_for(&rx, deadline, |o| matches!(o, Observation::Row(7, _, _)));
    wait_for(&rx, deadline, |o| matches!(o, Observation::Committed(_)));
    fence();
    control.dispatch_event(target, EventKind::Press, EventPayload::None);
    let Observation::Anchor(8, after, new_index, new_offset, new_page) =
        wait_for(&rx, deadline, |o| {
            matches!(o, Observation::Anchor(8, _, _, _, _))
        })
    else {
        unreachable!()
    };
    assert_eq!(
        after, anchor,
        "prepend must preserve logical row, not raw pixel offset"
    );
    assert_eq!(new_index, index + 10);
    assert!(
        (new_page - page).abs() < 1.,
        "prepend host geometry drift: {page} -> {new_page}"
    );
    assert!(
        (new_offset - offset).abs() < 1.,
        "prepend changed intra-row offset: {offset} -> {new_offset}"
    );
    control.dispatch_event(target, EventKind::Press, EventPayload::None);
    wait_for(
        &rx,
        deadline,
        |o| matches!(o, Observation::Growth(9, h) if (*h - 300.).abs() < 0.01),
    );
    wait_for(&rx, deadline, |o| matches!(o, Observation::Committed(_)));
    fence();
    control.dispatch_event(target, EventKind::Press, EventPayload::None);
    let Observation::Anchor(10, grown_anchor, grown_index, grown_offset, grown_page) =
        wait_for(&rx, deadline, |o| {
            matches!(o, Observation::Anchor(10, _, _, _, _))
        })
    else {
        unreachable!()
    };
    assert_eq!(
        grown_anchor, anchor,
        "measured growth above viewport changed anchor"
    );
    assert_eq!(grown_index, new_index);
    assert!((grown_page - page).abs() < 1., "growth host geometry drift");
    assert!(
        (grown_offset - offset).abs() < 1.,
        "measured growth changed intra-row offset"
    );
    control.dispatch_event(target, EventKind::Press, EventPayload::None);
    wait_for(&rx, deadline, |o| matches!(o, Observation::Stage(11)));
    wait_for(
        &rx,
        deadline,
        |o| matches!(o, Observation::Committed(n) if *n > 0),
    );
    control.dispatch_event(target, EventKind::Press, EventPayload::None);
    let Observation::Anchor(12, paused, paused_index, paused_offset, paused_page) =
        wait_for(&rx, deadline, |o| {
            matches!(o, Observation::Anchor(12, _, _, _, _))
        })
    else {
        unreachable!()
    };
    assert_eq!(
        paused, anchor,
        "tail append must not pull a paused reader to end"
    );
    assert_eq!(paused_index, new_index);
    assert!(
        (paused_page - page).abs() < 1.,
        "tail append host geometry drift"
    );
    assert!((paused_offset - offset).abs() < 1.);
    // Parent lists deliberately do not own follow-end. Observe both callbacks
    // without assuming whether row layout or scroll notification arrives first.
    control.dispatch_event(target, EventKind::Press, EventPayload::None);
    let (mut at_end, mut laid_out) = (false, false);
    wait_for(&rx, deadline, |observation| {
        match observation {
            Observation::Remaining(13, distance) if distance.abs() < 1. => at_end = true,
            Observation::Row(13, _, _) => laid_out = true,
            _ => {}
        }
        at_end && laid_out
    });
    control.dispatch_event(target, EventKind::Press, EventPayload::None);
    let Observation::EndGeometry(14, outer_remaining) = wait_for(&rx, deadline, |o| {
        matches!(o, Observation::EndGeometry(14, _))
    }) else {
        unreachable!()
    };
    eprintln!("windowing-outer-end post_layout_remaining={outer_remaining} callback_was_zero=true");
    // List-targeted end pins the modeled end while row heights refine; core
    // still forwards actual scrolling to the outer owner in Parent mode.
    control.dispatch_event(target, EventKind::Press, EventPayload::None);
    wait_for(&rx, deadline, |o| matches!(o, Observation::Stage(15)));
    wait_for(
        &rx,
        deadline,
        |o| matches!(o, Observation::Committed(n) if *n > 0),
    );
    fence();
    for sequence in [16, 17] {
        control.dispatch_event(target, EventKind::Press, EventPayload::None);
        let Observation::EndGeometry(_, remaining) = wait_for(
            &rx,
            deadline,
            |o| matches!(o, Observation::EndGeometry(stage, _) if *stage == sequence),
        ) else {
            unreachable!()
        };
        assert!(
            remaining.abs() < 1.,
            "list-targeted end lost refined geometry at stage {sequence}: {remaining}"
        );
    }
    // Explicitly retire source rows while the runtime can still process owner
    // disposal; Engine shutdown alone is not a reactive cleanup acknowledgement.
    control.dispatch_event(target, EventKind::Press, EventPayload::None);
    wait_for(&rx, deadline, |o| matches!(o, Observation::Stage(18)));
    // Same engine-thread sender: the next handled watermark follows the stage-18
    // handler, rather than accepting an unrelated earlier queued watermark.
    wait_for(
        &rx,
        deadline,
        |o| matches!(o, Observation::Committed(n) if *n > 0),
    );
    assert_eq!(
        owners.lock().unwrap().live,
        0,
        "empty source must retire every row owner before shutdown"
    );
    drop(engine);
    drop(host_tx);
    host.join().unwrap();
    let state = owners.lock().unwrap();
    eprintln!(
        "windowing-capability rows={messages} {state:?} simulated_scroll_host=true native_acceptance=false"
    );
    assert!(state.peak < 50, "mount demand must remain viewport-bounded");
    assert_eq!(state.live, 0);
    assert_eq!(state.mounted, state.disposed);
    assert!(
        state.max_height > state.min_height.unwrap() + 20.,
        "must exercise actual mixed measured heights, not fixed row placeholders"
    );
}
