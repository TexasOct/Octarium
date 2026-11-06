//! Octarium's stable theme identities and Quiet desktop design tokens.
//!
//! GPUI Kit owns component styling and active light/dark configuration. This
//! module owns palette identity, Material role mapping, the fixed spacing,
//! shape, typography, elevation, and state-layer scales used by the app, and the
//! product icon family the application installs at its executable boundary.

mod apply;
pub mod fonts;
pub mod icons;
mod palette;
mod preset;

pub use apply::{AppearancePreference, apply_theme, effective_mode, register_themes};
use gpui_kit::{App, Hsla, Pixels, component::Theme, rgb};
pub use palette::{ThemeColorsWire, ThemeConfigWire, ThemeSetWire, theme_set_wire};
pub use preset::{ThemePreset, ThemePresetExt};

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

/// Quiet containment roles; existing pixel tokens remain compatible with callers.
pub mod shape {
    use gpui_kit::{Pixels, px};
    pub const BADGE: Pixels = px(4.0);
    pub const ROW: Pixels = px(6.0);
    pub const CONTROL: Pixels = ROW;
    /// Shared Input/Textarea recipe and composer frame.
    pub const INPUT: Pixels = px(10.0);
    /// Message surface; kept separate from fields for downstream message recipes.
    pub const MESSAGE: Pixels = px(10.0);
    pub const SURFACE: Pixels = MESSAGE;
    pub const PREVIEW_TILE: Pixels = px(12.0);
    /// Legacy panel geometry retained for existing workspace consumers.
    pub const PANEL: Pixels = px(8.0);
    pub const OVERLAY: Pixels = CONTROL;
    pub const APPEARANCE_PANEL: Pixels = PANEL;
    /// Native window and shared dialog silhouettes.
    pub const WINDOW: Pixels = px(12.0);
    pub const DIALOG: Pixels = WINDOW;
    pub const MAJOR_SURFACE: Pixels = WINDOW;
    /// Inspector segmented tabs: concentric outer and inset control silhouettes.
    pub const SEGMENTED_CONTAINER: Pixels = PANEL;
    pub const SEGMENTED_ITEM: Pixels = px(5.0);
    pub const FULL: Pixels = px(9999.0);
}

#[derive(Clone, Copy, Debug)]
pub struct TypeToken {
    pub size: Pixels,
    pub line_height: Pixels,
}

/// Fixed desktop typography; weights are applied with GPUI style methods.
pub mod typography {
    use gpui_kit::px;

    use super::TypeToken;

    /// The product's default Root rem. Document pixel roles resolve their zoom
    /// from this same anchor, preserving their default metrics at 14px UI size.
    pub const DEFAULT_INTERFACE_REM: gpui_kit::Pixels = px(14.);

    // Pinned Base InlineFlow wraps ordinary spans using isolated-character
    // widths. CoreText's system UI font can widen mixed CJK/Latin runs after
    // shaping; this body family passes the native containment regression.
    #[cfg(target_os = "macos")]
    pub const MARKDOWN_FONT_FAMILY: &str = "Helvetica Neue";
    #[cfg(not(target_os = "macos"))]
    pub const MARKDOWN_FONT_FAMILY: &str = ".SystemUIFont";

    /// Opt-in chrome typography. These roles scale with the interface rem,
    /// while document/body metrics remain unchanged for readable transcripts.
    #[derive(Clone, Copy, Debug)]
    pub struct InterfaceType {
        pub size: gpui_kit::Rems,
        pub line_height: gpui_kit::Rems,
    }
    pub const INTERFACE_PRIMARY: InterfaceType = InterfaceType {
        size: gpui_kit::rems(13. / 16.),
        line_height: gpui_kit::rems(20. / 16.),
    };
    pub const INTERFACE_SECONDARY: InterfaceType = InterfaceType {
        size: gpui_kit::rems(12. / 16.),
        line_height: gpui_kit::rems(18. / 16.),
    };
    pub const INTERFACE_TITLE: InterfaceType = InterfaceType {
        size: gpui_kit::rems(14. / 16.),
        line_height: gpui_kit::rems(20. / 16.),
    };
    /// Standalone page heading: 20/28 at the default interface rem.
    pub const PAGE_TITLE: InterfaceType = InterfaceType {
        size: gpui_kit::rems(20. / 14.),
        line_height: gpui_kit::rems(28. / 14.),
    };
    pub const INTERFACE_CONTROL_HEIGHT: gpui_kit::Rems = gpui_kit::rems(1.75);
    pub const INTERFACE_ICON: gpui_kit::Rems = gpui_kit::rems(1.);

    /// Navigation, Dock and inspector chrome opt into this larger tier. Keep
    /// composer and transcript consumers on their existing interface roles.
    pub const CHROME_PRIMARY: InterfaceType = InterfaceType {
        size: gpui_kit::rems(1.),
        line_height: gpui_kit::rems(1.5),
    };
    /// Dock and drawer tabs keep the larger control frame with a quieter title.
    pub const DOCK_TITLE: InterfaceType = InterfaceType {
        size: gpui_kit::rems(13. / 14.),
        line_height: CHROME_PRIMARY.line_height,
    };
    /// File identities use 13/20 at the default 14px rem, one step below body.
    pub const FILE_TREE_LABEL: InterfaceType = InterfaceType {
        size: gpui_kit::rems(13. / 14.),
        line_height: gpui_kit::rems(20. / 14.),
    };
    pub const CHROME_SECONDARY: InterfaceType = InterfaceType {
        size: gpui_kit::rems(12. / 14.),
        line_height: gpui_kit::rems(18. / 14.),
    };
    pub const CHROME_CONTROL_HEIGHT: gpui_kit::Rems = gpui_kit::rems(2.25);
    pub const CHROME_ICON: gpui_kit::Rems = gpui_kit::rems(1.25);
    pub const NAVIGATION_ROW_HEIGHT: gpui_kit::Rems = gpui_kit::rems(2.5);

    /// Quiet navigation has its own smaller glyph/type tier; Dock and drawer
    /// controls deliberately keep their existing chrome sizes.
    pub const NAVIGATION_LABEL: InterfaceType = InterfaceType {
        size: gpui_kit::rems(13. / 14.),
        line_height: gpui_kit::rems(20. / 14.),
    };
    pub const NAVIGATION_HEADING: InterfaceType = CHROME_SECONDARY;
    pub const NAVIGATION_ICON: gpui_kit::Rems = gpui_kit::rems(1.);
    pub const NAVIGATION_CONTROL: gpui_kit::Rems = gpui_kit::rems(1.75);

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
    /// Opaque neutral fill that separates user messages from the transcript.
    pub question_surface: Hsla,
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
    /// Neutral selected fill for Dock tabs and nested inspector choices.
    /// This is not the accent selection container used by navigation/list rows.
    pub fn raised(cx: &App) -> Hsla {
        Theme::global(cx).tab_active
    }

    pub fn current(cx: &App) -> Self {
        Self::from_theme(Theme::global(cx))
    }

    fn from_theme(theme: &Theme) -> Self {
        Self {
            outer_canvas: theme.background,
            surface: theme.colors.list,
            surface_container_low: theme.sidebar,
            surface_container: theme.muted,
            surface_container_high: theme.popover,
            question_surface: theme.colors.list.alpha(1.).blend(theme.foreground.alpha(
                if theme.colors.list.l < theme.foreground.l {
                    0.16
                } else {
                    0.12
                },
            )),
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
            info_container: theme.colors.list.blend(theme.info.alpha(0.14)),
            warning_container: theme.colors.list.blend(theme.warning.alpha(0.14)),
            error_container: theme.colors.list.blend(theme.danger.alpha(0.14)),
            hover: theme.list_hover,
            focus: theme.ring,
            preview_light_canvas: rgb(0xE5E9EF).into(),
            preview_light_surface: rgb(0xFAFBFC).into(),
            preview_dark_canvas: rgb(0x121418).into(),
            preview_dark_surface: rgb(0x1A1D22).into(),
        }
    }
}
