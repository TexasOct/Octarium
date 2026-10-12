//! Request-scoped unsent answers. The panel retains widgets and delivers replies;
//! this state only resolves widget values and correlates local cleanup.

use std::collections::HashMap;

use minipi_domain::session::message::ExtensionRequest;

// Staged foundation: production binding migration requires user confirmation.
#[allow(dead_code)]
#[derive(Default)]
pub(super) struct ExtensionBinding {
    bound_request: Option<String>,
    bound_completed: bool,
    input_drafts: HashMap<String, String>,
    editor_drafts: HashMap<String, String>,
}

/// Values to install in the caller's retained InputState and TextareaState.
#[allow(dead_code)] // Staged with ExtensionBinding until consumer migration.
#[derive(Debug, Default, PartialEq, Eq)]
pub(super) struct DialogValues {
    pub(super) input: String,
    pub(super) editor: String,
}

#[allow(dead_code)] // Staged with ExtensionBinding until consumer migration.
impl ExtensionBinding {
    /// `None` means the identity is unchanged: leave values, selection and focus
    /// alone. On a switch, archive both current widget values independently.
    /// Absence of a pending request means the bound request finished or expired;
    /// remove only its drafts and return empty values for both widgets.
    pub(super) fn sync(
        &mut self,
        pending: Option<&ExtensionRequest>,
        input: &str,
        editor: &str,
    ) -> Option<DialogValues> {
        let next_id = pending.map(|request| request.id.as_str());
        if next_id == self.bound_request.as_deref() {
            return None;
        }
        let Some(request) = pending else {
            if let Some(previous) = self.bound_request.take() {
                self.remove_drafts(&previous);
            }
            self.bound_completed = false;
            return Some(DialogValues::default());
        };
        if let Some(previous) = self.bound_request.take()
            && !self.bound_completed
        {
            self.input_drafts.insert(previous.clone(), input.to_owned());
            self.editor_drafts.insert(previous, editor.to_owned());
        }
        self.bound_request = Some(request.id.clone());
        self.bound_completed = false;
        let prefill = request.prefill.as_deref().unwrap_or_default();
        Some(DialogValues {
            input: self
                .input_drafts
                .get(&request.id)
                .map_or(prefill, String::as_str)
                .to_owned(),
            editor: self
                .editor_drafts
                .get(&request.id)
                .map_or(prefill, String::as_str)
                .to_owned(),
        })
    }

    /// Local correlation only. The sink/backend still owns admission, deadline
    /// validation and delivery; this check must never bypass that authority.
    pub(super) fn answer_eligible(
        &self,
        request_id: &str,
        pending: Option<&ExtensionRequest>,
    ) -> bool {
        self.bound_request.as_deref() == Some(request_id)
            && pending.is_some_and(|request| request.id == request_id)
    }

    /// Apply the actual sink result after an eligible attempt. Refusal leaves
    /// every draft intact. Accepted answers retire both archived values; keep
    /// the bound identity until the resource removes it so sync cannot archive
    /// the completed widgets or overwrite them on a same-id observation.
    /// A late result for another bound identity has no effect.
    pub(super) fn answer_result(&mut self, request_id: &str, accepted: bool) {
        if accepted && self.bound_request.as_deref() == Some(request_id) {
            self.remove_drafts(request_id);
            self.bound_completed = true;
        }
    }

    fn remove_drafts(&mut self, request_id: &str) {
        self.input_drafts.remove(request_id);
        self.editor_drafts.remove(request_id);
    }
}

#[cfg(test)]
mod tests;
