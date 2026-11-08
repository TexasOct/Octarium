use gpui_kit::Focusable as _;

use super::{Context, SessionPanel, SessionResource, Window, notices::SessionNotice};
use crate::i18n::message::{MessageId, UiText};
#[cfg(test)]
use crate::theme::MaterialTokens;

/// Copied editor state for shell presentation and focus restoration.
pub struct ComposerSnapshot {
    pub identity: gpui_kit::EntityId,
    pub text: String,
    pub selection: std::ops::Range<usize>,
    pub cursor: usize,
}

/// Draft slot a composer writes into; payloads stay on the retained resource.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum DraftSlot {
    Prompt,
    Steer,
    FollowUp,
}

/// The shared draft surface owns the initial writing area and the round action
/// sizes; these aliases keep the session-only call sites readable.
pub(super) use octarium_ui_composer::composer::{
    ACTION_ICON_SIZE as COMPOSER_ACTION_ICON_SIZE, ACTION_SIZE as COMPOSER_ACTION_SIZE,
    COMPOSER_MIN_HEIGHT,
};

pub(super) fn composer_spacing() -> gpui_kit::Div {
    octarium_ui_composer::composer::region()
}

/// Test hook: the shared frame without children so focused tests can measure
/// the surface the production [`octarium_ui_composer::composer::InputArea`] draws.
#[cfg(test)]
pub(super) fn composer_input_frame(tokens: &MaterialTokens) -> gpui_kit::Div {
    octarium_ui_composer::composer::frame(tokens)
}

mod view;

impl SessionPanel {
    /// Returns the retained composer focus handle for accessibility and shell
    /// keyboard routing. Callers use the panel's own focus method when making
    /// this handle active.
    pub fn composer_focus_handle(&self, cx: &gpui_kit::App) -> gpui_kit::FocusHandle {
        self.composer_state.composer.read(cx).focus_handle(cx)
    }

    /// Reads the current editor without changing its focus or retained identity.
    pub fn composer_snapshot(&self, cx: &gpui_kit::App) -> super::ComposerSnapshot {
        let composer = self.composer_state.composer.read(cx);
        super::ComposerSnapshot {
            identity: self.composer_state.composer.entity_id(),
            text: composer.value().to_string(),
            selection: composer.selected_range(),
            cursor: composer.cursor(),
        }
    }

    /// Draft slot the composer edits for this session.
    pub(super) fn draft_slot(resource: &SessionResource) -> DraftSlot {
        match resource.delivery().slot {
            crate::domain::session::DraftMode::Prompt => DraftSlot::Prompt,
            crate::domain::session::DraftMode::Steer => DraftSlot::Steer,
            crate::domain::session::DraftMode::FollowUp => DraftSlot::FollowUp,
        }
    }

    pub(super) fn draft_value(resource: &SessionResource, slot: DraftSlot) -> String {
        let drafts = resource.drafts();
        match slot {
            DraftSlot::Prompt => drafts.prompt.clone(),
            DraftSlot::Steer => drafts.steer.clone(),
            DraftSlot::FollowUp => drafts.follow_up.clone(),
        }
    }

    /// Flushes only input that changed since the last resource synchronization.
    /// The write deliberately does not notify other observers on every keystroke.
    pub(super) fn store_draft(&mut self, cx: &mut Context<Self>) -> bool {
        if !self.resource.read(cx).drafts_ready() || !self.composer_state.drafts_ready {
            return false;
        }
        let value = self.composer_state.composer.read(cx).value().to_string();
        self.resource.update(cx, |resource, _| {
            self.composer_state
                .draft_binding
                .save(&value, resource.drafts_mut())
        })
    }

    pub(super) fn set_composer_value(
        &mut self,
        value: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.composer_state.composer.read(cx).value().as_ref() != value {
            self.composer_state
                .composer
                .update(cx, |composer, cx| composer.set_value(value, window, cx));
        }
    }

    /// Save the old slot before binding the textarea to the runtime's new slot.
    /// A pending user edit wins over an asynchronous update to the same slot.
    pub(super) fn load_draft(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.resource.read(cx).drafts_ready() || !self.composer_state.drafts_ready {
            return;
        }
        let slot = Self::draft_slot(self.resource.read(cx));
        let source = self.composer_state.draft_binding.slot();
        let editor = self.composer_state.composer.read(cx).value().to_string();
        let replacement = self.resource.update(cx, |resource, _| {
            self.composer_state
                .draft_binding
                .reconcile(slot, &editor, resource.drafts_mut())
        });
        if source != DraftSlot::Prompt
            && self.composer_state.draft_binding.slot() == DraftSlot::Prompt
        {
            self.transfer_pending_images(source);
        }
        if let Some(value) = replacement {
            self.set_composer_value(value, window, cx);
        }
    }

    /// Submits the composer prompt through the shell's command path.
    ///
    /// A refused prompt keeps the draft in both the composer and the resource,
    /// and surfaces the refusal instead of silently discarding the text.
    pub(crate) fn submit_draft(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.resource.read(cx).drafts_ready() || self.pending_settings.is_some() {
            return;
        }
        self.store_draft(cx);
        let submitted_slot = self.composer_state.draft_binding.slot();
        let prompt = self.composer_state.composer.read(cx).value().to_string();
        let images = self
            .resource
            .read(cx)
            .draft_images(submitted_slot.image_mode())
            .to_vec();
        if self.submit_native(&prompt, &images, window, cx) {
            return;
        }
        if self.composer_state.native_pending
            || self.queue_busy
            || self.attachments_loading()
            || (prompt.trim().is_empty() && images.is_empty())
        {
            return;
        }
        let invalid_input = self
            .resource
            .read(cx)
            .validate_input(&prompt, &images)
            .err();
        if let Some(error) = invalid_input {
            self.set_notice(
                Some(SessionNotice::warning(UiText::message(
                    crate::input_policy::input_error_message(error),
                ))),
                cx,
            );
            return;
        }
        if !self.resource.read(cx).delivery().sendable {
            self.set_notice(
                Some(SessionNotice::warning(UiText::message(
                    MessageId::SessionCommandRefused,
                ))),
                cx,
            );
            return;
        }
        let connected = if images.is_empty() {
            self.submit_sink.is_some()
        } else {
            self.image_submit_sink.is_some()
        };
        if !connected {
            self.set_notice(
                Some(SessionNotice::warning(UiText::message(
                    MessageId::SessionCommandDisconnected,
                ))),
                cx,
            );
            return;
        }
        let accepted = if images.is_empty() {
            self.submit_sink.clone().expect("connected")(&self.session_id, prompt.clone(), cx)
        } else {
            self.image_submit_sink.clone().expect("connected")(
                &self.session_id,
                prompt.clone(),
                images.clone(),
                cx,
            )
        };
        if accepted {
            self.set_notice(None, cx);
            self.resource.update(cx, |resource, _| {
                let drafts = resource.drafts_mut();
                drafts.replace_if_matches(
                    submitted_slot.image_mode(),
                    &prompt,
                    &images,
                    String::new(),
                    Vec::new(),
                );
            });
            let editor = self.composer_state.composer.read(cx).value().to_string();
            if let Some(value) =
                self.composer_state
                    .draft_binding
                    .accepted(submitted_slot, &prompt, &editor)
            {
                self.set_composer_value(value, window, cx);
            }
            self.load_draft(window, cx);
        } else {
            let editor = self.composer_state.composer.read(cx).value().to_string();
            let restored = self.resource.update(cx, |resource, _| {
                let drafts = resource.drafts_mut();
                self.composer_state.draft_binding.save(&editor, drafts);
                drafts.restore_payload(submitted_slot.image_mode(), prompt.clone(), images.clone());
                drafts.draft(submitted_slot.image_mode()).to_owned()
            });
            let value = self
                .composer_state
                .draft_binding
                .refused(submitted_slot, restored);
            self.set_composer_value(value, window, cx);
            self.load_draft(window, cx);
            self.set_notice(
                Some(SessionNotice::error(UiText::message(
                    MessageId::SessionCommandRefused,
                ))),
                cx,
            );
        }
        cx.notify();
    }

    /// Seed the prompt draft from a pre-session page and submit it through the
    /// same admission, refusal and restoration path as a typed message. The
    /// caller only does this once the panel exists, so every failure from here
    /// on is ordinary composer behavior.
    pub fn submit_initial_prompt(
        &mut self,
        text: String,
        images: Vec<octarium_domain::session::PromptImage>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.resource.read(cx).drafts_ready() || !self.composer_state.drafts_ready {
            self.composer_state.initial_prompt = Some((text, images));
            return;
        }
        self.resource.update(cx, |resource, _| {
            resource.set_draft_images(octarium_domain::session::DraftMode::Prompt, images);
        });
        self.set_composer_value(text, window, cx);
        self.submit_draft(window, cx);
    }
}
