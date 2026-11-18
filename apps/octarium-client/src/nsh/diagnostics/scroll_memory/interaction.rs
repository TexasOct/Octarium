//! Queue → handler → layout → post-commit diagnostic. No native paint/OS input claim.
use std::sync::mpsc::{self, Receiver, Sender};

use nsh_core::{ApproxTextEngine, EventKind, EventPayload, MountBatch, MountItem, NodeId};
use nsh_engine::{Engine, EngineConfig, MountSink, Root};
use octarium_domain::{TimelineItem, session::message::ContentBlock};

use super::*;

#[derive(Debug)]
enum Observation {
    Target(NodeId),
    Handler(u64, Instant),
    Projected(u64, Instant),
    Layout(u64, Instant),
    Commit(u64, Instant),
    Batch { created: usize, deleted: usize },
    Error(String),
}

struct Sink(Sender<Observation>);
impl MountSink for Sink {
    fn submit(&self, batch: MountBatch) {
        let created = batch
            .items
            .iter()
            .filter(|item| matches!(item, MountItem::Create { .. }))
            .count();
        let deleted = batch
            .items
            .iter()
            .filter(|item| matches!(item, MountItem::Delete { .. }))
            .count();
        let _ = self.0.send(Observation::Batch { created, deleted });
    }
    fn handled(&self, events: u64) {
        let _ = self.0.send(Observation::Commit(events, Instant::now()));
    }
    fn report_error(&self, message: &str) {
        let _ = self.0.send(Observation::Error(message.into()));
    }
}

#[derive(Clone)]
struct Input {
    messages: usize,
    update_tail: bool,
    observations: Sender<Observation>,
}

/// Uses the public snapshot mutation boundary, never mutates projected records.
/// This is a cumulative committed-tail replacement, not a live-stream lifecycle.
struct UpdatingTranscript {
    fixture: fixture::Fixture,
    projector: Transcripts,
}

impl UpdatingTranscript {
    fn new(messages: usize) -> Self {
        let mut fixture = fixture::build(messages).unwrap();
        // Producer identity authorizes cumulative handoff of the same row key.
        let Some(TimelineItem::HistoryMessage(tail)) =
            fixture.snapshot.conversation.timeline.last_mut()
        else {
            panic!("missing fixture tail");
        };
        tail.producer_message_id = Some("interaction-tail".into());
        Self {
            fixture,
            projector: Transcripts::default(),
        }
    }

    fn project(&mut self) -> std::sync::Arc<Vec<octarium_ui_message::rows::TranscriptRow>> {
        self.projector
            .project(&self.fixture.service, &self.fixture.snapshot)
    }

    fn update(
        &mut self,
        seq: u64,
    ) -> std::sync::Arc<Vec<octarium_ui_message::rows::TranscriptRow>> {
        let previous = self.project();
        let snapshot = &mut self.fixture.snapshot;
        let Some(TimelineItem::HistoryMessage(tail)) = snapshot.conversation.timeline.last_mut()
        else {
            panic!("missing fixture tail");
        };
        let text = format!("Synthetic cumulative assistant reply, revision {seq}.");
        tail.blocks = vec![ContentBlock::Text(text.clone())];
        tail.raw["content"] = serde_json::Value::String(text);
        snapshot.transcript.sources += 1;
        snapshot.revision += 1;
        let next = self.project();
        assert_eq!(previous.len(), next.len());
        for (before, after) in previous.iter().zip(next.iter()) {
            assert_eq!(before.id, after.id, "tail update changed row identity");
        }
        for (before, after) in previous.iter().zip(next.iter()).take(next.len() - 1) {
            assert!(
                before.same_record(after),
                "tail update copied unchanged row"
            );
        }
        assert!(
            !previous.last().unwrap().same_record(next.last().unwrap()),
            "tail did not update"
        );
        next
    }
}

thread_local! {
    // Root's factory runs on this engine's thread, before component ownership
    // exists. Never share fixture configuration between concurrent engines.
    static INPUT: RefCell<Option<Input>> = const { RefCell::new(None) };
}

#[component]
fn InteractionRoot() -> impl IntoElement {
    let Input {
        messages,
        update_tail,
        observations,
    } = INPUT
        .with(|input| input.borrow_mut().take())
        .expect("diagnostic input");
    nsh_core::element::set_tokens(style::tokens());
    let mut updating = UpdatingTranscript::new(messages);
    let projected = updating.project();
    let captured = (
        updating.fixture.snapshot.key.clone(),
        Some(1),
        projected.first().map(|r| r.id.namespace()),
    );
    let updating = Rc::new(RefCell::new(updating));
    let retained = updating.clone();
    cleanup(move || drop(retained));
    let published = signal(projected);
    let rows = computed(move || published.with(|rows| rows.as_ref().clone()));
    let source = computed({
        let captured = captured.clone();
        move || Some(captured.clone())
    });
    let copy = signal_with(
        Rc::new(RefCell::new(octarium_i18n::I18n::new(
            SupportedLocale::EnUs,
        ))),
        SignalEquals::Never,
    );
    let seq = signal(0_u64);
    let reference = element_ref();
    let handled = observations.clone();
    let layout = observations;
    view()
        .flex_col()
        .w_full()
        .h_full()
        .child(
            view()
                .element_ref(&reference)
                .w(px(40.0))
                .flex_shrink(0.0)
                .h(move || px(20.0 + seq.get() as f32))
                .on_press(move || {
                    let next = seq.get_untracked() + 1;
                    let _ = handled.send(Observation::Handler(next, Instant::now()));
                    if update_tail {
                        published.set(updating.borrow_mut().update(next));
                    }
                    let _ = handled.send(Observation::Projected(next, Instant::now()));
                    seq.set(next);
                })
                .on_layout(move |bounds: &Bounds<Points>| {
                    let n = seq.get_untracked();
                    if n == 0
                        && let Some(id) = reference.node()
                    {
                        let _ = layout.send(Observation::Target(id));
                    }
                    if n > 0 && (bounds.size.height.0 - (20.0 + n as f32)).abs() < 0.01 {
                        let _ = layout.send(Observation::Layout(n, Instant::now()));
                    }
                }),
        )
        .child(transcript(
            captured.clone(),
            TranscriptContext {
                source,
                rows,
                disclosures: signal(HashMap::new()),
                intents: signal(HashMap::from([(captured, false)])),
                at_latest: signal(true),
                transcript_ref: element_ref(),
                list_ref: element_ref(),
                paging: None,
                message_navigation: None,
                inset: computed(|| style::space::LG),
                copy: copy.read_only(),
            },
        ))
}

fn receive(rx: &Receiver<Observation>, deadline: Instant) -> Observation {
    let item = rx
        .recv_timeout(deadline.saturating_duration_since(Instant::now()))
        .expect("interaction deadline: missing correlated engine acknowledgement");
    if let Observation::Error(message) = &item {
        panic!("engine error: {message}");
    }
    item
}

#[test]
#[ignore = "opt-in performance diagnostic; real engine, no native window or daemon"]
fn fixed_transcript_queue_to_commit_latency() {
    measure(false);
}

#[test]
#[ignore = "opt-in performance diagnostic; cumulative tail replacement, no native paint"]
fn updating_transcript_queue_to_commit_latency() {
    measure(true);
}

#[test]
fn cumulative_tail_fixture_preserves_unchanged_records() {
    let mut transcript = UpdatingTranscript::new(100);
    transcript.project();
    for seq in 1..=6 {
        transcript.update(seq);
    }
}

fn measure(update_tail: bool) {
    let messages: usize =
        std::env::var("OCTARIUM_INTERACTION_MESSAGES").map_or(100, |s| s.parse().unwrap());
    assert!(
        (2..=1000).contains(&messages) && messages.is_multiple_of(2),
        "use an even count with an assistant tail"
    );
    let budget_ms: u64 =
        std::env::var("OCTARIUM_INTERACTION_BUDGET_MS").map_or(250, |s| s.parse().unwrap());
    let (tx, rx) = mpsc::channel();
    let root_tx = tx.clone();
    let root = Root::new::<InteractionRoot>(move || {
        INPUT.with(|input| {
            *input.borrow_mut() = Some(Input {
                messages,
                update_tail,
                observations: root_tx.clone(),
            })
        });
    });
    let mut config = EngineConfig::new(root);
    config.viewport = Size::new(Points(1180.0), Points(780.0));
    config.ui_sets = vec![nsh_base::registry()];
    let started = Instant::now();
    let engine = Engine::start(config, || ApproxTextEngine, Sink(tx)).unwrap();
    let control = engine.control();
    let deadline = started + Duration::from_secs(20);
    let target = loop {
        if let Observation::Target(id) = receive(&rx, deadline) {
            break id;
        }
    };
    for seq in 1..=6 {
        let enqueued = Instant::now();
        control.dispatch_event(target, EventKind::Press, EventPayload::None);
        let (mut handler, mut projected, mut layout, mut commit) = (None, None, None, None);
        let (mut created, mut deleted) = (0, 0);
        while handler.is_none() || projected.is_none() || layout.is_none() || commit.is_none() {
            match receive(&rx, deadline) {
                Observation::Handler(n, at) if n == seq => handler = Some(at),
                Observation::Projected(n, at) if n == seq => projected = Some(at),
                Observation::Layout(n, at) if n == seq => layout = Some(at),
                Observation::Commit(n, at) if n == seq => commit = Some(at),
                Observation::Batch {
                    created: c,
                    deleted: d,
                } => {
                    created += c;
                    deleted += d;
                }
                _ => {}
            }
        }
        let total = commit.unwrap().duration_since(enqueued);
        eprintln!(
            "interaction messages={messages} tail_updates={update_tail} seq={seq} enqueue_handler_us={} projection_checks_us={} projection_layout_us={} enqueue_commit_us={} created={created} deleted={deleted}",
            handler.unwrap().duration_since(enqueued).as_micros(),
            projected
                .unwrap()
                .duration_since(handler.unwrap())
                .as_micros(),
            layout
                .unwrap()
                .duration_since(projected.unwrap())
                .as_micros(),
            total.as_micros()
        );
        assert!(
            total <= Duration::from_millis(budget_ms),
            "event→post-commit {total:?} exceeds {budget_ms}ms (messages={messages}, seq={seq}); not a native paint measurement"
        );
        if seq > 1 && !update_tail {
            assert_eq!(
                (created, deleted),
                (0, 0),
                "marker-only event must not rebuild transcript native nodes"
            );
        }
    }
    drop(engine);
}
