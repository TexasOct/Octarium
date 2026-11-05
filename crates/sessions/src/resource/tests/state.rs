use super::{
    ComposerMode, IdentityError, OpenTabRegistry, OpenTabResult, Path, PathBuf, PiEvent,
    RestorePathError, RestoredPathStatus, RoutedEvent, RuntimeState, ScrollAnchor, SessionId,
    SessionResource, WorkspaceFileId, WorkspaceId, WorkspaceRestoreResolver, WorkspaceTabKey,
    message_end, pi_event, queue_update, resource, summary, tempdir,
};

#[test]
fn startup_uses_the_prompt_draft_without_touching_steering() {
    let mut resource = resource("session-1");
    resource.set_composer_mode(ComposerMode::Steer);
    resource.drafts_mut().prompt = "first prompt".into();
    resource.drafts_mut().steer = "queued steer".into();
    resource.attach_runtime(1).unwrap();

    assert_eq!(resource.runtime_state(), &RuntimeState::Starting);
    assert!(resource.has_active_work()); // Close still needs a decision.
    assert!(!resource.uses_queue_drafts());
    // Both composer adapters select Prompt while Starting; the controller
    // clears this same slot after successful plain delivery.
    if !resource.uses_queue_drafts() {
        resource.drafts_mut().prompt.clear();
    }
    assert!(resource.drafts().prompt.is_empty());
    assert_eq!(resource.drafts().steer, "queued steer");
}

#[test]
fn startup_to_idle_or_running_switches_only_the_delivery_policy() {
    let mut idle = resource("idle");
    idle.attach_runtime(1).unwrap();
    assert!(!idle.uses_queue_drafts());
    assert_eq!(
        idle.route_runtime_event((pi_event("idle", 1, PiEvent::AgentSettled)).into()),
        RoutedEvent::Applied
    );
    assert_eq!(idle.runtime_state(), &RuntimeState::Idle);
    assert!(!idle.uses_queue_drafts());

    let mut running = resource("running");
    running.attach_runtime(1).unwrap();
    assert!(!running.uses_queue_drafts());
    assert_eq!(
        running.route_runtime_event((pi_event("running", 1, PiEvent::AgentStart)).into()),
        RoutedEvent::Applied
    );
    assert_eq!(running.runtime_state(), &RuntimeState::Running);
    assert!(running.uses_queue_drafts());
    running.set_composer_mode(ComposerMode::FollowUp);
    running.drafts_mut().prompt = "next plain prompt".into();
    running.drafts_mut().follow_up = "queued follow up".into();
    if running.uses_queue_drafts() && running.composer_mode() == ComposerMode::FollowUp {
        running.drafts_mut().follow_up.clear();
    }
    assert_eq!(running.drafts().prompt, "next plain prompt");
    assert!(running.drafts().follow_up.is_empty());
}

#[test]
fn independent_sessions_keep_independent_state() {
    let mut first = resource("session-a");
    let mut second = resource("session-b");
    first.attach_runtime(1).unwrap();
    second.attach_runtime(1).unwrap();

    assert_eq!(
        first.route_runtime_event((pi_event("session-a", 1, message_end("hello"))).into()),
        RoutedEvent::Applied
    );
    assert_eq!(first.conversation().timeline.len(), 1);
    assert!(second.conversation().timeline.is_empty());

    first.drafts_mut().prompt = "first draft".into();
    second.drafts_mut().prompt = "second draft".into();
    assert_eq!(first.drafts().prompt, "first draft");
    assert_eq!(second.drafts().prompt, "second draft");

    first.scroll_mut().anchor_to("entry-1", 12.0);
    assert!(!first.scroll().is_following_tail());
    assert!(second.scroll().is_following_tail());

    first.set_composer_mode(ComposerMode::FollowUp);
    assert_eq!(second.composer_mode(), ComposerMode::Steer);

    assert_eq!(
        first.route_runtime_event((pi_event("session-a", 1, queue_update(&["steer"]))).into()),
        RoutedEvent::Applied
    );
    assert_eq!(
        first.conversation().steering_queue,
        vec!["steer".to_owned()]
    );
    assert!(second.conversation().steering_queue.is_empty());

    first.set_active(true);
    assert!(first.is_active());
    assert!(!second.is_active());
    assert_ne!(first.session_id(), second.session_id());
}

#[test]
fn duplicate_open_focuses_the_retained_resource() {
    #[derive(Clone, Debug)]
    struct StubResolver {
        root: PathBuf,
    }

    impl WorkspaceRestoreResolver for StubResolver {
        fn workspace_root(&self) -> &Path {
            &self.root
        }

        fn workspace_identity(&self) -> Result<WorkspaceId, IdentityError> {
            Ok(WorkspaceId::parse("test-workset-session-resource").unwrap())
        }

        fn canonical_file_identity(
            &self,
            path: &WorkspaceFileId,
        ) -> Result<WorkspaceFileId, RestorePathError> {
            Ok(path.clone())
        }

        fn restored_path_status(
            &self,
            _path: &WorkspaceFileId,
        ) -> Result<RestoredPathStatus, RestorePathError> {
            Ok(RestoredPathStatus::Missing)
        }
    }

    let directory = tempdir().unwrap();
    let resolver = StubResolver {
        root: directory.path().to_path_buf(),
    };
    let key = WorkspaceTabKey::session(SessionId::new("session-1"));
    let mut registry: OpenTabRegistry<SessionResource> = OpenTabRegistry::new(&resolver);
    let mut builds = 0;

    match registry.open_or_focus(key.clone(), |_| {
        builds += 1;
        SessionResource::new(summary("session-1"))
    }) {
        Ok(OpenTabResult::Opened(_)) => {}
        other => panic!("expected the first open to build a resource: {other:?}"),
    }

    // The first open owns the retained resource; transient state is set on
    // the registry entry so the second open can prove it was not rebuilt.
    {
        let opened = registry
            .lookup_mut(&key)
            .unwrap()
            .expect("the resource is registered");
        opened.attach_runtime(4).unwrap();
        opened.drafts_mut().prompt = "half typed".into();
        opened.scroll_mut().anchor_to("entry-7", 12.0);
        opened.set_composer_mode(ComposerMode::FollowUp);
        opened.set_active(false);
    }

    match registry.open_or_focus(key.clone(), |_| {
        builds += 1;
        SessionResource::new(summary("session-1"))
    }) {
        Ok(OpenTabResult::FocusExisting(retained)) => {
            assert_eq!(retained.runtime_generation(), Some(4));
            assert_eq!(retained.drafts().prompt, "half typed");
            assert_eq!(retained.composer_mode(), ComposerMode::FollowUp);
            assert_eq!(
                retained.scroll().anchor().cloned(),
                Some(ScrollAnchor {
                    item_id: "entry-7".into(),
                    offset: 12.0
                })
            );
            assert!(!retained.is_active());
            // Reopening focuses the existing resource; it must not attach a
            // second runtime generation.
            assert_eq!(retained.runtime_generation(), Some(4));
        }
        other => panic!("expected the second open to focus the existing resource: {other:?}"),
    }

    assert_eq!(builds, 1);
    assert_eq!(registry.len(), 1);
}

#[test]
fn catalog_identity_is_read_only_while_mutable_fields_have_setters() {
    let mut resource = resource("session-1");
    resource.set_name(Some("Renamed".into()));
    resource.set_session_file(Some(PathBuf::from("/sessions/session-1.jsonl")));
    resource.set_unread_activity(true);
    resource.set_last_activity(42);

    assert_eq!(resource.summary().name.as_deref(), Some("Renamed"));
    assert_eq!(
        resource.summary().session_file.as_deref(),
        Some(Path::new("/sessions/session-1.jsonl"))
    );
    assert!(resource.summary().unread_activity);
    assert_eq!(resource.summary().last_activity, 42);
    // Stable identity and workspace root keep their original values.
    assert_eq!(resource.session_id(), &SessionId::new("session-1"));
    assert_eq!(
        resource.summary().workspace_root,
        PathBuf::from("/workspace")
    );
}

#[test]
fn generated_skill_live_title_matches_history_and_retains_raw_prompt() {
    for suffix in ["", "\n\nActual request"] {
        let mut resource = resource("skill");
        let text = format!(
            "<skill name=\"design\" location=\"/tmp/design.md\">\nReferences are relative to /tmp.\n\nSECRET\n</skill>{suffix}"
        );
        let raw = serde_json::json!({"role":"user", "content":text});
        let message = crate::pi::protocol::normalize_message(raw.clone());
        resource.cache_first_message(&message);
        assert_eq!(
            resource.summary().display_name_or("empty"),
            if suffix.is_empty() {
                "/skill:design"
            } else {
                "Actual request"
            }
        );
        assert_eq!(message.raw, raw);
        assert_eq!(
            crate::domain::session::catalog::first_user_text(&message).as_deref(),
            Some(text.as_str())
        );
    }
}
