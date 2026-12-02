//! Import into the local draft without creating a workspace or session.
use nsh_core::{
    element::{blocking, pick_paths, spawn},
    file_dialog::OpenDialog,
};
use octarium_api::workspace::drafts::validate_content;
use octarium_i18n::message::UiText;
use octarium_ui_sessions::{
    composer::{protocol::AttachmentPaste, view::attachment_paste_sources},
    controller::{AttachmentSource, MAX_COMPOSER_ATTACHMENTS, load_workspace_attachment},
};
use octarium_ui_theme::{design::FeedbackLevel, occlusion::Occlusion};

use super::*;
use crate::nsh::{ui::notifications::Notifications, window::Page};

#[derive(Clone, Copy)]
pub(super) struct Input {
    pub page: Signal<Page>,
    pub importing_attachments: Signal<bool>,
    pub sending: Signal<bool>,
    pub body: Signal<String>,
    pub entries: Signal<Vec<DraftAttachment>>,
}

pub(super) struct Actions {
    pub pick: Rc<dyn Fn()>,
    pub disabled: Memo<bool>,
    pub paste: Rc<dyn Fn(AttachmentPaste)>,
}

pub(super) fn actions(
    input: Input,
    copy: Copy,
    append: impl Fn(Vec<WorkspaceDraftAttachment>) + std::marker::Copy + 'static,
) -> Actions {
    let occlusion = use_context::<Occlusion>();
    let notifications = use_context::<Notifications>();
    let visibility_revision = signal(0_u64);
    effect(move || {
        let _ = input.page.get();
        visibility_revision.update(|revision| *revision += 1);
    });
    let disabled = computed(move || {
        input.page.get() != Page::LocalDraft
            || input.importing_attachments.get()
            || input.sending.get()
            || occlusion.is_some_and(Occlusion::blocked)
    });
    // Both entry points keep Send gated until the whole batch has finished.
    let start = move |sources: Sources| {
        let revision = visibility_revision.get_untracked();
        input.importing_attachments.set(true);
        spawn(async move {
            let sources = sources.resolve().await;
            let result = if input.page.get_untracked() != Page::LocalDraft
                || visibility_revision.get_untracked() != revision
            {
                Ok(Vec::new())
            } else {
                import(input, sources).await
            };
            if !input.importing_attachments.try_set(false)
                || input.page.get_untracked() != Page::LocalDraft
                || visibility_revision.get_untracked() != revision
            {
                return;
            }
            match result.and_then(|attachments| fit_draft(input, attachments)) {
                Ok(attachments) => append(attachments),
                Err(error) => {
                    if let Some(notifications) = notifications {
                        notifications.publish_at(error, FeedbackLevel::Error);
                    }
                }
            }
        });
    };
    let pick = Rc::new(move || {
        if !disabled.get_untracked() {
            start(Sources::Picker(copy));
        }
    });
    let paste = Rc::new(move |paste| {
        if !disabled.get_untracked() {
            start(Sources::Clipboard(Box::new(paste)));
        }
    });
    Actions {
        pick,
        disabled,
        paste,
    }
}

enum Sources {
    Picker(Copy),
    Clipboard(Box<AttachmentPaste>),
}

impl Sources {
    async fn resolve(self) -> Result<Vec<AttachmentSource>, UiText> {
        match self {
            Self::Picker(copy) => Ok(pick_paths(
                OpenDialog::files()
                    .multiple(true)
                    .button_label(tr(copy, MessageId::ComposerAttachmentAdd)),
            )
            .await
            .map_err(UiText::from)?
            .unwrap_or_default()
            .into_iter()
            .map(AttachmentSource::Path)
            .collect()),
            Self::Clipboard(paste) => attachment_paste_sources(*paste),
        }
    }
}

async fn import(
    input: Input,
    sources: Result<Vec<AttachmentSource>, UiText>,
) -> Result<Vec<WorkspaceDraftAttachment>, UiText> {
    let sources = sources?;
    if sources.is_empty() {
        return Ok(Vec::new());
    }
    if input
        .entries
        .with_untracked(Vec::len)
        .saturating_add(sources.len())
        > MAX_COMPOSER_ATTACHMENTS
    {
        return Err(too_large());
    }
    blocking(move || {
        let mut draft = WorkspaceDraftContent::default();
        for source in sources {
            draft
                .payload
                .attachments
                .push(load_workspace_attachment(source)?);
            // Bound retained bytes while reading, not just at the end of the batch.
            validate_content(&draft).map_err(|_| too_large())?;
        }
        Ok(draft.payload.attachments)
    })
    .await
    .unwrap_or_else(|_| Err(UiText::message(MessageId::ComposerAttachmentReaderStopped)))
}

fn fit_draft(
    input: Input,
    attachments: Vec<WorkspaceDraftAttachment>,
) -> Result<Vec<WorkspaceDraftAttachment>, UiText> {
    if attachments.is_empty() {
        return Ok(attachments);
    }
    let mut draft = input
        .entries
        .with_untracked(|entries| content(input.body.get_untracked(), entries, &None, None));
    let existing = draft.payload.attachments.len();
    draft.payload.attachments.extend(attachments);
    validate_content(&draft).map_err(|_| too_large())?;
    Ok(draft.payload.attachments.split_off(existing))
}

fn too_large() -> UiText {
    UiText::message(MessageId::WorkspaceDraftSendAttachmentsTooLarge)
}
