use crate::ui::app::AppView;
use crate::ui::sessions;

use crate::domain::{SessionId, SessionSummary};

use gpui_kit::{App, Context, Entity, Window};

impl AppView {
    pub(in crate::ui) fn remove_session_catalog(
        &mut self,
        id: &SessionId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let was_selected = self.session_ui.catalog.selected.as_ref() == Some(id);
        // Empty creations have no file for discovery to recover.
        let retain_creation = self
            .summary_for(id, cx)
            .is_some_and(|s| s.session_file.is_none());
        if !retain_creation {
            self.session_ui.catalog.sessions.remove(id);
            self.session_ui
                .catalog
                .active_order
                .retain(|candidate| candidate != id);
        }
        self.session_ui.catalog.archived.remove(id);
        self.session_ui.bound_panels.remove(id);
        if was_selected {
            self.session_ui.catalog.selected = None;
            if let Some(next) = self
                .session_ui
                .catalog
                .active_order
                .iter()
                .find(|next| {
                    *next != id
                        && self.session_ui.sessions.as_ref().is_none_or(|controller| {
                            let controller = controller.borrow();
                            controller.is_open(next)
                                || self
                                    .session_ui
                                    .catalog
                                    .sessions
                                    .get(next)
                                    .is_some_and(|s| s.session_file.is_some())
                        })
                })
                .cloned()
            {
                self.select_session(next, window, cx);
            }
        }
    }

    pub(in crate::ui) fn summary_for(&self, id: &SessionId, cx: &App) -> Option<SessionSummary> {
        self.session_ui
            .sessions
            .as_ref()
            .and_then(|controller| controller.borrow().resource(id).cloned())
            .map(|resource| resource.read_with(cx, |resource, _| resource.summary().clone()))
            .or_else(|| self.session_ui.catalog.sessions.get(id).cloned())
    }

    pub(in crate::ui) fn session_resource(
        &self,
        id: &SessionId,
    ) -> Option<Entity<sessions::resource::SessionResource>> {
        self.session_ui
            .sessions
            .as_ref()?
            .borrow()
            .resource(id)
            .cloned()
    }
}

/// Retained session ui state owned by this UI feature.
pub(in crate::ui) struct SessionUiState {
    /// The discovery index. For an open session the owning resource is
    /// authoritative for name, file, runtime state, and unread badge; this map
    /// only carries sessions that have no retained resource (see
    /// [`AppView::summary_for`]).
    pub(in crate::ui) catalog: crate::domain::SessionCatalog,
    /// Discovered project history is not workspace membership until the user
    /// explicitly imports it. A foreign owner never enters this list.
    pub(in crate::ui) unowned_sessions: Vec<crate::domain::SessionSummary>,
    /// One controller per selected workspace, created only after startup
    /// resolves a `session_root`. `None` while no workspace is selected, so no
    /// runtime can be started from the process current directory.
    pub(in crate::ui) sessions: Option<
        std::rc::Rc<
            std::cell::RefCell<
                crate::ui::sessions::controller::SessionController<
                    crate::pi::runtime::RuntimeSupervisor,
                >,
            >,
        >,
    >,
    /// A sink is installed only for a newly created retained panel.
    pub(in crate::ui) bound_panels: std::collections::HashSet<crate::domain::SessionId>,
    pub(in crate::ui) rename_input: gpui_kit::Entity<gpui_kit::component::input::InputState>,
}
