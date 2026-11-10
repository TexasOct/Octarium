//! Files surface: the workspace file tree as the backend projects it.
//!
//! The current Modern pane consumes the original shared tree projection reactively.
//! Local state is limited to immediate admission feedback. File activation opens
//! the workspace editor, never a session composer.

use std::rc::Rc;

use nsh_core::prelude::*;
use octarium_ui_files::navigator::projection::{TreeProjectionItem, TreeProjectionKind};

use super::super::{
    shell::{
        layout::Layout,
        style::{self, ColorRole, ModernStyled, dimension, space, typography},
    },
    state::{Page, ViewState},
};
use crate::nsh::{
    controller::files::{FilesAction, FilesIntent, FilesScope},
    model::Model,
};

/// One workspace file tree. The browser belongs to the connection; this surface
/// only reads its latest projection and submits exact intents.
pub(crate) fn files_panel(state: ViewState, layout: Layout) -> impl IntoElement {
    let model = state.model;
    let connection = state.connection.clone();
    let submit = Rc::new(move |intent| {
        connection
            .as_ref()
            .ok_or_else(|| "Files connection unavailable".to_owned())?
            .files(intent)
    });
    let opening = state.clone();
    let open: Open = Rc::new(move |scope, file| {
        if opening.composing.get_untracked() || opening.file_composing.get_untracked() {
            return Err("Finish composing before opening a file".into());
        }
        let editor = opening
            .connection
            .as_ref()
            .and_then(|connection| connection.editor(&scope.workspace))
            .ok_or_else(|| "Workspace editor unavailable".to_owned())?;
        editor.open(scope, file)?;
        opening.file_browser_open.set(false);
        opening.page.set(Page::Editor);
        Ok(())
    });
    let files_visible = layout.files_visible;
    let desktop = layout.desktop;
    let width = layout.navigation_width;
    view()
        .flex_col()
        .flex_none()
        .w(move || {
            px(if desktop.get() {
                dimension::AUXILIARY_MIN
            } else {
                width.get()
            })
        })
        .h_full()
        .gap(px(space::XS))
        .p(px(space::SM))
        .modern_pane()
        .style_when(move || !files_visible.get(), |s| s.hidden())
        .child(
            view()
                .flex_row()
                .items_center()
                .min_h(px(dimension::PANE_HEADER))
                .px(px(space::SM))
                .child(text("Files").modern_secondary()),
        )
        .child(contents(model, submit, open))
}

type Submit = Rc<dyn Fn(FilesIntent) -> Result<(), String>>;
type Open =
    Rc<dyn Fn(FilesScope, octarium_domain::workspace::WorkspaceFileId) -> Result<(), String>>;

fn contents(model: Signal<Model>, submit: Submit, open: Open) -> impl IntoElement {
    let refused: Signal<Option<(FilesScope, String)>> = signal(None);
    view()
        .flex_col()
        .flex_1()
        .min_h(px(0.0))
        .child(
            text(move || {
                model.with(|model| {
                    refused
                        .get()
                        .filter(|(scope, _)| model.files.scope.as_ref() == Some(scope))
                        .map(|(_, error)| error)
                        .or_else(|| model.files.error.clone())
                        .unwrap_or_default()
                })
            })
            .modern_secondary(),
        )
        .child(
            text(move || {
                model.with(|model| {
                    if model.files.scope.is_none() {
                        "Select a workspace to browse files".into()
                    } else if let Some(path) = &model.files.loading {
                        format!("Reading directory {}…", path.as_relative_path().display())
                    } else {
                        "Open a file to edit · manual refresh".into()
                    }
                })
            })
            .modern_secondary(),
        )
        .child(scroll().flex_1().min_h(px(0.0)).min_w(px(0.0)).child(each(
            move || model.with(projection_rows),
            |(scope, item)| (scope.clone(), item.key.clone()),
            move |row, _| {
                let submit = submit.clone();
                let open = open.clone();
                dynamic(move || {
                    let (scope, item) = row.get();
                    tree_row(&item, model, &scope, &submit, &open, refused)
                })
            },
        )))
}

fn projection_rows(model: &Model) -> Vec<(FilesScope, TreeProjectionItem)> {
    let Some(scope) = model.files.scope.as_ref().filter(|scope| {
        model.request == scope.request && model.selected.as_ref() == Some(&scope.workspace)
    }) else {
        return Vec::new();
    };
    fn append(
        out: &mut Vec<(FilesScope, TreeProjectionItem)>,
        scope: &FilesScope,
        item: &TreeProjectionItem,
    ) {
        out.push((
            scope.clone(),
            TreeProjectionItem {
                children: Vec::new(),
                ..item.clone()
            },
        ));
        if item.expanded {
            for child in &item.children {
                append(out, scope, child);
            }
        }
    }
    let mut rows = Vec::new();
    if let Some(tree) = &model.files.tree {
        append(&mut rows, scope, tree);
    }
    rows
}

fn tree_row(
    item: &TreeProjectionItem,
    model: Signal<Model>,
    scope: &FilesScope,
    submit: &Submit,
    open: &Open,
    refused: Signal<Option<(FilesScope, String)>>,
) -> AnyElement {
    let (label, role) = match &item.kind {
        TreeProjectionKind::Directory => (format!("{}/", item.name), ColorRole::Text),
        TreeProjectionKind::File => (item.name.clone(), ColorRole::Body),
        TreeProjectionKind::Loading => ("loading…".to_owned(), ColorRole::Muted),
        TreeProjectionKind::Error { .. } => ("Unreadable".to_owned(), ColorRole::Danger),
        TreeProjectionKind::UnsupportedFilename { count } => {
            (format!("{count} unsupported"), ColorRole::Muted)
        }
        TreeProjectionKind::Sentinel => (item.name.clone(), ColorRole::Quiet),
    };
    let key = item.key.clone();
    let directory = matches!(item.kind, TreeProjectionKind::Directory);
    let action = if item.expanded {
        FilesAction::Collapse
    } else {
        FilesAction::Expand
    };
    let path = item.path.as_relative_path().display().to_string();
    let dispatch = {
        let submit = submit.clone();
        let scope = scope.clone();
        move |action| {
            if !model.with_untracked(|model| {
                model.request == scope.request
                    && model.selected.as_ref() == Some(&scope.workspace)
                    && model.files.scope.as_ref() == Some(&scope)
            }) {
                return;
            }
            let result = submit(FilesIntent {
                scope: scope.clone(),
                key: key.clone(),
                action,
            });
            refused.set(result.err().map(|error| (scope.clone(), error)));
        }
    };
    let dispatch = Rc::new(dispatch);
    let mut row = style::row()
        .text_color(style::color(role))
        .modern_type(typography::UI);
    if directory {
        let toggle = dispatch.clone();
        row = row
            .child(
                style::action()
                    .label(format!("Toggle directory {path}"))
                    .on_press(move || toggle(action.clone()))
                    .child(text(label)),
            )
            .child(
                style::action()
                    .label(format!("Refresh directory {path}"))
                    .disabled(!item.expanded)
                    .on_press(move || dispatch(FilesAction::Refresh))
                    .child(text("Refresh")),
            );
    } else if matches!(item.kind, TreeProjectionKind::File) {
        let open = open.clone();
        let scope = scope.clone();
        let file_path = item.path.as_relative_path().to_path_buf();
        row = row.child(
            style::action()
                .label(format!("Open file {path}"))
                .on_press(move || {
                    if !model.with_untracked(|model| {
                        model.request == scope.request
                            && model.selected.as_ref() == Some(&scope.workspace)
                            && model.files.scope.as_ref() == Some(&scope)
                    }) {
                        return;
                    }
                    let result =
                        octarium_domain::workspace::WorkspaceFileId::new(file_path.clone())
                            .map_err(|error| error.to_string())
                            .and_then(|file| open(scope.clone(), file));
                    refused.set(result.err().map(|error| (scope.clone(), error)));
                })
                .child(text(label)),
        );
    } else {
        row = row.child(text(label));
    }
    row.into_element()
}

#[cfg(test)]
mod tests;
