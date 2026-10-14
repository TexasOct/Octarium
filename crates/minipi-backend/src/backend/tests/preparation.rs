//! Preparation failure preserves the original work; successful preparation
//! records its own mutations without reacquiring a contended runtime mutex.
use super::{
    Command, ErrorCode, Harness, RequestPoll, admit_test_prompt, editor_arrival, harness,
    local_catalog, open_and_attach, public_snapshot,
};
use minipi_api::{Backend, CommandResult};
use std::sync::{Arc, mpsc};
use std::time::Duration;

#[test]
fn final_captured_registry_removal_after_original_stop_and_client_ack() {
    use crate::persistence::{
        CapturedClientWorkspaceRemoval, ClientNavigation, ClientPreferenceCoordinator,
        ClientPreferenceStore, ClientWorkspaceRemoval, SplitStorePaths,
    };
    use crate::workspaces::CapturedRegistryRemoval;
    for mutation in ["unchanged", "replacement", "aba", "deadline"] {
        let mut h = harness();
        let live = open_and_attach(&mut h, "late-original-live");
        let preparation = super::exact_preparation(&mut h);
        super::exact_approve(&mut h, &preparation);
        let deadline = std::time::Instant::now() + Duration::from_secs(2);
        let commit = h
            .backend
            .command(Command::CommitWorkspaceRelease {
                token: preparation.token.clone(),
            })
            .unwrap();
        h.worker.inner.run_once();
        h.drain_runtime();
        h.worker.inner.pump();
        let RequestPoll::Ready(Ok(CommandResult::Applied {
            revision: original_commit_revision,
        })) = commit.try_poll().unwrap()
        else {
            panic!("original commit must be applied");
        };
        let query = h
            .backend
            .query(minipi_api::Query::WorkspaceReleaseProgress {
                token: preparation.token.clone(),
            })
            .unwrap();
        h.worker.inner.run_once();
        let RequestPoll::Ready(Ok(minipi_api::QueryResult::ReleaseProgress(progress))) =
            query.try_poll().unwrap()
        else {
            panic!("original release must settle");
        };
        assert!(progress.pending.is_empty());
        assert!(progress.failures.is_empty());
        assert_eq!(progress.released, preparation.leases);
        let registry = h.worker.state.registry.clone();
        let paths = SplitStorePaths::new(h._dir.path());
        let mut writer =
            ClientPreferenceCoordinator::new(ClientPreferenceStore::new(paths.clone(), "gen-one"));
        let mut ack = writer
            .schedule_captured_workspace_removal(CapturedClientWorkspaceRemoval::new(
                ClientWorkspaceRemoval {
                    backend_id: h.workspace.backend.clone(),
                    workspaces: vec![h.workspace.workspace.clone()],
                    projects: vec![],
                },
                preparation.registry.clone(),
                deadline,
            ))
            .unwrap();
        loop {
            if let Some(result) = ack.try_poll() {
                result.unwrap();
                break;
            }
            assert!(std::time::Instant::now() < deadline);
            std::thread::sleep(Duration::from_millis(2));
        }
        let original = preparation.registry.workspaces[&h.workspace.workspace].clone();
        let b = preparation
            .registry
            .workspaces
            .values()
            .find(|row| row.id != original.id)
            .unwrap()
            .clone();
        if matches!(mutation, "replacement" | "aba") {
            let mut new = original.clone();
            new.name = "Late replacement".into();
            new.session_ids = vec![minipi_domain::SessionId::new("replacement-member")];
            registry.update_workspace(new).unwrap();
            if mutation == "aba" {
                registry.update_workspace(original.clone()).unwrap();
            }
            writer
                .schedule_navigation(ClientNavigation {
                    backend_id: h.workspace.backend.clone(),
                    project_order: vec![],
                    workspace_order: vec![original.id.clone(), b.id.clone()],
                    active_workspace: Some(h.workspace.clone()),
                })
                .unwrap();
            writer.flush(Duration::from_secs(2)).unwrap();
        }
        let backend = std::fs::read(paths.backend_state_path("gen-one")).unwrap();
        let client = std::fs::read(paths.client_state_path("gen-one")).unwrap();
        let batch = CapturedRegistryRemoval {
            authority: preparation.registry.clone(),
            workspaces: vec![original.id.clone()],
            project: None,
            deadline: if mutation == "deadline" {
                std::time::Instant::now()
            } else {
                deadline
            },
        };
        let result = registry.remove_captured(batch.clone());
        if mutation == "unchanged" {
            let receipt = result.unwrap();
            assert_eq!(receipt.removed, vec![original]);
            assert_eq!(receipt.revision, preparation.registry.revision + 1);
        } else {
            let error = result.unwrap_err();
            assert!(!error.effect_uncertain);
            assert_eq!(
                error.error.code,
                if mutation == "deadline" {
                    ErrorCode::DeadlineExceeded
                } else {
                    ErrorCode::StaleRevision
                }
            );
            assert_eq!(
                std::fs::read(paths.backend_state_path("gen-one")).unwrap(),
                backend
            );
            assert_eq!(
                std::fs::read(paths.client_state_path("gen-one")).unwrap(),
                client
            );
            // An earlier admitted stop remains actual partial teardown. Neither
            // the original result nor a repeated expired/stale final call starts
            // a second stop or turns the old approval into a new one.
            assert_eq!(
                registry.remove_captured(batch).unwrap_err().error.code,
                error.error.code
            );
        }
        assert!(registry.snapshot().workspaces.contains(&b));
        assert!(h.worker.state.workspace_releases[&preparation.token.sequence].committed);
        assert!(
            matches!(commit.try_poll().unwrap(), RequestPoll::Ready(Ok(CommandResult::Applied { revision })) if revision == original_commit_revision)
        );
        assert_eq!(
            h.worker
                .state
                .runtime
                .test_runtime()
                .lock()
                .unwrap()
                .stop_calls,
            vec![(live.session, preparation.leases[0].generation)]
        );
        writer.shutdown(Duration::from_secs(2)).unwrap();
    }
}

#[test]
fn registry_admission_parked_by_keeps_original_authority_through_aba() {
    let mut h = harness();
    open_and_attach(&mut h, "registry-parked-live");
    let held = hold_poll(&mut h);
    let original = h
        .worker
        .state
        .registry
        .snapshot()
        .workspaces
        .iter()
        .find(|row| row.id == h.workspace.workspace)
        .unwrap()
        .clone();
    let deadline = std::time::Instant::now() + minipi_api::requests::PREPARATION_ADMISSION_BUDGET;
    let request = h
        .backend
        .command(Command::PrepareWorkspaceReleaseBy {
            workspace: h.workspace.clone(),
            admission_deadline: deadline,
        })
        .unwrap();
    h.worker.inner.run_once();
    assert!(matches!(request.try_poll().unwrap(), RequestPoll::Pending));
    let registry = h.worker.state.registry.clone();
    let mut changed = original.clone();
    changed.name = "Parked concurrent mutation".into();
    registry.update_workspace(changed).unwrap();
    registry.update_workspace(original).unwrap();
    drop(held);
    h.worker
        .inner
        .advance_preparation_admission(std::time::Instant::now() + Duration::from_millis(5));
    assert!(
        matches!(request.try_poll().unwrap(), RequestPoll::Ready(Err(error)) if error.code == ErrorCode::StaleRevision)
    );
    assert!(h.worker.state.workspace_releases.is_empty());
    assert!(
        h.worker
            .state
            .runtime
            .test_runtime()
            .lock()
            .unwrap()
            .stop_calls
            .is_empty()
    );
    assert!(std::time::Instant::now() < deadline);
}

#[test]
fn registry_admission_unchanged_registered_and_observed_unregistered_release() {
    for registered in [true, false] {
        let mut h = harness();
        let key = open_and_attach(&mut h, "registry-success-live");
        let dormant = h.session_key("registry-success-dormant");
        h.worker.open_session(dormant).unwrap();
        if !registered {
            h.worker
                .state
                .registry
                .remove_workspace(&h.workspace.workspace)
                .unwrap();
        }
        let preparation = super::exact_preparation(&mut h);
        assert_eq!(
            preparation
                .registry
                .workspaces
                .contains_key(&h.workspace.workspace),
            registered
        );
        super::exact_approve(&mut h, &preparation);
        let commit = h
            .backend
            .command(Command::CommitWorkspaceRelease {
                token: preparation.token.clone(),
            })
            .unwrap();
        h.worker.inner.run_once();
        assert!(h.worker.state.workspace_releases[&preparation.token.sequence].committed);
        h.drain_runtime();
        h.worker.inner.pump();
        assert!(matches!(
            commit.try_poll().unwrap(),
            RequestPoll::Ready(Ok(CommandResult::Applied { .. }))
        ));
        assert_eq!(
            h.worker
                .state
                .runtime
                .test_runtime()
                .lock()
                .unwrap()
                .stop_calls,
            vec![(key.session, preparation.leases[0].generation)]
        );
    }
}

#[test]
fn registry_admission_original_authority_rejects_rename_aba_replacement() {
    for approved in [false, true] {
        for mutation in 0..3 {
            let mut h = harness();
            open_and_attach(&mut h, "registry-live");
            let dormant = h.session_key("registry-dormant");
            h.worker.open_session(dormant).unwrap();
            let preparation = super::exact_preparation(&mut h);
            assert_eq!(preparation.openings.len(), 2);
            assert_eq!(preparation.leases.len(), 1);
            if approved {
                super::exact_approve(&mut h, &preparation);
            }
            let registry = h.worker.state.registry.clone();
            let original = preparation.registry.workspaces[&h.workspace.workspace].clone();
            if mutation == 2 {
                registry.remove_workspace(&original.id).unwrap();
                registry.register_workspace(original.clone()).unwrap();
            } else {
                let mut renamed = original.clone();
                renamed.name = "Concurrent rename".into();
                registry.update_workspace(renamed).unwrap();
                if mutation == 1 {
                    registry.update_workspace(original.clone()).unwrap();
                }
            }
            if !approved {
                let request = h
                    .backend
                    .command(Command::ApproveWorkspaceRelease {
                        token: preparation.token.clone(),
                        leases: preparation.leases.clone(),
                    })
                    .unwrap();
                h.worker.inner.run_once();
                assert!(
                    matches!(request.try_poll().unwrap(), RequestPoll::Ready(Err(error)) if error.code == ErrorCode::StaleRevision)
                );
            }
            let query = h
                .backend
                .query(minipi_api::Query::ValidateWorkspaceRelease {
                    token: preparation.token.clone(),
                })
                .unwrap();
            h.worker.inner.run_once();
            assert!(
                matches!(query.try_poll().unwrap(), RequestPoll::Ready(Err(error)) if error.code == ErrorCode::StaleRevision)
            );
            if approved {
                let commit = h
                    .backend
                    .command(Command::CommitWorkspaceRelease {
                        token: preparation.token.clone(),
                    })
                    .unwrap();
                h.worker.inner.run_once();
                assert!(
                    matches!(commit.try_poll().unwrap(), RequestPoll::Ready(Err(error)) if error.code == ErrorCode::StaleRevision)
                );
            }
            assert!(!h.worker.state.workspace_releases[&preparation.token.sequence].committed);
            assert!(
                h.worker
                    .state
                    .runtime
                    .test_runtime()
                    .lock()
                    .unwrap()
                    .stop_calls
                    .is_empty()
            );
            let cancel = h
                .backend
                .command(Command::CancelWorkspaceRelease {
                    token: preparation.token.clone(),
                })
                .unwrap();
            h.worker.inner.run_once();
            assert!(matches!(
                cancel.try_poll().unwrap(),
                RequestPoll::Ready(Ok(CommandResult::Applied { .. }))
            ));
            assert!(
                !h.worker
                    .state
                    .workspace_releases
                    .contains_key(&preparation.token.sequence)
            );
            assert!(
                registry
                    .snapshot()
                    .workspaces
                    .iter()
                    .any(|row| row.id == original.id)
            );
        }
    }
}

#[test]
fn registry_admission_held_real_registry_refuses_original_commit_without_stop() {
    let mut h = harness();
    open_and_attach(&mut h, "registry-held-live");
    let preparation = super::exact_preparation(&mut h);
    super::exact_approve(&mut h, &preparation);
    let registry = h.worker.state.registry.clone();
    let (ready_tx, ready_rx) = mpsc::channel();
    let (release_tx, release_rx) = mpsc::channel();
    let thread = std::thread::spawn(move || {
        registry.hold_state_for_test(ready_tx, release_rx, Duration::from_secs(2))
    });
    ready_rx.recv_timeout(Duration::from_secs(1)).unwrap();
    let commit = h
        .backend
        .command(Command::CommitWorkspaceRelease {
            token: preparation.token.clone(),
        })
        .unwrap();
    h.worker.inner.run_once();
    assert!(
        matches!(commit.try_poll().unwrap(), RequestPoll::Ready(Err(error)) if error.code == ErrorCode::Busy)
    );
    assert!(!h.worker.state.workspace_releases[&preparation.token.sequence].committed);
    drop(release_tx);
    thread.join().unwrap();
    assert!(
        h.worker
            .state
            .runtime
            .test_runtime()
            .lock()
            .unwrap()
            .stop_calls
            .is_empty()
    );
    let cancel = h
        .backend
        .command(Command::CancelWorkspaceRelease {
            token: preparation.token.clone(),
        })
        .unwrap();
    h.worker.inner.run_once();
    assert!(matches!(
        cancel.try_poll().unwrap(),
        RequestPoll::Ready(Ok(CommandResult::Applied { .. }))
    ));
}

#[test]
fn workspace_preparation_retains_original_owned_opening_transition_and_membership() {
    let mut h = harness();
    let first = open_and_attach(&mut h, "witness-first");
    let second = open_and_attach(&mut h, "witness-second");
    let dormant = h.session_key("witness-dormant");
    h.worker.open_session(dormant.clone()).unwrap();
    let before: Vec<_> = [&first, &second, &dormant]
        .into_iter()
        .map(|key| {
            (
                key.clone(),
                h.worker.state.opening.open_epochs[&key.session],
                h.worker.state.runtime.lease(&key.session),
            )
        })
        .collect();
    let preparation = super::exact_preparation(&mut h);
    assert_eq!(preparation.openings.len(), 3);
    for (key, epoch, lease) in before {
        let matches: Vec<_> = preparation
            .openings
            .iter()
            .filter(|opening| opening.session == key)
            .collect();
        assert_eq!(
            matches.len(),
            1,
            "each original member has exactly one receipt"
        );
        let opening = matches[0];
        assert_eq!(opening.before, Some(epoch));
        assert_eq!(opening.lease, lease);
        assert_eq!(
            opening.after,
            Some(h.worker.state.opening.open_epochs[&key.session])
        );
        assert_ne!(opening.before, opening.after);
    }
    let original = preparation.openings.clone();
    let original_registry = preparation.registry.clone();
    for _ in 0..2 {
        let request = h
            .backend
            .query(minipi_api::Query::ValidateWorkspaceRelease {
                token: preparation.token.clone(),
            })
            .unwrap();
        h.worker.inner.run_once();
        let RequestPoll::Ready(Ok(minipi_api::QueryResult::ReleaseValidated(validated))) =
            request.try_poll().unwrap()
        else {
            panic!("original preparation remains valid");
        };
        assert_eq!(validated.openings, original);
        assert_eq!(validated.registry, original_registry);
    }
    let extra = h.session_key("witness-unrelated-later-opening");
    assert_eq!(
        h.worker.open_session(extra.clone()).unwrap_err().code,
        ErrorCode::Busy
    );
    assert_eq!(
        h.worker.state.workspace_releases[&preparation.token.sequence].openings, original,
        "a refused later opening cannot rewrite the original receipt"
    );
    let cancel = h
        .backend
        .command(Command::CancelWorkspaceRelease {
            token: preparation.token.clone(),
        })
        .unwrap();
    h.worker.inner.run_once();
    assert!(matches!(
        cancel.try_poll().unwrap(),
        RequestPoll::Ready(Ok(CommandResult::Applied { .. }))
    ));
    h.worker.open_session(extra).unwrap();
    let request = h
        .backend
        .query(minipi_api::Query::ValidateWorkspaceRelease {
            token: preparation.token.clone(),
        })
        .unwrap();
    h.worker.inner.run_once();
    assert!(
        matches!(request.try_poll().unwrap(), RequestPoll::Ready(Err(error)) if error.code == ErrorCode::NotFound)
    );
    let fresh = super::exact_preparation(&mut h);
    assert_ne!(fresh.token, preparation.token);
    assert_eq!(fresh.openings.len(), 4);
    assert_eq!(preparation.openings, original);
}

pub(super) struct HeldPoll {
    release: Option<mpsc::Sender<()>>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl Drop for HeldPoll {
    fn drop(&mut self) {
        // Sender drop also unblocks the worker if an assertion unwinds.
        drop(self.release.take());
        if let Some(thread) = self.thread.take() {
            let result = thread.join();
            if !std::thread::panicking() {
                result.expect("actual runtime poll worker joined");
            }
        }
    }
}

pub(super) fn hold_poll(h: &mut Harness) -> HeldPoll {
    h.drain_runtime();
    let (entered_tx, entered_rx) = mpsc::channel();
    let (release_tx, release_rx) = mpsc::channel();
    h.trace.lock().unwrap().poll_barrier = Some((entered_tx, release_rx));
    if h.jobs.lock().unwrap().is_empty() {
        assert!(h.worker.state.runtime.request_poll());
    }
    let job = {
        let mut jobs = h.jobs.lock().unwrap();
        assert_eq!(jobs.len(), 1, "only the actual runtime poll is queued");
        jobs.pop_front().unwrap()
    };
    let held = HeldPoll {
        release: Some(release_tx),
        thread: Some(std::thread::spawn(job)),
    };
    entered_rx
        .recv_timeout(Duration::from_secs(1))
        .expect("real poll entered while holding the runtime mutex");
    held
}

#[test]
fn held_real_poll_preparation_preserves_opening_editor_and_original_outcome() {
    for workspace in [false, true] {
        let mut h = harness();
        let key = open_and_attach(&mut h, "prepare-held-poll");
        editor_arrival(&mut h, &key, "retained during poll contention");
        let before = public_snapshot(&mut h, &key);
        let epoch = h.worker.state.opening.open_epochs[&key.session];
        let held = hold_poll(&mut h);
        let prepare = h
            .backend
            .command(if workspace {
                Command::PrepareWorkspaceRelease {
                    workspace: h.workspace.clone(),
                }
            } else {
                Command::PrepareSessionCloseAt {
                    session: key.clone(),
                    incarnation: epoch,
                    lease: h.worker.state.runtime.lease(&key.session),
                }
            })
            .unwrap();
        h.worker.inner.run_once();
        let RequestPoll::Ready(Err(error)) = prepare.try_poll().unwrap() else {
            panic!("original preparation must refuse actual poll contention");
        };
        assert_eq!(error.code, ErrorCode::Busy);
        assert_eq!(h.worker.state.opening.open_epochs[&key.session], epoch);
        assert!(h.worker.state.session_closes.is_empty());
        assert!(h.worker.state.workspace_releases.is_empty());
        assert_eq!(
            h.worker.state.editor_text.sequence(),
            before.editor_text.as_ref().unwrap().version.get()
        );
        drop(held);
        assert_eq!(
            public_snapshot(&mut h, &key).editor_text,
            before.editor_text
        );
        let runtime = h.worker.state.runtime.test_runtime();
        assert!(runtime.lock().unwrap().stop_calls.is_empty());
        assert!(matches!(
            prepare.try_poll().unwrap(),
            RequestPoll::Ready(Err(error)) if error.code == ErrorCode::Busy
        ));
    }
}

#[test]
fn failed_preflight_preserves_unsent_prompt_then_explicit_prepare_has_valid_proof() {
    for workspace in [false, true] {
        let mut h = harness();
        let key = h.session_key("prepare-unsent");
        h.worker.state.offline_reader = Arc::new(|_| Ok(local_catalog("a")));
        h.worker.open_session(key.clone()).unwrap();
        let prompt = admit_test_prompt(&mut h, &key, "original pending text");
        let capture = h
            .worker
            .state
            .runtime
            .release_capture(&key.session)
            .unwrap();
        assert!(
            h.worker.state.runtime.is_starting(&key.session),
            "actual start worker is pending"
        );
        let epoch = h.worker.state.opening.open_epochs[&key.session];
        let runtime = h.worker.state.runtime.test_runtime();
        let held = runtime.lock().unwrap();
        let command = if workspace {
            Command::PrepareWorkspaceRelease {
                workspace: h.workspace.clone(),
            }
        } else {
            Command::PrepareSessionCloseAt {
                session: key.clone(),
                incarnation: epoch,
                lease: None,
            }
        };
        let failed = h.backend.command(command.clone()).unwrap();
        h.worker.inner.run_once();
        assert!(matches!(
            failed.try_poll().unwrap(),
            RequestPoll::Ready(Err(error)) if error.code == ErrorCode::Busy
        ));
        assert!(matches!(prompt.try_poll().unwrap(), RequestPoll::Pending));
        assert!(h.worker.state.prompts.contains_key(&key.session));
        assert_eq!(h.worker.state.opening.open_epochs[&key.session], epoch);
        assert!(h.worker.state.session_closes.is_empty());
        assert!(h.worker.state.workspace_releases.is_empty());
        drop(held);
        assert_eq!(
            h.worker
                .state
                .runtime
                .release_capture(&key.session)
                .unwrap(),
            capture
        );

        // A separate explicit request after proved no-effect refusal. The
        // original failed completion is never replayed or revived.
        let prepare = h.backend.command(command).unwrap();
        assert_ne!(prepare.id(), failed.id());
        h.worker.inner.run_once();
        let RequestPoll::Ready(Ok(result)) = prepare.try_poll().unwrap() else {
            panic!("new explicit preparation");
        };
        assert!(matches!(
            prompt.try_poll().unwrap(),
            RequestPoll::Ready(Err(error)) if error.code == ErrorCode::Rejected
        ));
        let token = match result {
            CommandResult::SessionClosePrepared { token, .. } => {
                h.worker
                    .validate_release_capture(
                        &h.worker.state.session_closes[&token.sequence].capture,
                    )
                    .unwrap();
                token
            }
            CommandResult::Prepared(preparation) => {
                h.worker
                    .validate_workspace_capture(preparation.token.sequence)
                    .unwrap();
                preparation.token
            }
            _ => panic!("expected preparation"),
        };
        let cancel = h
            .backend
            .command(if workspace {
                Command::CancelWorkspaceRelease { token }
            } else {
                Command::CancelSessionClose { token }
            })
            .unwrap();
        h.worker.inner.run_once();
        assert!(matches!(
            cancel.try_poll().unwrap(),
            RequestPoll::Ready(Ok(_))
        ));
        h.drain_runtime();
        assert_eq!(h.command_count("prompt"), 0);
        assert!(matches!(
            failed.try_poll().unwrap(),
            RequestPoll::Ready(Err(error)) if error.code == ErrorCode::Busy
        ));
    }
}
