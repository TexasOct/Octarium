//! One retained native editor with source-owned proposals and typed observations.
//!
//! This host has no session controller, row or command authority. A pre-workspace
//! draft can use `Source { key: None, .. }` without inventing a SessionKey; its
//! owner must still correlate every observation through the adoption binding.
use std::rc::Rc;

use nsh_core::prelude::*;
use octarium_ui_theme::style::{ColorRole, dimension};

use super::ComposerOptions;
use crate::composer::{
    binding::Proposal,
    macos,
    protocol::{AttachmentPaste, CompletionEvent, CompletionPolicy, EditorEvent, EditorMeasure},
};

/// Observations only, never permission to save, submit or acquire a session.
#[derive(Clone, Debug)]
pub enum SourceEditorEvent {
    Editor(EditorEvent),
    Measure(EditorMeasure),
    AttachmentPaste(Box<AttachmentPaste>),
    Completion(CompletionEvent),
    Send(EditorEvent),
}

/// The source owner supplies immutable proposals and receives their exact native
/// observations. No callback is synthesized by the non-native layout fallback.
#[derive(Clone)]
pub struct SourceEditor {
    pub proposal: Rc<dyn Fn() -> Option<Proposal>>,
    pub completion: Rc<dyn Fn() -> Option<CompletionPolicy>>,
    pub event: Rc<dyn Fn(SourceEditorEvent)>,
}

/// Mount once per retained source owner; height and styling update in place.
/// `height` includes the existing composer's asymmetric native top inset.
pub fn source_editor(
    source: SourceEditor,
    height: Memo<f32>,
    options: ComposerOptions,
    test_id: &'static str,
) -> impl IntoElement {
    source_editor_inner(source, height, options, test_id, None, None)
}

pub(super) fn source_editor_with_ref(
    source: SourceEditor,
    height: Memo<f32>,
    options: ComposerOptions,
    test_id: &'static str,
    handle: ElementRef,
    placeholder: impl Fn() -> String + 'static,
) -> impl IntoElement {
    source_editor_inner(
        source,
        height,
        options,
        test_id,
        Some(handle),
        Some(Rc::new(placeholder)),
    )
}

fn source_editor_inner(
    source: SourceEditor,
    height: Memo<f32>,
    options: ComposerOptions,
    test_id: &'static str,
    handle: Option<ElementRef>,
    placeholder: Option<Rc<dyn Fn() -> String>>,
) -> impl IntoElement {
    let ComposerOptions {
        ui_font_family,
        focus,
    } = options;
    let occlusion = use_context::<octarium_ui_theme::occlusion::Occlusion>();
    let shortcuts = use_context::<super::ComposerShortcuts>();
    let native_ref = handle.unwrap_or_else(element_ref);
    if let Some(focus) = &focus {
        (focus.register)(native_ref);
        set_interval(std::time::Duration::from_millis(100), move || {
            native_ref.command("observeFocus", serde_json::Value::Null);
        });
    }
    let SourceEditor {
        proposal,
        completion,
        event,
    } = source;
    view()
        .relative()
        .flex_col()
        .flex_none()
        .w_full()
        .h(move || px(height.get()))
        .pt(px(dimension::COMPOSER_NATIVE_TOP))
        .child(octarium_ui_theme::native::present(
            native(macos::NAME)
                .prop("occluded", move || {
                    serde_json::json!(occlusion.is_some_and(|o| o.blocked()))
                })
                .element_ref(&native_ref)
                .test_id(test_id)
                .prop("proposal", move || {
                    proposal()
                        .and_then(|proposal| serde_json::to_value(proposal).ok())
                        .unwrap_or(serde_json::Value::Null)
                })
                .prop("sendShortcut", move || {
                    serde_json::json!(shortcuts.and_then(|keys| {
                        keys.0
                            .get()
                            .stroke(
                                octarium_domain::settings::shortcuts::Shortcut::ComposerSend,
                                octarium_domain::settings::shortcuts::Platform::current(),
                            )
                            .map(str::to_owned)
                    }))
                })
                .prop("completion", move || {
                    completion()
                        .and_then(|policy| serde_json::to_value(policy).ok())
                        .unwrap_or(serde_json::Value::Null)
                })
                .prop("fontFamily", move || {
                    ui_font_family
                        .get()
                        .map(serde_json::Value::String)
                        .unwrap_or(serde_json::Value::Null)
                })
                .prop("textColor", || native_color(ColorRole::Text))
                .prop("placeholder", move || {
                    serde_json::Value::from(placeholder.as_ref().map(|label| label()))
                })
                .prop("placeholderColor", || native_color(ColorRole::Quiet))
                .on_native_event(move |native: &NativeEvent| {
                    if native.name.as_ref() == "focused" {
                        if let Some(focus) = &focus {
                            (focus.focused)();
                        }
                    } else if !(native.name.as_ref() == "send"
                        && occlusion.is_some_and(|o| o.blocked()))
                        && let Some(observation) = decode_event(native.name.as_ref(), &native.data)
                    {
                        event(observation);
                    }
                }),
            view()
                .w_full()
                .flex_none()
                .h(move || px(native_textarea_height(height.get()))),
            move |native| {
                native
                    .w_full()
                    .flex_none()
                    .h(move || px(native_textarea_height(height.get())))
            },
        ))
}

fn native_color(role: ColorRole) -> serde_json::Value {
    let dark = dark();
    let pair = octarium_ui_theme::design::color(role);
    serde_json::json!({
        "rgb": if dark { pair.dark } else { pair.light },
        "alpha": octarium_ui_theme::design::opacity(role)[usize::from(dark)],
    })
}

/// Decorative copy only; the native editor owns visibility and layout.
pub(super) fn editor_placeholder(
    copy: super::Translations,
    queue: impl Fn() -> bool + 'static,
) -> impl Fn() -> String {
    use octarium_i18n::message::MessageId;
    move || {
        super::tr(
            copy,
            if queue() {
                MessageId::SessionComposerQueuePlaceholder
            } else {
                MessageId::SessionComposerPlaceholder
            },
            &[],
        )
    }
}

fn decode_event(name: &str, data: &serde_json::Value) -> Option<SourceEditorEvent> {
    match name {
        "send" => serde_json::from_value(data.clone())
            .ok()
            .map(SourceEditorEvent::Send),
        "editor" => serde_json::from_value(data.clone())
            .ok()
            .map(SourceEditorEvent::Editor),
        "measure" => serde_json::from_value(data.clone())
            .ok()
            .map(SourceEditorEvent::Measure),
        "attachmentPaste" => serde_json::from_value(data.clone())
            .ok()
            .map(SourceEditorEvent::AttachmentPaste),
        "completion" => serde_json::from_value(data.clone())
            .ok()
            .map(SourceEditorEvent::Completion),
        _ => None,
    }
}

pub(super) fn native_textarea_height(total: f32) -> f32 {
    if !total.is_finite() {
        return dimension::COMPOSER_LINE_MIN - dimension::COMPOSER_NATIVE_TOP;
    }
    (total - dimension::COMPOSER_NATIVE_TOP).max(0.0)
}

#[cfg(test)]
mod tests;
