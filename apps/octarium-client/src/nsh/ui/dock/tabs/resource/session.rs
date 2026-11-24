//! Dock presentation and menu target for a native session.
use super::{
    Context, DockTab, Identity, Mark, Menu, MessageId, Presentation, SessionKey, UiValue,
    session_title, tr,
};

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
        let (close_title, agent) = model.session_tab_label(key, cached);
        let title = session_title(cx.copy, close_title);
        let status = row
            .map(|row| tr(cx.copy, octarium_ui_message::locale::runtime(&row.state)))
            .unwrap_or_default();
        let accessibility = cx.copy.with(|i18n| {
            i18n.borrow_mut().tr(
                MessageId::SessionsOpen,
                &[
                    ("title", UiValue::Text(title.clone())),
                    ("state", UiValue::Text(status)),
                ],
            )
        });
        (
            Presentation {
                title,
                close_title: close_title.to_owned(),
                accessibility,
                mark: Mark::Session(agent),
                dirty: false,
            },
            Menu::Session(identity),
        )
    }
}
