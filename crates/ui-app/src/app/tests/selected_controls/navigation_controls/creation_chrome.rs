use super::*;

mod late_admission;

#[gpui_kit::test]
fn creation_omits_workspace_chrome_and_drawer_then_restores_preferences(cx: &mut TestAppContext) {
    let (root, _, visual) = navigation_app(cx, true);
    settle(&root, visual);
    let project = root.read_with(visual, |root, cx| {
        root.navigator.as_ref().unwrap().read(cx).projects()[0]
            .id
            .clone()
    });
    root.update_in(visual, |root, _, cx| {
        root.shell.update(cx, |shell, cx| {
            shell.adopt_panel_preferences(
                octarium_ui_shell::ShellPanelPreferences {
                    session_width: 310.,
                    workspace_width: 270.,
                    session_visible: true,
                    workspace_visible: true,
                },
                cx,
            );
        });
    });
    visual.update(|window, cx| window.render_frame(cx));
    visual.update(|window, _| {
        assert_eq!(window.find("chrome-title").label(), Some("First"));
        assert!(window.find("drawer-column").visible());
    });
    root.update_in(visual, |root, window, cx| {
        root.request_navigation(
            octarium_ui_workspace::navigation::NavigationIntent::NewWorkspace(project),
            window,
            cx,
        );
    });
    visual.update(|window, cx| window.render_frame(cx));
    visual.update(|window, _| {
        assert!(window.find("workspace-create").visible());
        for id in [
            "chrome-title",
            "chrome-project",
            "drawer-column",
            "drawer-menu",
            "toggle-workspace-files",
        ] {
            assert!(
                window.try_find(id).is_none(),
                "creation must not render {id}"
            );
        }
    });
    visual.update(|window, cx| window.press("escape", cx));
    settle(&root, visual);
    visual.update(|window, _| {
        assert_eq!(window.find("chrome-title").label(), Some("First"));
        assert!(window.find("drawer-column").visible());
        assert!(window.find("toggle-workspace-files").visible());
    });
    root.read_with(visual, |root, cx| {
        let panels = root.shell.read(cx).panel_preferences();
        assert!(panels.workspace_visible);
        assert_eq!(panels.workspace_width, 270.);
    });
}

pub(super) fn project_settings(id: &str) -> octarium_api::snapshots::SettingsSnapshot {
    use octarium_api::{
        commands::{ModelChoice, ThinkingChoice},
        snapshots::*,
    };
    let model = ModelChoice {
        provider: "p".into(),
        id: id.into(),
    };
    let levels = vec![ThinkingChoice("low".into()), ThinkingChoice("high".into())];
    let option = ModelOption {
        identity: model.clone(),
        name: id.into(),
        reasoning: true,
        context_window: None,
        levels: levels.clone(),
    };
    let mut alternate = option.clone();
    alternate.identity.id = format!("alternate-{id}");
    alternate.name = alternate.identity.id.clone();
    SettingsSnapshot {
        models: vec![option, alternate],
        local: Some(Selection {
            model: Some(model.clone()),
            thinking: Some(levels[0].clone()),
            selected_model: None,
        }),
        levels_model: Some(model),
        levels,
        catalog_loaded: true,
        ..Default::default()
    }
}

#[derive(Default)]
struct PendingRead {
    result: Option<Result<octarium_api::snapshots::SettingsSnapshot, String>>,
    waker: Option<std::task::Waker>,
}
impl PendingRead {
    fn complete(&mut self, result: Result<octarium_api::snapshots::SettingsSnapshot, String>) {
        self.result = Some(result);
        if let Some(waker) = self.waker.take() {
            waker.wake();
        }
    }
}

#[gpui_kit::test]
fn project_catalog_reads_follow_selection_reject_stale_results_and_die_with_page(
    cx: &mut TestAppContext,
) {
    let (root, calls, visual) = navigation_app(cx, true);
    settle(&root, visual);
    let requests = Arc::new(Mutex::new(Vec::new()));
    let captured = requests.clone();
    let destination =
        ProjectId::from_persisted_path(std::path::Path::new("/other-project")).unwrap();
    let original = root.update_in(visual, |root, window, cx| {
        let resources = root
            .startup
            .as_mut()
            .unwrap()
            .resources_mut()
            .unwrap()
            .resources
            .as_mut()
            .unwrap();
        resources.project_reader = Some(Arc::new(move |project| {
            let request = Arc::new(Mutex::new(PendingRead::default()));
            captured.lock().unwrap().push((project, request.clone()));
            Box::pin(std::future::poll_fn(move |cx| {
                let mut request = request.lock().unwrap();
                if let Some(result) = request.result.take() {
                    std::task::Poll::Ready(result)
                } else {
                    request.waker = Some(cx.waker().clone());
                    std::task::Poll::Pending
                }
            }))
        }));
        let mut project = resources.inner.workspaces.projects[0].clone();
        let original = project.id.clone();
        project.id = destination.clone();
        project.display_name = "Other project".into();
        resources.inner.workspaces.projects.push(project);
        resources
            .inner
            .workspaces
            .navigation
            .project_order
            .push(destination.clone());
        root.hydrate_navigator(cx);
        root.request_navigation(
            octarium_ui_workspace::navigation::NavigationIntent::NewWorkspace(original.clone()),
            window,
            cx,
        );
        original
    });
    settle(&root, visual);
    visual.update(|window, cx| {
        window.input("Retained draft", cx);
        window.press("enter", cx);
    });
    assert!(
        !calls
            .lock()
            .unwrap()
            .iter()
            .any(|c| c.starts_with("create:")),
        "loading must not submit fallback settings"
    );
    let choose = |id: &ProjectId, visual: &mut gpui_kit::VisualTestContext| {
        visual.update(|window, cx| window.click("workspace-create-project", cx));
        visual.update(|window, cx| window.render_frame(cx));
        visual.update(|window, cx| {
            window.click(
                format!("workspace-create-project-option-{}", id.as_str()),
                cx,
            )
        });
        visual.run_until_parked();
        visual.update(|window, cx| window.render_frame(cx));
    };
    choose(&destination, visual);
    choose(&original, visual);
    {
        let requests = requests.lock().unwrap();
        assert_eq!(requests.len(), 3);
        assert_eq!(requests[0].0, original);
        assert_eq!(requests[1].0, destination);
        assert_eq!(requests[2].0, original);
        requests[2]
            .1
            .lock()
            .unwrap()
            .complete(Ok(project_settings("fresh")));
    }
    settle(&root, visual);
    visual.update(|window, _| {
        assert_eq!(
            window.find("workspace-create-model-value").label(),
            Some("fresh")
        )
    });
    {
        let requests = requests.lock().unwrap();
        requests[0]
            .1
            .lock()
            .unwrap()
            .complete(Ok(project_settings("stale-a")));
        requests[1]
            .1
            .lock()
            .unwrap()
            .complete(Ok(project_settings("stale-b")));
    }
    settle(&root, visual);
    visual.update(|window, _| {
        assert_eq!(
            window.find("workspace-create-model-value").label(),
            Some("fresh")
        )
    });
    // A fresh failed read offers Retry, preserving the draft without creating anything.
    choose(&destination, visual);
    requests.lock().unwrap()[3]
        .1
        .lock()
        .unwrap()
        .complete(Err("controlled discovery error".into()));
    settle(&root, visual);
    visual.update(|window, cx| window.click("workspace-create-catalog-retry", cx));
    settle(&root, visual);
    assert_eq!(requests.lock().unwrap().len(), 5);
    let weak_page = root.read_with(visual, |root, cx| {
        let page = &root.pending_creation.as_ref().unwrap().page;
        assert_eq!(page.read(cx).prompt(cx), "Retained draft");
        assert!(root.selected.is_none());
        // Registration has not happened; the origin retains only its existing session.
        assert!(
            root.residents
                .values()
                .all(|r| r.features.sessions.read().open_ids()
                    == vec![octarium_domain::SessionId::new("anchor")])
        );
        page.downgrade()
    });
    visual.update(|window, cx| window.press("escape", cx));
    settle(&root, visual);
    requests.lock().unwrap()[4]
        .1
        .lock()
        .unwrap()
        .complete(Ok(project_settings("closed-page")));
    settle(&root, visual);
    visual.update(|window, _| assert!(window.try_find("workspace-create").is_none()));
    visual.update(|_, _| assert!(weak_page.upgrade().is_none()));
    assert!(
        !calls
            .lock()
            .unwrap()
            .iter()
            .any(|c| c.starts_with("create:"))
    );
}

pub(super) struct CreationBackend {
    inner: Arc<ClosingBackend>,
    pub(super) commands: Mutex<Vec<Command>>,
}
impl CreationBackend {
    pub(super) fn new() -> Arc<Self> {
        let inner = ClosingBackend::new(false);
        let mut snapshot = inner
            .hub
            .snapshot_subscribe(std::num::NonZeroUsize::new(32).unwrap(), None)
            .unwrap()
            .snapshot;
        snapshot.sessions.clear();
        snapshot.registry.workspaces[0].id = WorkspaceId::parse("created-workspace").unwrap();
        inner
            .hub
            .replace_snapshot_and_require_resync(|cursor| {
                snapshot.cursor = cursor.clone();
                snapshot
            })
            .unwrap();
        Arc::new(Self {
            inner,
            commands: Mutex::new(vec![]),
        })
    }
}
impl Backend for CreationBackend {
    fn identity(&self) -> ServiceId {
        self.inner.identity()
    }
    fn capabilities(&self) -> Capabilities {
        self.inner.capabilities()
    }
    fn command(&self, command: Command) -> Result<RequestHandle<CommandResult>, BackendError> {
        self.commands.lock().unwrap().push(command.clone());
        self.inner.command(command)
    }
    fn query(&self, query: Query) -> Result<RequestHandle<QueryResult>, BackendError> {
        self.inner.query(query)
    }
    fn snapshot_subscribe(
        &self,
        keys: Vec<ResourceKey>,
        wake: Option<Wake>,
    ) -> Result<SnapshotSubscription, BackendError> {
        self.inner.snapshot_subscribe(keys, wake)
    }
    fn cancel(&self, request: &RequestId) -> Result<Cancellation, BackendError> {
        self.inner.cancel(request)
    }
}
