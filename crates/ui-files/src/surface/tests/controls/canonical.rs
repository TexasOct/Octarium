//! Narrow test composition of the public original Backend policy and IO jobs.
use std::sync::mpsc;

use octarium_store::files::{
    CloseDecision, ConflictDecision, FileIoExecutor, FileIoOutcome, FileIoRequest, FileOpenRequest,
    FileResource, FileResourceCommand, FileResourceState, RecreateDecision,
};

use super::*;
type Hold = Arc<Mutex<Option<Vec<Box<dyn FileJob>>>>>;
struct SplitHost {
    files: FilesSurface,
    _observer: gpui_kit::Subscription,
    other: gpui_kit::Entity<gpui_kit::base::input::EditorState>,
}
impl Render for SplitHost {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        use gpui_kit::{InteractiveElement as _, TestSupportExt as _};
        let mut body = gpui_kit::div().size_full().flex().child(self.files.mount());
        for file in self.files.opened(cx) {
            if let Some(panel) = self.files.panel(&file, cx) {
                body = body.child(
                    gpui_kit::div()
                        .id(gpui_kit::SharedString::from(format!("panel-{file}")))
                        .test_support()
                        .flex_1()
                        .h_full()
                        .child(panel),
                );
            }
        }
        body.child(gpui_kit::component::input::Editor::new(&self.other))
    }
}
#[gpui_kit::test]
async fn rendered_save_shortcut_and_action_write_only_focused_canonical_buffer(
    cx: &mut TestAppContext,
) {
    use gpui_kit::{Action as _, test::TestAppContextExt as _};
    let dir = tempfile::tempdir().unwrap();
    let a_source = "alpha Ω\r\n";
    let b_source = "beta 中文\r\n";
    std::fs::write(dir.path().join("a.txt"), a_source).unwrap();
    std::fs::write(dir.path().join("b.txt"), b_source).unwrap();
    let workspace = WorkspaceId::new();
    let service =
        octarium_store::files::WorkspaceService::for_workspace(dir.path(), workspace.clone())
            .unwrap();
    let jobs = Arc::new(AtomicUsize::new(0));
    let hold: Hold = Arc::default();
    let factory = Arc::new(Factory {
        executor: FileIoExecutor::new(service),
        loads: jobs.clone(),
        hold: hold.clone(),
    });
    cx.update(|cx| {
        gpui_kit::init(cx);
        crate::init_file_editor_keybindings(cx);
        crate::init_file_editor_keybindings(cx);
    });
    let output = Rc::new(std::cell::RefCell::new(None));
    let out = output.clone();
    let (_, cx) = cx.add_window_view(|window, cx| {
        let files = FilesSurface::new(
            crate::WorkspaceService::new(workspace, |_| Ok(Vec::new())),
            factory,
            "workspace".into(),
            Vec::new(),
            window,
            cx,
        )
        .unwrap();
        let other = cx.new(|cx| gpui_kit::base::input::EditorState::new(window, cx));
        out.replace(Some((files.clone(), other.clone())));
        let host = cx.new(|cx| {
            let observer = cx.observe(&files.owner, |_, _, cx| cx.notify());
            SplitHost {
                files,
                other,
                _observer: observer,
            }
        });
        gpui_kit::component::Root::new(host, window, cx)
    });
    let (files, other) = output.borrow().as_ref().unwrap().clone();
    let a = WorkspaceFileId::new("a.txt").unwrap();
    let b = WorkspaceFileId::new("b.txt").unwrap();
    cx.update(|window, cx| {
        files.open(a.clone(), window, cx);
        files.open(b.clone(), window, cx);
    });
    let handle = gpui_kit::VisualContext::window_handle(cx);
    cx.wait_for(handle, std::time::Duration::from_secs(10), |_, cx| {
        files.status(&a, cx) == Some(EditorStatus::Clean)
            && files.status(&b, cx) == Some(EditorStatus::Clean)
    })
    .await;
    let a_id = cx.update(|_, cx| files.resource_identity(&a, cx)).unwrap();
    let b_id = cx.update(|_, cx| files.resource_identity(&b, cx)).unwrap();
    cx.update(|window, cx| {
        files.focus(&a, window, cx);
        window.render_frame(cx);
        window.input("A", cx);
        files.focus(&b, window, cx);
        window.render_frame(cx);
        window.input("B", cx);
    });
    cx.update(|window, cx| {
        assert_eq!(files.status(&a, cx), Some(EditorStatus::Dirty));
        assert_eq!(files.status(&b, cx), Some(EditorStatus::Dirty));
        window.render_frame(cx);
        #[cfg(target_os = "macos")]
        window.press("cmd-s", cx);
        #[cfg(not(target_os = "macos"))]
        window.press("ctrl-s", cx);
    });
    cx.wait_for(handle, std::time::Duration::from_secs(10), |_, cx| {
        files.status(&b, cx) == Some(EditorStatus::Clean)
    })
    .await;
    assert_eq!(
        std::fs::read(dir.path().join("a.txt")).unwrap(),
        a_source.as_bytes()
    );
    assert_eq!(
        std::fs::read(dir.path().join("b.txt")).unwrap(),
        format!("B{b_source}").as_bytes()
    );
    cx.update(|window, cx| {
        assert_eq!(files.status(&a, cx), Some(EditorStatus::Dirty));
        other.update(cx, |other, cx| other.focus(window, cx));
        window.render_frame(cx);
        #[cfg(target_os = "macos")]
        window.press("cmd-s", cx);
        #[cfg(not(target_os = "macos"))]
        window.press("ctrl-s", cx);
    });
    cx.run_until_parked();
    assert_eq!(
        jobs.load(Ordering::SeqCst),
        3,
        "outside Files focus must not save dirty A"
    );
    cx.update(|window, cx| {
        files.focus(&a, window, cx);
        window.render_frame(cx);
        window.dispatch_action(crate::SaveActiveFile.boxed_clone(), cx);
    });
    cx.wait_for(handle, std::time::Duration::from_secs(10), |_, cx| {
        files.status(&a, cx) == Some(EditorStatus::Clean)
    })
    .await;
    assert_eq!(
        std::fs::read(dir.path().join("a.txt")).unwrap(),
        format!("A{a_source}").as_bytes()
    );
    assert_eq!(jobs.load(Ordering::SeqCst), 4);
    cx.update(|_, cx| {
        assert_eq!(files.resource_identity(&a, cx), Some(a_id));
        assert_eq!(files.resource_identity(&b, cx), Some(b_id));
    });
    cx.update(|window, cx| {
        files.focus(&a, window, cx);
        window.render_frame(cx);
        window.input("C", cx);
        files.focus(&b, window, cx);
        window.render_frame(cx);
        window.input("D", cx);
    });
    cx.update(|window, cx| {
        assert_eq!(files.status(&b, cx), Some(EditorStatus::Dirty));
        *hold.lock().unwrap() = Some(Vec::new());
        window.render_frame(cx);
        window.within("panel-b.txt").click("file-save", cx);
        assert_eq!(files.status(&b, cx), Some(EditorStatus::Saving));
        window.render_frame(cx);
        window.within("panel-b.txt").click("file-save", cx);
    });
    cx.wait_for(handle, std::time::Duration::from_secs(10), |_, _| {
        hold.lock()
            .unwrap()
            .as_ref()
            .is_some_and(|jobs| !jobs.is_empty())
    })
    .await;
    let held = hold.lock().unwrap().take().unwrap();
    assert_eq!(held.len(), 1);
    for job in held {
        cx.update(|_, cx| cx.background_executor().spawn(async move { job.run() }))
            .detach();
    }
    cx.wait_for(handle, std::time::Duration::from_secs(10), |_, cx| {
        files.status(&b, cx) == Some(EditorStatus::Clean)
    })
    .await;
    assert_eq!(
        jobs.load(Ordering::SeqCst),
        5,
        "Saving toolbar click must not create duplicate IO"
    );
    assert_eq!(
        std::fs::read(dir.path().join("a.txt")).unwrap(),
        format!("A{a_source}").as_bytes()
    );
    assert_eq!(
        std::fs::read(dir.path().join("b.txt")).unwrap(),
        format!("BD{b_source}").as_bytes()
    );
    cx.update(|window, cx| {
        assert_eq!(files.status(&a, cx), Some(EditorStatus::Dirty));
        assert_eq!(files.resource_identity(&b, cx), Some(b_id));
        window.render_frame(cx);
        window.within("panel-b.txt").click("file-save", cx);
    });
    cx.run_until_parked();
    assert_eq!(
        jobs.load(Ordering::SeqCst),
        5,
        "Clean toolbar click must not create IO"
    );
}
struct Factory {
    hold: Hold,
    executor: FileIoExecutor,
    loads: Arc<AtomicUsize>,
}
struct Resolve {
    executor: FileIoExecutor,
    request: FileOpenRequest,
}
impl ResolveFileJob for Resolve {
    fn run(self: Box<Self>) -> Result<WorkspaceFileId, String> {
        match self.executor.run(FileIoRequest::ResolveOpen(self.request)) {
            FileIoOutcome::OpenResolved { result, .. } => {
                result.map_err(|error| format!("{error:?}"))
            }
            _ => unreachable!(),
        }
    }
}
impl FilePolicyFactory for Factory {
    fn resolve(
        &self,
        workspace: &WorkspaceId,
        file: &WorkspaceFileId,
    ) -> Result<Box<dyn ResolveFileJob>, String> {
        Ok(Box::new(Resolve {
            executor: self.executor.clone(),
            request: FileOpenRequest {
                workspace_id: workspace.clone(),
                file_id: file.clone(),
                generation: 1,
            },
        }))
    }
    fn bind(
        &self,
        workspace: &WorkspaceId,
        file: &WorkspaceFileId,
    ) -> Result<Box<dyn FilePolicy>, String> {
        let (send, receive) = mpsc::channel();
        Ok(Box::new(Policy {
            model: FileResource::new(workspace.clone(), file.clone()),
            file: file.clone(),
            executor: self.executor.clone(),
            loads: self.loads.clone(),
            hold: self.hold.clone(),
            send,
            receive,
            jobs: Vec::new(),
            wake: Arc::new(|| {}),
            pending: None,
        }))
    }
}
struct Job {
    hold: Hold,
    executor: FileIoExecutor,
    request: FileIoRequest,
    send: mpsc::Sender<FileIoOutcome>,
    wake: Wake,
    loads: Arc<AtomicUsize>,
}
impl FileJob for Job {
    fn run(self: Box<Self>) {
        let hold = self.hold.clone();
        if matches!(self.request, FileIoRequest::Save(_)) {
            let mut held = hold.lock().unwrap();
            if let Some(jobs) = held.as_mut() {
                jobs.push(self);
                return;
            }
        }
        self.loads.fetch_add(1, Ordering::SeqCst);
        let outcome = self.executor.run(self.request);
        if self.send.send(outcome).is_ok() {
            (self.wake)();
        }
    }
}
struct Policy {
    hold: Hold,
    pending: Option<Arc<String>>,
    file: WorkspaceFileId,
    model: FileResource,
    executor: FileIoExecutor,
    loads: Arc<AtomicUsize>,
    send: mpsc::Sender<FileIoOutcome>,
    receive: mpsc::Receiver<FileIoOutcome>,
    jobs: Vec<Box<dyn FileJob>>,
    wake: Wake,
}
impl Policy {
    fn enqueue(&mut self, request: FileIoRequest) {
        self.jobs.push(Box::new(Job {
            executor: self.executor.clone(),
            request,
            send: self.send.clone(),
            wake: self.wake.clone(),
            loads: self.loads.clone(),
            hold: self.hold.clone(),
        }));
    }

    /// Maps one canonical command to the UI effects the retained editor applies.
    fn effects(&mut self, command: FileResourceCommand) -> Vec<EditorEffect> {
        match command {
            FileResourceCommand::Load(request) => {
                self.enqueue(if self.model.is_readonly() {
                    FileIoRequest::LoadImage(request)
                } else {
                    FileIoRequest::Load(request)
                });
                vec![EditorEffect::Changed]
            }
            FileResourceCommand::Save(request) => {
                self.pending = Some(request.text.clone());
                self.enqueue(FileIoRequest::Save(request));
                vec![EditorEffect::Changed]
            }
            FileResourceCommand::ReplaceText(text) => vec![EditorEffect::ReplaceText(text)],
            FileResourceCommand::ReplaceImage(image) => {
                vec![EditorEffect::ReplaceImage(image.bytes())]
            }
            FileResourceCommand::ReplaceTextAndClose(text) => {
                vec![EditorEffect::ReplaceTextAndClose(text)]
            }
            FileResourceCommand::CloseReady => vec![EditorEffect::Close(CloseState::Ready)],
            FileResourceCommand::CloseDeferred => vec![EditorEffect::Close(CloseState::Deferred)],
            FileResourceCommand::CloseDecisionRequired => {
                vec![EditorEffect::Close(CloseState::DecisionRequired)]
            }
            FileResourceCommand::ConflictDecisionRequired => {
                vec![EditorEffect::Close(CloseState::ConflictDecisionRequired)]
            }
            FileResourceCommand::RecreateConfirmationRequired => {
                vec![EditorEffect::Close(
                    CloseState::RecreateConfirmationRequired,
                )]
            }
            FileResourceCommand::CloseBlocked => {
                vec![EditorEffect::Close(CloseState::Blocked(
                    "canonical close blocked".into(),
                ))]
            }
            FileResourceCommand::None | FileResourceCommand::IgnoredStale => Vec::new(),
        }
    }
}
impl FilePolicy for Policy {
    fn read(&self) -> EditorRead {
        EditorRead {
            status: match self.model.state() {
                FileResourceState::Loading { .. } => EditorStatus::Loading,
                FileResourceState::Clean => EditorStatus::Clean,
                FileResourceState::Dirty => EditorStatus::Dirty,
                FileResourceState::Saving { .. } => EditorStatus::Saving,
                FileResourceState::Conflict { .. } => EditorStatus::Conflict,
                FileResourceState::Deleted { dirty } => EditorStatus::Deleted { dirty: *dirty },
                FileResourceState::Error { error, dirty, .. } => EditorStatus::Failed {
                    detail: error.to_string(),
                    dirty: *dirty,
                },
            },
            dirty: self.model.is_dirty(),
            draft_revision: None,
            baseline: self.model.baseline().map(|baseline| baseline.text.clone()),
            pending_save: self.pending.clone(),
        }
    }
    fn set_wake(&mut self, wake: Wake) {
        self.wake = wake
    }
    fn observe_dirty(&mut self, dirty: bool, _: u64) {
        self.model.observe_dirty(dirty)
    }
    fn command(
        &mut self,
        intent: FileIntent,
        materialize: &mut dyn FnMut() -> String,
    ) -> Result<Vec<EditorEffect>, String> {
        if intent == FileIntent::Stat {
            let request = self.model.begin_stat().map_err(|error| error.to_string())?;
            self.enqueue(FileIoRequest::Stat(request));
            return Ok(vec![EditorEffect::Changed]);
        }
        let command = match intent {
            FileIntent::Load => self.model.begin_load().map(FileResourceCommand::Load),
            FileIntent::Save => self.model.begin_save(materialize),
            FileIntent::RequestClose => Ok(self.model.request_close()),
            FileIntent::CloseSave => self.model.resolve_close(CloseDecision::Save, materialize),
            FileIntent::CloseDiscard => self
                .model
                .resolve_close(CloseDecision::Discard, materialize),
            FileIntent::CloseCancel => self.model.resolve_close(CloseDecision::Cancel, materialize),
            FileIntent::ConflictReload => self
                .model
                .resolve_conflict(ConflictDecision::Reload, materialize),
            FileIntent::ConflictOverwrite => self
                .model
                .resolve_conflict(ConflictDecision::Overwrite, materialize),
            FileIntent::ConflictCancel => self
                .model
                .resolve_conflict(ConflictDecision::Cancel, materialize),
            FileIntent::Recreate => self
                .model
                .resolve_deleted(RecreateDecision::Recreate, materialize),
            FileIntent::RecreateCancel => self
                .model
                .resolve_deleted(RecreateDecision::Cancel, materialize),
            FileIntent::Stat => unreachable!(),
        }
        .map_err(|error| error.to_string())?;
        if command == FileResourceCommand::None
            && matches!(
                intent,
                FileIntent::CloseCancel | FileIntent::ConflictCancel | FileIntent::RecreateCancel
            )
        {
            return Ok(vec![EditorEffect::Close(CloseState::Cancelled)]);
        }
        Ok(self.effects(command))
    }
    fn take_jobs(&mut self) -> Vec<Box<dyn FileJob>> {
        std::mem::take(&mut self.jobs)
    }
    fn poll_one(&mut self, changed: bool) -> Option<Vec<EditorEffect>> {
        let outcome = self.receive.try_recv().ok()?;
        assert_eq!(outcome.workspace_id(), self.model.workspace_id());
        assert_eq!(outcome.file_id(), &self.file);
        let command = match outcome {
            FileIoOutcome::Loaded {
                generation, result, ..
            } => self.model.finish_load(generation, result),
            FileIoOutcome::ImageLoaded {
                generation, result, ..
            } => self.model.finish_image_load(generation, result),
            FileIoOutcome::Stat {
                generation, result, ..
            } => self.model.finish_stat(generation, result),
            FileIoOutcome::Saved {
                generation, result, ..
            } => self.model.finish_save(generation, result, changed),
            FileIoOutcome::OpenResolved { .. } => unreachable!(),
        };
        if self.model.pending_save_text().is_none() {
            self.pending = None;
        }
        Some(self.effects(command))
    }
    fn capture(
        &self,
        _: u64,
        _: &mut dyn FnMut() -> String,
    ) -> Result<Option<Box<dyn DraftCapture>>, String> {
        Err("No draft adapter in baseline-only control".into())
    }
}
#[gpui_kit::test]
async fn canonical_edits_track_saved_baseline_and_first_load_typing_needs_no_second_click(
    cx: &mut TestAppContext,
) {
    use gpui_kit::test::TestAppContextExt as _;
    let dir = tempfile::tempdir().unwrap();
    let source = "first Ω\r\n";
    std::fs::write(dir.path().join("source.txt"), "first Ω\r\n").unwrap();
    let workspace = WorkspaceId::new();
    let service =
        octarium_store::files::WorkspaceService::for_workspace(dir.path(), workspace.clone())
            .unwrap();
    let loads = Arc::new(AtomicUsize::new(0));
    let factory = Arc::new(Factory {
        executor: FileIoExecutor::new(service),
        loads: loads.clone(),
        hold: Arc::default(),
    });
    cx.update(gpui_kit::init);
    let output = Rc::new(std::cell::RefCell::new(None));
    let out = output.clone();
    let (_, cx) = cx.add_window_view(|window, cx| {
        let files = FilesSurface::new(
            crate::WorkspaceService::new(workspace, |_| Ok(Vec::new())),
            factory,
            "workspace".into(),
            Vec::new(),
            window,
            cx,
        )
        .unwrap();
        out.replace(Some(files.clone()));
        let host = cx.new(|cx| {
            let observer = cx.observe(&files.owner, |_, _, cx| cx.notify());
            Host {
                files,
                _observer: observer,
            }
        });
        gpui_kit::component::Root::new(host, window, cx)
    });
    let files = output.borrow().as_ref().unwrap().clone();
    let file = WorkspaceFileId::new("source.txt").unwrap();
    cx.update(|window, cx| files.open(file.clone(), window, cx));
    let handle = gpui_kit::VisualContext::window_handle(cx);
    cx.wait_for(handle, std::time::Duration::from_secs(10), |_, cx| {
        files.status(&file, cx) == Some(EditorStatus::Clean)
    })
    .await;
    let resource = files
        .owner
        .read_with(cx, |owner, _| owner.resources[&file].clone());
    let editor = resource.read_with(cx, |resource, _| resource.editor().unwrap().clone());
    let identity = editor.entity_id();
    cx.update(|window, cx| {
        assert_eq!(editor.read(cx).text().to_string(), source);
        window.render_frame(cx);
        window.input("X", cx);
    });
    cx.update(|_, cx| {
        let text = editor.read(cx).text().to_string();
        assert!(text.contains('X'));
        assert_eq!(text.len(), source.len() + 1);
        assert_eq!(files.status(&file, cx), Some(EditorStatus::Dirty));
        assert_eq!(editor.entity_id(), identity);
    });
    cx.update(|window, cx| {
        window.press("cmd-z", cx);
    });
    cx.run_until_parked();
    cx.update(|_, cx| {
        assert_eq!(editor.read(cx).text().to_string(), source);
        assert_eq!(files.status(&file, cx), Some(EditorStatus::Clean));
        assert_eq!(editor.entity_id(), identity);
    });
    assert_eq!(loads.load(Ordering::SeqCst), 1);
    assert_eq!(
        std::fs::read(dir.path().join("source.txt")).unwrap(),
        "first Ω\r\n".as_bytes()
    );
    cx.update(|window, cx| window.input("Y", cx));
    let saved = cx.update(|window, cx| {
        assert_eq!(files.status(&file, cx), Some(EditorStatus::Dirty));
        let text = editor.read(cx).text().to_string();
        files.save(&file, window, cx);
        text
    });
    cx.wait_for(handle, std::time::Duration::from_secs(10), |_, cx| {
        files.status(&file, cx) == Some(EditorStatus::Clean)
    })
    .await;
    assert_eq!(
        std::fs::read(dir.path().join("source.txt")).unwrap(),
        saved.as_bytes()
    );
    assert!(saved.contains('Ω'));
    assert!(saved.ends_with("\r\n"));
    assert_eq!(loads.load(Ordering::SeqCst), 2);
    cx.update(|window, cx| {
        assert_eq!(editor.entity_id(), identity);
        files.save(&file, window, cx);
    });
    cx.run_until_parked();
    assert_eq!(
        loads.load(Ordering::SeqCst),
        2,
        "clean Save must not enqueue IO"
    );
    let external = "external 中文\r\n";
    std::fs::write(dir.path().join("source.txt"), external).unwrap();
    cx.update(|window, cx| window.input("Z", cx));
    let local = cx.update(|window, cx| {
        let local = editor.read(cx).text().to_string();
        files.save(&file, window, cx);
        local
    });
    cx.wait_for(handle, std::time::Duration::from_secs(10), |_, cx| {
        files.status(&file, cx) == Some(EditorStatus::Conflict)
    })
    .await;
    assert_eq!(
        std::fs::read(dir.path().join("source.txt")).unwrap(),
        external.as_bytes()
    );
    cx.update(|window, cx| {
        assert_eq!(editor.read(cx).text().to_string(), local);
        assert_eq!(editor.entity_id(), identity);
        files.resolve_close(&file, FileIntent::ConflictReload, window, cx);
    });
    cx.wait_for(handle, std::time::Duration::from_secs(10), |_, cx| {
        files.status(&file, cx) == Some(EditorStatus::Clean)
    })
    .await;
    cx.update(|_, cx| {
        assert_eq!(editor.read(cx).text().to_string(), external);
        assert_eq!(editor.entity_id(), identity);
    });
    assert_eq!(
        loads.load(Ordering::SeqCst),
        4,
        "one load, save, conflicting save and reload"
    );
}
#[gpui_kit::test]
async fn external_change_reloads_a_clean_buffer_and_conflicts_a_dirty_one(cx: &mut TestAppContext) {
    use gpui_kit::test::TestAppContextExt as _;
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("source.txt"), "first Ω\r\n").unwrap();
    let workspace = WorkspaceId::new();
    let service =
        octarium_store::files::WorkspaceService::for_workspace(dir.path(), workspace.clone())
            .unwrap();
    let loads = Arc::new(AtomicUsize::new(0));
    let factory = Arc::new(Factory {
        executor: FileIoExecutor::new(service),
        loads: loads.clone(),
        hold: Arc::default(),
    });
    cx.update(gpui_kit::init);
    let output = Rc::new(std::cell::RefCell::new(None));
    let out = output.clone();
    let (_, cx) = cx.add_window_view(|window, cx| {
        let files = FilesSurface::new(
            crate::WorkspaceService::new(workspace, |_| Ok(Vec::new())),
            factory,
            "workspace".into(),
            Vec::new(),
            window,
            cx,
        )
        .unwrap();
        out.replace(Some(files.clone()));
        let host = cx.new(|cx| {
            let observer = cx.observe(&files.owner, |_, _, cx| cx.notify());
            Host {
                files,
                _observer: observer,
            }
        });
        gpui_kit::component::Root::new(host, window, cx)
    });
    let files = output.borrow().as_ref().unwrap().clone();
    let file = WorkspaceFileId::new("source.txt").unwrap();
    cx.update(|window, cx| files.open(file.clone(), window, cx));
    let handle = gpui_kit::VisualContext::window_handle(cx);
    cx.wait_for(handle, std::time::Duration::from_secs(10), |_, cx| {
        files.status(&file, cx) == Some(EditorStatus::Clean)
    })
    .await;
    let resource = files
        .owner
        .read_with(cx, |owner, _| owner.resources[&file].clone());
    let editor = resource.read_with(cx, |resource, _| resource.editor().unwrap().clone());
    let identity = editor.entity_id();

    // A clean buffer adopts an external change through the stat-triggered reload.
    std::fs::write(dir.path().join("source.txt"), "external 中文\r\n").unwrap();
    cx.update(|window, cx| files.check_external_change(&file, window, cx));
    cx.wait_for(handle, std::time::Duration::from_secs(10), |_, cx| {
        let text = editor.read(cx).text().to_string();
        text == "external 中文\r\n" && files.status(&file, cx) == Some(EditorStatus::Clean)
    })
    .await;
    cx.update(|_, cx| {
        assert_eq!(editor.entity_id(), identity);
        assert_eq!(files.status(&file, cx), Some(EditorStatus::Clean));
    });

    // The same external change against a dirty buffer becomes an explicit
    // conflict and the retained text survives.
    cx.update(|window, cx| {
        files.focus(&file, window, cx);
        window.render_frame(cx);
        window.input("X", cx);
    });
    cx.update(|_, cx| {
        assert_eq!(files.status(&file, cx), Some(EditorStatus::Dirty));
    });
    let loads_before_stat = loads.load(Ordering::SeqCst);
    std::fs::write(dir.path().join("source.txt"), "conflict 中文\r\n").unwrap();
    cx.update(|window, cx| files.check_external_changes(window, cx));
    cx.wait_for(handle, std::time::Duration::from_secs(10), |_, cx| {
        files.status(&file, cx) == Some(EditorStatus::Conflict)
    })
    .await;
    cx.update(|_, cx| {
        let text = editor.read(cx).text().to_string();
        assert!(text.contains('X'), "a conflict must not discard the buffer");
        assert_eq!(text.len(), "external 中文\r\n".len() + 1);
        assert_eq!(
            loads.load(Ordering::SeqCst),
            loads_before_stat + 1,
            "only the stat runs; a conflict must not issue a reload"
        );
        assert_eq!(editor.entity_id(), identity);
    });

    // Only an explicit reload replaces the buffer with the on-disk text.
    cx.update(|window, cx| {
        assert_eq!(
            files.resolve_close(&file, FileIntent::ConflictReload, window, cx),
            CloseState::Deferred
        );
    });
    cx.wait_for(handle, std::time::Duration::from_secs(10), |_, cx| {
        let text = editor.read(cx).text().to_string();
        text == "conflict 中文\r\n" && files.status(&file, cx) == Some(EditorStatus::Clean)
    })
    .await;
    cx.update(|_, _| assert_eq!(editor.entity_id(), identity));
}

#[gpui_kit::test]
async fn cancelling_conflict_and_recreate_prompts_clears_the_pending_close(
    cx: &mut TestAppContext,
) {
    use gpui_kit::test::TestAppContextExt as _;
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("source.txt"), "first Ω\r\n").unwrap();
    let workspace = WorkspaceId::new();
    let service =
        octarium_store::files::WorkspaceService::for_workspace(dir.path(), workspace.clone())
            .unwrap();
    let factory = Arc::new(Factory {
        executor: FileIoExecutor::new(service),
        loads: Arc::new(AtomicUsize::new(0)),
        hold: Arc::default(),
    });
    cx.update(gpui_kit::init);
    let output = Rc::new(std::cell::RefCell::new(None));
    let out = output.clone();
    let (_, cx) = cx.add_window_view(|window, cx| {
        let files = FilesSurface::new(
            crate::WorkspaceService::new(workspace, |_| Ok(Vec::new())),
            factory,
            "workspace".into(),
            Vec::new(),
            window,
            cx,
        )
        .unwrap();
        out.replace(Some(files.clone()));
        let host = cx.new(|cx| {
            let observer = cx.observe(&files.owner, |_, _, cx| cx.notify());
            Host {
                files,
                _observer: observer,
            }
        });
        gpui_kit::component::Root::new(host, window, cx)
    });
    let files = output.borrow().as_ref().unwrap().clone();
    let file = WorkspaceFileId::new("source.txt").unwrap();
    cx.update(|window, cx| files.open(file.clone(), window, cx));
    let handle = gpui_kit::VisualContext::window_handle(cx);
    cx.wait_for(handle, std::time::Duration::from_secs(10), |_, cx| {
        files.status(&file, cx) == Some(EditorStatus::Clean)
    })
    .await;
    cx.update(|window, cx| {
        files.focus(&file, window, cx);
        window.render_frame(cx);
        window.input("X", cx);
    });
    std::fs::write(dir.path().join("source.txt"), "external 中文\r\n").unwrap();
    cx.update(|window, cx| files.check_external_change(&file, window, cx));
    cx.wait_for(handle, std::time::Duration::from_secs(10), |_, cx| {
        files.status(&file, cx) == Some(EditorStatus::Conflict)
    })
    .await;

    cx.update(|window, cx| {
        assert_eq!(
            files.request_close(&file, window, cx),
            CloseState::DecisionRequired
        );
        assert_eq!(
            files.resolve_close(&file, FileIntent::CloseSave, window, cx),
            CloseState::ConflictDecisionRequired
        );
        assert!(
            files.owner.read(cx).closing.contains_key(&file),
            "the file counts as a pending close while the prompt is open"
        );
        assert_eq!(
            files.resolve_close(&file, FileIntent::ConflictCancel, window, cx),
            CloseState::Cancelled
        );
        assert!(
            !files.owner.read(cx).closing.contains_key(&file),
            "cancelling the conflict prompt must clear the pending close"
        );
        assert!(files.panel(&file, cx).is_some());
        assert_eq!(files.status(&file, cx), Some(EditorStatus::Conflict));
    });

    // The same holds for the recreate confirmation of a deleted source.
    std::fs::remove_file(dir.path().join("source.txt")).unwrap();
    cx.update(|window, cx| files.check_external_change(&file, window, cx));
    cx.wait_for(handle, std::time::Duration::from_secs(10), |_, cx| {
        files.status(&file, cx) == Some(EditorStatus::Deleted { dirty: true })
    })
    .await;
    cx.update(|window, cx| {
        assert_eq!(
            files.request_close(&file, window, cx),
            CloseState::DecisionRequired
        );
        assert_eq!(
            files.resolve_close(&file, FileIntent::CloseSave, window, cx),
            CloseState::RecreateConfirmationRequired
        );
        assert!(files.owner.read(cx).closing.contains_key(&file));
        assert_eq!(
            files.resolve_close(&file, FileIntent::RecreateCancel, window, cx),
            CloseState::Cancelled
        );
        assert!(
            !files.owner.read(cx).closing.contains_key(&file),
            "cancelling the recreate prompt must clear the pending close"
        );
        assert!(files.panel(&file, cx).is_some());
    });
}

struct AdapterHost(octarium_ui_framework::DockHost);
impl Render for AdapterHost {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        self.0.mount()
    }
}

#[gpui_kit::test]
async fn host_adapter_retains_canonical_editor_dirty_cancel_save_discard_and_stale_target(
    cx: &mut TestAppContext,
) {
    use gpui_kit::test::TestAppContextExt as _;
    use octarium_ui_framework::{CloseResolution, DockActions, DockHost, PanelRegistry};

    use crate::{FilePanel, host::*};
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("a.txt");
    std::fs::write(&path, "original Ω\n").unwrap();
    let workspace = WorkspaceId::new();
    let service =
        octarium_store::files::WorkspaceService::for_workspace(dir.path(), workspace.clone())
            .unwrap();
    let hold: Hold = Arc::default();
    let loads = Arc::new(AtomicUsize::new(0));
    let factory = Arc::new(Factory {
        hold: hold.clone(),
        executor: FileIoExecutor::new(service),
        loads: loads.clone(),
    });
    let output = Rc::new(std::cell::RefCell::new(None));
    let out = output.clone();
    let requests = Arc::new(Mutex::new(Vec::new()));
    let queued = requests.clone();
    cx.update(gpui_kit::init);
    let (_, cx) = cx.add_window_view(|window, cx| {
        let files = FilesSurface::new(
            crate::WorkspaceService::new(workspace, |_| Ok(Vec::new())),
            factory,
            "workspace".into(),
            Vec::new(),
            window,
            cx,
        )
        .unwrap();
        assert!(
            FilePanel::new(
                files.clone(),
                WorkspaceFileId::new("not-open.txt").unwrap(),
                window,
                cx
            )
            .is_err(),
            "missing editor must return an error without allocating a replacement policy"
        );
        let mut registry = PanelRegistry::default();
        register_file_kind(&mut registry).unwrap();
        let dock = DockHost::new("file-adapter", registry, DockActions::default(), window, cx);
        dock.set_close_sink(
            Arc::new(move |request, _, _| queued.lock().unwrap().push(request)),
            cx,
        );
        let host = cx.new(|_| AdapterHost(dock));
        out.replace(Some((files, host.clone())));
        gpui_kit::component::Root::new(host, window, cx)
    });
    let (files, host) = output.borrow().as_ref().unwrap().clone();
    let file = WorkspaceFileId::new("a.txt").unwrap();
    let handle = gpui_kit::VisualContext::window_handle(cx);
    cx.update(|window, cx| files.open(file.clone(), window, cx));
    cx.wait_for(handle, std::time::Duration::from_secs(10), |_, cx| {
        files.status(&file, cx) == Some(EditorStatus::Clean)
    })
    .await;
    let (panel, registration, editor_id) = cx.update(|window, cx| {
        let panel = FilePanel::new(files.clone(), file.clone(), window, cx).unwrap();
        let registration = file_registration(
            host.read(cx).0.registry().scope(),
            panel.clone(),
            "Close file".into(),
            cx,
        )
        .unwrap();
        let editor_id = panel.read(cx).editor().entity_id();
        assert_eq!(files.panel(&file, cx).unwrap().entity_id(), editor_id);
        host.update(cx, |host, cx| {
            assert!(host.0.open(registration.clone(), window, cx).unwrap());
            assert!(!host.0.open(registration.clone(), window, cx).unwrap());
            let saved = host.0.capture(cx);
            let report = host.0.restore(&saved, |_| Ok(()), window, cx).unwrap();
            assert!(report.rejected.is_empty() && report.admission_errors.is_empty());
        });
        files.focus(&file, window, cx);
        window.render_frame(cx);
        window.input("edited ", cx);
        (panel, registration, editor_id)
    });
    cx.run_until_parked();
    cx.update(|window, cx| {
        window.render_frame(cx);
        assert_eq!(files.status(&file, cx), Some(EditorStatus::Dirty));
        // The dock title reveals its close command on pointer entry; enter the
        // tab before clicking, exactly like an operator moving the pointer.
        window.render_frame(cx);
        window.hover(("framework-tab-title", panel.entity_id()), cx);
        window.render_frame(cx);
        window.click(("framework-tab-close", panel.entity_id()), cx);
        window.click(("framework-tab-close", panel.entity_id()), cx);
    });
    cx.run_until_parked();
    assert_eq!(
        requests.lock().unwrap().len(),
        1,
        "painted duplicate close suppressed"
    );
    let cancelled = requests.lock().unwrap().pop().unwrap();
    cx.update(|window, cx| {
        assert_eq!(
            panel.update(cx, |panel, cx| panel.request_close(window, cx)),
            CloseState::DecisionRequired
        );
        assert!(host.update(cx, |host, cx| host.0.resolve_close(
            &cancelled,
            CloseResolution::Pending,
            window,
            cx
        )));
        let state = panel.update(cx, |panel, cx| {
            panel.resolve_close(FileIntent::CloseCancel, window, cx)
        });
        assert_eq!(state, CloseState::Cancelled);
        assert!(host.update(cx, |host, cx| host.0.resolve_close(
            &cancelled,
            file_close_resolution(&state),
            window,
            cx
        )));
        assert_eq!(files.panel(&file, cx).unwrap().entity_id(), editor_id);
        assert_eq!(
            panel
                .read(cx)
                .editor()
                .read(cx)
                .editor()
                .unwrap()
                .read(cx)
                .text()
                .to_string(),
            "edited original Ω\n"
        );
    });
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "original Ω\n");
    let saving = cx.update(|window, cx| {
        *hold.lock().unwrap() = Some(Vec::new());
        let request = host.read(cx).0.request_close(&registration, cx).unwrap();
        assert_eq!(
            panel.update(cx, |panel, cx| panel.request_close(window, cx)),
            CloseState::DecisionRequired
        );
        let state = panel.update(cx, |panel, cx| {
            panel.resolve_close(FileIntent::CloseSave, window, cx)
        });
        assert_eq!(state, CloseState::Deferred);
        assert!(host.update(cx, |host, cx| host.0.resolve_close(
            &request,
            file_close_resolution(&state),
            window,
            cx
        )));
        request
    });
    cx.wait_for(handle, std::time::Duration::from_secs(10), |_, _| {
        hold.lock()
            .unwrap()
            .as_ref()
            .is_some_and(|jobs| !jobs.is_empty())
    })
    .await;
    assert_eq!(
        std::fs::read_to_string(&path).unwrap(),
        "original Ω\n",
        "deferred save is not acceptance"
    );
    let held_jobs = hold.lock().unwrap().take().unwrap();
    for job in held_jobs {
        job.run();
    }
    cx.wait_for(handle, std::time::Duration::from_secs(10), |_, cx| {
        files.resource_identity(&file, cx).is_none()
    })
    .await;
    cx.update(|window, cx| {
        let state = panel.read(cx).close_state(cx).unwrap();
        assert_eq!(state, CloseState::Ready);
        assert!(host.update(cx, |host, cx| host.0.resolve_close(
            &saving,
            file_close_resolution(&state),
            window,
            cx
        )));
        files.open(file.clone(), window, cx);
    });
    assert_eq!(
        std::fs::read_to_string(&path).unwrap(),
        "edited original Ω\n"
    );
    cx.wait_for(handle, std::time::Duration::from_secs(10), |_, cx| {
        files.status(&file, cx) == Some(EditorStatus::Clean)
    })
    .await;
    let (replacement, next) = cx.update(|window, cx| {
        let replacement = FilePanel::new(files.clone(), file.clone(), window, cx).unwrap();
        assert_ne!(
            replacement.read(cx).resource_identity(),
            panel.read(cx).resource_identity()
        );
        let next = file_registration(
            host.read(cx).0.registry().scope(),
            replacement.clone(),
            "Close file".into(),
            cx,
        )
        .unwrap();
        host.update(cx, |host, cx| {
            assert!(host.0.open(next.clone(), window, cx).unwrap());
        });
        assert!(matches!(
            panel.update(cx, |panel, cx| panel.resolve_close(
                FileIntent::CloseDiscard,
                window,
                cx
            )),
            CloseState::Blocked(_)
        ));
        assert!(
            file_registration(
                host.read(cx).0.registry().scope(),
                panel.clone(),
                "Close".into(),
                cx
            )
            .is_err()
        );
        assert!(!host.update(cx, |host, cx| host.0.resolve_close(
            &saving,
            CloseResolution::Accepted,
            window,
            cx
        )));
        files.focus(&file, window, cx);
        window.render_frame(cx);
        window.input("discard ", cx);
        (replacement, next)
    });
    cx.run_until_parked();
    cx.update(|window, cx| {
        assert_eq!(files.status(&file, cx), Some(EditorStatus::Dirty));
        assert_eq!(
            replacement
                .read(cx)
                .editor()
                .read(cx)
                .editor()
                .unwrap()
                .read(cx)
                .text()
                .to_string(),
            "discard edited original Ω\n"
        );
        let request = host.read(cx).0.request_close(&next, cx).unwrap();
        assert_eq!(
            replacement.update(cx, |panel, cx| panel.request_close(window, cx)),
            CloseState::DecisionRequired
        );
        let state = replacement.update(cx, |panel, cx| {
            panel.resolve_close(FileIntent::CloseDiscard, window, cx)
        });
        assert_eq!(state, CloseState::Ready);
        assert!(host.update(cx, |host, cx| host.0.resolve_close(
            &request,
            file_close_resolution(&state),
            window,
            cx
        )));
    });
    assert_eq!(
        std::fs::read_to_string(&path).unwrap(),
        "edited original Ω\n",
        "discard does not write unsaved edits"
    );
    assert_eq!(
        loads.load(Ordering::SeqCst),
        3,
        "one original load, one save, one reopen load"
    );
}
