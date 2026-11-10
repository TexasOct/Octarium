use gpui_kit::{IntoElement, Render, Styled as _, TestAppContext, div};

use super::*;
struct ColdBackend(octarium_api::ServiceId);
impl octarium_api::Backend for ColdBackend {
    fn identity(&self) -> octarium_api::ServiceId {
        self.0.clone()
    }
    fn capabilities(&self) -> octarium_api::Capabilities {
        octarium_api::Capabilities {
            sessions: true,
            settings: true,
            extensions: false,
            files: false,
            file_save: false,
            workspace_registry: false,
            request_capacity: std::num::NonZeroUsize::new(32).unwrap(),
            subscription_capacity: std::num::NonZeroUsize::new(32).unwrap(),
            lifetime: octarium_api::LocalLifetimePolicy::desktop(),
        }
    }
    fn command(
        &self,
        command: octarium_api::Command,
    ) -> Result<octarium_api::RequestHandle<octarium_api::CommandResult>, octarium_api::BackendError>
    {
        panic!("workspace callbacks must not dispatch a command: {command:?}")
    }
    fn query(
        &self,
        _: octarium_api::Query,
    ) -> Result<octarium_api::RequestHandle<octarium_api::QueryResult>, octarium_api::BackendError>
    {
        unreachable!()
    }
    fn snapshot_subscribe(
        &self,
        _: Vec<octarium_api::identity::ResourceKey>,
        _: Option<octarium_api::Wake>,
    ) -> Result<octarium_api::SnapshotSubscription, octarium_api::BackendError> {
        Err(octarium_api::BackendError::new(
            octarium_api::ErrorCode::Busy,
            "cold workspace observer",
        ))
    }
    fn cancel(
        &self,
        _: &octarium_api::RequestId,
    ) -> Result<octarium_api::Cancellation, octarium_api::BackendError> {
        unreachable!()
    }
}
struct Empty;
impl Render for Empty {
    fn render(&mut self, _: &mut Window, _: &mut gpui_kit::Context<Self>) -> impl IntoElement {
        div().size_full()
    }
}
#[gpui_kit::test]
fn browser_sources_use_session_display_titles_and_localized_empty_fallback(
    cx: &mut TestAppContext,
) {
    use octarium_domain::{SessionSummary, settings::locale::SupportedLocale};
    let workspace = octarium_api::WorkspaceKey {
        backend: octarium_api::BackendId::parse("browser-titles").unwrap(),
        workspace: octarium_domain::workspace::WorkspaceId::parse("workspace").unwrap(),
    };
    let sessions = octarium_ui_sessions::SessionsHandle::from_backend(
        Arc::new(ColdBackend(octarium_api::ServiceId {
            backend: workspace.backend.clone(),
            epoch: 1,
        })),
        workspace,
        None,
    )
    .unwrap();
    let (_, cx) = cx.add_window_view(|_, _| Empty);
    cx.update(|window, cx| {
        let mut owner = SubagentsOwner::new(sessions, &mut PanelRegistry::default()).unwrap();
        for (id, name, display, first) in [
            (
                "named",
                Some("raw\nname"),
                Some("Readable name"),
                Some("Earlier prompt"),
            ),
            ("prompt", None, None, Some("Fix workspace deletion")),
            ("empty", None, None, None),
            ("duplicate", None, None, Some("Fix workspace deletion")),
        ] {
            let id = SessionId::new(id);
            owner.eligible.insert(
                id.clone(),
                SessionCapture {
                    id: id.clone(),
                    summary: SessionSummary {
                        id,
                        session_file: None,
                        workspace_root: "/fixture".into(),
                        name: name.map(str::to_owned),
                        name_display: display.map(Into::into),
                        first_message: first.map(Into::into),
                        last_activity: 0,
                        runtime_state: Default::default(),
                        unread_activity: false,
                    },
                    prompt: String::new(),
                    displayed: None,
                },
            );
        }
        owner.set_locale(SupportedLocale::EnUs, window, cx);
        let titles = owner
            .sources(cx)
            .into_iter()
            .map(|s| (s.id.0, s.title))
            .collect::<HashMap<_, _>>();
        assert_eq!(titles["named"], "Readable name");
        assert_eq!(titles["prompt"], "Fix workspace deletion");
        assert_eq!(titles["duplicate"], titles["prompt"]);
        let mut i18n = octarium_i18n::I18n::new(SupportedLocale::EnUs);
        assert_eq!(
            titles["empty"],
            i18n.tr(octarium_i18n::message::MessageId::AppNewSessionName, &[])
        );
        owner.set_locale(SupportedLocale::ZhCn, window, cx);
        i18n.set_locale(SupportedLocale::ZhCn);
        assert_eq!(
            owner
                .sources(cx)
                .into_iter()
                .find(|s| s.id.0 == "empty")
                .unwrap()
                .title,
            i18n.tr(octarium_i18n::message::MessageId::AppNewSessionName, &[])
        );
    });
}
#[gpui_kit::test]
fn stale_workspace_browser_callbacks_and_jobs_cannot_adopt_same_workspace_replacement(
    cx: &mut TestAppContext,
) {
    let workspace = octarium_api::WorkspaceKey {
        backend: octarium_api::BackendId::parse("workspace-browser-fence").unwrap(),
        workspace: octarium_domain::workspace::WorkspaceId::parse("workspace").unwrap(),
    };
    let backend = Arc::new(ColdBackend(octarium_api::ServiceId {
        backend: workspace.backend.clone(),
        epoch: 1,
    }));
    let sessions =
        octarium_ui_sessions::SessionsHandle::from_backend(backend, workspace, None).unwrap();
    let (_, cx) = cx.add_window_view(|_, _| Empty);
    cx.update(|window, cx| {
        let original =
            SubagentsOwner::new(sessions.clone(), &mut PanelRegistry::default()).unwrap();
        let callbacks = original.browser_actions();
        let replacement = SubagentsOwner::new(sessions, &mut PanelRegistry::default()).unwrap();
        (callbacks.place)(SubagentPlacement::Sidebar, window, cx);
        (callbacks.hydrate)(Some(SessionId::new("late")), window, cx);
        (callbacks.close)(window, cx);
        let commands = std::mem::take(&mut *original.queue.borrow_mut());
        assert_eq!(
            commands.len(),
            3,
            "actual original callbacks kept their original queue"
        );
        for command in commands {
            let lifetime = match command {
                Intent::Place(lifetime, _)
                | Intent::Hydrate(lifetime, _)
                | Intent::Close(lifetime) => lifetime,
                _ => unreachable!(),
            };
            assert!(
                !replacement.workspace_current(&lifetime),
                "same WorkspaceKey cannot replace original owner authority"
            );
        }
        assert!(replacement.queue.borrow().is_empty());
        assert!(replacement.browser.is_none());
        assert!(
            !replacement.workspace_current(&original.lifetime),
            "queued hydration also retains the original lifetime"
        );
    });
}
#[gpui_kit::test]
fn suspended_sidebar_cannot_resume_into_same_key_replacement_owner(cx: &mut TestAppContext) {
    let workspace = octarium_api::WorkspaceKey {
        backend: octarium_api::BackendId::parse("workspace-presentation-fence").unwrap(),
        workspace: octarium_domain::workspace::WorkspaceId::parse("workspace").unwrap(),
    };
    let backend = Arc::new(ColdBackend(octarium_api::ServiceId {
        backend: workspace.backend.clone(),
        epoch: 1,
    }));
    let sessions =
        octarium_ui_sessions::SessionsHandle::from_backend(backend, workspace, None).unwrap();
    let (_, cx) = cx.add_window_view(|_, _| Empty);
    cx.update(|window, cx| {
        let mut original =
            SubagentsOwner::new(sessions.clone(), &mut PanelRegistry::default()).unwrap();
        let browser = original.browser(None, window, cx).unwrap();
        original.sidebar = Some(browser.clone());
        let saved = original.suspend_presentations(cx);
        assert!(original.sidebar.is_none());
        assert_eq!(
            original.browser.as_ref().unwrap().entity_id(),
            browser.entity_id()
        );
        let mut replacement = SubagentsOwner::new(sessions, &mut PanelRegistry::default()).unwrap();
        // Even equal workspace and view identities cannot replace the exact
        // original owner lifetime captured by the suspension operation.
        replacement.browser = Some(browser);
        replacement.resume_presentations(saved, cx);
        assert!(replacement.sidebar.is_none());
        assert!(replacement.queue.borrow().is_empty());
    });
}
