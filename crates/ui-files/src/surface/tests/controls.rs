use crate::surface::{
    FileSeed, FilesChange, FilesEventSink, FilesLanguageCopy, FilesResourceIdentity, FilesSeed,
    FilesSurface, Owner,
};
mod canonical;
use std::{
    future::Future,
    pin::Pin,
    rc::Rc,
    sync::{
        Arc, Mutex,
        atomic::{AtomicUsize, Ordering},
    },
    task::{Context as PollContext, Poll, Waker},
};

use gpui_kit::{
    AppContext as _, Context, Focusable as _, IntoElement, ParentElement as _, Render, Styled as _,
    TestAppContext, Window, test::TestWindowExt as _,
};
use octarium_domain::workspace::{WorkspaceFileId, WorkspaceId};

use crate::client::*;

#[derive(Default)]
struct Reply {
    value: Option<WorkspaceFileId>,
    waiter: Option<Waker>,
}
struct HeldFuture(Arc<Mutex<Reply>>);
impl Future for HeldFuture {
    type Output = Result<WorkspaceFileId, String>;
    fn poll(self: Pin<&mut Self>, cx: &mut PollContext<'_>) -> Poll<Self::Output> {
        let mut reply = self.0.lock().unwrap();
        if let Some(value) = reply.value.take() {
            Poll::Ready(Ok(value))
        } else {
            reply.waiter = Some(cx.waker().clone());
            Poll::Pending
        }
    }
}
fn release(reply: &Arc<Mutex<Reply>>, file: &str) {
    let waiter = {
        let mut reply = reply.lock().unwrap();
        reply.value = Some(WorkspaceFileId::new(file).unwrap());
        reply.waiter.take()
    };
    if let Some(waiter) = waiter {
        waiter.wake();
    }
}
struct HeldResolve(Arc<Mutex<Reply>>);
impl ResolveFileJob for HeldResolve {
    fn run(self: Box<Self>) -> Result<WorkspaceFileId, String> {
        Err("async fixture must use its real future".into())
    }
    fn into_future(
        self: Box<Self>,
    ) -> Pin<Box<dyn Future<Output = Result<WorkspaceFileId, String>> + Send + 'static>> {
        Box::pin(HeldFuture(self.0))
    }
}
struct HeldFactory {
    replies: Arc<Mutex<Vec<Arc<Mutex<Reply>>>>>,
    bound: Arc<Mutex<Vec<WorkspaceFileId>>>,
}
impl FilePolicyFactory for HeldFactory {
    fn resolve(
        &self,
        _: &WorkspaceId,
        _: &WorkspaceFileId,
    ) -> Result<Box<dyn ResolveFileJob>, String> {
        let reply = Arc::new(Mutex::new(Reply::default()));
        self.replies.lock().unwrap().push(reply.clone());
        Ok(Box::new(HeldResolve(reply)))
    }
    fn bind(&self, _: &WorkspaceId, file: &WorkspaceFileId) -> Result<Box<dyn FilePolicy>, String> {
        self.bound.lock().unwrap().push(file.clone());
        Ok(Box::new(Policy {
            wake: None,
            pending: false,
        }))
    }
}
struct Factory(Arc<AtomicUsize>);
#[derive(Default)]
struct HeldSyntax(Mutex<Vec<octarium_ui_syntax::SyntaxReply>>);
impl octarium_ui_syntax::SyntaxDispatch for HeldSyntax {
    fn deliver(&self, reply: octarium_ui_syntax::SyntaxReply) {
        self.0.lock().unwrap().push(reply);
    }
}
struct RestoreTicket {
    scope: DraftDeliveryScope,
    workspace: WorkspaceId,
    file: WorkspaceFileId,
}
impl DraftRestoreTicket for RestoreTicket {
    fn origin(&self) -> &DraftDeliveryScope {
        &self.scope
    }
    fn delivery_id(&self) -> u64 {
        1
    }
    fn workspace(&self) -> &WorkspaceId {
        &self.workspace
    }
    fn file(&self) -> &WorkspaceFileId {
        &self.file
    }
    fn revision(&self) -> u64 {
        41
    }
}
struct RestoreFactory(DraftDeliveryScope);
struct RestorePolicy {
    inner: Policy,
    scope: DraftDeliveryScope,
    incarnation: Option<u64>,
}
impl FilePolicyFactory for RestoreFactory {
    fn resolve(
        &self,
        _: &WorkspaceId,
        _: &WorkspaceFileId,
    ) -> Result<Box<dyn ResolveFileJob>, String> {
        Err("Hydration must not resolve or Load".into())
    }
    fn bind(&self, _: &WorkspaceId, _: &WorkspaceFileId) -> Result<Box<dyn FilePolicy>, String> {
        Ok(Box::new(RestorePolicy {
            inner: Policy {
                wake: None,
                pending: false,
            },
            scope: self.0.clone(),
            incarnation: None,
        }))
    }
}
impl FilePolicy for RestorePolicy {
    fn read(&self) -> EditorRead {
        self.inner.read()
    }
    fn set_wake(&mut self, wake: Wake) {
        self.inner.set_wake(wake)
    }
    fn observe_dirty(&mut self, _: bool, _: u64) {}
    fn command(
        &mut self,
        intent: FileIntent,
        text: &mut dyn FnMut() -> String,
    ) -> Result<Vec<EditorEffect>, String> {
        if intent == FileIntent::Load {
            return Err("Unexpected restore Load".into());
        }
        self.inner.command(intent, text)
    }
    fn take_jobs(&mut self) -> Vec<Box<dyn FileJob>> {
        Vec::new()
    }
    fn poll_one(&mut self, _: bool) -> Option<Vec<EditorEffect>> {
        None
    }
    fn capture(
        &self,
        _: u64,
        _: &mut dyn FnMut() -> String,
    ) -> Result<Option<Box<dyn DraftCapture>>, String> {
        Ok(None)
    }
    fn restore(
        &mut self,
        ticket: Box<dyn DraftRestoreTicket>,
        incarnation: u64,
    ) -> Result<RestoredText, String> {
        if !self.scope.same_scope(ticket.origin())
            || self.incarnation.is_some_and(|id| id != incarnation)
        {
            return Err("Foreign delivery or incarnation".into());
        }
        self.incarnation = Some(incarnation);
        Ok(RestoredText {
            text: "restored Ω\n".into(),
            edit_revision: 41,
            draft_revision: 41,
        })
    }
}
#[gpui_kit::test]
async fn surface_hydration_installs_tickets_without_load_and_keeps_delivery_order(
    cx: &mut TestAppContext,
) {
    cx.update(gpui_kit::init);
    let workspace = WorkspaceId::new();
    let scope = DraftDeliveryScope::new();
    let output = Rc::new(std::cell::RefCell::new(None));
    let out = output.clone();
    let (_, cx) = cx.add_window_view(|window, cx| {
        let files = FilesSurface::new(
            crate::WorkspaceService::new(workspace.clone(), |_| {
                Ok(vec![crate::WorkspaceNode {
                    name: "a.txt".into(),
                    relative_path: "a.txt".into(),
                    is_directory: false,
                    is_symlink: false,
                    size: Some(1),
                    modified: None,
                }])
            }),
            Arc::new(RestoreFactory(scope.clone())),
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
    let z = WorkspaceFileId::new("z.txt").unwrap();
    let a = WorkspaceFileId::new("a.txt").unwrap();
    let delivery = |scope: DraftDeliveryScope, workspace: WorkspaceId, file: WorkspaceFileId| {
        Box::new(RestoreTicket {
            scope,
            workspace,
            file,
        }) as Box<dyn DraftRestoreTicket>
    };
    cx.update(|window, cx| {
        assert!(
            files
                .hydrate(
                    WorkspaceDrafts {
                        workspace: WorkspaceId::new(),
                        drafts: Vec::new(),
                        warnings: Vec::new()
                    },
                    None,
                    window,
                    cx
                )
                .is_err()
        );
        let warnings = files
            .hydrate(
                WorkspaceDrafts {
                    workspace: workspace.clone(),
                    drafts: vec![
                        delivery(scope.clone(), workspace.clone(), z.clone()),
                        delivery(scope.clone(), workspace.clone(), a.clone()),
                    ],
                    warnings: Vec::new(),
                },
                Some(a.clone()),
                window,
                cx,
            )
            .unwrap();
        assert!(warnings.is_empty());
        assert_eq!(files.opened(cx), vec![z.clone(), a.clone()]);
        assert_eq!(files.selected(cx), Some(a.clone()));
    });
    cx.run_until_parked();
    let original = files
        .owner
        .read_with(cx, |owner, _| owner.resources[&a].clone());
    original.read_with(cx, |resource, cx| {
        assert_eq!(
            resource.editor().unwrap().read(cx).text().to_string(),
            "restored Ω\n"
        )
    });
    let incarnation = files.owner.read_with(cx, |owner, _| owner.incarnations[&a]);
    let registry = octarium_ui_syntax::ResourceRegistry::bundled().unwrap();
    let parser_delivery = Arc::new(HeldSyntax::default());
    let resources_dir = tempfile::tempdir().unwrap();
    let service = cx.update(|window, cx| {
        cx.new(|cx| {
            octarium_ui_syntax::SyntaxResources::new(
                registry,
                resources_dir.path().to_path_buf(),
                window,
                cx,
            )
        })
    });
    let editor = original.read_with(cx, |resource, _| resource.editor().unwrap().clone());
    cx.update(|window, cx| {
        editor.update(cx, |editor, cx| editor.set_selected_range(0..8, cx));
        files.set_language(&a, Some("source.rust".into()), window, cx);
        files
            .configure_syntax_with_dispatch(
                std::path::PathBuf::from("/workspace"),
                service.clone(),
                octarium_ui_syntax::SyntaxAppearance::default(),
                parser_delivery.clone(),
                window,
                cx,
            )
            .unwrap();
        files.set_language(&a, Some("Rust".into()), window, cx);
        files.configure_syntax(
            std::path::PathBuf::from("/workspace"),
            service.clone(),
            octarium_ui_syntax::SyntaxAppearance {
                dark: true,
                dark_theme: Some("missing-theme".into()),
                light_theme: None,
            },
            window,
            cx,
        );
        assert_eq!(editor.read(cx).text().to_string(), "restored Ω\n");
        assert_eq!(editor.read(cx).selected_range(), 0..8);
        assert_eq!(
            files.resource_identity(&a, cx),
            Some(FilesResourceIdentity(original.entity_id()))
        );
        assert_eq!(files.selected(cx), Some(a.clone()));
        window.render_frame(cx);
        files
            .seed(
                FilesSeed {
                    workspace: workspace.clone(),
                    files: vec![
                        FileSeed {
                            file: a.clone(),
                            language: Some("Rust".into()),
                        },
                        FileSeed {
                            file: z.clone(),
                            language: None,
                        },
                    ],
                    selected: Some(a.clone()),
                },
                window,
                cx,
            )
            .unwrap();
        assert_eq!(files.opened(cx), vec![a.clone(), z.clone()]);
        assert_eq!(editor.read(cx).selected_range(), 0..8);
    });
    use gpui_kit::test::TestAppContextExt as _;
    let handle = gpui_kit::VisualContext::window_handle(cx);
    cx.wait_for(handle, std::time::Duration::from_secs(10), |_, _| {
        parser_delivery
            .0
            .lock()
            .unwrap()
            .iter()
            .any(|reply| reply.owner() == std::path::Path::new("/workspace/a.txt"))
    })
    .await;
    let reply = {
        let mut replies = parser_delivery.0.lock().unwrap();
        let index = replies
            .iter()
            .position(|reply| reply.owner() == std::path::Path::new("/workspace/a.txt"))
            .unwrap();
        replies.remove(index)
    };
    assert_eq!(reply.owner(), std::path::Path::new("/workspace/a.txt"));
    reply.complete();
    cx.update(|window, cx| {
        window.render_frame(cx);
        // Invalid historical manual IDs show the grammar actually used.
        assert_eq!(
            window.find("file-language").label(),
            Some("Language: Plain text")
        );
        files.set_language(&a, Some("source.rust".into()), window, cx);
        window.render_frame(cx);
        assert_eq!(window.find("file-language-applied").label(), Some("Rust"));
        files.set_language(&a, None, window, cx);
        window.render_frame(cx);
        assert_eq!(files.language(&a, cx), None);
        assert_eq!(
            window.find("file-language-applied").label(),
            Some("Plain text")
        );
        window.within("file-language").click("input", cx);
    });
    cx.run_until_parked();
    cx.update(|window, cx| {
        window.render_frame(cx);
        assert!(window.find("file-language-0-checked").visible());
        assert!(window.try_find("file-language-1-checked").is_none());
        window.press("escape", cx);
    });
    cx.run_until_parked();
    for height in [700., 1000.] {
        cx.simulate_resize(gpui_kit::size(gpui_kit::px(1100.), gpui_kit::px(height)));
        cx.update(|window, cx| {
            window.render_frame(cx);
            let tree = window.find("files-card").bounds();
            assert!(
                tree.size.height >= gpui_kit::px(height - 20.),
                "tree lost its viewport: {tree:?}"
            );
            assert_eq!(window.find(0usize).label(), Some("a.txt"));
            assert!(window.find(0usize).bounds().origin.x < gpui_kit::px(180.));
            let language = window.find("file-language").bounds();
            assert!(
                language.origin.x >= gpui_kit::px(180.),
                "file language belongs in the editor: {language:?}"
            );
        });
    }
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.within("file-language").click("input", cx);
    });
    cx.run_until_parked();
    cx.update(|window, cx| {
        window.input("Plain", cx);
        files.set_language_copy(
            FilesLanguageCopy {
                label: "Langue".into(),
                automatic: "Automatique".into(),
                plain: "Plain text".into(),
            },
            cx,
        );
        window.render_frame(cx);
        window.click("file-language-1", cx);
    });
    cx.run_until_parked();
    cx.update(|_, cx| {
        assert_eq!(files.language(&a, cx), Some("text.plain".into()));
        assert_eq!(editor.read(cx).text().to_string(), "restored Ω\n");
        assert_eq!(editor.read(cx).selected_range(), 0..8);
    });
    cx.update(|window, cx| {
        files.focus(&a, window, cx);
        window.input("X", cx);
    });
    cx.update(|window, cx| {
        assert_ne!(editor.read(cx).text().to_string(), "restored Ω\n");
        files.configure_syntax(
            std::path::PathBuf::from("/workspace"),
            service.clone(),
            octarium_ui_syntax::SyntaxAppearance::default(),
            window,
            cx,
        );
        window.press("cmd-z", cx);
    });
    cx.run_until_parked();
    cx.update(|_, cx| assert_eq!(editor.read(cx).text().to_string(), "restored Ω\n"));
    cx.update(|window, cx| {
        let warnings = files
            .hydrate(
                WorkspaceDrafts {
                    workspace: workspace.clone(),
                    drafts: vec![delivery(
                        DraftDeliveryScope::new(),
                        workspace.clone(),
                        a.clone(),
                    )],
                    warnings: Vec::new(),
                },
                None,
                window,
                cx,
            )
            .unwrap();
        assert_eq!(warnings.len(), 1);
        assert_eq!(
            files.resource_identity(&a, cx),
            Some(FilesResourceIdentity(original.entity_id()))
        );
        assert!(
            original
                .update(cx, |resource, cx| resource.restore(
                    delivery(scope.clone(), workspace.clone(), a.clone()),
                    incarnation + 1,
                    window,
                    cx
                ))
                .is_err()
        );
    });
}
struct Resolve;
impl ResolveFileJob for Resolve {
    fn run(self: Box<Self>) -> Result<WorkspaceFileId, String> {
        Ok(WorkspaceFileId::new("canonical.txt").unwrap())
    }
}
impl FilePolicyFactory for Factory {
    fn resolve(
        &self,
        _: &WorkspaceId,
        _: &WorkspaceFileId,
    ) -> Result<Box<dyn ResolveFileJob>, String> {
        Ok(Box::new(Resolve))
    }
    fn bind(&self, _: &WorkspaceId, _: &WorkspaceFileId) -> Result<Box<dyn FilePolicy>, String> {
        self.0.fetch_add(1, Ordering::SeqCst);
        Ok(Box::new(Policy {
            wake: None,
            pending: false,
        }))
    }
}

#[gpui_kit::test]
fn superseded_held_resolve_cannot_bind_or_select_after_latest_reply(cx: &mut TestAppContext) {
    cx.update(gpui_kit::init);
    let replies = Arc::new(Mutex::new(Vec::new()));
    let bound = Arc::new(Mutex::new(Vec::new()));
    let surface = std::rc::Rc::new(std::cell::RefCell::new(None));
    let output = surface.clone();
    let (_, cx) = cx.add_window_view(|window, cx| {
        let files = FilesSurface::new(
            crate::WorkspaceService::new(WorkspaceId::new(), |_| Ok(Vec::new())),
            Arc::new(HeldFactory {
                replies: replies.clone(),
                bound: bound.clone(),
            }),
            "workspace".into(),
            Vec::new(),
            window,
            cx,
        )
        .unwrap();
        output.replace(Some(files.clone()));
        let host = cx.new(|cx| {
            let observer = cx.observe(&files.owner, |_, _, cx| cx.notify());
            Host {
                files,
                _observer: observer,
            }
        });
        gpui_kit::component::Root::new(host, window, cx)
    });
    let files = surface.borrow().as_ref().unwrap().clone();
    let requested = WorkspaceFileId::new("same-request.txt").unwrap();
    cx.update(|window, cx| files.open(requested.clone(), window, cx));
    cx.run_until_parked();
    cx.update(|window, cx| files.open(requested, window, cx));
    cx.run_until_parked();
    let held = replies.lock().unwrap().clone();
    assert_eq!(held.len(), 2);
    assert!(bound.lock().unwrap().is_empty());
    release(&held[1], "latest.txt");
    cx.run_until_parked();
    let latest = WorkspaceFileId::new("latest.txt").unwrap();
    assert_eq!(
        files.owner.read_with(cx, |o, _| o.selected.clone()),
        Some(latest.clone())
    );
    release(&held[0], "obsolete.txt");
    cx.run_until_parked();
    assert_eq!(*bound.lock().unwrap(), vec![latest.clone()]);
    assert_eq!(
        files
            .owner
            .read_with(cx, |o, _| o.resources.keys().cloned().collect::<Vec<_>>()),
        vec![latest.clone()]
    );
    assert_eq!(
        files.owner.read_with(cx, |o, _| o.selected.clone()),
        Some(latest.clone())
    );
    let old = files
        .owner
        .read_with(cx, |o, _| o.resources[&latest].clone());
    cx.update(|window, cx| files.open(WorkspaceFileId::new("late-alias.txt").unwrap(), window, cx));
    cx.run_until_parked();
    cx.update(|window, cx| assert_eq!(files.request_close(&latest, window, cx), CloseState::Ready));
    assert!(files.owner.read_with(cx, |o, _| o.resources.is_empty()));
    let held = replies.lock().unwrap().clone();
    release(&held[2], "latest.txt");
    cx.run_until_parked();
    assert!(files.owner.read_with(cx, |o, _| o.resources.is_empty()));
    assert_eq!(bound.lock().unwrap().len(), 1);
    cx.update(|window, cx| files.open(WorkspaceFileId::new("reopen.txt").unwrap(), window, cx));
    cx.run_until_parked();
    let held = replies.lock().unwrap().clone();
    release(&held[3], "latest.txt");
    cx.run_until_parked();
    assert_ne!(
        files
            .owner
            .read_with(cx, |o, _| o.resources[&latest].entity_id()),
        old.entity_id()
    );
    assert_eq!(bound.lock().unwrap().len(), 2);
    let (capture, job) = cx.update(|_, cx| files.capture(cx).unwrap());
    let receipts = job.run().unwrap();
    assert!(receipts.is_empty());
    cx.update(|window, cx| capture.release(receipts, window, cx).unwrap());
    files.owner.read_with(cx, |o, _| {
        assert!(o.closed);
        assert!(o.resources.is_empty());
        assert!(o.pending.is_empty());
    });
}
struct Policy {
    wake: Option<Wake>,
    pending: bool,
}
#[gpui_kit::test]
fn pending_restore_close_preserves_other_edited_focus_and_explicit_reopen(cx: &mut TestAppContext) {
    cx.update(gpui_kit::init);
    let replies = Arc::new(Mutex::new(Vec::new()));
    let bound = Arc::new(Mutex::new(Vec::new()));
    let output = Rc::new(std::cell::RefCell::new(None));
    let out = output.clone();
    let (_, cx) = cx.add_window_view(|window, cx| {
        let files = FilesSurface::new(
            crate::WorkspaceService::new(WorkspaceId::new(), |_| Ok(Vec::new())),
            Arc::new(HeldFactory {
                replies: replies.clone(),
                bound: bound.clone(),
            }),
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
    let a = WorkspaceFileId::new("pending-a.txt").unwrap();
    let b = WorkspaceFileId::new("active-b.txt").unwrap();
    let workspace = files
        .owner
        .read_with(cx, |owner, _| owner.workspace.clone());
    cx.update(|window, cx| {
        files
            .seed(
                FilesSeed {
                    workspace,
                    files: vec![
                        FileSeed {
                            file: a.clone(),
                            language: None,
                        },
                        FileSeed {
                            file: b.clone(),
                            language: None,
                        },
                    ],
                    selected: Some(b.clone()),
                },
                window,
                cx,
            )
            .unwrap()
    });
    cx.run_until_parked();
    let held = replies.lock().unwrap().clone();
    release(&held[1], "active-b.txt");
    cx.run_until_parked();
    let resource = files
        .owner
        .read_with(cx, |owner, _| owner.resources[&b].clone());
    let editor = resource.read_with(cx, |resource, _| resource.editor().unwrap().clone());
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.input("B edited Ω", cx);
    });
    let (text, focus) =
        cx.update(|window, cx| (editor.read(cx).text().to_string(), window.focused(cx)));
    assert!(text.contains("B edited Ω"));
    cx.update(|window, cx| assert_eq!(files.request_close(&a, window, cx), CloseState::Ready));
    release(&held[0], "pending-a.txt");
    cx.run_until_parked();
    cx.update(|window, cx| {
        assert!(files.panel(&a, cx).is_none());
        assert_eq!(files.opened(cx), vec![b.clone()]);
        assert_eq!(files.selected(cx), Some(b.clone()));
        assert_eq!(editor.read(cx).text().to_string(), text);
        assert_eq!(window.focused(cx), focus);
        assert_eq!(
            files.resource_identity(&b, cx),
            Some(FilesResourceIdentity(resource.entity_id()))
        );
    });
    assert_eq!(*bound.lock().unwrap(), vec![b.clone()]);
    cx.update(|window, cx| files.open(a.clone(), window, cx));
    cx.run_until_parked();
    let current = replies.lock().unwrap().clone();
    release(&current[2], "pending-a.txt");
    cx.run_until_parked();
    let fresh = files
        .owner
        .read_with(cx, |owner, _| owner.resources[&a].clone());
    assert_ne!(fresh.entity_id(), resource.entity_id());
    release(&held[0], "pending-a.txt");
    cx.run_until_parked();
    fresh.read_with(cx, |resource, cx| {
        assert_eq!(
            resource.editor().unwrap().read(cx).text().to_string(),
            "source Ω\n"
        )
    });
    editor.read_with(cx, |editor, _| assert_eq!(editor.text().to_string(), text));
    assert_eq!(*bound.lock().unwrap(), vec![b, a]);
}
#[gpui_kit::test]
fn close_before_first_bind_fences_held_alias_and_allows_later_reopen(cx: &mut TestAppContext) {
    cx.update(gpui_kit::init);
    let replies = Arc::new(Mutex::new(Vec::new()));
    let bound = Arc::new(Mutex::new(Vec::new()));
    let surface = std::rc::Rc::new(std::cell::RefCell::new(None));
    let output = surface.clone();
    let (_, cx) = cx.add_window_view(|window, cx| {
        let files = FilesSurface::new(
            crate::WorkspaceService::new(WorkspaceId::new(), |_| Ok(Vec::new())),
            Arc::new(HeldFactory {
                replies: replies.clone(),
                bound: bound.clone(),
            }),
            "workspace".into(),
            Vec::new(),
            window,
            cx,
        )
        .unwrap();
        output.replace(Some(files.clone()));
        let host = cx.new(|cx| {
            let observer = cx.observe(&files.owner, |_, _, cx| cx.notify());
            Host {
                files,
                _observer: observer,
            }
        });
        gpui_kit::component::Root::new(host, window, cx)
    });
    let files = surface.borrow().as_ref().unwrap().clone();
    let canonical = WorkspaceFileId::new("not-yet-bound.txt").unwrap();
    let events = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
    let observed = events.clone();
    let handle = files.clone();
    cx.update(|_, cx| {
        files.set_event_sink(
            Some(std::rc::Rc::new(move |event, _, cx| {
                let _ = handle.opened(cx);
                observed.borrow_mut().push(event);
            })),
            cx,
        )
    });
    cx.update(|window, cx| files.open(WorkspaceFileId::new("held-alias.txt").unwrap(), window, cx));
    cx.run_until_parked();
    cx.update(|window, cx| {
        assert_eq!(
            files.resolve_close(&canonical, FileIntent::CloseCancel, window, cx),
            CloseState::Cancelled
        )
    });
    assert!(
        files
            .owner
            .read_with(cx, |owner, _| owner.cutoffs.is_empty())
    );
    cx.update(|window, cx| {
        assert_eq!(
            files.request_close(&canonical, window, cx),
            CloseState::Ready
        )
    });
    let held = replies.lock().unwrap().clone();
    release(&held[0], "not-yet-bound.txt");
    cx.run_until_parked();
    assert!(bound.lock().unwrap().is_empty());
    assert!(
        files
            .owner
            .read_with(cx, |owner, _| owner.resources.is_empty())
    );
    cx.update(|window, cx| files.open(canonical.clone(), window, cx));
    cx.run_until_parked();
    let held = replies.lock().unwrap().clone();
    release(&held[1], "not-yet-bound.txt");
    cx.run_until_parked();
    assert_eq!(*bound.lock().unwrap(), vec![canonical.clone()]);
    assert_eq!(
        files.owner.read_with(cx, |owner, _| owner.selected.clone()),
        Some(canonical)
    );
    assert!(
        events
            .borrow()
            .iter()
            .any(|event| matches!(event.change, FilesChange::Opened(_)))
    );
    assert!(
        events
            .borrow()
            .iter()
            .any(|event| matches!(event.change, FilesChange::Closed(_)))
    );
    cx.update(|_, cx| files.set_event_sink(None, cx));
    let clean = WorkspaceFileId::new("clean-first.txt").unwrap();
    cx.update(|window, cx| {
        files
            .seed(
                FilesSeed {
                    workspace: files.owner.read(cx).workspace.clone(),
                    files: vec![
                        FileSeed {
                            file: clean.clone(),
                            language: None,
                        },
                        FileSeed {
                            file: WorkspaceFileId::new("not-yet-bound.txt").unwrap(),
                            language: Some("Rust".into()),
                        },
                    ],
                    selected: Some(WorkspaceFileId::new("not-yet-bound.txt").unwrap()),
                },
                window,
                cx,
            )
            .unwrap()
    });
    cx.run_until_parked();
    let held = replies.lock().unwrap().clone();
    release(&held[2], "clean-first.txt");
    cx.run_until_parked();
    cx.update(|window, cx| {
        assert_eq!(
            files.opened(cx),
            vec![
                clean.clone(),
                WorkspaceFileId::new("not-yet-bound.txt").unwrap()
            ]
        );
        assert_eq!(
            files.selected(cx),
            Some(WorkspaceFileId::new("not-yet-bound.txt").unwrap())
        );
        assert_eq!(files.request_close(&clean, window, cx), CloseState::Ready);
    });
    cx.run_until_parked();
    events.borrow_mut().clear();
    let observed = events.clone();
    let sink: FilesEventSink =
        std::rc::Rc::new(move |event, _, _| observed.borrow_mut().push(event));
    cx.update(|window, cx| {
        files.set_event_sink(Some(sink.clone()), cx);
        files.request_close(
            &WorkspaceFileId::new("queued-unbound.txt").unwrap(),
            window,
            cx,
        );
        files.set_event_sink(None, cx);
        files.set_event_sink(Some(sink.clone()), cx);
    });
    cx.run_until_parked();
    assert!(
        events.borrow().is_empty(),
        "same sink Rc must not revive expired registration"
    );
    let file = WorkspaceFileId::new("not-yet-bound.txt").unwrap();
    let incarnation = cx
        .update(|_, cx| files.resource_identity(&file, cx))
        .unwrap();
    cx.update(|window, cx| {
        files.request_close(&file, window, cx);
    });
    cx.run_until_parked();
    assert!(
        events
            .borrow()
            .iter()
            .any(|event| matches!(event.change, FilesChange::Closed(_))
                && event.resource == Some(incarnation))
    );
    assert!(
        events
            .borrow()
            .iter()
            .any(|event| matches!(event.change, FilesChange::Selected(None)))
    );
    let (capture, job) = cx.update(|_, cx| files.capture(cx).unwrap());
    let receipts = job.run().unwrap();
    cx.update(|window, cx| capture.release(receipts, window, cx).unwrap());
    cx.run_until_parked();
    assert!(
        events
            .borrow()
            .iter()
            .any(|event| matches!(event.change, FilesChange::Released))
    );
    cx.update(|_, cx| files.set_event_sink(None, cx));
}
#[derive(Default)]
struct LoadControl {
    released: std::sync::atomic::AtomicBool,
    wake: Mutex<Option<Wake>>,
}
struct LoadPolicy {
    inner: Policy,
    control: Arc<LoadControl>,
}
impl FilePolicy for LoadPolicy {
    fn read(&self) -> EditorRead {
        self.inner.read()
    }
    fn set_wake(&mut self, wake: Wake) {
        *self.control.wake.lock().unwrap() = Some(wake.clone());
        self.inner.set_wake(wake);
    }
    fn observe_dirty(&mut self, dirty: bool, revision: u64) {
        self.inner.observe_dirty(dirty, revision);
    }
    fn command(
        &mut self,
        intent: FileIntent,
        text: &mut dyn FnMut() -> String,
    ) -> Result<Vec<EditorEffect>, String> {
        self.inner.command(intent, text)
    }
    fn take_jobs(&mut self) -> Vec<Box<dyn FileJob>> {
        self.inner.take_jobs()
    }
    fn poll_one(&mut self, changed: bool) -> Option<Vec<EditorEffect>> {
        if self.control.released.load(Ordering::SeqCst) {
            self.inner.poll_one(changed)
        } else {
            None
        }
    }
    fn capture(
        &self,
        revision: u64,
        text: &mut dyn FnMut() -> String,
    ) -> Result<Option<Box<dyn DraftCapture>>, String> {
        self.inner.capture(revision, text)
    }
}
struct LoadFactory(Arc<LoadControl>);
impl FilePolicyFactory for LoadFactory {
    fn resolve(
        &self,
        _: &WorkspaceId,
        _: &WorkspaceFileId,
    ) -> Result<Box<dyn ResolveFileJob>, String> {
        Ok(Box::new(Resolve))
    }
    fn bind(&self, _: &WorkspaceId, _: &WorkspaceFileId) -> Result<Box<dyn FilePolicy>, String> {
        Ok(Box::new(LoadPolicy {
            inner: Policy {
                wake: None,
                pending: false,
            },
            control: self.0.clone(),
        }))
    }
}
impl FilePolicy for Policy {
    fn read(&self) -> EditorRead {
        EditorRead {
            status: EditorStatus::Clean,
            dirty: false,
            draft_revision: None,
            baseline: Some(Arc::new("source Ω\n".into())),
            pending_save: None,
        }
    }
    fn set_wake(&mut self, wake: Wake) {
        self.wake = Some(wake);
    }
    fn observe_dirty(&mut self, _: bool, _: u64) {}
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
            _ => Vec::new(),
        })
    }
    fn take_jobs(&mut self) -> Vec<Box<dyn FileJob>> {
        Vec::new()
    }
    fn poll_one(&mut self, _: bool) -> Option<Vec<EditorEffect>> {
        if std::mem::take(&mut self.pending) {
            Some(vec![EditorEffect::ReplaceText("source Ω\n".into())])
        } else {
            None
        }
    }
    fn capture(
        &self,
        _: u64,
        _: &mut dyn FnMut() -> String,
    ) -> Result<Option<Box<dyn DraftCapture>>, String> {
        Ok(None)
    }
}

struct FocusHost {
    host: gpui_kit::Entity<Host>,
    other: gpui_kit::Entity<gpui_kit::base::input::EditorState>,
}
#[derive(Default)]
struct CloseControl {
    wake: Mutex<Option<Wake>>,
    reply: Mutex<Option<Result<(), String>>>,
    issued: AtomicUsize,
}
struct DeferredPolicy {
    inner: Policy,
    control: Arc<CloseControl>,
    closing: bool,
    issued: bool,
}
impl FilePolicy for DeferredPolicy {
    fn read(&self) -> EditorRead {
        self.inner.read()
    }
    fn set_wake(&mut self, wake: Wake) {
        *self.control.wake.lock().unwrap() = Some(wake.clone());
        self.inner.set_wake(wake);
    }
    fn observe_dirty(&mut self, _: bool, _: u64) {}
    fn command(
        &mut self,
        intent: FileIntent,
        text: &mut dyn FnMut() -> String,
    ) -> Result<Vec<EditorEffect>, String> {
        match intent {
            FileIntent::RequestClose => {
                self.closing = true;
                if !self.issued {
                    self.issued = true;
                    self.control.issued.fetch_add(1, Ordering::SeqCst);
                }
                Ok(vec![EditorEffect::Close(CloseState::Deferred)])
            }
            FileIntent::CloseCancel => {
                self.closing = false;
                Ok(vec![EditorEffect::Close(CloseState::Cancelled)])
            }
            _ => self.inner.command(intent, text),
        }
    }
    fn take_jobs(&mut self) -> Vec<Box<dyn FileJob>> {
        Vec::new()
    }
    fn poll_one(&mut self, changed: bool) -> Option<Vec<EditorEffect>> {
        if let Some(reply) = self.control.reply.lock().unwrap().take() {
            return Some(match reply {
                Ok(()) if self.closing => vec![EditorEffect::Close(CloseState::Ready)],
                Ok(()) => Vec::new(),
                Err(error) => vec![EditorEffect::Close(CloseState::Blocked(error))],
            });
        }
        self.inner.poll_one(changed)
    }
    fn capture(
        &self,
        _: u64,
        _: &mut dyn FnMut() -> String,
    ) -> Result<Option<Box<dyn DraftCapture>>, String> {
        Ok(None)
    }
}
struct DeferredFactory(Arc<CloseControl>);
impl FilePolicyFactory for DeferredFactory {
    fn resolve(
        &self,
        _: &WorkspaceId,
        _: &WorkspaceFileId,
    ) -> Result<Box<dyn ResolveFileJob>, String> {
        Ok(Box::new(Resolve))
    }
    fn bind(&self, _: &WorkspaceId, _: &WorkspaceFileId) -> Result<Box<dyn FilePolicy>, String> {
        Ok(Box::new(DeferredPolicy {
            inner: Policy {
                wake: None,
                pending: false,
            },
            control: self.0.clone(),
            closing: false,
            issued: false,
        }))
    }
}
#[gpui_kit::test]
fn deferred_close_cancel_repeat_and_negative_outcomes_keep_exact_resource(cx: &mut TestAppContext) {
    cx.update(gpui_kit::init);
    let control = Arc::new(CloseControl::default());
    let output = Rc::new(std::cell::RefCell::new(None));
    let out = output.clone();
    let (_, cx) = cx.add_window_view(|window, cx| {
        let files = FilesSurface::new(
            crate::WorkspaceService::new(WorkspaceId::new(), |_| Ok(Vec::new())),
            Arc::new(DeferredFactory(control.clone())),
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
    let file = WorkspaceFileId::new("canonical.txt").unwrap();
    cx.update(|window, cx| files.open(file.clone(), window, cx));
    while files.owner.read_with(cx, |o, _| o.resources.is_empty()) {
        cx.run_until_parked();
    }
    let original = cx
        .update(|_, cx| files.resource_identity(&file, cx))
        .unwrap();
    cx.update(|window, cx| {
        assert_eq!(files.request_close(&file, window, cx), CloseState::Deferred);
        assert_eq!(files.request_close(&file, window, cx), CloseState::Deferred);
        assert_eq!(
            files.resolve_close(&file, FileIntent::CloseCancel, window, cx),
            CloseState::Cancelled
        );
    });
    assert_eq!(control.issued.load(Ordering::SeqCst), 1);
    for reply in [
        Ok(()),
        Err("retirement failed".into()),
        Err("receipt disconnected".into()),
    ] {
        if reply.is_err() {
            cx.update(|window, cx| {
                assert_eq!(files.request_close(&file, window, cx), CloseState::Deferred);
            });
        }
        *control.reply.lock().unwrap() = Some(reply);
        control.wake.lock().unwrap().as_ref().unwrap()();
        cx.run_until_parked();
        assert_eq!(
            cx.update(|_, cx| files.resource_identity(&file, cx)),
            Some(original)
        );
    }
    cx.update(|window, cx| {
        assert_eq!(files.request_close(&file, window, cx), CloseState::Deferred)
    });
    assert_eq!(control.issued.load(Ordering::SeqCst), 1);
    *control.reply.lock().unwrap() = Some(Ok(()));
    control.wake.lock().unwrap().as_ref().unwrap()();
    cx.run_until_parked();
    assert!(
        cx.update(|_, cx| files.resource_identity(&file, cx))
            .is_none()
    );
}
impl Render for FocusHost {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let other = self.other.clone();
        gpui_kit::div()
            .size_full()
            .flex()
            .flex_col()
            .child(
                gpui_kit::component::button::Button::new("other-focus")
                    .label("Other input")
                    .on_click(move |_, window, cx| {
                        other.update(cx, |editor, cx| editor.focus(window, cx))
                    }),
            )
            .child(gpui_kit::component::input::Editor::new(&self.other))
            .child(gpui_kit::div().flex_1().child(self.host.clone()))
    }
}
#[gpui_kit::test]
fn pending_first_load_does_not_steal_pointer_transferred_focus(cx: &mut TestAppContext) {
    cx.update(gpui_kit::init);
    let control = Arc::new(LoadControl::default());
    let surface = std::rc::Rc::new(std::cell::RefCell::new(None));
    let output = surface.clone();
    let other_out = std::rc::Rc::new(std::cell::RefCell::new(None));
    let other_copy = other_out.clone();
    let (_, cx) = cx.add_window_view(|window, cx| {
        let files = FilesSurface::new(
            crate::WorkspaceService::new(WorkspaceId::new(), |_| Ok(Vec::new())),
            Arc::new(LoadFactory(control.clone())),
            "workspace".into(),
            Vec::new(),
            window,
            cx,
        )
        .unwrap();
        output.replace(Some(files.clone()));
        let host = cx.new(|cx| {
            let observer = cx.observe(&files.owner, |_, _, cx| cx.notify());
            Host {
                files,
                _observer: observer,
            }
        });
        let other =
            cx.new(|cx| gpui_kit::base::input::EditorState::new(window, cx).default_value("other"));
        other_copy.replace(Some(other.clone()));
        let view = cx.new(|_| FocusHost { host, other });
        gpui_kit::component::Root::new(view, window, cx)
    });
    let files = surface.borrow().as_ref().unwrap().clone();
    cx.update(|window, cx| files.open(WorkspaceFileId::new("alias.txt").unwrap(), window, cx));
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(2);
    while files
        .owner
        .read_with(cx, |owner, _| owner.selected.is_none())
    {
        cx.run_until_parked();
        assert!(std::time::Instant::now() < deadline);
    }
    let file = WorkspaceFileId::new("canonical.txt").unwrap();
    let resource = files.owner.read_with(cx, |o, _| o.resources[&file].clone());
    assert!(resource.read_with(cx, |r, _| r.editor().is_none()));
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.click("other-focus", cx);
    });
    control.released.store(true, Ordering::SeqCst);
    let wake = control.wake.lock().unwrap().clone().unwrap();
    wake();
    cx.run_until_parked();
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.input("typed elsewhere", cx);
    });
    let other = other_out.borrow().as_ref().unwrap().clone();
    other.read_with(cx, |editor, _| {
        assert!(editor.text().to_string().contains("typed elsewhere"))
    });
    resource.read_with(cx, |r, cx| {
        assert_eq!(
            r.editor().unwrap().read(cx).text().to_string(),
            "source Ω\n"
        )
    });
}
struct Host {
    files: FilesSurface,
    _observer: gpui_kit::Subscription,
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
fn stock_root_open_alias_mounts_same_input_and_accepts_real_typing(cx: &mut TestAppContext) {
    cx.update(gpui_kit::init);
    let count = Arc::new(AtomicUsize::new(0));
    let workspace = WorkspaceId::new();
    let surface = std::rc::Rc::new(std::cell::RefCell::new(None));
    let output = surface.clone();
    let (_, cx) = cx.add_window_view(|window, cx| {
        let files = FilesSurface::new(
            crate::WorkspaceService::new(workspace, |_| Ok(Vec::new())),
            Arc::new(Factory(count.clone())),
            "workspace".into(),
            Vec::new(),
            window,
            cx,
        )
        .unwrap();
        output.replace(Some(files.clone()));
        let host = cx.new(|cx| {
            let observer = cx.observe(&files.owner, |_, _, cx| cx.notify());
            Host {
                files,
                _observer: observer,
            }
        });
        gpui_kit::component::Root::new(host, window, cx)
    });
    let files = surface.borrow().as_ref().unwrap().clone();
    cx.update(|window, cx| files.open(WorkspaceFileId::new("alias.txt").unwrap(), window, cx));
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(2);
    while files
        .owner
        .read_with(cx, |owner, _| owner.selected.is_none())
    {
        cx.run_until_parked();
        assert!(std::time::Instant::now() < deadline);
        std::thread::yield_now();
    }
    let file = WorkspaceFileId::new("canonical.txt").unwrap();
    let resource = files
        .owner
        .read_with(cx, |owner, _| owner.resources[&file].clone());
    while resource.read_with(cx, |resource, _| resource.editor().is_none()) {
        cx.run_until_parked();
        assert!(std::time::Instant::now() < deadline);
    }
    let id = resource.read_with(cx, |r, _| r.editor().unwrap().entity_id());
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.input("typed", cx);
    });
    resource.read_with(cx, |r, cx| {
        assert!(
            r.editor()
                .unwrap()
                .read(cx)
                .text()
                .to_string()
                .contains("typed")
        )
    });
    let editor = resource.read_with(cx, |resource, _| resource.editor().unwrap().clone());
    cx.update(|window, cx| {
        window.press("cmd-a", cx);
        window.input("Alpha alpha alpha", cx);
        window.press("cmd-f", cx);
    });
    cx.run_until_parked();
    cx.update(|window, cx| {
        window.render_frame(cx);
        assert!(window.find("file-search-bar").visible());
        assert!(window.try_find("search-panel").is_none());
        window.input("alpha", cx);
    });
    cx.run_until_parked();
    assert_eq!(
        editor.read_with(cx, |editor, _| editor.search_session().matcher.len()),
        3
    );
    cx.update(|window, cx| window.press("enter", cx));
    cx.run_until_parked();
    assert_eq!(
        editor.read_with(cx, |editor, _| editor.search_session().matcher.current()),
        Some(1)
    );
    cx.update(|window, cx| window.press("shift-enter", cx));
    cx.run_until_parked();
    assert_eq!(
        editor.read_with(cx, |editor, _| editor.search_session().matcher.current()),
        Some(0)
    );
    cx.update(|window, cx| {
        files.set_locale(octarium_domain::settings::locale::SupportedLocale::ZhCn, cx);
        window.render_frame(cx);
        assert_eq!(window.find("file-search-query").label(), Some("查找"));
        window.click("file-search-case", cx);
    });
    cx.run_until_parked();
    assert_eq!(
        editor.read_with(cx, |editor, _| editor.search_session().matcher.len()),
        2
    );
    cx.update(|window, cx| window.click("file-search-toggle-replace", cx));
    cx.run_until_parked();
    cx.update(|window, cx| {
        window.render_frame(cx);
        assert!(window.find("file-search-replacement").visible());
        window.input("beta", cx);
        window.click("file-search-replace-all", cx);
    });
    cx.run_until_parked();
    assert_eq!(
        editor.read_with(cx, |editor, _| editor.text().to_string()),
        "Alpha beta beta"
    );
    cx.update(|window, cx| {
        window.click("file-search-replacement", cx);
        window.press("escape", cx);
    });
    cx.run_until_parked();
    cx.update(|window, cx| {
        window.render_frame(cx);
        assert!(window.try_find("file-search-bar").is_none());
        assert!(editor.read(cx).focus_handle(cx).is_focused(window));
        window.press("cmd-z", cx);
    });
    cx.run_until_parked();
    assert_eq!(
        editor.read_with(cx, |editor, _| editor.text().to_string()),
        "Alpha alpha alpha"
    );
    assert_eq!(editor.entity_id(), id);
    cx.update(|window, cx| {
        files.open(
            WorkspaceFileId::new("second-alias.txt").unwrap(),
            window,
            cx,
        )
    });
    while files
        .owner
        .read_with(cx, |owner, _| !owner.pending.is_empty())
    {
        cx.run_until_parked();
        assert!(std::time::Instant::now() < deadline);
        std::thread::yield_now();
    }
    assert_eq!(count.load(Ordering::SeqCst), 1);
    resource.read_with(cx, |r, _| assert_eq!(r.editor().unwrap().entity_id(), id));
    let old_id = resource.entity_id();
    let old_command = cx.update(|_, cx| {
        files.owner.update(cx, |_, cx| {
            Owner::language_command(file.clone(), old_id, cx)
        })
    });
    let events = Rc::new(std::cell::RefCell::new(Vec::new()));
    let output = events.clone();
    cx.update(|window, cx| {
        files.set_event_sink(
            Some(Rc::new(move |event, _, _| output.borrow_mut().push(event))),
            cx,
        );
        old_command(Some("old-language".into()), window, cx);
        assert_eq!(files.request_close(&file, window, cx), CloseState::Ready);
    });
    cx.run_until_parked();
    let delayed = events
        .borrow()
        .iter()
        .filter(|event| {
            matches!(
                event.change,
                FilesChange::Closed(_) | FilesChange::LanguageChanged { .. }
            )
        })
        .cloned()
        .collect::<Vec<_>>();
    assert_eq!(
        delayed.len(),
        1,
        "language event expires once resource is absent"
    );
    cx.update(|window, cx| files.open(file.clone(), window, cx));
    while files
        .owner
        .read_with(cx, |owner, _| !owner.pending.is_empty())
    {
        cx.run_until_parked();
    }
    let new_id = cx
        .update(|_, cx| files.resource_identity(&file, cx))
        .unwrap();
    assert_ne!(new_id, FilesResourceIdentity(old_id));
    events.borrow_mut().clear();
    cx.update(|window, cx| {
        files.set_language(&file, Some("current-language".into()), window, cx);
        old_command(Some("stale-selector".into()), window, cx);
        files.owner.update(cx, |owner, cx| {
            owner.emit_resource(
                FilesChange::Closed(file.clone()),
                Some(FilesResourceIdentity(old_id)),
                window,
                cx,
            );
            owner.emit_resource(
                FilesChange::LanguageChanged {
                    file: file.clone(),
                    language: Some("stale-language".into()),
                },
                Some(FilesResourceIdentity(old_id)),
                window,
                cx,
            );
        });
    });
    cx.run_until_parked();
    assert_eq!(events.borrow().len(), 1);
    assert!(
        matches!(&events.borrow()[0].change,FilesChange::LanguageChanged{language:Some(language),..} if language=="current-language")
    );
    assert_eq!(events.borrow()[0].resource, Some(new_id));
    cx.update(|_, cx| {
        assert_eq!(files.language(&file, cx), Some("current-language".into()));
        assert_eq!(files.resource_identity(&file, cx), Some(new_id));
        files.set_event_sink(None, cx);
    });
}

#[gpui_kit::test]
fn markdown_preview_retains_live_draft_selection_scroll_and_undo(cx: &mut TestAppContext) {
    cx.update(gpui_kit::init);
    let workspace = WorkspaceId::new();
    let scope = DraftDeliveryScope::new();
    let output = Rc::new(std::cell::RefCell::new(None));
    let out = output.clone();
    let (_, cx) = cx.add_window_view(|window, cx| {
        let files = FilesSurface::new(
            crate::WorkspaceService::new(workspace.clone(), |_| Ok(Vec::new())),
            Arc::new(RestoreFactory(scope.clone())),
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
    let file = WorkspaceFileId::new("draft.md").unwrap();
    cx.update(|window, cx| {
        files
            .hydrate(
                WorkspaceDrafts {
                    workspace: workspace.clone(),
                    drafts: vec![Box::new(RestoreTicket {
                        scope,
                        workspace,
                        file: file.clone(),
                    })],
                    warnings: Vec::new(),
                },
                Some(file.clone()),
                window,
                cx,
            )
            .unwrap();
    });
    cx.run_until_parked();
    let resource = files
        .owner
        .read_with(cx, |owner, _| owner.resources[&file].clone());
    let editor = resource.read_with(cx, |resource, _| resource.editor().unwrap().clone());
    let source = format!(
        "# 草稿 Ω\n\n```mermaid\ngraph TD\nA-->B\n```\n\n{}",
        "long paragraph\n\n".repeat(150)
    );
    cx.update(|window, cx| {
        files.focus(&file, window, cx);
        window.render_frame(cx);
        window.press("cmd-a", cx);
        window.input(&source, cx);
    });
    cx.run_until_parked();
    cx.update(|window, cx| {
        editor.update(cx, |editor, cx| {
            editor.set_selected_range(2..4, cx);
            editor.set_scroll_offset(gpui_kit::point(gpui_kit::px(0.), gpui_kit::px(-120.)), cx);
        });
        window.render_frame(cx);
    });
    let scroll = editor.read_with(cx, |editor, _| editor.scroll_offset());
    let selection = editor.read_with(cx, |editor, _| editor.selected_range());
    let markdown_id = format!("file-preview-{}", resource.entity_id());
    assert!(scroll.y < gpui_kit::px(0.));
    for _ in 0..3 {
        cx.update(|window, cx| {
            window.click("file-toggle-preview", cx);
            window.render_frame(cx);
            assert!(window.find("file-preview").visible());
            assert_eq!(
                window.find(markdown_id.clone()).label(),
                Some(source.as_str())
            );
            assert_eq!(
                window.find(format!("{markdown_id}-markdown-0")).label(),
                Some("草稿 Ω")
            );
            assert!(!editor.read(cx).focus_handle(cx).is_focused(window));
            window.input("must not edit hidden source", cx);
            assert_eq!(editor.read(cx).text().to_string(), source);
            window.click("file-toggle-preview", cx);
            window.render_frame(cx);
            assert!(window.try_find("file-preview").is_none());
            assert!(editor.read(cx).focus_handle(cx).is_focused(window));
            assert_eq!(editor.read(cx).selected_range(), selection);
            assert_eq!(editor.read(cx).scroll_offset(), scroll);
            assert_eq!(
                resource.read(cx).editor().unwrap().entity_id(),
                editor.entity_id()
            );
        });
        cx.run_until_parked();
    }
    resource.read_with(cx, |resource, _| {
        assert!(
            matches!(
                resource.prepared_diagram("graph TD\nA-->B"),
                Some(octarium_ui_text::markdown::preview::DiagramResult::Ready { .. })
            ),
            "preview must render the current unsaved draft"
        );
    });
    cx.update(|window, cx| window.press("cmd-z", cx));
    cx.run_until_parked();
    assert_eq!(
        editor.read_with(cx, |editor, _| editor.text().to_string()),
        source.strip_suffix('\n').unwrap(),
        "the final typed newline remains undoable after switching modes"
    );
    cx.update(|window, cx| {
        window.click("file-toggle-preview", cx);
        window.render_frame(cx);
        assert_eq!(
            window.find(markdown_id.clone()).label(),
            source.strip_suffix('\n')
        );
        // Policy-driven reload while Preview is mounted must also invalidate its snapshot.
        resource.update(cx, |resource, cx| {
            resource.install_text("# Reloaded\n".into(), window, cx)
        });
        window.render_frame(cx);
        assert_eq!(
            window.find(markdown_id.clone()).label(),
            Some("# Reloaded\n")
        );
        window.click("file-toggle-preview", cx);
        window.render_frame(cx);
        assert_eq!(editor.read(cx).text().to_string(), "# Reloaded\n");
    });
}
