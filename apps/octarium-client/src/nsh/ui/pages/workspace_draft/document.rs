//! Draft payload assembly and client-side receipt fences.

use super::*;

/// Settings belong to the captured request, service lifetime and project row.
/// A same-backend reconnect or a newer request cannot adopt the receipt.
pub(super) fn receipt_matches(
    receipt: &DraftSettingsReceipt,
    connected: bool,
    request: u64,
    registry_request: Option<u64>,
    registry_service: Option<&ServiceId>,
    projects: &[ProjectRow],
) -> bool {
    connected
        && request == receipt.request
        && registry_request == Some(receipt.request)
        && registry_service == Some(&receipt.service)
        && projects
            .iter()
            .any(|row| row.id.as_path() == receipt.project)
}

pub(super) fn content(
    text: String,
    entries: &[DraftAttachment],
    target: &Option<WorkspaceDraftTarget>,
    project: Option<(BackendId, ProjectId)>,
) -> WorkspaceDraftContent {
    WorkspaceDraftContent {
        project_selection: project
            .filter(|_| target.is_none())
            .map(|(backend, project)| WorkspaceDraftProjectSelection { backend, project }),
        target: target.clone(),
        payload: WorkspaceDraftPayload {
            text,
            attachments: entries
                .iter()
                .map(|entry| entry.attachment.clone())
                .collect(),
        },
    }
}

/// Counts user edits so a late first-send result can tell whether the form
/// changed after the send was admitted.
pub(super) fn edited(feedback: SaveFeedback) {
    feedback.revision.update(|revision| *revision += 1);
    feedback.error.set(None);
}

#[derive(Clone, Copy)]
pub(super) struct SaveFeedback {
    pub(super) revision: Signal<u64>,
    pub(super) error: Signal<Option<String>>,
}
