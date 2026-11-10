//! Image import jobs and cached composer previews. Draft payloads live in the resource.
use std::rc::Rc;

use gpui_kit::{
    ClipboardItem, Context, ExternalPaths, IntoElement as _, ParentElement as _, Styled as _,
    StyledImage as _, component::StyledExt as _, div, px,
};
use octarium_domain::session::{DraftMode, PromptImage};
use octarium_ui_composer::attachments::AttachmentAction;

use super::{DraftSlot, SessionPanel, content::PreparedImage, notices::SessionNotice};
use crate::{
    i18n::message::{MessageId, UiText, UiValue},
    theme,
};

mod import;
#[cfg(test)]
mod tests;

#[cfg(test)]
pub(super) use crate::draft_image::load as load_image;
pub(super) use crate::draft_image::{
    ImageSource, LoadedImage, MAX_IMAGES, clipboard_sources,
    load_cancellable as load_image_cancellable,
};
#[cfg(test)]
pub(super) const MAX_BYTES: usize = crate::draft_image::MAX_BYTES;
#[cfg(test)]
pub(super) const MAX_CLIPBOARD_RASTER_BYTES: usize = crate::draft_image::MAX_CLIPBOARD_RASTER_BYTES;

struct ImportJob {
    id: usize,
    slot: DraftSlot,
    name: String,
    /// Existing payloads are preview-only jobs, never new draft attachments.
    retained: Option<PromptImage>,
    error: Option<MessageId>,
    loaded: Option<LoadedImage>,
    // Removing the job or dropping its panel cancels the UI waiter and signals
    // the worker. The worker owns its admission permit until it really stops.
    _work: Option<import::Work>,
}

#[derive(Default)]
pub(super) struct Attachments {
    next: usize,
    jobs: Vec<ImportJob>,
    previews: Vec<(PromptImage, PreparedImage)>,
}

impl DraftSlot {
    pub(super) fn image_mode(self) -> DraftMode {
        match self {
            Self::Prompt => DraftMode::Prompt,
            Self::Steer => DraftMode::Steer,
            Self::FollowUp => DraftMode::FollowUp,
        }
    }
}

impl SessionPanel {
    /// Only settlement moves unsent imports; explicit mode switches keep their owner.
    pub(super) fn transfer_pending_images(&mut self, source: DraftSlot) {
        for job in &mut self.composer_state.attachments.jobs {
            if job.slot == source && job.retained.is_none() {
                job.slot = DraftSlot::Prompt;
            }
        }
    }

    pub(super) fn attachments_loading(&self) -> bool {
        self.composer_state.attachments.jobs.iter().any(|job| {
            job.slot == self.composer_state.draft_binding.slot()
                && job.retained.is_none()
                && job.error.is_none()
        })
    }

    fn admit_image_import(&mut self, cx: &mut Context<Self>) -> bool {
        if self.resource.read(cx).images_available() {
            return true;
        }
        let reason = if self.resource.read(cx).settings().is_some_and(|settings| {
            settings.session_settings_required && settings.confirmed_lease.is_none()
        }) {
            MessageId::SessionImagesConnect
        } else {
            MessageId::SessionImagesUnavailable
        };
        self.set_notice(Some(SessionNotice::warning(UiText::message(reason))), cx);
        false
    }

    pub(super) fn select_images(&mut self, cx: &mut Context<Self>) {
        if !self.admit_image_import(cx) {
            return;
        }
        let slot = self.composer_state.draft_binding.slot();
        let selection = cx.prompt_for_paths(gpui_kit::PathPromptOptions {
            files: true,
            directories: false,
            multiple: true,
            prompt: Some(self.text(MessageId::SessionAttachImages).into()),
        });
        cx.spawn(async move |weak, cx| {
            if let Ok(Ok(Some(paths))) = selection.await {
                let _ = weak.update(cx, |panel, cx| {
                    panel.import_images(
                        slot,
                        paths.into_iter().map(ImageSource::File).collect(),
                        cx,
                    );
                });
            }
        })
        .detach();
    }

    pub(super) fn import_images(
        &mut self,
        slot: DraftSlot,
        sources: Vec<ImageSource>,
        cx: &mut Context<Self>,
    ) {
        if !self.admit_image_import(cx) {
            return;
        }
        for source in sources {
            let count = self.resource.read(cx).draft_images(slot.image_mode()).len()
                + self
                    .composer_state
                    .attachments
                    .jobs
                    .iter()
                    .filter(|job| job.slot == slot && job.retained.is_none())
                    .count();
            if count >= MAX_IMAGES {
                self.set_notice(
                    Some(SessionNotice::warning(UiText::message(
                        MessageId::SessionImageLimit,
                    ))),
                    cx,
                );
                break;
            }
            let name = match &source {
                ImageSource::File(path) => path
                    .file_name()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .into_owned(),
                ImageSource::Clipboard(_) | ImageSource::OversizedClipboard => {
                    self.text(MessageId::SessionImageClipboard)
                }
                ImageSource::Retained(payload) => payload
                    .display_name
                    .clone()
                    .unwrap_or_else(|| self.text(MessageId::SessionImagePreview)),
            };
            self.start_image_job(slot, source, name, cx);
        }
        cx.notify();
    }

    fn start_image_job(
        &mut self,
        slot: DraftSlot,
        source: ImageSource,
        name: String,
        cx: &mut Context<Self>,
    ) {
        self.composer_state.attachments.next += 1;
        let id = self.composer_state.attachments.next;
        let retained = match &source {
            ImageSource::Retained(payload) => Some(payload.clone()),
            _ => None,
        };
        self.composer_state.attachments.jobs.push(ImportJob {
            id,
            slot,
            name: name.clone(),
            retained,
            error: None,
            loaded: None,
            _work: None,
        });
        let work = import::Work::spawn(
            import::Pool::shared(),
            cx,
            move |cancelled| load_image_cancellable(source, name, cancelled),
            move |panel, result, cx| panel.finish_image_job(id, result, cx),
        );
        self.composer_state
            .attachments
            .jobs
            .last_mut()
            .expect("inserted import")
            ._work = Some(work);
    }

    /// Removed jobs never revive; mode changes keep the captured owner slot.
    fn finish_image_job(
        &mut self,
        id: usize,
        result: Result<LoadedImage, MessageId>,
        cx: &mut Context<Self>,
    ) {
        let Some(index) = self
            .composer_state
            .attachments
            .jobs
            .iter()
            .position(|job| job.id == id)
        else {
            return;
        };
        let slot = self.composer_state.attachments.jobs[index].slot;
        match result {
            Ok(loaded) => {
                if self.composer_state.attachments.jobs[index]
                    .retained
                    .is_some()
                {
                    self.composer_state.attachments.jobs.remove(index);
                    if !self
                        .resource
                        .read(cx)
                        .draft_images(slot.image_mode())
                        .contains(&loaded.payload)
                    {
                        return;
                    }
                    self.composer_state
                        .attachments
                        .previews
                        .push((loaded.payload, loaded.preview));
                } else {
                    self.composer_state.attachments.jobs[index].loaded = Some(loaded);
                }
            }
            Err(reason) => self.composer_state.attachments.jobs[index].error = Some(reason),
        }
        self.flush_image_jobs(slot, cx);
        cx.notify();
    }

    /// Commit successful imports in selection order, including after an earlier removal.
    fn flush_image_jobs(&mut self, slot: DraftSlot, cx: &mut Context<Self>) {
        if !self.resource.read(cx).drafts_ready() {
            return;
        }
        while let Some(index) = self
            .composer_state
            .attachments
            .jobs
            .iter()
            .position(|job| job.slot == slot && job.retained.is_none() && job.error.is_none())
        {
            let Some(loaded) = self.composer_state.attachments.jobs[index].loaded.take() else {
                break;
            };
            let mut images = self
                .resource
                .read(cx)
                .draft_images(slot.image_mode())
                .to_vec();
            images.push(loaded.payload.clone());
            let text = if self.composer_state.draft_binding.slot() == slot {
                self.composer_state.composer.read(cx).value().to_string()
            } else {
                self.resource
                    .read(cx)
                    .drafts()
                    .draft(slot.image_mode())
                    .to_owned()
            };
            if let Err(error) = self.resource.read(cx).validate_input(&text, &images) {
                self.composer_state.attachments.jobs[index].error =
                    Some(crate::input_policy::input_error_message(error));
                continue;
            }
            self.composer_state.attachments.jobs.remove(index);
            self.resource.update(cx, |resource, cx| {
                resource.set_draft_images(slot.image_mode(), images);
                cx.notify();
            });
            self.composer_state
                .attachments
                .previews
                .push((loaded.payload, loaded.preview));
        }
    }

    pub(super) fn sync_attachment_previews(&mut self, cx: &mut Context<Self>) {
        let mut wanted = Vec::new();
        for slot in [DraftSlot::Prompt, DraftSlot::Steer, DraftSlot::FollowUp] {
            for payload in self.resource.read(cx).draft_images(slot.image_mode()) {
                wanted.push((slot, payload.clone()));
            }
        }
        self.composer_state
            .attachments
            .previews
            .retain(|(payload, _)| wanted.iter().any(|(_, p)| p == payload));
        self.composer_state.attachments.jobs.retain(|job| {
            job.retained.as_ref().is_none_or(|payload| {
                wanted
                    .iter()
                    .any(|(slot, p)| *slot == job.slot && p == payload)
            })
        });
        for (slot, payload) in wanted {
            if self
                .composer_state
                .attachments
                .previews
                .iter()
                .any(|(p, _)| p == &payload)
                || self
                    .composer_state
                    .attachments
                    .jobs
                    .iter()
                    .any(|job| job.slot == slot && job.retained.as_ref() == Some(&payload))
            {
                continue;
            }
            let name = payload
                .display_name
                .clone()
                .unwrap_or_else(|| self.text(MessageId::SessionImagePreview));
            self.start_image_job(slot, ImageSource::Retained(payload), name, cx);
        }
    }

    pub(super) fn render_attachments(
        &self,
        tokens: &crate::theme::MaterialTokens,
        cx: &mut Context<Self>,
    ) -> Option<gpui_kit::base::ObservedElement<gpui_kit::Stateful<gpui_kit::Div>>> {
        let slot = self.composer_state.draft_binding.slot();
        let images = self.resource.read(cx).draft_images(slot.image_mode());
        let jobs: Vec<_> = self
            .composer_state
            .attachments
            .jobs
            .iter()
            .filter(|job| job.slot == slot && job.retained.is_none())
            .collect();
        if images.is_empty() && jobs.is_empty() {
            return None;
        }
        let rail_height = self
            .transcript
            .pane_geometry
            .measured
            .get()
            .map_or(px(120.), |size| size.height * 0.25)
            .min(px(120.));
        let mut rail =
            octarium_ui_composer::attachments::AttachmentRail::new("session-draft-images")
                .max_height(rail_height);
        let weak = cx.weak_entity();
        for (index, payload) in images.iter().enumerate() {
            let name = payload
                .display_name
                .clone()
                .unwrap_or_else(|| self.text(MessageId::SessionImagePreview));
            let preview = self
                .composer_state
                .attachments
                .previews
                .iter()
                .find(|(p, _)| p == payload)
                .map(|(_, image)| image.clone());
            let error = self
                .composer_state
                .attachments
                .jobs
                .iter()
                .find(|job| job.slot == slot && job.retained.as_ref() == Some(payload))
                .and_then(|job| job.error);
            let remove_label = self.locale.tr(
                MessageId::SessionImageRemove,
                &[("name", UiValue::Text(name.clone()))],
            );
            let remove_payload = payload.clone();
            let remove_weak = weak.clone();
            let on_remove: AttachmentAction = Rc::new(move |_, cx| {
                let _ = remove_weak.update(cx, |panel, cx| {
                    panel.resource.update(cx, |resource, cx| {
                        let mut images = resource.draft_images(slot.image_mode()).to_vec();
                        if images.get(index) == Some(&remove_payload) {
                            images.remove(index);
                        }
                        resource.set_draft_images(slot.image_mode(), images);
                        cx.notify();
                    });
                    cx.notify();
                });
            });
            let mut item = octarium_ui_composer::attachments::AttachmentItem::new(
                format!("session-draft-image-{index}"),
                format!("session-draft-image-remove-{index}"),
                name.clone(),
                remove_label,
                on_remove,
            );
            if let Some(preview) = preview {
                let viewer = preview.image().clone();
                let caption = name.clone();
                let fallback = name.clone();
                let open_weak = weak.clone();
                let on_open: AttachmentAction = Rc::new(move |_, cx| {
                    let _ = open_weak.update(cx, |panel, cx| {
                        panel.open_image_viewer(viewer.clone(), caption.clone().into());
                        cx.notify();
                    });
                });
                item = item
                    .preview(
                        gpui_kit::img(octarium_ui_message::image_memory::thumbnail(
                            preview.image().clone(),
                        ))
                        .size_full()
                        .object_fit(gpui_kit::ObjectFit::Contain)
                        .with_fallback(move || div().child(fallback.clone()).into_any_element()),
                    )
                    .open(
                        format!("session-draft-image-open-{index}"),
                        self.text(MessageId::SessionImageOpen),
                        on_open,
                    );
            } else {
                item = item.status(self.attachment_status(error, tokens));
            }
            rail = rail.item(item);
        }
        for job in jobs {
            let id = job.id;
            let name = job.name.clone();
            let remove_label = self.locale.tr(
                MessageId::SessionImageRemove,
                &[("name", UiValue::Text(name.clone()))],
            );
            let remove_weak = weak.clone();
            let on_remove: AttachmentAction = Rc::new(move |_, cx| {
                let _ = remove_weak.update(cx, |panel, cx| {
                    panel
                        .composer_state
                        .attachments
                        .jobs
                        .retain(|job| job.id != id);
                    panel.flush_image_jobs(slot, cx);
                    cx.notify();
                });
            });
            rail = rail.item(
                octarium_ui_composer::attachments::AttachmentItem::new(
                    format!("session-image-import-{id}"),
                    format!("session-image-import-remove-{id}"),
                    name,
                    remove_label,
                    on_remove,
                )
                .status(self.attachment_status(job.error, tokens)),
            );
        }
        Some(rail.build(tokens))
    }

    fn attachment_status(
        &self,
        error: Option<MessageId>,
        tokens: &crate::theme::MaterialTokens,
    ) -> gpui_kit::Div {
        let label = self.text(error.unwrap_or(MessageId::SessionImageLoading));
        div()
            .size_full()
            .v_flex()
            .items_center()
            .justify_center()
            .p(theme::spacing::XS)
            .text_size(theme::typography::LABEL_SMALL.size)
            .text_color(if error.is_some() {
                tokens.error
            } else {
                tokens.on_surface_variant
            })
            .child(label)
    }

    pub(super) fn paste_images(&mut self, item: &ClipboardItem, cx: &mut Context<Self>) -> bool {
        let sources = clipboard_sources(item);
        if sources.is_empty() {
            return false;
        }
        self.import_images(self.composer_state.draft_binding.slot(), sources, cx);
        // Mixed clipboard text reaches the existing editor once.
        item.text().is_none()
    }

    pub(super) fn drop_images(&mut self, paths: &ExternalPaths, cx: &mut Context<Self>) {
        self.import_images(
            self.composer_state.draft_binding.slot(),
            paths
                .paths()
                .iter()
                .cloned()
                .map(ImageSource::File)
                .collect(),
            cx,
        );
    }
}
