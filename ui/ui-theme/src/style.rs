//! Modern NSH style adapter: the single place NSH colour, type and radii come from.
//!
//! Neutral/status values come from [`crate::design`]; selected accent values
//! come from the domain preset palette. This module projects those owners into
//! reactive roles, NSH tokens and shared recipes without a second color table.
//! App page geometry and window material stay with the application shell.

mod preset;

use nsh_core::{
    AccessibilityRole,
    element::{ImageSrc, StyleRefinement, Svg, Tokens, svg},
    prelude::*,
};
pub use preset::{RoleColor, install_preset};

pub use crate::design::{
    ColorRole, TypeRole, dimension, material, shape, space, typography, weight,
};

/// Native scrolling with no scrollbar chrome. This changes indicators only;
/// wheel, trackpad, keyboard, focus and accessibility remain framework-owned.
pub fn quiet_scroll() -> nsh_core::element::Scroll {
    scroll().scrollbar(false)
}

/// Composition pins block commands, but must not obscure surrounding information.
#[derive(Clone, Copy)]
pub struct CompositionVisualPolicy(pub Memo<bool>);

fn disabled_opacity() -> impl Fn() -> f32 {
    let policy = use_context::<CompositionVisualPolicy>();
    move || {
        if policy.is_some_and(|policy| policy.0.get()) {
            1.0
        } else {
            crate::design::state::DISABLED_OPACITY
        }
    }
}

/// One Modern role, reactively projected through the shell's accent preset.
pub fn color(role: ColorRole) -> RoleColor {
    RoleColor::new(role)
}

/// One Modern role with its alpha reduced (material tints only, never foreground).
pub fn tint(role: ColorRole, opacity: f32) -> RoleColor {
    color(role).opacity(opacity)
}

/// The app theme: shadcn's token names bound onto Modern roles.
///
/// Components read these names (`background`, `primary`, `muted-foreground`, …)
/// so a Kit or NSH control inherits the product look without a second table.
pub fn tokens() -> Tokens {
    tokens_for_preset(None)
}

fn tokens_for_preset(preset: Option<octarium_domain::settings::appearance::ThemePreset>) -> Tokens {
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
        let pair = preset::pair(role, preset);
        theme.set_color(name, AdaptiveColor::rgb(pair.light, pair.dark));
    }
    theme.set_number("radius", shape::CONTROL);
    theme.into_tokens()
}

/// Modern text, surfaces and controls as one extension over every NSH element.
pub trait ModernStyled: Styled + Sized {
    /// A design type role: size and line height chosen together.
    fn modern_type(self, role: TypeRole) -> Self {
        self.text_size(px(role.size))
            .line_height(px(role.line_height))
    }

    /// Shared inset search field: native input and searchable picker parts use
    /// the same type, spacing and surface. Callers own focus and input state.
    fn modern_search_field(self) -> Self {
        self.min_w(px(0.0))
            .min_h(px(typography::SETTINGS_SEARCH.line_height
                + dimension::SETTINGS_SEARCH_INSET * 2.0
                + dimension::BORDER * 2.0))
            .p(px(dimension::SETTINGS_SEARCH_INSET))
            .modern_type(typography::SETTINGS_SEARCH)
            .text_color(color(ColorRole::Body))
            .bg(color(ColorRole::Chrome))
            .border(px(dimension::BORDER))
            .border_color(color(ColorRole::Border))
            .rounded(px(shape::CONTROL))
    }

    /// Settings value fields share one frame for native Select triggers and
    /// retained custom-family inputs. Focus/expanded state stays on the host.
    fn modern_value_field(self) -> Self {
        self.min_w(px(0.0))
            .min_h(px(38.0))
            .px(px(dimension::SETTINGS_FONT_SELECT_INSET_X))
            .py(px(dimension::SETTINGS_FONT_SELECT_INSET_Y))
            .modern_type(typography::SETTINGS_ROW)
            .text_color(color(ColorRole::Body))
            .bg(color(ColorRole::Chrome))
            .border(px(dimension::BORDER))
            .border_color(color(ColorRole::Border))
            .rounded(px(shape::CONTROL))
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

    /// The one outer reading/inspector/settings card; do not nest card skins.
    fn modern_card(self) -> Self {
        self.min_w(px(0.0))
            .bg(color(ColorRole::Pane))
            .border(px(dimension::BORDER))
            .border_color(color(ColorRole::Border))
            .rounded(px(shape::CARD))
            .overflow_hidden()
    }

    /// An opaque narrow-window overlay, not a second translucent material.
    fn modern_overlay_card(self) -> Self {
        self.min_w(px(0.0))
            .bg(color(ColorRole::Inset))
            .border(px(dimension::BORDER))
            .border_color(color(ColorRole::InputBorder))
            .rounded(px(shape::CARD))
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
pub fn action() -> View {
    control_feedback(view())
        .flex_row()
        .items_center()
        .justify_center()
        .flex_none()
        .h(px(dimension::CONTROL_HEIGHT))
        .px(px(space::SM))
        .gap(px(space::XS))
        .rounded(px(shape::CONTROL))
        .bg(color(ColorRole::Raised))
        .text_color(color(ColorRole::Text))
        .modern_type(typography::UI)
}

/// A full-width control row (navigation rows, settings entries).
pub fn row() -> View {
    control_feedback(row_frame())
}

/// A selector's menu trigger: the row's frame and feedback, but its ring shows
/// only for the keyboard. A press focuses the trigger so the popup can hand the
/// focus back when it closes; that pointer focus must not read as a selection
/// border on a chip that only opens a list.
pub fn menu_trigger() -> View {
    feedback(row_frame()).focus_visible(focus_ring)
}

/// The row's geometry and type, without its feedback states.
fn row_frame() -> View {
    view()
        .flex_row()
        .items_center()
        .w_full()
        .min_w(px(0.0))
        .h(px(dimension::CONTROL_HEIGHT))
        .px(px(space::SM))
        .gap(px(space::XS))
        .rounded(px(shape::CONTROL))
        .modern_type(typography::UI)
}

/// Compact Files content in the Modern palette. The feature supplies actual
/// selection and hierarchy; no unprojected Git state is inferred here.
pub fn files_tree_row() -> View {
    control_feedback(view())
        .flex_row()
        .items_center()
        .w_full()
        .min_w(px(0.0))
        .min_h(px(0.0))
        .h(px(dimension::FILE_TREE_ROW_HEIGHT))
        .px(px(dimension::FILE_TREE_ROW_INSET_X))
        .py(px(0.0))
        .gap(px(space::XS))
        .rounded(px(dimension::FILE_TREE_ROW_RADIUS))
        .modern_type(typography::FILE_TREE_LABEL)
        .font_family(typography::FILE_TREE_FAMILY)
        .selected(|style| style.bg(color(ColorRole::Inset)))
        .hover(|style| {
            style
                .bg(color(ColorRole::Hover))
                .selected(|style| style.bg(color(ColorRole::Inset)))
        })
        .active(|style| {
            style
                .bg(color(ColorRole::Raised))
                .selected(|style| style.bg(color(ColorRole::Inset)))
        })
}

/// Exactly one semantic indentation slot per ancestor. A slot's trailing
/// hairline joins across adjacent rows, including an expanded empty row.
/// This is decoration only: it owns neither focus nor business identity.
pub fn files_tree_guides(depth: usize) -> View {
    view()
        .flex_row()
        .h_full()
        .flex_none()
        .children((0..depth).map(|_| {
            view()
                .w(px(dimension::FILE_TREE_DEPTH))
                .h_full()
                .flex_none()
                .border_r(px(dimension::FILE_TREE_GUIDE_WIDTH))
                .border_color(color(ColorRole::SoftBorder))
        }))
}

/// Agent inventory command root: Chrome is shared by hover and selection.
pub fn agent_row() -> View {
    row()
        .hover(|style| {
            style
                .bg(color(ColorRole::Chrome))
                .selected(|style| style.bg(color(ColorRole::Chrome)))
        })
        .selected(|style| style.bg(color(ColorRole::Chrome)))
}
/// Settings category navigation; icons have an explicit gap and selection
/// stays neutral, distinct from the accent-colored value selection.
pub fn settings_nav() -> nsh_base::ButtonElement {
    quiet_button()
        .justify_start()
        .w_full()
        .h(auto())
        .modern_type(typography::SETTINGS_NAV)
        .gap(px(space::SM))
        .rounded(px(shape::CONTROL))
        .px(px(dimension::SETTINGS_NAV_ROW_INSET_X))
        .py(px(dimension::SETTINGS_NAV_ROW_INSET_Y))
        .hover(|style| {
            style
                .bg(color(ColorRole::Hover))
                .text_color(color(ColorRole::Text))
                .selected(|style| {
                    style
                        .bg(color(ColorRole::Raised))
                        .text_color(color(ColorRole::Text))
                })
        })
        .selected_style(|style| {
            style
                .bg(color(ColorRole::Raised))
                .text_color(color(ColorRole::Text))
                .font_weight(weight::EMPHASIS)
        })
}
/// Settings selectors share popup geometry and focus/selection treatment.
/// The feature still supplies its catalog, value and all event ownership.
pub fn settings_select() -> nsh_base::SelectElement {
    nsh_base::select()
        .w(px(dimension::SETTINGS_FONT_SELECT))
        .max_w(percentage(1.0))
        .min_w(px(0.0))
        .align(Align::End)
        .placement(Placement::Bottom)
        .offset(px(space::XS))
        .margin(px(space::MD))
        .style_when(
            || window().width.0 <= dimension::SETTINGS_STACK_WINDOW,
            |s| s.w_full(),
        )
        .popup_style(|s| {
            s.w(px(dimension::SETTINGS_PICKER_POPUP))
                .max_w(percentage(0.9))
                .bg(color(ColorRole::Overlay))
                .border(px(dimension::BORDER))
                .border_color(color(ColorRole::Border))
                .rounded(px(shape::CONTROL))
                .p(px(space::SM))
                .gap(px(space::SM))
        })
        .list_style(|s| s.max_h(px(dimension::SETTINGS_PICKER_LIST_MAX)))
        .item_style(|s| {
            s.px(px(space::MD))
                .py(px(space::SM))
                .rounded(px(shape::CONTROL))
                .modern_type(typography::SETTINGS_ROW)
                .text_color(color(ColorRole::Body))
        })
        .item_class(
            "group focus:bg-[var(--secondary)] selected:bg-[var(--accent)] selected:font-medium",
        )
        .render_item(|entry: &nsh_base::SelectEntry| {
            view()
                .flex_row()
                .items_center()
                .gap(px(space::SM))
                .w_full()
                .child(text(entry.title.clone()).flex_1().min_w(px(0.0)))
                .child(
                    view()
                        .flex_none()
                        .app_class(Some("opacity-0 group-selected:opacity-100".into()))
                        .child(icon("check").text_color(color(ColorRole::Accent))),
                )
        })
}

/// One product icon from [`crate::icons`], drawn in the current text color at
/// the control icon size. The name is the drawing's file stem
/// (`"panel-left-close"`); an unknown name draws nothing rather than a
/// substitute glyph. Icons are decoration: the control carrying one names
/// itself with an accessibility label.
pub fn icon(name: &str) -> Svg {
    let markup = crate::icons::DRAWINGS
        .binary_search_by(|(candidate, _)| (*candidate).cmp(name))
        .ok()
        .and_then(|index| std::str::from_utf8(crate::icons::DRAWINGS[index].1).ok())
        .unwrap_or_default();
    svg(ImageSrc::svg_markup(markup))
        .flex_none()
        .w(px(dimension::ICON))
        .h(px(dimension::ICON))
}

/// The square icon command of headers, sidebars and pane toolbars (C03):
/// transparent at rest, a hover fill, a pressed and a selected fill, a focus
/// ring and the shared disabled opacity. The caller supplies the label,
/// state and press.
pub fn icon_action(name: &str) -> nsh_base::ButtonElement {
    icon_action_size(name, dimension::ICON)
}

/// Keep ordinary draft synchronization from flashing an otherwise available
/// command. The caller still supplies real disabled/AX semantics and rechecks
/// authority on activation; this only overrides the disabled variant's ink.
pub fn icon_action_with_availability(
    name: &str,
    unavailable: Memo<bool>,
) -> nsh_base::ButtonElement {
    let disabled_opacity = disabled_opacity();
    let opacity = computed(move || {
        if unavailable.get() {
            disabled_opacity()
        } else {
            1.0
        }
    });
    // Base and disabled resolve from the same effective appearance. Updating a
    // reactive disabled variant alone races the native disabled-state restyle.
    icon_action(name)
        .opacity(move || opacity.get())
        .disabled_style(|style| style.opacity(move || opacity.get()))
}

/// Secondary reading/queue commands: smaller ink, unchanged keyboard/press
/// recipe. Features may bound the target, never shrink it to the glyph alone.
pub fn compact_icon_action(name: &str) -> nsh_base::ButtonElement {
    icon_action_size(name, dimension::COMPOSER_PICKER_ICON)
}

fn icon_action_size(name: &str, icon_size: f32) -> nsh_base::ButtonElement {
    nsh_base::button()
        .flex_row()
        .items_center()
        .justify_center()
        .flex_none()
        .w(px(dimension::CONTROL_HEIGHT))
        .h(px(dimension::CONTROL_HEIGHT))
        .rounded(px(shape::CONTROL))
        .text_color(color(ColorRole::Muted))
        .hover(|style| {
            style
                .bg(color(ColorRole::Hover))
                .text_color(color(ColorRole::Text))
        })
        .active(|style| style.bg(color(ColorRole::Raised)))
        .focus(focus_ring)
        .selected_style(|style| {
            style
                .bg(color(ColorRole::Raised))
                .text_color(color(ColorRole::Text))
        })
        .disabled_style(|style| style.opacity(disabled_opacity()))
        .child(icon(name).w(px(icon_size)).h(px(icon_size)))
}

/// A disclosure uses the same icon geometry, but exposes `expanded` on its
/// single View press host. Unlike ButtonElement this does not replace the
/// caller's accessibility state with a selected-only state.
/// The caller supplies the localized name, expanded value, disabled guard and
/// press; the native Button role owns keyboard activation on this same host.
pub fn disclosure_action(name: &str) -> View {
    control_feedback(view())
        .role(AccessibilityRole::Button)
        .focusable(true)
        .flex_row()
        .items_center()
        .justify_center()
        .flex_none()
        .w(px(dimension::CONTROL_HEIGHT))
        .h(px(dimension::CONTROL_HEIGHT))
        .rounded(px(shape::CONTROL))
        .text_color(color(ColorRole::Muted))
        .child(icon(name))
}

/// The adjustable hit target, without decoration. Pointer gestures belong to
/// the NSH ResizeHandle child; the caller owns the focus indicator and range.
pub fn resize_target() -> View {
    view()
        .role(AccessibilityRole::Adjustable)
        .accessible(true)
        .focusable(true)
        .flex_none()
        .disabled_style(|style| style.opacity(disabled_opacity()))
}

/// Dock splitters decorate the entire divider, unlike the short drawer grip.
pub fn resize_grip() -> View {
    resize_target()
        .w(px(dimension::RESIZE_HANDLE))
        .hover(|style| style.bg(color(ColorRole::Hover)))
        .active(|style| style.bg(color(ColorRole::Accent)))
        .focus(focus_ring)
}

/// One semantic menu-item host, with the preview's trailing check slot.
/// Fill-based focus stays inside the menu viewport; an outward ring is clipped.
/// The caller owns checked state, commands and authority guards.
pub fn picker_option() -> nsh_base::MenuItemElement {
    // The native mark is the first child; reverse it visually without moving
    // checked semantics or click custody away from this same native host.
    nsh_base::menu_item()
        .flex_row_reverse()
        .items_center()
        .flex_none()
        .w_full()
        .min_w(px(0.0))
        .gap(px(dimension::PICKER_OPTION_GAP))
        .px(px(dimension::PICKER_OPTION_INSET_X))
        .py(px(dimension::PICKER_OPTION_INSET_Y))
        .rounded(px(shape::PICKER_OPTION))
        .modern_type(typography::PICKER_OPTION)
        .text_color(color(ColorRole::Body))
        .outline(px(0.0))
        .indicator_style(|s| {
            s.flex_none()
                .w(px(dimension::PICKER_OPTION_MARK))
                .h(px(dimension::PICKER_OPTION_MARK))
        })
        .hover(|s| s.bg(color(ColorRole::Hover)))
        .active(|s| s.bg(color(ColorRole::Raised)))
        .focus(|s| {
            s.bg(color(ColorRole::Raised))
                .text_color(color(ColorRole::Text))
        })
        .checked_style(|s| {
            s.bg(color(ColorRole::Hover))
                .text_color(color(ColorRole::Text))
                .font_weight(weight::STRONG)
        })
        .disabled_style(|s| {
            s.opacity(disabled_opacity())
                .bg(AdaptiveColor::TRANSPARENT)
                .outline(px(0.0))
        })
}

/// Vertical selectable card, not an icon action with a full-width sibling.
/// Children occupy the card's content width on the same native Button host.
pub fn selectable_card() -> nsh_base::ButtonElement {
    nsh_base::button()
        .flex_col()
        .flex_1()
        .min_w(px(dimension::CONTROL_HEIGHT * 3.0))
        .px(px(dimension::SELECTABLE_CARD_INSET_X))
        .py(px(dimension::SELECTABLE_CARD_INSET_Y))
        .gap(px(space::SM))
        .rounded(px(shape::CONTROL))
        .border(px(dimension::BORDER))
        .border_color(color(ColorRole::Border))
        .text_color(color(ColorRole::Muted))
        .modern_type(typography::UI)
        .hover(|s| s.bg(color(ColorRole::Hover)))
        .active(|s| s.bg(color(ColorRole::Raised)))
        .focus(focus_ring)
        .selected_style(|s| {
            s.bg(color(ColorRole::Selection))
                .text_color(color(ColorRole::Accent))
                .border_color(color(ColorRole::SelectionBorder))
        })
        .disabled_style(|s| s.opacity(disabled_opacity()))
}

/// A quiet labelled command with a leading icon and state-complete feedback.
pub fn label_action(name: &str) -> nsh_base::ButtonElement {
    nsh_base::button()
        .flex_row()
        .items_center()
        .flex_none()
        .min_h(px(dimension::CONTROL_HEIGHT))
        .px(px(space::SM))
        .gap(px(space::SM))
        .rounded(px(shape::CONTROL))
        .modern_type(typography::UI)
        .text_color(color(ColorRole::Muted))
        .hover(|style| {
            style
                .bg(color(ColorRole::Hover))
                .text_color(color(ColorRole::Text))
        })
        .active(|style| style.bg(color(ColorRole::Raised)))
        .focus(focus_ring)
        .selected_style(|style| {
            style
                .bg(color(ColorRole::Raised))
                .text_color(color(ColorRole::Text))
        })
        .disabled_style(|style| style.opacity(disabled_opacity()))
        .child(icon(name))
}

/// A centered empty state (Modern C11): icon, title and a short explanation
/// of what belongs here. The caller appends the real next action, if one
/// exists; an empty state never offers a demonstration action.
pub fn empty_state(name: &str, title: &str, detail: &str) -> View {
    view()
        .flex_col()
        .items_center()
        .justify_center()
        .flex_1()
        .min_w(px(0.0))
        .min_h(px(0.0))
        .gap(px(space::SM))
        .p(px(space::XL))
        .child(
            icon(name)
                .w(px(dimension::EMPTY_STATE_ICON))
                .h(px(dimension::EMPTY_STATE_ICON))
                .text_color(color(ColorRole::Quiet)),
        )
        .child(
            text(title.to_owned())
                .modern_type(typography::HEADING)
                .text_color(color(ColorRole::Text))
                .text_center(),
        )
        .child(text(detail.to_owned()).modern_secondary().text_center())
}

/// Preserve the legacy `View` signatures while completing their state skins.
/// Native press/disabled semantics remain with the caller's control root.
fn control_feedback(base: View) -> View {
    feedback(base).focus(focus_ring)
}

/// The shared pointer and disabled states, without a focus treatment: the
/// caller decides whether the focus ring follows the keyboard only.
fn feedback(base: View) -> View {
    base.hover(|style| {
        style
            .bg(color(ColorRole::Hover))
            .text_color(color(ColorRole::Text))
    })
    .active(|style| style.bg(color(ColorRole::Raised)))
    .selected(|style| {
        style
            .bg(color(ColorRole::Raised))
            .text_color(color(ColorRole::Text))
    })
    .disabled_style(|style| style.opacity(disabled_opacity()))
}

/// An outline never changes the target's layout in the focus state.
fn focus_ring(style: StyleRefinement) -> StyleRefinement {
    style
        .outline(px(dimension::FOCUS_RING))
        .outline_color(color(ColorRole::Focus))
        .outline_offset(px(dimension::FOCUS_RING))
}

/// State-complete native press target; callers own names, values and commands.
fn quiet_button() -> nsh_base::ButtonElement {
    nsh_base::button()
        .flex_row()
        .items_center()
        .justify_center()
        .flex_none()
        .bg(AdaptiveColor::TRANSPARENT)
        .text_color(color(ColorRole::Muted))
        .font_weight(weight::REGULAR)
        .hover(|style| {
            style
                .bg(color(ColorRole::Hover))
                .text_color(color(ColorRole::Text))
        })
        .active(|style| style.bg(color(ColorRole::Raised)))
        .focus(focus_ring)
        .disabled_style(|style| style.opacity(disabled_opacity()))
}

/// A pane tab (C12). Supply the real label, stable identity, selected state and
/// press. A close command is a sibling target, never a button nested in this.
pub fn tab() -> nsh_base::ButtonElement {
    // Tabs own their surface: the selected row paints `Raised` behind the
    // label, so the generic quiet-button hover fill would leave a lighter
    // patch under the close affordance. Keep hover to text only.
    nsh_base::button()
        .flex_row()
        .items_center()
        .justify_center()
        .flex_none()
        .bg(AdaptiveColor::TRANSPARENT)
        .font_weight(weight::REGULAR)
        .active(|style| style.bg(color(ColorRole::Raised)))
        .focus(focus_ring)
        .disabled_style(|style| style.opacity(disabled_opacity()))
        .role(AccessibilityRole::Tab)
        .min_w(px(0.0))
        .max_w(px(dimension::TAB_MAX))
        .pl(px(dimension::TAB_INSET_X))
        .pr(px(dimension::TAB_CLOSE_INSET))
        .py(px(dimension::TAB_INSET_Y))
        .gap(px(dimension::TAB_GAP))
        .rounded(px(shape::TAB))
        .modern_type(typography::TAB)
        .text_color(color(ColorRole::Quiet))
        .hover(|style| {
            style
                .bg(AdaptiveColor::TRANSPARENT)
                .text_color(color(ColorRole::Text))
                .selected(|style| style.bg(color(ColorRole::Raised)))
        })
        .selected_style(|style| {
            style
                .bg(color(ColorRole::Raised))
                .text_color(color(ColorRole::Text))
                .font_weight(weight::EMPHASIS)
        })
}

/// The compact sibling close target for pane tabs. Caller provides a localized
/// accessible name and the real close/confirmation command.
pub fn tab_close() -> nsh_base::ButtonElement {
    quiet_button()
        .w(px(dimension::TAB_CLOSE_TARGET))
        .h(px(dimension::TAB_CLOSE_TARGET))
        .rounded(px(shape::TAB_CLOSE))
        .opacity(crate::design::state::TAB_CLOSE_OPACITY)
        .hover(|style| style.bg(color(ColorRole::Hover)).opacity(1.0))
        .child(
            icon("close")
                .w(px(dimension::TAB_CLOSE_ICON))
                .h(px(dimension::TAB_CLOSE_ICON)),
        )
}

/// One inspector segment (C10). Caller supplies localized content and selection.
pub fn segmented_option(icon: &str) -> nsh_base::ButtonElement {
    quiet_button()
        .role(AccessibilityRole::Tab)
        .px(px(dimension::SEGMENTED_INSET_X))
        .py(px(dimension::SEGMENTED_INSET_Y))
        .gap(px(dimension::SEGMENTED_GAP))
        .rounded(px(shape::SEGMENTED))
        .modern_type(typography::SEGMENTED)
        .hover(|style| {
            style
                .bg(AdaptiveColor::TRANSPARENT)
                .text_color(color(ColorRole::Text))
                .selected(|style| style.bg(color(ColorRole::Raised)))
        })
        .selected_style(|style| {
            style
                .bg(color(ColorRole::Raised))
                .text_color(color(ColorRole::Text))
        })
        .child(
            self::icon(icon)
                .w(px(dimension::SEGMENTED_ICON))
                .h(px(dimension::SEGMENTED_ICON)),
        )
}

/// Decoration only: pair the dot with real text, an icon or an accessible name.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum StatusDot {
    Running,
    Idle,
    Danger,
}

fn status_role(kind: StatusDot) -> ColorRole {
    match kind {
        StatusDot::Running => ColorRole::Accent,
        StatusDot::Idle => ColorRole::Quiet,
        StatusDot::Danger => ColorRole::Danger,
    }
}

/// A six-point status mark (C13); not an invented progress or timer value.
pub fn status_dot(kind: StatusDot) -> View {
    view()
        .flex_none()
        .w(px(dimension::STATUS_DOT))
        .h(px(dimension::STATUS_DOT))
        .rounded_full()
        .bg(color(status_role(kind)))
}

/// The real send command's circular appearance (C22). Caller supplies its
/// localized accessibility label, disabled state and press; this sends nothing.
pub fn send_action() -> nsh_base::ButtonElement {
    quiet_button()
        .w(px(dimension::COMPOSER_ACTION))
        .h(px(dimension::COMPOSER_ACTION))
        .rounded_full()
        .bg(color(ColorRole::Accent))
        .text_color(color(ColorRole::OnAccent))
        .hover(|style| {
            style
                .bg(color(ColorRole::AccentHover))
                .text_color(color(ColorRole::OnAccent))
        })
        .active(|style| {
            style
                .bg(color(ColorRole::Accent))
                .text_color(color(ColorRole::OnAccent))
                .brightness(crate::design::state::SEND_PRESSED_BRIGHTNESS)
        })
        .disabled_style(|style| {
            style
                .bg(color(ColorRole::Hover))
                .text_color(color(ColorRole::Muted))
                .opacity(disabled_opacity())
        })
        .child(
            icon("arrow-up")
                .w(px(dimension::COMPOSER_ACTION_ICON))
                .h(px(dimension::COMPOSER_ACTION_ICON)),
        )
}

/// The send recipe with stable rest ink during ordinary local edit ACKs only.
/// No hover/pressed feedback or command authority is granted by this skin.
pub fn send_action_with_availability(unavailable: Memo<bool>) -> nsh_base::ButtonElement {
    let disabled_opacity = disabled_opacity();
    let opacity = computed(move || {
        if unavailable.get() {
            disabled_opacity()
        } else {
            1.0
        }
    });
    let background = move || {
        color(if unavailable.get() {
            ColorRole::Hover
        } else {
            ColorRole::Accent
        })
    };
    let foreground = move || {
        color(if unavailable.get() {
            ColorRole::Muted
        } else {
            ColorRole::OnAccent
        })
    };
    send_action()
        .bg(background)
        .text_color(foreground)
        .opacity(move || opacity.get())
        .disabled_style(|style| {
            style
                .bg(background)
                .text_color(foreground)
                .opacity(move || opacity.get())
        })
}

/// The running session's stop command (C22). Caller owns whether it is shown,
/// its accessible name and cancellation callback; no running state is created.
pub fn stop_action() -> nsh_base::ButtonElement {
    quiet_button()
        .w(px(dimension::COMPOSER_ACTION))
        .h(px(dimension::COMPOSER_ACTION))
        .rounded_full()
        .border(px(dimension::BORDER))
        .border_color(AdaptiveColor::TRANSPARENT)
        .bg(color(ColorRole::Hover))
        .text_color(color(ColorRole::Danger))
        .hover(|style| {
            style
                .border_color(color(ColorRole::Danger))
                .bg(color(ColorRole::DangerSurface))
                .text_color(color(ColorRole::Danger))
        })
        .active(|style| style.bg(color(ColorRole::Raised)))
        .child(
            icon("square")
                .w(px(dimension::STOP_ICON))
                .h(px(dimension::STOP_ICON)),
        )
}

/// Localized sidebar section copy, not a new hard-coded product string.
pub fn sidebar_heading_text(text: impl Into<SharedString>) -> impl IntoElement {
    self::text(text.into())
        .modern_type(typography::SIDEBAR_HEADING)
        .font_weight(weight::STRONG)
        .letter_spacing(px(typography::SIDEBAR_HEADING_TRACKING))
        .text_color(color(ColorRole::Quiet))
}

/// A real, already-bound shortcut hint. This recipe invents no key binding.
pub fn kbd(text: impl Into<SharedString>) -> impl IntoElement {
    self::text(text.into())
        .modern_type(typography::KEYBOARD_HINT)
        .font_family(typography::KEYBOARD_FAMILY)
        .text_color(color(ColorRole::Quiet))
}

#[cfg(test)]
mod tests;
