use std::sync::{Arc, Mutex};

use octarium_api::{
    Backend, BackendError, BackendId, Command, CommandResult, Query, QueryResult, RequestHandle,
    ServiceId, SessionKey, WorkspaceKey,
    requests::{RequestQueue, RequestReceiver},
};

use crate::domain::SessionId;

struct DiscoveryBackend {
    service: ServiceId,
    key: SessionKey,
    commands: RequestQueue<Command, CommandResult>,
    command_rx: Mutex<RequestReceiver<Command, CommandResult>>,
    queries: RequestQueue<Query, QueryResult>,
    query_rx: Mutex<RequestReceiver<Query, QueryResult>>,
}
impl DiscoveryBackend {
    fn new() -> Arc<Self> {
        let service = ServiceId {
            backend: BackendId::parse("completion").unwrap(),
            epoch: 1,
        };
        let key = SessionKey {
            workspace: WorkspaceKey {
                backend: service.backend.clone(),
                workspace: octarium_domain::workspace::WorkspaceId::parse("workspace").unwrap(),
            },
            session: SessionId::new("completion"),
        };
        Self::for_scope(service, key)
    }
    fn for_scope(service: ServiceId, key: SessionKey) -> Arc<Self> {
        let (commands, command_rx) =
            RequestQueue::bounded(service.clone(), std::num::NonZeroUsize::new(16).unwrap());
        let (queries, query_rx) =
            RequestQueue::bounded(service.clone(), std::num::NonZeroUsize::new(16).unwrap());
        Arc::new(Self {
            service,
            key,
            commands,
            command_rx: Mutex::new(command_rx),
            queries,
            query_rx: Mutex::new(query_rx),
        })
    }
    fn key(&self) -> SessionKey {
        self.key.clone()
    }
}
impl Backend for DiscoveryBackend {
    fn identity(&self) -> ServiceId {
        self.service.clone()
    }
    fn capabilities(&self) -> octarium_api::Capabilities {
        unreachable!()
    }
    fn command(&self, command: Command) -> Result<RequestHandle<CommandResult>, BackendError> {
        self.commands.submit(command)
    }
    fn query(&self, query: Query) -> Result<RequestHandle<QueryResult>, BackendError> {
        self.queries.submit(query)
    }
    fn snapshot_subscribe(
        &self,
        _: Vec<octarium_api::identity::ResourceKey>,
        _: Option<octarium_api::Wake>,
    ) -> Result<octarium_api::SnapshotSubscription, BackendError> {
        unreachable!()
    }
    fn cancel(
        &self,
        _: &octarium_api::RequestId,
    ) -> Result<octarium_api::Cancellation, BackendError> {
        panic!("UI dismissal must not cancel owned startup")
    }
}

#[gpui_kit::test]
fn file_failure_retry_issues_a_real_directory_query_and_escape_rejects_late_failure(
    cx: &mut gpui_kit::TestAppContext,
) {
    use gpui_kit::test::TestWindowExt as _;

    use crate::panel::tests::{activate, focus_composer, paint, setup_source};
    let (mut source, resource, panel, cx) = setup_source(cx, 0);
    source.resource.attach_runtime(7).unwrap();
    source.publish(&resource, cx);
    let backend = DiscoveryBackend::new();
    panel.update(cx, |panel, _| {
        panel.completion_backend = Some((backend.clone(), backend.key()))
    });
    activate(&panel, true, cx);
    focus_composer(&panel, cx);
    cx.update(|window, cx| window.input("@crates/", cx));
    cx.run_until_parked();
    let first = backend.query_rx.lock().unwrap().try_recv().unwrap();
    assert!(matches!(first.payload, Query::ListDirectory { .. }));
    first.completion.begin_execution().unwrap();
    first
        .completion
        .complete(Err(BackendError::new(
            octarium_api::ErrorCode::WorkerFailed,
            "Permission denied",
        )))
        .unwrap();
    cx.executor()
        .advance_clock(std::time::Duration::from_millis(60));
    cx.run_until_parked();
    paint(&panel, cx);
    cx.update(|window, cx| {
        assert!(
            window
                .find("composer-file-completion-status-message")
                .label()
                .unwrap()
                .contains("Permission denied")
        );
        window.click("retry-composer-completion", cx);
    });
    cx.run_until_parked();
    let retry = backend.query_rx.lock().unwrap().try_recv().unwrap();
    assert!(matches!(retry.payload, Query::ListDirectory { .. }));
    focus_composer(&panel, cx);
    cx.update(|window, cx| window.press("escape", cx));
    retry.completion.begin_execution().unwrap();
    retry
        .completion
        .complete(Err(BackendError::new(
            octarium_api::ErrorCode::WorkerFailed,
            "Late failure",
        )))
        .unwrap();
    cx.executor()
        .advance_clock(std::time::Duration::from_millis(60));
    cx.run_until_parked();
    paint(&panel, cx);
    assert!(panel.read_with(cx, |panel, _| {
        panel.composer_state.completion.query.is_none()
    }));
    cx.update(|window, _| {
        assert!(
            window
                .try_find("composer-file-completion-status-message")
                .is_none()
        )
    });
}

#[gpui_kit::test]
fn dormant_slash_typing_coalesces_startup_and_filters_actual_catalog(
    cx: &mut gpui_kit::TestAppContext,
) {
    let (_, panel, cx) = crate::panel::tests::setup(cx, 0);
    let backend = DiscoveryBackend::new();
    panel.update(cx, |p, _| {
        p.completion_backend = Some((backend.clone(), backend.key()))
    });
    crate::panel::tests::activate(&panel, true, cx);
    crate::panel::tests::focus_composer(&panel, cx);
    use gpui_kit::test::TestWindowExt as _;
    for text in ["/", "a", "g"] {
        cx.update(|window, cx| window.input(text, cx));
    }
    let ensure = backend
        .command_rx
        .lock()
        .unwrap()
        .try_recv()
        .expect("first slash ensures runtime");
    assert!(matches!(
        ensure.payload,
        Command::EnsureSessionRuntime { .. }
    ));
    assert!(backend.command_rx.lock().unwrap().try_recv().is_err());
    assert!(backend.query_rx.lock().unwrap().try_recv().is_err());
    assert!(ensure.completion.begin_execution().unwrap());
    ensure
        .completion
        .complete(Ok(CommandResult::RuntimeAttached {
            lease: octarium_api::identity::RuntimeLease {
                service: backend.service.clone(),
                session: backend.key(),
                generation: 7,
            },
        }))
        .unwrap();
    cx.executor()
        .advance_clock(std::time::Duration::from_millis(60));
    cx.run_until_parked();
    let discovery = backend
        .query_rx
        .lock()
        .unwrap()
        .try_recv()
        .expect("discover after attach");
    assert!(matches!(
        discovery.payload,
        Query::SessionCommandCatalog { .. }
    ));
    assert!(discovery.completion.begin_execution().unwrap());
    discovery
        .completion
        .complete(Ok(QueryResult::SessionCommandCatalog(vec![
            "agent".into(),
            "help".into(),
        ])))
        .unwrap();
    cx.executor()
        .advance_clock(std::time::Duration::from_millis(60));
    cx.run_until_parked();
    panel.update(cx, |p, _| {
        assert_eq!(p.composer_state.completion.entries, ["agent"]);
        assert!(!p.composer_state.completion.loading);
    });
    panel.update_in(cx, |p, window, cx| {
        p.set_composer_value("/h".into(), window, cx);
        p.composer_state
            .composer
            .update(cx, |e, cx| e.set_selected_range(2..2, cx));
        p.refresh_completion(cx);
        assert_eq!(p.composer_state.completion.entries, ["help"]);
    });
    assert!(
        backend.command_rx.lock().unwrap().try_recv().is_err(),
        "no Prompt or redundant Ensure"
    );
    assert!(
        backend.query_rx.lock().unwrap().try_recv().is_err(),
        "catalog reused"
    );
}
#[gpui_kit::test]
fn slash_failure_retry_and_dismissal_keep_owned_startup_without_late_popup(
    cx: &mut gpui_kit::TestAppContext,
) {
    let (_, panel, cx) = crate::panel::tests::setup(cx, 0);
    let backend = DiscoveryBackend::new();
    panel.update(cx, |p, _| {
        p.completion_backend = Some((backend.clone(), backend.key()))
    });
    crate::panel::tests::activate(&panel, true, cx);
    crate::panel::tests::focus_composer(&panel, cx);
    use gpui_kit::test::TestWindowExt as _;
    cx.update(|window, cx| window.input("/", cx));
    let first = backend.command_rx.lock().unwrap().try_recv().unwrap();
    first.completion.begin_execution().unwrap();
    first
        .completion
        .complete(Err(BackendError::new(
            octarium_api::ErrorCode::WorkerFailed,
            "start failed",
        )))
        .unwrap();
    cx.run_until_parked();
    cx.executor()
        .advance_clock(std::time::Duration::from_millis(60));
    cx.run_until_parked();
    panel.update(cx, |p, cx| {
        assert!(
            p.composer_state
                .completion
                .error
                .as_ref()
                .unwrap()
                .contains("start failed")
        );
        p.composer_state.completion.query = None;
        p.refresh_completion(cx);
    });
    let retry = backend.command_rx.lock().unwrap().try_recv().unwrap();
    panel.update_in(cx, |p, window, cx| {
        p.completion_action("escape", window, cx)
    });
    retry.completion.begin_execution().unwrap();
    retry
        .completion
        .complete(Ok(CommandResult::RuntimeAttached {
            lease: octarium_api::identity::RuntimeLease {
                service: backend.service.clone(),
                session: backend.key(),
                generation: 7,
            },
        }))
        .unwrap();
    cx.executor()
        .advance_clock(std::time::Duration::from_millis(60));
    cx.run_until_parked();
    let discovery = backend.query_rx.lock().unwrap().try_recv().unwrap();
    discovery.completion.begin_execution().unwrap();
    discovery
        .completion
        .complete(Ok(QueryResult::SessionCommandCatalog(vec![
            "actual".into(),
        ])))
        .unwrap();
    cx.executor()
        .advance_clock(std::time::Duration::from_millis(60));
    cx.run_until_parked();
    panel.update(cx, |p, _| {
        assert!(p.composer_state.completion.query.is_none());
        assert!(p.composer_state.completion.entries.is_empty());
    });
    assert!(backend.command_rx.lock().unwrap().try_recv().is_err());
}

#[gpui_kit::test]
fn slash_target_replacement_rejects_late_startup_before_discovery(
    cx: &mut gpui_kit::TestAppContext,
) {
    let (_, panel, cx) = crate::panel::tests::setup(cx, 0);
    let backend = DiscoveryBackend::new();
    panel.update(cx, |p, _| {
        p.completion_backend = Some((backend.clone(), backend.key()))
    });
    crate::panel::tests::activate(&panel, true, cx);
    crate::panel::tests::focus_composer(&panel, cx);
    use gpui_kit::test::TestWindowExt as _;
    cx.update(|window, cx| window.input("/", cx));
    let first = backend.command_rx.lock().unwrap().try_recv().unwrap();
    panel.update(cx, |p, _| p.completion_backend = None);
    first.completion.begin_execution().unwrap();
    first
        .completion
        .complete(Ok(CommandResult::RuntimeAttached {
            lease: octarium_api::identity::RuntimeLease {
                service: backend.service.clone(),
                session: backend.key(),
                generation: 7,
            },
        }))
        .unwrap();
    cx.run_until_parked();
    cx.executor()
        .advance_clock(std::time::Duration::from_millis(60));
    cx.run_until_parked();
    assert!(backend.query_rx.lock().unwrap().try_recv().is_err());
    panel.update(cx, |p, _| {
        assert!(p.composer_state.completion.query.is_none());
        assert!(p.composer_state.completion.catalog.is_none());
    });
}
#[gpui_kit::test]
fn attached_catalog_is_direct_and_runtime_exit_rejects_late_discovery(
    cx: &mut gpui_kit::TestAppContext,
) {
    let (mut source, resource, panel, cx) = crate::panel::tests::setup_source(cx, 0);
    source.resource.attach_runtime(7).unwrap();
    source.publish(&resource, cx);
    let backend = DiscoveryBackend::new();
    panel.update(cx, |p, _| {
        p.completion_backend = Some((backend.clone(), backend.key()))
    });
    crate::panel::tests::activate(&panel, true, cx);
    crate::panel::tests::focus_composer(&panel, cx);
    use gpui_kit::test::TestWindowExt as _;
    cx.update(|window, cx| window.input("/", cx));
    cx.run_until_parked();
    assert!(backend.command_rx.lock().unwrap().try_recv().is_err());
    let discovery = backend.query_rx.lock().unwrap().try_recv().unwrap();
    source.resource.note_exit(Some(0));
    source.publish(&resource, cx);
    discovery.completion.begin_execution().unwrap();
    discovery
        .completion
        .complete(Ok(QueryResult::SessionCommandCatalog(vec![
            "old-generation".into(),
        ])))
        .unwrap();
    cx.executor()
        .advance_clock(std::time::Duration::from_millis(60));
    cx.run_until_parked();
    panel.update(cx, |p, _| {
        assert!(p.composer_state.completion.catalog.is_none());
        assert!(p.composer_state.completion.query.is_none());
    });
}
#[gpui_kit::test]
fn newer_runtime_before_ensure_receipt_cannot_leave_slash_loading(
    cx: &mut gpui_kit::TestAppContext,
) {
    let (mut source, resource, panel, cx) = crate::panel::tests::setup_source(cx, 0);
    let backend = DiscoveryBackend::new();
    panel.update(cx, |p, _| {
        p.completion_backend = Some((backend.clone(), backend.key()))
    });
    crate::panel::tests::activate(&panel, true, cx);
    crate::panel::tests::focus_composer(&panel, cx);
    use gpui_kit::test::TestWindowExt as _;
    cx.update(|window, cx| window.input("/", cx));
    cx.run_until_parked();
    let ensure = backend.command_rx.lock().unwrap().try_recv().unwrap();
    ensure.completion.begin_execution().unwrap();
    ensure
        .completion
        .complete(Ok(CommandResult::RuntimeAttached {
            lease: octarium_api::identity::RuntimeLease {
                service: backend.service.clone(),
                session: backend.key(),
                generation: 7,
            },
        }))
        .unwrap();
    // The newer runtime observation wins before the old Ensure receipt is polled.
    source.resource.attach_runtime(8).unwrap();
    source.publish(&resource, cx);
    cx.run_until_parked();
    cx.executor()
        .advance_clock(std::time::Duration::from_millis(60));
    cx.run_until_parked();
    assert!(
        backend.query_rx.lock().unwrap().try_recv().is_err(),
        "no discovery from the old receipt"
    );
    panel.update(cx, |p, _| {
        assert!(
            !p.composer_state.completion.catalog_loading,
            "rejected owned task must release its pending catalog"
        );
        assert!(!p.composer_state.completion.loading);
        assert!(p.composer_state.completion.catalog.is_none());
    });
    cx.update(|window, cx| window.input("a", cx));
    cx.run_until_parked();
    let discovery = backend
        .query_rx
        .lock()
        .unwrap()
        .try_recv()
        .expect("next slash edit discovers the current generation");
    assert!(matches!(
        discovery.payload,
        Query::SessionCommandCatalog { .. }
    ));
    discovery.completion.begin_execution().unwrap();
    discovery
        .completion
        .complete(Ok(QueryResult::SessionCommandCatalog(vec![
            "actual".into(),
            "help".into(),
        ])))
        .unwrap();
    cx.executor()
        .advance_clock(std::time::Duration::from_millis(60));
    cx.run_until_parked();
    panel.update(cx, |p, _| {
        assert!(
            p.composer_state
                .completion
                .entries
                .contains(&"actual".into())
        );
        assert!(!p.composer_state.completion.loading);
        assert!(!p.composer_state.completion.catalog_loading);
        assert_eq!(p.composer_state.completion.catalog_generation, Some(8));
    });
    assert!(
        backend.command_rx.lock().unwrap().try_recv().is_err(),
        "attached replacement needs no Ensure or Prompt"
    );
    assert!(backend.query_rx.lock().unwrap().try_recv().is_err());
}
#[gpui_kit::test]
fn rejected_old_ensure_cannot_clear_a_newer_catalog_load(cx: &mut gpui_kit::TestAppContext) {
    let (mut source, resource, panel, cx) = crate::panel::tests::setup_source(cx, 0);
    let backend = DiscoveryBackend::new();
    panel.update(cx, |p, _| {
        p.completion_backend = Some((backend.clone(), backend.key()))
    });
    crate::panel::tests::activate(&panel, true, cx);
    crate::panel::tests::focus_composer(&panel, cx);
    use gpui_kit::test::TestWindowExt as _;
    cx.update(|window, cx| window.input("/", cx));
    cx.run_until_parked();
    let ensure = backend.command_rx.lock().unwrap().try_recv().unwrap();
    ensure.completion.begin_execution().unwrap();
    ensure
        .completion
        .complete(Ok(CommandResult::RuntimeAttached {
            lease: octarium_api::identity::RuntimeLease {
                service: backend.service.clone(),
                session: backend.key(),
                generation: 7,
            },
        }))
        .unwrap();
    source.resource.attach_runtime(8).unwrap();
    source.publish(&resource, cx);
    cx.run_until_parked();
    // A subsequent lifecycle change invalidates the old task and permits a new load.
    source.resource.note_exit(Some(0));
    source.resource.attach_runtime(9).unwrap();
    source.publish(&resource, cx);
    cx.run_until_parked();
    cx.update(|window, cx| window.input("a", cx));
    cx.run_until_parked();
    let discovery = backend.query_rx.lock().unwrap().try_recv().unwrap();
    let revision = panel.update(cx, |p, _| p.composer_state.completion.catalog_revision);
    // The old task now wakes and rejects its receipt while the new query is pending.
    cx.executor()
        .advance_clock(std::time::Duration::from_millis(60));
    cx.run_until_parked();
    panel.update(cx, |p, _| {
        assert_eq!(p.composer_state.completion.catalog_revision, revision);
        assert!(p.composer_state.completion.catalog_loading);
        assert!(p.composer_state.completion.loading);
        assert_eq!(p.composer_state.completion.catalog_generation, Some(9));
    });
    assert!(matches!(
        discovery.payload,
        Query::SessionCommandCatalog { .. }
    ));
    discovery.completion.begin_execution().unwrap();
    discovery
        .completion
        .complete(Ok(QueryResult::SessionCommandCatalog(vec![
            "actual".into(),
        ])))
        .unwrap();
    cx.executor()
        .advance_clock(std::time::Duration::from_millis(60));
    cx.run_until_parked();
    panel.update(cx, |p, _| {
        assert!(
            p.composer_state
                .completion
                .entries
                .contains(&"actual".into())
        );
        assert!(!p.composer_state.completion.catalog_loading);
        assert!(!p.composer_state.completion.loading);
    });
    assert!(backend.command_rx.lock().unwrap().try_recv().is_err());
    assert!(backend.query_rx.lock().unwrap().try_recv().is_err());
}
#[gpui_kit::test]
fn native_submission_uses_typed_compact_and_preserves_failed_draft(
    cx: &mut gpui_kit::TestAppContext,
) {
    let (mut source, resource, panel, cx) = crate::panel::tests::setup_source(cx, 0);
    source.resource.attach_runtime(7).unwrap();
    source
        .resource
        .set_runtime_state(crate::domain::RuntimeState::Idle);
    source.publish(&resource, cx);
    let backend = DiscoveryBackend::new();
    panel.update_in(cx, |p, window, cx| {
        p.completion_backend = Some((backend.clone(), backend.key()));
        p.set_composer_value("/compact keep APIs".into(), window, cx);
        p.submit_draft(window, cx);
    });
    let command = backend.command_rx.lock().unwrap().try_recv().unwrap();
    assert!(
        matches!(&command.payload, Command::CompactSession { lease, custom_instructions: Some(text) } if lease.generation == 7 && text == "keep APIs")
    );
    assert!(backend.command_rx.lock().unwrap().try_recv().is_err());
    panel.read_with(cx, |panel, _| {
        assert!(
            panel.notice.is_none(),
            "compact admission must not create a transient running banner"
        )
    });
    command.completion.begin_execution().unwrap();
    command
        .completion
        .complete(Err(BackendError::new(
            octarium_api::ErrorCode::Busy,
            "Stop work before compacting",
        )))
        .unwrap();
    cx.run_until_parked();
    cx.executor()
        .advance_clock(std::time::Duration::from_millis(60));
    cx.run_until_parked();
    panel.update_in(cx, |p, window, cx| {
        assert_eq!(
            p.composer_state.composer.read(cx).value().as_ref(),
            "/compact keep APIs"
        );
        assert!(p.notice.is_some());
        p.submit_draft(window, cx);
    });
    let retry = backend.command_rx.lock().unwrap().try_recv().unwrap();
    retry.completion.begin_execution().unwrap();
    retry
        .completion
        .complete(Ok(CommandResult::Applied { revision: 0 }))
        .unwrap();
    cx.run_until_parked();
    cx.executor()
        .advance_clock(std::time::Duration::from_millis(60));
    cx.run_until_parked();
    panel.update(cx, |p, cx| {
        assert!(p.composer_state.composer.read(cx).value().is_empty())
    });
}

#[gpui_kit::test]
fn advertised_compact_is_regular_input_without_native_capability_and_keeps_images(
    cx: &mut gpui_kit::TestAppContext,
) {
    let (mut source, resource, panel, cx) = crate::panel::tests::setup_source(cx, 0);
    source.input_capabilities = Some(octarium_api::snapshots::InputCapabilities::new(
        false, false, false,
    ));
    source.resource.attach_runtime(7).unwrap();
    source
        .resource
        .set_runtime_state(crate::domain::RuntimeState::Idle);
    source.publish(&resource, cx);
    let (service, key) = resource.read_with(cx, |resource, _| {
        let lease = resource
            .typed_observation()
            .unwrap()
            .lease
            .as_ref()
            .unwrap();
        (lease.service.clone(), lease.session.clone())
    });
    let backend = DiscoveryBackend::for_scope(service, key);
    let sent = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
    let received = sent.clone();
    let image = octarium_domain::session::PromptImage {
        mime_type: "image/png".into(),
        data: "YQ==".into(),
        display_name: Some("original.png".into()),
    };
    resource.update(cx, |r, _| {
        r.set_draft_images(
            crate::domain::session::DraftMode::Prompt,
            vec![image.clone()],
        )
    });
    panel.update_in(cx, |p, window, cx| {
        p.completion_backend = Some((backend.clone(), backend.key()));
        p.sync_completion_runtime(cx);
        p.composer_state.completion.catalog_generation = Some(7);
        p.composer_state.completion.catalog = Some(vec!["compact".into()]);
        p.set_image_submit_sink(std::rc::Rc::new(move |_, text, images, _| {
            received.borrow_mut().push((text, images));
            false // Refusal must retain the exact ordinary prompt and images.
        }));
        p.set_composer_value("/compact keep APIs".into(), window, cx);
        p.submit_draft(window, cx);
        assert!(p.composer_state.queued_compact.is_none());
        assert!(!p.composer_state.native_pending);
        assert_eq!(
            p.composer_state.composer.read(cx).value().as_ref(),
            "/compact keep APIs"
        );
    });
    assert_eq!(
        &sent.borrow()[..],
        &[("/compact keep APIs".into(), vec![image.clone()])]
    );
    assert_eq!(
        resource.read_with(cx, |r, _| r
            .draft_images(crate::domain::session::DraftMode::Prompt)
            .to_vec()),
        vec![image]
    );
    assert!(backend.command_rx.lock().unwrap().try_recv().is_err());
    panel.update_in(cx, |p, window, cx| {
        // Neither an unloaded nor an old-generation advertisement authorizes
        // the fallback. Unsupported requests never reach either transport.
        for catalog in [None, Some(vec!["compact".into()])] {
            p.composer_state.completion.catalog = catalog;
            p.composer_state.completion.catalog_generation = Some(6);
            p.submit_draft(window, cx);
            assert!(p.notice.is_some());
            assert_eq!(
                p.composer_state.composer.read(cx).value().as_ref(),
                "/compact keep APIs"
            );
        }
    });
    assert_eq!(sent.borrow().len(), 1);
    assert!(backend.command_rx.lock().unwrap().try_recv().is_err());
}

#[gpui_kit::test]
fn live_command_replacements_retire_late_queries_without_another_editor_change(
    cx: &mut gpui_kit::TestAppContext,
) {
    use octarium_agent_protocol::{
        AgentEnvelope, AgentEvent, AgentObservation,
        response::{AgentCommand, CommandInventory},
    };
    let (mut source, resource, panel, cx) = crate::panel::tests::setup_source(cx, 0);
    source.resource.attach_runtime(7).unwrap();
    source
        .resource
        .set_runtime_state(crate::domain::RuntimeState::Idle);
    source.publish(&resource, cx);
    let (service, key) = resource.read_with(cx, |resource, _| {
        let lease = resource
            .typed_observation()
            .unwrap()
            .lease
            .as_ref()
            .unwrap();
        (lease.service.clone(), lease.session.clone())
    });
    let backend = DiscoveryBackend::for_scope(service, key.clone());
    panel.update(cx, |panel, _| {
        panel.completion_backend = Some((backend.clone(), key.clone()));
    });
    crate::panel::tests::activate(&panel, true, cx);
    crate::panel::tests::focus_composer(&panel, cx);
    use gpui_kit::test::TestWindowExt as _;
    cx.update(|window, cx| window.input("/", cx));
    cx.run_until_parked();
    let late = backend
        .query_rx
        .lock()
        .unwrap()
        .try_recv()
        .expect("initial discovery owns a real pending query");
    let inventory = |revision, name: Option<&str>| CommandInventory {
        revision: Some(revision),
        commands: name
            .into_iter()
            .map(|name| AgentCommand {
                name: name.into(),
                description: Some(format!("Description for {name}")),
                input_hint: None,
                source: "agent".into(),
            })
            .collect(),
        ..Default::default()
    };
    source.resource.route_runtime_event(AgentEnvelope {
        session_id: key.session.clone(),
        generation: 7,
        observation: AgentObservation::synthetic(),
        kind: AgentEvent::CommandsChanged(inventory(1, Some("live-command"))),
    });
    source.publish(&resource, cx);
    cx.run_until_parked();
    panel.update(cx, |panel, cx| {
        assert!(
            panel
                .composer_state
                .completion
                .entries
                .iter()
                .any(|name| name == "live-command")
        );
        assert!(panel.agent_command_available("live-command", cx));
        assert!(!panel.composer_state.completion.catalog_loading);
    });
    late.completion.begin_execution().unwrap();
    late.completion
        .complete(Ok(QueryResult::SessionCommandCatalog(vec![
            octarium_api::queries::SessionCommand {
                name: "stale-command".into(),
                description: None,
                input_hint: None,
                source: "agent".into(),
            },
        ])))
        .unwrap();
    cx.executor()
        .advance_clock(std::time::Duration::from_millis(60));
    cx.run_until_parked();
    panel.read_with(cx, |panel, _| {
        assert!(
            !panel
                .composer_state
                .completion
                .entries
                .iter()
                .any(|name| name == "stale-command")
        )
    });
    source.resource.route_runtime_event(AgentEnvelope {
        session_id: key.session.clone(),
        generation: 7,
        observation: AgentObservation::synthetic(),
        kind: AgentEvent::CommandsChanged(inventory(2, None)),
    });
    source.publish(&resource, cx);
    cx.run_until_parked();
    panel.update(cx, |panel, cx| {
        assert_eq!(panel.composer_state.composer.read(cx).value().as_ref(), "/");
        assert_eq!(
            panel.composer_state.completion.catalog.as_deref(),
            Some([].as_slice())
        );
        assert!(!panel.agent_command_available("live-command", cx));
        assert!(
            panel
                .composer_state
                .completion
                .entries
                .iter()
                .any(|name| name == "new"),
            "application actions remain separate"
        );
        panel.completion_backend = Some((DiscoveryBackend::new(), key.clone()));
        assert!(
            !panel.agent_command_available("live-command", cx),
            "foreign service cannot authorize cached Agent actions"
        );
    });
    assert!(
        backend.query_rx.lock().unwrap().try_recv().is_err(),
        "a published empty replacement is not a reason to restart discovery"
    );
    assert!(backend.command_rx.lock().unwrap().try_recv().is_err());
}

#[gpui_kit::test]
fn explicit_targets_keep_colliding_commands_separate_and_refusals_keep_original_payloads(
    cx: &mut gpui_kit::TestAppContext,
) {
    use gpui_kit::test::TestWindowExt as _;
    use octarium_agent_protocol::{
        AgentEnvelope, AgentEvent, AgentObservation,
        response::{AgentCommand, CommandInventory},
    };
    let (mut source, resource, panel, cx) = crate::panel::tests::setup_source(cx, 0);
    source.input_capabilities = Some(
        octarium_api::snapshots::InputCapabilities::new(false, false, false)
            .with_command_targets(true),
    );
    source.resource.attach_runtime(7).unwrap();
    source
        .resource
        .set_runtime_state(crate::domain::RuntimeState::Idle);
    source.resource.route_runtime_event(AgentEnvelope {
        session_id: source.resource.session_id().clone(),
        generation: 7,
        observation: AgentObservation::synthetic(),
        kind: AgentEvent::CommandsChanged(CommandInventory {
            revision: Some(1),
            commands: ["new", "compact"]
                .into_iter()
                .map(|name| AgentCommand {
                    name: name.into(),
                    description: Some(format!("Agent {name} workflow")),
                    input_hint: None,
                    source: "fixture".into(),
                })
                .collect(),
            ..Default::default()
        }),
    });
    source.publish(&resource, cx);
    let (service, key) = resource.read_with(cx, |resource, _| {
        let lease = resource
            .typed_observation()
            .unwrap()
            .lease
            .as_ref()
            .unwrap();
        (lease.service.clone(), lease.session.clone())
    });
    let backend = DiscoveryBackend::for_scope(service, key.clone());
    let sent = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
    let received = sent.clone();
    let created = std::rc::Rc::new(std::cell::Cell::new(0));
    let created_sink = created.clone();
    panel.update(cx, |p, _| {
        p.completion_backend = Some((backend.clone(), key));
        p.set_submit_sink(std::rc::Rc::new(move |_, text, _| {
            received.borrow_mut().push(text);
            false
        }));
        p.set_new_session_sink(std::rc::Rc::new(move |done, window, cx| {
            created_sink.set(created_sink.get() + 1);
            window.defer(cx, move |window, cx| done(Ok(()), window, cx));
        }));
    });
    crate::panel::tests::activate(&panel, true, cx);
    crate::panel::tests::focus_composer(&panel, cx);
    cx.update(|window, cx| window.input("/new", cx));
    cx.run_until_parked();
    panel.update_in(cx, |p, window, cx| {
        assert_eq!(
            p.composer_state.completion.entries,
            ["app:new", "agent:new"]
        );
        p.completion_action("down", window, cx);
        p.completion_action("enter", window, cx);
        assert_eq!(
            p.composer_state.composer.read(cx).value().as_ref(),
            "/agent:new "
        );
        assert_eq!(
            created.get(),
            0,
            "accepting a completion only edits the draft"
        );
        p.submit_draft(window, cx);
        assert_eq!(
            p.composer_state.composer.read(cx).value().as_ref(),
            "/agent:new "
        );
        assert_eq!(
            created.get(),
            0,
            "explicit Agent target never creates an application session"
        );
        p.set_composer_value("/app:compact preserve APIs".into(), window, cx);
        p.submit_draft(window, cx);
        assert!(p.notice.is_some());
        assert_eq!(
            p.composer_state.composer.read(cx).value().as_ref(),
            "/app:compact preserve APIs"
        );
        p.set_composer_value("newer edit\n\n/agent:new".into(), window, cx);
        p.submit_draft(window, cx);
        assert!(p.notice.is_some());
        assert_eq!(
            p.composer_state.composer.read(cx).value().as_ref(),
            "newer edit\n\n/agent:new"
        );
        p.set_composer_value("/app:new".into(), window, cx);
        assert!(
            resource.read(cx).validate_input("/app:new", &[]).is_ok(),
            "Send must remain usable for application commands"
        );
        p.submit_draft(window, cx);
        assert_eq!(
            p.composer_state.composer.read(cx).value().as_ref(),
            "/app:new"
        );
    });
    cx.run_until_parked();
    panel.read_with(cx, |p, cx| {
        assert!(p.composer_state.composer.read(cx).value().is_empty())
    });
    assert_eq!(&*sent.borrow(), &["/agent:new ".to_string()]);
    assert_eq!(created.get(), 1);
    assert!(
        backend.command_rx.lock().unwrap().try_recv().is_err(),
        "explicit unsupported app compact cannot fall back to Agent compact"
    );
}

#[gpui_kit::test]
fn compact_queues_until_idle_then_sends_typed_rpc(cx: &mut gpui_kit::TestAppContext) {
    use gpui_kit::test::TestWindowExt as _;

    use crate::panel::tests::{activate, paint};

    let (mut source, resource, panel, cx) = crate::panel::tests::setup_source(cx, 0);
    source.resource.attach_runtime(7).unwrap();
    source
        .resource
        .set_runtime_state(crate::domain::RuntimeState::Running);
    source.publish(&resource, cx);
    let backend = DiscoveryBackend::new();
    activate(&panel, true, cx);
    panel.update_in(cx, |p, window, cx| {
        p.completion_backend = Some((backend.clone(), backend.key()));
        p.set_composer_value("/compact keep APIs".into(), window, cx);
        p.submit_draft(window, cx);
    });
    assert!(backend.command_rx.lock().unwrap().try_recv().is_err());
    panel.update(cx, |p, _| {
        assert_eq!(
            p.composer_state
                .queued_compact
                .as_ref()
                .map(|q| q.display.as_str()),
            Some("/compact keep APIs")
        );
    });
    paint(&panel, cx);
    cx.update(|window, _| assert!(window.find("session-queued-compact").visible()));
    source
        .resource
        .set_runtime_state(crate::domain::RuntimeState::Idle);
    source.publish(&resource, cx);
    cx.run_until_parked();
    let command = backend.command_rx.lock().unwrap().try_recv().unwrap();
    assert!(matches!(
        &command.payload,
        Command::CompactSession {
            lease,
            custom_instructions: Some(text),
        } if lease.generation == 7 && text == "keep APIs"
    ));
    panel.update(cx, |p, _| {
        assert!(p.composer_state.queued_compact.is_none())
    });
    command.completion.begin_execution().unwrap();
    command
        .completion
        .complete(Ok(CommandResult::Applied { revision: 0 }))
        .unwrap();
    cx.run_until_parked();
    cx.executor()
        .advance_clock(std::time::Duration::from_millis(60));
    cx.run_until_parked();
    panel.update(cx, |p, _| assert!(!p.composer_state.native_pending));
}

#[gpui_kit::test]
fn native_clear_acceptance_only_edits_and_submit_calls_new_session(
    cx: &mut gpui_kit::TestAppContext,
) {
    let (_, panel, cx) = crate::panel::tests::setup(cx, 0);
    let created = std::rc::Rc::new(std::cell::Cell::new(0));
    let count = created.clone();
    panel.update_in(cx, |p, window, cx| {
        p.set_new_session_sink(std::rc::Rc::new(move |done, window, cx| {
            count.set(count.get() + 1);
            window.defer(cx, move |w, cx| done(Ok(()), w, cx));
        }));
        p.set_composer_value("/cl".into(), window, cx);
        p.composer_state.completion.query = Some(('/', 0..3, "cl".into()));
        p.composer_state.completion.entries = vec!["clear".into()];
        p.accept_completion(window, cx);
        assert_eq!(created.get(), 0);
        assert_eq!(
            p.composer_state.composer.read(cx).value().as_ref(),
            "/clear "
        );
        p.submit_draft(window, cx);
        assert_eq!(created.get(), 1);
        assert_eq!(
            p.composer_state.composer.read(cx).value().as_ref(),
            "/clear "
        );
    });
    cx.run_until_parked();
    panel.update_in(cx, |p, window, cx| {
        assert!(p.composer_state.composer.read(cx).value().is_empty());
        p.set_composer_value("/new unexpected".into(), window, cx);
        p.submit_draft(window, cx);
        assert_eq!(created.get(), 1);
        assert_eq!(
            p.composer_state.composer.read(cx).value().as_ref(),
            "/new unexpected"
        );
    });
}

#[gpui_kit::test]
fn native_menu_precedence_and_abort_during_compact_preserve_routing(
    cx: &mut gpui_kit::TestAppContext,
) {
    let (mut source, resource, panel, cx) = crate::panel::tests::setup_source(cx, 0);
    source.resource.attach_runtime(7).unwrap();
    source.publish(&resource, cx);
    let stopped = std::rc::Rc::new(std::cell::Cell::new(false));
    let stop = stopped.clone();
    panel.update_in(cx, |p, window, cx| {
        p.composer_state.completion.catalog = Some(vec![
            "compact".into(),
            "skill:design".into(),
            "extension".into(),
        ]);
        p.composer_state.completion.query = Some(('/', 0..1, "".into()));
        p.filter_commands();
        assert_eq!(
            &p.composer_state.completion.entries[..4],
            &["compact", "clear", "new", "abort"]
        );
        assert_eq!(
            p.composer_state
                .completion
                .entries
                .iter()
                .filter(|name| *name == "compact")
                .count(),
            1
        );
        p.set_stop_sink(std::rc::Rc::new(move |_, _| stop.set(true)));
        p.composer_state.native_pending = true;
        p.set_composer_value("/abort".into(), window, cx);
        p.submit_draft(window, cx);
        assert!(stopped.get());
        assert!(p.composer_state.composer.read(cx).value().is_empty());
        p.composer_state.native_pending = false;
        p.set_composer_value("/clear".into(), window, cx);
        let image = octarium_domain::session::PromptImage {
            mime_type: "image/png".into(),
            data: "bytes".into(),
            display_name: None,
        };
        assert!(p.submit_native("/clear", &[image], window, cx));
        assert_eq!(
            p.composer_state.composer.read(cx).value().as_ref(),
            "/clear"
        );
        assert!(p.notice.is_some());
    });
}
#[gpui_kit::test]
fn native_new_receipt_preserves_latest_editor_for_success_and_refusal(
    cx: &mut gpui_kit::TestAppContext,
) {
    for accepted in [true, false] {
        let (_, panel, cx) = crate::panel::tests::setup(cx, 0);
        let pending = std::rc::Rc::new(std::cell::RefCell::new(
            None::<crate::panel::NewSessionCompletion>,
        ));
        let sink = pending.clone();
        panel.update_in(cx, |p, w, cx| {
            p.set_new_session_sink(std::rc::Rc::new(move |done, _, _| {
                *sink.borrow_mut() = Some(done)
            }));
            p.set_composer_value("/new  ".into(), w, cx);
            p.submit_draft(w, cx);
            assert_eq!(
                p.composer_state.composer.read(cx).value().as_ref(),
                "/new  "
            );
            p.set_composer_value("latest edit".into(), w, cx);
            p.store_draft(cx);
        });
        let done = pending.borrow_mut().take().unwrap();
        cx.update(|w, cx| {
            done(
                if accepted {
                    Ok(())
                } else {
                    Err("registration refused".into())
                },
                w,
                cx,
            )
        });
        panel.update(cx, |p, cx| {
            assert_eq!(
                p.composer_state.composer.read(cx).value().as_ref(),
                "latest edit"
            );
            assert!(!p.composer_state.native_pending);
            assert_eq!(p.notice.is_some(), !accepted);
        });
    }
}
