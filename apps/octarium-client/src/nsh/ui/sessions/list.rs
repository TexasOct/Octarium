//! Reactive retained sessions, keyed by their complete source rather than caption.

use nsh_base::button;
use nsh_core::prelude::*;
use octarium_api::{ServiceId, SessionKey};

use super::super::{
    shell::{
        layout::Layout,
        style::{self, ColorRole, ModernStyled, space, typography},
    },
    state::ViewState,
};
use crate::nsh::model::Model;

#[derive(Clone, PartialEq, Eq, Hash)]
struct Identity {
    key: SessionKey,
    request: u64,
    service: Option<ServiceId>,
    incarnation: Option<u64>,
}

impl Identity {
    fn present(&self, model: &Model) -> bool {
        model.connected
            && self
                .service
                .as_ref()
                .is_some_and(|service| service.backend == self.key.workspace.backend)
            && model.service == self.service
            && model.request == self.request
            && model.selected.as_ref() == Some(&self.key.workspace)
            && model
                .sessions
                .iter()
                .any(|row| row.key == self.key && row.incarnation == self.incarnation)
    }
}

#[derive(Clone, PartialEq)]
struct Row {
    identity: Identity,
    title: String,
    status: String,
}

pub(crate) fn list(state: ViewState, layout: Layout) -> impl IntoElement {
    let model = state.model;
    let selected = state.selected;
    let visible = layout.sessions_visible;
    let rows = computed(move || {
        model.with(|model| {
            model
                .sessions
                .iter()
                .filter(|row| model.selected.as_ref() == Some(&row.key.workspace))
                .map(|row| Row {
                    identity: Identity {
                        key: row.key.clone(),
                        request: model.request,
                        service: model.service.clone(),
                        incarnation: row.incarnation,
                    },
                    title: row.title.clone(),
                    status: row.state.clone(),
                })
                .collect::<Vec<_>>()
        })
    });
    view()
        .flex_col()
        .flex_1()
        .min_w(px(0.0))
        .min_h(px(0.0))
        .h_full()
        .gap(px(space::XS))
        .modern_pane()
        .style_when(move || !visible.get(), |s| s.hidden())
        .child(
            view()
                .flex_row()
                .items_center()
                .min_h(rems(2.4))
                .px(rems(1.05))
                .child(text("Sessions").modern_secondary()),
        )
        .child(
            scroll()
                .flex_1()
                .min_h(px(0.0))
                .min_w(px(0.0))
                .px(rems(0.55))
                .child(each(
                    move || rows.get(),
                    |row| row.identity.clone(),
                    move |row, _| {
                        // This callback never borrows a replacement row's authority.
                        let captured = row.get_untracked().identity;
                        let select = state.clone();
                        let guarded = state.clone();
                        let enabled_identity = captured.clone();
                        button()
                            .w_full()
                            .min_w(px(0.0))
                            .min_h(rems(2.3))
                            .px(rems(0.65))
                            .py(rems(0.45))
                            .rounded(rems(0.4))
                            .text_color(style::color(ColorRole::Muted))
                            .hover(|s| s.bg(style::color(ColorRole::Hover)))
                            .active(|s| s.bg(style::color(ColorRole::Raised)))
                            .focus(|s| {
                                s.border(px(1.0))
                                    .border_color(style::color(ColorRole::Focus))
                            })
                            .selected(move || {
                                selected.get().as_ref() == Some(&row.get().identity.key)
                            })
                            .selected_style(|s| {
                                s.bg(style::color(ColorRole::Raised))
                                    .text_color(style::color(ColorRole::Text))
                            })
                            .disabled(move || {
                                guarded.connection.is_none()
                                    || guarded.composing.get()
                                    || guarded.file_composing.get()
                                    || !model.with(|model| enabled_identity.present(model))
                            })
                            .accessibility_label(move || {
                                let row = row.get();
                                Some(format!("Open session {} · {}", row.title, row.status).into())
                            })
                            .on_press(move || {
                                if select.connection.is_none()
                                    || select.composing.get()
                                    || select.file_composing.get()
                                    || !model.with(|model| captured.present(model))
                                {
                                    return;
                                }
                                // The guard and original selection run synchronously on
                                // the UI owner; no later request is read between turns.
                                select.select_session(captured.key.clone());
                            })
                            .child(
                                view()
                                    .flex_row()
                                    .items_center()
                                    .w_full()
                                    .gap(px(space::SM))
                                    .child(
                                        text(move || row.get().title)
                                            .modern_type(typography::UI)
                                            .flex_1()
                                            .min_w(px(0.0)),
                                    )
                                    .child(text(move || row.get().status).modern_secondary()),
                            )
                    },
                )),
        )
        .child(
            text(move || {
                if rows.get().is_empty() {
                    "No retained sessions in this workspace".to_owned()
                } else {
                    String::new()
                }
            })
            .modern_secondary()
            .px(rems(1.05))
            .py(px(space::XS)),
        )
}
