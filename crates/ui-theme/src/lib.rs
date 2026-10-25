//! MiniPi's Material 3 theme identity and compact desktop design tokens.
//!
//! GPUI Kit owns component styling and active light/dark configuration. This
//! module owns palette identity, Material role mapping, and the fixed spacing,
//! shape, typography, elevation, and state-layer scales used by the app.

mod apply;
pub mod fonts;
mod palette;
mod preset;

pub use apply::{AppearancePreference, apply_theme, effective_mode, register_themes};
pub use palette::{ThemeColorsWire, ThemeConfigWire, ThemeSetWire, theme_set_wire};
pub use preset::{ThemePreset, ThemePresetExt};

use gpui_kit::component::Theme;
use gpui_kit::{App, Hsla, Pixels, rgb};

/// Compact spacing on a 4 px base grid.
pub mod spacing {
    use gpui_kit::{Pixels, px};
    pub const XS: Pixels = px(4.0);
    pub const SM: Pixels = px(8.0);
    pub const MD: Pixels = px(12.0);
    pub const LG: Pixels = px(16.0);
    pub const XL: Pixels = px(24.0);
    pub const XXL: Pixels = px(32.0);
}

/// Stable control dimensions shared by compact work surfaces.
pub mod sizing {
    use gpui_kit::{Pixels, px};
    /// Existing full-size value selector frame; compact consumers may override it.
    pub const VALUE_CONTROL_HEIGHT: Pixels = px(40.0);
    /// Dock tabs retain their own density, distinct from compact sidebar tabs.
    pub const DOCK_TAB_HEIGHT: Pixels = px(32.0);
    pub const DOCK_TAB_MAX_WIDTH: Pixels = px(240.0);
    pub const APPEARANCE_PREVIEW_HEIGHT: Pixels = px(108.0);
    pub const APPEARANCE_PREVIEW_SCENE_HEIGHT: Pixels = px(64.0);
    pub const SETTINGS_WIDTH: Pixels = px(920.0);
    pub const SETTINGS_HEIGHT: Pixels = px(800.0);
    pub const SETTINGS_APPEARANCE_SAMPLE_HEIGHT: Pixels = px(240.0);
    pub const SETTINGS_SYNTAX_SAMPLE_HEIGHT: Pixels = px(320.0);
    pub const SWATCH_SAMPLE: Pixels = px(28.0);
    pub const TEXTAREA_HEIGHT: Pixels = px(92.0);
    pub const SESSION_CONTENT_MAX_WIDTH: Pixels = px(760.0);
    /// Outer gutter the stream and the composer each apply to their pane region
    /// on both sides, before the column that [`session_content_width`] resolves
    /// is centred inside them. It is the one expression both regions share, so
    /// the transcript's containing block and the input frame keep equal edges.
    pub const CONTENT_GUTTER: Pixels = super::spacing::LG;
    /// The stream's inset from the shared content box on both sides, and the
    /// text inset the composer's frame resolves through `layout`. A stream body
    /// and the draft start at the same place instead of the stream running
    /// flush to the box the composer draws.
    pub const STREAM_CONTENT_INSET: Pixels = super::spacing::LG;

    /// Centered, full-width content frame capped at `SESSION_CONTENT_MAX_WIDTH`.
    /// Each stream/composer region owns its outer `CONTENT_GUTTER`; this builder
    /// adds no padding. Text and padded surfaces resolve their own inner space.
    pub fn session_content_box() -> gpui_kit::Div {
        use gpui_kit::Styled as _;
        gpui_kit::div()
            .w_full()
            .max_w(SESSION_CONTENT_MAX_WIDTH)
            .mx_auto()
            .min_w_0()
    }

    pub fn session_content_width(available: Pixels) -> Pixels {
        (available - CONTENT_GUTTER * 2.0)
            .max(px(0.0))
            .min(SESSION_CONTENT_MAX_WIDTH)
    }
    /// Vertical space a pane title row occupies: one compact control row plus the
    /// `spacing::SM` step above it. Every pane header renders this tall, and the
    /// file panel's heading uses it too, so the lists under them start at the same
    /// y. The chrome test `file_panel_heading_matches_the_pane_title_row` compares
    /// this value against the measured header, so change both together.
    pub const PANE_HEADER_HEIGHT: Pixels = px(40.0);
}

/// Material shape roles adapted to dense desktop controls.
pub mod shape {
    use gpui_kit::{Pixels, px};
    pub const BADGE: Pixels = px(4.0);
    pub const ROW: Pixels = px(8.0);
    pub const CONTROL: Pixels = ROW;
    pub const SURFACE: Pixels = ROW;
    pub const PREVIEW_TILE: Pixels = px(12.0);
    // Workspace containers share the radius of their inset Dock controls.
    pub const PANEL: Pixels = CONTROL;
    pub const OVERLAY: Pixels = PANEL;
    pub const APPEARANCE_PANEL: Pixels = PANEL;
    pub const MAJOR_SURFACE: Pixels = PANEL;
    pub const FULL: Pixels = px(9999.0);
}

#[derive(Clone, Copy, Debug)]
pub struct TypeToken {
    pub size: Pixels,
    pub line_height: Pixels,
}

/// Fixed desktop typography; weights are applied with GPUI style methods.
pub mod typography {
    use super::TypeToken;
    use gpui_kit::px;

    // Pinned Base InlineFlow wraps ordinary spans using isolated-character
    // widths. CoreText's system UI font can widen mixed CJK/Latin runs after
    // shaping; this body family passes the native containment regression.
    #[cfg(target_os = "macos")]
    pub const MARKDOWN_FONT_FAMILY: &str = "Helvetica Neue";
    #[cfg(not(target_os = "macos"))]
    pub const MARKDOWN_FONT_FAMILY: &str = ".SystemUIFont";

    pub const LABEL_SMALL: TypeToken = TypeToken {
        size: px(11.0),
        line_height: px(16.0),
    };
    pub const LABEL_MEDIUM: TypeToken = TypeToken {
        size: px(12.0),
        line_height: px(16.0),
    };
    /// Settings field names, distinct from the smaller supporting labels.
    pub const FIELD_LABEL: TypeToken = TypeToken {
        size: px(13.0),
        line_height: px(16.0),
    };
    pub const BODY_SMALL: TypeToken = TypeToken {
        size: px(12.0),
        line_height: px(18.0),
    };
    pub const BODY_MEDIUM: TypeToken = TypeToken {
        size: px(14.0),
        line_height: px(20.0),
    };
    pub const TITLE_SMALL: TypeToken = TypeToken {
        size: px(14.0),
        line_height: px(20.0),
    };
    pub const TITLE_MEDIUM: TypeToken = TypeToken {
        size: px(16.0),
        line_height: px(24.0),
    };
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Elevation {
    Level0,
    Level1,
    Level2,
}

/// Material roles missing from GPUI Kit's direct component token surface.
#[derive(Clone, Copy, Debug)]
pub struct MaterialTokens {
    pub outer_canvas: Hsla,
    pub surface: Hsla,
    pub surface_container_low: Hsla,
    pub surface_container: Hsla,
    pub surface_container_high: Hsla,
    pub on_surface: Hsla,
    pub on_surface_variant: Hsla,
    pub outline: Hsla,
    pub outline_variant: Hsla,
    pub primary: Hsla,
    pub on_primary: Hsla,
    pub primary_container: Hsla,
    pub on_primary_container: Hsla,
    pub secondary: Hsla,
    pub tertiary: Hsla,
    pub success: Hsla,
    pub warning: Hsla,
    pub error: Hsla,
    pub info_container: Hsla,
    pub warning_container: Hsla,
    pub error_container: Hsla,
    pub hover: Hsla,
    pub focus: Hsla,
    pub preview_light_canvas: Hsla,
    pub preview_light_surface: Hsla,
    pub preview_dark_canvas: Hsla,
    pub preview_dark_surface: Hsla,
}

impl MaterialTokens {
    pub fn current(cx: &App) -> Self {
        let theme = Theme::global(cx);
        Self {
            outer_canvas: theme.background,
            surface: theme.colors.list,
            surface_container_low: theme.sidebar,
            surface_container: theme.colors.list,
            surface_container_high: theme.popover,
            on_surface: theme.foreground,
            on_surface_variant: theme.muted_foreground,
            outline: theme.border,
            outline_variant: theme.sidebar_border,
            primary: theme.primary,
            on_primary: theme.primary_foreground,
            primary_container: theme.accent,
            on_primary_container: theme.accent_foreground,
            secondary: theme.secondary,
            tertiary: theme.info,
            success: theme.success,
            warning: theme.warning,
            error: theme.danger,
            info_container: theme.info.alpha(0.14),
            warning_container: theme.warning.alpha(0.14),
            error_container: theme.danger.alpha(0.14),
            hover: theme.list_hover,
            focus: theme.ring,
            preview_light_canvas: rgb(0xE9EEEB).into(),
            preview_light_surface: rgb(0xFFFFFF).into(),
            preview_dark_canvas: rgb(0x090B0B).into(),
            preview_dark_surface: rgb(0x232825).into(),
        }
    }
}
