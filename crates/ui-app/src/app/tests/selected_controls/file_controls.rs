//! Exercise the production AppView bridge by clicking painted Stream links.
use std::sync::atomic::{AtomicUsize, Ordering};

use octarium_domain::workspace::{WorkspaceFileId, WorkspaceId};
use octarium_ui_files::client::{Wake, *};

use super::*;

struct Factory(Arc<AtomicUsize>);
struct Resolve(WorkspaceFileId);
impl ResolveFileJob for Resolve {
    fn run(self: Box<Self>) -> Result<WorkspaceFileId, String> {
        Ok(self.0)
    }
}
impl FilePolicyFactory for Factory {
    fn resolve(
        &self,
        _: &WorkspaceId,
        file: &WorkspaceFileId,
    ) -> Result<Box<dyn ResolveFileJob>, String> {
        let path = file.as_path();
        let canonical = path
            .strip_prefix("/selected")
            .ok()
            .and_then(|path| WorkspaceFileId::new(path).ok())
            .unwrap_or_else(|| file.clone());
        Ok(Box::new(Resolve(canonical)))
    }
    fn bind(&self, _: &WorkspaceId, _: &WorkspaceFileId) -> Result<Box<dyn FilePolicy>, String> {
        self.0.fetch_add(1, Ordering::SeqCst);
        Ok(Box::new(Policy {
            pending: false,
            dirty: false,
            wake: None,
        }))
    }
}
struct Policy {
    pending: bool,
    dirty: bool,
    wake: Option<Wake>,
}
impl FilePolicy for Policy {
    fn read(&self) -> EditorRead {
        EditorRead {
            status: EditorStatus::Clean,
            dirty: self.dirty,
            draft_revision: None,
            baseline: Some(Arc::new("original text\n".into())),
            pending_save: None,
        }
    }
    fn set_wake(&mut self, wake: Wake) {
        self.wake = Some(wake);
    }
    fn observe_dirty(&mut self, dirty: bool, _: u64) {
        self.dirty = dirty;
    }
    fn command(
        &mut self,
        intent: FileIntent,
        _: &mut dyn FnMut() -> String,
    ) -> Result<Vec<EditorEffect>, String> {
        if intent == FileIntent::Load {
            self.pending = true;
            if let Some(wake) = &self.wake {
                wake();
            }
        }
        Ok(match intent {
            FileIntent::RequestClose => vec![EditorEffect::Close(CloseState::Ready)],
            FileIntent::CloseCancel => vec![EditorEffect::Close(CloseState::Cancelled)],
            _ => vec![],
        })
    }
    fn take_jobs(&mut self) -> Vec<Box<dyn FileJob>> {
        vec![]
    }
    fn poll_one(&mut self, _: bool) -> Option<Vec<EditorEffect>> {
        std::mem::take(&mut self.pending)
            .then(|| vec![EditorEffect::ReplaceText("original text\n".into())])
    }
    fn capture(
        &self,
        _: u64,
        _: &mut dyn FnMut() -> String,
    ) -> Result<Option<Box<dyn DraftCapture>>, String> {
        Ok(None)
    }
}

fn feed(backend: &ClosingBackend, source: &str) {
    use octarium_domain::session::{
        conversation::TimelineItem,
        message::{ContentBlock, MessageRole, NormalizedMessage},
    };
    backend
        .hub
        .publish(|state| {
            let session = Arc::make_mut(&mut state.sessions[0]);
            session.conversation.timeline.clear();
            session
                .conversation
                .timeline
                .push(TimelineItem::Message(NormalizedMessage::new(
                    MessageRole::Assistant,
                    vec![ContentBlock::Text(source.into())],
                    Default::default(),
                )));
            session.transcript.sources += 1;
            octarium_api::events::BackendEvent::SessionChanged(state.sessions[0].clone())
        })
        .unwrap();
}

#[gpui_kit::test]
fn stream_file_links_stay_in_the_owning_window_and_reuse_dirty_editors(cx: &mut TestAppContext) {
    let backend_a = ClosingBackend::new(false);
    let backend_b = ClosingBackend::new(false);
    let binds_a = Arc::new(AtomicUsize::new(0));
    let binds_b = Arc::new(AtomicUsize::new(0));
    let (a, _, _, mut va) = mounted_native_app_with_files(
        cx,
        backend_a.clone(),
        None,
        Some(Arc::new(Factory(binds_a.clone()))),
    );
    let (b, _, _, mut vb) = mounted_native_app_with_files(
        cx,
        backend_b.clone(),
        None,
        Some(Arc::new(Factory(binds_b.clone()))),
    );
    feed(&backend_a, "[open][file]\n\n[file]: src/example.rs\n");
    feed(&backend_b, "[open][file]\n\n[file]: src/example.rs\n");
    for (root, visual) in [(&a, &mut va), (&b, &mut vb)] {
        visual.run_until_parked();
        poll_app(root, visual);
        visual.run_until_parked();
        poll_app(root, visual);
    }
    let click = |visual: &mut gpui_kit::VisualTestContext| {
        let bounds = visual.update(|window, _| window.find("reference-link").bounds());
        visual.simulate_click(bounds.center(), gpui_kit::Modifiers::default());
        visual.run_until_parked();
    };
    click(&mut va);
    poll_app(&a, &mut va);
    va.run_until_parked();
    poll_app(&a, &mut va);
    let file = WorkspaceFileId::new("src/example.rs").unwrap();
    let files_a = a.read_with(&va, |root, _| root.selected.as_ref().unwrap().files.clone());
    let files_b = b.read_with(&vb, |root, _| root.selected.as_ref().unwrap().files.clone());
    va.update(|_, cx| assert_eq!(files_a.opened(cx), vec![file.clone()]));
    vb.update(|_, cx| assert!(files_b.opened(cx).is_empty()));
    assert_eq!(binds_a.load(Ordering::SeqCst), 1);
    assert_eq!(binds_b.load(Ordering::SeqCst), 0);
    let panel = a.read_with(&va, |root, cx| {
        let f = root.selected.as_ref().unwrap();
        let key = octarium_ui_files::host::file_key(f.dock.registry().scope(), &file).unwrap();
        assert!(f.dock.is_mounted(f.registrations.get(&key).unwrap(), cx));
        files_a
            .panel(&file, cx)
            .unwrap()
            .downcast::<octarium_ui_files::editor::RetainedEditor>()
            .ok()
            .unwrap()
    });
    let editor = panel.read_with(&va, |panel, _| panel.editor().unwrap().clone());
    for height in [700., 1000.] {
        va.simulate_resize(gpui_kit::size(gpui_kit::px(1400.), gpui_kit::px(height)));
        poll_app(&a, &mut va);
        va.update(|window, _| {
            let input = window.find(("input", editor.entity_id())).bounds();
            let slot = window.find("active-panel").bounds();
            assert!(
                input.size.height >= slot.size.height - gpui_kit::px(100.),
                "file input must fill the slot below its header: {input:?}, {slot:?}"
            );
            assert!(input.bottom() <= slot.bottom() + gpui_kit::px(1.));
        });
    }
    va.update(|window, cx| {
        window.render_frame(cx);
        window.input("X", cx);
    });
    let edited = editor.read_with(&va, |editor, _| editor.text().to_string());
    assert!(edited.contains('X'), "explicit link must focus its editor");
    a.update_in(&mut va, |root, window, cx| {
        root.selected
            .as_mut()
            .unwrap()
            .open_session(&octarium_domain::SessionId::new("anchor"), None, window, cx)
            .unwrap();
    });
    va.run_until_parked();
    poll_app(&a, &mut va);
    click(&mut va);
    poll_app(&a, &mut va);
    va.run_until_parked();
    poll_app(&a, &mut va);
    va.update(|_, cx| {
        assert_eq!(
            files_a.panel(&file, cx).unwrap().entity_id(),
            panel.entity_id()
        );
        assert_eq!(editor.read(cx).text().to_string(), edited);
    });
    assert_eq!(binds_a.load(Ordering::SeqCst), 1);
    click(&mut vb);
    poll_app(&b, &mut vb);
    vb.run_until_parked();
    poll_app(&b, &mut vb);
    vb.update(|_, cx| assert_eq!(files_b.opened(cx), vec![file]));
    assert_eq!(binds_b.load(Ordering::SeqCst), 1);
    assert_eq!(binds_a.load(Ordering::SeqCst), 1);
}

#[gpui_kit::test]
fn startup_supplies_syntax_settings_and_retained_file_themes(cx: &mut TestAppContext) {
    let directory =
        std::env::temp_dir().join(format!("octarium-syntax-controls-{}", WorkspaceId::new()));
    std::fs::create_dir_all(&directory).unwrap();
    let backend = ClosingBackend::new(false);
    let binds = Arc::new(AtomicUsize::new(0));
    let (root, _, _, mut visual) = mounted_native_app_with_syntax(
        cx,
        backend.clone(),
        None,
        Some(Arc::new(Factory(binds))),
        Some(directory.clone()),
    );
    let resources = root.read_with(&visual, |root, _| {
        root.syntax_resources
            .clone()
            .expect("startup must publish resources even without a loaded file")
    });
    let theme = resources.read_with(&visual, |r, _| {
        assert_eq!(r.directory(), directory.as_path());
        assert!(r.registry().languages().len() > 10);
        r.registry().themes()[0].id.clone()
    });
    feed(&backend, "[open][file]\n\n[file]: src/example.rs\n");
    for _ in 0..3 {
        visual.run_until_parked();
        poll_app(&root, &mut visual);
    }
    let bounds = visual.update(|window, _| window.find("reference-link").bounds());
    visual.simulate_click(bounds.center(), gpui_kit::Modifiers::default());
    for _ in 0..3 {
        visual.run_until_parked();
        poll_app(&root, &mut visual);
    }
    let file = WorkspaceFileId::new("src/example.rs").unwrap();
    let panel = root.read_with(&visual, |root, cx| {
        root.selected
            .as_ref()
            .unwrap()
            .files
            .panel(&file, cx)
            .unwrap()
    });
    root.update_in(&mut visual, |root, window, cx| {
        root.settings
            .update(cx, |settings, cx| settings.open(window, cx))
    });
    visual.update(|window, cx| {
        window.render_frame(cx);
        window.click("settings-page-0", cx);
        window.render_frame(cx);
        window.click("settings-section-1", cx);
    });
    visual.update(|window, cx| {
        window.render_frame(cx);
        assert!(window.find("syntax-settings-panel").visible());
        window.click("syntax-false", cx);
    });
    visual.update(|window, cx| {
        window.render_frame(cx);
        window.click(theme.clone(), cx);
    });
    poll_app(&root, &mut visual);
    root.read_with(&visual, |root, cx| {
        assert_eq!(
            root.settings.read(cx).preferences().syntax.light.as_ref(),
            Some(&theme)
        );
        let f = root.selected.as_ref().unwrap();
        assert_eq!(
            f.syntax_binding.as_ref().unwrap().1.light_theme.as_ref(),
            Some(&theme)
        );
        assert_eq!(
            f.files.panel(&file, cx).unwrap().entity_id(),
            panel.entity_id()
        );
    });
    std::fs::remove_dir_all(directory).unwrap();
}

#[gpui_kit::test]
fn passive_file_acquisition_preserves_stream_and_closing_owner_refuses_link(
    cx: &mut TestAppContext,
) {
    let backend = ClosingBackend::new(false);
    let binds = Arc::new(AtomicUsize::new(0));
    let (root, _, _, mut visual) = mounted_native_app_with_files(
        cx,
        backend.clone(),
        None,
        Some(Arc::new(Factory(binds.clone()))),
    );
    let file = WorkspaceFileId::new("src/restored.rs").unwrap();
    root.update_in(&mut visual, |root, window, cx| {
        root.selected
            .as_ref()
            .unwrap()
            .files
            .restore_file(file.clone(), window, cx);
    });
    visual.run_until_parked();
    poll_app(&root, &mut visual);
    visual.update(|window, _| assert!(window.find("session-conversation").visible()));
    root.read_with(&visual, |root, cx| {
        let f = root.selected.as_ref().unwrap();
        assert!(f.files.panel(&file, cx).is_some());
        let key = octarium_ui_files::host::file_key(f.dock.registry().scope(), &file).unwrap();
        assert!(!f.registrations.contains_key(&key));
    });
    feed(&backend, "[open][file]\n\n[file]: src/refused.rs\n");
    poll_app(&root, &mut visual);
    visual.run_until_parked();
    poll_app(&root, &mut visual);
    root.update(&mut visual, |root, cx| root.set_closing(true, cx));
    let bounds = visual.update(|window, _| window.find("reference-link").bounds());
    visual.simulate_click(bounds.center(), gpui_kit::Modifiers::default());
    visual.run_until_parked();
    poll_app(&root, &mut visual);
    root.read_with(&visual, |root, cx| {
        assert_eq!(root.selected.as_ref().unwrap().files.opened(cx), vec![file])
    });
    assert_eq!(binds.load(Ordering::SeqCst), 1);
    visual.update(|window, _| {
        assert_eq!(
            window.find("markdown-link-target").label(),
            Some("src/refused.rs")
        )
    });
}

#[gpui_kit::test]
fn saved_clean_file_slot_restores_passively_then_link_selects_the_same_slot(
    cx: &mut TestAppContext,
) {
    use gpui_kit::Focusable as _;
    let backend = ClosingBackend::new(false);
    let binds = Arc::new(AtomicUsize::new(0));
    let (root, _, _, mut visual) = mounted_native_app_with_files(
        cx,
        backend.clone(),
        None,
        Some(Arc::new(Factory(binds.clone()))),
    );
    let file = WorkspaceFileId::new("src/restored.rs").unwrap();
    feed(&backend, "[open][file]\n\n[file]: src/restored.rs\n");
    poll_app(&root, &mut visual);
    visual.run_until_parked();
    let (saved, focus) = root.update_in(&mut visual, |root, window, cx| {
        let f = root.selected.as_mut().unwrap();
        let panel = f
            .sessions
            .panel(&octarium_domain::SessionId::new("anchor"))
            .unwrap();
        let focus = panel.read(cx).focus_handle(cx);
        window.focus(&focus, cx);
        let mut saved = f.dock.capture(cx);
        fn append(
            state: &mut gpui_kit::component::dock::PanelState,
            leaf: gpui_kit::component::dock::PanelState,
        ) -> bool {
            if matches!(
                state.info,
                gpui_kit::component::dock::PanelInfo::Tabs { .. }
            ) {
                state.children.push(leaf);
                return true;
            }
            state
                .children
                .iter_mut()
                .any(|child| append(child, leaf.clone()))
        }
        assert!(append(
            &mut saved.center,
            octarium_ui_framework::encode_panel_state(
                &octarium_domain::workspace::WorkspacePanelPayload::File(file.clone())
            )
        ));
        let report = f.dock.restore(&saved, |_| Ok(()), window, cx).unwrap();
        assert!(report.rejected.is_empty() && report.admission_errors.is_empty());
        (format!("{:?}", f.dock.capture(cx)), focus)
    });
    for _ in 0..3 {
        visual.run_until_parked();
        poll_app(&root, &mut visual);
    }
    let panel = root.read_with(&visual, |root, cx| {
        let f = root.selected.as_ref().unwrap();
        assert_eq!(format!("{:?}", f.dock.capture(cx)), saved);
        f.files.panel(&file, cx).unwrap()
    });
    visual.update(|window, _| assert!(focus.is_focused(window)));
    let bounds = visual.update(|window, _| window.find("reference-link").bounds());
    visual.simulate_click(bounds.center(), gpui_kit::Modifiers::default());
    for _ in 0..3 {
        visual.run_until_parked();
        poll_app(&root, &mut visual);
    }
    let editor = panel
        .downcast::<octarium_ui_files::editor::RetainedEditor>()
        .ok()
        .unwrap();
    let input = editor.read_with(&visual, |editor, _| editor.editor().unwrap().clone());
    visual.update(|window, cx| {
        window.render_frame(cx);
        window.input("opened", cx);
    });
    input.read_with(&visual, |input, _| {
        assert!(input.text().to_string().contains("opened"))
    });
    root.read_with(&visual, |root, cx| {
        let f = root.selected.as_ref().unwrap();
        assert_ne!(format!("{:?}", f.dock.capture(cx)), saved);
        assert_eq!(
            f.files.panel(&file, cx).unwrap().entity_id(),
            editor.entity_id()
        );
        assert_eq!(f.files.opened(cx), vec![file]);
    });
    assert_eq!(binds.load(Ordering::SeqCst), 1);
}

#[gpui_kit::test]
fn markdown_preview_links_open_siblings_in_dock_and_refuse_closed_owner(cx: &mut TestAppContext) {
    let backend = ClosingBackend::new(false);
    let binds = Arc::new(AtomicUsize::new(0));
    let (root, _, _, mut visual) = mounted_native_app_with_files(
        cx,
        backend.clone(),
        None,
        Some(Arc::new(Factory(binds.clone()))),
    );
    feed(&backend, "[open][file]\n\n[file]: docs/source.md\n");
    for _ in 0..3 {
        visual.run_until_parked();
        poll_app(&root, &mut visual);
    }
    let bounds = visual.update(|window, _| window.find("reference-link").bounds());
    visual.simulate_click(bounds.center(), gpui_kit::Modifiers::default());
    for _ in 0..3 {
        visual.run_until_parked();
        poll_app(&root, &mut visual);
    }
    let file = WorkspaceFileId::new("docs/source.md").unwrap();
    let files = root.read_with(&visual, |root, _| {
        root.selected.as_ref().unwrap().files.clone()
    });
    let editor = visual.update(|_, cx| {
        files
            .panel(&file, cx)
            .unwrap()
            .downcast::<octarium_ui_files::editor::RetainedEditor>()
            .ok()
            .unwrap()
    });
    visual.simulate_resize(gpui_kit::size(gpui_kit::px(1600.), gpui_kit::px(900.)));
    visual.update(|window, cx| {
        editor.update(cx, |editor, cx| {
            editor.install_text("[Sibling][s]\n\n[s]: sibling.rs\n".into(), window, cx)
        });
        window.render_frame(cx);
        window.click("file-toggle-preview", cx);
    });
    for _ in 0..3 {
        visual.run_until_parked();
        poll_app(&root, &mut visual);
    }
    let markdown_id = format!("file-preview-{}", editor.entity_id());
    let bounds = visual.update(|window, _| {
        let viewport = window.find("file-preview").bounds();
        let content = window.find(markdown_id.clone()).bounds();
        assert!(content.size.width <= gpui_kit::px(880.));
        assert!((content.center().x - viewport.center().x).abs() < gpui_kit::px(2.));
        window
            .within("file-preview")
            .find("reference-link")
            .bounds()
    });
    visual.simulate_click(bounds.center(), gpui_kit::Modifiers::default());
    for _ in 0..3 {
        visual.run_until_parked();
        poll_app(&root, &mut visual);
    }
    let sibling = WorkspaceFileId::new("docs/sibling.rs").unwrap();
    root.read_with(&visual, |root, cx| {
        let features = root.selected.as_ref().unwrap();
        assert_eq!(files.selected(cx), Some(sibling.clone()));
        let key =
            octarium_ui_files::host::file_key(features.dock.registry().scope(), &sibling).unwrap();
        assert!(
            features
                .dock
                .is_mounted(features.registrations.get(&key).unwrap(), cx)
        );
        assert_eq!(binds.load(Ordering::SeqCst), 2);
    });
    visual.update(|window, cx| files.open(file.clone(), window, cx));
    for _ in 0..3 {
        visual.run_until_parked();
        poll_app(&root, &mut visual);
    }
    root.update_in(&mut visual, |root, _, _| root.closing = true);
    let bounds = visual.update(|window, _| {
        window
            .within("file-preview")
            .find("reference-link")
            .bounds()
    });
    visual.simulate_click(bounds.center(), gpui_kit::Modifiers::default());
    visual.run_until_parked();
    visual.update(|window, cx| {
        window.render_frame(cx);
        assert_eq!(
            window.find("markdown-link-target").label(),
            Some("sibling.rs")
        );
        assert_eq!(files.selected(cx), Some(file));
        assert_eq!(binds.load(Ordering::SeqCst), 2);
    });
}

#[gpui_kit::test]
fn native_clear_submits_existing_new_session_action_and_retains_old_panel(cx: &mut TestAppContext) {
    use gpui_kit::test::TestWindowExt as _;
    let backend = ClosingBackend::new(false);
    let (root, _, _, mut visual) = mounted_native_app_with_files(cx, backend, None, None);
    poll_app(&root, &mut visual);
    let panel = root.read_with(&visual, |root, _| {
        root.selected
            .as_ref()
            .unwrap()
            .sessions
            .panel(&octarium_domain::SessionId::new("anchor"))
            .unwrap()
    });
    let before = root.read_with(&visual, |root, _| {
        root.selected
            .as_ref()
            .unwrap()
            .sessions
            .read()
            .open_ids()
            .len()
    });
    visual.update(|window, cx| {
        panel.read(cx).composer_focus_handle(cx).focus(window, cx);
        window.input("/clear ", cx);
    });
    visual.run_until_parked();
    visual.update(|window, cx| {
        window.press("escape", cx);
        window.press("enter", cx);
    });
    visual.run_until_parked();
    poll_app(&root, &mut visual);
    root.read_with(&visual, |root, _| {
        let sessions = &root.selected.as_ref().unwrap().sessions;
        assert_eq!(sessions.read().open_ids().len(), before + 1);
        assert_eq!(
            sessions
                .panel(&octarium_domain::SessionId::new("anchor"))
                .unwrap()
                .entity_id(),
            panel.entity_id()
        );
    });
}

#[gpui_kit::test]
fn native_clear_registration_failure_keeps_exact_draft(cx: &mut TestAppContext) {
    use gpui_kit::test::TestWindowExt as _;
    let (root, _, spy, mut visual) =
        mounted_native_app_with_files(cx, ClosingBackend::new(false), None, None);
    poll_app(&root, &mut visual);
    spy.lock().unwrap().fail = true;
    let panel = root.read_with(&visual, |r, _| {
        r.selected
            .as_ref()
            .unwrap()
            .sessions
            .panel(&octarium_domain::SessionId::new("anchor"))
            .unwrap()
    });
    visual.update(|w, cx| {
        panel.read(cx).composer_focus_handle(cx).focus(w, cx);
        w.input("/clear  ", cx);
    });
    visual.run_until_parked();
    visual.update(|w, cx| {
        w.press("escape", cx);
        w.press("enter", cx);
    });
    visual.run_until_parked();
    panel.read_with(&visual, |p, cx| {
        assert_eq!(p.composer_snapshot(cx).text, "/clear  ")
    });
}

#[gpui_kit::test]
fn native_clear_uses_each_invoking_split_group(cx: &mut TestAppContext) {
    use gpui_kit::{
        component::dock::{DockArea, DockPlacement, InsertTarget},
        test::TestWindowExt as _,
    };
    for source in ["anchor", "B"] {
        let (root, _, _, mut visual) =
            mounted_native_app_with_files(cx, ClosingBackend::new(false), None, None);
        let (area, target, panel) = root.update_in(&mut visual, |r, w, cx| {
            let f = r.selected.as_mut().unwrap();
            let b = octarium_domain::SessionId::new("B");
            f.sessions.open_retained(summary("B"), None, w, cx).unwrap();
            f.open_session(&b, None, w, cx).unwrap();
            let a = f
                .sessions
                .panel(&octarium_domain::SessionId::new("anchor"))
                .unwrap();
            let b = f.sessions.panel(&b).unwrap();
            let area = f.dock.mount().downcast::<DockArea>().ok().unwrap();
            let left = area
                .read(cx)
                .layout(DockPlacement::Center)
                .unwrap()
                .find_panel_node(a.entity_id().into())
                .unwrap();
            area.update(cx, |area, cx| {
                area.move_panel(
                    b.entity_id().into(),
                    InsertTarget::Split {
                        node: left,
                        placement: gpui_kit::base::Placement::Right,
                        size: None,
                    },
                    w,
                    cx,
                )
            });
            let panel = if source == "anchor" { a } else { b };
            let target = area
                .read(cx)
                .layout(DockPlacement::Center)
                .unwrap()
                .find_panel_node(panel.entity_id().into())
                .unwrap();
            (area, target, panel)
        });
        visual.run_until_parked();
        poll_app(&root, &mut visual);
        visual.update(|w, cx| {
            panel.read(cx).composer_focus_handle(cx).focus(w, cx);
            w.input("/clear ", cx);
        });
        visual.run_until_parked();
        visual.update(|w, cx| {
            w.press("escape", cx);
            w.press("enter", cx);
        });
        visual.run_until_parked();
        poll_app(&root, &mut visual);
        root.read_with(&visual, |r, cx| {
            let created = r
                .selected
                .as_ref()
                .unwrap()
                .sessions
                .panel(&octarium_domain::SessionId::new("created"))
                .expect("created session");
            assert_eq!(
                area.read(cx)
                    .layout(DockPlacement::Center)
                    .unwrap()
                    .find_panel_node(created.entity_id().into()),
                Some(target)
            );
        });
    }
}

#[gpui_kit::test]
fn native_clear_deferred_owner_refusal_preserves_newer_edit(cx: &mut TestAppContext) {
    use gpui_kit::test::TestWindowExt as _;
    let (root, _, spy, mut visual) =
        mounted_native_app_with_files(cx, ClosingBackend::new(false), None, None);
    poll_app(&root, &mut visual);
    spy.lock().unwrap().fail = true;
    let panel = root.read_with(&visual, |r, _| {
        r.selected
            .as_ref()
            .unwrap()
            .sessions
            .panel(&octarium_domain::SessionId::new("anchor"))
            .unwrap()
    });
    visual.update(|w, cx| {
        panel.read(cx).composer_focus_handle(cx).focus(w, cx);
        w.input("/clear ", cx);
    });
    visual.run_until_parked();
    visual.update(|w, cx| {
        w.press("escape", cx);
        w.press("enter", cx);
        w.input("latest", cx);
    });
    visual.run_until_parked();
    panel.read_with(&visual, |p, cx| {
        assert_eq!(p.composer_snapshot(cx).text, "/clear latest")
    });
}

#[gpui_kit::test]
fn native_clear_deferred_close_guard_refuses_without_consuming_draft(cx: &mut TestAppContext) {
    use gpui_kit::test::TestWindowExt as _;
    let (root, _, spy, mut visual) =
        mounted_native_app_with_files(cx, ClosingBackend::new(false), None, None);
    poll_app(&root, &mut visual);
    let panel = root.read_with(&visual, |r, _| {
        r.selected
            .as_ref()
            .unwrap()
            .sessions
            .panel(&octarium_domain::SessionId::new("anchor"))
            .unwrap()
    });
    visual.update(|w, cx| {
        panel.read(cx).composer_focus_handle(cx).focus(w, cx);
        w.input("/clear ", cx);
    });
    visual.run_until_parked();
    visual.update(|w, cx| {
        w.press("escape", cx);
        w.press("enter", cx);
        root.update(cx, |r, _| r.closing = true);
    });
    visual.run_until_parked();
    panel.read_with(&visual, |p, cx| {
        assert_eq!(p.composer_snapshot(cx).text, "/clear ")
    });
    assert!(spy.lock().unwrap().inputs.is_empty());
}
