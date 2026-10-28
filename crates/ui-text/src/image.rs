//! Shared raster decoding and sizing. Call `decode` only on a background executor.
use std::{
    io::Cursor,
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
};

use gpui_kit::{App, ParentElement as _, Styled as _, StyledImage as _};

const MAX_ENCODED_BYTES: usize = 32 * 1024 * 1024;
const MAX_PIXELS: u64 = 16 * 1024 * 1024;
const MAX_DIMENSION: u32 = 32_768;

#[derive(Clone)]
#[non_exhaustive]
pub struct PreparedImage {
    pub image: Arc<gpui_kit::RenderImage>,
    pub width: u32,
    pub height: u32,
    pub bytes: usize,
    pub format: &'static str,
}

pub fn decode(bytes: &[u8]) -> Result<PreparedImage, String> {
    if bytes.len() > MAX_ENCODED_BYTES {
        return Err("Image exceeds the 32 MiB limit".into());
    }
    let format = image::guess_format(bytes).map_err(|e| e.to_string())?;
    if !matches!(
        format,
        image::ImageFormat::Png
            | image::ImageFormat::Jpeg
            | image::ImageFormat::WebP
            | image::ImageFormat::Gif
            | image::ImageFormat::Bmp
            | image::ImageFormat::Tiff
    ) {
        return Err("Unsupported image format".into());
    }
    let reader = || image::ImageReader::with_format(Cursor::new(bytes), format);
    let (width, height) = reader().into_dimensions().map_err(|e| e.to_string())?;
    if width == 0
        || height == 0
        || width > MAX_DIMENSION
        || height > MAX_DIMENSION
        || u64::from(width) * u64::from(height) > MAX_PIXELS
    {
        return Err("Image exceeds the 16 megapixel limit".into());
    }
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(MAX_DIMENSION);
    limits.max_image_height = Some(MAX_DIMENSION);
    limits.max_alloc = Some(128 * 1024 * 1024);
    let mut reader = reader();
    reader.limits(limits);
    // Static first frame only: never allocate an unbounded animation frame list.
    let mut pixels = reader.decode().map_err(|e| e.to_string())?.into_rgba8();
    for pixel in pixels.pixels_mut() {
        pixel.0.swap(0, 2);
    }
    Ok(PreparedImage {
        image: Arc::new(gpui_kit::RenderImage::new(vec![image::Frame::new(pixels)])),
        width,
        height,
        bytes: bytes.len(),
        format: format.to_mime_type(),
    })
}

impl PreparedImage {
    pub fn metadata(&self) -> String {
        format!(
            "{} × {} · {:.1} MiB · {}",
            self.width,
            self.height,
            self.bytes as f64 / (1024. * 1024.),
            self.format
        )
    }
    /// The wrapper owns responsive geometry; Contain preserves the raster when
    /// the height cap wins. Intrinsic pixels prevent upscaling tiny images.
    pub fn render_inline(&self) -> gpui_kit::Div {
        gpui_kit::div()
            .relative()
            .w_full()
            .min_w_0()
            .max_w(gpui_kit::px(self.width as f32)) // intrinsic raster boundary
            .aspect_ratio(self.width as f32 / self.height as f32)
            .max_h(gpui_kit::rems(32.))
            .child(
                gpui_kit::img(self.image.clone())
                    .absolute()
                    .size_full()
                    .object_fit(gpui_kit::ObjectFit::Contain),
            )
    }
}

type ReadImage = dyn Fn(&Path) -> Result<Arc<[u8]>, String> + Send + Sync;
/// An injected background-only byte reader. Identity prevents a cached result
/// from one workspace capability being adopted by another.
#[derive(Clone)]
pub struct ImageLoader {
    read: Arc<ReadImage>,
    identity: u64,
}
impl ImageLoader {
    pub fn new(read: impl Fn(&Path) -> Result<Arc<[u8]>, String> + Send + Sync + 'static) -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(1);
        let identity = NEXT
            .try_update(Ordering::Relaxed, Ordering::Relaxed, |id| id.checked_add(1))
            .expect("image loader identity exhausted");
        Self {
            read: Arc::new(read),
            identity,
        }
    }
    pub fn relative_to(&self, base: PathBuf) -> Self {
        let read = self.read.clone();
        Self::new(move |path| read(&base.join(path)))
    }
    /// The keyed lease owns decoded pixels and cancellation, not App's permanent
    /// asset cache. Dropping a document/visible block releases its decoded raster.
    pub fn load(
        &self,
        id: &str,
        path: &Path,
        window: &mut gpui_kit::Window,
        cx: &mut App,
    ) -> Option<Result<PreparedImage, String>> {
        let path = path.to_owned();
        let read = self.read.clone();
        let key = format!("{id}-image-{}-{}", self.identity, path.display());
        let state = window.use_keyed_state(key, cx, move |_, cx| {
            let read = cx
                .background_executor()
                .spawn(async move { decode(&read(&path)?) });
            let task = cx.spawn(async move |this, cx| {
                let result = read.await;
                let _ = this.update(cx, |this: &mut ImageLoad, cx| {
                    this.result = Some(result);
                    cx.notify();
                });
            });
            ImageLoad {
                result: None,
                _task: task,
            }
        });
        state.read(cx).result.clone()
    }
}
struct ImageLoad {
    result: Option<Result<PreparedImage, String>>,
    _task: gpui_kit::Task<()>,
}

#[cfg(test)]
pub(crate) mod tests;
