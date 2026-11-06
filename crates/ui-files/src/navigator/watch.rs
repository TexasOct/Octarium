//! Active-tree native watch lifetime and generation-fenced mailbox draining.
use std::sync::Arc;

use gpui_kit::{Context, Window};

use super::FilesNavigator;
use crate::DirectoryChanges;
impl FilesNavigator {
    /// Replace the bound root on the same workspace; no old callback or scan can
    /// mutate the new model, even if cancellation races physical I/O completion.
    pub fn rebind(
        &mut self,
        service: crate::WorkspaceService,
        label: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<(), octarium_domain::workspace::IdentityError> {
        if self.closed {
            return Ok(());
        }
        let workspace = service.workspace_id()?;
        let active = self.watching;
        self.set_active(false, window, cx);
        self.model = super::FilesTreeModel::new(workspace, label, []);
        self.projected_revision = None;
        self.watched_directories.clear();
        self.service = service;
        self.watch_error = None;
        self.tree
            .update(cx, |tree, cx| tree.set_selected_index(None, cx));
        self.sync_tree(cx);
        if active {
            self.set_active(true, window, cx);
        }
        Ok(())
    }
    /// Residents retain their rows/editors, but have no watch or listing authority.
    /// Resuming always reconciles cached branches to cover the inactive interval.
    pub fn set_active(&mut self, active: bool, window: &mut Window, cx: &mut Context<Self>) {
        if self.closed || self.watching == active {
            return;
        }
        self.watch_generation += 1;
        self.watching = active;
        self.watch_task.take();
        self.watch.take();
        self.watch_pending = None;
        self.watched_directories.clear();
        self.tasks.clear();
        self.queued.clear();
        self.model.suspend();
        if !active {
            return;
        }
        let generation = self.watch_generation;
        self.apply_changes(
            DirectoryChanges {
                all: true,
                ..Default::default()
            },
            window,
            cx,
        );
        let mut watch = match self.service.watch() {
            Ok(Some(watch)) => watch,
            Ok(None) => return,
            Err(error) => {
                self.set_watch_error(Some(error), cx);
                return;
            }
        };
        self.set_watch_error(None, cx);
        let wake = crate::wake::CompletionWake::default();
        let notify = wake.clone();
        watch.set_wake(Arc::new(move || notify.notify()));
        self.watch = Some(watch);
        self.sync_watch_scope();
        self.watch_task = Some(cx.spawn_in(window, async move |navigator, cx| {
            loop {
                wake.wait().await;
                let current = navigator.update_in(cx, |navigator, window, cx| {
                    if navigator.closed
                        || !navigator.watching
                        || navigator.watch_generation != generation
                    {
                        return false;
                    }
                    if let Some(changes) = navigator.watch.as_mut().and_then(|watch| watch.poll()) {
                        navigator.apply_changes(changes, window, cx);
                    }
                    true
                });
                if !matches!(current, Ok(true)) {
                    break;
                }
            }
        }));
    }
    pub(super) fn apply_changes(
        &mut self,
        changes: DirectoryChanges,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.closed || !self.watching {
            return;
        }
        self.set_watch_error(changes.failure.clone(), cx);
        if !self.visible || !self.tasks.is_empty() || !self.queued.is_empty() {
            // Hidden trees and in-flight listings share one bounded follow-up.
            // Never repeatedly cancel physical I/O under an event burst.
            let pending = self.watch_pending.get_or_insert_with(Default::default);
            pending.all |= changes.all;
            if !pending.all {
                pending.directories.extend(changes.directories);
                pending.directories.sort();
                pending.directories.dedup();
                pending.all = pending.directories.len() > 256;
            }
            if pending.all {
                pending.directories.clear();
            }
            pending.failure = changes.failure;
            return;
        }
        if !changes.all && changes.directories.is_empty() {
            return;
        }
        let requests = self.model.invalidate(&changes.directories, changes.all);
        for request in requests {
            self.dispatch(request, window, cx);
        }
        self.sync_tree(cx);
    }
    /// Visibility gates listing/projection, not the selected project's watcher.
    pub fn set_visible(&mut self, visible: bool, window: &mut Window, cx: &mut Context<Self>) {
        if self.closed || self.visible == visible {
            return;
        }
        self.visible = visible;
        if !visible {
            self.tasks.clear();
            self.queued.clear();
            self.model.suspend();
            // Cancelled completions and the hidden interval reconcile once.
            self.watch_pending = Some(DirectoryChanges {
                all: true,
                failure: self.watch_error.clone(),
                ..Default::default()
            });
        } else if self.watching {
            self.flush_changes(window, cx);
            self.sync_tree(cx);
        }
    }
    fn set_watch_error(&mut self, error: Option<String>, cx: &mut Context<Self>) {
        if self.watch_error != error {
            self.watch_error = error;
            if self.visible {
                cx.notify();
            }
        }
    }
    pub(super) fn sync_watch_scope(&mut self) {
        if self.watch.is_none() {
            return;
        }
        let directories = self.model.watch_directories();
        if self.watched_directories != directories {
            self.watch
                .as_mut()
                .unwrap()
                .set_directories(directories.clone());
            self.watched_directories = directories;
        }
    }
    pub(super) fn flush_changes(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.visible
            && self.tasks.is_empty()
            && self.queued.is_empty()
            && let Some(mut changes) = self.watch_pending.take()
        {
            changes.failure = self.watch_error.clone();
            self.apply_changes(changes, window, cx);
        }
    }
}
