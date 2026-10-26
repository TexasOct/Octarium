use std::sync::{Arc, Mutex};

use gpui_kit::{AppContext, ParentElement, TestAppContext, div};
use minipi_ui_terminal::runtime::*;

use super::*;
use crate::client::*;

pub(super) enum Absent {}
pub(super) struct Events;
impl alacritty_terminal::event::EventListener for Events {
    fn send_event(&self, _: alacritty_terminal::event::Event) {}
}
impl TerminalFactory for Absent {
    type Runtime = NoTerminalRuntime;
    fn spawn(self, _: &std::path::Path) -> Result<Arc<Self::Runtime>, String> {
        match self {}
    }
}
impl TerminalRuntime for Absent {
    type Events = Events;
    fn with_term<T>(&self, _: impl FnOnce(&mut alacritty_terminal::Term<Events>) -> T) -> T {
        match *self {}
    }
    fn take_changed(&self) -> bool {
        match *self {}
    }
    fn title(&self) -> String {
        match *self {}
    }
    fn set_default_colors(
        &self,
        _: alacritty_terminal::vte::ansi::Rgb,
        _: alacritty_terminal::vte::ansi::Rgb,
    ) {
        match *self {}
    }
    fn default_color(
        _: usize,
        defaults: [alacritty_terminal::vte::ansi::Rgb; 2],
    ) -> alacritty_terminal::vte::ansi::Rgb {
        defaults[0]
    }
    fn error(&self) -> Option<String> {
        match *self {}
    }
    fn exited(&self) -> bool {
        match *self {}
    }
    fn cleanup_finished(&self) -> bool {
        match *self {}
    }
    fn write(&self, _: Vec<u8>) -> Result<(), String> {
        match *self {}
    }
    fn resize(&self, _: TerminalSize) -> Result<(), String> {
        match *self {}
    }
    fn request_shutdown(&self) {
        match *self {}
    }
    fn shutdown_until(&self, _: std::time::Instant) -> Result<(), String> {
        match *self {}
    }
}
impl<R> SelectedBinding<R> for Absent {
    fn workspace_root(&self) -> &std::path::Path {
        match *self {}
    }
    type TerminalFactory = Self;
    fn terminal_factory(
        &self,
        _: &R,
        _: &minipi_domain::workspace::WorkspaceTerminalId,
    ) -> Result<Self, String> {
        match *self {}
    }
    fn construct_selected(
        &self,
        _: &R,
        _: Option<&RestoredWorkspace>,
        _: crate::client::MaterialCallbacks,
        _: crate::client::CatalogSink,
        _: &mut Window,
        _: &mut gpui_kit::App,
    ) -> Result<SelectedFeatures, String> {
        match *self {}
    }
}
struct Resources {
    id: u64,
    identity: Arc<()>,
    receipts: Arc<Mutex<Vec<u64>>>,
    preferences: StartupPreferences,
    workspaces: StartupWorkspaces,
}
impl StartupView for Resources {
    fn preferences(&self) -> &StartupPreferences {
        &self.preferences
    }
    fn workspaces(&self) -> &StartupWorkspaces {
        &self.workspaces
    }
    fn restored_workspace(
        &self,
        _: &minipi_domain::workspace::WorkspaceId,
    ) -> Option<&RestoredWorkspace> {
        None
    }
}
impl crate::client::SessionRegistration for Resources {
    fn register_new_session(
        &mut self,
        _: &minipi_api::WorkspaceKey,
        _: &[minipi_domain::SessionId],
    ) -> Result<minipi_domain::SessionSummary, String> {
        Err("no acquired owner".into())
    }
}
impl crate::client::SessionDiscovery for Resources {
    fn begin_discovery(
        &self,
    ) -> Result<Option<Box<dyn crate::client::DiscoveryRequest<Self>>>, String> {
        Ok(None)
    }
}
impl RootStartupResources for Resources {
    type Binding = Absent;
    fn request_id(&self) -> u64 {
        self.id
    }
    fn retire(self, _: gpui_kit::BackgroundExecutor) {
        self.receipts.lock().unwrap().push(self.id);
    }
    fn selected_binding(&self) -> Option<(&minipi_domain::workspace::WorkspaceId, &Absent)> {
        None
    }
}
struct Held {
    ready: Arc<Mutex<Option<Resources>>>,
    waker: Arc<Mutex<Option<std::task::Waker>>>,
}
impl crate::ports::StartupPort for Held {
    type Resources = Resources;
    fn resolve(self, _: u64) -> Resources {
        unreachable!("controlled future")
    }
    fn into_future(
        self,
        _: u64,
    ) -> std::pin::Pin<Box<dyn std::future::Future<Output = Resources> + Send>> {
        Box::pin(std::future::poll_fn(move |cx| {
            if let Some(resources) = self.ready.lock().unwrap().take() {
                std::task::Poll::Ready(resources)
            } else {
                *self.waker.lock().unwrap() = Some(cx.waker().clone());
                std::task::Poll::Pending
            }
        }))
    }
}
struct Pane;
impl Render for Pane {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().child("startup")
    }
}

#[gpui_kit::test]
fn root_held_startup_replacement_mismatch_and_drop(cx: &mut TestAppContext) {
    cx.update(gpui_kit::init);
    let (app, cx) = cx.add_window_view(|window, cx| {
        let pane = cx.new(|_| Pane);
        let settings = cx.new(|_| SettingsView::new(|_, _, _| {}));
        let shell = cx.new(|cx| {
            ShellView::new(
                minipi_ui_shell::ShellSlots {
                    navigator: pane.clone().into(),
                    center: pane.into(),
                    workspace: None,
                },
                minipi_ui_shell::ShellLabels {
                    sessions: "Sessions".into(),
                    files: "Files".into(),
                    settings: "Settings".into(),
                    dismiss: "Dismiss".into(),
                    new_session: "New session".into(),
                    subagents: "Subagents".into(),
                },
                cx,
            )
        });
        AppView::<Resources>::new(
            shell,
            settings,
            || minipi_domain::settings::locale::SupportedLocale::EnUs,
            window,
            cx,
        )
    });
    let receipts = Arc::new(Mutex::new(Vec::new()));
    let scope = std::rc::Rc::new(());
    let sink = app.update(cx, |root, cx| {
        root.selected_scope = Some(scope.clone());
        root.set_closing(true, cx);
        let sink = AppView::<Resources>::catalog_sink(scope.clone(), cx);
        sink(
            crate::client::DiscoveredCatalog {
                owned: vec![],
                unowned: vec![],
            },
            cx,
        );
        sink
    });
    app.read_with(cx, |root, _| {
        assert_eq!(
            root.pending_catalog.len(),
            1,
            "synchronous callback survives root borrow and pending close"
        );
        assert!(std::rc::Rc::ptr_eq(
            root.selected_scope.as_ref().unwrap(),
            &scope
        ));
    });
    app.update(cx, |root, cx| root.set_closing(false, cx));
    app.read_with(cx, |root, _| assert!(root.pending_catalog.is_empty()));
    app.update(cx, |root, _| {
        root.selected_scope = Some(std::rc::Rc::new(()))
    });
    cx.update(|_, cx| {
        sink(
            crate::client::DiscoveredCatalog {
                owned: vec![],
                unowned: vec![],
            },
            cx,
        )
    });
    app.read_with(cx, |root, _| {
        assert!(root.pending_catalog.is_empty(), "stale payload discarded")
    });
    let identity = Arc::new(());
    let resource = |id| Resources {
        id,
        identity: identity.clone(),
        receipts: receipts.clone(),
        preferences: StartupPreferences {
            preferences: Preferences {
                appearance: Default::default(),
                theme_preset: Default::default(),
                locale_override: None,
            },
            fonts: Default::default(),
            syntax: Default::default(),
            diagnostic: None,
            metadata_changed: false,
        },
        workspaces: StartupWorkspaces {
            projects: vec![],
            workspaces: vec![],
            navigation: Navigation {
                project_order: vec![],
                workspace_order: vec![],
                active_workspace: None,
            },
        },
    };
    let begin = |id, app: &Entity<AppView<Resources>>, cx: &mut gpui_kit::VisualTestContext| {
        let ready = Arc::new(Mutex::new(None));
        let waker = Arc::new(Mutex::new(None));
        app.update_in(cx, |app, window, cx| {
            app.begin_startup(
                id,
                Held {
                    ready: ready.clone(),
                    waker: waker.clone(),
                },
                window,
                cx,
            )
        });
        cx.run_until_parked();
        (ready, waker)
    };
    type Release = (
        Arc<Mutex<Option<Resources>>>,
        Arc<Mutex<Option<std::task::Waker>>>,
    );
    let release = |(slot, waker): Release, value, cx: &mut gpui_kit::VisualTestContext| {
        *slot.lock().unwrap() = Some(value);
        if let Some(waker) = waker.lock().unwrap().take() {
            waker.wake();
        }
        cx.run_until_parked();
    };
    let first = begin(1, &app, cx);
    let second = begin(2, &app, cx);
    release(second, resource(2), cx);
    app.read_with(cx, |app, _| {
        assert!(Arc::ptr_eq(
            &app.startup
                .as_ref()
                .unwrap()
                .resources()
                .unwrap()
                .resources
                .as_ref()
                .unwrap()
                .identity,
            &identity
        ))
    });
    release(first, resource(1), cx);
    assert_eq!(*receipts.lock().unwrap(), vec![1]);
    let third = begin(3, &app, cx);
    assert_eq!(*receipts.lock().unwrap(), vec![1, 2]);
    release(third, resource(99), cx);
    assert_eq!(*receipts.lock().unwrap(), vec![1, 2, 99]);
    let fourth = begin(4, &app, cx);
    release(fourth, resource(4), cx);
    let pending = begin(5, &app, cx);
    assert_eq!(*receipts.lock().unwrap(), vec![1, 2, 99, 4]);
    cx.update(|window, _| window.remove_window());
    drop(app);
    release(pending, resource(5), cx);
    assert_eq!(*receipts.lock().unwrap(), vec![1, 2, 99, 4, 5]);
    let (accepted, visual) = cx.cx.add_window_view(|window, cx| {
        let pane = cx.new(|_| Pane);
        let settings = cx.new(|_| SettingsView::new(|_, _, _| {}));
        let shell = cx.new(|cx| {
            ShellView::new(
                minipi_ui_shell::ShellSlots {
                    navigator: pane.clone().into(),
                    center: pane.into(),
                    workspace: None,
                },
                minipi_ui_shell::ShellLabels {
                    sessions: "Sessions".into(),
                    files: "Files".into(),
                    settings: "Settings".into(),
                    dismiss: "Dismiss".into(),
                    new_session: "New session".into(),
                    subagents: "Subagents".into(),
                },
                cx,
            )
        });
        AppView::<Resources>::new(
            shell,
            settings,
            || minipi_domain::settings::locale::SupportedLocale::EnUs,
            window,
            cx,
        )
    });
    let held = begin(6, &accepted, visual);
    release(held, resource(6), visual);
    assert_eq!(*receipts.lock().unwrap(), vec![1, 2, 99, 4, 5]);
    let cancelled = begin(7, &accepted, visual);
    accepted.update(visual, |app, _| {
        app.startup = None;
    });
    release(cancelled, resource(7), visual);
    assert_eq!(*receipts.lock().unwrap(), vec![1, 2, 99, 4, 5, 6, 7]);
    let switching = begin(8, &accepted, visual);
    accepted.update(visual, |app, _| {
        app.switching = true;
    });
    release(switching, resource(8), visual);
    assert_eq!(*receipts.lock().unwrap(), vec![1, 2, 99, 4, 5, 6, 7, 8]);
    accepted.update(visual, |app, _| {
        app.switching = false;
    });
    let final_owner = begin(9, &accepted, visual);
    release(final_owner, resource(9), visual);
    visual.update(|window, _| window.remove_window());
    drop(accepted);
    visual.cx.update(|_| {});
    visual.run_until_parked();
    assert_eq!(*receipts.lock().unwrap(), vec![1, 2, 99, 4, 5, 6, 7, 8, 9]);
}
