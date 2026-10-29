//! Retained child transcript. History effects are deliberately discarded here.
use std::{collections::HashSet, rc::Rc};

use gpui_kit::{
    App, AppContext as _, Context, FocusHandle, InteractiveElement as _, IntoElement,
    ParentElement, Render, Styled, TestSupportExt as _, Window, div,
};
use minipi_domain::{
    HistoryApplyMode,
    session::{history::HistoryBatch, projection::ConversationState},
    settings::locale::SupportedLocale,
};
use minipi_ui_message::{
    self as messages,
    stream_render::{TranscriptEvent, TranscriptInput},
    transcript_input::{TranscriptRead, TranscriptRevision},
};

/// Normalize producer blocks through the same boundary as normal agent history.
/// Missing identities stay empty/unpaired; progress is not a settled result.
fn normalize_evidence(
    message: &minipi_domain::session::subagents::InspectionMessage,
) -> minipi_domain::session::message::NormalizedMessage {
    use minipi_domain::session::subagents::InspectionMessageKind;
    if let Some(raw) = &message.raw_message {
        return minipi_pi::protocol::normalize_message(raw.clone());
    }
    if let Some(event) = &message.tool_event {
        let field = if event["type"] == "tool_execution_update" {
            "partialResult"
        } else {
            "result"
        };
        let mut raw = event[field].as_object().cloned().unwrap_or_default();
        raw.insert("role".into(), serde_json::json!("toolResult"));
        // Event duration is authoritative; never inherit a nested result duration.
        raw.remove("durationMs");
        if let Some(duration) = event.get("durationMs") {
            raw.insert("durationMs".into(), duration.clone());
        }
        raw.insert("toolCallId".into(), event["toolCallId"].clone());
        raw.insert("toolName".into(), event["toolName"].clone());
        if let Some(error) = event.get("isError") {
            raw.insert("isError".into(), error.clone());
        }
        return minipi_pi::protocol::normalize_message(serde_json::Value::Object(raw));
    }
    let content = message.content.clone().unwrap_or_else(|| {
        if message.kind == InspectionMessageKind::ToolCall {
            vec![serde_json::json!({"type":"toolCall","id":message.tool_call_id.as_deref().unwrap_or(""),"name":message.name,"arguments":serde_json::from_str::<serde_json::Value>(&message.text).unwrap_or_else(|_|serde_json::Value::String(message.text.clone()))})]
        } else { vec![serde_json::json!({"type":"text","text":message.text})] }
    });
    // Legacy bounded evidence has no original envelope. Preserve block metadata,
    // but don't invent a Source section for adapter-synthesized routing fields.
    let mut normalized = minipi_pi::protocol::normalize_message(serde_json::json!({
        "role":if message.role == "tool" { "toolResult" } else { &message.role },
        "content":content,
    }));
    normalized.tool_call_id.clone_from(&message.tool_call_id);
    normalized.tool_name.clone_from(&message.name);
    normalized.is_error = message.is_error.unwrap_or(false);
    normalized.raw["toolCallId"] = serde_json::json!(message.tool_call_id);
    normalized.raw["toolName"] = serde_json::json!(message.name);
    normalized.raw["isError"] = serde_json::json!(message.is_error.unwrap_or(false));
    normalized
}

/// Replay execution facts only for actual IDs; bounded legacy evidence is unpaired.
fn apply_evidence(
    conversation: &mut ConversationState,
    evidence: &minipi_domain::session::subagents::InspectionMessage,
) {
    let message = normalize_evidence(evidence);
    if apply_execution(conversation, evidence, &message) {
        conversation
            .timeline
            .push(minipi_domain::session::conversation::TimelineItem::Message(
                message,
            ));
    }
}

/// Update tool facts without inserting temporary messages into canonical history.
fn apply_execution(
    conversation: &mut ConversationState,
    evidence: &minipi_domain::session::subagents::InspectionMessage,
    message: &minipi_domain::session::message::NormalizedMessage,
) -> bool {
    use minipi_domain::session::{
        event::SessionEvent,
        message::ContentBlock,
        subagents::{InspectionMessageKind, observation::ObservationStreamPhase},
    };
    if evidence.kind == InspectionMessageKind::ToolResult
        && evidence.tool_event.is_some()
        && let Some(id) = evidence.tool_call_id.as_ref().filter(|id| !id.is_empty())
        && !conversation.activities.contains_key(id)
    {
        // History may already own the invocation while only its output is live.
        // Reuse its exact ID/arguments, never a tool name or neighbouring row.
        let call = conversation.timeline.iter().find_map(|item| {
            let (minipi_domain::TimelineItem::Message(message)
            | minipi_domain::TimelineItem::HistoryMessage(message)) = item
            else {
                return None;
            };
            message.blocks.iter().find_map(|block| match block {
                ContentBlock::ToolCall {
                    id: actual,
                    name,
                    arguments,
                    ..
                } if actual == id => Some((name.clone(), arguments.clone())),
                _ => None,
            })
        });
        if let Some((name, args)) = call {
            conversation.apply(SessionEvent::ToolStart {
                tool_call_id: id.clone(),
                tool_name: name,
                args,
            });
        }
    }
    if let Some(raw) = &evidence.tool_event
        && let minipi_pi::protocol::DecodedRecord::Event(event) =
            minipi_pi::protocol::decode_record(raw.clone())
    {
        let event = minipi_domain::session::event::SessionEvent::from(*event);
        if matches!(
            event,
            SessionEvent::ToolStart { .. }
                | SessionEvent::ToolUpdate { .. }
                | SessionEvent::ToolEnd { .. }
        ) {
            let complete = matches!(event, SessionEvent::ToolEnd { .. });
            conversation.apply(event);
            return complete;
        }
    }
    if evidence.kind == InspectionMessageKind::ToolResult
        && evidence.phase == Some(ObservationStreamPhase::Streaming)
        && let Some(id) = evidence.tool_call_id.as_ref().filter(|id| !id.is_empty())
    {
        // A committed assistant invocation can precede its still-live result.
        // Match only its actual ID, never a name or neighboring row.
        if !conversation.activities.contains_key(id) {
            let call = conversation.timeline.iter().find_map(|item| {
                use minipi_domain::session::conversation::TimelineItem;
                let (TimelineItem::Message(message) | TimelineItem::HistoryMessage(message)) = item
                else {
                    return None;
                };
                message.blocks.iter().find_map(|block| match block {
                    ContentBlock::ToolCall {
                        id: call_id,
                        name,
                        arguments,
                        ..
                    } if call_id == id => Some((name.clone(), arguments.clone())),
                    _ => None,
                })
            });
            if let Some((name, args)) = call {
                conversation.apply(SessionEvent::ToolStart {
                    tool_call_id: id.clone(),
                    tool_name: name,
                    args,
                });
            }
        }
        conversation.apply(SessionEvent::ToolUpdate {
            tool_call_id: id.clone(),
            tool_name: evidence.name.clone().unwrap_or_default(),
            partial_result: if evidence.raw_message.is_some() {
                message.raw.clone()
            } else {
                serde_json::json!({"content": message.raw["content"]})
            },
        });
        return false;
    }
    for block in &message.blocks {
        if let ContentBlock::ToolCall {
            id,
            name,
            arguments,
            ..
        } = block
            && !id.is_empty()
        {
            conversation.apply(SessionEvent::ToolStart {
                tool_call_id: id.clone(),
                tool_name: name.clone(),
                args: arguments.clone(),
            });
        }
    }
    if evidence.kind == InspectionMessageKind::ToolResult
        && let Some(id) = evidence.tool_call_id.as_ref().filter(|id| !id.is_empty())
    {
        conversation.apply(SessionEvent::ToolEnd {
            tool_call_id: id.clone(),
            tool_name: evidence.name.clone().unwrap_or_default(),
            result: message.raw.clone(),
            is_error: message.is_error,
            execution_duration: match message.reported_duration {
                Some(minipi_domain::session::message::MessageDuration::ToolExecution(elapsed)) => {
                    Some(elapsed)
                }
                _ => None,
            },
            projection: None,
        });
    }
    true
}

pub(crate) struct ChildTranscript {
    transcript: messages::stream_owner::TranscriptState,
    conversation: ConversationState,
    identity: String,
    evidence: String,
    history_key: String,
    canonical_activities: std::collections::BTreeMap<String, minipi_domain::ActivityItem>,
    canonical_ids: HashSet<String>,
    canonical_timeline_ids: HashSet<String>,
    live: Vec<messages::transcript_input::LiveMessage>,
    #[cfg(test)]
    history_replays: usize,
    expanded: HashSet<String>,
    focus: FocusHandle,
    selection_scope: Option<minipi_component::selection::PaneSelection>,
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
        live: &[minipi_domain::session::subagents::observation::ObservationStreamMessage],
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
        live: &[minipi_domain::session::subagents::observation::ObservationStreamMessage],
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
            let Ok(selected) = minipi_pi::protocol::subagents::validate_child_history_batch(batch)
            else {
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
                    minipi_domain::TimelineItem::Message(message)
                    | minipi_domain::TimelineItem::HistoryMessage(message) => {
                        message.source_entry_id.clone()
                    }
                    minipi_domain::TimelineItem::Compaction(item) => item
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
        // Reassemble only producer-declared adjacent blocks. Old producers keep
        // their bounded per-projection fallback; never parse their display keys.
        let mut grouped: Vec<
            minipi_domain::session::subagents::observation::ObservationStreamMessage,
        > = Vec::new();
        for projection in live {
            if let Some(previous) = grouped.last_mut()
                && projection.message_key.is_some()
                && previous.message_key == projection.message_key
                && previous.role == projection.role
                && previous.canonical_id == projection.canonical_id
                && previous.phase == projection.phase
                && previous.raw_message.is_some() == projection.raw_message.is_some()
                && previous
                    .block_offset
                    .zip(projection.block_offset)
                    .is_some_and(|(start, next)| {
                        previous
                            .content
                            .as_ref()
                            .is_some_and(|content| start.saturating_add(content.len()) == next)
                    })
                && let Some(content) = &projection.content
            {
                previous
                    .content
                    .as_mut()
                    .expect("checked content")
                    .extend(content.iter().cloned());
                match (&mut previous.raw_message, &projection.raw_message) {
                    (Some(previous_raw), Some(raw)) => {
                        if let (Some(previous_content), Some(content)) = (
                            previous_raw["content"].as_array_mut(),
                            raw["content"].as_array(),
                        ) {
                            previous_content.extend(content.iter().cloned());
                        } else {
                            previous.raw_message = None;
                        }
                    }
                    _ => previous.raw_message = None,
                }
                continue;
            }
            grouped.push(projection.clone());
        }
        for projection in &grouped {
            let evidence = minipi_domain::session::subagents::InspectionMessage {
                raw_message: projection.raw_message.clone(),
                tool_event: projection.tool_event.clone(),
                role: projection.role.clone(),
                kind: projection.kind,
                text: projection.text.clone(),
                name: projection.name.clone(),
                is_error: Some(projection.is_error),
                tool_call_id: projection.tool_call_id.clone(),
                content: projection.content.clone(),
                phase: Some(projection.phase),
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
            let message = normalize_evidence(&evidence);
            if !committed {
                apply_execution(&mut self.conversation, &evidence, &message);
                if evidence.phase == Some(minipi_domain::session::subagents::observation::ObservationStreamPhase::Streaming)
                    && evidence.kind == minipi_domain::session::subagents::InspectionMessageKind::ToolResult
                    && evidence.tool_call_id.as_ref().is_some_and(|id| self.conversation.activities.contains_key(id))
                {
                    // Match main-session ToolUpdate: output belongs to the actual
                    // invocation activity, not a second synthetic result message.
                    continue;
                }
            }
            self.live.push(messages::transcript_input::LiveMessage::new(
                serde_json::to_string(&(&self.identity, projection.message_key.as_ref().unwrap_or(&projection.key), projection.block_offset)).expect("string identity"), message,
            ).with_canonical_id(projection.canonical_id.clone())
             .with_block_offset(projection.block_offset)
             .with_streaming(projection.phase == minipi_domain::session::subagents::observation::ObservationStreamPhase::Streaming));
        }
        self.sync_rows(false, cx);
        cx.notify();
    }
    pub(crate) fn sync_messages(
        &mut self,
        identity: String,
        evidence: &[minipi_domain::session::subagents::InspectionMessage],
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
    pub(crate) fn retained_history(&self) -> &[minipi_domain::session::history::EntryMeta] {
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
        let tokens = minipi_ui_theme::MaterialTokens::current(cx);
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
            .get_or_insert_with(|| minipi_component::selection::PaneSelection::new(window, cx))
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
    pub live: Vec<minipi_domain::session::subagents::observation::ObservationStreamMessage>,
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
    pub messages: Vec<minipi_domain::session::subagents::InspectionMessage>,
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
