//! The draft composer: one centered reading column, one inset editor surface
//! and the toolbar row under it.
//!
//! The session composer and the guided workspace draft both draw this surface,
//! so their frame, text inset, editor metrics and toolbar spacing are one
//! recipe instead of two expressions that happen to agree. The transcript's
//! reading-column foundation consumes [`GUTTER`] and [`TEXT_INSET`] from here;
//! nothing in this module owns a retained editor, draft or command.

use gpui_kit::{
    AnyElement, App, Context, Div, ElementId, Entity, InteractiveElement as _, IntoElement,
    ParentElement as _, Pixels, Rems, SharedString, StatefulInteractiveElement as _, Styled as _,
    TestSupportExt as _, Window,
    component::{
        Disableable as _, Icon, Selectable as _, Sizable as _, Size, StyledExt as _,
        button::{Button, ButtonCustomVariant, ButtonVariants as _},
        input::{Textarea, TextareaState},
    },
    div, px, rems,
};
use minipi_ui_theme::{MaterialTokens, fonts, shape, sizing, spacing, typography};

/// Outer gutter each region applies to its pane content on both sides: the
/// scroller's row wrapper and the composer's spacing wrapper each own this
/// inset for their own region. Logical pixels.
pub const GUTTER: Pixels = sizing::CONTENT_GUTTER;

/// Inset from the column edge to the text area on each side. Logical pixels.
pub const TEXT_INSET: Pixels = sizing::STREAM_CONTENT_INSET;

/// Hard cap for the full column width. Logical pixels.
pub const MAX_COLUMN_WIDTH: Pixels = sizing::SESSION_CONTENT_MAX_WIDTH;

/// The composer's single outline border, on each side. Logical pixels.
pub const COMPOSER_BORDER: Pixels = px(1.0);

/// The control size whose editor padding the composer resolves.
pub const COMPOSER_SIZE: Size = Size::Medium;

/// Kit 0.7 reserves ten pixels at the end of every soft-wrapped row.
/// Balance that reserve across the two sides without changing source text.
pub const COMPOSER_WRAP_RESERVE: Pixels = px(10.);
/// Eleven 20px rows plus Medium's vertical padding fit below the 240px cap.
pub const COMPOSER_MAX_ROWS: usize = 11;
pub const COMPOSER_MAX_HEIGHT: Pixels = px(240.);

/// Comfortable initial writing area; Medium editor metrics, intrinsic growth and
/// the shared 240px cap stay intact. Relative to UI zoom, not raster pixels.
pub const COMPOSER_MIN_HEIGHT: Rems = rems(5.5);

/// Size of the round actions in the composer toolbar.
pub const ACTION_SIZE: Rems = rems(2.);
pub const ACTION_ICON_SIZE: Rems = rems(1.125);

/// Horizontal padding the composer's input frame needs so the draft text starts
/// at [`TEXT_INSET`]. The frame border and the Kit editor padding already cover
/// part of the inset, so only the remainder is added here.
pub fn composer_input_padding() -> Pixels {
    (TEXT_INSET - COMPOSER_BORDER - COMPOSER_SIZE.input_px()).max(px(0.))
}

/// Horizontal padding the composer's toolbar row needs so its controls stop at
/// [`TEXT_INSET`] from the frame edge, sharing the body text boundary.
pub fn composer_toolbar_padding() -> Pixels {
    (TEXT_INSET - COMPOSER_BORDER).max(px(0.))
}

/// Centered, bounded column both the transcript and the composer frame draw.
/// The theme owns the width cap; this is the one builder consumers compose.
pub fn column() -> Div {
    sizing::session_content_box()
}

/// The region that hosts a draft input area inside a panel: outer gutter on
/// both sides and the bottom inset below the frame. The composer and the
/// workspace draft own their own region so the input is not flush to the pane.
pub fn region() -> Div {
    div().flex_shrink_0().min_w_0().px(GUTTER).pb_5()
}

/// One opaque Quiet inset for a retained editor and its toolbar. The frame
/// paints its own INPUT silhouette; it must not clip descendant focus rings.
pub fn frame(tokens: &MaterialTokens) -> Div {
    column()
        .v_flex()
        .rounded(shape::INPUT)
        .bg(tokens.surface_container)
        .border_1()
        .border_color(tokens.outline_variant)
}

/// A composable draft input area: attachment previews above the editor, a
/// leading group (status copy and secondary controls) and a trailing action
/// group in one [`frame`].
///
/// The builder owns the composition and the shared spacing, while callers own
/// every retained control they put into it. Decorate the built frame with
/// pointer, drop or focus behaviour as needed.
pub struct InputArea<'a> {
    tokens: &'a MaterialTokens,
    attachments: Option<AnyElement>,
    hint: Option<AnyElement>,
    leading: Vec<AnyElement>,
    trailing: Vec<AnyElement>,
    toolbar_id: Option<ElementId>,
}

impl<'a> InputArea<'a> {
    pub fn new(tokens: &'a MaterialTokens) -> Self {
        Self {
            tokens,
            attachments: None,
            hint: None,
            leading: Vec::new(),
            trailing: Vec::new(),
            toolbar_id: None,
        }
    }

    /// Attachment previews drawn above the editor, inside the frame.
    pub fn attachments(mut self, attachments: impl IntoElement + 'static) -> Self {
        self.attachments = Some(attachments.into_any_element());
        self
    }

    pub fn attachments_opt(mut self, attachments: Option<AnyElement>) -> Self {
        self.attachments = attachments;
        self
    }

    /// Muted, truncating status copy at the start of the toolbar.
    pub fn hint(mut self, hint: impl IntoElement + 'static) -> Self {
        self.hint = Some(hint.into_any_element());
        self
    }

    /// One control or group after the hint in the toolbar's leading region.
    pub fn leading(mut self, leading: impl IntoElement + 'static) -> Self {
        self.leading.push(leading.into_any_element());
        self
    }

    /// Related settings stay adjacent; the divider travels with the secondary
    /// control. Hosts retain the pickers and decide which slots are available.
    pub fn settings(
        mut self,
        model: Option<AnyElement>,
        thinking: Option<AnyElement>,
        divider_id: impl Into<ElementId>,
    ) -> Self {
        let has_model = model.is_some();
        if let Some(model) = model {
            self.leading.push(model);
        }
        if let Some(thinking) = thinking {
            let mut group = div().h_flex().min_w_0().items_center().gap(spacing::XS);
            if has_model {
                group = group.child(
                    div()
                        .id(divider_id)
                        .test_support()
                        .flex_shrink_0()
                        // Physical hairline; surrounding geometry scales with rem.
                        .w(px(1.))
                        .h(typography::INTERFACE_PRIMARY.line_height)
                        .bg(self.tokens.outline_variant),
                );
            }
            self.leading.push(group.child(thinking).into_any_element());
        }
        self
    }

    /// One action or action group at the toolbar's trailing edge.
    pub fn trailing(mut self, trailing: impl IntoElement + 'static) -> Self {
        self.trailing.push(trailing.into_any_element());
        self
    }

    /// Stable identity for the toolbar row, needed by measurement tests.
    pub fn toolbar_id(mut self, id: impl Into<ElementId>) -> Self {
        self.toolbar_id = Some(id.into());
        self
    }

    pub fn build(self, editor: impl IntoElement) -> Div {
        let mut leading_group = div()
            .h_flex()
            .flex_1()
            .min_w_0()
            .items_center()
            .gap(rems(0.375));
        if let Some(hint) = self.hint {
            leading_group = leading_group.child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_size(typography::INTERFACE_SECONDARY.size)
                    .line_height(typography::INTERFACE_SECONDARY.line_height)
                    .text_color(self.tokens.on_surface_variant)
                    .child(hint),
            );
        }
        for item in self.leading {
            leading_group = leading_group.child(item);
        }
        let mut trailing_group = div()
            .h_flex()
            .flex_shrink_0()
            .items_center()
            .gap(spacing::XS);
        for item in self.trailing {
            trailing_group = trailing_group.child(item);
        }
        let row = toolbar().child(leading_group).child(trailing_group);
        let row = match self.toolbar_id {
            Some(id) => row.id(id).test_support().into_any_element(),
            None => row.into_any_element(),
        };
        let frame = match self.attachments {
            Some(attachments) => frame(self.tokens).child(attachments),
            None => frame(self.tokens),
        };
        frame.child(editor).child(row)
    }
}

/// Enter submits a draft; Shift+Enter keeps the newline. Apply it to the
/// editor's wrapper, not to the whole toolbar, so a focused action button keeps
/// its own Enter behaviour.
pub trait SubmitOnEnter: Sized {
    fn submit_on_enter<T: 'static>(
        self,
        cx: &mut Context<T>,
        submit: fn(&mut T, &mut Window, &mut Context<T>),
    ) -> Self;
}

impl SubmitOnEnter for Div {
    fn submit_on_enter<T: 'static>(
        self,
        cx: &mut Context<T>,
        submit: fn(&mut T, &mut Window, &mut Context<T>),
    ) -> Self {
        self.capture_action(cx.listener(
            move |view, action: &gpui_kit::base::input::Enter, window, cx| {
                if !action.shift {
                    submit(view, window, cx);
                    cx.stop_propagation();
                }
            },
        ))
    }
}

/// The composer's editor inside [`frame`]: same Kit textarea, reading typeface,
/// explicit top alignment and the shared text inset. Callers add paste handling,
/// accessibility labels or other session-specific behaviour after this recipe.
pub fn textarea(state: &Entity<TextareaState>, cx: &App) -> Textarea {
    crate::textarea(state)
        .with_size(COMPOSER_SIZE)
        // Match wrapping and painted CoreText metrics, including after a live
        // UI-font change.
        .font_family(fonts::reading_family(cx))
        // Kit centers a content-sized editor in its minimum frame unless
        // alignment is explicit.
        .items_start()
        // Medium contributes 8px internally at either edge; only the leading
        // inset needs a top-up.
        .pt(rems(5. / 16.))
        .min_h(COMPOSER_MIN_HEIGHT)
        .max_h(COMPOSER_MAX_HEIGHT)
        .w_full()
        .min_w_0()
        .pl(composer_input_padding() + COMPOSER_WRAP_RESERVE / 2.)
        .pr((composer_input_padding() - COMPOSER_WRAP_RESERVE / 2.).max(px(0.)))
        .appearance(false)
        .bordered(false)
}

/// Visual tone of a round composer action.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ActionTone {
    /// Quiet attachment-style action.
    Quiet,
    /// Primary commit such as Send.
    Primary,
    /// Destructive outline such as Stop.
    DangerOutline,
}

/// The square frame every round composer action shares. Callers own the glyph
/// (including its element identity), activation and disabled state; the tone
/// selects the surface variant.
pub fn round_action(
    id: impl Into<ElementId>,
    accessibility_label: impl Into<SharedString>,
    tooltip: impl Into<SharedString>,
    tone: ActionTone,
) -> Button {
    let label = accessibility_label.into();
    let tooltip = tooltip.into();
    let button = Button::new(id)
        .rounded(shape::CONTROL)
        .shadow_none()
        .small()
        .size(ACTION_SIZE)
        .p_0()
        .tooltip(tooltip)
        .accessibility_label(label);
    match tone {
        ActionTone::Quiet => button.ghost().compact(),
        ActionTone::Primary => button.primary(),
        ActionTone::DangerOutline => button.danger().outline(),
    }
}

/// The composer toolbar's round quiet action with its glyph already attached.
pub fn toolbar_action(
    id: impl Into<ElementId>,
    icon: impl Into<Icon>,
    label: impl Into<SharedString>,
) -> Button {
    let label = label.into();
    round_action(id, label.clone(), label, ActionTone::Quiet).icon(icon.into())
}

/// Protocol level display vocabulary, independent of locale. This describes a
/// known name only; the host must still validate model-specific capabilities.
pub fn thinking_label(level: &str) -> Option<&'static str> {
    Some(match level {
        "off" => "Off",
        "minimal" => "Minimal",
        "low" => "Low",
        "medium" => "Medium",
        "high" => "High",
        "xhigh" => "Xhigh",
        "max" => "Max",
        _ => return None,
    })
}

/// Truncating text shared by model and thinking trigger values.
pub fn setting_value(id: impl Into<ElementId>, value: impl Into<SharedString>) -> impl IntoElement {
    let value = value.into();
    div()
        .id(id)
        .test_support()
        .aria_label(value.clone())
        .min_w_0()
        .text_ellipsis()
        .text_size(typography::INTERFACE_PRIMARY.size)
        .line_height(typography::INTERFACE_PRIMARY.line_height)
        .child(value)
}

/// Optional icon slot for a setting value. IDs and accessible copy belong to
/// the host, while icon and text metrics share one presentation owner.
pub fn setting_value_with_icon(
    id: impl Into<ElementId>,
    value: impl Into<SharedString>,
    icon_id: impl Into<ElementId>,
    icon_label: impl Into<SharedString>,
    icon: impl Into<Icon>,
    tokens: &MaterialTokens,
) -> Div {
    div()
        .h_flex()
        .items_center()
        .gap(spacing::XS)
        .min_w_0()
        .child(
            div()
                .id(icon_id)
                .test_support()
                .aria_label(icon_label)
                .size(typography::INTERFACE_ICON)
                .flex_shrink_0()
                .text_color(tokens.on_surface_variant)
                .child(icon.into().size(typography::INTERFACE_ICON)),
        )
        .child(setting_value(id, value))
}

/// Trigger chrome; selection and availability are controlled by the host.
#[allow(clippy::too_many_arguments)]
pub fn setting_trigger(
    id: impl Into<ElementId>,
    tokens: &MaterialTokens,
    cx: &App,
    open: bool,
    accessibility_label: impl Into<SharedString>,
    detail: impl Into<SharedString>,
    disabled: bool,
    value: impl IntoElement,
) -> Button {
    Button::new(id)
        .rounded(shape::CONTROL)
        .shadow_none()
        .small()
        .ghost()
        .custom(
            ButtonCustomVariant::new(cx)
                .foreground(tokens.on_surface)
                .hover(tokens.hover)
                .active(MaterialTokens::raised(cx)),
        )
        .h(ACTION_SIZE)
        .open(open)
        .dropdown_caret(true)
        .disabled(disabled)
        .tooltip(detail.into())
        .accessibility_label(accessibility_label.into())
        .child(value)
}

/// The toolbar row under [`textarea`]. Callers add their own id, controls and
/// actions; spacing and boundaries stay shared with the session composer.
pub fn toolbar() -> Div {
    div()
        .h_flex()
        .items_center()
        .justify_between()
        .flex_wrap()
        .gap(rems(0.375))
        .px(composer_toolbar_padding())
        .pt_1()
        .pb_2()
}

/// Editor focus helper so a draft page and the session composer route the same
/// handle without importing Kit input types themselves.
pub fn focus(state: &Entity<TextareaState>, window: &mut Window, cx: &mut App) {
    use gpui_kit::Focusable as _;
    let focus = state.read(cx).focus_handle(cx).clone();
    focus.focus(window, cx);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn composer_paddings_resolve_to_the_shared_text_inset() {
        // The recipe exists so the frame border and the editor's own padding
        // resolve back to one text boundary.
        assert_eq!(
            composer_input_padding() + COMPOSER_BORDER + COMPOSER_SIZE.input_px(),
            TEXT_INSET
        );
        assert_eq!(composer_toolbar_padding() + COMPOSER_BORDER, TEXT_INSET);
    }
}
