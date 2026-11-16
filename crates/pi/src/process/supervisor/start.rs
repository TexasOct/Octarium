use std::{
    path::Path,
    process::{Command, Stdio},
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicUsize, Ordering},
        mpsc,
    },
    thread,
};

use anyhow::{Context as _, Result};
use serde_json::Value;

use super::{
    super::{
        lifecycle::RuntimeStartError, liveness_bridge::LivenessBridge, transport::set_nonblocking,
    },
    CHANNEL_CAPACITY, ExitReport, MAX_RUNTIME_SLOTS, ProcessControl, RuntimeHandle,
    RuntimeSupervisor, RuntimeWorker, StoppingRuntime, stdio,
    worker::run_process_worker,
};
use crate::domain::SessionId;

impl RuntimeSupervisor {
    pub fn start(
        &mut self,
        session_id: SessionId,
        workspace: &Path,
        session_root: &Path,
        session_file: Option<&Path>,
    ) -> Result<u64> {
        self.start_selected(
            session_id,
            workspace,
            session_root,
            session_file,
            &Default::default(),
        )
    }

    pub fn start_selected(
        &mut self,
        session_id: SessionId,
        workspace: &Path,
        session_root: &Path,
        session_file: Option<&Path>,
        selection: &crate::pi::history::saved::RecordedSelection,
    ) -> Result<u64> {
        let identity = self
            .next_session_identity
            .take()
            .filter(|(id, _)| id == &session_id)
            .map(|(_, context)| context);
        self.retire_exited(&session_id);
        self.reap_stopping();
        if let Some(handle) = self.stopping.get(&session_id) {
            return Err(RuntimeStartError::Stopping {
                session_id,
                generation: handle.generation,
            }
            .into());
        }
        if let Some(handle) = self.runtimes.get(&session_id) {
            if handle.worker.finished_without_consuming() {
                return Err(RuntimeStartError::Stopping {
                    session_id,
                    generation: handle.generation,
                }
                .into());
            }
            return Ok(handle.generation);
        }

        // Capacity failure must not erase a completion still owed to an
        // existing session. Only a successful replacement supersedes it.
        let occupied = self.runtimes.len() + self.stopping.len() + self.completions.len()
            - usize::from(self.completions.contains_key(&session_id));
        if occupied >= MAX_RUNTIME_SLOTS {
            return Err(RuntimeStartError::Capacity {
                capacity: MAX_RUNTIME_SLOTS,
            }
            .into());
        }
        if let Some(session_file) = session_file {
            let actual = crate::pi::history::index::session_file_identity(session_file)?;
            let Some(actual) = actual else {
                anyhow::bail!(
                    "Pi session file has no valid session identity: {}",
                    session_file.display()
                );
            };
            let _ = actual; // Native identity is confirmed by get_state, never by the local key.
        }

        let generation = self.generations.get(&session_id).copied().unwrap_or(0) + 1;
        self.generations.insert(session_id.clone(), generation);
        let mut events = self.event_tx.clone();
        if let Some(identity) = identity {
            events.producer = events.producer.with_session_identity(&identity);
        }

        if self.liveness_bridge.is_none() {
            self.liveness_bridge = Some(Arc::new(
                LivenessBridge::create()
                    .context("failed to prepare Pi session liveness")
                    .map_err(|error| {
                        super::super::lifecycle::RuntimeStartPhaseError::wrap(error, "bridge", "io")
                    })?,
            ));
        }
        let liveness_bridge = Arc::clone(self.liveness_bridge.as_ref().expect("prepared bridge"));
        let mut cached_versions = None;
        let mut command = if self.shared_runtime {
            #[cfg(test)]
            let resolved = if let Some(resolved) = &self.resolved_runtime {
                Ok(resolved)
            } else {
                crate::runtime::shared()
            };
            #[cfg(not(test))]
            let resolved = crate::runtime::shared();
            let resolved = resolved.map_err(anyhow::Error::msg).map_err(|error| {
                super::super::lifecycle::RuntimeStartPhaseError::wrap(error, "resolve", "unknown")
            })?;
            cached_versions = Some((
                octarium_logging::is_valid_version(&resolved.node_version)
                    .then_some(resolved.node_version.clone()),
                octarium_logging::is_valid_version(&resolved.pi_version)
                    .then_some(resolved.pi_version.clone()),
            ));
            // Pi loads Octarium through its public extension entrypoint. No
            // module-loader hooks or producer source transformation is installed.
            let mut command = Command::new(&resolved.node);
            command.arg(&resolved.entrypoint);
            command
        } else {
            Command::new(&self.pi_path)
        };
        command
            .arg("--mode")
            .arg("rpc")
            .arg("--session-dir")
            .arg(session_root)
            .current_dir(workspace)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        command.arg("--extension").arg(liveness_bridge.path());
        if let Some(session_file) = session_file {
            command.arg("--session").arg(session_file);
        }
        if let Some(model) = &selection.model {
            command
                .arg("--provider")
                .arg(&model.provider)
                .arg("--model")
                .arg(&model.id);
        }
        if let Some(thinking) = &selection.thinking {
            command.arg("--thinking").arg(thinking.as_str());
        }

        let mut child = command
            .spawn()
            .with_context(|| {
                format!(
                    "failed to start Pi RPC from {}",
                    self.pi_path.to_string_lossy()
                )
            })
            .map_err(|error| {
                super::super::lifecycle::RuntimeStartPhaseError::wrap(error, "spawn", "io")
            })?;
        if let Some(logger) = &events.logger {
            let context = events.producer.context(logger, &session_id.0, generation);
            let outcome = logger.emit(&crate::instrumentation::PROCESS_SPAWNED, &context, |f| {
                f.unsigned("child_pid", child.id() as u64);
                f.label(
                    "launch_source",
                    if self.shared_runtime {
                        "shared_runtime"
                    } else {
                        "explicit_executable"
                    },
                );
                if let Some((node, pi)) = &cached_versions {
                    if let Some(node) = node {
                        f.version("node_version", node);
                    }
                    if let Some(pi) = pi {
                        f.version("pi_version", pi);
                    }
                }
            });
            #[cfg(test)]
            events.observe_emission("runtime.process.spawned", context, outcome);
            #[cfg(not(test))]
            let _ = outcome;
        }
        let stdin = child
            .stdin
            .take()
            .context("Pi RPC stdin was not available")
            .map_err(|error| {
                super::super::lifecycle::RuntimeStartPhaseError::wrap(error, "pipe_setup", "io")
            })?;
        let stdout = child
            .stdout
            .take()
            .context("Pi RPC stdout was not available")
            .map_err(|error| {
                super::super::lifecycle::RuntimeStartPhaseError::wrap(error, "pipe_setup", "io")
            })?;
        let stderr = child
            .stderr
            .take()
            .context("Pi RPC stderr was not available")
            .map_err(|error| {
                super::super::lifecycle::RuntimeStartPhaseError::wrap(error, "pipe_setup", "io")
            })?;
        // Nonblocking Unix pipes let readers finish after reap even if an
        // unrelated descendant inherited their write ends. Never close an
        // fd from another thread to try to interrupt a blocked read.
        #[cfg(unix)]
        if let Err(error) = set_nonblocking(&stdin)
            .and_then(|()| set_nonblocking(&stdout))
            .and_then(|()| set_nonblocking(&stderr))
        {
            // A failed pipe setup still owns a spawned process. Reserve this
            // session until its kill/reap worker confirms exit. Otherwise
            // repeated failed starts could create unbounded detached workers.
            let (control_tx, control_rx) = mpsc::channel();
            let (done_tx, done_rx) = mpsc::channel();
            let reaped = Arc::new(AtomicBool::new(false));
            let worker_reaped = Arc::clone(&reaped);
            let process_logger = events.logger.clone();
            let worker_events = events.clone();
            let process_context = process_logger
                .as_ref()
                .map(|logger| events.producer.context(logger, &session_id.0, generation));
            let worker = thread::spawn(move || {
                let _liveness_bridge = liveness_bridge;
                let report = run_process_worker(&mut child, &control_rx);
                if let (Some(logger), Some(context)) = (&process_logger, &process_context) {
                    logger.emit(&crate::instrumentation::PROCESS_EXITED, context, |f| {
                        f.boolean("forced", matches!(report, ExitReport::Killed { .. }));
                        f.boolean("has_exit_code", report.code().is_some());
                        if let Some(code) = report.code() {
                            f.unsigned("exit_code_magnitude", code.unsigned_abs() as u64);
                            f.boolean("exit_code_negative", code < 0);
                        }
                    });
                }
                let _ = done_tx.send(report);
                worker_reaped.store(true, Ordering::Release);
                // A reader may be parked on a full queue. Reaping is the event
                // that lets it abandon its undeliverable tail.
                worker_events.wake_producers();
            });
            let _ = control_tx.send(ProcessControl::Kill);
            self.stopping.insert(
                session_id,
                StoppingRuntime {
                    generation,
                    events: events.clone(),
                    deliver_exit: false,
                    control_tx,
                    worker: RuntimeWorker {
                        done_rx,
                        report: None,
                        reaped,
                        dropped_output: Arc::new(AtomicUsize::new(0)),
                        handle: Some(worker),
                        readers: Vec::new(),
                        writer: None,
                    },
                },
            );
            return Err(error)
                .context("failed to configure Pi RPC pipes")
                .map_err(|error| {
                    super::super::lifecycle::RuntimeStartPhaseError::wrap(error, "pipe_setup", "io")
                });
        }
        let (command_tx, command_rx) = mpsc::sync_channel::<Value>(CHANNEL_CAPACITY);

        // The writer owns stdin, so dropping the last command sender closes Pi's
        // input, which is Pi's documented request to dispose its runtime and exit.
        let reader_reaped = Arc::new(AtomicBool::new(false));
        // Resumed history may return image records before any new prompt is written.
        let image_records = Arc::new(AtomicBool::new(session_file.is_some()));
        let dropped_output = Arc::new(AtomicUsize::new(0));

        let pipes = stdio::PipeContext {
            reaped: Arc::clone(&reader_reaped),
            events: events.clone(),
            session_id: session_id.clone(),
            generation,
            image_records: Arc::clone(&image_records),
            dropped_output: Arc::clone(&dropped_output),
        };
        let writer = stdio::spawn_writer(stdin, command_rx, pipes.clone());
        let stdout_reader = stdio::spawn_stdout_reader(stdout, pipes.clone());
        let stderr_reader = stdio::spawn_stderr_reader(stderr, pipes);

        let (control_tx, control_rx) = mpsc::channel::<ProcessControl>();
        let (done_tx, done_rx) = mpsc::channel::<ExitReport>();
        let reaped = Arc::new(AtomicBool::new(false));
        let worker_reaped = Arc::clone(&reaped);
        let worker_reader_reaped = Arc::clone(&reader_reaped);
        let process_logger = events.logger.clone();
        let worker_events = events.clone();
        let process_context = process_logger
            .as_ref()
            .map(|logger| events.producer.context(logger, &session_id.0, generation));
        let worker = thread::spawn(move || {
            let _liveness_bridge = liveness_bridge;
            let report = run_process_worker(&mut child, &control_rx);
            if let (Some(logger), Some(context)) = (&process_logger, &process_context) {
                logger.emit(&crate::instrumentation::PROCESS_EXITED, context, |f| {
                    f.boolean("forced", matches!(report, ExitReport::Killed { .. }));
                    f.boolean("has_exit_code", report.code().is_some());
                    if let Some(code) = report.code() {
                        f.unsigned("exit_code_magnitude", code.unsigned_abs() as u64);
                        f.boolean("exit_code_negative", code < 0);
                    }
                });
            }
            // The process owner and stop result cannot wait for the UI queue.
            let _ = done_tx.send(report);
            worker_reaped.store(true, Ordering::Release);
            worker_reader_reaped.store(true, Ordering::Release);
            // A reader may be parked on a full queue; reaping releases it so the
            // abort predicate can abandon undeliverable output.
            worker_events.wake_producers();
        });

        self.completions.remove(&session_id);
        self.runtimes.insert(
            session_id,
            RuntimeHandle {
                generation,
                events,
                command_tx,
                command_capacity: CHANNEL_CAPACITY,
                control_tx,
                worker: RuntimeWorker {
                    done_rx,
                    report: None,
                    reaped,
                    dropped_output,
                    handle: Some(worker),
                    readers: vec![stdout_reader, stderr_reader],
                    writer: Some(writer),
                },
            },
        );
        Ok(generation)
    }
}
