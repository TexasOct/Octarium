//! Borrowed read compatibility through public Backend observations and Root.
use std::sync::{Arc, Mutex, mpsc};

use octarium_api::{
    Backend, Command, CommandResult, Query, QueryResult,
    requests::{RequestHandle, RequestPoll},
};
use octarium_service::{LocalBackend, LocalBackendConfig, LocalBackendWorker};
use octarium_sessions::service::RuntimeAdapter;
use octarium_store::{
    persistence::{DraftStore, UiMetadataStore},
    workspaces::WorkspaceRegistryAdapter,
};

use super::{paint_revealed as paint, stream_adapters::LegacyTranscriptRead, *};
use crate::{
    panel::presentation::{DisplayBody, Presentation},
    resource::{StoredRevision, TranscriptRead},
};

const BOUND: Duration = Duration::from_secs(10);

mod client_presentation;
mod typed_queue;

#[derive(Default)]
struct Trace {
    running: bool,
    starts: usize,
    commands: Vec<Value>,
    events: Vec<RuntimeEvent>,
}

struct FakeRuntime(Arc<Mutex<Trace>>);

impl octarium_agent_protocol::QueueCustody for FakeRuntime {
    fn reserve(&mut self, _: &SessionId, generation: u64) -> bool {
        // Trace owns all original events until mem::take in poll. This fixture
        // has one generation and never stops/replaces its event source.
        generation == 1 && self.0.lock().unwrap().running
    }
    fn drained(&mut self, _: &SessionId, _: u64) -> bool {
        false // This fixture supplies no physical producer join/drain proof.
    }
    fn release(&mut self, _: &SessionId, _: u64) {}
}

impl RuntimeAdapter for FakeRuntime {
    fn queue_custody(&mut self) -> Option<&mut dyn octarium_agent_protocol::QueueCustody> {
        Some(self)
    }
    fn status(&self, _: &SessionId) -> octarium_agent_protocol::AgentStatus {
        if self.0.lock().unwrap().running {
            octarium_agent_protocol::AgentStatus::Running { generation: 1 }
        } else {
            octarium_agent_protocol::AgentStatus::NotRunning
        }
    }

    fn start(
        &mut self,
        request: octarium_agent_protocol::AgentLaunchRequest,
    ) -> Result<octarium_agent_protocol::AgentStartResult, octarium_agent_protocol::AgentStartError>
    {
        let native = octarium_agent_protocol::NativeSessionIdentity::new(
            request.session.clone(),
            request.resume.clone().unwrap_or_else(|| {
                octarium_agent_protocol::NativeSessionRef::file(
                    request
                        .storage_root
                        .as_ref()
                        .expect("fixture storage authority")
                        .join(format!("{}.jsonl", request.session.0)),
                )
            }),
        );
        let mut trace = self.0.lock().unwrap();
        trace.running = true;
        trace.starts += 1;
        Ok(octarium_agent_protocol::AgentStartResult::new(1, native))
    }

    fn send(
        &mut self,
        _: &SessionId,
        command: octarium_agent_protocol::SessionIntent,
    ) -> Result<octarium_agent_protocol::Receipt, octarium_agent_protocol::AgentCommandError> {
        let mut trace = self.0.lock().unwrap();
        trace
            .commands
            .push(octarium_pi::agent::commands::encode_intent(command)?);
        Ok(octarium_agent_protocol::Receipt::new(format!(
            "fixture-{}",
            trace.commands.len()
        )))
    }

    fn extension_response_typed(
        &mut self,
        _: &SessionId,
        _: octarium_agent_protocol::ExtensionReply,
    ) -> Result<(), octarium_agent_protocol::AgentCommandError> {
        panic!("reader never replies to extensions")
    }

    fn stop(&mut self, _: &SessionId, _: Duration) -> octarium_agent_protocol::AgentStopOutcome {
        panic!("reader never schedules stop")
    }

    fn poll(&mut self) -> Vec<octarium_agent_protocol::AgentEnvelope> {
        let mut trace = self.0.lock().unwrap();
        std::mem::take(&mut trace.events)
            .into_iter()
            .map(|event| {
                let accepted = match &event.kind {
                    octarium_pi::process::RuntimeEventKind::Record(
                        octarium_pi::protocol::DecodedRecord::Response(response),
                    ) => trace
                        .commands
                        .iter()
                        .enumerate()
                        .find(|(index, _)| {
                            response.id.as_deref()
                                == Some(format!("fixture-{}", index + 1).as_str())
                        })
                        .and_then(|(_, command)| command["type"].as_str()),
                    _ => None,
                };
                octarium_pi::agent::runtime::normalize_event(event, accepted)
            })
            .collect()
    }
}

// Releasing this guard also unblocks a held catalog on assertion unwind.
struct Release(Option<mpsc::Sender<()>>);
impl Drop for Release {
    fn drop(&mut self) {
        if let Some(sender) = self.0.take() {
            let _ = sender.send(());
        }
    }
}

struct Fixture {
    inline_jobs: bool,
    backend: LocalBackend,
    worker: LocalBackendWorker<FakeRuntime>,
    key: octarium_api::SessionKey,
    trace: Arc<Mutex<Trace>>,
    entered: mpsc::Receiver<()>,
    release: Release,
    saved: PathBuf,
    bytes: Vec<u8>,
    _dir: tempfile::TempDir,
}

impl Fixture {
    /// Query completion precedes the atomic published snapshot barrier. Both
    /// client-presentation and reader cases consume this actual source.
    fn observation(
        &mut self,
    ) -> (
        octarium_api::identity::EventCursor,
        Arc<octarium_api::snapshots::SessionSnapshot>,
    ) {
        self.snapshot();
        let bootstrap = self
            .backend
            .snapshot_subscribe(
                vec![octarium_api::identity::ResourceKey::Session(
                    self.key.clone(),
                )],
                None,
            )
            .unwrap();
        let cursor = bootstrap.snapshot.cursor;
        let snapshot = bootstrap
            .snapshot
            .sessions
            .into_iter()
            .find(|snapshot| snapshot.key == self.key)
            .unwrap();
        (cursor, snapshot)
    }

    fn new() -> Self {
        Self::with_inline_jobs(false)
    }

    // Root queue tests assert public admission, payloads and controls. They do
    // not assert thread scheduling; held-reader cases retain the threaded path.
    fn new_queue() -> Self {
        Self::with_inline_jobs(true)
    }

    fn with_inline_jobs(inline_jobs: bool) -> Self {
        use crate::domain::workspace::{WorkspaceDefinition, WorkspaceId};
        let dir = tempfile::tempdir().unwrap();
        let project_root = dir.path().join("project");
        let session_root = dir.path().join("sessions");
        std::fs::create_dir_all(&project_root).unwrap();
        std::fs::create_dir_all(&session_root).unwrap();
        let metadata_path = dir.path().join("metadata.json");
        let metadata = UiMetadataStore::new(&metadata_path);
        let drafts = DraftStore::for_metadata_path(&metadata_path);
        let backend_id = octarium_api::BackendId::parse("transcript-read").unwrap();
        let registry = WorkspaceRegistryAdapter::migrate_and_open(
            &metadata,
            &drafts,
            "reader",
            backend_id.clone(),
        )
        .unwrap();
        let CommandResult::ProjectRegistered(project) = registry
            .register_project(project_root.clone(), "Reader".into(), None)
            .unwrap()
        else {
            panic!("registered project")
        };
        let workspace_id = WorkspaceId::parse("reader-workspace").unwrap();
        registry
            .register_workspace(WorkspaceDefinition {
                id: workspace_id.clone(),
                project_id: project.id.clone(),
                name: "Reader".into(),
                session_ids: vec![],
            })
            .unwrap();
        let workspace = octarium_api::WorkspaceKey {
            backend: backend_id.clone(),
            workspace: workspace_id,
        };
        let key = octarium_api::SessionKey {
            workspace: workspace.clone(),
            session: SessionId::new("reader-session"),
        };
        let saved = session_root.join("filename-is-not-identity.jsonl");
        let records = [
            json!({"type":"session","version":3,"id":key.session.0,"cwd":project_root}),
            json!({"type":"model_change","id":"model","parentId":null,"provider":"p","modelId":"a"}),
            json!({"type":"message","id":"user","parentId":"model","message":{"role":"user","content":"中文  exact\n\tbytes 🦀"}}),
        ];
        let bytes = records
            .iter()
            .map(|v| format!("{v}\n"))
            .collect::<String>()
            .into_bytes();
        std::fs::write(&saved, &bytes).unwrap();
        let trace = Arc::new(Mutex::new(Trace::default()));
        let (entered_tx, entered) = mpsc::channel();
        let (release_tx, release_rx) = mpsc::channel();
        let release_rx = Mutex::new(Some(release_rx));
        let (backend, worker) = crate::test_support::backend::compose_with_spawner(
            LocalBackendConfig {
                backend_id,
                workspace,
                capabilities: octarium_api::Capabilities {
                    sessions: true,
                    settings: true,
                    extensions: true,
                    files: true,
                    file_save: true,
                    workspace_registry: true,
                    request_capacity: std::num::NonZeroUsize::new(256).unwrap(),
                    subscription_capacity: std::num::NonZeroUsize::new(256).unwrap(),
                    lifetime: octarium_api::LocalLifetimePolicy::desktop(),
                },
                offline_reader: Arc::new(move |_| {
                    if !inline_jobs && let Some(receiver) = release_rx.lock().unwrap().take() {
                        entered_tx.send(()).unwrap();
                        receiver.recv_timeout(BOUND).map_err(|e| e.to_string())?;
                    }
                    serde_json::from_value(json!({
                        "models":[{"provider":"p","id":"a","name":"A","reasoning":false}],
                        "capabilities":[{"model":{"provider":"p","modelId":"a"},"levels":["off"],"defaultThinking":"off","continuationThinking":"off","isVirtual":false}],
                        "default":{"model":{"provider":"p","modelId":"a"},"thinking":"off"}
                    })).map_err(|e| e.to_string())
                }),
            },
            FakeRuntime(trace.clone()),
            if inline_jobs {
                octarium_sessions::service::WorkerSpawner::new(|job| job())
            } else {
                octarium_sessions::service::WorkerSpawner::threaded()
            },
            session_root,
            &project.id,
            registry,
            octarium_pi::test_support::registration(),
            None,
        );
        Self {
            inline_jobs,
            backend,
            worker,
            key,
            trace,
            entered,
            release: Release(Some(release_tx)),
            saved,
            bytes,
            _dir: dir,
        }
    }

    #[track_caller]
    fn complete<T: Clone>(&mut self, handle: &RequestHandle<T>) -> T {
        let caller = std::panic::Location::caller();
        let deadline = Instant::now() + BOUND;
        loop {
            self.worker.pump();
            if let RequestPoll::Ready(result) = handle.try_poll().unwrap() {
                return result.unwrap_or_else(|error| {
                    panic!(
                        "original request {:?} from {caller} failed: {error:?}",
                        handle.id()
                    )
                });
            }
            assert!(
                Instant::now() < deadline,
                "original request completion deadline"
            );
            std::thread::yield_now();
        }
    }

    fn snapshot(&mut self) -> octarium_api::snapshots::SessionSnapshot {
        let handle = self
            .backend
            .query(Query::Session {
                session: self.key.clone(),
            })
            .unwrap();
        let QueryResult::Session(snapshot) = self.complete(&handle) else {
            panic!("actual session query")
        };
        *snapshot
    }

    fn open(&mut self) {
        let discovery = self
            .backend
            .query(Query::DiscoverSessions {
                workspace: self.key.workspace.clone(),
            })
            .unwrap();
        assert!(matches!(
            self.complete(&discovery),
            QueryResult::Sessions(_)
        ));
        let open = self
            .backend
            .command(Command::OpenSession {
                session: self.key.clone(),
            })
            .unwrap();
        self.complete(&open);
        if !self.inline_jobs {
            self.entered
                .recv_timeout(BOUND)
                .expect("catalog worker entered");
            let held = self.snapshot();
            assert!(held.settings.catalog_loading);
        }
        assert_eq!(self.trace.lock().unwrap().starts, 0);
        drop(self.release.0.take().map(|sender| Release(Some(sender))));
        let refresh = self
            .backend
            .command(Command::Settings {
                session: self.key.clone(),
                intent: octarium_api::commands::SettingsIntent::Refresh,
            })
            .unwrap();
        self.complete(&refresh);
        let history = self
            .backend
            .query(Query::History {
                session: self.key.clone(),
                since: None,
            })
            .unwrap();
        assert!(matches!(self.complete(&history), QueryResult::History(_)));
        assert_eq!(std::fs::read(&self.saved).unwrap(), self.bytes);
    }

    fn event(&mut self, event: PiEvent) {
        self.trace.lock().unwrap().events.push(RuntimeEvent {
            observation: octarium_agent_protocol::AgentObservation::synthetic(),
            session_id: self.key.session.clone(),
            generation: 1,
            kind: RuntimeEventKind::Record(crate::pi::protocol::DecodedRecord::Event(Box::new(
                event,
            ))),
        });
    }
}

fn assert_borrows(snapshot: &octarium_api::snapshots::SessionSnapshot) {
    let read = TranscriptRead::from_snapshot(snapshot);
    assert!(std::ptr::eq(
        read.timeline,
        snapshot.conversation.timeline.as_slice()
    ));
    assert!(std::ptr::eq(read.phase, &snapshot.conversation.phase));
    assert!(std::ptr::eq(
        read.completed,
        snapshot.transcript.completed.as_slice()
    ));
    assert!(
        read.sources
            .matches(&StoredRevision::Canonical(snapshot.transcript.sources))
    );
    assert!(
        read.stream
            .matches(&StoredRevision::Canonical(snapshot.transcript.stream))
    );
    if let Some(stream) = read.streaming {
        assert!(std::ptr::eq(
            stream,
            snapshot.conversation.streaming.as_ref().unwrap()
        ));
    }
    if let Some(active) = read.active {
        assert!(std::ptr::eq(
            active,
            snapshot.transcript.active.as_ref().unwrap()
        ));
    }
    if let Some(retained) = read.retained {
        assert!(std::ptr::eq(
            retained,
            snapshot.transcript.retained.as_ref().unwrap()
        ));
    }
}

#[test]
fn public_saved_snapshot_borrows_exact_history_and_reuses_cached_projection() {
    let mut fixture = Fixture::new();
    fixture.open();
    let (_, snapshot) = fixture.observation();
    assert_borrows(&snapshot);
    assert_eq!(snapshot.summary.session_file.as_ref(), Some(&fixture.saved));
    let mut projection = Presentation::default();
    assert!(projection.update_read(TranscriptRead::from_snapshot(&snapshot), |_, _| true));
    let rows = projection.rows.clone();
    let visits = projection.committed_visits();
    let atoms = projection.formatted_atoms();
    assert!(!projection.update_read(TranscriptRead::from_snapshot(&snapshot), |_, _| true));
    assert_eq!(projection.rows, rows);
    assert_eq!(projection.committed_visits(), visits);
    assert_eq!(projection.formatted_atoms(), atoms);
    assert!(rows.iter().any(|row| matches!(&row.body, DisplayBody::Prose { blocks, .. } if blocks.iter().any(|block| block.text.as_ref().is_some_and(|text| text.as_ref() == "中文  exact\n\tbytes 🦀")))));
    assert_eq!(fixture.trace.lock().unwrap().starts, 0);
    assert!(fixture.trace.lock().unwrap().commands.is_empty());
    assert_eq!(std::fs::read(&fixture.saved).unwrap(), fixture.bytes);
}

#[test]
fn public_runtime_snapshots_match_legacy_sparse_tokens_and_completion_keys() {
    use crate::domain::session::message::MessageDelta;
    let mut fixture = Fixture::new();
    fixture.open();
    let history = fixture
        .backend
        .query(Query::History {
            session: fixture.key.clone(),
            since: None,
        })
        .unwrap();
    let QueryResult::History(batch) = fixture.complete(&history) else {
        panic!("history receipt")
    };
    let snapshot = fixture.snapshot();
    let mut legacy = crate::sessions::SessionResource::new(snapshot.summary.clone());
    legacy
        .conversation_mut()
        .apply_history_batch(batch, crate::domain::HistoryApplyMode::Full);
    let prompt = fixture
        .backend
        .command(Command::Prompt {
            session: fixture.key.clone(),
            text: "fixture prompt".into(),
            mode: octarium_api::commands::PromptMode::Prompt,
        })
        .unwrap();
    assert!(matches!(
        fixture.complete(&prompt),
        CommandResult::Delivered(_)
    ));
    assert_eq!(fixture.trace.lock().unwrap().starts, 1);
    legacy.attach_runtime(1).unwrap();
    let mut typed = Presentation::default();
    let mut retained = Presentation::default();
    let mut previous_stream = fixture.snapshot().transcript.stream;
    let stages = [
        PiEvent::MessageUpdate {
            delta: MessageDelta::Thinking {
                index: 3,
                delta: "中文 thought".into(),
            },
        },
        PiEvent::MessageUpdate {
            delta: MessageDelta::Text {
                index: 7,
                delta: "  exact 🦀".into(),
            },
        },
        PiEvent::MessageUpdate {
            delta: MessageDelta::Text {
                index: 7,
                delta: "\n\ttoken".into(),
            },
        },
        PiEvent::MessageEnd {
            message: NormalizedMessage::new(
                MessageRole::Assistant,
                vec![
                    ContentBlock::Thinking("中文 thought".into()),
                    ContentBlock::Text("  exact 🦀\n\ttoken".into()),
                ],
                json!({"role":"assistant"}),
            ),
        },
        PiEvent::MessageStart {
            message: NormalizedMessage::new(
                MessageRole::Assistant,
                vec![ContentBlock::Text("handoff".into())],
                json!({"role":"assistant"}),
            ),
        },
        PiEvent::MessageEnd {
            message: NormalizedMessage::new(
                MessageRole::Assistant,
                vec![ContentBlock::Text("handoff exact".into())],
                json!({"role":"assistant"}),
            ),
        },
        PiEvent::MessageStart {
            message: NormalizedMessage::new(
                MessageRole::Assistant,
                vec![ContentBlock::Thinking("  \n".into())],
                json!({"role":"assistant"}),
            ),
        },
        PiEvent::MessageEnd {
            message: NormalizedMessage::new(
                MessageRole::Assistant,
                vec![ContentBlock::Thinking("  \n".into())],
                json!({"role":"assistant"}),
            ),
        },
        PiEvent::MessageStart {
            message: {
                let mut hidden = NormalizedMessage::new(
                    MessageRole::Assistant,
                    vec![ContentBlock::Text("hidden exact".into())],
                    json!({"role":"assistant"}),
                );
                hidden.visibility = crate::domain::session::message::MessageVisibility::Hidden;
                hidden
            },
        },
        PiEvent::MessageEnd {
            message: {
                let mut hidden = NormalizedMessage::new(
                    MessageRole::Assistant,
                    vec![ContentBlock::Text("hidden exact".into())],
                    json!({"role":"assistant"}),
                );
                hidden.visibility = crate::domain::session::message::MessageVisibility::Hidden;
                hidden
            },
        },
        PiEvent::MessageEnd {
            message: NormalizedMessage::new(
                MessageRole::Assistant,
                vec![ContentBlock::ToolCall {
                    id: "paired".into(),
                    name: "read".into(),
                    arguments: json!({"path":"/中文"}),
                    argument_buffer: String::new(),
                }],
                json!({"role":"assistant"}),
            ),
        },
        PiEvent::MessageStart {
            message: {
                let mut output = NormalizedMessage::new(
                    MessageRole::ToolResult,
                    vec![ContentBlock::Text("pair exact".into())],
                    json!({"role":"toolResult"}),
                );
                output.tool_call_id = Some("paired".into());
                output.tool_name = Some("read".into());
                output
            },
        },
        PiEvent::MessageEnd {
            message: {
                let mut output = NormalizedMessage::new(
                    MessageRole::ToolResult,
                    vec![ContentBlock::Text("pair exact\n\toutput".into())],
                    json!({"role":"toolResult"}),
                );
                output.tool_call_id = Some("paired".into());
                output.tool_name = Some("read".into());
                output
            },
        },
        PiEvent::MessageStart {
            message: NormalizedMessage::new(
                MessageRole::Assistant,
                vec![ContentBlock::Text("retained partial".into())],
                json!({"role":"assistant"}),
            ),
        },
    ];
    let mut handoff_key = None;
    for (index, event) in stages.into_iter().enumerate() {
        legacy.apply_session_event((event.clone()).into());
        fixture.event(event);
        let deadline = Instant::now() + BOUND;
        let snapshot = loop {
            let snapshot = fixture.snapshot();
            if snapshot.transcript.stream > previous_stream {
                break snapshot;
            }
            assert!(Instant::now() < deadline, "public routed event deadline");
            std::thread::yield_now();
        };
        previous_stream = snapshot.transcript.stream;
        assert_borrows(&snapshot);
        assert_eq!(
            snapshot.conversation.timeline,
            legacy.conversation().timeline
        );
        assert_eq!(
            snapshot.conversation.streaming,
            legacy.conversation().streaming
        );
        let visits = typed.committed_visits();
        let matches = typed.matched_atoms();
        typed.update_read(TranscriptRead::from_snapshot(&snapshot), |_, _| true);
        retained.update_read(TranscriptRead::from_legacy(&legacy), |_, _| true);
        assert_eq!(typed.rows, retained.rows);
        if index == 1 || index == 2 {
            assert_eq!(
                typed.committed_visits(),
                visits,
                "tokens do not revisit committed payload"
            );
            assert_eq!(
                typed
                    .rows
                    .iter()
                    .rev()
                    .find(|row| !row.sources.is_empty())
                    .unwrap()
                    .sources[0]
                    .block_index,
                7
            );
        }
        if index == 2 {
            assert_eq!(
                typed.matched_atoms(),
                matches,
                "token-only topology stays cached"
            );
        }
        if index == 4 {
            handoff_key = Some(
                typed
                    .rows
                    .iter()
                    .rev()
                    .find(|row| !row.sources.is_empty())
                    .unwrap()
                    .key,
            );
        }
        if index == 5 {
            assert!(!snapshot.transcript.completed.is_empty());
            let (row, _) = typed
                .source_location(snapshot.conversation.timeline.len() - 1, 0)
                .expect("completed source row");
            assert_eq!(Some(typed.rows[row].key), handoff_key);
        }
        if index == 8 {
            assert!(snapshot.conversation.streaming_hidden);
            assert!(
                !typed
                    .rows
                    .iter()
                    .any(|row| matches!(row.body, DisplayBody::Placeholder))
            );
        }
        if index == 11 || index == 12 {
            assert!(typed.rows.iter().any(|row| matches!(&row.body, DisplayBody::Information(info) if info.sections.len() == 2)));
        }
    }
    let work_start = fixture
        .snapshot()
        .conversation
        .work_started_at
        .unwrap()
        .min(legacy.conversation().work_started_at.unwrap());
    let original_content = legacy.conversation().timeline.clone();
    legacy.note_exit(None);
    {
        let mut trace = fixture.trace.lock().unwrap();
        trace.running = false;
        trace.events.push(RuntimeEvent {
            observation: octarium_agent_protocol::AgentObservation::synthetic(),
            session_id: fixture.key.session.clone(),
            generation: 1,
            kind: RuntimeEventKind::Exited { code: None },
        });
    }
    let deadline = Instant::now() + BOUND;
    let retired = loop {
        let snapshot = fixture.snapshot();
        if snapshot.transcript.retained.is_some() {
            break snapshot;
        }
        assert!(Instant::now() < deadline, "retained public exit deadline");
        std::thread::yield_now();
    };
    assert_borrows(&retired);
    assert!(retired.transcript.active.is_none());
    assert_eq!(
        retired.conversation.timeline.len(),
        original_content.len() + 1
    );
    assert_eq!(
        legacy.conversation().timeline.len(),
        original_content.len() + 1
    );
    assert_eq!(
        &retired.conversation.timeline[..original_content.len()],
        original_content.as_slice()
    );
    assert_eq!(
        &legacy.conversation().timeline[..original_content.len()],
        original_content.as_slice()
    );
    assert!(retired.conversation.work_started_at.is_none());
    assert!(legacy.conversation().work_started_at.is_none());
    typed.update_read(TranscriptRead::from_snapshot(&retired), |_, _| true);
    retained.update_read(TranscriptRead::from_legacy(&legacy), |_, _| true);
    // Separate reducers observe start/exit at different real instants. Keep
    assert_eq!(typed.rows.len(), 8);
    assert_eq!(retained.rows.len(), 8);
    for (rows, timeline) in [
        (&typed.rows, &retired.conversation.timeline[..]),
        (&retained.rows, &legacy.conversation().timeline[..]),
    ] {
        assert!(
            matches!(&rows[6].body, DisplayBody::Prose { blocks, .. } if blocks.len() == 1 && blocks[0].text.as_deref() == Some("retained partial"))
        );
        assert_eq!(rows[6].sources.len(), 1);
        assert!(rows[6].sources[0].timeline_index.is_none());
        assert!(rows[6].sources[0].epoch.is_some());
        assert_eq!(rows[7].sources.len(), 1);
        assert_eq!(
            rows[7].sources[0].timeline_index,
            Some(original_content.len())
        );
        assert!(rows[7].sources[0].epoch.is_none());
        let DisplayBody::WorkDuration(elapsed) = rows[7].body else {
            unreachable!()
        };
        assert_eq!(
            timeline[original_content.len()],
            TimelineItem::WorkDuration(elapsed)
        );
    }
    // exact content/key/source parity and compare the measured rows' shape,
    // bounding both durations by the observed lifetime of these fixture runs.
    let elapsed = Instant::now().saturating_duration_since(work_start);
    let mut expected = retained.rows.clone();
    let mut measured = 0;
    for (actual, expected) in typed.rows.iter().zip(&mut expected) {
        if let (DisplayBody::WorkDuration(actual), DisplayBody::WorkDuration(expected)) =
            (&actual.body, &mut expected.body)
        {
            assert!(*actual <= elapsed);
            assert!(*expected <= elapsed);
            *expected = *actual;
            measured += 1;
        }
    }
    assert_eq!(measured, 1);
    assert_eq!(typed.rows, expected);
    assert_eq!(std::fs::read(&fixture.saved).unwrap(), fixture.bytes);
}

#[gpui_kit::test]
fn root_read_route_keeps_entities_keys_and_exact_virtual_copy(cx: &mut TestAppContext) {
    let source = r#"{"中文":"  exact 🦀","line":"\n"}"#;
    let (mut presentation_source, resource, panel, cx) = setup_source(cx, 0);
    activate(&panel, true, cx);
    presentation_source.resource.apply_session_event(
        (PiEvent::MessageEnd {
            message: NormalizedMessage::new(
                MessageRole::Assistant,
                vec![ContentBlock::Text(source.into())],
                json!({"role":"assistant"}),
            ),
        })
        .into(),
    );
    presentation_source.publish(&resource, cx);
    for _ in 0..4 {
        paint(&panel, cx);
    }
    let before = panel.read_with(cx, |panel, _| {
        (
            panel.transcript.scroller.entity_id(),
            panel.composer_state.composer.entity_id(),
            panel.transcript.presentation.borrow().rows.clone(),
        )
    });
    panel.update_in(cx, |panel, window, cx| {
        panel.set_locale(
            crate::domain::settings::locale::SupportedLocale::ZhCn,
            window,
            cx,
        )
    });
    activate(&panel, false, cx);
    activate(&panel, true, cx);
    for _ in 0..4 {
        paint(&panel, cx);
    }
    assert_eq!(
        before,
        panel.read_with(cx, |panel, _| (
            panel.transcript.scroller.entity_id(),
            panel.composer_state.composer.entity_id(),
            panel.transcript.presentation.borrow().rows.clone()
        ))
    );
    let bounds = cx.update(|window, _| {
        window
            .within("session-row-0")
            .find("session-message-content")
            .bounds()
    });
    cx.simulate_click(
        bounds.origin + gpui_kit::point(gpui_kit::px(12.), gpui_kit::px(10.)),
        gpui_kit::Modifiers::default(),
    );
    cx.simulate_keystrokes("cmd-a");
    for _ in 0..4 {
        paint(&panel, cx);
    }
    cx.simulate_keystrokes("cmd-c");
    assert_eq!(
        cx.update(|_, cx| cx.read_from_clipboard().and_then(|item| item.text())),
        Some(source.into())
    );
    resource.read_with(cx, |resource, _| {
        let read = resource.transcript_read().unwrap();
        assert!(std::ptr::eq(
            read.timeline,
            resource.conversation().unwrap().timeline.as_slice()
        ));
        assert!(std::ptr::eq(
            read.phase,
            &resource.conversation().unwrap().phase
        ));
    });
}

#[gpui_kit::test]
fn root_read_route_preserves_disclosure_and_wheel_pause_across_theme(cx: &mut TestAppContext) {
    let (mut presentation_source, resource, panel, cx) = setup_source(cx, 120);
    activate(&panel, true, cx);
    presentation_source.resource.apply_session_event(
        (PiEvent::MessageEnd {
            message: NormalizedMessage::new(
                MessageRole::Assistant,
                vec![ContentBlock::Thinking(
                    "中文 disclosure\n  exact detail".into(),
                )],
                json!({"role":"assistant"}),
            ),
        })
        .into(),
    );
    presentation_source.publish(&resource, cx);
    for _ in 0..4 {
        paint(&panel, cx);
    }
    let display = panel.read_with(cx, |panel, _| {
        panel
            .transcript
            .presentation
            .borrow()
            .rows
            .last()
            .unwrap()
            .key
            .disclosure()
    });
    cx.update(|window, cx| window.click(format!("{display}-header"), cx));
    for _ in 0..4 {
        paint(&panel, cx);
    }
    assert!(resource.read_with(cx, |resource, _| resource.is_expanded(&display)));
    let viewport = panel.read_with(cx, |panel, cx| {
        panel.transcript.scroller.read(cx).viewport_bounds()
    });
    cx.simulate_event(gpui_kit::ScrollEvent {
        position: viewport.center(),
        delta: gpui_kit::ScrollDelta::Pixels(gpui_kit::point(gpui_kit::px(0.), gpui_kit::px(800.))),
        ..Default::default()
    });
    for _ in 0..4 {
        paint(&panel, cx);
    }
    assert!(!panel.read_with(cx, |panel, cx| {
        panel.transcript.scroller.read(cx).is_following_tail()
    }));
    let before = panel.read_with(cx, |panel, cx| {
        (
            panel.transcript.scroller.entity_id(),
            panel.transcript.scroller.read(cx).navigation(),
        )
    });
    cx.update(|window, cx| {
        crate::theme::register_themes(cx);
        crate::theme::apply_theme(
            crate::theme::ThemePreset::Teal,
            crate::theme::AppearancePreference::Dark,
            window,
            cx,
        );
    });
    for _ in 0..4 {
        paint(&panel, cx);
    }
    assert_eq!(
        before,
        panel.read_with(cx, |panel, cx| (
            panel.transcript.scroller.entity_id(),
            panel.transcript.scroller.read(cx).navigation()
        ))
    );
    assert!(!panel.read_with(cx, |panel, cx| {
        panel.transcript.scroller.read(cx).is_following_tail()
    }));
    assert!(resource.read_with(cx, |resource, _| resource.is_expanded(&display)));
}
