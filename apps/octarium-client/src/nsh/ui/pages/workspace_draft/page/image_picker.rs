//! Local image selection for the pre-workspace composer. Import only stages bytes.
use std::path::PathBuf;

use nsh_core::{
    element::{blocking, pick_paths, spawn},
    file_dialog::{FileFilter, OpenDialog},
};
use octarium_api::workspace::drafts::validate_content;
use octarium_i18n::message::UiText;
use octarium_ui_sessions::controller::load_draft_image;
use octarium_ui_theme::{design::FeedbackLevel, occlusion::Occlusion};

use super::*;
use crate::nsh::{ui::notifications::Notifications, window::Page};

#[derive(Clone, Copy)]
pub(super) struct Input {
    pub page: Signal<Page>,
    pub composing: Signal<bool>,
    pub picking_images: Signal<bool>,
    pub sending: Signal<bool>,
    pub body: Signal<String>,
    pub entries: Signal<Vec<DraftAttachment>>,
}

pub(super) fn action(
    input: Input,
    copy: Copy,
    append: impl Fn(Vec<WorkspaceDraftAttachment>) + std::marker::Copy + 'static,
) -> (Rc<dyn Fn()>, Memo<bool>) {
    let occlusion = use_context::<Occlusion>();
    let notifications = use_context::<Notifications>();
    let visibility_revision = signal(0_u64);
    effect(move || {
        let _ = input.page.get();
        visibility_revision.update(|revision| *revision += 1);
    });
    let disabled = computed(move || {
        input.page.get() != Page::LocalDraft
            || input.composing.get()
            || input.picking_images.get()
            || input.sending.get()
            || occlusion.is_some_and(Occlusion::blocked)
    });
    let open = Rc::new(move || {
        if disabled.get_untracked() {
            return;
        }
        let revision = visibility_revision.get_untracked();
        input.picking_images.set(true);
        spawn(async move {
            let label = tr(copy, MessageId::WorkspaceDraftAddImages);
            let selected = pick_paths(
                OpenDialog::files()
                    .multiple(true)
                    .filter(FileFilter::new(
                        label.clone(),
                        ["png", "jpg", "jpeg", "gif", "webp"],
                    ))
                    .button_label(label),
            )
            .await;
            let result = match selected {
                Ok(Some(paths)) if !paths.is_empty() => blocking(move || load_images(paths))
                    .await
                    .unwrap_or_else(|_| {
                        Err(UiText::message(MessageId::WorkspaceDraftSendInvalidImage))
                    }),
                Ok(_) => Ok(Vec::new()),
                Err(error) => Err(error.into()),
            };
            input.picking_images.set(false);
            if input.page.get_untracked() != Page::LocalDraft
                || visibility_revision.get_untracked() != revision
            {
                return;
            }
            match result.and_then(|images| fit_draft(input, images)) {
                Ok(images) => append(images),
                Err(error) => {
                    if let Some(notifications) = notifications {
                        notifications.publish_at(error, FeedbackLevel::Error);
                    }
                }
            }
        });
    });
    (open, disabled)
}

fn load_images(paths: Vec<PathBuf>) -> Result<Vec<WorkspaceDraftAttachment>, UiText> {
    // Match the existing attachment importer's per-gesture admission limit.
    if paths.len() > 16 {
        return Err(too_large());
    }
    let mut draft = WorkspaceDraftContent::default();
    for path in paths {
        draft.payload.attachments.push(load_draft_image(path)?);
        validate_content(&draft).map_err(|_| too_large())?;
    }
    Ok(draft.payload.attachments)
}

fn fit_draft(
    input: Input,
    images: Vec<WorkspaceDraftAttachment>,
) -> Result<Vec<WorkspaceDraftAttachment>, UiText> {
    if images.is_empty() {
        return Ok(images);
    }
    let mut draft = input
        .entries
        .with_untracked(|entries| content(input.body.get_untracked(), entries, &None, None));
    let existing = draft.payload.attachments.len();
    draft.payload.attachments.extend(images);
    validate_content(&draft).map_err(|_| too_large())?;
    Ok(draft.payload.attachments.split_off(existing))
}

fn too_large() -> UiText {
    UiText::message(MessageId::WorkspaceDraftSendImagesTooLarge)
}
