use std::time::Duration;

use gpui_kit::{
    Animation, AnimationExt as _, AnyElement, App, InteractiveElement as _, IntoElement as _,
    StatefulInteractiveElement as _, Styled as _, TestSupportExt as _, div, px,
};

use super::{ConversationPhase, MaterialTokens, RuntimeState, SessionPanel, locale};
use crate::i18n::message::MessageId;

impl SessionPanel {
    pub(super) fn tab_status(&self, cx: &App) -> Option<AnyElement> {
        let resource = self.resource.read(cx);
        let tokens = MaterialTokens::current(cx);
        let (color, pulse, message) = match resource.runtime_state() {
            RuntimeState::Crashed { .. } => (tokens.error, false, MessageId::SessionRuntimeCrashed),
            RuntimeState::Starting => (tokens.tertiary, true, MessageId::SessionRuntimeStarting),
            RuntimeState::Stopping => (tokens.warning, true, MessageId::SessionRuntimeStopping),
            runtime => match &resource.conversation()?.phase {
                ConversationPhase::Failed => (tokens.error, false, MessageId::SessionPhaseFailed),
                ConversationPhase::WaitingForInput => {
                    (tokens.warning, false, MessageId::SessionPhaseWaiting)
                }
                ConversationPhase::Retrying | ConversationPhase::Compacting => (
                    tokens.warning,
                    true,
                    locale::phase(&resource.conversation()?.phase)?,
                ),
                ConversationPhase::Queued | ConversationPhase::Streaming => (
                    tokens.tertiary,
                    true,
                    locale::phase(&resource.conversation()?.phase)?,
                ),
                ConversationPhase::Settled | ConversationPhase::Aborted => match runtime {
                    RuntimeState::Running => (tokens.tertiary, true, locale::runtime(runtime)),
                    RuntimeState::WaitingForInput => {
                        (tokens.warning, false, locale::runtime(runtime))
                    }
                    RuntimeState::Retrying | RuntimeState::Compacting => {
                        (tokens.warning, true, locale::runtime(runtime))
                    }
                    _ => return None,
                },
            },
        };
        let label = self.text(message);
        let dot = div()
            .id(("session-tab-status", self.resource.entity_id()))
            .test_support()
            .aria_label(label.clone())
            .size(px(7.))
            .flex_shrink_0()
            .rounded_full()
            .bg(color)
            .tooltip(move |window, cx| {
                minipi_component::overlay::tooltip(label.clone()).build(window, cx)
            });
        Some(if pulse {
            dot.with_animation(
                "session-tab-status-pulse",
                Animation::new(Duration::from_millis(1400)).repeat_synced(),
                |dot, progress| {
                    let wave = (progress * std::f32::consts::TAU).cos();
                    dot.opacity(0.7 + wave * 0.3)
                },
            )
            .into_any_element()
        } else {
            dot.into_any_element()
        })
    }
}
