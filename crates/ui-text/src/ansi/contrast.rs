//! ANSI colors are payload data, but their raw terminal palette may be illegible
//! on a pane or nested payload surface. Correct only painted foregrounds; never
//! rewrite the parsed palette, visible bytes, or original-source Copy.
use gpui_kit::{App, Hsla, Rgba};
use octarium_ui_theme::MaterialTokens;

// Normal-sized text, including dim metadata, keeps the same readability floor.
// A small margin covers f32 color conversion and compositing round-off.
const MIN_CONTRAST: f64 = 4.51;

#[derive(Clone, Copy, PartialEq)]
pub(super) struct Appearance {
    pub(super) default: Hsla,
    surfaces: [Rgba; 6],
}

impl Appearance {
    pub(super) fn current(default: Hsla, cx: &App) -> Self {
        let tokens = MaterialTokens::current(cx);
        Self::new(
            default,
            [
                tokens.surface,
                tokens.surface_container_low,
                tokens.surface_container,
                tokens.surface_container_high,
                tokens.question_surface,
                tokens.outer_canvas,
            ],
        )
    }

    pub(super) fn new(default: Hsla, surfaces: [Hsla; 6]) -> Self {
        Self {
            default,
            // Product surfaces are opaque. Do not guess the leaf's inherited
            // background from its foreground or from the System appearance.
            surfaces: surfaces.map(|color| {
                let mut color = color.to_rgb();
                color.a = 1.;
                color
            }),
        }
    }

    fn contrast(&self, foreground: Rgba) -> f64 {
        self.surfaces
            .iter()
            .map(|background| {
                let a = luminance(background.blend(foreground));
                let b = luminance(*background);
                (a.max(b) + 0.05) / (a.min(b) + 0.05)
            })
            .fold(f64::INFINITY, f64::min)
    }

    pub(super) fn foreground(&self, color: Hsla, dim: bool) -> Hsla {
        let mut color = color.to_rgb();
        if dim {
            color.a *= 0.55;
        }
        if self.contrast(color) >= MIN_CONTRAST {
            return color.into();
        }
        let desired_alpha = color.a;
        color.a = 1.;
        if self.contrast(color) < MIN_CONTRAST {
            // Moving toward black/white keeps the RGB hue relationships. Pick
            // the smallest correction rather than replacing data colors with
            // semantic error/success tokens or a separate light/dark palette.
            let mut best = None;
            for level in [0., 1.] {
                let endpoint = Rgba {
                    r: level,
                    g: level,
                    b: level,
                    a: 1.,
                };
                if self.contrast(endpoint) < MIN_CONTRAST {
                    continue;
                }
                let mut low = 0.;
                let mut high = 1.;
                for _ in 0..24 {
                    let mid = (low + high) / 2.;
                    if self.contrast(mix(color, endpoint, mid)) >= MIN_CONTRAST {
                        high = mid;
                    } else {
                        low = mid;
                    }
                }
                if best.as_ref().is_none_or(|(amount, _)| high < *amount) {
                    best = Some((high, mix(color, endpoint, high)));
                }
            }
            color = best.map(|(_, color)| color).unwrap_or_else(|| {
                // Arbitrarily conflicting custom surfaces may have no shared
                // readable color. Use the better endpoint, not invisible text;
                // do not claim a contrast guarantee for such a custom theme.
                let black = Rgba {
                    r: 0.,
                    g: 0.,
                    b: 0.,
                    a: 1.,
                };
                let white = Rgba {
                    r: 1.,
                    g: 1.,
                    b: 1.,
                    a: 1.,
                };
                if self.contrast(white) > self.contrast(black) {
                    white
                } else {
                    black
                }
            });
        }
        // Dim is subordinate emphasis, not permission to make text unreadable.
        // Keep its requested opacity when possible; otherwise raise only as far
        // as necessary. RGB correction above is needed only if opaque fails.
        let mut low = desired_alpha;
        let mut high = 1.;
        for _ in 0..24 {
            let mid = (low + high) / 2.;
            let candidate = Rgba { a: mid, ..color };
            if self.contrast(candidate) >= MIN_CONTRAST {
                high = mid;
            } else {
                low = mid;
            }
        }
        Rgba { a: high, ..color }.into()
    }
}

fn mix(color: Rgba, endpoint: Rgba, amount: f32) -> Rgba {
    Rgba {
        r: color.r + (endpoint.r - color.r) * amount,
        g: color.g + (endpoint.g - color.g) * amount,
        b: color.b + (endpoint.b - color.b) * amount,
        a: 1.,
    }
}

fn luminance(color: Rgba) -> f64 {
    let linear = |value: f32| {
        let value = f64::from(value);
        if value <= 0.04045 {
            value / 12.92
        } else {
            ((value + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * linear(color.r) + 0.7152 * linear(color.g) + 0.0722 * linear(color.b)
}
