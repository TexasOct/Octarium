//! Permanently parented document bodies; pane changes move rectangles, not inputs.
use std::{cell::RefCell, rc::Rc};

use nsh_core::prelude::*;
use octarium_ui_files::view::editor::{DocumentKey, RetainedEditors, document_hosts};
use octarium_ui_syntax::service::SyntaxService;
use octarium_ui_theme::design::dimension;

use crate::nsh::{
    ui::dock::{
        pane::PaneItem,
        placement::ResourceIdentity,
        tree::{LeafId, Projection},
    },
    window::ViewState,
};

fn owner(state: &ViewState, key: &DocumentKey) -> Option<LeafId> {
    state.placements.with(|placements| {
        placements.resources.iter().find_map(|(resource, leaf)| {
            (resource.workspace == key.workspace
                && matches!(&resource.identity, ResourceIdentity::File { file, incarnation }
                    if file == &key.file && incarnation == &key.incarnation))
            .then_some(*leaf)
        })
    })
}

fn selected(state: &ViewState, key: &DocumentKey) -> Option<LeafId> {
    let leaf = owner(state, key)?;
    if state
        .model
        .with(|model| model.selected.as_ref() != Some(&key.workspace))
        || state.for_leaf(leaf.0).session_surface.get()
    {
        return None;
    }
    state.placements.with(|placements| {
        placements
            .destinations
            .get(&(key.workspace.clone(), leaf))
            .filter(|destination| {
                destination.selected.as_ref() == Some(&PaneItem::File(key.file.clone()))
            })
            .map(|_| leaf)
    })
}

/// Mounting a retained buffer is not authority to edit it. Recheck the actor's
/// accepted activation and exact live scope, including on every native callback.
fn admitted(
    state: &ViewState,
    key: &DocumentKey,
    owner: &octarium_ui_files::editor::Editor,
) -> bool {
    if selected(state, key).is_none() {
        return false;
    }
    let model = state.model.get();
    let Some(scope) = model.files.scope.as_ref() else {
        return false;
    };
    if scope.workspace != key.workspace || scope.request != model.request {
        return false;
    }
    let Some(editor) = state
        .connection
        .as_ref()
        .and_then(|connection| connection.editor(&key.workspace))
    else {
        return false;
    };
    let view = editor.view();
    &editor == owner
        && view.scope.as_ref() == Some(scope)
        && view.active.as_ref() == Some(&key.file)
        && view.documents.iter().any(|document| {
            document.workspace == key.workspace
                && document.file == key.file
                && document.incarnation == key.incarnation
        })
}

pub(crate) fn retained(
    state: ViewState,
    projection: Memo<Projection>,
    family: Memo<String>,
    copy: ReadSignal<Rc<RefCell<octarium_i18n::I18n>>>,
    syntax: Option<SyntaxService>,
) -> impl IntoElement {
    let connection = state.connection.clone();
    let editors: RetainedEditors = Rc::new(move || connection.as_ref()?.retained_editors());
    let permission = state.clone();
    let mounting = state.clone();
    document_hosts(
        editors,
        syntax,
        state.file_composing,
        copy,
        Rc::new(move |key, editor| admitted(&permission, key, editor)),
        state.file_line_jump,
        move |host| {
            let focus_key = host.key.clone();
            let restoring = mounting.clone();
            let restore_key = host.key.clone();
            let restore_editor = host.editor.clone();
            let restore = host.restore_focus.clone();
            mounting.register_content_focus(
                focus_key.workspace.clone(),
                crate::nsh::ui::dock::pane::PaneItem::File(focus_key.file.clone()),
                octarium_store::workspaces::layout::FocusTarget::Editor,
                Rc::new(move || {
                    if admitted(&restoring, &restore_key, &restore_editor) {
                        restore();
                    }
                }),
            );
            let focused = host.focused;
            let observing = mounting.clone();
            effect(move || {
                if focused.get() {
                    observing.observe_content_focus(
                        &focus_key.workspace,
                        &crate::nsh::ui::dock::pane::PaneItem::File(focus_key.file.clone()),
                        octarium_store::workspaces::layout::FocusTarget::Editor,
                    );
                }
            });
            let key = host.key.clone();
            let positioning = mounting.clone();
            let rect = computed(move || {
                let leaf = owner(&positioning, &key)?;
                projection.with(|projection| {
                    projection
                        .leaves
                        .iter()
                        .find(|(known, _)| *known == leaf)
                        .map(|(_, rect)| *rect)
                })
            });
            let key = host.key.clone();
            let presenting = mounting.clone();
            let composing = host.composing;
            let visible = computed(move || {
                rect.get().is_some() && (composing.get() || selected(&presenting, &key).is_some())
            });
            let key = host.key;
            let focus = element_ref();
            let selecting = mounting.clone();
            let editor = host.editor;
            focus.on_focus_in(move || {
                if !selecting
                    .connection
                    .as_ref()
                    .and_then(|connection| connection.editor(&key.workspace))
                    .is_some_and(|current| current == editor)
                {
                    return;
                }
                let Some(leaf) = selected(&selecting, &key) else {
                    return;
                };
                let state = selecting.for_leaf(leaf.0);
                if admitted(&state, &key, &editor) {
                    state.activate();
                } else {
                    state.select_file(key.file.clone());
                }
            });
            view()
                .element_ref(&focus)
                .absolute()
                .z_index(1)
                .flex_col()
                .min_w(px(0.0))
                .min_h(px(0.0))
                .overflow_hidden()
                .left(move || px(rect.get().unwrap_or_default().x))
                .top(move || px(rect.get().unwrap_or_default().y + dimension::PANE_HEADER))
                .w(move || px(rect.get().unwrap_or_default().width))
                .h(move || {
                    px((rect.get().unwrap_or_default().height - dimension::PANE_HEADER).max(0.0))
                })
                .font_family(move || family.get())
                .style_when(move || !visible.get(), |style| style.hidden())
                .child(host.body)
                .into_element()
        },
    )
}
