//! Daemon-backed policy -> retained Files -> real image render path.
use std::sync::Arc;

use gpui_kit::{
    AppContext as _, Context, IntoElement, ParentElement as _, Render, Styled as _, TestAppContext,
    Window,
    test::{TestAppContextExt as _, TestWindowExt as _},
};
use octarium_client::{draft_delivery::DraftDelivery, files::LocalFileFactory};
use octarium_domain::workspace::{WorkspaceFileId, WorkspaceId};
use octarium_store::persistence::DraftStore;
use octarium_ui_files::{
    FilesSurface,
    client::{CloseState, EditorEffect, EditorStatus, FileIntent, FilePolicyFactory},
};

use super::fixture::ClientFixture;

// Valid red 1x1 PNG, fixture stays independent of a desktop image dependency.
fn png() -> Vec<u8> {
    vec![
        137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82, 0, 0, 0, 1, 0, 0, 0, 1, 8, 6,
        0, 0, 0, 31, 21, 196, 137, 0, 0, 0, 13, 73, 68, 65, 84, 120, 156, 99, 248, 207, 192, 240,
        31, 0, 5, 0, 1, 255, 137, 153, 61, 29, 0, 0, 0, 0, 73, 69, 78, 68, 174, 66, 96, 130,
    ]
}
fn factory(root: &std::path::Path, workspace: &WorkspaceId) -> (ClientFixture, LocalFileFactory) {
    let fixture = ClientFixture::workspace(root, workspace);
    let factory = LocalFileFactory {
        service: fixture.files(workspace),
        drafts: DraftStore::new(root.join("drafts")),
        delivery: DraftDelivery::default(),
    };
    (fixture, factory)
}
#[test]
fn image_policy_never_materializes_text_saves_or_drafts_and_reloads() {
    let dir = tempfile::tempdir().unwrap();
    let bytes = png();
    std::fs::write(dir.path().join("shot.PNG"), &bytes).unwrap();
    let workspace = WorkspaceId::new();
    let file = WorkspaceFileId::new("shot.PNG").unwrap();
    let (_fixture, factory) = factory(dir.path(), &workspace);
    let mut policy = factory.bind(&workspace, &file).unwrap();
    policy
        .command(FileIntent::Load, &mut || panic!("image text"))
        .unwrap();
    for job in policy.take_jobs() {
        job.run();
    }
    let effects = policy.poll_one(false).unwrap();
    assert!(
        effects
            .iter()
            .any(|e| matches!(e, EditorEffect::ReplaceImage(value) if value.as_ref() == bytes))
    );
    assert_eq!(policy.read().status, EditorStatus::Clean);
    assert!(policy.read().baseline.is_none());
    policy
        .command(FileIntent::Save, &mut || panic!("image save"))
        .unwrap();
    assert!(policy.take_jobs().is_empty());
    assert!(
        policy
            .capture(0, &mut || panic!("image draft"))
            .unwrap()
            .is_none()
    );
    std::fs::write(dir.path().join("shot.PNG"), b"replacement").unwrap();
    policy
        .command(FileIntent::Stat, &mut || unreachable!())
        .unwrap();
    for job in policy.take_jobs() {
        job.run();
    }
    policy.poll_one(false).unwrap();
    for job in policy.take_jobs() {
        job.run();
    }
    assert!(policy.poll_one(false).unwrap().iter().any(
        |e| matches!(e, EditorEffect::ReplaceImage(value) if value.as_ref() == b"replacement")
    ));
    assert!(
        policy
            .command(FileIntent::RequestClose, &mut || unreachable!())
            .unwrap()
            .iter()
            .any(|e| matches!(e, EditorEffect::Close(CloseState::Ready)))
    );
}
#[gpui_kit::test]
async fn markdown_file_preview_resolves_parent_image_and_click_opens_image_tab(
    cx: &mut TestAppContext,
) {
    cx.update(gpui_kit::init);
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir(dir.path().join("docs")).unwrap();
    std::fs::write(dir.path().join("shot.png"), png()).unwrap();
    std::fs::write(dir.path().join("docs/note.md"), "![preview](../shot.png)").unwrap();
    let workspace = WorkspaceId::new();
    let (_fixture, factory) = factory(dir.path(), &workspace);
    let factory = Arc::new(factory);
    let out = std::rc::Rc::new(std::cell::RefCell::new(None));
    let output = out.clone();
    let (_, cx) = cx.add_window_view(|window, cx| {
        let files = FilesSurface::new(
            octarium_ui_files::WorkspaceService::new(workspace, |_| Ok(Vec::new())),
            factory,
            "workspace".into(),
            vec![],
            window,
            cx,
        )
        .unwrap();
        output.replace(Some(files.clone()));
        let host = cx.new(|_| Host { files });
        gpui_kit::component::Root::new(host, window, cx)
    });
    let files = out.borrow().as_ref().unwrap().clone();
    let file = WorkspaceFileId::new("docs/note.md").unwrap();
    cx.update(|window, cx| files.open(file.clone(), window, cx));
    let handle = gpui_kit::VisualContext::window_handle(cx);
    cx.wait_for(handle, std::time::Duration::from_secs(10), |_, cx| {
        files.status(&file, cx) == Some(EditorStatus::Clean)
    })
    .await;
    cx.update(|window, cx| {
        let images = files.image_loader("docs".into(), cx);
        let open = files.clone();
        let root = dir.path().canonicalize().unwrap();
        let editor = files
            .panel(&file, cx)
            .unwrap()
            .downcast::<octarium_ui_files::editor::RetainedEditor>()
            .unwrap();
        editor.update(cx, |editor, cx| {
            editor.set_file_open_host(
                octarium_ui_files::editor::FileOpenHost {
                    anchor: None,
                    label: "Open file".into(),
                    images,
                    open: Arc::new(move |target, window, cx| {
                        let file = WorkspaceFileId::from_absolute_path(
                            root.join("docs").join(&target.path),
                        )
                        .unwrap();
                        open.open(file, window, cx);
                        true
                    }),
                },
                cx,
            )
        });
        window.render_frame(cx);
        window.click("file-toggle-preview", cx);
    });
    cx.wait_for(handle, std::time::Duration::from_secs(10), |window, _| {
        window.try_find("markdown-image-0").is_some()
    })
    .await;
    cx.update(|window, cx| window.click("markdown-image-0", cx));
    cx.wait_for(handle, std::time::Duration::from_secs(10), |window, _| {
        window.try_find("file-image-metadata").is_some()
    })
    .await;
    let shot = WorkspaceFileId::new("shot.png").unwrap();
    assert_eq!(cx.update(|_, cx| files.selected(cx)), Some(shot));
}

struct Host {
    files: FilesSurface,
}
impl Render for Host {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        gpui_kit::div().size_full().children(
            self.files
                .selected(cx)
                .and_then(|file| self.files.panel(&file, cx)),
        )
    }
}
#[gpui_kit::test]
async fn image_tab_displays_metadata_hides_text_controls_and_survives_resize(
    cx: &mut TestAppContext,
) {
    cx.update(gpui_kit::init);
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("shot.png"), png()).unwrap();
    std::fs::write(dir.path().join("broken.png"), "not a PNG").unwrap();
    let workspace = WorkspaceId::new();
    let (_fixture, factory) = factory(dir.path(), &workspace);
    let factory = Arc::new(factory);
    let out = std::rc::Rc::new(std::cell::RefCell::new(None));
    let output = out.clone();
    let (_, cx) = cx.add_window_view(|window, cx| {
        let files = FilesSurface::new(
            octarium_ui_files::WorkspaceService::new(workspace, |_| Ok(Vec::new())),
            factory,
            "workspace".into(),
            vec![],
            window,
            cx,
        )
        .unwrap();
        output.replace(Some(files.clone()));
        let host = cx.new(|_| Host { files });
        gpui_kit::component::Root::new(host, window, cx)
    });
    let files = out.borrow().as_ref().unwrap().clone();
    let file = WorkspaceFileId::new("shot.png").unwrap();
    cx.update(|window, cx| files.open(file.clone(), window, cx));
    let window = gpui_kit::VisualContext::window_handle(cx);
    cx.wait_for(window, std::time::Duration::from_secs(10), |window, _| {
        window.try_find("file-image-metadata").is_some()
    })
    .await;
    cx.update(|window, cx| {
        window.render_frame(cx);
        assert!(
            window
                .find("file-image-metadata")
                .label()
                .unwrap()
                .contains("1 × 1")
        );
        assert!(window.find("file-image-preview").visible());
        assert!(window.try_find("file-save").is_none());
        files.save(&file, window, cx);
    });
    cx.simulate_resize(gpui_kit::size(gpui_kit::px(320.), gpui_kit::px(240.)));
    cx.update(|window, cx| {
        window.render_frame(cx);
        let preview = window.find("file-image-preview");
        assert!(preview.bounds().size.width <= gpui_kit::px(320.));
        assert!(preview.bounds().size.height > gpui_kit::px(0.));
        assert!(window.find("file-image-metadata").visible());
    });
    assert_eq!(std::fs::read(dir.path().join("shot.png")).unwrap(), png());
    let identity = cx
        .update(|_, cx| files.resource_identity(&file, cx))
        .unwrap();
    cx.update(|window, cx| files.open(file.clone(), window, cx));
    cx.run_until_parked();
    assert_eq!(
        cx.update(|_, cx| files.resource_identity(&file, cx)),
        Some(identity)
    );
    let broken = WorkspaceFileId::new("broken.png").unwrap();
    cx.update(|window, cx| files.open(broken.clone(), window, cx));
    cx.wait_for(window, std::time::Duration::from_secs(10), |window, _| {
        window.try_find("file-image-error").is_some()
    })
    .await;
    cx.update(|window, cx| {
        assert!(!window.find("file-image-error").label().unwrap().is_empty());
        assert_eq!(files.request_close(&broken, window, cx), CloseState::Ready);
        assert_eq!(files.request_close(&file, window, cx), CloseState::Ready);
    });
}
