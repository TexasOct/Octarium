//! One retained session editor; bounded content and always-visible actions.
use nsh_core::prelude::*;
use octarium_i18n::message::MessageId;
use octarium_ui_theme::style::{self, ColorRole, ModernStyled, dimension, typography};

use super::AgentActions;
use crate::composer::{
    macos,
    protocol::{CompletionEvent, EditorEvent, EditorMeasure},
    state::{Composer, ComposerModel},
};

/// The composer: its floating reading controls, bounded shelf, slash menu and
/// the retained native editor with Stop/Send. `agent` is the app's half of the
/// agent selector; `reading_action` is the app's jump-to-latest control for the
/// stream above.
pub fn panel<M: ComposerModel, R: IntoElement>(
    state: Composer<M>,
    agent: AgentActions,
    reading_action: R,
    available_height: Signal<f32>,
    short: Memo<bool>,
    copy: ReadSignal<std::rc::Rc<std::cell::RefCell<octarium_i18n::I18n>>>,
    options: super::ComposerOptions,
) -> impl IntoElement {
    let super::ComposerOptions {
        ui_font_family,
        focus,
    } = options;
    let occlusion = use_context::<octarium_ui_theme::occlusion::Occlusion>();
    let native_ref = element_ref();
    if let Some(focus) = &focus {
        (focus.register)(native_ref);
        set_interval(std::time::Duration::from_millis(100), move || {
            native_ref.command("observeFocus", serde_json::Value::Null);
        });
    }
    let controls = super::controls::controls(state.clone(), available_height, short, copy);
    let settings = super::selectors::toolbar(state.clone(), agent.clone(), copy);
    // Independent content-sized hit regions: Agent stays left; Jump stays on
    // the shared reading/surface right edge. No transparent full-width overlay.
    let reading_controls =
        floating_chip(super::selectors::agent_selector(state.clone(), agent, copy))
            .left(px(dimension::READING_INSET_X));
    let reading_action = floating_chip(reading_action)
        .right(px(dimension::READING_INSET_X))
        .test_id("session-jump-latest-anchor");
    let add_attachments = super::attachments::add(state.clone(), copy);
    let attachments = state.clone();
    let measurement = state.clone();
    let shelf_height = signal(0.0_f32);
    let attachment_height = signal(0.0_f32);
    let footer_height = signal(0.0_f32);
    let completions = super::completion::panel(state.clone(), available_height);
    let completion_policy = state.clone();
    let proposal = state.clone();
    let events = state.clone();
    let status = state.clone();
    let send_gate = state.clone();
    let send_disabled = computed(move || send_gate.send_disabled());
    let send_skin = state.clone();
    let send_unavailable = computed(move || {
        let withdrawn = !send_skin
            .current()
            .with(|row| row.as_ref().is_some_and(|row| row.composer.sendable))
            || send_disabled.get();
        // The ordinary typing handoff between a keystroke and its exact ACK is
        // not a capability change; keep the ready skin while it settles.
        withdrawn && !send_skin.ordinary_edit_transient()
    });
    let send = state.clone();
    let send_label = state.clone();
    let send_label = computed(move || {
        if send_label.current().with(|current| {
            current.as_ref().is_some_and(|row| {
                matches!(
                    row.composer.mode,
                    Some(
                        octarium_api::commands::PromptMode::Steer
                            | octarium_api::commands::PromptMode::FollowUp
                    )
                )
            })
        }) {
            MessageId::SessionQueueAdd
        } else {
            MessageId::SessionSendAccessibility
        }
    });
    let paste_notify = use_context::<super::ComposerFeedback>();
    let delivery_hint = state.clone();
    let stop_gate = state.clone();
    let stop_disabled = computed(move || stop_gate.stop_disabled());
    let stop_visible = state.clone();
    let stop_visible = computed(move || {
        stop_visible
            .current()
            .with(|current| current.as_ref().is_some_and(|row| row.stop.visible))
    });
    let queue = state.clone();
    let stop = state;
    if let Some(notify) = use_context::<super::ComposerFeedback>() {
        let previous = std::cell::RefCell::new(None);
        effect(move || {
            let next = status.current().get().and_then(|row| {
                status
                    .editor_failure()
                    .map(octarium_i18n::message::UiText::verbatim)
                    .or(row.composer.notice)
                    .map(|message| (row.key, message))
            });
            if *previous.borrow() != next {
                if let Some((_, message)) = &next
                    && !message.is_empty()
                {
                    use octarium_i18n::message::{MessageId, UiText};
                    use octarium_ui_theme::design::FeedbackLevel;
                    let level = match message {
                        UiText::Message {
                            id:
                                MessageId::ComposerDeliveryUnknown
                                | MessageId::ComposerReceiptUnreadable
                                | MessageId::ComposerDraftReceiptUnreadable
                                | MessageId::ComposerReceiptUnexpected
                                | MessageId::ComposerOpeningUnexpected
                                | MessageId::ComposerForeignRequest,
                            ..
                        } => FeedbackLevel::Warning,
                        _ => FeedbackLevel::Error,
                    };
                    (notify.0)(message.clone(), level);
                }
                *previous.borrow_mut() = next;
            }
        });
    }
    // Size only this retained host; never remount it for a compact/short layout.
    // The advertised tray keeps its own viewport and the actions never shrink.
    let textarea = computed(move || {
        textarea_height(
            measurement.native_measure(),
            available_height.get(),
            short.get(),
            shelf_height.get() + attachment_height.get() + footer_height.get(),
        )
    });
    let editor = view()
        .flex_col()
        .flex_none()
        .w_full()
        .min_w(px(0.0))
        .bg(style::color(ColorRole::Composer))
        .border(px(dimension::BORDER))
        .border_color(style::color(ColorRole::ComposerBorder))
        .rounded(px(style::shape::COMPOSER))
        .focus_within(|s| s.border_color(style::color(ColorRole::Focus)))
        .child(
            view()
                .flex_col()
                .flex_none()
                .min_w(px(0.0))
                .on_layout(move |bounds: &Bounds<Points>| record_height(attachment_height, bounds))
                .child(super::attachments::tray(attachments, copy)),
        )
        .child(
            view()
                .flex_col()
                .flex_none()
                .w_full()
                .h(move || px(textarea.get()))
                .pt(px(dimension::COMPOSER_NATIVE_TOP))
                .child(octarium_ui_theme::native::present(
                    native(macos::NAME)
                        .prop("occluded", move || {
                            serde_json::json!(occlusion.is_some_and(|o| o.blocked()))
                        })
                        .element_ref(&native_ref)
                        .test_id("session-composer")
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
                        .prop("textColor", move || {
                            let pair = octarium_ui_theme::design::color(ColorRole::Text);
                            serde_json::Value::from(if dark() { pair.dark } else { pair.light })
                        })
                        .on_native_event(move |event: &NativeEvent| {
                            if event.name.as_ref() == "focused" {
                                if let Some(focus) = &focus {
                                    (focus.focused)();
                                }
                            } else if event.name.as_ref() == "attachmentPaste"
                                && let Ok(paste) = serde_json::from_value(event.data.clone())
                            {
                                super::attachments::pasted(
                                    &events,
                                    copy,
                                    paste_notify.as_ref(),
                                    paste,
                                );
                            } else if event.name.as_ref() == "measure"
                                && let Ok(measure) =
                                    serde_json::from_value::<EditorMeasure>(event.data.clone())
                            {
                                events.editor_measure(measure);
                            } else if event.name.as_ref() == "editor"
                                && let Ok(event) =
                                    serde_json::from_value::<EditorEvent>(event.data.clone())
                            {
                                events.editor_event(&event);
                            } else if event.name.as_ref() == "completion"
                                && let Ok(event) =
                                    serde_json::from_value::<CompletionEvent>(event.data.clone())
                            {
                                events.completion_key(&event);
                            }
                        }),
                    view()
                        .w_full()
                        .flex_none()
                        .h(move || px(native_textarea_height(textarea.get()))),
                    move |native| {
                        native
                            .w_full()
                            .flex_none()
                            .h(move || px(native_textarea_height(textarea.get())))
                    },
                )),
        )
        .child(
            view()
                .flex_row()
                .flex_none()
                .min_w(px(0.0))
                .items_center()
                .gap(px(dimension::COMPOSER_TOOLBAR_GAP))
                .pt(px(dimension::COMPOSER_TOOLBAR_INSET_TOP))
                .px(px(dimension::COMPOSER_TOOLBAR_INSET_X))
                .pb(px(dimension::COMPOSER_TOOLBAR_INSET_BOTTOM))
                .child(add_attachments)
                .child(settings)
                .child(view().flex_1().min_w(px(0.0)))
                .child(
                    style::stop_action()
                        .style_when(move || !stop_visible.get(), |s| s.hidden())
                        .accessibility_label(move || {
                            Some(super::tr(copy, MessageId::SessionStopAccessibility, &[]).into())
                        })
                        .disabled(move || stop_disabled.get())
                        .on_press(move || stop.stop_active_work()),
                )
                .child(
                    style::send_action_with_availability(send_unavailable)
                        .accessibility_label(move || {
                            Some(super::tr(copy, send_label.get(), &[]).into())
                        })
                        .disabled(move || {
                            #[cfg(test)]
                            super::probes::send();
                            send_disabled.get()
                        })
                        .on_press(move || send.send()),
                ),
        );
    view()
        .flex_col()
        .flex_none()
        .w_full()
        .min_w(px(0.0))
        .max_w(px(dimension::READING_MAX))
        .mx(auto())
        // No band above the surface: the input starts where the stream's
        // viewport ends, and the floating controls hang over the stream.
        .px(px(dimension::COMPOSER_WRAP_INSET_X))
        .pb(px(dimension::COMPOSER_WRAP_INSET_BOTTOM))
        .gap(px(dimension::COMPOSER_HINT_INSET_TOP))
        .relative()
        .child(reading_controls)
        .child(reading_action)
        .child(
            view()
                .flex_col()
                .flex_none()
                .min_w(px(0.0))
                .on_layout(move |bounds: &Bounds<Points>| record_height(shelf_height, bounds))
                .child(controls)
                .child(super::queue::status(queue, available_height, copy))
                .child(completions),
        )
        .child(editor)
        .child(
            view()
                .flex_none()
                .min_w(px(0.0))
                .on_layout(move |bounds: &Bounds<Points>| record_height(footer_height, bounds))
                .child(
                    text(move || {
                        super::tr(
                            copy,
                            match delivery_hint
                                .current()
                                .get()
                                .and_then(|row| row.composer.mode)
                            {
                                Some(
                                    octarium_api::commands::PromptMode::Steer
                                    | octarium_api::commands::PromptMode::FollowUp,
                                ) => MessageId::SessionQueueSubmitHint,
                                Some(octarium_api::commands::PromptMode::Prompt) => {
                                    MessageId::SessionExplicitSendHint
                                }
                                None => MessageId::SessionWaitForTurnHint,
                            },
                            &[],
                        )
                    })
                    .modern_type(typography::COMPOSER_HINT)
                    .text_color(style::color(ColorRole::Quiet))
                    .mx(px(dimension::COMPOSER_HINT_INSET_X)),
                ),
        )
}

fn native_textarea_height(total: f32) -> f32 {
    if !total.is_finite() {
        return dimension::COMPOSER_LINE_MIN - dimension::COMPOSER_NATIVE_TOP;
    }
    (total - dimension::COMPOSER_NATIVE_TOP).max(0.0)
}
/// One floating reading control: a content-sized chip on its own layer, so the
/// stream passes beneath it instead of the input owning that band.
fn floating_chip<C: IntoElement>(control: C) -> nsh_core::element::View {
    view()
        .flex_row()
        .flex_none()
        .absolute()
        .top(px(
            -(dimension::COMPOSER_ACTION + dimension::COMPOSER_WRAP_INSET_TOP)
        ))
        .z_index(1)
        .child(reading_chip(control))
}

fn reading_chip<C: IntoElement>(control: C) -> impl IntoElement {
    view()
        .flex_row()
        .flex_none()
        .items_center()
        .h(px(dimension::COMPOSER_ACTION))
        .rounded(px(style::shape::CONTROL))
        .bg(style::color(ColorRole::Inset))
        .child(control)
}

fn record_height(target: Signal<f32>, bounds: &Bounds<Points>) {
    let height = bounds.size.height.0;
    if height.is_finite() && height >= 0.0 && target.get_untracked() != height {
        target.set(height);
    }
}

fn textarea_height(
    native_content: Option<EditorMeasure>,
    available_height: f32,
    short: bool,
    measured_extras: f32,
) -> f32 {
    // Real measured shelves include permission/queue/completion, attachments and
    // the hint. Toolbar/outer insets are construction metrics, not fake lines.
    let reserved = dimension::COMPOSER_ACTION
        + dimension::COMPOSER_TOOLBAR_INSET_TOP
        + dimension::COMPOSER_TOOLBAR_INSET_BOTTOM
        + dimension::BORDER * 2.0
        + dimension::COMPOSER_WRAP_INSET_BOTTOM
        + dimension::COMPOSER_HINT_INSET_TOP * 2.0
        + if measured_extras.is_finite() {
            measured_extras.max(0.0)
        } else {
            0.0
        };
    let budget = if available_height.is_finite() {
        available_height.max(0.0) * if short { 0.45 } else { 0.55 } - reserved
    } else {
        0.0
    };
    let measured = native_content.filter(|measure| measure.valid());
    let minimum = measured
        .map(|measure| measure.minimum_height + dimension::COMPOSER_NATIVE_TOP)
        .unwrap_or(dimension::COMPOSER_LINE_MIN)
        .min(dimension::COMPOSER_TEXTAREA_MAX);
    let cap = budget.clamp(minimum, dimension::COMPOSER_TEXTAREA_MAX);
    measured
        .map(|measure| measure.height + dimension::COMPOSER_NATIVE_TOP)
        .unwrap_or(minimum)
        .clamp(minimum, cap)
}

#[cfg(test)]
mod tests;
