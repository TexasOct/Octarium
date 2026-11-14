//! Files and Git actor access, pane intent admission and navigation withdrawal.

use octarium_sync::PoisonExt;

use crate::nsh::runtime::*;

impl Connection {
    pub(crate) fn editor(&self, workspace: &WorkspaceKey) -> Option<Editor> {
        self.editors.try_lock().ok()?.get(workspace).cloned()
    }

    /// A busy registry is unavailable, not an empty authoritative observation.
    pub(crate) fn retained_editors(&self) -> Option<Vec<Editor>> {
        Some(self.editors.try_lock().ok()?.values().cloned().collect())
    }

    pub(crate) fn git_intent(&self, intent: GitIntent) -> Result<(), String> {
        if self.stop.load(Ordering::Acquire)
            || self.request.load(Ordering::Acquire) != intent.scope.request
        {
            return Err("Git connection changed".into());
        }
        self.panes
            .try_send(PaneIntent::Git(Box::new(intent)))
            .map_err(|_| "Git command mailbox busy or unavailable".into())
    }

    pub(crate) fn files(&self, intent: FilesIntent) -> Result<(), String> {
        if self.stop.load(Ordering::Acquire)
            || self.request.load(Ordering::Acquire) != intent.scope.request
        {
            return Err("Files observation changed".into());
        }
        self.panes
            .try_send(PaneIntent::Files(intent))
            .map_err(|e| format!("Files command not admitted: {e}"))
    }
}

impl Worker {
    pub(super) fn withdraw_files(&mut self) {
        // Park the exact owner; navigation is not resource close or disposal.
        if let Ok(mut slot) = self.terminal.lock()
            && let Some(binding) = slot.take()
        {
            binding.controller.set_display_active(false);
        }
        self.git.withdraw();
        self.model.git = Default::default();
        if let Some(workspace) = &self.model.selected
            && let Some(editor) = self
                .editors
                .lock()
                .ok()
                .and_then(|editors| editors.get(workspace).cloned())
        {
            editor.detach();
        }
        self.files = None;
        self.files_admission_error = None;
        self.model.files = Default::default();
    }

    /// Files and Git intents go to their worker-owned actors.
    pub(super) fn pane_commands(&mut self) -> bool {
        let mut changed = false;
        for _ in 0..16 {
            let Ok(intent) = self.pane_intents.try_recv() else {
                break;
            };
            changed = true;
            match intent {
                PaneIntent::CloseSession(
                    workspace,
                    key,
                    incarnation,
                    generation,
                    authority,
                    result,
                ) => {
                    if let Err(error) = self.begin_close_session(
                        workspace,
                        key,
                        incarnation,
                        generation,
                        authority,
                        result.clone(),
                    ) {
                        *result.lock_or_recover() = Some(Err((error, false)));
                    }
                }
                PaneIntent::Git(intent) => {
                    if self.request.load(Ordering::Acquire) == intent.scope.request {
                        self.git.submit(*intent);
                        self.model.git = self.git.view.clone();
                    }
                }
                PaneIntent::Files(intent) => {
                    if self.model.files.scope.as_ref() != Some(&intent.scope)
                        || self.request.load(Ordering::Acquire) != intent.scope.request
                    {
                        continue;
                    }
                    // Only a new interaction in this exact scope clears its refusal.
                    let scope = intent.scope.clone();
                    self.files_admission_error = None;
                    self.model.files.error = None;
                    let result = self
                        .files
                        .as_ref()
                        .ok_or_else(|| "Files observation unavailable".to_owned())
                        .and_then(|files| files.submit(intent));
                    if let Err(error) = result {
                        self.model.files.error = Some(error.clone());
                        self.files_admission_error = Some((scope, error));
                    }
                }
            }
        }
        changed
    }
}
