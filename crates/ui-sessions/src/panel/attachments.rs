//! Image import jobs and cached composer previews. Draft payloads live in the resource.
use std::{
    io::{Cursor, Read as _},
    path::PathBuf,
};

use base64::Engine as _;
use gpui_kit::{
    App, ClipboardEntry, ClipboardItem, Context, ExternalPaths, InteractiveElement as _,
    IntoElement as _, ParentElement as _, StatefulInteractiveElement as _, Styled as _,
    StyledImage as _, TestSupportExt as _, Window,
    component::{Icon, IconName, Sizable as _, StyledExt as _},
    div, px,
};
use image::ImageDecoder as _;
use minipi_domain::session::{DraftMode, PromptImage};

use super::{DraftSlot, SessionNotice, SessionPanel, content::PreparedImage};
use crate::{
    i18n::message::{MessageId, UiText, UiValue},
    theme,
};

const MAX_BYTES: usize = 20 * 1024 * 1024;
const MAX_CLIPBOARD_RASTER_BYTES: usize = 64 * 1024 * 1024;
const MAX_IMAGES: usize = 12;

mod import;
#[cfg(test)]
mod tests;

pub(super) enum ImageSource {
    File(PathBuf),
    Clipboard(Vec<u8>),
    OversizedClipboard,
    Retained(PromptImage),
}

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

pub(super) struct LoadedImage {
    pub(super) payload: PromptImage,
    pub(super) preview: PreparedImage,
}

/// Validate actual bytes, bound decoding, and retain supported formats unchanged.
fn decode_error(error: image::ImageError) -> MessageId {
    match error {
        image::ImageError::Limits(_) => MessageId::SessionImageTooLarge,
        _ => MessageId::SessionImageInvalid,
    }
}

fn source_byte_limit(bytes: &[u8], clipboard: bool) -> usize {
    if clipboard
        && matches!(
            image::guess_format(bytes),
            Ok(image::ImageFormat::Tiff | image::ImageFormat::Bmp)
        )
    {
        MAX_CLIPBOARD_RASTER_BYTES
    } else {
        MAX_BYTES
    }
}

#[cfg(test)]
pub(super) fn load_image(source: ImageSource, name: String) -> Result<LoadedImage, MessageId> {
    load_image_cancellable(source, name, &import::Cancellation::default())
}

// Cancellation is private job control, not a user-visible read error. Work
// discards every cancelled result, including this short-circuit sentinel.
fn check_import_cancelled(cancelled: &import::Cancellation) -> Result<(), MessageId> {
    if cancelled.is_cancelled() {
        Err(MessageId::SessionImageReadFailed)
    } else {
        Ok(())
    }
}

fn load_image_cancellable(
    source: ImageSource,
    name: String,
    cancelled: &import::Cancellation,
) -> Result<LoadedImage, MessageId> {
    check_import_cancelled(cancelled)?;
    let (mut bytes, convert, retained) = match source {
        ImageSource::OversizedClipboard => return Err(MessageId::SessionImageTooLarge),
        ImageSource::File(path) => {
            let file = std::fs::File::open(path).map_err(|_| MessageId::SessionImageReadFailed)?;
            if !file
                .metadata()
                .map_err(|_| MessageId::SessionImageReadFailed)?
                .is_file()
            {
                return Err(MessageId::SessionImageReadFailed);
            }
            let mut bytes = Vec::new();
            file.take((MAX_BYTES + 1) as u64)
                .read_to_end(&mut bytes)
                .map_err(|_| MessageId::SessionImageReadFailed)?;
            (bytes, false, None)
        }
        ImageSource::Clipboard(bytes) => (bytes, true, None),
        ImageSource::Retained(payload) => {
            if payload.data.len() > MAX_BYTES.div_ceil(3) * 4 {
                return Err(MessageId::SessionImageTooLarge);
            }
            let bytes = base64::engine::general_purpose::STANDARD
                .decode(&*payload.data)
                .map_err(|_| MessageId::SessionImageInvalid)?;
            (bytes, false, Some(payload))
        }
    };
    check_import_cancelled(cancelled)?;
    if bytes.len() > source_byte_limit(&bytes, convert) {
        return Err(MessageId::SessionImageTooLarge);
    }
    let format = image::guess_format(&bytes).map_err(|_| MessageId::SessionImageUnsupported)?;
    let supported = matches!(
        format,
        image::ImageFormat::Png
            | image::ImageFormat::Jpeg
            | image::ImageFormat::WebP
            | image::ImageFormat::Gif
    );
    if !supported
        && !(convert && matches!(format, image::ImageFormat::Tiff | image::ImageFormat::Bmp))
    {
        return Err(MessageId::SessionImageUnsupported);
    }
    // Reject impossible dimensions before allocating the raster, including
    // supported compressed formats (not only clipboard TIFF/BMP).
    let (width, height) = image::ImageReader::with_format(Cursor::new(&bytes), format)
        .into_dimensions()
        .map_err(decode_error)?;
    if u64::from(width) * u64::from(height) > 16 * 1024 * 1024 {
        return Err(MessageId::SessionImageTooLarge);
    }
    check_import_cancelled(cancelled)?;
    let mut reader = image::ImageReader::new(Cursor::new(&bytes))
        .with_guessed_format()
        .map_err(|_| MessageId::SessionImageInvalid)?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(16_384);
    limits.max_image_height = Some(16_384);
    limits.max_alloc = Some(64 * 1024 * 1024);
    reader.limits(limits);
    let decoded = if supported {
        reader.decode().map_err(decode_error)?
    } else {
        // TIFF needs its internal strip buffer as well as the output image.
        // Bound them independently rather than reserving output from its strip budget.
        let decoder = reader.into_decoder().map_err(decode_error)?;
        let (width, height) = decoder.dimensions();
        if decoder.total_bytes() > 64 * 1024 * 1024
            || u64::from(width) * u64::from(height) > 16 * 1024 * 1024
        {
            return Err(MessageId::SessionImageTooLarge);
        }
        image::DynamicImage::from_decoder(decoder).map_err(decode_error)?
    };
    check_import_cancelled(cancelled)?;
    if u64::from(decoded.width()) * u64::from(decoded.height()) > 16 * 1024 * 1024 {
        return Err(MessageId::SessionImageTooLarge);
    }
    let (mime, gpui_format) = match format {
        image::ImageFormat::Png => ("image/png", gpui_kit::ImageFormat::Png),
        image::ImageFormat::Jpeg => ("image/jpeg", gpui_kit::ImageFormat::Jpeg),
        image::ImageFormat::WebP => ("image/webp", gpui_kit::ImageFormat::Webp),
        image::ImageFormat::Gif => ("image/gif", gpui_kit::ImageFormat::Gif),
        _ => {
            check_import_cancelled(cancelled)?;
            let mut png = Cursor::new(Vec::new());
            decoded
                .write_to(&mut png, image::ImageFormat::Png)
                .map_err(|_| MessageId::SessionImageInvalid)?;
            bytes = png.into_inner();
            if bytes.len() > MAX_BYTES {
                return Err(MessageId::SessionImageTooLarge);
            }
            ("image/png", gpui_kit::ImageFormat::Png)
        }
    };
    check_import_cancelled(cancelled)?;
    let payload = retained.unwrap_or_else(|| PromptImage {
        mime_type: mime.to_owned(),
        data: base64::engine::general_purpose::STANDARD
            .encode(&bytes)
            .into(),
        display_name: Some(name),
    });
    check_import_cancelled(cancelled)?;
    Ok(LoadedImage {
        payload,
        preview: PreparedImage::from_bytes(gpui_format, bytes),
    })
}

pub(super) fn clipboard_sources(item: &ClipboardItem) -> Vec<ImageSource> {
    item.entries()
        .iter()
        .flat_map(|entry| match entry {
            ClipboardEntry::Image(image) => vec![if image.bytes().len()
                > source_byte_limit(image.bytes(), true)
            {
                ImageSource::OversizedClipboard
            } else {
                ImageSource::Clipboard(image.bytes().to_vec())
            }],
            ClipboardEntry::ExternalPaths(paths) => paths
                .paths()
                .iter()
                .take(MAX_IMAGES + 1)
                .cloned()
                .map(ImageSource::File)
                .collect(),
            ClipboardEntry::String(_) => Vec::new(),
        })
        .take(MAX_IMAGES + 1)
        .collect()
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

    pub(super) fn select_images(&mut self, cx: &mut Context<Self>) {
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
            self.composer_state.attachments.jobs.remove(index);
            self.resource.update(cx, |resource, cx| {
                let mut images = resource.draft_images(slot.image_mode()).to_vec();
                images.push(loaded.payload.clone());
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
        let mut rail = div()
            .id("session-draft-images")
            .test_support()
            .w_full()
            .min_w_0()
            .h_flex()
            .flex_wrap()
            .gap(theme::spacing::SM)
            .p(theme::spacing::SM)
            .max_h(rail_height)
            .overflow_y_scroll();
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
            let remove_payload = payload.clone();
            let remove = self.attachment_remove(
                format!("session-draft-image-remove-{index}"),
                &name,
                cx.listener(move |panel, _, _, cx| {
                    panel.resource.update(cx, |resource, cx| {
                        let mut images = resource.draft_images(slot.image_mode()).to_vec();
                        if images.get(index) == Some(&remove_payload) {
                            images.remove(index);
                        }
                        resource.set_draft_images(slot.image_mode(), images);
                        cx.notify();
                    });
                    cx.notify();
                }),
            );
            let mut tile =
                self.attachment_tile(format!("session-draft-image-{index}"), name.clone(), tokens);
            if let Some(preview) = preview {
                let viewer = preview.image().clone();
                let caption = name.clone();
                let fallback = name.clone();
                tile = tile.child(
                    div()
                        .id(format!("session-draft-image-open-{index}"))
                        .test_support()
                        .aria_label(self.text(MessageId::SessionImageOpen))
                        .size_full()
                        .cursor_pointer()
                        .on_click(cx.listener(move |panel, _, _, cx| {
                            panel.open_image_viewer(viewer.clone(), caption.clone().into());
                            cx.notify();
                        }))
                        .child(
                            gpui_kit::img(minipi_ui_message::image_memory::thumbnail(
                                preview.image().clone(),
                            ))
                            .size_full()
                            .object_fit(gpui_kit::ObjectFit::Contain)
                            .with_fallback(move || {
                                div().child(fallback.clone()).into_any_element()
                            }),
                        ),
                );
            } else {
                tile = tile.child(self.attachment_status(error, tokens));
            }
            rail = rail.child(tile.child(remove));
        }
        for job in jobs {
            let id = job.id;
            let tile = self
                .attachment_tile(
                    format!("session-image-import-{id}"),
                    job.name.clone(),
                    tokens,
                )
                .child(self.attachment_status(job.error, tokens))
                .child(self.attachment_remove(
                    format!("session-image-import-remove-{id}"),
                    &job.name,
                    cx.listener(move |panel, _, _, cx| {
                        panel
                            .composer_state
                            .attachments
                            .jobs
                            .retain(|job| job.id != id);
                        panel.flush_image_jobs(slot, cx);
                        cx.notify();
                    }),
                ));
            rail = rail.child(tile);
        }
        Some(rail)
    }

    fn attachment_tile(
        &self,
        id: String,
        name: String,
        tokens: &crate::theme::MaterialTokens,
    ) -> gpui_kit::base::ObservedElement<gpui_kit::Stateful<gpui_kit::Div>> {
        div()
            .id(id)
            .test_support()
            .aria_label(name)
            .relative()
            // Attachments are evidence above the writing area, not a second
            // writing surface. Keep a compact thumbnail at every interface zoom.
            .w(gpui_kit::rems(4.5))
            .h(gpui_kit::rems(3.75))
            .flex_shrink_0()
            .rounded(theme::shape::ROW)
            .bg(tokens.surface_container_low)
            .border_1()
            .border_color(tokens.outline_variant)
            .overflow_hidden()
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

    fn attachment_remove(
        &self,
        id: String,
        name: &str,
        click: impl Fn(&gpui_kit::ClickEvent, &mut Window, &mut App) + 'static,
    ) -> gpui_kit::base::Button {
        let label = self.locale.tr(
            MessageId::SessionImageRemove,
            &[("name", UiValue::Text(name.to_owned()))],
        );
        minipi_component::controls::content_button(id)
            .accessibility_label(label)
            .absolute()
            .top(px(2.))
            .right(px(2.))
            .w(px(24.))
            .h(px(24.))
            .rounded(theme::shape::BADGE)
            .bg(gpui_kit::black().alpha(0.65))
            .text_color(gpui_kit::white())
            .on_click(move |event, window, cx| {
                cx.stop_propagation();
                click(event, window, cx);
            })
            .child(Icon::new(IconName::Close).small())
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
