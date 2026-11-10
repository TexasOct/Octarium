//! Retained child transcript. History effects are deliberately discarded here.
use std::{collections::HashSet, rc::Rc};

use gpui_kit::{
    App, AppContext as _, Context, FocusHandle, InteractiveElement as _, IntoElement,
    ParentElement, Render, Styled, TestSupportExt as _, Window, div,
};
use octarium_domain::{
    HistoryApplyMode,
    session::{history::HistoryBatch, projection::ConversationState},
    settings::locale::SupportedLocale,
};
use octarium_ui_message::{
    self as messages,
    stream_render::{TranscriptEvent, TranscriptInput},
    transcript_input::{TranscriptRead, TranscriptRevision},
};

/// Replay only adapter-normalized facts. Raw message/tool envelopes are retained
/// for Source/Copy, never interpreted or promoted into execution authority here.
fn apply_evidence(
    conversation: &mut ConversationState,
    evidence: &octarium_domain::session::subagents::InspectionMessage,
) {
    let Some(normalized) = &evidence.normalized else {
        return;
    };
    if apply_execution(conversation, normalized) {
        conversation
            .timeline
            .push(octarium_domain::TimelineItem::Message(
                normalized.message.clone(),
            ));
    }
}
fn apply_execution(
    conversation: &mut ConversationState,
    evidence: &octarium_domain::session::subagents::ChildMessageEvidence,
) -> bool {
    use octarium_domain::session::{event::SessionEvent, message::ContentBlock};
    for event in &evidence.execution {
        if let SessionEvent::ToolUpdate {
            tool_call_id: id,
            tool_name: expected,
            ..
        }
        | SessionEvent::ToolEnd {
            tool_call_id: id,
            tool_name: expected,
            ..
        }
        | SessionEvent::ToolPresentationUpdated {
            tool_call_id: id,
            tool_name: expected,
            ..
        }
        | SessionEvent::ToolOutputUpdated {
            tool_call_id: id,
            tool_name: expected,
            ..
        } = event
            && !conversation.activities.contains_key(id)
        {
            // History may own the invocation while only its output is live.
            // Admit one exact ID/name, never the first of duplicate invocations.
            let mut calls = conversation
                .timeline
                .iter()
                .filter_map(|item| match item {
                    octarium_domain::TimelineItem::Message(message)
                    | octarium_domain::TimelineItem::HistoryMessage(message) => Some(message),
                    _ => None,
                })
                .flat_map(|message| {
                    message.blocks.iter().filter_map(move |block| match block {
                        ContentBlock::ToolCall {
                            id: actual,
                            name,
                            arguments,
                            ..
                        } if actual == id => Some((
                            name.clone(),
                            arguments.clone(),
                            message.tool_presentations.get(id).cloned(),
                        )),
                        _ => None,
                    })
                });
            let call = calls
                .next()
                .filter(|(name, _, _)| name == expected && calls.next().is_none());
            if let Some((name, args, presentation)) = call {
                conversation.apply(SessionEvent::ToolStart {
                    tool_call_id: id.clone(),
                    tool_name: name.clone(),
                    args,
                });
                if let Some(presentation) = presentation {
                    conversation.apply(SessionEvent::ToolPresentationUpdated {
                        tool_call_id: id.clone(),
                        tool_name: name,
                        presentation,
                    });
                }
            }
        }
        conversation.apply(event.clone());
    }
    evidence.append_message
}

pub(crate) struct ChildTranscript {
    transcript: messages::stream_owner::TranscriptState,
    conversation: ConversationState,
    identity: String,
    evidence: String,
    history_key: String,
    canonical_activities: std::collections::BTreeMap<String, octarium_domain::ActivityItem>,
    canonical_ids: HashSet<String>,
    canonical_timeline_ids: HashSet<String>,
    live: Vec<messages::transcript_input::LiveMessage>,
    #[cfg(test)]
    history_replays: usize,
    expanded: HashSet<String>,
    focus: FocusHandle,
    selection_scope: Option<octarium_component::selection::PaneSelection>,
    locale: messages::locale::SessionLocale,
    viewer: Option<messages::image_viewer::ViewerImage>,
}
impl ChildTranscript {
    pub(crate) fn new(cx: &mut Context<Self>) -> Self {
        Self {
            transcript: messages::stream_owner::TranscriptState::new(
                cx.new(|cx| messages::scroller::TranscriptScrollerState::new(0, cx)),
                Rc::default(),
                Rc::default(),
            ),
            conversation: ConversationState::default(),
            identity: String::new(),
            evidence: String::new(),
            history_key: String::new(),
            canonical_activities: Default::default(),
            canonical_ids: HashSet::new(),
            canonical_timeline_ids: HashSet::new(),
            live: Vec::new(),
            #[cfg(test)]
            history_replays: 0,
            expanded: HashSet::new(),
            focus: cx.focus_handle(),
            selection_scope: None,
            locale: messages::locale::SessionLocale::new(SupportedLocale::EnUs),
            viewer: None,
        }
    }
    #[cfg(test)]
    pub(crate) fn sync(
        &mut self,
        identity: String,
        evidence: String,
        batch: &HistoryBatch,
        locale: SupportedLocale,
        cx: &mut Context<Self>,
    ) {
        self.sync_with_live(identity, evidence, batch, &[], locale, cx);
    }

    #[cfg(test)]
    pub(crate) fn sync_with_live(
        &mut self,
        identity: String,
        evidence: String,
        batch: &HistoryBatch,
        live: &[octarium_domain::session::subagents::observation::ObservationStreamMessage],
        locale: SupportedLocale,
        cx: &mut Context<Self>,
    ) {
        let history_key = crate::stream::history_evidence(batch, &[]);
        self.sync_observation(
            identity,
            evidence,
            &history_key,
            batch,
            live,
            None,
            locale,
            cx,
        );
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn sync_observation(
        &mut self,
        identity: String,
        evidence: String,
        history_key: &str,
        batch: &HistoryBatch,
        live: &[octarium_domain::session::subagents::observation::ObservationStreamMessage],
        _task_entry_id: Option<&str>,
        locale: SupportedLocale,
        cx: &mut Context<Self>,
    ) {
        self.locale.set_locale(locale);
        if self.identity == identity && self.evidence == evidence && self.history_key == history_key
        {
            return;
        }
        if self.identity != identity || self.history_key != history_key {
            let Ok(selected) = batch.child_ancestry() else {
                return;
            };
            if self.identity != identity {
                self.expanded.clear();
                self.viewer = None;
            }
            // Replay only committed changes, never token-only updates or effects.
            self.conversation = ConversationState::default();
            let _ = self
                .conversation
                .apply_history_batch(selected, HistoryApplyMode::Full);
            self.canonical_activities
                .clone_from(&self.conversation.activities);
            self.canonical_ids = self
                .conversation
                .history_entries
                .iter()
                .filter_map(|entry| entry.id.clone())
                .collect();
            self.canonical_timeline_ids = self
                .conversation
                .timeline
                .iter()
                .filter_map(|item| match item {
                    octarium_domain::TimelineItem::Message(message)
                    | octarium_domain::TimelineItem::HistoryMessage(message) => {
                        message.source_entry_id.clone()
                    }
                    octarium_domain::TimelineItem::Compaction(item) => item
                        .summary
                        .as_ref()
                        .and_then(|message| message.source_entry_id.clone()),
                    _ => None,
                })
                .collect();
            self.history_key = history_key.to_owned();
            #[cfg(test)]
            {
                self.history_replays += 1;
            }
        }
        self.identity = identity;
        self.evidence = evidence;
        self.conversation
            .activities
            .clone_from(&self.canonical_activities);
        self.live.clear();
        for projection in live {
            let Some(evidence) = &projection.normalized else {
                continue;
            };
            let committed = projection
                .canonical_id
                .as_ref()
                .is_some_and(|id| self.canonical_ids.contains(id));
            if committed
                && projection
                    .canonical_id
                    .as_ref()
                    .is_some_and(|id| !self.canonical_timeline_ids.contains(id))
            {
                // A hidden/context-only committed entry must not reappear via
                // the observer's compatibility projection.
                continue;
            }
            let message = evidence.message.clone();
            if !committed {
                apply_execution(&mut self.conversation, evidence);
                if !evidence.append_message {
                    continue;
                }
            }
            self.live.push(messages::transcript_input::LiveMessage::new(
                serde_json::to_string(&(&self.identity, projection.message_key.as_ref().unwrap_or(&projection.key), projection.block_offset)).expect("string identity"), message,
            ).with_canonical_id(projection.canonical_id.clone())
             .with_block_offset(projection.block_offset)
             .with_streaming(projection.phase == octarium_domain::session::subagents::observation::ObservationStreamPhase::Streaming));
        }
        self.sync_rows(false, cx);
        cx.notify();
    }
    pub(crate) fn sync_messages(
        &mut self,
        identity: String,
        evidence: &[octarium_domain::session::subagents::InspectionMessage],
        evidence_key: &str,
        locale: SupportedLocale,
        cx: &mut Context<Self>,
    ) {
        self.locale.set_locale(locale);
        let revision = evidence_key.to_owned();
        if self.identity == identity && self.evidence == revision {
            return;
        }
        if self.identity != identity {
            self.expanded.clear();
            self.viewer = None;
        }
        self.identity = identity;
        self.evidence = revision;
        self.conversation = ConversationState::default();
        self.history_key.clear();
        self.live.clear();
        for message in evidence {
            apply_evidence(&mut self.conversation, message);
        }
        self.sync_rows(false, cx);
        cx.notify();
    }

    #[cfg(test)]
    pub(crate) fn retained_history(&self) -> &[octarium_domain::session::history::EntryMeta] {
        &self.conversation.history_entries
    }
    #[cfg(test)]
    pub(crate) fn transcript_state(&self) -> &messages::stream_owner::TranscriptState {
        &self.transcript
    }
    fn sync_rows(&mut self, after_layout: bool, cx: &mut Context<Self>) {
        let evidence = &self.evidence;
        let read = TranscriptRead::new(
            &self.conversation.timeline,
            None,
            false,
            &self.conversation.phase,
            &self.conversation.activities,
            TranscriptRevision::Child {
                identity: &self.identity,
                evidence: if self.history_key.is_empty() {
                    evidence
                } else {
                    &self.history_key
                },
            },
            TranscriptRevision::Child {
                identity: &self.identity,
                evidence,
            },
            None,
            None,
            &[],
            None,
        );
        let read = read.with_live_messages(&self.live);
        messages::TranscriptSync::new(&mut self.transcript, read, &mut self.expanded, true)
            .sync_rows_with_geometry(after_layout, cx);
    }
}
impl Render for ChildTranscript {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.transcript.note_layout_metrics(window, cx);
        self.sync_rows(false, cx);
        if let Some((revision, navigation)) = self.transcript.begin_frame(true, cx) {
            cx.on_next_frame(window, move |this, _, cx| {
                if !this.transcript.accept_frame(true, revision, navigation, cx) {
                    return;
                }
                let expanded_keys = this.expanded.clone();
                let expanded: messages::stream_render::DisclosureRead =
                    Rc::new(move |key, _| expanded_keys.contains(&key.disclosure()));
                let restore_changed = this
                    .transcript
                    .validate_frame_restore(revision, navigation, &expanded, cx);
                let before = this.transcript.presentation.borrow().revision;
                this.sync_rows(true, cx);
                if restore_changed || this.transcript.presentation.borrow().revision != before {
                    cx.notify();
                }
            });
        }
        let weak = cx.weak_entity();
        let events = Rc::new(move |event, cx: &mut App| {
            let _ = weak.update(cx, |this, cx| {
                match event {
                    TranscriptEvent::OpenImage(image, text) => {
                        let (meta, aspect) = messages::image_viewer::metadata(&image);
                        this.viewer = Some(messages::image_viewer::ViewerImage {
                            image,
                            text,
                            meta,
                            aspect,
                        });
                    }
                    TranscriptEvent::ToggleInformation(key) => {
                        let key_text = key.disclosure();
                        if !this.expanded.remove(&key_text) {
                            this.expanded.insert(key_text);
                        }
                        this.transcript.remeasure_information(key, cx);
                    }
                    TranscriptEvent::ToggleGroup(key) => {
                        let evidence = &this.evidence;
                        let read = TranscriptRead::new(
                            &this.conversation.timeline,
                            None,
                            false,
                            &this.conversation.phase,
                            &this.conversation.activities,
                            TranscriptRevision::Child {
                                identity: &this.identity,
                                evidence: if this.history_key.is_empty() {
                                    evidence
                                } else {
                                    &this.history_key
                                },
                            },
                            TranscriptRevision::Child {
                                identity: &this.identity,
                                evidence,
                            },
                            None,
                            None,
                            &[],
                            None,
                        );
                        messages::TranscriptSync::new(
                            &mut this.transcript,
                            read.with_live_messages(&this.live),
                            &mut this.expanded,
                            true,
                        )
                        .toggle_activity_group(key, cx);
                    }
                    TranscriptEvent::RemeasureGroup(key) => {
                        this.transcript.remeasure_group(key, cx)
                    }
                    TranscriptEvent::RemeasureInformation(key) => {
                        this.transcript.remeasure_information(key, cx)
                    }
                    TranscriptEvent::RetryModelDiscovery => {}
                }
                cx.notify();
            });
        });
        let weak = cx.weak_entity();
        let expanded = Rc::new(move |key: messages::presentation::DisplayKey, cx: &App| {
            weak.upgrade()
                .is_some_and(|view| view.read(cx).expanded.contains(&key.disclosure()))
        });
        let tokens = octarium_ui_theme::MaterialTokens::current(cx);
        let body = messages::render_conversation(
            messages::ConversationRender::new(
                TranscriptInput::new(
                    &self.transcript.scroller,
                    &self.transcript.activity_groups,
                    &self.transcript.geometry,
                    self.transcript.mount_revision,
                    &self.transcript.detail_scrolls,
                    &self.transcript.row_render_observer,
                )
                .with_reading_geometry(&self.transcript.pane_geometry),
                &self.locale,
                &self.focus,
                None,
                events,
                expanded,
                false,
                true,
                true,
                &tokens,
            ),
            window,
            cx,
        );
        let mut root = div()
            .id("child-canonical-conversation")
            .test_support()
            .w_full()
            .track_focus(&self.focus)
            .relative()
            .on_action(
                cx.listener(|_, _: &gpui_kit::base::input::Copy, window, cx| {
                    let text = gpui_kit::base::TextSelection::selected_text(window, cx);
                    if !text.is_empty() {
                        cx.write_to_clipboard(gpui_kit::ClipboardItem::new_string(text));
                        cx.stop_propagation();
                    }
                }),
            )
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .min_w_0()
            .child(body);
        if let Some(viewer) = &self.viewer {
            root = root.child(messages::image_viewer::render(
                viewer,
                &tokens,
                &self.locale,
                Rc::new(cx.listener(|this, _, _, cx| {
                    this.viewer = None;
                    cx.notify();
                })),
            ));
        }
        self.selection_scope
            .get_or_insert_with(|| octarium_component::selection::PaneSelection::new(window, cx))
            .wrap(root)
            .into_any_element()
    }
}

/// Stateless public adapter retaining the actual presentation owner in Window state.
#[derive(gpui_kit::IntoElement)]
pub(crate) struct ChildEvidence {
    pub id: String,
    pub batch: HistoryBatch,
    pub evidence: String,
    pub history_key: String,
    pub task_entry_id: Option<String>,
    pub live: Vec<octarium_domain::session::subagents::observation::ObservationStreamMessage>,
    pub locale: SupportedLocale,
}
impl gpui_kit::RenderOnce for ChildEvidence {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let owner = window.use_keyed_state(self.id.clone(), cx, |_, cx| ChildTranscript::new(cx));
        owner.update(cx, |view, cx| {
            view.sync_observation(
                self.id,
                self.evidence,
                &self.history_key,
                &self.batch,
                &self.live,
                self.task_entry_id.as_deref(),
                self.locale,
                cx,
            )
        });
        owner
    }
}

#[derive(gpui_kit::IntoElement)]
pub(crate) struct ChildMessages {
    pub id: String,
    pub messages: Vec<octarium_domain::session::subagents::InspectionMessage>,
    pub locale: SupportedLocale,
}
impl gpui_kit::RenderOnce for ChildMessages {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let owner = window.use_keyed_state(self.id.clone(), cx, |_, cx| ChildTranscript::new(cx));
        owner.update(cx, |view, cx| {
            let key = crate::stream::messages_evidence(&self.messages);
            view.sync_messages(self.id, &self.messages, &key, self.locale, cx)
        });
        owner
    }
}

#[cfg(test)]
mod tests;
