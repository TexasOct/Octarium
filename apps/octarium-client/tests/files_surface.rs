use std::{
    cell::RefCell,
    rc::Rc,
    sync::Arc,
    time::{Duration, Instant},
};

use gpui_kit::{
    AppContext as _, Context, IntoElement, ParentElement as _, Render, Styled as _, TestAppContext,
    Window, test::TestWindowExt as _,
};
use octarium_client::startup::{LocalStartup, NativeStartupResources};
use octarium_domain::workspace::*;
use octarium_host::{AppServices, StartupConfig};
use octarium_store::{persistence::*, workspaces::dock::WorkspaceSnapshot};
use octarium_ui_app::ports::StartupPort;
use octarium_ui_files::{FilesSurface, client::EditorStatus};
struct Host {
    files: FilesSurface,
}
impl Render for Host {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let mut root = gpui_kit::div().size_full().flex().child(
            gpui_kit::div()
                .w(gpui_kit::px(180.))
                .h_full()
                .child(self.files.mount()),
        );
        if let Some(panel) = self
            .files
            .selected(cx)
            .and_then(|file| self.files.panel(&file, cx))
        {
            root = root.child(gpui_kit::div().flex_1().h_full().child(panel));
        }
        root
    }
}
#[gpui_kit::test]
fn original_native_factory_directory_and_painted_input_preserve_crlf(cx: &mut TestAppContext) {
    // The native directory watcher wakes the UI task from an OS thread.
    cx.executor().allow_parking();
    cx.update(gpui_kit::init);
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let bytes = "original λ\r\nsecond\r\n";
    std::fs::write(root.join("source.txt"), bytes).unwrap();
    let project = ProjectId::from_persisted_path(&root).unwrap();
    let workspace = WorkspaceId::parse("native-ui").unwrap();
    let mut state = UiStateV3::default();
    state.projects.insert(
        project.clone(),
        ProjectMetadata {
            id: project.clone(),
            display_name: "Native".into(),
            description: None,
        },
    );
    state.project_order.push(project.clone());
    state.workspaces.insert(
        workspace.clone(),
        WorkspaceDefinition {
            id: workspace.clone(),
            project_id: project,
            name: "Native".into(),
            session_ids: vec![],
        },
    );
    state.workspace_order.push(workspace.clone());
    state.active_workspace = Some(workspace.clone());
    state.snapshots.insert(
        workspace.clone(),
        WorkspaceSnapshot::for_workspace(workspace, &root),
    );
    let path = root.join("metadata.json");
    UiMetadataStore::new(path.clone()).save(&state).unwrap();
    let resources = LocalStartup(AppServices::from_config(
        StartupConfig {
            metadata_path: path,
            session_root_override: None,
        },
        octarium_host::RuntimeDependencies::from_registration(
            octarium_pi::test_support::registration(),
        )
        .unwrap(),
    ))
    .resolve(9);
    let key = resources.selected.as_ref().unwrap().workspace.clone();
    let native = NativeStartupResources::new(resources);
    let descriptor = native.selected_descriptor().unwrap().unwrap();
    assert_eq!(descriptor.workspace(), &key);
    let listing = descriptor.directory_service(&native).unwrap();
    let factory = Arc::new(descriptor.file_factory(&native).unwrap());
    let output = Rc::new(RefCell::new(None));
    let out = output.clone();
    let (host, cx) = cx.add_window_view(|window, cx| {
        let files =
            FilesSurface::new(listing, factory, "Native".into(), vec![], window, cx).unwrap();
        out.replace(Some(files.clone()));
        let host = cx.new(|_| Host { files });
        gpui_kit::component::Root::new(host, window, cx)
    });
    let files = output.borrow().as_ref().unwrap().clone();
    let file = WorkspaceFileId::new("source.txt").unwrap();
    let limit = Instant::now() + Duration::from_secs(5);
    // Kit exposes visible tree rows by index, while the projection's path ID
    // remains an internal model identity. Match the filename before clicking:
    // metadata files also live in this fixture's project directory.
    let row = loop {
        cx.run_until_parked();
        if let Some(row) = cx.update(|window, cx| {
            window.render_frame(cx);
            (0usize..64).find(|index| {
                window
                    .try_find(*index)
                    .is_some_and(|row| row.label() == Some("source.txt"))
            })
        }) {
            break row;
        }
        assert!(
            Instant::now() < limit,
            "original directory row did not load"
        );
        std::thread::yield_now();
    };
    cx.update(|window, cx| window.click(row, cx));
    while cx.update(|_, cx| files.status(&file, cx)) != Some(EditorStatus::Clean) {
        cx.run_until_parked();
        assert!(Instant::now() < limit);
        std::thread::yield_now();
    }
    host.update(cx, |_, cx| cx.notify());
    cx.update(|window, cx| {
        window.render_frame(cx);
        files.focus(&file, window, cx);
        window.input("edited λ", cx);
    });
    cx.run_until_parked();
    assert_eq!(
        cx.update(|_, cx| files.status(&file, cx)),
        Some(EditorStatus::Dirty)
    );
    cx.update(|window, cx| window.dispatch_action(Box::new(gpui_kit::component::input::Undo), cx));
    cx.run_until_parked();
    assert_eq!(
        cx.update(|_, cx| files.status(&file, cx)),
        Some(EditorStatus::Clean)
    );
    assert_eq!(
        std::fs::read(root.join("source.txt")).unwrap(),
        bytes.as_bytes()
    );
    use octarium_ui_files::client::WorkspaceDraftSource;
    let unsaved = "unsaved λ\r\nretained\r\n";
    cx.update(|window, cx| {
        files.focus(&file, window, cx);
        window.press("cmd-a", cx);
        window.input(unsaved, cx);
    });
    cx.run_until_parked();
    assert_eq!(
        cx.update(|_, cx| files.status(&file, cx)),
        Some(EditorStatus::Dirty)
    );
    let (capture, job) = cx.update(|_, cx| files.capture(cx).unwrap());
    let receipts = std::thread::spawn(move || job.run())
        .join()
        .unwrap()
        .unwrap();
    assert_eq!(receipts.len(), 1);
    let store = native.file_factory(&key).unwrap().drafts;
    let persisted = store.load(&key.workspace, &file).unwrap().unwrap();
    assert_eq!(persisted.text, unsaved);
    assert_eq!(persisted.baseline_text.as_deref(), Some(bytes));
    assert_eq!(
        persisted.line_ending,
        octarium_store::files::LineEnding::CrLf
    );
    cx.update(|window, cx| capture.release(receipts, window, cx).unwrap());
    let load = native
        .draft_source(&key)
        .unwrap()
        .load_workspace(&key.workspace)
        .unwrap();
    let drafts = std::thread::spawn(move || load.run())
        .join()
        .unwrap()
        .unwrap();
    assert_eq!(drafts.drafts.len(), 1);
    let foreign_source = octarium_client::draft_delivery::LocalDraftSource {
        store: store.clone(),
        delivery: Default::default(),
    };
    let foreign = foreign_source.load_workspace(&key.workspace).unwrap();
    let foreign = std::thread::spawn(move || foreign.run())
        .join()
        .unwrap()
        .unwrap();
    let factory = Arc::new(descriptor.file_factory(&native).unwrap());
    let listing = descriptor.directory_service(&native).unwrap();
    let restored_out = Rc::new(RefCell::new(None));
    let out = restored_out.clone();
    let (restored_host, restored_cx) = cx.add_window_view(|window, cx| {
        let restored =
            FilesSurface::new(listing, factory, "Restored".into(), vec![], window, cx).unwrap();
        assert!(
            !restored
                .hydrate(foreign, Some(file.clone()), window, cx)
                .unwrap()
                .is_empty()
        );
        assert!(restored.opened(cx).is_empty());
        assert!(
            restored
                .hydrate(drafts, Some(file.clone()), window, cx)
                .unwrap()
                .is_empty()
        );
        out.replace(Some(restored.clone()));
        let host = cx.new(|_| Host { files: restored });
        gpui_kit::component::Root::new(host, window, cx)
    });
    let restored = restored_out.borrow().as_ref().unwrap().clone();
    restored_host.update(restored_cx, |_, cx| cx.notify());
    restored_cx.update(|window, cx| {
        window.render_frame(cx);
        restored.focus(&file, window, cx);
        window.input("typed", cx);
        window.dispatch_action(Box::new(gpui_kit::component::input::Undo), cx);
    });
    restored_cx.run_until_parked();
    let identity = restored_cx
        .update(|_, cx| restored.resource_identity(&file, cx))
        .unwrap();
    let again = native
        .draft_source(&key)
        .unwrap()
        .load_workspace(&key.workspace)
        .unwrap();
    let again = std::thread::spawn(move || again.run())
        .join()
        .unwrap()
        .unwrap();
    assert!(
        !restored_cx
            .update(|window, cx| restored
                .hydrate(again, Some(file.clone()), window, cx)
                .unwrap())
            .is_empty()
    );
    assert_eq!(
        restored_cx
            .update(|_, cx| restored.resource_identity(&file, cx))
            .unwrap(),
        identity
    );
    let (capture, job) = restored_cx.update(|_, cx| restored.capture(cx).unwrap());
    let receipts = std::thread::spawn(move || job.run())
        .join()
        .unwrap()
        .unwrap();
    let restored_draft = store.load(&key.workspace, &file).unwrap().unwrap();
    assert_eq!(restored_draft.text, unsaved);
    assert_eq!(restored_draft.baseline_text, persisted.baseline_text);
    assert_eq!(restored_draft.line_ending, persisted.line_ending);
    restored_cx.update(|window, cx| capture.release(receipts, window, cx).unwrap());
    assert_eq!(
        std::fs::read(root.join("source.txt")).unwrap(),
        bytes.as_bytes()
    );
}
