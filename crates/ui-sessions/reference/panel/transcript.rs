//! Session host adapters for the independent stream presentation module.
use gpui_kit::{Context, Entity, Window};
#[cfg(test)]
use gpui_kit::{ListOffset, px};

#[cfg(test)]
use super::presentation::SectionKind;
use super::{
    RuntimeState, SessionPanel, SessionResource,
    notices::SessionNotice,
    presentation::DisplayKey,
    stream::TranscriptSync,
    stream_render::{DisclosureRead, TranscriptEvent, TranscriptEvents},
};
use crate::i18n::message::{MessageId, UiText, UiValue};

impl SessionPanel {
    pub(super) fn text(&self, id: MessageId) -> String {
        self.locale.text(id)
    }

    pub(super) fn sync_work_timer(&mut self, cx: &mut Context<Self>) {
        let started = self
            .resource
            .read(cx)
            .snapshot()
            .and_then(|snapshot| snapshot.conversation.work_started_at);
        self.work_timer
            .update(cx, |timer, cx| timer.sync(started, self.active, cx));
    }

    pub(super) fn transcript_events(cx: &Context<Self>) -> TranscriptEvents {
        let panel = cx.weak_entity();
        std::rc::Rc::new(move |event, cx| {
            let _ = panel.update(cx, |panel, cx| match event {
                TranscriptEvent::OpenImage(image, text) => {
                    panel.open_image_viewer(image, text);
                    cx.notify();
                }
                TranscriptEvent::RetryModelDiscovery => {
                    panel.retry_model_discovery(cx);
                    cx.notify();
                }
                TranscriptEvent::ToggleInformation(key) => {
                    panel.resource.update(cx, |resource, cx| {
                        let next = !resource.is_expanded(&key.disclosure());
                        resource.set_expanded(key.disclosure(), next);
                        cx.notify();
                    });
                    panel.remeasure_information(key, cx);
                }
                TranscriptEvent::ToggleGroup(key) => panel.toggle_activity_group(key, cx),
                TranscriptEvent::RemeasureInformation(key) => panel.remeasure_information(key, cx),
                TranscriptEvent::RemeasureGroup(key) => {
                    panel.transcript.remeasure_group(key, cx);
                    cx.notify();
                }
            });
        })
    }

    pub(super) fn transcript_disclosures(&self) -> DisclosureRead {
        let resource = self.resource.clone();
        std::rc::Rc::new(move |key, cx| resource.read(cx).is_expanded(&key.disclosure()))
    }

    pub(super) fn remeasure_information(&mut self, key: DisplayKey, cx: &mut Context<Self>) {
        self.transcript.remeasure_information(key, cx);
        cx.notify();
    }

    /// Root's default Copy trims the selection; payload whitespace is source data.
    pub(super) fn copy_details(
        &mut self,
        _: &gpui_kit::base::input::Copy,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let text = gpui_kit::base::TextSelection::selected_text(window, cx);
        if !text.is_empty() {
            cx.write_to_clipboard(gpui_kit::ClipboardItem::new_string(text));
            cx.stop_propagation();
        }
    }

    pub(super) fn sync_rows(&mut self, cx: &mut Context<Self>) {
        self.sync_rows_with_geometry(false, cx);
    }

    fn sync_rows_with_geometry(&mut self, after_layout: bool, cx: &mut Context<Self>) {
        // A reclaimed panel owns no projection until it becomes visible again.
        // Without this guard the notify that follows a reclaim would render and
        // immediately rebuild the caches it just released.
        if !self.active && self.transcript.is_cold_reclaimed() {
            return;
        }
        let resource = self.resource.clone();
        resource.update(cx, |resource, cx| {
            #[cfg(test)]
            let performance = resource.performance();
            let Some((read, expanded)) = resource.transcript_parts_mut() else {
                return;
            };
            {
                #[allow(unused_mut)]
                let mut value =
                    TranscriptSync::new(&mut self.transcript, read, expanded, self.active);
                #[cfg(test)]
                {
                    value.performance = stream_performance_observer(performance.clone());
                }
                value
            }
            .sync_rows_with_geometry(after_layout, cx);
        });
    }

    pub(super) fn toggle_activity_group(&mut self, key: DisplayKey, cx: &mut Context<Self>) {
        let resource = self.resource.clone();
        resource.update(cx, |resource, cx| {
            #[cfg(test)]
            let performance = resource.performance();
            let Some((read, expanded)) = resource.transcript_parts_mut() else {
                return;
            };
            if ({
                #[allow(unused_mut)]
                let mut value =
                    TranscriptSync::new(&mut self.transcript, read, expanded, self.active);
                #[cfg(test)]
                {
                    value.performance = stream_performance_observer(performance.clone());
                }
                value
            })
            .toggle_activity_group(key, cx)
            {
                cx.notify();
            }
        });
        cx.notify();
    }

    pub(super) fn schedule_frame(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some((revision, navigation)) = self.transcript.begin_frame(self.active, cx) else {
            return;
        };
        let window_size = window.viewport_size();
        cx.on_next_frame(window, move |panel, window, cx| {
            if !panel
                .transcript
                .accept_frame(panel.active, revision, navigation, cx)
            {
                panel.schedule_frame(window, cx);
                return;
            }
            if window.viewport_size() != window_size {
                panel.transcript.restore_request = None;
                return;
            }
            let expanded = panel.transcript_disclosures();
            if panel
                .transcript
                .validate_frame_restore(revision, navigation, &expanded, cx)
            {
                cx.notify();
            }
            panel.sync_rows_with_geometry(true, cx);
        });
    }

    /// Navigation indexes remain source locations, even after result absorption.
    #[cfg(test)]
    pub(super) fn scroll_to_source(
        &mut self,
        timeline_index: usize,
        block_index: usize,
        cx: &mut Context<Self>,
    ) -> Option<SectionKind> {
        let (index, section) = self
            .transcript
            .presentation
            .borrow()
            .source_location(timeline_index, block_index)?;
        let parent = self.transcript.activity_groups.borrow().parent(index);
        if let Some(parent) = parent
            && !self.resource.read(cx).is_expanded(&parent.disclosure())
        {
            self.toggle_activity_group(parent, cx);
        }
        if let Some(parent) = parent {
            let groups = self.transcript.activity_groups.borrow();
            if let Some(group) = groups.headers.get(&parent) {
                group.scroll.scroll_to(ListOffset {
                    item_ix: index - group.range.start,
                    offset_in_item: px(0.),
                });
            }
        }
        let row = &self.transcript.presentation.borrow().rows[index];
        let index = self.transcript.activity_groups.borrow().location(index)?;
        self.transcript.navigation_source = row
            .sources
            .iter()
            .find(|s| s.timeline_index == Some(timeline_index) && s.block_index == block_index)
            .map(|s| (s.key, self.transcript.scroller.read(cx).navigation() + 1));
        let offset = self
            .transcript
            .geometry
            .borrow()
            .get(&row.key)
            .filter(|g| {
                g.stamp.revision == self.transcript.activity_groups.borrow().revision
                    && g.stamp.navigation == self.transcript.scroller.read(cx).navigation()
                    && g.stamp.mount == self.transcript.mount_revision
                    && g.expanded == self.resource.read(cx).is_expanded(&row.key.disclosure())
            })
            .and_then(|g| {
                self.transcript
                    .navigation_source
                    .and_then(|(s, _)| g.sections.get(&s))
                    .map(|bounds| bounds.origin.y - g.bounds.origin.y)
            })
            .unwrap_or(px(0.));
        self.transcript.scroller.update(cx, |state, cx| {
            state.record_navigation();
            state.scroll_to(
                ListOffset {
                    item_ix: index,
                    offset_in_item: offset,
                },
                cx,
            );
        });
        section
    }

    pub(super) fn observed_resource_change(
        &mut self,
        _resource: &Entity<SessionResource>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.prune_permission_responses(cx);
        self.observe_permission_timeout(cx);
        self.prune_pending_settings(window, cx);
        self.sync_completion_runtime(cx);
        self.maybe_dispatch_queued_compact(window, cx);
        if !self.resource.read(cx).drafts_ready() {
            cx.notify();
            return;
        }
        if !self.composer_state.drafts_ready {
            // The empty loading editor never writes over hydrated payloads,
            // even for an inactive/unfocused retained panel.
            self.composer_state.drafts_ready = true;
            let slot = Self::draft_slot(self.resource.read(cx));
            let value = Self::draft_value(self.resource.read(cx), slot);
            self.composer_state.draft_binding =
                super::draft_binding::DraftBinding::new(slot, value.clone());
            self.set_composer_value(value, window, cx);
            self.sync_attachment_previews(cx);
            if let Some((text, images)) = self.composer_state.initial_prompt.take() {
                self.submit_initial_prompt(text, images, window, cx);
            }
        }
        let slot = Self::draft_slot(self.resource.read(cx));
        let composer_focus = self
            .composer_state
            .composer
            .read(cx)
            .presentation()
            .focus_handle()
            .clone();
        let synchronize = self.active
            && (composer_focus.is_focused(window)
                || self.focus_handle.is_focused(window)
                || slot != self.composer_state.draft_binding.slot());
        let editor = self.composer_state.composer.read(cx).value().to_string();
        let source = self.composer_state.draft_binding.slot();
        let change = self.resource.update(cx, |resource, _| {
            self.composer_state.draft_binding.resource_changed(
                slot,
                &editor,
                resource.drafts_mut(),
                synchronize,
            )
        });
        if source != super::DraftSlot::Prompt
            && self.composer_state.draft_binding.slot() == super::DraftSlot::Prompt
        {
            self.transfer_pending_images(source);
        }
        if change.preserved {
            cx.notify();
            return;
        }
        self.sync_extension_dialog(window, cx);
        if let Some(value) = change.replacement {
            self.set_composer_value(value, window, cx);
        }
        if let RuntimeState::Crashed { reason } = self.resource.read(cx).runtime_state().clone() {
            self.set_notice(
                Some(SessionNotice::error(
                    UiText::message(MessageId::SessionRuntimeCrashNotice)
                        .with_arg("reason", UiValue::Text(reason)),
                )),
                cx,
            );
        }
        cx.notify();
    }
}

#[cfg(test)]
pub(super) fn stream_performance_observer(
    counters: std::rc::Rc<crate::test_support::performance::PerformanceCounters>,
) -> super::stream::PerformanceObserver {
    use super::stream::{PerformanceEvent, PerformanceObserver};
    let observer: PerformanceObserver = std::rc::Rc::new(move |event| match event {
        PerformanceEvent::RowProjection => counters
            .row_projections
            .set(counters.row_projections.get() + 1),
        PerformanceEvent::RowDuration(duration) => {
            counters.row_durations.borrow_mut().push(duration)
        }
        PerformanceEvent::ScrollerUpdate => counters
            .scroller_updates
            .set(counters.scroller_updates.get() + 1),
    });
    observer
}
