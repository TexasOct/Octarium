//! Workspace-scoped, read-only Git status. A subscription is not a Git job.
use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    thread,
    time::Duration,
};

use octarium_api::{
    WorkspaceKey,
    observe::{Control, Cursor, GitScope, Interest, Open},
};
use octarium_protocol::{FrameKind, OperationRequest};
use octarium_wire::{
    error::{WireBackendError, WireErrorCode},
    lifecycle::{WireResync, WireSubscriptionEvent, WireSubscriptionEventBody},
    observe::{WireBaseline, WireChange, WireControl, WireDelivery, WireEvent, WireGitOverview},
};

use super::StreamRegistry;
use crate::{
    backend::state::DaemonState,
    ipc::control::writer::{CloseReason, PreparedPayload, Writer},
};

pub(super) fn open(
    state: &Arc<DaemonState>,
    origin: u64,
    request: OperationRequest,
    writer: &Writer,
    streams: &StreamRegistry,
) {
    let id = request.id;
    if id.backend != state.info().backend_id || id.epoch != state.info().epoch {
        return writer.send_failed(
            id,
            WireBackendError::new(
                WireErrorCode::StaleEpoch,
                "Git overview names a different daemon",
            ),
        );
    }
    let admitted = (|| {
        let wire: WireControl = serde_json::from_value(request.arguments)
            .map_err(|_| WireBackendError::invalid("invalid Git overview control"))?;
        let Control::Open(open) = Control::try_from(wire)? else {
            return Err(WireBackendError::invalid("expected Git overview Open"));
        };
        let Interest::GitOverview {
            workspace,
            scope: GitScope::Workspace,
        } = &open.interest
        else {
            return Err(WireBackendError::invalid(
                "expected workspace-scoped Git overview",
            ));
        };
        if open.request.sequence != id.sequence {
            return Err(WireBackendError::invalid(
                "invalid Git overview request identity",
            ));
        }
        let _admission = state.workspace_operation()?;
        let generation = state.with_detail_source(origin, workspace, None, |backend, grant| {
            if backend.identity() != open.stream.service {
                return Err(WireBackendError::new(
                    WireErrorCode::StaleService,
                    "Git overview names a different workspace service",
                ));
            }
            Ok(grant)
        })?;
        Ok((workspace.clone(), generation, open))
    })();
    let (workspace, generation, open) = match admitted {
        Ok(value) => value,
        Err(error) => return writer.send_failed(id, error),
    };
    let subscription = open.stream.subscription.0.get();
    let stop = Arc::new(AtomicBool::new(false));
    if streams.reserve(subscription, stop.clone()).is_err() {
        return writer.send_failed(
            id,
            WireBackendError::new(WireErrorCode::Backpressure, "Git overview slot unavailable"),
        );
    }
    let (start, accepted) = mpsc::channel();
    let producer = Producer {
        state: state.clone(),
        writer: writer.clone(),
        origin,
        workspace,
        generation,
        open,
        stop: stop.clone(),
    };
    let slots = streams.clone();
    if thread::Builder::new()
        .name("daemon-git-overview".into())
        .spawn(move || {
            if accepted.recv().is_ok() {
                producer.run(&slots);
            }
            slots.remove_if_same(subscription, &producer.stop);
        })
        .is_err()
    {
        streams.remove(subscription);
        return writer.send_failed(
            id,
            WireBackendError::new(
                WireErrorCode::WorkerFailed,
                "cannot start Git overview observer",
            ),
        );
    }
    if writer.deliver_completed(id, subscription) {
        let _ = start.send(());
    }
}

struct Producer {
    state: Arc<DaemonState>,
    writer: Writer,
    origin: u64,
    workspace: WorkspaceKey,
    generation: u64,
    open: Open,
    stop: Arc<AtomicBool>,
}

impl Producer {
    fn subscription(&self) -> u64 {
        self.open.stream.subscription.0.get()
    }

    fn with_slot<T>(&self, slots: &StreamRegistry, run: impl FnOnce() -> T) -> Option<T> {
        slots.with_matching(self.subscription(), &self.stop, run)
    }

    fn current<T>(&self, run: impl FnOnce() -> T) -> Result<T, WireBackendError> {
        self.state
            .files
            .with_current_scope(self.origin, &self.workspace, self.generation, run)
            .ok_or_else(|| {
                WireBackendError::new(WireErrorCode::NotOpen, "Git overview workspace lease ended")
            })
    }

    fn run(&self, slots: &StreamRegistry) {
        let mut revision = 0;
        if let Err(error) = self.produce(slots, &mut revision) {
            let frame = self.writer.prepare_payload(
                FrameKind::Resync,
                WireResync {
                    subscription: self.subscription(),
                    revision,
                    reason: error.detail,
                },
            );
            // A terminal barrier belongs only to the original subscription,
            // even when the workspace lease is already gone.
            let queued = self.with_slot(slots, || match frame {
                Ok(PreparedPayload::Frame(frame)) => self.writer.try_enqueue_guarded(frame),
                _ => false,
            });
            if queued == Some(false) {
                self.writer.close(CloseReason::SubscriptionLoss);
            }
        }
    }

    fn produce(&self, slots: &StreamRegistry, revision: &mut u64) -> Result<(), WireBackendError> {
        let hold = {
            let _admission = self.state.workspace_operation()?;
            // Register before an archive/registry transition can start. Keep
            // the hold until the source (including its watcher) is dropped.
            self.current(|| self.state.git.overviews.hold(&self.workspace))??
        };
        let _hold = hold;
        let root = self.state.file_workspace_root(&self.workspace)?;
        self.current(|| ())?;
        let source = self.state.git.overviews.subscribe(&self.workspace, &root)?;
        let mut sent = None;
        while !self.stop.load(Ordering::Acquire) && !self.writer.is_closed() {
            self.current(|| ())?;
            if let Some(value) = source.sample()?
                && !sent
                    .as_ref()
                    .is_some_and(|before| Arc::ptr_eq(before, &value))
            {
                let next = revision
                    .checked_add(1)
                    .ok_or_else(|| WireBackendError::invalid("Git overview revision exhausted"))?;
                let value_wire = WireGitOverview::try_from(value.as_ref())?;
                let delivery = if *revision == 0 {
                    WireDelivery::Baseline {
                        opened: (&self.open.request).into(),
                        cursor: Cursor(next),
                        value: Box::new(WireBaseline::GitOverview(value_wire)),
                    }
                } else {
                    WireDelivery::Change {
                        base: Cursor(*revision),
                        cursor: Cursor(next),
                        value: Box::new(WireChange::GitOverview(value_wire)),
                    }
                };
                self.writer.send_guarded_event(
                    WireSubscriptionEvent {
                        subscription: self.subscription(),
                        revision: next,
                        event: WireSubscriptionEventBody::GitOverviewObservation {
                            observation: Box::new(WireEvent {
                                stream: (&self.open.stream).into(),
                                interest: (&self.open.interest).try_into()?,
                                delivery,
                            }),
                        },
                    },
                    |frame| {
                        let mut frame = frame;
                        let deadline = std::time::Instant::now() + Duration::from_millis(20);
                        loop {
                            let result = self
                                .with_slot(slots, || {
                                    self.current(|| {
                                        self.writer.try_enqueue_guarded_or_return(frame)
                                    })
                                })
                                .ok_or_else(|| {
                                    WireBackendError::new(
                                        WireErrorCode::NotOpen,
                                        "Git overview closed",
                                    )
                                })??;
                            match result {
                                Ok(()) => return Ok(()),
                                Err(unsent)
                                    if std::time::Instant::now() < deadline
                                        && !self.writer.is_closed() =>
                                {
                                    frame = unsent
                                }
                                Err(_) => {
                                    return Err(WireBackendError::new(
                                        WireErrorCode::Backpressure,
                                        "Git overview could not deliver an update",
                                    ));
                                }
                            }
                            thread::sleep(Duration::from_millis(2));
                        }
                    },
                )?;
                *revision = next;
                sent = Some(value);
            }
            // Inspect in-process watcher mail and advance lease lifetime. No
            // Git command or filesystem enumeration runs on an idle tick.
            thread::sleep(Duration::from_millis(40));
        }
        Ok(())
    }
}
