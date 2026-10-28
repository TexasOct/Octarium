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
    let content = message.content.clone().unwrap_or_else(|| {
        if message.kind == InspectionMessageKind::ToolCall {
            vec![serde_json::json!({"type":"toolCall","id":message.tool_call_id.as_deref().unwrap_or(""),"name":message.name,"arguments":serde_json::from_str::<serde_json::Value>(&message.text).unwrap_or_else(|_|serde_json::Value::String(message.text.clone()))})]
        } else { vec![serde_json::json!({"type":"text","text":message.text})] }
    });
    minipi_pi::protocol::normalize_message(serde_json::json!({
        "role":if message.role == "tool" { "toolResult" } else { &message.role },
        "content":content,"toolCallId":message.tool_call_id,"toolName":message.name,
        "isError":message.is_error.unwrap_or(false)
    }))
}

/// Replay execution facts only for actual IDs; bounded legacy evidence is unpaired.
fn apply_evidence(
    conversation: &mut ConversationState,
    evidence: &minipi_domain::session::subagents::InspectionMessage,
) {
    use minipi_domain::session::{
        event::SessionEvent,
        message::ContentBlock,
        subagents::{InspectionMessageKind, observation::ObservationStreamPhase},
    };
    let message = normalize_evidence(evidence);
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
            partial_result: serde_json::json!({"content": message.raw["content"]}),
        });
        return;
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
            projection: None,
        });
    }
    conversation
        .timeline
        .push(minipi_domain::session::conversation::TimelineItem::Message(
            message,
        ));
}

pub(crate) struct ChildTranscript {
    transcript: messages::stream_owner::TranscriptState,
    conversation: ConversationState,
    identity: String,
    evidence: String,
    expanded: HashSet<String>,
    focus: FocusHandle,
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
            expanded: HashSet::new(),
            focus: cx.focus_handle(),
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

    pub(crate) fn sync_with_live(
        &mut self,
        identity: String,
        evidence: String,
        batch: &HistoryBatch,
        live: &[minipi_domain::session::subagents::observation::ObservationStreamMessage],
        locale: SupportedLocale,
        cx: &mut Context<Self>,
    ) {
        self.locale.set_locale(locale);
        if self.identity == identity && self.evidence == evidence {
            return;
        }
        let Ok(selected) = minipi_pi::protocol::subagents::validate_child_history_batch(batch)
        else {
            return;
        };
        if self.identity != identity {
            self.expanded.clear();
            self.viewer = None;
        }
        self.identity = identity;
        self.evidence = evidence;
        // Never execute HistoryEffect commands or acquire a runtime from replay.
        self.conversation = ConversationState::default();
        let _ = self
            .conversation
            .apply_history_batch(selected, HistoryApplyMode::Full);
        // Temporary producer projections belong to presentation only. They are
        // never added to canonical history_entries or assigned session record IDs.
        for projection in live {
            let evidence = minipi_domain::session::subagents::InspectionMessage {
                role: projection.role.clone(),
                kind: projection.kind,
                text: projection.text.clone(),
                name: projection.name.clone(),
                is_error: Some(projection.is_error),
                tool_call_id: projection.tool_call_id.clone(),
                content: projection.content.clone(),
                phase: Some(projection.phase),
            };
            apply_evidence(&mut self.conversation, &evidence);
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
                evidence,
            },
            TranscriptRevision::NoStream,
            None,
            None,
            &[],
            None,
        );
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
                                evidence,
                            },
                            TranscriptRevision::NoStream,
                            None,
                            None,
                            &[],
                            None,
                        );
                        messages::TranscriptSync::new(
                            &mut this.transcript,
                            read,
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
        root.into_any_element()
    }
}

/// Stateless public adapter retaining the actual presentation owner in Window state.
#[derive(gpui_kit::IntoElement)]
pub(crate) struct ChildEvidence {
    pub id: String,
    pub batch: HistoryBatch,
    pub evidence: String,
    pub live: Vec<minipi_domain::session::subagents::observation::ObservationStreamMessage>,
    pub locale: SupportedLocale,
}
impl gpui_kit::RenderOnce for ChildEvidence {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let owner = window.use_keyed_state(self.id.clone(), cx, |_, cx| ChildTranscript::new(cx));
        owner.update(cx, |view, cx| {
            view.sync_with_live(
                self.id,
                self.evidence,
                &self.batch,
                &self.live,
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
