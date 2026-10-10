//! Borrowed read compatibility through public Backend observations and Root.
use super::*;
use crate::ui::sessions::panel::presentation::{DisplayBody, Presentation};
use crate::ui::sessions::resource::TranscriptRead;
use minipi_api::requests::{RequestHandle, RequestPoll};
use minipi_api::{Backend, Command, CommandResult, Query, QueryResult};
use minipi_backend::backend::{LocalBackend, LocalBackendConfig, LocalBackendWorker};
use minipi_backend::files::FileServiceAdapter;
use minipi_backend::files::WorkspaceService;
use minipi_backend::persistence::{DraftStore, UiMetadataStore};
use minipi_backend::sessions::service::{RuntimeAdapter, RuntimeService, WorkerSpawner};
use minipi_backend::workspaces::WorkspaceRegistryAdapter;
use std::path::Path;
use std::sync::{Arc, Mutex, mpsc};

const BOUND: Duration = Duration::from_secs(10);

#[derive(Default)]
struct Trace {
    running: bool,
    starts: usize,
    commands: Vec<Value>,
    events: Vec<RuntimeEvent>,
}

struct FakeRuntime(Arc<Mutex<Trace>>);

impl RuntimeAdapter for FakeRuntime {
    fn status(&self, _: &SessionId) -> crate::pi::runtime::RuntimeStatus {
        if self.0.lock().unwrap().running {
            crate::pi::runtime::RuntimeStatus::Running { generation: 1 }
        } else {
            crate::pi::runtime::RuntimeStatus::NotRunning
        }
    }

    fn start_selected(
        &mut self,
        _: SessionId,
        _: &Path,
        _: &Path,
        _: Option<&Path>,
        _: &crate::pi::history::saved::RecordedSelection,
    ) -> anyhow::Result<u64> {
        let mut trace = self.0.lock().unwrap();
        trace.running = true;
        trace.starts += 1;
        Ok(1)
    }

    fn send_command(
        &mut self,
        _: &SessionId,
        command: Value,
    ) -> Result<String, crate::pi::runtime::RuntimeCommandError> {
        let mut trace = self.0.lock().unwrap();
        trace.commands.push(command);
        Ok(format!("fixture-{}", trace.commands.len()))
    }

    fn extension_response_typed(
        &mut self,
        _: &SessionId,
        _: crate::pi::protocol::ExtensionUiResponse,
    ) -> Result<(), crate::pi::runtime::RuntimeCommandError> {
        panic!("reader never replies to extensions")
    }

    fn stop(&mut self, _: &SessionId, _: Duration) -> crate::pi::runtime::RuntimeStopOutcome {
        panic!("reader never schedules stop")
    }

    fn poll(&mut self) -> Vec<RuntimeEvent> {
        std::mem::take(&mut self.0.lock().unwrap().events)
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
    backend: LocalBackend,
    worker: LocalBackendWorker<FakeRuntime>,
    key: minipi_api::SessionKey,
    trace: Arc<Mutex<Trace>>,
    entered: mpsc::Receiver<()>,
    release: Release,
    saved: PathBuf,
    bytes: Vec<u8>,
    _dir: tempfile::TempDir,
}

impl Fixture {
    fn new() -> Self {
        use crate::domain::workspace::{WorkspaceDefinition, WorkspaceId};
        let dir = tempfile::tempdir().unwrap();
        let project_root = dir.path().join("project");
        let session_root = dir.path().join("sessions");
        std::fs::create_dir_all(&project_root).unwrap();
        std::fs::create_dir_all(&session_root).unwrap();
        let metadata_path = dir.path().join("metadata.json");
        let metadata = UiMetadataStore::new(&metadata_path);
        let drafts = DraftStore::for_metadata_path(&metadata_path);
        let backend_id = minipi_api::BackendId::parse("transcript-read").unwrap();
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
        let workspace = minipi_api::WorkspaceKey {
            backend: backend_id.clone(),
            workspace: workspace_id,
        };
        let key = minipi_api::SessionKey {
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
        let runtime = RuntimeService::with_runtime(
            minipi_backend::backend::allocate_service_id(backend_id.clone()),
            FakeRuntime(trace.clone()),
            WorkerSpawner::threaded(),
            session_root,
        );
        let files = FileServiceAdapter::new(
            WorkspaceService::for_workspace(project.id.as_path(), workspace.workspace.clone())
                .unwrap(),
            workspace.clone(),
        );
        let (entered_tx, entered) = mpsc::channel();
        let (release_tx, release_rx) = mpsc::channel();
        let release_rx = Mutex::new(Some(release_rx));
        let (backend, worker) = LocalBackend::new(
            LocalBackendConfig {
                backend_id,
                workspace,
                capabilities: minipi_api::Capabilities {
                    sessions: true,
                    settings: true,
                    extensions: true,
                    files: true,
                    file_save: true,
                    workspace_registry: true,
                    request_capacity: std::num::NonZeroUsize::new(256).unwrap(),
                    subscription_capacity: std::num::NonZeroUsize::new(256).unwrap(),
                    lifetime: minipi_api::LocalLifetimePolicy::desktop(),
                },
                offline_reader: Arc::new(move |_| {
                    if let Some(receiver) = release_rx.lock().unwrap().take() {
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
            runtime,
            files,
            registry,
        );
        Self {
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

    fn complete<T: Clone>(&mut self, handle: &RequestHandle<T>) -> T {
        let deadline = Instant::now() + BOUND;
        loop {
            self.worker.pump();
            if let RequestPoll::Ready(result) = handle.try_poll().unwrap() {
                return result.unwrap();
            }
            assert!(
                Instant::now() < deadline,
                "original request completion deadline"
            );
            std::thread::yield_now();
        }
    }

    fn snapshot(&mut self) -> minipi_api::snapshots::SessionSnapshot {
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
        self.entered
            .recv_timeout(BOUND)
            .expect("catalog worker entered");
        let held = self.snapshot();
        assert!(held.settings.catalog_loading);
        assert_eq!(self.trace.lock().unwrap().starts, 0);
        drop(self.release.0.take().map(|sender| Release(Some(sender))));
        let refresh = self
            .backend
            .command(Command::Settings {
                session: self.key.clone(),
                intent: minipi_api::commands::SettingsIntent::Refresh,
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
            session_id: self.key.session.clone(),
            generation: 1,
            kind: RuntimeEventKind::Record(crate::pi::protocol::DecodedRecord::Event(Box::new(
                event,
            ))),
        });
    }
}

fn assert_borrows(snapshot: &minipi_api::snapshots::SessionSnapshot) {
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
    assert_eq!(read.sources, snapshot.transcript.sources);
    assert_eq!(read.stream, snapshot.transcript.stream);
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
    let snapshot = fixture.snapshot();
    assert_borrows(&snapshot);
    assert_eq!(snapshot.summary.session_file.as_ref(), Some(&fixture.saved));
    let mut projection = Presentation::default();
    assert!(projection.update_read(TranscriptRead::from_snapshot(&snapshot), |_, _| true));
    let rows = projection.rows.clone();
    let visits = projection.committed_visits;
    let atoms = projection.formatted_atoms;
    assert!(!projection.update_read(TranscriptRead::from_snapshot(&snapshot), |_, _| true));
    assert_eq!(projection.rows, rows);
    assert_eq!(projection.committed_visits, visits);
    assert_eq!(projection.formatted_atoms, atoms);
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
    let mut legacy = SessionResource::new(snapshot.summary.clone());
    legacy
        .conversation_mut()
        .apply_history_batch(batch, crate::domain::HistoryApplyMode::Full);
    let prompt = fixture
        .backend
        .command(Command::Prompt {
            session: fixture.key.clone(),
            text: "fixture prompt".into(),
            mode: minipi_api::commands::PromptMode::Prompt,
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
        legacy.apply_pi_event(event.clone());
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
        let visits = typed.committed_visits;
        let matches = typed.matched_atoms;
        typed.update_read(TranscriptRead::from_snapshot(&snapshot), |_, _| true);
        retained.update_read(legacy.transcript_read(), |_, _| true);
        assert_eq!(typed.rows, retained.rows);
        if index == 1 || index == 2 {
            assert_eq!(
                typed.committed_visits, visits,
                "tokens do not revisit committed payload"
            );
            assert_eq!(typed.rows.last().unwrap().sources[0].block_index, 7);
        }
        if index == 2 {
            assert_eq!(
                typed.matched_atoms, matches,
                "token-only topology stays cached"
            );
        }
        if index == 4 {
            handoff_key = Some(typed.rows.last().unwrap().key);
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
    legacy.note_exit(None);
    {
        let mut trace = fixture.trace.lock().unwrap();
        trace.running = false;
        trace.events.push(RuntimeEvent {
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
    typed.update_read(TranscriptRead::from_snapshot(&retired), |_, _| true);
    retained.update_read(legacy.transcript_read(), |_, _| true);
    assert_eq!(typed.rows, retained.rows);
    assert_eq!(std::fs::read(&fixture.saved).unwrap(), fixture.bytes);
}

#[gpui_kit::test]
fn root_read_route_keeps_entities_keys_and_exact_virtual_copy(cx: &mut TestAppContext) {
    let source = r#"{"中文":"  exact 🦀","line":"\n"}"#;
    let (resource, panel, cx) = setup(cx, 0);
    activate(&panel, true, cx);
    resource.update(cx, |resource, cx| {
        resource.apply_pi_event(PiEvent::MessageEnd {
            message: NormalizedMessage::new(
                MessageRole::Assistant,
                vec![ContentBlock::Text(source.into())],
                json!({"role":"assistant"}),
            ),
        });
        cx.notify();
    });
    for _ in 0..4 {
        paint(&panel, cx);
    }
    let before = panel.read_with(cx, |panel, _| {
        (
            panel.scroller.entity_id(),
            panel.composer.entity_id(),
            panel.presentation.borrow().rows.clone(),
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
            panel.scroller.entity_id(),
            panel.composer.entity_id(),
            panel.presentation.borrow().rows.clone()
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
        let read = resource.transcript_read();
        assert!(std::ptr::eq(
            read.timeline,
            resource.conversation().timeline.as_slice()
        ));
        assert!(std::ptr::eq(read.phase, &resource.conversation().phase));
    });
}

#[gpui_kit::test]
fn root_read_route_preserves_disclosure_and_wheel_pause_across_theme(cx: &mut TestAppContext) {
    let (resource, panel, cx) = setup(cx, 120);
    activate(&panel, true, cx);
    resource.update(cx, |resource, cx| {
        resource.apply_pi_event(PiEvent::MessageEnd {
            message: NormalizedMessage::new(
                MessageRole::Assistant,
                vec![ContentBlock::Thinking(
                    "中文 disclosure\n  exact detail".into(),
                )],
                json!({"role":"assistant"}),
            ),
        });
        cx.notify();
    });
    for _ in 0..4 {
        paint(&panel, cx);
    }
    let display = panel.read_with(cx, |panel, _| {
        panel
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
    let viewport = panel.read_with(cx, |panel, cx| panel.scroller.read(cx).viewport_bounds());
    cx.simulate_event(gpui_kit::ScrollWheelEvent {
        position: viewport.center(),
        delta: gpui_kit::ScrollDelta::Pixels(gpui_kit::point(gpui_kit::px(0.), gpui_kit::px(800.))),
        ..Default::default()
    });
    for _ in 0..4 {
        paint(&panel, cx);
    }
    assert!(!panel.read_with(cx, |panel, cx| panel.scroller.read(cx).is_following_tail()));
    let before = panel.read_with(cx, |panel, cx| {
        (
            panel.scroller.entity_id(),
            panel.scroller.read(cx).navigation(),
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
            panel.scroller.entity_id(),
            panel.scroller.read(cx).navigation()
        ))
    );
    assert!(!panel.read_with(cx, |panel, cx| panel.scroller.read(cx).is_following_tail()));
    assert!(resource.read_with(cx, |resource, _| resource.is_expanded(&display)));
}

struct PaintedTabHost {
    area: Entity<gpui_kit::component::dock::DockArea>,
    _owner: Entity<crate::ui::app::AppView>,
    _directory: tempfile::TempDir,
}

impl Render for PaintedTabHost {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().size_full().child(self.area.clone())
    }
}

fn tab_frame(cx: &mut VisualTestContext) {
    cx.run_until_parked();
    cx.update(|window, cx| window.render_frame(cx));
    cx.run_until_parked();
}

fn reconcile_painted_tab(
    area: &Entity<gpui_kit::component::dock::DockArea>,
    panels: &[Entity<SessionPanel>; 2],
    active: usize,
    cx: &mut VisualTestContext,
) {
    let deadline = Instant::now() + BOUND;
    loop {
        tab_frame(cx);
        let reconciled = cx.read(|cx| {
            area.read(cx).dump(cx).center.children[0].info
                == gpui_kit::component::dock::PanelInfo::Tabs {
                    active_index: active,
                }
                && panels[active].read(cx).active
                && !panels[1 - active].read(cx).active
        });
        let mounted = panels[active].read_with(cx, |panel, cx| {
            let viewport = panel.scroller.read(cx).viewport_bounds();
            viewport.size.width > gpui_kit::px(0.)
                && viewport.size.height > gpui_kit::px(0.)
                && !panel.rendered_rows.borrow().is_empty()
        });
        if reconciled && mounted {
            return;
        }
        assert!(
            Instant::now() < deadline,
            "painted tab reconciliation deadline"
        );
        std::thread::yield_now();
    }
}

fn painted_tab_copy(panel: &Entity<SessionPanel>, cx: &mut VisualTestContext) -> String {
    let index = panel.read_with(cx, |panel, cx| {
        panel.scroller.read(cx).logical_scroll_top().item_ix + 1
    });
    let bounds = cx.update(|window, _| {
        window
            .within(format!("session-row-{index}"))
            .find("session-message-content")
            .bounds()
    });
    assert!(bounds.size.width > gpui_kit::px(0.) && bounds.size.height > gpui_kit::px(0.));
    cx.simulate_click(
        bounds.origin + gpui_kit::point(gpui_kit::px(12.), gpui_kit::px(10.)),
        gpui_kit::Modifiers::default(),
    );
    cx.simulate_keystrokes("cmd-a");
    tab_frame(cx);
    assert!(cx.update(|window, cx| {
        panel.read(cx).focus_handle.contains_focused(window, cx)
            && !panel.read(cx).composer_focus_handle(cx).is_focused(window)
    }));
    cx.simulate_keystrokes("cmd-c");
    cx.update(|_, cx| {
        cx.read_from_clipboard()
            .and_then(|item| item.text())
            .expect("virtual source Copy")
    })
}

#[gpui_kit::test]
fn root_read_route_painted_tabs_preserve_retained_state(cx: &mut TestAppContext) {
    use gpui_kit::component::dock::{DockLayout, panel_handle};
    use minipi_backend::app::{AppServices, StartupConfig};

    let source = r#"{"中文":"  exact 🦀","line":"\n"}"#;
    crate::ui::test_support::app::init_themed_app(cx);
    let captured = Rc::new(RefCell::new(None));
    let capture = captured.clone();
    let (_, cx) = cx.add_window_view(move |window, cx| {
        let directory = tempfile::tempdir().unwrap();
        let metadata_path = directory.path().join("isolated-metadata.json");
        let session_root = directory.path().join("isolated-sessions");
        std::fs::create_dir(&session_root).unwrap();
        let services = AppServices::from_config(StartupConfig {
            metadata_path: metadata_path.clone(),
            session_root_override: Some(session_root.clone()),
        });
        assert_eq!(services.metadata_store.path(), metadata_path);
        assert_eq!(
            services.draft_store.root(),
            directory.path().join("drafts-v1")
        );
        assert_eq!(services.session_root_override.as_ref(), Some(&session_root));
        services
            .metadata_store
            .save(&crate::persistence::UiStateV3::default())
            .unwrap();
        let owner = cx.new(|cx| crate::ui::app::AppView::test_with_services(window, cx, services));
        let area = owner.update(cx, |_, cx| {
            crate::ui::workspace::dock::WorkspaceDock::new(window, cx).area()
        });
        let resources = ["painted-reader-a", "painted-reader-b"].map(|id| {
            let mut summary = summary(id);
            summary.id = SessionId::new(id);
            summary.workspace_root = directory.path().to_path_buf();
            summary.runtime_state = RuntimeState::Dormant;
            cx.new(|_| {
                let mut resource = SessionResource::new(summary);
                for _ in 0..120 {
                    resource.conversation_mut().timeline.push(message(source));
                }
                resource.apply_pi_event(PiEvent::MessageEnd {
                    message: NormalizedMessage::new(
                        MessageRole::Assistant,
                        vec![ContentBlock::Thinking(
                            "中文 disclosure\n  exact detail".into(),
                        )],
                        json!({"role":"assistant"}),
                    ),
                });
                resource
            })
        });
        let panels = resources.clone().map(|resource| {
            let id = resource.read(cx).session_id().clone();
            cx.new(|cx| SessionPanel::new(id, resource, window, cx))
        });
        area.update(cx, |area, cx| {
            area.set_center(
                DockLayout::tabs()
                    .panel_view(panel_handle(panels[0].clone()), cx)
                    .panel_view(panel_handle(panels[1].clone()), cx),
                window,
                cx,
            );
        });
        *capture.borrow_mut() = Some((area.clone(), panels, resources, owner.clone()));
        let host = cx.new(|_| PaintedTabHost {
            area,
            _owner: owner,
            _directory: directory,
        });
        gpui_kit::component::Root::new(host, window, cx)
    });
    cx.simulate_resize(gpui_kit::size(gpui_kit::px(800.), gpui_kit::px(600.)));
    let (area, panels, resources, owner) = captured.borrow_mut().take().unwrap();
    let deadline = Instant::now() + BOUND;
    while !owner.read_with(cx, |view, _| view.saved.metadata_ready) {
        tab_frame(cx);
        assert!(Instant::now() < deadline, "isolated startup deadline");
        std::thread::yield_now();
    }
    owner.read_with(cx, |view, _| {
        assert!(view.saved.metadata.active_workspace.is_none());
        assert!(view.session_ui.sessions.is_none());
        assert!(view.workspace.workspace_root.is_none());
        assert!(view.workspace.session_root.is_none());
        assert!(
            view.saved
                .backend_host
                .as_ref()
                .is_none_or(|host| host.handle().is_none())
        );
    });
    reconcile_painted_tab(&area, &panels, 0, cx);
    let display = panels[0].read_with(cx, |panel, _| {
        panel
            .presentation
            .borrow()
            .rows
            .last()
            .unwrap()
            .key
            .disclosure()
    });
    cx.update(|window, cx| window.click(format!("{display}-header"), cx));
    tab_frame(cx);
    assert!(resources[0].read_with(cx, |resource, _| resource.is_expanded(&display)));
    let viewport = panels[0].read_with(cx, |panel, cx| panel.scroller.read(cx).viewport_bounds());
    cx.simulate_event(gpui_kit::ScrollWheelEvent {
        position: viewport.center(),
        delta: gpui_kit::ScrollDelta::Pixels(gpui_kit::point(gpui_kit::px(0.), gpui_kit::px(160.))),
        ..Default::default()
    });
    tab_frame(cx);
    assert!(!panels[0].read_with(cx, |panel, cx| panel.scroller.read(cx).is_following_tail()));
    assert_eq!(painted_tab_copy(&panels[0], cx), source);
    let selection_before = cx.update(gpui_kit::base::TextSelection::selected_text);
    eprintln!("[transcript-tabs] selection before away={selection_before:?}");
    assert_eq!(selection_before, source);
    let identities = panels.each_ref().map(|panel| {
        panel.read_with(cx, |panel, _| {
            (
                panel.resource.entity_id(),
                panel.composer.entity_id(),
                panel.scroller.entity_id(),
            )
        })
    });
    let rows = panels
        .each_ref()
        .map(|panel| panel.read_with(cx, |panel, _| panel.presentation.borrow().rows.clone()));
    let sources = resources.each_ref().map(|resource| {
        resource.read_with(cx, |resource, _| resource.conversation().timeline.clone())
    });
    let anchor = panels[0].read_with(cx, |panel, cx| {
        let state = panel.scroller.read(cx);
        (state.logical_scroll_top(), state.navigation())
    });
    let panel_ids = panels.each_ref().map(Entity::entity_id);
    let resource_ids = resources.each_ref().map(Entity::entity_id);
    for active in [1usize, 0] {
        cx.update(|window, cx| {
            let bounds = window.within("tab-bar").find(active).bounds();
            assert!(bounds.size.width > gpui_kit::px(0.) && bounds.size.height > gpui_kit::px(0.));
            window.within("tab-bar").click(active, cx);
        });
        reconcile_painted_tab(&area, &panels, active, cx);
        // Pinned gpui-base 0.7.0 Root mounts TextSelectionLayer (root.rs:293).
        // Its capture mouse-down path (text_selection.rs:2659-2681) calls
        // prepare_for_mouse_down (1480-1499), clearing all participant state.
        let selection = cx.update(gpui_kit::base::TextSelection::selected_text);
        eprintln!(
            "[transcript-tabs] selection after active={active} before reselection={selection:?}"
        );
        assert!(selection.is_empty());
        assert!(cx.update(|window, cx| {
            panels[active]
                .read(cx)
                .focus_handle
                .contains_focused(window, cx)
        }));
        assert_eq!(panels.each_ref().map(Entity::entity_id), panel_ids);
        assert_eq!(resources.each_ref().map(Entity::entity_id), resource_ids);
        for index in 0..2 {
            panels[index].read_with(cx, |panel, _| {
                assert_eq!(
                    (
                        panel.resource.entity_id(),
                        panel.composer.entity_id(),
                        panel.scroller.entity_id()
                    ),
                    identities[index]
                );
                assert_eq!(panel.presentation.borrow().rows, rows[index]);
            });
            resources[index].read_with(cx, |resource, _| {
                assert_eq!(resource.conversation().timeline, sources[index]);
            });
        }
        assert!(resources[0].read_with(cx, |resource, _| resource.is_expanded(&display)));
        assert!(!panels[0].read_with(cx, |panel, cx| panel.scroller.read(cx).is_following_tail()));
    }
    panels[0].read_with(cx, |panel, cx| {
        let state = panel.scroller.read(cx);
        let offset = state.logical_scroll_top();
        assert_eq!(offset.item_ix, anchor.0.item_ix);
        assert_eq!(offset.offset_in_item, anchor.0.offset_in_item);
        assert_eq!(state.navigation(), anchor.1);
    });
    assert_eq!(painted_tab_copy(&panels[0], cx), source);
}
