//! Dock presentation and menu target for a native session.
use octarium_ui_surface::window::tab::Tab;

use super::{Context, DockTab, Identity, Mark, Menu, Presentation, SessionKey};

pub(super) struct SessionTab<'a>(pub(super) &'a SessionKey);

impl DockTab for SessionTab<'_> {
    fn project(self, cx: &Context<'_>) -> (Presentation, Menu) {
        let key = self.0;
        let model = cx.model;
        let row = model.sessions.iter().find(|row| &row.key == key);
        let identity = row.map(|row| Identity {
            key: key.clone(),
            request: model.request,
            service: model.service.clone(),
            incarnation: row.incarnation,
        });
        let cached = cx
            .saved_session_labels
            .filter(|(workspace, _)| workspace == &key.workspace)
            .and_then(|(_, labels)| labels.get(&key.session.0));
        let tab = octarium_ui_sessions::tab::SessionTab {
            facts: model.session_tab_facts(key, cached),
            state: row.map(|row| row.state.clone()),
            status: None,
            copy: cx.copy,
            commit_rename: None,
        };
        (
            Presentation {
                title: tab.title(),
                close_title: tab.close_title(),
                accessibility: tab.accessibility(),
                mark: Mark::Session(tab.agent()),
                dirty: false,
            },
            Menu::Session(identity),
        )
    }
}
