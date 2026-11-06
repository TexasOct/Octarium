//! Visible-image leases, not App's permanent asset cache.
//!
//! Original encoded bytes remain with the message/attachment. Only mounted
//! tiles retain decoded pixels. Full-resolution pixels are requested by the
//! viewer alone; releasing a lease also removes its GPU atlas entries.
use std::{
    io::Cursor,
    sync::{
        Arc, OnceLock,
        atomic::{AtomicUsize, Ordering},
    },
    time::Duration,
};

use gpui_kit::{App, Context, Image, ImageCacheError, ImageSource, RenderImage, Task, Window};
use image::ImageDecoder as _;

pub(crate) const MAX_ENCODED: usize = 32 * 1024 * 1024;
const MAX_PIXELS: u64 = 16 * 1024 * 1024;
const MAX_DIMENSION: u32 = 32_768;
const THUMBNAIL_EDGE: u32 = 512;
// Independent pools prevent history thumbnails from starving the viewer.
// This bounds retained CPU pixels, not codec scratch space or GPU allocations.
const RESIDENT_BUDGET: usize = 128 * 1024 * 1024;
const MAX_DECODERS: usize = 2;

#[derive(Clone, Copy, Debug)]
enum Resolution {
    Thumbnail,
    Full,
}

impl Resolution {
    fn reservation(self) -> usize {
        match self {
            Self::Thumbnail => THUMBNAIL_EDGE as usize * THUMBNAIL_EDGE as usize * 4,
            Self::Full => MAX_PIXELS as usize * 4,
        }
    }
}

struct Budget {
    bytes: AtomicUsize,
    decoders: AtomicUsize,
    limit: usize,
}

impl Budget {
    fn reserve(self: &Arc<Self>, bytes: usize) -> Option<Reservation> {
        self.bytes
            .try_update(Ordering::AcqRel, Ordering::Relaxed, |used| {
                used.checked_add(bytes).filter(|next| *next <= self.limit)
            })
            .ok()?;
        Some(Reservation {
            budget: self.clone(),
            bytes,
        })
    }

    fn decoder(self: &Arc<Self>) -> Option<DecoderPermit> {
        self.decoders
            .try_update(Ordering::AcqRel, Ordering::Relaxed, |used| {
                (used < MAX_DECODERS).then_some(used + 1)
            })
            .ok()?;
        Some(DecoderPermit(self.clone()))
    }
}

struct Reservation {
    budget: Arc<Budget>,
    bytes: usize,
}
impl Reservation {
    fn shrink(&mut self, bytes: usize) {
        assert!(bytes <= self.bytes);
        self.budget
            .bytes
            .fetch_sub(self.bytes - bytes, Ordering::AcqRel);
        self.bytes = bytes;
    }
}
impl Drop for Reservation {
    fn drop(&mut self) {
        self.budget.bytes.fetch_sub(self.bytes, Ordering::AcqRel);
    }
}
struct DecoderPermit(Arc<Budget>);
impl Drop for DecoderPermit {
    fn drop(&mut self) {
        self.0.decoders.fetch_sub(1, Ordering::AcqRel);
    }
}
fn budget(resolution: Resolution) -> Arc<Budget> {
    static THUMBNAILS: OnceLock<Arc<Budget>> = OnceLock::new();
    static VIEWERS: OnceLock<Arc<Budget>> = OnceLock::new();
    let pool = match resolution {
        Resolution::Thumbnail => &THUMBNAILS,
        Resolution::Full => &VIEWERS,
    };
    pool.get_or_init(|| {
        Arc::new(Budget {
            bytes: AtomicUsize::new(0),
            decoders: AtomicUsize::new(0),
            limit: RESIDENT_BUDGET,
        })
    })
    .clone()
}

struct Decoded {
    image: Arc<RenderImage>,
    _reservation: Reservation,
}
struct ImageLease {
    decoded: Option<Result<Decoded, String>>,
    _task: Task<()>,
}

impl ImageLease {
    fn new(source: Arc<Image>, resolution: Resolution, cx: &mut Context<Self>) -> Self {
        // Entity release occurs after its last mounted frame/reference. Defer
        // atlas cleanup until the currently updating window is back in App.
        cx.on_release(|lease, cx| {
            if let Some(Ok(decoded)) = lease.decoded.take() {
                cx.defer(move |cx| {
                    cx.drop_image(decoded.image.clone(), None);
                    drop(decoded);
                });
            }
        })
        .detach();
        let task = cx.spawn(async move |this, cx| {
            let pool = budget(resolution);
            let decoders = budget(Resolution::Thumbnail);
            let executor = cx.background_executor().clone();
            let permit = loop {
                if let Some(permit) = decoders.decoder() {
                    break permit;
                }
                // Waiting uses the executor timer, never blocks the UI or a
                // background worker. Unmounting cancels this pending request.
                executor.timer(Duration::from_millis(50)).await;
            };
            let decoded = executor
                .spawn(async move {
                    let _permit = permit;
                    // Probe and reserve the actual upper bound on the background
                    // executor. Budget exhaustion is a visible fallback, not an
                    // indefinitely spinning loader holding onto the whole queue.
                    let (_, width, height) = dimensions(source.bytes())?;
                    let bytes = (u64::from(width) * u64::from(height) * 4) as usize;
                    let bytes = bytes.min(resolution.reservation());
                    let reservation = pool
                        .reserve(bytes)
                        .ok_or_else(|| "Image memory budget exhausted".to_owned())?;
                    decode(source.bytes(), resolution, reservation)
                })
                .await;
            let _ = this.update(cx, |lease, cx| {
                lease.decoded = Some(decoded);
                cx.notify();
            });
        });
        Self {
            decoded: None,
            _task: task,
        }
    }
}

/// A bounded static thumbnail. The original bytes remain available for sending,
/// exact payload retention and the full-size viewer.
pub fn thumbnail(source: Arc<Image>) -> ImageSource {
    source_for(source, Resolution::Thumbnail)
}

pub(crate) fn full(source: Arc<Image>) -> ImageSource {
    source_for(source, Resolution::Full)
}

fn source_for(source: Arc<Image>, resolution: Resolution) -> ImageSource {
    ImageSource::from(move |window: &mut Window, cx: &mut App| {
        let key = format!(
            "octarium-raster-{}-{}-{resolution:?}",
            source.id(),
            source.format().mime_type()
        );
        let source = source.clone();
        let state = window.use_keyed_state(key, cx, move |_, cx| {
            ImageLease::new(source, resolution, cx)
        });
        state.read(cx).decoded.as_ref().map(|result| match result {
            Ok(decoded) => Ok(decoded.image.clone()),
            Err(error) => Err(ImageCacheError::Asset(error.clone().into())),
        })
    })
}

fn dimensions(bytes: &[u8]) -> Result<(image::ImageFormat, u32, u32), String> {
    if bytes.len() > MAX_ENCODED {
        return Err("Image exceeds the encoded byte limit".into());
    }
    let format = image::guess_format(bytes).map_err(|error| error.to_string())?;
    if !matches!(
        format,
        image::ImageFormat::Png
            | image::ImageFormat::Jpeg
            | image::ImageFormat::WebP
            | image::ImageFormat::Gif
            | image::ImageFormat::Bmp
            | image::ImageFormat::Tiff
    ) {
        return Err("Unsupported raster format".into());
    }
    let (width, height) = image::ImageReader::with_format(Cursor::new(bytes), format)
        .into_dimensions()
        .map_err(|error| error.to_string())?;
    if width == 0
        || height == 0
        || width > MAX_DIMENSION
        || height > MAX_DIMENSION
        || u64::from(width) * u64::from(height) > MAX_PIXELS
    {
        return Err("Image exceeds the decoded pixel limit".into());
    }
    Ok((format, width, height))
}

fn decode(
    bytes: &[u8],
    resolution: Resolution,
    mut reservation: Reservation,
) -> Result<Decoded, String> {
    let (format, _, _) = dimensions(bytes)?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(MAX_DIMENSION);
    limits.max_image_height = Some(MAX_DIMENSION);
    limits.max_alloc = Some(128 * 1024 * 1024);
    let mut reader = image::ImageReader::with_format(Cursor::new(bytes), format);
    reader.limits(limits);
    let mut decoder = reader.into_decoder().map_err(|error| error.to_string())?;
    let orientation = decoder.orientation().map_err(|error| error.to_string())?;
    // Decode one static frame, never collect an animation. The full source
    // raster is bounded above; thumbnail scaling does not eliminate that
    // temporary allocation, so decoding concurrency is bounded separately.
    let mut raster =
        image::DynamicImage::from_decoder(decoder).map_err(|error| error.to_string())?;
    raster.apply_orientation(orientation);
    if matches!(resolution, Resolution::Thumbnail)
        && (raster.width() > THUMBNAIL_EDGE || raster.height() > THUMBNAIL_EDGE)
    {
        raster = raster.thumbnail(THUMBNAIL_EDGE, THUMBNAIL_EDGE);
    }
    let mut pixels = raster.into_rgba8();
    reservation.shrink(pixels.as_raw().len());
    for pixel in pixels.pixels_mut() {
        pixel.0.swap(0, 2);
    }
    Ok(Decoded {
        image: Arc::new(RenderImage::new(vec![image::Frame::new(pixels)])),
        _reservation: reservation,
    })
}

#[cfg(test)]
mod tests;
