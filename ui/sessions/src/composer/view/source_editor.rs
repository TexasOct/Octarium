//! One retained native editor with source-owned proposals and typed observations.
//!
//! This host has no session controller, row or command authority. A pre-workspace
//! draft can use `Source { key: None, .. }` without inventing a SessionKey; its
//! owner must still correlate every observation through the adoption binding.
use std::rc::Rc;

use nsh_core::prelude::*;
use octarium_ui_theme::style::{self, ColorRole, ModernStyled, dimension, typography};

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
    placeholder: impl IntoElement,
) -> impl IntoElement {
    source_editor_inner(
        source,
        height,
        options,
        test_id,
        Some(handle),
        Some(placeholder.into_element()),
    )
}

fn source_editor_inner(
    source: SourceEditor,
    height: Memo<f32>,
    options: ComposerOptions,
    test_id: &'static str,
    handle: Option<ElementRef>,
    placeholder: Option<AnyElement>,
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
        .children(placeholder)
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
                .prop("textColor", move || {
                    let pair = octarium_ui_theme::design::color(ColorRole::Text);
                    serde_json::Value::from(if dark() { pair.dark } else { pair.light })
                })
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

/// A decorative label behind the transparent native editor. It does not
/// participate in hit testing, accessibility focus, or the editor protocol.
pub(super) fn editor_placeholder(
    copy: super::Translations,
    empty: Memo<bool>,
    queue: Memo<bool>,
    family: Memo<Option<String>>,
) -> impl IntoElement {
    use octarium_i18n::message::MessageId;
    view()
        .absolute()
        .left(px(dimension::COMPOSER_INSET_X))
        .right(px(dimension::COMPOSER_INSET_X))
        .top(px(dimension::COMPOSER_INSET_TOP))
        .pointer_events(nsh_core::element::PointerEvents::None)
        .accessibility_elements_hidden(true)
        .style_when(move || !empty.get(), |s| s.hidden())
        .child(
            text(move || {
                super::tr(
                    copy,
                    if queue.get() {
                        MessageId::SessionComposerQueuePlaceholder
                    } else {
                        MessageId::SessionComposerPlaceholder
                    },
                    &[],
                )
            })
            .modern_type(typography::COMPOSER)
            .font_family(move || family.get().unwrap_or_else(|| "system-ui".to_owned()))
            .text_color(style::color(ColorRole::Quiet))
            .truncate(),
        )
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
