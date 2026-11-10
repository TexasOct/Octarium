//! Modern style adapter: the single place NSH colour, type and radii come from.
//!
//! Every value is the Modern contract in `octarium_ui_theme::design`; this module
//! only maps it into NSH theme tokens and style extensions. There is no second
//! palette, and no value here is hand-picked: change the design table instead.

#![allow(
    dead_code,
    reason = "recipes consumed by the composer/reading layers as they land"
)]
use nsh_core::{element::Tokens, prelude::*};
pub(crate) use octarium_ui_theme::design::{
    ColorRole, TypeRole, breakpoint, dimension, material, shape, space, typography,
};

/// One Modern role as NSH's adaptive colour.
pub(crate) fn color(role: ColorRole) -> AdaptiveColor {
    let pair = octarium_ui_theme::design::color(role);
    AdaptiveColor::rgb(pair.light, pair.dark)
}

/// One Modern role with its alpha reduced (material tints only, never foreground).
pub(crate) fn tint(role: ColorRole, opacity: f32) -> AdaptiveColor {
    color(role).opacity(opacity)
}

/// The app theme: shadcn's token names bound onto Modern roles.
///
/// Components read these names (`background`, `primary`, `muted-foreground`, …)
/// so a Kit or NSH control inherits the product look without a second table.
pub(crate) fn tokens() -> Tokens {
    let mut theme = nsh_base::Theme::default();
    for (name, role) in [
        ("background", ColorRole::Shell),
        ("foreground", ColorRole::Text),
        ("card", ColorRole::Pane),
        ("card-foreground", ColorRole::Text),
        ("popover", ColorRole::Chrome),
        ("popover-foreground", ColorRole::Text),
        ("primary", ColorRole::Accent),
        ("primary-foreground", ColorRole::OnAccent),
        ("secondary", ColorRole::Raised),
        ("secondary-foreground", ColorRole::Text),
        ("muted", ColorRole::Inset),
        ("muted-foreground", ColorRole::Muted),
        ("accent", ColorRole::Selection),
        ("accent-foreground", ColorRole::Text),
        ("destructive", ColorRole::Danger),
        ("destructive-foreground", ColorRole::OnAccent),
        ("border", ColorRole::Border),
        ("input", ColorRole::InputBorder),
        ("ring", ColorRole::Focus),
        ("selection", ColorRole::Selection),
        ("sidebar", ColorRole::Shell),
        ("sidebar-foreground", ColorRole::Text),
        ("sidebar-primary", ColorRole::Accent),
        ("sidebar-primary-foreground", ColorRole::OnAccent),
        ("sidebar-accent", ColorRole::Selection),
        ("sidebar-accent-foreground", ColorRole::Text),
        ("sidebar-border", ColorRole::SoftBorder),
        ("sidebar-ring", ColorRole::Focus),
    ] {
        theme.set_color(name, color(role));
    }
    theme.set_number("radius", shape::CONTROL);
    theme.into_tokens()
}

/// Modern text, surfaces and controls as one extension over every NSH element.
pub(crate) trait ModernStyled: Styled + Sized {
    /// A design type role: size and line height chosen together.
    fn modern_type(self, role: TypeRole) -> Self {
        self.text_size(px(role.size))
            .line_height(px(role.line_height))
    }

    /// Supporting copy: secondary size in the muted role.
    fn modern_secondary(self) -> Self {
        self.modern_type(typography::SECONDARY)
            .text_color(color(ColorRole::Muted))
    }

    /// A pane surface: opaque fill, Modern pane radius, shrinkable.
    fn modern_pane(self) -> Self {
        self.min_w(px(0.0))
            .bg(color(ColorRole::Pane))
            .rounded(px(shape::PANE))
    }

    /// An inset surface inside a pane (code, tool payloads, fields).
    fn modern_inset(self) -> Self {
        self.min_w(px(0.0))
            .bg(color(ColorRole::Inset))
            .rounded(px(shape::INPUT))
    }

    /// A reading column: full width, inset so text keeps the Modern measure.
    fn modern_reading(self) -> Self {
        self.min_w(px(0.0)).w_full().px(px(space::LG))
    }
}

impl<E: Styled> ModernStyled for E {}

/// The standard quiet command in a header or toolbar.
pub(crate) fn action() -> View {
    view()
        .flex_row()
        .items_center()
        .justify_center()
        .flex_none()
        .h(px(dimension::CONTROL))
        .px(px(space::SM))
        .gap(px(space::XS))
        .rounded(px(shape::CONTROL))
        .bg(color(ColorRole::Raised))
        .text_color(color(ColorRole::Text))
        .text_size(px(typography::UI.size))
        .line_height(px(typography::UI.line_height))
}

/// A full-width control row (navigation rows, settings entries).
pub(crate) fn row() -> View {
    view()
        .flex_row()
        .items_center()
        .w_full()
        .min_w(px(0.0))
        .h(px(dimension::CONTROL))
        .px(px(space::SM))
        .gap(px(space::XS))
        .rounded(px(shape::CONTROL))
        .text_size(px(typography::UI.size))
        .line_height(px(typography::UI.line_height))
}

/// The primary (commit) appearance for an explicit press.
pub(crate) fn primary_action() -> View {
    action()
        .bg(color(ColorRole::Accent))
        .text_color(color(ColorRole::OnAccent))
}
