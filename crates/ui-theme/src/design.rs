//! Toolkit-independent Modern visual contract.
//!
//! Values come from the migration design and `docs/previews/modern.html`, not
//! framework defaults. RGB roles are opaque fallback colors; material alpha
//! applies only to background fills, never foreground subtrees. Native decoration,
//! application state, persisted appearance choices and layout selection are
//! deliberately outside this module. The GPUI compatibility palette is not
//! silently restyled by adding this contract.

/// A semantic light/dark pair, encoded as opaque 24-bit RGB.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[non_exhaustive]
pub struct ColorPair {
    pub light: u32,
    pub dark: u32,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[non_exhaustive]
pub enum ColorRole {
    Shell,
    Pane,
    Chrome,
    Inset,
    Raised,
    Hover,
    Text,
    Body,
    Muted,
    Quiet,
    Border,
    SoftBorder,
    InputBorder,
    Accent,
    OnAccent,
    Selection,
    SelectionBorder,
    Focus,
    Success,
    Warning,
    Danger,
    UserMessage,
    UserMessageBorder,
    Composer,
    ComposerBorder,
}

/// The preview's semantic palette, with no per-feature color literals.
pub const fn color(role: ColorRole) -> ColorPair {
    let (light, dark) = match role {
        ColorRole::Shell => (0xeeece7, 0x191b1c),
        ColorRole::Pane => (0xfcfbf7, 0x101214),
        ColorRole::Chrome => (0xf8f7f2, 0x1d2022),
        ColorRole::Inset => (0xf1efe8, 0x24282a),
        ColorRole::Raised => (0xe6e3da, 0x31363a),
        ColorRole::Hover => (0xebe8df, 0x272c2f),
        ColorRole::Text => (0x1d1e1b, 0xf0f1ef),
        ColorRole::Body => (0x3b3d38, 0xd6d9d7),
        ColorRole::Muted => (0x5f635c, 0xb2b7b4),
        ColorRole::Quiet => (0x666a63, 0xa3a9a6),
        ColorRole::Border => (0xd8d5ca, 0x3b4145),
        ColorRole::SoftBorder => (0xe6e3d9, 0x2a2f32),
        ColorRole::InputBorder => (0xc6c3b8, 0x555d61),
        ColorRole::Accent => (0x0a5ca8, 0x9bbfe0),
        ColorRole::OnAccent => (0xffffff, 0x14232c),
        ColorRole::Selection => (0xe8eef4, 0x273b46),
        ColorRole::SelectionBorder => (0xa9c2d8, 0x4f6a7c),
        ColorRole::Focus => (0x0a5ca8, 0x9bbfe0),
        ColorRole::Success => (0x1f6a3a, 0x9bc79d),
        ColorRole::Warning => (0x8a5a00, 0xe0b25a),
        ColorRole::Danger => (0xb03a30, 0xff9993),
        ColorRole::UserMessage => (0xf0ece1, 0x272b2e),
        ColorRole::UserMessageBorder => (0xe0dbcd, 0x3a4044),
        ColorRole::Composer => (0xfffefb, 0x1a1e20),
        ColorRole::ComposerBorder => (0xccc8bc, 0x3e4549),
    };
    ColorPair { light, dark }
}

/// Modern background tint over real native BehindWindow material. Accessibility
/// fallback is supplied by the app-local native material, underneath all fills.
pub mod material {
    pub const SHELL_TINT: f32 = 0.72;
    pub const PANE_LIGHT: f32 = 0.94;
    pub const PANE_DARK: f32 = 0.92;
}

pub mod space {
    pub const XXS: f32 = 2.0;
    pub const XS: f32 = 4.0;
    pub const SM: f32 = 8.0;
    pub const MD: f32 = 12.0;
    pub const LG: f32 = 16.0;
    pub const XL: f32 = 24.0;
    pub const XXL: f32 = 32.0;
    /// Named Modern panel separation, not another general spacing step.
    pub const PANE_GAP: f32 = 6.0;
}

pub mod shape {
    pub const CONTROL: f32 = 6.0;
    pub const INPUT: f32 = 10.0;
    pub const MESSAGE: f32 = 10.0;
    pub const PANE: f32 = 12.0;
    pub const CODE: f32 = 4.0;
}

/// Logical point metrics; choose size and line height together.
#[derive(Clone, Copy, Debug, PartialEq)]
#[non_exhaustive]
pub struct TypeRole {
    pub size: f32,
    pub line_height: f32,
}

pub mod typography {
    use super::TypeRole;

    pub const UI: TypeRole = TypeRole {
        size: 13.0,
        line_height: 20.0,
    };
    pub const SECONDARY: TypeRole = TypeRole {
        size: 11.0,
        line_height: 16.0,
    };
    pub const HEADING: TypeRole = TypeRole {
        size: 15.0,
        line_height: 22.0,
    };
    pub const TITLE: TypeRole = TypeRole {
        size: 17.0,
        line_height: 24.0,
    };
    pub const BODY: TypeRole = TypeRole {
        size: 15.0,
        line_height: 27.75,
    };
    pub const COMPACT_BODY: TypeRole = TypeRole {
        size: 16.0,
        line_height: 29.6,
    };
    pub const CODE: TypeRole = TypeRole {
        size: 13.0,
        line_height: 20.0,
    };
}

pub mod dimension {
    pub const BORDER: f32 = 1.0;
    pub const FOCUS_RING: f32 = 2.0;
    pub const CONTROL: f32 = 32.0;
    pub const TOUCH_CONTROL: f32 = 48.0;
    pub const WINDOW_HEADER: f32 = 41.0;
    pub const PANE_HEADER: f32 = 38.0;
    pub const READING_MAX: f32 = 760.0;
    pub const READING_INSET: f32 = 24.0;
    pub const COMPACT_INSET: f32 = 16.0;
    pub const NAVIGATION: f32 = 240.0;
    pub const MAIN_MIN: f32 = 480.0;
    pub const AUXILIARY_MIN: f32 = 280.0;
    pub const COMPOSER_MIN: f32 = 104.0;
    pub const COMPOSER_SHORT_MIN: f32 = 64.0;
    /// A readable native line plus the textarea's vertical inset. Long content
    /// remains scrollable rather than collapsing the input to zero height.
    pub const COMPOSER_LINE_MIN: f32 = super::typography::BODY.line_height + super::space::SM * 2.0;
    pub const PERMISSION_MAX: f32 = 246.0;
    /// Virtual list estimates are not fixed row heights or frame measurements.
    pub const NAVIGATION_ROW_ESTIMATE: f32 = 70.0;
    pub const TRANSCRIPT_ROW_ESTIMATE: f32 = 160.0;
    pub const PERMISSION_ROW_ESTIMATE: f32 = 210.0;
    pub const USER_MESSAGE_FRACTION: f32 = 0.84;
    pub const COMPACT_USER_MESSAGE_FRACTION: f32 = 0.92;
}

pub mod breakpoint {
    pub const MEDIUM: f32 = 600.0;
    pub const EXPANDED: f32 = 900.0;
    pub const WIDE: f32 = 1200.0;
    pub const SHORT_HEIGHT: f32 = 600.0;
}

pub mod state {
    pub const DISABLED_OPACITY: f32 = 0.45;
}
