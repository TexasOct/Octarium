//! Window-owned rename and delete custody for captured workspace file-tree entries.
use std::rc::Rc;

use nsh_core::prelude::*;
use octarium_domain::workspace::WorkspaceFileId;
use octarium_i18n::message::UiText;
use octarium_ui_files::{
    FilesTreePath, TreeProjectionKey, TreeProjectionKind,
    browser::{FilesAction, FilesIntent, FilesScope},
    editor::EditorAction,
    view::files::{ResourceMutators, ResourceTarget},
};

use super::super::*;

#[derive(Clone)]
pub(crate) enum FileMutation {
    Rename {
        token: Rc<()>,
        key: TreeProjectionKey,
        scope: FilesScope,
        parent_key: TreeProjectionKey,
        file_id: WorkspaceFileId,
        is_directory: bool,
        current_name: String,
        tab_guard: Option<Rc<dyn Fn() -> bool>>,
        value: Signal<String>,
        composing: Signal<bool>,
        pending: Signal<bool>,
        error: Signal<Option<String>>,
        restore_focus: Rc<dyn Fn()>,
    },
    Delete {
        token: Rc<()>,
        scope: FilesScope,
        parent_key: TreeProjectionKey,
        file_id: WorkspaceFileId,
        entry_name: String,
        is_directory: bool,
        pending: Signal<bool>,
        error: Signal<Option<String>>,
        restore_focus: Rc<dyn Fn()>,
    },
}

impl FileMutation {
    pub(crate) fn token(&self) -> &Rc<()> {
        match self {
            Self::Rename { token, .. } | Self::Delete { token, .. } => token,
        }
    }

    fn is_pending(&self) -> bool {
        match self {
            Self::Rename { pending, .. } | Self::Delete { pending, .. } => pending.get_untracked(),
        }
    }
}

/// Bounded window-owned state: a transient context menu must never own the form's signals.
#[derive(Clone, Copy)]
pub(in crate::nsh::window) struct Fields(octarium_ui_files::view::files::form::MutationFields);

impl Fields {
    pub(in crate::nsh::window) fn new() -> Self {
        Self(Default::default())
    }

    fn open_rename(
        self,
        target: ResourceTarget,
        parent_key: TreeProjectionKey,
        file_id: WorkspaceFileId,
        entry_name: String,
        trigger: ElementRef,
    ) -> FileMutation {
        self.0.reset(entry_name.clone());
        FileMutation::Rename {
            token: Rc::new(()),
            key: target.key,
            scope: target.scope,
            parent_key,
            file_id,
            is_directory: target.kind == TreeProjectionKind::Directory,
            current_name: entry_name,
            tab_guard: None,
            value: self.0.name.value,
            composing: self.0.name.composing,
            pending: self.0.pending,
            error: self.0.error,
            restore_focus: Rc::new(move || trigger.focus()),
        }
    }

    fn open_delete(
        self,
        scope: FilesScope,
        parent_key: TreeProjectionKey,
        file_id: WorkspaceFileId,
        entry_name: String,
        is_directory: bool,
        trigger: ElementRef,
    ) -> FileMutation {
        self.0.reset(String::new());
        FileMutation::Delete {
            token: Rc::new(()),
            scope,
            parent_key,
            file_id,
            entry_name,
            is_directory,
            pending: self.0.pending,
            error: self.0.error,
            restore_focus: Rc::new(move || trigger.focus()),
        }
    }
}

impl ViewState {
    pub(crate) fn file_mutation_visible(&self) -> bool {
        self.file_mutation.with(Option::is_some)
    }

    pub(crate) fn files_mutate_callbacks(&self) -> ResourceMutators {
        let renaming = self.clone();
        let deleting = self.clone();
        ResourceMutators {
            rename: Rc::new(move |target, trigger| renaming.begin_file_rename(target, trigger)),
            delete: Rc::new(move |target, trigger| deleting.begin_file_delete(target, trigger)),
        }
    }

    pub(crate) fn file_mutation_is_current(&self, token: &Rc<()>) -> bool {
        self.file_mutation
            .with_untracked(|m| m.as_ref().is_some_and(|m| Rc::ptr_eq(m.token(), token)))
    }

    pub(crate) fn begin_file_rename(
        &self,
        target: ResourceTarget,
        trigger: ElementRef,
    ) -> Result<(), UiText> {
        let (file_id, parent_key, entry_name) = self.admit_tree_mutation(&target)?;
        batch(|| {
            self.dismiss_file_name();
            let next = self
                .file_mutation_fields
                .open_rename(target, parent_key, file_id, entry_name, trigger);
            self.file_mutation.set(Some(next));
        });
        Ok(())
    }

    pub(crate) fn begin_tab_file_rename(
        &self,
        scope: FilesScope,
        file: WorkspaceFileId,
        trigger: ElementRef,
        guard: Rc<dyn Fn() -> bool>,
    ) -> Result<(), UiText> {
        let stale = || octarium_ui_files::view::files::ResourceError::Stale.message();
        if !guard() {
            return Err(stale());
        }
        let path = FilesTreePath::Entry(file);
        let target = ResourceTarget {
            scope,
            key: TreeProjectionKey::Node(path.clone()),
            path,
            kind: TreeProjectionKind::File,
            is_symlink: false,
        };
        let (file_id, parent, name) = self.admit_tree_mutation(&target)?;
        batch(|| {
            self.dismiss_file_name();
            let mut form = self
                .file_mutation_fields
                .open_rename(target, parent, file_id, name, trigger);
            if let FileMutation::Rename { tab_guard, .. } = &mut form {
                *tab_guard = Some(guard);
            }
            self.file_mutation.set(Some(form));
        });
        Ok(())
    }

    pub(crate) fn begin_file_delete(
        &self,
        target: ResourceTarget,
        trigger: ElementRef,
    ) -> Result<(), UiText> {
        let (file_id, parent_key, entry_name) = self.admit_tree_mutation(&target)?;
        batch(|| {
            self.dismiss_file_name();
            let next = self.file_mutation_fields.open_delete(
                target.scope,
                parent_key,
                file_id,
                entry_name,
                target.kind == TreeProjectionKind::Directory,
                trigger,
            );
            self.file_mutation.set(Some(next));
        });
        Ok(())
    }

    fn admit_tree_mutation(
        &self,
        target: &ResourceTarget,
    ) -> Result<(WorkspaceFileId, TreeProjectionKey, String), UiText> {
        if self.navigation_blocked() {
            return Err(octarium_ui_files::view::files::ResourceError::FinishComposing.message());
        }
        if self
            .file_mutation
            .with_untracked(|m| m.as_ref().is_some_and(FileMutation::is_pending))
        {
            return Err(octarium_ui_files::view::files::ResourceError::Stale.message());
        }
        if target.path == FilesTreePath::Root {
            return Err(octarium_ui_files::view::files::ResourceError::Stale.message());
        }
        if !self.file_mutation_scope_current(&target.scope) {
            return Err(octarium_ui_files::view::files::ResourceError::Stale.message());
        }
        let relative = target.path.as_relative_path();
        let file_id = WorkspaceFileId::new(relative)
            .map_err(|_| octarium_ui_files::view::files::ResourceError::Stale.message())?;
        let entry_name = relative
            .file_name()
            .and_then(|name| name.to_str())
            .filter(|name| !name.is_empty())
            .ok_or_else(|| octarium_ui_files::view::files::ResourceError::PathEncoding.message())?
            .to_owned();
        let parent_key = match relative.parent() {
            Some(parent) if !parent.as_os_str().is_empty() => {
                let parent_path = FilesTreePath::entry(parent)
                    .map_err(|_| octarium_ui_files::view::files::ResourceError::Stale.message())?;
                TreeProjectionKey::Node(parent_path)
            }
            _ => TreeProjectionKey::Node(FilesTreePath::Root),
        };
        Ok((file_id, parent_key, entry_name))
    }

    fn file_mutation_scope_current(&self, scope: &FilesScope) -> bool {
        self.model.with_untracked(|model| {
            model.connected
                && model.request == scope.request
                && model.selected.as_ref() == Some(&scope.workspace)
                && model.files.scope.as_ref() == Some(scope)
        })
    }

    pub(crate) fn dismiss_file_mutation(&self) {
        let Some(current) = self.file_mutation.with_untracked(|m| m.clone()) else {
            return;
        };
        match &current {
            FileMutation::Rename {
                composing,
                pending,
                restore_focus,
                ..
            } => {
                if composing.get_untracked() || pending.get_untracked() {
                    return;
                }
                self.file_mutation.set(None);
                restore_focus();
            }
            FileMutation::Delete {
                pending,
                restore_focus,
                ..
            } => {
                if pending.get_untracked() {
                    return;
                }
                self.file_mutation.set(None);
                restore_focus();
            }
        }
    }

    pub(crate) fn confirm_file_rename(&self, original: &Rc<()>) {
        use octarium_ui_files::view::files::{FileTab, validate_entry_rename};
        use octarium_ui_surface::window::rename::RenameTarget;

        let Some(mutation @ FileMutation::Rename { .. }) = self.file_mutation.get_untracked()
        else {
            return;
        };
        let FileMutation::Rename {
            token,
            scope,
            file_id,
            current_name,
            tab_guard,
            value,
            error,
            ..
        } = &mutation
        else {
            return;
        };
        if !Rc::ptr_eq(original, token) || !self.file_mutation_fields.0.available() {
            return;
        }
        if !self.file_mutation_scope_current(scope) {
            error.set(Some("The original file scope is no longer current".into()));
            return;
        }
        let new_name = value.get_untracked();
        if let Some(guard) = tab_guard {
            if !guard() {
                error.set(Some("The original file tab is no longer current".into()));
                return;
            }
            let state = self.clone();
            let submission = mutation.clone();
            let target = RenameTarget::new(FileTab {
                file: file_id,
                label: None,
                connected: true,
                copy: None,
                commit_rename: Some(Rc::new(move |name| {
                    state.submit_file_rename(submission.clone(), name.to_owned());
                    Ok(())
                })),
            });
            if target.validate(&new_name).is_ok() {
                let _ = target.commit(&new_name);
            }
        } else if validate_entry_rename(current_name, &new_name).is_ok() {
            self.submit_file_rename(mutation, new_name);
        }
    }

    fn submit_file_rename(&self, mutation: FileMutation, new_name: String) {
        let FileMutation::Rename {
            token,
            scope,
            parent_key,
            file_id,
            is_directory,
            pending,
            error,
            restore_focus,
            ..
        } = mutation
        else {
            return;
        };
        let Some(connection) = self.connection.clone() else {
            error.set(Some("Files connection unavailable".into()));
            return;
        };
        if !self.file_mutation_fields.0.begin() {
            return;
        }
        let state = self.clone();
        spawn(async move {
            let result = connection
                .rename_workspace_entry(&scope.workspace, &file_id, &new_name)
                .await;
            state.finish_tree_mutation(
                token,
                scope,
                parent_key,
                file_id,
                is_directory,
                pending,
                error,
                restore_focus,
                result.map(|_| ()),
            );
        });
    }

    pub(crate) fn confirm_file_delete(&self, original: &Rc<()>) {
        let Some(FileMutation::Delete {
            token,
            scope,
            parent_key,
            file_id,
            is_directory,
            pending,
            error,
            restore_focus,
            ..
        }) = self.file_mutation.with_untracked(|m| m.clone())
        else {
            return;
        };
        if !Rc::ptr_eq(original, &token) || pending.get_untracked() {
            return;
        }
        if !self.file_mutation_scope_current(&scope) {
            error.set(Some("The original file scope is no longer current".into()));
            return;
        }
        let Some(connection) = self.connection.clone() else {
            error.set(Some("Files connection unavailable".into()));
            return;
        };
        if !self.file_mutation_fields.0.begin() {
            return;
        }
        let state = self.clone();
        spawn(async move {
            let result = connection
                .delete_workspace_entry(&scope.workspace, &file_id)
                .await;
            state.finish_tree_mutation(
                token,
                scope,
                parent_key,
                file_id,
                is_directory,
                pending,
                error,
                restore_focus,
                result,
            );
        });
    }

    #[allow(clippy::too_many_arguments)]
    fn finish_tree_mutation(
        &self,
        token: Rc<()>,
        scope: FilesScope,
        parent_key: TreeProjectionKey,
        file_id: WorkspaceFileId,
        is_directory: bool,
        pending: Signal<bool>,
        error: Signal<Option<String>>,
        restore_focus: Rc<dyn Fn()>,
        result: Result<(), octarium_domain::files::FileOperationError>,
    ) {
        if self.file_mutation_is_current(&token) {
            let _ = pending.try_set(false);
        }
        match result {
            Ok(()) => {
                if self.file_mutation_is_current(&token) {
                    let _ = self.file_mutation.try_set(None);
                    restore_focus();
                }
                if let Some(connection) = &self.connection {
                    let _ = connection.files(FilesIntent {
                        scope: scope.clone(),
                        key: parent_key,
                        action: FilesAction::Refresh,
                    });
                    if let Some(editor) = connection.editor(&scope.workspace) {
                        for doc in editor.view().documents {
                            let affected = doc.file == file_id
                                || (is_directory
                                    && doc.file.as_path().starts_with(file_id.as_path()));
                            if affected {
                                let _ = editor.submit(octarium_ui_files::editor::EditorIntent {
                                    scope: scope.clone(),
                                    file: doc.file,
                                    incarnation: doc.incarnation,
                                    action: EditorAction::CheckDisk,
                                });
                            }
                        }
                    }
                }
            }
            Err(err) => {
                if self.file_mutation_is_current(&token) {
                    let _ = error.try_set(Some(err.to_string()));
                }
            }
        }
    }
}
