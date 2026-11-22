//! Opt-in, provider-free native S1 probe. This is measurement infrastructure,
//! not virtualization, a leak verdict, or native selection/paint acceptance.
mod driver;
mod fixture;
mod host;
mod metrics;

pub(crate) use host::Host;
#[cfg(test)]
mod interaction;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod windowing;

use std::{
    cell::RefCell,
    collections::VecDeque,
    io::{self, Write},
    process::ExitCode,
    rc::Rc,
    sync::{
        OnceLock,
        atomic::{AtomicBool, AtomicU8, Ordering},
    },
    time::{Duration, Instant},
};

use driver::{Action, Driver, Geometry};
use metrics::{MemorySample, Metrics, Phase};
use nsh_core::{element::ScrollEvent, prelude::*};
use octarium_domain::settings::locale::SupportedLocale;
use octarium_ui_message::{
    transcripts::Transcripts,
    view::transcript::{ReadingState, TranscriptContext, TranscriptProbe, transcript},
};
use octarium_ui_sessions::history_feedback::history_feedback;
use octarium_ui_theme::style;
use serde_json::json;

use crate::nsh::launch::ScrollMemoryOptions;

static OPTIONS: OnceLock<ScrollMemoryOptions> = OnceLock::new();
static HOST: OnceLock<Host> = OnceLock::new();
// 0 = interrupted/incomplete, 1 = protocol completed, 2 = failed/aborted.
static OUTCOME: AtomicU8 = AtomicU8::new(0);
static STOP_WATCHDOG: AtomicBool = AtomicBool::new(false);
// 1 = footprint ceiling, 2 = deadline, 3 = memory safety measurement unavailable.
static WATCHDOG_ABORT: AtomicU8 = AtomicU8::new(0);
const SAFETY_BYTES: u64 = 1024 * 1024 * 1024;

pub(crate) fn run(options: ScrollMemoryOptions, host: Host) -> ExitCode {
    if OPTIONS.set(options).is_err() || HOST.set(host).is_err() {
        eprintln!("scroll-memory startup may run only once");
        return ExitCode::FAILURE;
    }
    // Independent of the engine: an expensive first mount must not disable the
    // safety ceiling or deadline. Only this synthetic process is ever stopped.
    let watchdog = std::thread::spawn(move || {
        let started = Instant::now();
        while !STOP_WATCHDOG.load(Ordering::Acquire) {
            let reason = match metrics::sample_memory() {
                MemorySample::Available {
                    current_physical_footprint_bytes,
                    ..
                } if current_physical_footprint_bytes >= SAFETY_BYTES => 1,
                MemorySample::Unavailable { .. } => 3,
                _ if started.elapsed() >= Duration::from_secs(660) => 2,
                _ => 0,
            };
            if reason != 0 {
                WATCHDOG_ABORT.store(reason, Ordering::Release);
                OUTCOME.store(2, Ordering::Release);
                // Never acquire stdout/stderr locks on the safety path. The
                // engine or writer may be blocked; host shutdown is asynchronous.
                host.request_abort();
                for _ in 0..20 {
                    std::thread::sleep(Duration::from_millis(100));
                    if STOP_WATCHDOG.load(Ordering::Acquire) {
                        return;
                    }
                }
                // SAFETY: this terminates only the explicit synthetic process;
                // no user state or operation custody was opened by this entry.
                unsafe { libc::_exit(1) }
            }
            std::thread::sleep(Duration::from_millis(100));
        }
    });
    let result = host.run();
    STOP_WATCHDOG.store(true, Ordering::Release);
    let _ = watchdog.join();
    let abort = WATCHDOG_ABORT.load(Ordering::Acquire);
    if abort != 0 {
        let reason = match abort {
            1 => "1 GiB safety ceiling",
            2 => "watchdog deadline",
            _ => "memory safety measurement unavailable",
        };
        let _ = emit(json!({"event":"aborted", "reason":reason}));
    }
    if result == ExitCode::SUCCESS && OUTCOME.load(Ordering::Acquire) == 1 {
        ExitCode::SUCCESS
    } else {
        let _ = emit(
            json!({"event":"incomplete", "reason":"native run did not complete the protocol"}),
        );
        ExitCode::FAILURE
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize)]
struct RowScopes {
    live: u64,
    created: u64,
    disposed: u64,
}

impl RowScopes {
    fn mounted(self, expected: usize) -> bool {
        expected > 0
            && self.live > 0
            && self.live <= expected as u64
            && self.created >= self.live
            && self.created - self.live == self.disposed
    }

    fn released(self, expected: usize) -> bool {
        expected > 0 && self.live == 0 && self.created > 0 && self.disposed == self.created
    }
}

struct ProbeState {
    started: Instant,
    driver: Driver,
    metrics: Metrics,
    scopes: RowScopes,
    expected_rows: usize,
    geometry_changes: u64,
    observations: VecDeque<GeometryObservation>,
    content_layout: Option<(f32, f32)>,
    engine_size: Option<(f32, f32, f32)>,
    baseline: Option<RowScopes>,
    done: bool,
    tearing_down: bool,
}

// A fixed-size tail distinguishes engine extent, content-root layout and native
// feedback without retaining scroll histories or logging every offset change.
const OBSERVATION_LIMIT: usize = 32;

#[derive(serde::Serialize)]
struct GeometryObservation {
    elapsed_micros: u128,
    source: &'static str,
    content: f32,
    viewport: Option<f32>,
    width: f32,
    offset: Option<f32>,
}

impl ProbeState {
    fn record_geometry(&mut self, source: &'static str, geometry: Geometry) {
        self.record_observation(GeometryObservation {
            elapsed_micros: self.started.elapsed().as_micros(),
            source,
            content: geometry.content,
            viewport: Some(geometry.viewport),
            width: geometry.width,
            offset: Some(geometry.offset),
        });
    }

    fn record_observation(&mut self, observation: GeometryObservation) {
        if self.observations.len() == OBSERVATION_LIMIT {
            self.observations.pop_front();
        }
        self.observations.push_back(observation);
    }
}

/// A no-op outside the diagnostic root, even in feature-enabled product builds.
#[derive(Clone)]
struct Probe(Rc<RefCell<ProbeState>>);

impl Probe {
    fn observe_scroll(&self, event: &ScrollEvent) {
        let mut state = self.0.borrow_mut();
        let now = state.started.elapsed();
        let geometry = scroll_geometry(event);
        if state.driver.geometry().is_none_or(|old| {
            old.content != event.content_size.height.0
                || old.viewport != event.size.height.0
                || old.width != event.size.width.0
        }) {
            state.geometry_changes = state.geometry_changes.saturating_add(1);
            state.record_geometry("native_scroll", geometry);
        }
        state.driver.observe(geometry, now);
    }

    fn observe_content_layout(&self, bounds: &Bounds<Points>) {
        let mut state = self.0.borrow_mut();
        let size = (bounds.size.height.0, bounds.size.width.0);
        if state.content_layout == Some(size) {
            return;
        }
        state.content_layout = Some(size);
        let elapsed_micros = state.started.elapsed().as_micros();
        state.record_observation(GeometryObservation {
            elapsed_micros,
            source: "content_root_layout",
            content: size.0,
            viewport: None,
            width: size.1,
            offset: None,
        });
    }

    fn finish(&self, success: bool, reason: &'static str) {
        let mut state = self.0.borrow_mut();
        if state.done {
            return;
        }
        state.done = true;
        let written = state.metrics.summary().and_then(|()| emit(json!({
            "event":"protocol_result", "complete":success, "reason":reason,
            "row_scopes":state.scopes, "geometry_changes":state.geometry_changes,
            "driver":state.driver.diagnostics(),
            "recent_geometry":state.observations,
            "limitations":"row scopes are not native objects; no applied-command ACK watermark, heap-stack attribution, selection, physical-wheel, frame-time or leak acceptance"
        }))).is_ok();
        let outcome = if success && written { 1 } else { 2 };
        let _ = OUTCOME.compare_exchange(0, outcome, Ordering::AcqRel, Ordering::Acquire);
        drop(state);
        // This callback runs with the component owner entered. Both standalone
        // hosts route DesktopCommand::Quit to their own application lifecycle.
        nsh_core::element::desktop::quit();
    }
}

fn mount_row_probe(probe: Probe) {
    {
        let mut state = probe.0.borrow_mut();
        state.scopes.live += 1;
        state.scopes.created += 1;
        if state.scopes.created == 1 {
            let _ = emit(json!({
                "event":"stage", "stage":"first_row_scope_constructed",
                "elapsed_micros":state.started.elapsed().as_micros(),
                "rows":state.scopes.created,
                "limitations":"first recycled application scope constructed; native mount/layout/paint not complete"
            }));
        }
    }
    cleanup(move || {
        let mut state = probe.0.borrow_mut();
        state.scopes.live -= 1;
        state.scopes.disposed += 1;
    });
}

fn emit(value: serde_json::Value) -> io::Result<()> {
    let mut out = io::stdout().lock();
    serde_json::to_writer(&mut out, &value)?;
    out.write_all(b"\n")?;
    out.flush()
}

fn scroll_geometry(event: &ScrollEvent) -> Geometry {
    Geometry {
        offset: event.offset.y.0,
        content: event.content_size.height.0,
        viewport: event.size.height.0,
        width: event.size.width.0,
    }
}

fn stage(started: Instant, name: &'static str) -> io::Result<()> {
    emit(json!({
        "event":"stage", "stage":name,
        "elapsed_micros":started.elapsed().as_micros(),
        "memory":metrics::sample_memory()
    }))
}

#[component]
fn ScrollMemory() -> impl IntoElement {
    let started = Instant::now();
    nsh_core::element::set_tokens(style::tokens());
    let options = OPTIONS.get().expect("explicit diagnostic startup");
    let fixture = fixture::build(options.messages).expect("validated diagnostic options");
    let fixture_recorded = stage(started, "fixture_built");
    let mut projector = Transcripts::default();
    projector.set_locale(SupportedLocale::EnUs);
    let projected = projector.project(&fixture.service, &fixture.snapshot);
    let counts = metrics::projected_counts(&projected);
    let projection_recorded = stage(started, "transcript_projected");
    let captured = (
        fixture.snapshot.key.clone(),
        Some(1),
        projected.first().map(|row| row.id.namespace()),
    );
    let probe = Probe(Rc::new(RefCell::new(ProbeState {
        started,
        driver: Driver::new(options.cycles),
        metrics: Metrics::new(fixture.stats, counts, started),
        scopes: RowScopes::default(),
        expected_rows: counts.rows,
        geometry_changes: 0,
        observations: VecDeque::with_capacity(OBSERVATION_LIMIT),
        content_layout: None,
        engine_size: None,
        baseline: None,
        done: false,
        tearing_down: false,
    })));
    // Keep the real source and retained projector alive throughout S1. Mounted
    // reader disposal below is deliberately measured separately from source data.
    cleanup(move || {
        drop(projector);
        drop(fixture);
    });
    let visible = signal(true);
    let scroll_ref = element_ref();
    let initial_geometry = probe.clone();
    nsh_core::element::watch_scroll(
        move || scroll_ref.node(),
        move |event| {
            let mut state = initial_geometry.0.borrow_mut();
            let now = state.started.elapsed();
            let geometry = scroll_geometry(event);
            let size = (geometry.content, geometry.viewport, geometry.width);
            if state.engine_size != Some(size) {
                state.record_geometry("engine_scroll", geometry);
                state.engine_size = Some(size);
            }
            state.driver.observe_layout(geometry, now);
        },
    );
    let startup = emit(json!({
        "event":"configuration", "schema":"octarium-scroll-memory-s1-v1",
        "host":HOST.get().expect("explicit diagnostic host").name(),
        "messages":options.messages, "measured_cycles":options.cycles, "warmup_cycles":2,
        "viewport_points":[1180,780], "font":"Helvetica Neue", "locale":"en-US",
        "theme":"Modern adaptive tokens; pin OS appearance externally",
        "steps_per_leg":8, "minimum_stable_feedback_ms":250, "safety_physical_bytes":SAFETY_BYTES,
        "feedback_evidence":"post-request target observations only; no applied-command watermark; delayed same-target callbacks cannot be excluded",
        "quiescence_limit":"fixed revisions + fresh scroll feedback stable for 250 ms; warm-up content sizing may refine, measured sizes frozen; native queues/frame idle not observable"
    })).and_then(|()| probe.0.borrow_mut().metrics.sample(Phase::Startup, 0));
    if startup.is_err() || fixture_recorded.is_err() || projection_recorded.is_err() {
        probe.finish(false, "metrics output unavailable");
    }
    let ticking = probe.clone();
    set_interval(Duration::from_millis(50), move || {
        if WATCHDOG_ABORT.load(Ordering::Acquire) != 0 {
            // Runtime context is available here, unlike on the safety thread.
            // Do not lock stdout on this path: output may be blocked.
            nsh_core::element::desktop::quit();
            return;
        }
        if ticking.0.borrow().done {
            return;
        }
        if ticking.0.borrow().tearing_down {
            let released = {
                let state = ticking.0.borrow();
                state.scopes.released(state.expected_rows)
            };
            if released {
                ticking.finish(
                    true,
                    "S1 observation canary completed; recycled row scopes conserved and disposed",
                );
            } else {
                ticking.finish(false, "reading row scopes remained after disposal");
            }
            return;
        }
        let action = {
            let mut state = ticking.0.borrow_mut();
            let now = state.started.elapsed();
            let before = state.driver.matched_observations;
            let action = state.driver.tick(now);
            // Fresh matching native observations, not command-application ACKs.
            if state.driver.matched_observations != before {
                state.metrics.matched_observation();
            }
            action
        };
        match action {
            Action::Wait => {}
            Action::Scroll(y) => {
                ticking.0.borrow_mut().metrics.command();
                scroll_ref.scroll_to(
                    Point {
                        x: Points(0.0),
                        y: Points(y),
                    },
                    false,
                );
            }
            Action::Cycle { index, warmup } => {
                let mut state = ticking.0.borrow_mut();
                let scopes = state.scopes;
                let stable = scopes.mounted(state.expected_rows);
                if !warmup && state.baseline.is_none() {
                    state.baseline = Some(scopes);
                }
                let written = state.metrics.sample(if warmup {Phase::Warmup} else {Phase::Measured}, index)
                    .and_then(|()| emit(json!({"event":"row_scopes", "cycle":index, "warmup":warmup,
                        "counts":scopes, "commands":state.driver.commands, "matched_observations":state.driver.matched_observations,
                        "geometry":state.driver.geometry(), "geometry_changes":state.geometry_changes})));
                drop(state);
                if !stable {
                    ticking.finish(false, "recycled row scope conservation not observed");
                } else if written.is_err() {
                    ticking.finish(false, "metrics output unavailable");
                }
            }
            Action::Complete => {
                ticking.0.borrow_mut().tearing_down = true;
                visible.set(false);
            }
            Action::Fail(reason) => ticking.finish(false, reason),
        }
    });
    view()
        .flex_col()
        .w_full()
        .h_full()
        .min_h(px(0.0))
        .font_family("Helvetica Neue")
        .bg(style::color(style::ColorRole::Pane))
        .text_color(style::color(style::ColorRole::Text))
        .child(each(
            move || {
                if visible.get() {
                    vec![true]
                } else {
                    Vec::new()
                }
            },
            |value| *value,
            move |_, _| {
                let rows = computed({
                    let projected = projected.clone();
                    move || projected.as_ref().clone()
                });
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
                let reading = ReadingState::new(scroll_ref);
                // Paused start: layout callbacks must not fight the protocol.
                reading.set_follow(captured.clone(), false);
                let scrolling = probe.clone();
                let layout = probe.clone();
                let row = probe.clone();
                transcript(
                    captured.clone(),
                    TranscriptContext {
                        active: None,
                        source,
                        rows,
                        reading,
                        paging: None,
                        message_navigation: None,
                        inset: computed(|| style::space::LG),
                        copy: copy.read_only(),
                        probe: Some(TranscriptProbe {
                            scroll: Rc::new(move |event| scrolling.observe_scroll(event)),
                            content_layout: Rc::new(move |bounds| {
                                layout.observe_content_layout(bounds)
                            }),
                            mount_row: Rc::new(move || mount_row_probe(row.clone())),
                        }),
                    },
                    history_feedback,
                )
            },
        ))
}
