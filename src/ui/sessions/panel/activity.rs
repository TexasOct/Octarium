use super::{ConversationPhase, MaterialTokens, RuntimeState, SessionPanel, chip};
use super::{phase_appearance, runtime_color};

impl SessionPanel {
    pub(super) fn runtime_chip(
        &self,
        state: &RuntimeState,
        tokens: &MaterialTokens,
    ) -> gpui_kit::Div {
        let color = runtime_color(state, tokens);
        chip(
            color,
            color.opacity(0.12),
            &self.text(super::locale::runtime(state)),
        )
    }

    pub(super) fn phase_chip(
        &self,
        phase: &ConversationPhase,
        tokens: &MaterialTokens,
    ) -> Option<gpui_kit::Div> {
        let (color, _) = phase_appearance(phase, tokens)?;
        Some(chip(
            color,
            color.opacity(0.12),
            &self.text(super::locale::phase(phase)?),
        ))
    }
}
