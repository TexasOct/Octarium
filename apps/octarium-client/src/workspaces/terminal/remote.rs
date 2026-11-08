//! Client VT state only. The daemon owns the PTY, process and agent adapter.
//! Dropping this observer stops reading; only explicit shutdown closes the PTY.
use super::*;
use crate::{PtySize, PtyStatus, RemotePty};

#[cfg(test)]
mod tests;

type AgentSnapshot = octarium_api::terminal_agents::TerminalAgentSnapshot;

pub(super) struct Observer {
    detached: Arc<AtomicBool>,
    agent: Arc<Mutex<Option<Arc<AgentSnapshot>>>>,
}
impl Observer {
    pub(super) fn detach(&self) {
        self.detached.store(true, Ordering::Release);
    }
    pub(super) fn agent_snapshot(&self) -> Option<Arc<AgentSnapshot>> {
        self.agent.lock().unwrap().clone()
    }
}
pub(super) fn size_on_wire(size: TerminalSize) -> PtySize {
    PtySize {
        rows: size.rows,
        columns: size.columns,
        pixel_width: size.columns.saturating_mul(size.cell_width),
        pixel_height: size.rows.saturating_mul(size.cell_height),
    }
}
impl TerminalRuntime {
    /// Called on the spawn executor, never on GPUI's foreground thread.
    pub(super) fn observe_remote(
        remote: RemotePty,
        logger: Option<octarium_logging::Logger>,
        context: octarium_logging::LogContext,
    ) -> anyhow::Result<Arc<Self>> {
        let size = TerminalSize::default();
        let (queue, receive) = mpsc::sync_channel(8);
        let (wake, mut readiness) = wait::channel()?;
        let input = InputSender { queue, wake };
        let state = Arc::new(State {
            logger,
            log_context: context,
            cleanup_logged: AtomicBool::new(false),
            dirty: AtomicBool::new(true),
            closing: AtomicBool::new(false),
            title: Mutex::new(String::new()),
            error: Mutex::new(None),
            exited: AtomicBool::new(false),
            exit_code: Mutex::new(None),
            size: Mutex::new(size),
            colors: Mutex::new([
                Rgb {
                    r: 220,
                    g: 220,
                    b: 220,
                },
                Rgb {
                    r: 20,
                    g: 20,
                    b: 20,
                },
            ]),
        });
        let replies = Arc::new(Mutex::new(Vec::new()));
        let events = || TerminalEvents {
            state: state.clone(),
            replies: ReplySink::Buffered(replies.clone()),
        };
        let term = Arc::new(Mutex::new(Term::new(Config::default(), &size, events())));
        let detached = Arc::new(AtomicBool::new(false));
        let agent = Arc::new(Mutex::new(None));
        let observer = Observer {
            detached: detached.clone(),
            agent: agent.clone(),
        };
        let worker_state = state.clone();
        let worker_term = term.clone();
        let worker_replies = replies.clone();
        let worker = thread::Builder::new()
            .name(format!("terminal-observer-{}", remote.id()))
            .spawn(move || {
                let run = || -> Result<(), String> {
                    let mut parser: Processor = Processor::new();
                    let mut cursor = remote.mapped_cursor();
                    let mut fresh_parser = true;
                    let mut close_sent = false;
                    loop {
                        if detached.load(Ordering::Acquire) {
                            return Ok(());
                        }
                        if worker_state.closing.load(Ordering::Acquire) && !close_sent {
                            // A failed close has an uncertain outcome. Do not replay it.
                            close_sent = true;
                            remote.close().map_err(|e| e.to_string())?;
                        }
                        if !close_sent {
                            for _ in 0..8 {
                                match receive.try_recv() {
                                    Ok(Input::Write(bytes)) => {
                                        for chunk in bytes.chunks(16 * 1024) {
                                            if detached.load(Ordering::Acquire) {
                                                return Ok(());
                                            }
                                            if worker_state.closing.load(Ordering::Acquire) {
                                                break;
                                            }
                                            remote.write(chunk).map_err(|e| e.to_string())?;
                                        }
                                    }
                                    Ok(Input::Resize(size)) => {
                                        remote
                                            .resize(size_on_wire(size))
                                            .map_err(|e| e.to_string())?;
                                        *worker_state.size.lock().unwrap() = size;
                                        worker_term.lock().unwrap().resize(size);
                                        worker_state.dirty.store(true, Ordering::Release);
                                    }
                                    Err(mpsc::TryRecvError::Empty) => break,
                                    Err(mpsc::TryRecvError::Disconnected) => return Ok(()),
                                }
                            }
                        }
                        let output = remote.read(cursor).map_err(|e| e.to_string())?;
                        if let Some(snapshot) = output.agent {
                            let snapshot = Arc::new(snapshot.to_api().map_err(|e| e.to_string())?);
                            let mut current = agent.lock().unwrap();
                            if current.as_ref() != Some(&snapshot) {
                                *current = Some(snapshot);
                                worker_state.dirty.store(true, Ordering::Release);
                            }
                        }
                        if output.gap {
                            // Never feed a discontinuous byte stream into the old parser.
                            let size = *worker_state.size.lock().unwrap();
                            *worker_term.lock().unwrap() = Term::new(
                                Config::default(),
                                &size,
                                TerminalEvents {
                                    state: worker_state.clone(),
                                    replies: ReplySink::Buffered(worker_replies.clone()),
                                },
                            );
                            parser = Processor::new();
                            fresh_parser = true;
                            if let Some(logger) = &worker_state.logger {
                                logger.emit(
                                    &crate::instrumentation::TERMINAL_REPLAY_RESET,
                                    &worker_state.log_context,
                                    |fields| {
                                        fields.unsigned("first", output.first);
                                    },
                                );
                            }
                            worker_state.dirty.store(true, Ordering::Release);
                        }
                        if fresh_parser {
                            parser
                                .advance(&mut *worker_term.lock().unwrap(), &output.replay_prelude);
                            fresh_parser = false;
                            worker_state.dirty.store(true, Ordering::Release);
                        }
                        cursor = output.next;
                        if !output.bytes.is_empty() {
                            // Drain replies outside the terminal lock and between bounded
                            // parse turns; the parser never feeds its own input channel.
                            for chunk in output.bytes.chunks(256) {
                                parser.advance(&mut *worker_term.lock().unwrap(), chunk);
                                let replies = std::mem::take(&mut *worker_replies.lock().unwrap());
                                if !close_sent && !worker_state.closing.load(Ordering::Acquire) {
                                    for reply in replies.chunks(16 * 1024) {
                                        if detached.load(Ordering::Acquire) {
                                            return Ok(());
                                        }
                                        remote.write(reply).map_err(|e| e.to_string())?;
                                    }
                                }
                            }
                            worker_state.dirty.store(true, Ordering::Release);
                        }
                        match output.status {
                            PtyStatus::Exited { code } if output.bytes.is_empty() => {
                                // Exit status is independent of buffered output. Drain through
                                // an empty read before publishing completion to the view.
                                *worker_state.exit_code.lock().unwrap() = Some(code);
                                worker_state.exited.store(true, Ordering::Release);
                                worker_state.dirty.store(true, Ordering::Release);
                                return Ok(());
                            }
                            PtyStatus::Exited { .. } => continue,
                            PtyStatus::Failed { detail } => return Err(detail),
                            PtyStatus::Starting | PtyStatus::Running => {}
                        }
                        if output.bytes.len() < 64 * 1024 {
                            readiness
                                .wait(
                                    #[cfg(unix)]
                                    -1,
                                    false,
                                    false,
                                    Instant::now() + Duration::from_millis(20),
                                )
                                .map_err(|e| e.to_string())?;
                        }
                    }
                };
                let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(run))
                    .unwrap_or_else(|_| Err("Terminal observer worker panicked".into()));
                if let Err(error) = result {
                    *worker_state.error.lock().unwrap() = Some(error);
                    worker_state.dirty.store(true, Ordering::Release);
                }
            })?;
        Ok(Arc::new(Self {
            term,
            state,
            input,
            worker: Mutex::new(Some(worker)),
            remote_observer: Some(observer),
        }))
    }
}
