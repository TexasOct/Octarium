//! Native views only receive a freshly encoded, admitted, oriented static PNG.
use std::{io::Write, sync::Arc, time::Duration};

use base64::Engine as _;
use image::ImageEncoder as _;
use nsh_base::{button, dialog, theme};
use nsh_core::prelude::*;
use octarium_ui_theme::style::{self, dimension, shape, surface};

use super::{Decoded, DecoderPermit, ImageRequest, Resolution, decode_admitted, metadata};

mod viewer;
pub use viewer::{ImageOverlayHost, mount_viewer};

struct NativeRaster {
    uri: SharedString,
    width: u32,
    height: u32,
    metadata: String,
    // Keep the resident-pixel lease until this mounted image is removed, even
    // though our RGBA allocation is gone once PNG encoding finishes.
    _reservation: super::Reservation,
}

// Fail explicitly rather than allowing PNG or base64 transport to grow without
// bound. This is separate from the original 32 MiB source-admission limit.
const MAX_NATIVE_PNG_BYTES: usize = 80 * 1024 * 1024;
struct BoundedPng(Vec<u8>);
impl Write for BoundedPng {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        if bytes.len() > MAX_NATIVE_PNG_BYTES.saturating_sub(self.0.len()) {
            return Err(std::io::Error::other(
                "Native image PNG exceeds transport limit",
            ));
        }
        self.0.extend_from_slice(bytes);
        Ok(bytes.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

fn encode(decoded: Decoded) -> Result<NativeRaster, String> {
    let mut png = BoundedPng(Vec::new());
    image::codecs::png::PngEncoder::new(&mut png)
        .write_image(
            &decoded.pixels,
            decoded.width,
            decoded.height,
            image::ExtendedColorType::Rgba8,
        )
        .map_err(|error| error.to_string())?;
    let mut uri = String::from("data:image/png;base64,");
    base64::engine::general_purpose::STANDARD.encode_string(&png.0, &mut uri);
    Ok(NativeRaster {
        uri: uri.into(),
        width: decoded.width,
        height: decoded.height,
        metadata: metadata(decoded.width, decoded.height, decoded.bytes, decoded.format),
        _reservation: decoded.reservation,
    })
}

/// Caller-localized labels for image triggers and the shared viewer. Keeping these
/// at the boundary avoids coupling this rendering primitive to an app catalog.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ImageLabels {
    pub open: String,
    pub preview: String,
    pub copy: String,
    pub close: String,
    pub loading: String,
    pub unavailable: String,
    pub zoom_in: String,
    pub zoom_out: String,
    pub fit: String,
    pub actual_size: String,
    pub controls_hint: String,
}

impl Default for ImageLabels {
    fn default() -> Self {
        Self {
            open: "Open image".into(),
            preview: "Image preview".into(),
            copy: "Copy image".into(),
            close: "Close image".into(),
            loading: "Loading image…".into(),
            unavailable: "Image unavailable".into(),
            zoom_in: "Zoom in".into(),
            zoom_out: "Zoom out".into(),
            fit: "Fit".into(),
            actual_size: "Actual size (100%)".into(),
            controls_hint:
                "Scroll to zoom · Drag to pan · + / − zoom · 0 fit · 1 actual size · Esc close"
                    .into(),
        }
    }
}

#[derive(Clone, PartialEq)]
enum NativeStatus {
    Loading,
    Ready,
    Failed(String),
}

/// Build once inside a mounted NSH owner. `key` must be the stable attachment/
/// message identity; mount a new owner when replacing the immutable request.
/// The thumbnail button opens a native modal containing the full static image.
/// Neither source MIME nor source bytes are passed to native `image` directly.
pub fn mount(key: impl Into<String>, request: ImageRequest) -> AnyElement {
    mount_with_labels(key, request, ImageLabels::default)
}

/// The expanded thumbnail presentation with caller-localized viewer controls.
pub fn mount_with_labels(
    key: impl Into<String>,
    request: ImageRequest,
    labels: impl IntoReactive<ImageLabels>,
) -> AnyElement {
    let labels = labels.into_reactive();
    let labels = computed(move || labels.get());
    let key = key.into();
    let open = signal(false);
    let trigger = element_ref();
    let viewer_request = request.clone();
    let viewer_key = format!("{key}-viewer");
    let label = request.label().to_owned();
    view()
        .key(key)
        .gap_2()
        .child(text(label).text_color(move || theme().foreground))
        .child(
            action()
                .element_ref(&trigger)
                .on_press(move || open.set(true))
                .child(raster(request, Resolution::Thumbnail, labels))
                .child(text(move || labels.get().open).text_color(move || theme().primary)),
        )
        .child(when(
            move || open.get(),
            move || {
                let close = move || {
                    open.set(false);
                    trigger.focus();
                };
                mount_viewer(viewer_key.clone(), viewer_request.clone(), labels, close)
            },
        ))
        .into_element()
}

/// A fixed square trigger using the same admitted thumbnail/full-image pipeline
/// as `mount`. Each occurrence needs its own owner/key.
pub fn mount_compact(
    key: impl Into<String>,
    request: ImageRequest,
    edge: f32,
    labels: impl IntoReactive<ImageLabels>,
) -> AnyElement {
    mount_thumbnail(key, request, edge, None, labels)
}

/// Fit the entire thumbnail inside a bounded, aspect-aware transcript tile.
pub fn mount_transcript_thumbnail(
    key: impl Into<String>,
    request: ImageRequest,
    edge: f32,
    available: ReadSignal<Option<f32>>,
    labels: impl IntoReactive<ImageLabels>,
) -> AnyElement {
    mount_thumbnail(key, request, edge, Some(available), labels)
}

fn mount_thumbnail(
    key: impl Into<String>,
    request: ImageRequest,
    edge: f32,
    available: Option<ReadSignal<Option<f32>>>,
    labels: impl IntoReactive<ImageLabels>,
) -> AnyElement {
    assert!(edge.is_finite() && edge > 0.0);
    let labels = labels.into_reactive();
    let labels = computed(move || labels.get());
    let key = key.into();
    let open = signal(false);
    let trigger = element_ref();
    let name = request.label().to_owned();
    let viewer_request = request.clone();
    let transcript = available.is_some();
    let (preview, diagnostic, size) = compact_thumbnail(request, edge, available, labels);
    let display_name = computed(move || {
        if name.is_empty() {
            labels.get().preview
        } else {
            name.clone()
        }
    });
    view()
        .key(key.clone())
        .w(move || px(size.get().0))
        .h(move || px(size.get().1))
        .flex_shrink(0.0)
        .child(
            action()
                .key(format!("{key}-trigger"))
                .element_ref(&trigger)
                .on_press(move || open.set(true))
                .w_full()
                .h_full()
                .p_0()
                .min_w(px(0.0))
                .style_when(
                    move || transcript,
                    |s| {
                        s.rounded(px(shape::MEDIA))
                            .border_color(style::neutral(surface::MEDIA_EDGE))
                    },
                )
                .accessibility_label(move || {
                    Some(
                        format!(
                            "{} · {} · {}",
                            labels.get().open,
                            display_name.get(),
                            diagnostic()
                        )
                        .into(),
                    )
                })
                .child(preview),
        )
        .child(when(
            move || open.get(),
            move || {
                let close = move || {
                    open.set(false);
                    trigger.focus();
                };
                mount_viewer(
                    format!("{key}-viewer"),
                    viewer_request.clone(),
                    labels,
                    close,
                )
            },
        ))
        .into_element()
}

/// Passive thumbnail for a caller that already owns the surrounding button.
pub fn compact_preview(request: ImageRequest, edge: f32, labels: Memo<ImageLabels>) -> AnyElement {
    compact_thumbnail(request, edge, None, labels).0
}

fn compact_thumbnail(
    request: ImageRequest,
    edge: f32,
    available: Option<ReadSignal<Option<f32>>>,
    labels: Memo<ImageLabels>,
) -> (
    AnyElement,
    impl Fn() -> String + Copy + 'static,
    Memo<(f32, f32)>,
) {
    let thumb = load(request, Resolution::Thumbnail);
    let transcript = available.is_some();
    let size = computed(move || {
        let Some(available) = available else {
            return (edge, edge);
        };
        let width = available.get().unwrap_or(edge * 2.0).clamp(0.0, edge * 2.0);
        thumb.with(|result| match result {
            Some(Ok(raster)) => transcript_tile_size(edge, width, raster.width, raster.height),
            _ => (width.min(edge), edge),
        })
    });
    let native_status = signal(NativeStatus::Loading);
    let diagnostic = move || {
        thumb.with(|result| match result {
            None => labels.get().loading,
            Some(Err(error)) => format!("{}: {error}", labels.get().unavailable),
            Some(Ok(_)) => match native_status.get() {
                NativeStatus::Loading => labels.get().loading,
                NativeStatus::Ready => String::new(),
                NativeStatus::Failed(error) => format!("{}: {error}", labels.get().unavailable),
            },
        })
    };
    let preview = view()
        .w_full()
        .h_full()
        .min_w(px(0.0))
        .relative()
        .items_center()
        .justify_center()
        .overflow_hidden()
        .rounded(move || {
            if transcript {
                px(shape::MEDIA)
            } else {
                theme().radius
            }
        })
        .child(dynamic(move || {
            thumb.with(|result| match result {
                Some(Ok(raster)) => native_image(raster, size, native_status, transcript),
                _ => text(diagnostic())
                    .text_sm()
                    .number_of_lines(3u32)
                    .into_element(),
            })
        }))
        .child(
            text(diagnostic)
                .absolute()
                .w_full()
                .text_sm()
                .number_of_lines(3u32)
                .text_color(move || theme().destructive)
                .style_when(
                    move || {
                        thumb.with(|result| !matches!(result, Some(Ok(_))))
                            || matches!(native_status.get(), NativeStatus::Ready)
                    },
                    |s| s.hidden(),
                ),
        )
        .into_element();
    (preview, diagnostic, size)
}

fn transcript_tile_size(edge: f32, width: f32, raster_w: u32, raster_h: u32) -> (f32, f32) {
    // Keep a generous button target even for panoramas and skinny portraits.
    let target = edge * 0.625;
    let fit = (width / raster_w as f32).min(edge / raster_h as f32);
    (
        (raster_w as f32 * fit).max(target).min(width),
        (raster_h as f32 * fit).max(target),
    )
}

// Local image controls have one presentation owner, with semantic NSH button
// behavior and theme-derived pointer, keyboard-focus and pressed feedback.
fn action() -> nsh_base::ButtonElement {
    button()
        .p_2()
        .border_1()
        .border_color(move || theme().border)
        .rounded(move || theme().radius)
        .bg(move || theme().background)
        .text_color(move || theme().foreground)
        .hover(|style| style.bg(move || theme().accent))
        .active(|style| style.opacity(0.7))
}

#[cfg(test)]
mod tests;

fn load(
    request: ImageRequest,
    resolution: Resolution,
) -> Signal<Option<Result<Arc<NativeRaster>, String>>> {
    let state = signal_with(
        None::<Result<Arc<NativeRaster>, String>>,
        SignalEquals::Never,
    );
    // The effect and its task belong to this branch's owner. Closing the modal
    // or unmounting the row cancels a pending 50 ms permit wait and drops source.
    effect(move || {
        let request = request.clone();
        spawn(async move {
            #[cfg(not(target_arch = "wasm32"))]
            {
                let permit = loop {
                    if let Some(permit) = DecoderPermit::acquire() {
                        break permit;
                    }
                    timer(Duration::from_millis(50)).await;
                };
                let result = blocking(move || {
                    // Hold the global permit through PNG transport preparation,
                    // not only until the codec has returned its RGBA allocation.
                    let result =
                        decode_admitted(request.bytes(), resolution, &permit).and_then(encode);
                    drop(permit);
                    result
                })
                .await
                .map_err(|error| format!("Image worker failed: {error}"))
                .and_then(|result| result)
                .map(Arc::new);
                state.try_set(Some(result));
            }
            #[cfg(target_arch = "wasm32")]
            {
                let _ = (request, resolution);
                state.try_set(Some(Err(
                    "Image decoding requires a native background executor".into(),
                )));
            }
        });
    });
    state
}

fn native_image(
    raster: &Arc<NativeRaster>,
    size: Memo<(f32, f32)>,
    status: Signal<NativeStatus>,
    cover: bool,
) -> AnyElement {
    // The listener owns a separate Arc lease, even if the reactive state retires.
    let lease = raster.clone();
    let (w, h) = (raster.width as f32, raster.height as f32);
    let scale = move || {
        let (width, height) = size.get();
        ((width - 2.0).max(0.0) / w)
            .min((height - 2.0).max(0.0) / h)
            .min(1.)
    };
    image(raster.uri.clone())
        .w(move || {
            px(if cover {
                (size.get().0 - 2.0 * dimension::BORDER).max(0.0)
            } else {
                w * scale()
            })
        })
        .h(move || {
            px(if cover {
                (size.get().1 - 2.0 * dimension::BORDER).max(0.0)
            } else {
                h * scale()
            })
        })
        .object_fit(if cover {
            ResizeMode::Cover
        } else {
            ResizeMode::Contain
        })
        .on_load(
            move |_: &nsh_core::Size<nsh_core::geometry::DevicePixels>| {
                let _ = &lease;
                status.set(NativeStatus::Ready);
            },
        )
        .on_error(move |error: &str| status.set(NativeStatus::Failed(error.to_owned())))
        .into_element()
}

fn raster(request: ImageRequest, resolution: Resolution, labels: Memo<ImageLabels>) -> AnyElement {
    let status = signal(NativeStatus::Loading);
    let fallback = format!(
        "{} · {} · {} encoded bytes",
        request.label(),
        request.mime(),
        request.bytes().len()
    );
    let state = load(request, resolution);
    view()
        .gap_2()
        .child(dynamic(move || {
            state.with(|result| match result {
                None => text(move || labels.get().loading).into_element(),
                Some(Err(error)) => text(format!("{}: {error}", labels.get().unavailable))
                    .text_color(move || theme().destructive)
                    .into_element(),
                Some(Ok(raster)) => {
                    let edge = if matches!(resolution, Resolution::Thumbnail) {
                        512.
                    } else {
                        1024.
                    };
                    native_image(
                        raster,
                        computed(move || (edge + 2., edge + 2.)),
                        status,
                        false,
                    )
                }
            })
        }))
        .child(text(move || {
            state.with(|result| match result {
                Some(Err(_)) => String::new(),
                _ => match status.get() {
                    NativeStatus::Loading => labels.get().loading,
                    NativeStatus::Ready => String::new(),
                    NativeStatus::Failed(error) => format!("{}: {error}", labels.get().unavailable),
                },
            })
        }))
        .child(
            text(move || {
                state.with(|result| match result {
                    Some(Ok(raster)) => raster.metadata.clone(),
                    _ => fallback.clone(),
                })
            })
            .text_sm()
            .text_color(move || theme().muted_foreground),
        )
        .into_element()
}
