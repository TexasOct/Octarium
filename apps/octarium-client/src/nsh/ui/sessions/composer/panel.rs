//! One retained session editor; bounded content and always-visible actions.
use nsh_base::button;
use nsh_core::prelude::*;

use super::native::{CompletionEvent, EditorEvent};
use crate::nsh::ui::{
    shell::style::{self, ColorRole, ModernStyled, dimension, space, typography},
    state::ViewState,
};

pub(crate) fn panel(
    state: ViewState,
    available_height: Signal<f32>,
    short: Memo<bool>,
    ui_font_family: Memo<Option<String>>,
) -> impl IntoElement {
    let controls = super::controls::controls(state.clone(), available_height, short);
    let attachments = state.clone();
    let attachment_budget = state.clone();
    let completions = super::completion::panel(state.clone());
    let completion_policy = state.clone();
    let proposal = state.clone();
    let events = state.clone();
    let status = state.clone();
    let send_gate = state.clone();
    let send = state.clone();
    let stop_gate = state.clone();
    let stop = state;
    // No attachments retains the original 80pt floor. With a tray, reserve
    // one native line + tray + fixed actions + two padding edges + two gaps
    // + two border edges: 3*32 + 2*4 + 2*4 + 2*1 = 114pt.
    // Normal/short caps and the outer permission shelf remain unchanged.
    let budget = computed(move || {
        let has_attachments = attachment_budget.current.with(|row| {
            row.as_ref()
                .is_some_and(|row| !row.composer.attachments.is_empty())
        });
        let floor = if has_attachments {
            3.0 * dimension::CONTROL + 4.0 * space::XS + 2.0 * dimension::BORDER
        } else {
            80.0
        };
        (available_height.get() * 0.45).clamp(floor, if short.get() { 144.0 } else { 184.0 })
    });
    let editor = view()
        .flex_col()
        .flex_none()
        .w_full()
        .max_w(px(dimension::READING_MAX))
        .mx(auto())
        .min_w(px(0.0))
        .h(move || px(budget.get()))
        .gap(px(space::XS))
        .p(px(space::XS))
        .bg(style::color(ColorRole::Composer))
        .border(px(1.0))
        .border_color(style::color(ColorRole::InputBorder))
        .rounded(px(style::shape::INPUT))
        .child(super::attachments::tray(attachments))
        .child(
            native("octarium/session-composer")
                .prop("proposal", move || {
                    proposal
                        .editor_proposal()
                        .and_then(|proposal| serde_json::to_value(proposal).ok())
                        .unwrap_or(serde_json::Value::Null)
                })
                .prop("completion", move || {
                    completion_policy
                        .completion_policy()
                        .and_then(|policy| serde_json::to_value(policy).ok())
                        .unwrap_or(serde_json::Value::Null)
                })
                .prop("fontFamily", move || {
                    ui_font_family
                        .get()
                        .map(serde_json::Value::String)
                        .unwrap_or(serde_json::Value::Null)
                })
                .on_native_event(move |event: &NativeEvent| {
                    if event.name.as_ref() == "editor"
                        && let Ok(event) = serde_json::from_value::<EditorEvent>(event.data.clone())
                    {
                        events.editor_event(&event);
                    } else if event.name.as_ref() == "completion"
                        && let Ok(event) =
                            serde_json::from_value::<CompletionEvent>(event.data.clone())
                    {
                        events.completion_key(&event);
                    }
                })
                .w_full()
                .min_h(px(0.0))
                .flex_1(),
        )
        .child(
            view()
                .flex_row()
                .flex_none()
                .h(px(dimension::CONTROL))
                .min_w(px(0.0))
                .items_center()
                .gap(px(space::XS))
                .child(
                    scroll()
                        .flex_1()
                        .min_w(px(0.0))
                        .h(px(dimension::CONTROL))
                        .child(
                            text(move || {
                                status.editor_failure().unwrap_or_else(|| {
                                    status
                                        .current
                                        .get()
                                        .map(|row| row.composer.status)
                                        .unwrap_or_else(|| {
                                            "Select a session to write a message".into()
                                        })
                                })
                            })
                            .modern_type(typography::SECONDARY)
                            .text_color(style::color(ColorRole::Muted)),
                        ),
                )
                .child(
                    button()
                        .accessibility_label(Some("Stop current session work".into()))
                        .disabled(move || stop_gate.stop_disabled())
                        .on_press(move || stop.stop_active_work())
                        .flex_none()
                        .w(px(dimension::CONTROL))
                        .h(px(dimension::CONTROL))
                        .items_center()
                        .justify_center()
                        .rounded(px(dimension::CONTROL * 0.5))
                        .bg(style::color(ColorRole::Hover))
                        .text_color(style::color(ColorRole::Danger))
                        .border(px(1.0))
                        .border_color(AdaptiveColor::TRANSPARENT)
                        .hover(|s| {
                            s.bg(style::color(ColorRole::Inset))
                                .border_color(style::color(ColorRole::Danger))
                        })
                        .active(|s| s.opacity(0.8))
                        .focus(|s| s.border_color(style::color(ColorRole::Focus)))
                        .disabled_style(|s| {
                            s.opacity(0.45).text_color(style::color(ColorRole::Muted))
                        })
                        .child(text("■").modern_type(typography::UI)),
                )
                .child(
                    button()
                        .accessibility_label(Some("Send message".into()))
                        .disabled(move || send_gate.send_disabled())
                        .on_press(move || send.send())
                        .flex_none()
                        .w(px(dimension::CONTROL))
                        .h(px(dimension::CONTROL))
                        .items_center()
                        .justify_center()
                        .rounded(px(dimension::CONTROL * 0.5))
                        .bg(style::color(ColorRole::Accent))
                        .text_color(style::color(ColorRole::OnAccent))
                        .border(px(1.0))
                        .border_color(AdaptiveColor::TRANSPARENT)
                        .hover(|s| s.opacity(0.9))
                        .active(|s| s.opacity(0.8))
                        .focus(|s| s.border_color(style::color(ColorRole::Focus)))
                        .disabled_style(|s| {
                            s.bg(style::color(ColorRole::Hover))
                                .text_color(style::color(ColorRole::Muted))
                                .opacity(0.55)
                        })
                        .child(text("↑").modern_type(typography::HEADING)),
                ),
        );
    view()
        .flex_col()
        .flex_none()
        .w_full()
        .min_w(px(0.0))
        .max_w(px(dimension::READING_MAX))
        .mx(auto())
        .child(controls)
        .child(completions)
        .child(editor)
}
