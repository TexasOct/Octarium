//! Native views only receive a freshly encoded, admitted, oriented static PNG.
use std::{io::Write, sync::Arc, time::Duration};

use base64::Engine as _;
use image::ImageEncoder as _;
use nsh_base::{button, dialog, theme};
use nsh_core::prelude::*;

use super::{Decoded, DecoderPermit, ImageRequest, Resolution, decode_admitted, metadata};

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

/// Build once inside a mounted NSH owner. `key` must be the stable attachment/
/// message identity; mount a new owner when replacing the immutable request.
/// The thumbnail button opens a native modal containing the full static image.
/// Neither source MIME nor source bytes are passed to native `image` directly.
pub fn mount(key: impl Into<String>, request: ImageRequest) -> AnyElement {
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
                .child(raster(request, Resolution::Thumbnail))
                .child(text("Open full image").text_color(move || theme().primary)),
        )
        .child(when(
            move || open.get(),
            move || {
                let close = move || {
                    open.set(false);
                    trigger.focus();
                };
                dialog()
                    .key(viewer_key.clone())
                    .close_on_escape(true)
                    .on_cancel(close)
                    .on_close(close)
                    .child(
                        view()
                            .flex_1()
                            .p_4()
                            .gap_3()
                            .bg(move || theme().background)
                            .child(
                                text(viewer_request.label().to_owned())
                                    .text_color(move || theme().foreground),
                            )
                            .child(action().on_press(close).child(text("Close image")))
                            .child(
                                scroll()
                                    .flex_1()
                                    .child(raster(viewer_request.clone(), Resolution::Full)),
                            ),
                    )
            },
        ))
        .into_element()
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
        .focus(|style| style.border_color(move || theme().ring))
        .active(|style| style.opacity(0.7))
}

#[cfg(test)]
mod tests;

fn raster(request: ImageRequest, resolution: Resolution) -> AnyElement {
    let state = signal_with(
        None::<Result<Arc<NativeRaster>, String>>,
        SignalEquals::Never,
    );
    let status = signal(String::from("Loading image…"));
    let fallback = format!(
        "{} · {} · {} encoded bytes",
        request.label(),
        request.mime(),
        request.bytes().len()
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
    view()
        .gap_2()
        .child(dynamic(move || {
            state.with(|result| match result {
                None => text("Loading image…").into_element(),
                Some(Err(error)) => text(format!("Image unavailable: {error}"))
                    .text_color(move || theme().destructive)
                    .into_element(),
                Some(Ok(raster)) => {
                    // Capture the lease in the mounted image event listener, not
                    // a global asset cache or the transcript's source DTO.
                    let lease = raster.clone();
                    let edge = if matches!(resolution, Resolution::Thumbnail) {
                        512.
                    } else {
                        1024.
                    };
                    let scale = (edge / raster.width.max(raster.height) as f32).min(1.);
                    image(raster.uri.clone())
                        .w(px(raster.width as f32 * scale))
                        .h(px(raster.height as f32 * scale))
                        .object_fit(ResizeMode::Contain)
                        .on_load(
                            move |_: &nsh_core::Size<nsh_core::geometry::DevicePixels>| {
                                let _ = &lease;
                                status.set(String::new());
                            },
                        )
                        .on_error(move |error: &str| {
                            status.set(format!("Native image unavailable: {error}"));
                        })
                        .into_element()
                }
            })
        }))
        .child(text(move || {
            state.with(|result| match result {
                Some(Err(_)) => String::new(),
                _ => status.get(),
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
