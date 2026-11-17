//! Files surface: the workspace file tree as the backend projects it.
//!
//! The current Modern pane consumes the original shared tree projection reactively.
//! Local state is limited to immediate admission feedback. File activation opens
//! the workspace editor, never a session composer.

mod icons;

use std::rc::Rc;

pub use icons::file_source;
use nsh_core::prelude::*;
use octarium_i18n::message::{MessageId, UiText, UiValue};
use octarium_ui_theme::style::{self, ColorRole, ModernStyled, space};

use super::FilesModel;
use crate::{
    browser::{FilesAction, FilesIntent, FilesScope},
    navigator::projection::{TreeProjectionItem, TreeProjectionKind},
};

/// One workspace file tree. The browser belongs to the connection; this surface
/// only reads its latest projection and submits exact intents. `submit` admits a
/// tree intent into the browser; `open` hands a file to the workspace editor and
/// navigates there, both owned by the App. The body fills the App's inspector
/// card, which owns the pane's geometry, surface and segment heading.
pub fn files_panel<M: FilesModel>(
    model: Signal<M>,
    submit: Submit,
    open: Open,
    visible: Memo<bool>,
    copy: ReadSignal<std::rc::Rc<std::cell::RefCell<octarium_i18n::I18n>>>,
) -> impl IntoElement {
    view()
        .flex_col()
        .flex_1()
        .min_w(px(0.0))
        .min_h(px(0.0))
        .gap(px(space::XS))
        .px(px(style::dimension::FILE_TREE_INSET_X))
        .pb(px(space::SM))
        .style_when(move || !visible.get(), |s| s.hidden())
        .child(contents(model, submit, open, copy))
}

pub type Submit = Rc<dyn Fn(FilesIntent) -> Result<(), UiText>>;
pub type Open =
    Rc<dyn Fn(FilesScope, octarium_domain::workspace::WorkspaceFileId) -> Result<(), UiText>>;

fn contents<M: FilesModel>(
    model: Signal<M>,
    submit: Submit,
    open: Open,
    copy: ReadSignal<std::rc::Rc<std::cell::RefCell<octarium_i18n::I18n>>>,
) -> impl IntoElement {
    let feedback = stored(use_context::<super::FilesFeedback>());
    let refused = move |result: Result<(), UiText>| {
        if let Err(error) = result {
            feedback.with(|feedback| {
                if let Some(feedback) = feedback {
                    (feedback.0)(error, octarium_ui_theme::design::FeedbackLevel::Warning);
                }
            });
        }
    };
    let refresh_submit = submit.clone();
    // Composition and selection admission stay live below. Only immutable tree
    // content crosses this equality boundary, so an unrelated model publication
    // cannot flatten rows or clone the refresh menu's descendants again.
    let tree = tree_source(model);
    view()
        .flex_col()
        .flex_1()
        .min_h(px(0.0))
        .child(view().flex_row().justify_end().child(refresh_menu(
            model,
            tree,
            refresh_submit,
            refused,
            copy,
        )))
        .child(
            text(move || {
                model.with(|model| {
                    if model.selected().is_none() {
                        copy.with(|i18n| {
                            i18n.borrow_mut()
                                .tr(MessageId::ShellSelectWorkspacePrompt, &[])
                        })
                    } else if !model.connected() {
                        copy.with(|i18n| i18n.borrow_mut().tr(MessageId::ShellNotConnected, &[]))
                    } else if model.files().scope.is_none() {
                        copy.with(|i18n| i18n.borrow_mut().tr(MessageId::FileBrowserNotReady, &[]))
                    } else if let Some(path) = &model.files().loading {
                        format!(
                            "{} {}",
                            copy.with(|i18n| i18n
                                .borrow_mut()
                                .tr(octarium_i18n::message::MessageId::FileLoadingFolder, &[])),
                            path.as_relative_path().display()
                        )
                    } else {
                        String::new()
                    }
                })
            })
            .style_when(
                move || {
                    model.with(|model| {
                        model.selected().is_some()
                            && model.connected()
                            && model.files().scope.is_some()
                            && model.files().loading.is_none()
                    })
                },
                |style| style.hidden(),
            )
            .modern_secondary(),
        )
        .child(
            octarium_ui_theme::style::quiet_scroll()
                .flex_1()
                .min_h(px(0.0))
                .min_w(px(0.0))
                .child(each(
                    move || {
                        tree.with(|tree| {
                            tree.as_ref()
                                .map(|(scope, root)| project_tree(scope, root))
                                .unwrap_or_default()
                        })
                    },
                    |(scope, item, _, _)| (scope.clone(), item.key.clone()),
                    move |row, _| {
                        view().child(tree_row(
                            row,
                            model,
                            submit.clone(),
                            open.clone(),
                            refused,
                            copy,
                        ))
                    },
                )),
        )
}

type TreeSource = (FilesScope, Rc<TreeProjectionItem>);

fn tree_source<M: FilesModel>(model: Signal<M>) -> Memo<Option<TreeSource>> {
    let previous = std::cell::RefCell::new(None::<TreeSource>);
    computed(move || {
        model.with(|model| {
            let files = model.files();
            let source = files
                .scope
                .as_ref()
                .filter(|scope| {
                    model.request() == scope.request && model.selected() == Some(&scope.workspace)
                })
                .zip(files.tree.as_ref());
            let mut previous = previous.borrow_mut();
            match source {
                Some((scope, tree)) => {
                    // Compare borrowed content before taking an owned snapshot.
                    // FilesView owns its tree, so no pointer/revision heuristic
                    // may stand in for the exact source and content equality.
                    if !previous.as_ref().is_some_and(|(old_scope, old_tree)| {
                        old_scope == scope && old_tree.as_ref() == tree
                    }) {
                        *previous = Some((scope.clone(), Rc::new(tree.clone())));
                    }
                }
                None => *previous = None,
            }
            previous.clone()
        })
    })
}

#[cfg(test)]
thread_local! { static ROW_PROJECTIONS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) }; }

#[cfg(test)]
fn projection_rows<M: FilesModel>(model: &M) -> Vec<TreeRow> {
    let Some(scope) = model.files().scope.as_ref().filter(|scope| {
        model.request() == scope.request && model.selected() == Some(&scope.workspace)
    }) else {
        return Vec::new();
    };
    model
        .files()
        .tree
        .as_ref()
        .map(|root| project_tree(scope, root))
        .unwrap_or_default()
}

fn shallow_item(item: &TreeProjectionItem) -> TreeProjectionItem {
    TreeProjectionItem {
        key: item.key.clone(),
        path: item.path.clone(),
        name: item.name.clone(),
        kind: item.kind.clone(),
        is_symlink: item.is_symlink,
        expanded: item.expanded,
        children: Vec::new(),
    }
}

fn project_tree(scope: &FilesScope, root: &TreeProjectionItem) -> Vec<TreeRow> {
    #[cfg(test)]
    ROW_PROJECTIONS.set(ROW_PROJECTIONS.get() + 1);
    fn append(
        out: &mut Vec<(FilesScope, TreeProjectionItem, usize, bool)>,
        scope: &FilesScope,
        item: &TreeProjectionItem,
        depth: usize,
    ) {
        out.push((scope.clone(), shallow_item(item), depth, false));
        if item.expanded {
            for child in &item.children {
                append(out, scope, child, depth + 1);
            }
        }
    }
    let mut rows = Vec::new();
    // The root is an observation/refresh identity, not a visible row.
    for child in &root.children {
        append(&mut rows, scope, child, 0);
    }
    rows
}

type TreeRow = (FilesScope, TreeProjectionItem, usize, bool);

fn row_copy(item: &TreeProjectionItem) -> (UiText, ColorRole) {
    match &item.kind {
        TreeProjectionKind::Directory => (
            UiText::verbatim(if item.path == crate::FilesTreePath::Root {
                // Presentation only: the absolute backend label never becomes
                // a relative path or replaces the root's exact intent key.
                std::path::Path::new(&item.name)
                    .file_name()
                    .and_then(|name| name.to_str())
                    .filter(|name| !name.is_empty())
                    .unwrap_or(&item.name)
                    .to_owned()
            } else {
                item.name.clone()
            }),
            ColorRole::Body,
        ),
        TreeProjectionKind::File => (UiText::verbatim(item.name.clone()), ColorRole::Body),
        TreeProjectionKind::Loading => (
            UiText::message(MessageId::FileLoadingFolder),
            ColorRole::Muted,
        ),
        TreeProjectionKind::Error { error } => (
            match error {
                crate::WorkspaceError::Denied => UiText::message(MessageId::FileAccessDenied),
                crate::WorkspaceError::Missing => UiText::message(MessageId::FileFolderNotFound),
                crate::WorkspaceError::Unreadable(reason) => {
                    UiText::message(MessageId::FileFolderUnreadable)
                        .with_arg("reason", UiValue::Text(reason.clone()))
                }
            },
            ColorRole::Danger,
        ),
        TreeProjectionKind::UnsupportedFilename { count } => (
            UiText::message(MessageId::FileUnsupportedFilenames)
                .with_arg("count", UiValue::Unsigned(*count as u64)),
            ColorRole::Muted,
        ),
        TreeProjectionKind::Sentinel => (
            UiText::message(MessageId::FileFolderNotLoaded),
            ColorRole::Quiet,
        ),
    }
}

fn tree_row<M: FilesModel>(
    row: ReadSignal<TreeRow>,
    model: Signal<M>,
    submit: Submit,
    open: Open,
    refused: impl Fn(Result<(), UiText>) + Copy + 'static,
    copy: ReadSignal<std::rc::Rc<std::cell::RefCell<octarium_i18n::I18n>>>,
) -> impl IntoElement {
    // Only content/state props react. A same-identity row never remounts its command.
    let (scope, item, _, _) = row.get_untracked();
    let key = item.key;
    let directory = computed(move || matches!(row.get().1.kind, TreeProjectionKind::Directory));
    let file = computed(move || matches!(row.get().1.kind, TreeProjectionKind::File));
    let selected = computed(move || {
        file.get()
            && model.with(|model| {
                model
                    .active_file()
                    .is_some_and(|active| active.as_path() == row.get().1.path.as_relative_path())
            })
    });
    let available = {
        let scope = scope.clone();
        computed(move || {
            model.with(|model| {
                model.request() == scope.request
                    && model.selected() == Some(&scope.workspace)
                    && model.files().scope.as_ref() == Some(&scope)
                    && !model.files_composing()
            })
        })
    };
    let dispatch = {
        let submit = submit.clone();
        let scope = scope.clone();
        move |action| {
            if !available.get_untracked() {
                return;
            }
            let result = submit(FilesIntent {
                scope: scope.clone(),
                key: key.clone(),
                action,
            });
            refused(result);
        }
    };
    let toggle = dispatch;
    let target_label = move |id| {
        copy.with(|i18n| {
            i18n.borrow_mut().render(&UiText::message(id).with_arg(
                "path",
                UiValue::Text(row.get().1.path.as_relative_path().display().to_string()),
            ))
        })
    };
    view()
        .flex_row()
        .items_center()
        .min_w(px(0.0))
        .h(px(style::dimension::FILE_TREE_ROW_HEIGHT))
        .child(dynamic(move || style::files_tree_guides(row.get().2)))
        .child(
            style::files_tree_row()
                .flex_1()
                .text_color(move || {
                    style::color(if selected.get() {
                        ColorRole::Text
                    } else {
                        row_copy(&row.get().1).1
                    })
                })
                .bg(move || {
                    if selected.get() {
                        style::color(ColorRole::Inset).into()
                    } else {
                        AdaptiveColor::TRANSPARENT
                    }
                })
                .selected(|style| style.bg(style::color(ColorRole::Inset)))
                .hover(move |style| {
                    style.bg(move || {
                        style::color(if selected.get() {
                            ColorRole::Inset
                        } else {
                            ColorRole::Hover
                        })
                    })
                })
                .role(move || {
                    if directory.get() || file.get() {
                        AccessibilityRole::Button
                    } else {
                        AccessibilityRole::Text
                    }
                })
                .focusable(move || directory.get() || file.get())
                .accessibility_state(move || nsh_core::AccessibilityState {
                    selected: selected.get(),
                    expanded: directory.get().then(|| row.get().1.expanded),
                    ..nsh_core::AccessibilityState::default()
                })
                .disabled(move || !available.get() || !(directory.get() || file.get()))
                .label(move || {
                    if directory.get() {
                        target_label(MessageId::FileToggleDirectory)
                    } else if file.get() {
                        target_label(MessageId::FileOpenPath)
                    } else {
                        copy.with(|i18n| i18n.borrow_mut().render(&row_copy(&row.get().1).0))
                    }
                })
                .on_press(move || {
                    if !available.get_untracked() {
                        return;
                    }
                    let item = row.get_untracked().1;
                    if matches!(item.kind, TreeProjectionKind::Directory) {
                        toggle(if item.expanded {
                            FilesAction::Collapse
                        } else {
                            FilesAction::Expand
                        });
                    } else if matches!(item.kind, TreeProjectionKind::File) {
                        let result = octarium_domain::workspace::WorkspaceFileId::new(
                            item.path.as_relative_path(),
                        )
                        .map_err(|error| UiText::verbatim(error.to_string()))
                        .and_then(|file| open(scope.clone(), file));
                        refused(result);
                    }
                })
                .child(
                    nsh_core::element::svg(move || {
                        let item = row.get().1;
                        icons::source(&item.kind, &item.name, item.expanded, item.is_symlink)
                    })
                    .size(px(style::dimension::FILE_TREE_ICON))
                    .text_color(style::color(ColorRole::Muted))
                    .flex_none(),
                )
                .child(
                    text(move || {
                        copy.with(|i18n| i18n.borrow_mut().render(&row_copy(&row.get().1).0))
                    })
                    .flex_1()
                    .min_w(px(0.0))
                    .truncate(),
                ),
        )
}

/// One persistent, keyboard-operable menu at the root, not an action column
/// on every row. A menu entry captures exact identity, then revalidates it on
/// admission: closing/collapsing/replacing a scope cannot retarget a stale menu.
fn refresh_menu<M: FilesModel>(
    model: Signal<M>,
    tree: Memo<Option<TreeSource>>,
    submit: Submit,
    refused: impl Fn(Result<(), UiText>) + Copy + 'static,
    copy: ReadSignal<std::rc::Rc<std::cell::RefCell<octarium_i18n::I18n>>>,
) -> impl IntoElement {
    octarium_ui_theme::occlusion::menu()
        .popup_style(|style| {
            style
                .modern_overlay_card()
                .p(px(space::XS))
                .max_w(px(style::dimension::COMPOSER_POPUP_MAX))
        })
        .trigger(
            style::action()
                .focusable(true)
                .role(AccessibilityRole::Button)
                .size(px(style::dimension::FILE_TREE_ROW_HEIGHT))
                .p(px(0.0))
                .bg(AdaptiveColor::TRANSPARENT)
                .text_color(style::color(ColorRole::Muted))
                .label(move || {
                    copy.with(|i18n| i18n.borrow_mut().tr(MessageId::FileRefreshMenu, &[]))
                })
                .disabled(move || model.with(|model| model.files_composing()))
                .child(style::icon("ellipsis")),
        )
        .child(each(
            move || {
                tree.with(|tree| {
                    tree.as_ref()
                        .map(|(scope, root)| (scope.clone(), shallow_item(root), 0, false))
                        .into_iter()
                        .collect::<Vec<_>>()
                })
            },
            |(scope, item, _, _)| (scope.clone(), item.key.clone()),
            move |row, _| {
                let (scope, item, _, _) = row.get_untracked();
                let key = item.key;
                let submit = submit.clone();
                let label = move || {
                    let item = row.get().1;
                    let path = if item.path == crate::FilesTreePath::Root {
                        match row_copy(&item).0 {
                            UiText::Verbatim(value) => value,
                            _ => item.name,
                        }
                    } else {
                        item.path.as_relative_path().display().to_string()
                    };
                    copy.with(|i18n| {
                        i18n.borrow_mut().render(
                            &UiText::message(MessageId::FileRefreshDirectory)
                                .with_arg("path", UiValue::Text(path)),
                        )
                    })
                };
                style::picker_option()
                    .modern_type(style::typography::UI)
                    .p(px(space::SM))
                    .accessibility_label(move || Some(label().into()))
                    .disabled(move || {
                        !model
                            .with(|model| refresh_available(model, &row.get().0, &row.get().1.key))
                    })
                    .on_select(move || {
                        if !model.with_untracked(|model| refresh_available(model, &scope, &key)) {
                            return;
                        }
                        let result = submit(FilesIntent {
                            scope: scope.clone(),
                            key: key.clone(),
                            action: FilesAction::Refresh,
                        });
                        refused(result);
                    })
                    .child(text(label))
            },
        ))
}

fn refresh_available<M: FilesModel>(
    model: &M,
    scope: &FilesScope,
    key: &crate::TreeProjectionKey,
) -> bool {
    model.connected()
        && !model.files_composing()
        && model.request() == scope.request
        && model.selected() == Some(&scope.workspace)
        && model.files().scope.as_ref() == Some(scope)
        && model.files().tree.as_ref().is_some_and(|root| {
            &root.key == key && matches!(root.kind, TreeProjectionKind::Directory)
        })
}

#[cfg(test)]
mod modern_tests;
#[cfg(test)]
mod tests;
