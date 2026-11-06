//! Draft-image validation and previews shared by the session composer and
//! pre-session drafts.
//!
//! The importer is UI-agnostic: it validates actual bytes, bounds decoding and
//! retains a `PromptImage` plus one decoded preview. Queueing, cancellation UI
//! and draft ownership stay with the caller.
use std::{
    io::{Cursor, Read as _},
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

use base64::Engine as _;
use gpui_kit::{ClipboardEntry, ClipboardItem};
use image::ImageDecoder as _;
use octarium_domain::session::PromptImage;
use octarium_i18n::message::MessageId;
pub use octarium_ui_message::content::PreparedImage;

pub const MAX_IMAGES: usize = 12;
pub(crate) const MAX_BYTES: usize = 20 * 1024 * 1024;
pub(crate) const MAX_CLIPBOARD_RASTER_BYTES: usize = 64 * 1024 * 1024;

/// An explicit cancellation for a synchronous load. A cancelled load never
/// publishes a payload; callers may reuse the same token for a batch.
#[derive(Clone, Default)]
pub struct Cancellation(Arc<AtomicBool>);
impl Cancellation {
    pub fn cancel(&self) {
        self.0.store(true, Ordering::Release);
    }
    pub fn is_cancelled(&self) -> bool {
        self.0.load(Ordering::Acquire)
    }
}

#[derive(Clone)]
pub enum ImageSource {
    File(PathBuf),
    Clipboard(Vec<u8>),
    OversizedClipboard,
    Retained(PromptImage),
}

/// One validated attachment: the wire payload and its decoded preview.
pub struct LoadedImage {
    pub payload: PromptImage,
    pub preview: PreparedImage,
}

/// Validate and decode one attachment without cancellation.
pub fn load(source: ImageSource, name: String) -> Result<LoadedImage, MessageId> {
    load_cancellable(source, name, &Cancellation::default())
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

/// Cancellation is private job control, not a user-visible read error. Work
/// discards every cancelled result, including this short-circuit sentinel.
fn check_cancelled(cancelled: &Cancellation) -> Result<(), MessageId> {
    if cancelled.is_cancelled() {
        Err(MessageId::SessionImageReadFailed)
    } else {
        Ok(())
    }
}

pub fn load_cancellable(
    source: ImageSource,
    name: String,
    cancelled: &Cancellation,
) -> Result<LoadedImage, MessageId> {
    check_cancelled(cancelled)?;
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
    check_cancelled(cancelled)?;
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
    check_cancelled(cancelled)?;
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
    check_cancelled(cancelled)?;
    if u64::from(decoded.width()) * u64::from(decoded.height()) > 16 * 1024 * 1024 {
        return Err(MessageId::SessionImageTooLarge);
    }
    let (mime, gpui_format) = match format {
        image::ImageFormat::Png => ("image/png", gpui_kit::ImageFormat::Png),
        image::ImageFormat::Jpeg => ("image/jpeg", gpui_kit::ImageFormat::Jpeg),
        image::ImageFormat::WebP => ("image/webp", gpui_kit::ImageFormat::Webp),
        image::ImageFormat::Gif => ("image/gif", gpui_kit::ImageFormat::Gif),
        _ => {
            check_cancelled(cancelled)?;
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
    check_cancelled(cancelled)?;
    let payload = retained.unwrap_or_else(|| PromptImage {
        mime_type: mime.to_owned(),
        data: base64::engine::general_purpose::STANDARD
            .encode(&bytes)
            .into(),
        display_name: Some(name),
    });
    check_cancelled(cancelled)?;
    Ok(LoadedImage {
        payload,
        preview: PreparedImage::from_bytes(gpui_format, bytes),
    })
}

/// Every image-bearing entry of a paste/drop payload, bounded before decoding.
pub fn clipboard_sources(item: &ClipboardItem) -> Vec<ImageSource> {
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
