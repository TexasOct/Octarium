//! Selected observations and intents for the retained panel's presentation.
use gpui_kit::{App, Context, EntityId, ListOffset};

use super::{ComposerMode, SessionPanel, presentation::DisplayRow};

/// A copy of the full cached display rows, including their sources and bodies.
///
/// Equality compares the actual rows within a panel's lifetime. Taking this
/// snapshot does not update the projection, reflow text or change scroll state.
#[derive(Clone, Debug, PartialEq)]
pub struct StreamPresentationSnapshot(Vec<DisplayRow>);

impl StreamPresentationSnapshot {
    /// Current display identity of the last cached row, when one exists.
    pub fn last_disclosure_key(&self) -> Option<String> {
        self.0.last().map(|row| row.key.disclosure())
    }
}

impl SessionPanel {
    /// Whether this retained panel is currently mounted as active content.
    pub fn is_active(&self) -> bool {
        self.active
    }

    /// Identity of the retained resource, without lending its mutable entity.
    pub fn resource_identity(&self) -> EntityId {
        self.resource.entity_id()
    }

    pub fn presentation_snapshot(&self) -> StreamPresentationSnapshot {
        StreamPresentationSnapshot(self.transcript.activity_groups.borrow().rows.clone())
    }

    /// Current disclosure state owned by this panel's retained resource.
    pub fn disclosure_expanded(&self, display: &str, cx: &App) -> bool {
        self.resource.read(cx).is_expanded(display)
    }

    /// Complete navigation epoch of the actual retained scroller.
    pub fn stream_navigation(&self, cx: &App) -> u64 {
        self.transcript.scroller.read(cx).navigation()
    }

    /// Positions the retained viewport at an existing display row. This is a
    /// programmatic scroll, without an additional user-navigation event.
    pub fn scroll_to_stream(&mut self, offset: ListOffset, cx: &mut Context<Self>) -> bool {
        self.transcript
            .scroller
            .update(cx, |state, cx| state.scroll_to(offset, cx))
    }

    /// Selects the local queue-draft mode through the retained resource's
    /// normal notification and editor-binding path. No command is submitted.
    pub fn set_composer_mode(&mut self, mode: ComposerMode, cx: &mut Context<Self>) {
        self.resource.update(cx, |resource, cx| {
            resource.set_composer_mode(mode);
            cx.notify();
        });
    }

    /// The queue-draft mode currently owned by this retained view.
    pub fn composer_mode(&self, cx: &App) -> ComposerMode {
        self.resource.read(cx).composer_mode()
    }
}
