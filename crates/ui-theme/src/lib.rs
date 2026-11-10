//! Shared product design roles and toolkit-independent values.
//!
//! [`design`] is the Modern contract the NSH entry consumes. [`quiet`], [`fonts`]
//! and [`icons`] hold the data and measured constraints the retired GPUI
//! renderer used to own, in neutral form: no framework type, no reactive state,
//! no serialization and no renderer call. Spacing, shape, sizing and type below
//! are logical-pixel and root-rem numbers for the same reason.
//!
//! This crate takes no UI framework dependency. Application state, persisted
//! appearance choices and business policy stay in their owners; a renderer
//! adapter maps these values into its own types.

pub mod design;
pub mod fonts;
pub mod icons;
pub mod quiet;

/// Compact spacing on a 4 px base grid. Logical pixels.
pub mod spacing {
    pub const XS: f32 = 4.0;
    pub const SM: f32 = 8.0;
    pub const MD: f32 = 12.0;
    pub const LG: f32 = 16.0;
    pub const XL: f32 = 24.0;
    pub const XXL: f32 = 32.0;
}

/// Stable control dimensions shared by compact work surfaces. Logical pixels.
pub mod sizing {
    /// Existing full-size value selector frame; compact consumers may override it.
    pub const VALUE_CONTROL_HEIGHT: f32 = 40.0;
    /// Dock tabs retain their own density, distinct from compact sidebar tabs.
    pub const DOCK_TAB_HEIGHT: f32 = 32.0;
    pub const DOCK_TAB_MAX_WIDTH: f32 = 240.0;
    pub const APPEARANCE_PREVIEW_HEIGHT: f32 = 108.0;
    pub const APPEARANCE_PREVIEW_SCENE_HEIGHT: f32 = 64.0;
    pub const SETTINGS_WIDTH: f32 = 920.0;
    pub const SETTINGS_HEIGHT: f32 = 800.0;
    pub const SETTINGS_APPEARANCE_SAMPLE_HEIGHT: f32 = 240.0;
    pub const SETTINGS_SYNTAX_SAMPLE_HEIGHT: f32 = 320.0;
    pub const SWATCH_SAMPLE: f32 = 28.0;
    pub const TEXTAREA_HEIGHT: f32 = 92.0;
    pub const SESSION_CONTENT_MAX_WIDTH: f32 = 760.0;
    /// Outer gutter the stream and the composer each apply to their pane region
    /// on both sides, before the column [`session_content_width`] resolves is
    /// centred inside them. It is the one expression both regions share, so the
    /// transcript's containing block and the input frame keep equal edges.
    pub const CONTENT_GUTTER: f32 = super::spacing::LG;
    /// The stream's inset from the shared content box on both sides, and the
    /// text inset the composer's frame resolves through its own layout. A stream
    /// body and the draft start at the same place instead of the stream running
    /// flush to the box the composer draws.
    pub const STREAM_CONTENT_INSET: f32 = super::spacing::LG;

    /// Content width for an available pane width: centred column capped at
    /// [`SESSION_CONTENT_MAX_WIDTH`] with one [`CONTENT_GUTTER`] on each side.
    pub fn session_content_width(available: f32) -> f32 {
        (available - CONTENT_GUTTER * 2.0).clamp(0.0, SESSION_CONTENT_MAX_WIDTH)
    }

    /// Vertical space a pane title row occupies: one compact control row plus the
    /// `spacing::SM` step above it. Every pane header renders this tall, and the
    /// file panel's heading uses it too, so the lists under them start at the same
    /// y. The chrome regression `file_panel_heading_matches_the_pane_title_row`
    /// compares a renderer's measured header against this value, so change both.
    pub const PANE_HEADER_HEIGHT: f32 = 40.0;
}

/// Quiet containment radii. Logical pixels.
pub mod shape {
    pub const BADGE: f32 = 4.0;
    pub const ROW: f32 = 6.0;
    pub const CONTROL: f32 = ROW;
    /// Shared Input/Textarea recipe and composer frame.
    pub const INPUT: f32 = 10.0;
    /// Message surface; kept separate from fields for downstream message recipes.
    pub const MESSAGE: f32 = 10.0;
    pub const SURFACE: f32 = MESSAGE;
    pub const PREVIEW_TILE: f32 = 12.0;
    /// Legacy panel geometry retained for existing workspace consumers.
    pub const PANEL: f32 = 8.0;
    pub const OVERLAY: f32 = CONTROL;
    pub const APPEARANCE_PANEL: f32 = PANEL;
    /// Native window and shared dialog silhouettes.
    pub const WINDOW: f32 = 12.0;
    pub const DIALOG: f32 = WINDOW;
    pub const MAJOR_SURFACE: f32 = WINDOW;
    /// Inspector segmented tabs: concentric outer and inset control silhouettes.
    pub const SEGMENTED_CONTAINER: f32 = PANEL;
    pub const SEGMENTED_ITEM: f32 = 5.0;
    pub const FULL: f32 = 9999.0;
}

/// A resolved type role. Sizes and line heights are logical pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TypeToken {
    pub size: f32,
    pub line_height: f32,
}

/// A chrome type role expressed in root-rem multiples, so it scales with the
/// interface rem while document roles keep their pixel metrics.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct InterfaceType {
    pub size_rem: f32,
    pub line_height_rem: f32,
}

/// Fixed desktop typography; weights belong to the renderer adapter.
pub mod typography {
    use super::{InterfaceType, TypeToken};

    /// The product's default root rem in logical pixels. Document pixel roles
    /// resolve their zoom from this same anchor, preserving their default
    /// metrics at the 14 px interface size.
    pub const DEFAULT_INTERFACE_REM: f32 = 14.0;

    /// The family editing and Markdown text share so wrapping and paint agree;
    /// see [`crate::fonts::reading_family_for`].
    pub const MARKDOWN_FONT_FAMILY: &str = if cfg!(target_os = "macos") {
        crate::fonts::MACOS_READING_FAMILY
    } else {
        crate::fonts::SYSTEM_UI_DEFAULT
    };

    /// Opt-in chrome typography. These roles scale with the interface rem,
    /// while document/body metrics remain unchanged for readable transcripts.
    pub const INTERFACE_PRIMARY: InterfaceType = InterfaceType {
        size_rem: 13. / 16.,
        line_height_rem: 20. / 16.,
    };
    pub const INTERFACE_SECONDARY: InterfaceType = InterfaceType {
        size_rem: 12. / 16.,
        line_height_rem: 18. / 16.,
    };
    pub const INTERFACE_TITLE: InterfaceType = InterfaceType {
        size_rem: 14. / 16.,
        line_height_rem: 20. / 16.,
    };
    /// Standalone page heading: 20/28 at the default interface rem.
    pub const PAGE_TITLE: InterfaceType = InterfaceType {
        size_rem: 20. / 14.,
        line_height_rem: 28. / 14.,
    };
    pub const INTERFACE_CONTROL_HEIGHT_REM: f32 = 1.75;
    pub const INTERFACE_ICON_REM: f32 = 1.;

    /// Navigation, Dock and inspector chrome opt into this larger tier. Keep
    /// composer and transcript consumers on their existing interface roles.
    pub const CHROME_PRIMARY: InterfaceType = InterfaceType {
        size_rem: 1.,
        line_height_rem: 1.5,
    };
    /// Dock and drawer tabs keep the larger control frame with a quieter title.
    pub const DOCK_TITLE: InterfaceType = InterfaceType {
        size_rem: 13. / 14.,
        line_height_rem: CHROME_PRIMARY.line_height_rem,
    };
    /// File identities use 13/20 at the default 14 px rem, one step below body.
    pub const FILE_TREE_LABEL: InterfaceType = InterfaceType {
        size_rem: 13. / 14.,
        line_height_rem: 20. / 14.,
    };
    pub const CHROME_SECONDARY: InterfaceType = InterfaceType {
        size_rem: 12. / 14.,
        line_height_rem: 18. / 14.,
    };
    pub const CHROME_CONTROL_HEIGHT_REM: f32 = 2.25;
    pub const CHROME_ICON_REM: f32 = 1.25;
    pub const NAVIGATION_ROW_HEIGHT_REM: f32 = 2.5;

    /// Quiet navigation has its own smaller glyph/type tier; Dock and drawer
    /// controls deliberately keep their existing chrome sizes.
    pub const NAVIGATION_LABEL: InterfaceType = InterfaceType {
        size_rem: 13. / 14.,
        line_height_rem: 20. / 14.,
    };
    pub const NAVIGATION_HEADING: InterfaceType = CHROME_SECONDARY;
    pub const NAVIGATION_ICON_REM: f32 = 1.;
    pub const NAVIGATION_CONTROL_REM: f32 = 1.75;

    pub const LABEL_SMALL: TypeToken = TypeToken {
        size: 11.0,
        line_height: 16.0,
    };
    pub const LABEL_MEDIUM: TypeToken = TypeToken {
        size: 12.0,
        line_height: 16.0,
    };
    /// Settings field names, distinct from the smaller supporting labels.
    pub const FIELD_LABEL: TypeToken = TypeToken {
        size: 13.0,
        line_height: 16.0,
    };
    pub const BODY_SMALL: TypeToken = TypeToken {
        size: 12.0,
        line_height: 18.0,
    };
    pub const BODY_MEDIUM: TypeToken = TypeToken {
        size: 14.0,
        line_height: 20.0,
    };
    pub const TITLE_SMALL: TypeToken = TypeToken {
        size: 14.0,
        line_height: 20.0,
    };
    pub const TITLE_MEDIUM: TypeToken = TypeToken {
        size: 16.0,
        line_height: 24.0,
    };
}

#[cfg(test)]
mod tests {
    use super::{sizing, spacing, typography};

    #[test]
    fn spacing_stays_on_the_four_pixel_grid() {
        for step in [
            spacing::XS,
            spacing::SM,
            spacing::MD,
            spacing::LG,
            spacing::XL,
            spacing::XXL,
        ] {
            assert_eq!(step % 4.0, 0.0, "{step} left the 4 px grid");
        }
    }

    #[test]
    fn content_width_keeps_the_reading_cap_and_gutters() {
        assert_eq!(sizing::session_content_width(1920.0), 760.0);
        assert_eq!(sizing::session_content_width(500.0), 500.0 - 32.0);
        assert_eq!(sizing::session_content_width(20.0), 0.0);
    }

    #[test]
    fn type_roles_keep_size_and_line_height_consistent() {
        for role in [
            typography::LABEL_SMALL,
            typography::LABEL_MEDIUM,
            typography::FIELD_LABEL,
            typography::BODY_SMALL,
            typography::BODY_MEDIUM,
            typography::TITLE_SMALL,
            typography::TITLE_MEDIUM,
        ] {
            assert!(
                role.line_height >= role.size,
                "{role:?} has cramped leading"
            );
        }
        for chrome in [
            typography::INTERFACE_PRIMARY,
            typography::INTERFACE_SECONDARY,
            typography::INTERFACE_TITLE,
            typography::PAGE_TITLE,
            typography::CHROME_PRIMARY,
            typography::DOCK_TITLE,
            typography::CHROME_SECONDARY,
        ] {
            assert!(
                chrome.line_height_rem >= chrome.size_rem,
                "{chrome:?} has cramped leading"
            );
        }
    }
}
