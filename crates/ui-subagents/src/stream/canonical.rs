//! Retained child transcript. History effects are deliberately discarded here.
use gpui_kit::AppContext as _;
use gpui_kit::{
    App, Context, FocusHandle, InteractiveElement as _, IntoElement, ParentElement, Render, Styled,
    Window, div,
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
use std::{collections::HashSet, rc::Rc};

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
        use minipi_domain::session::message::{ContentBlock, MessageRole, NormalizedMessage};
        for projection in live {
            let role = match projection.role.as_str() {
                "user" => MessageRole::User,
                "assistant" => MessageRole::Assistant,
                "toolResult" => MessageRole::ToolResult,
                other => MessageRole::Unknown(other.to_owned()),
            };
            let block = if projection.kind
                == minipi_domain::session::subagents::InspectionMessageKind::ToolCall
            {
                ContentBlock::ToolCall {
                    id: projection.key.clone(),
                    name: projection.name.clone().unwrap_or_default(),
                    arguments: serde_json::from_str(&projection.text)
                        .unwrap_or_else(|_| serde_json::Value::String(projection.text.clone())),
                    argument_buffer: projection.text.clone(),
                }
            } else {
                ContentBlock::Text(projection.text.clone())
            };
            let mut message = NormalizedMessage::new(
                role,
                vec![block],
                serde_json::json!({"observationKey":projection.key}),
            );
            message.tool_name = projection.name.clone();
            message.is_error = projection.is_error;
            self.conversation.timeline.push(
                minipi_domain::session::conversation::TimelineItem::Message(message),
            );
        }
        self.sync_rows(false, cx);
        cx.notify();
    }
    #[cfg(test)]
    pub(crate) fn retained_history(&self) -> &[minipi_domain::session::history::EntryMeta] {
        &self.conversation.history_entries
    }
    fn sync_rows(&mut self, after_layout: bool, cx: &mut Context<Self>) {
        let read = TranscriptRead::new(
            &self.conversation.timeline,
            None,
            false,
            &self.conversation.phase,
            &self.conversation.activities,
            TranscriptRevision::Child {
                identity: &self.identity,
                evidence: &self.evidence,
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
        if !self.transcript.frame_pending
            && (self.transcript.presentation.borrow().pending
                || self.transcript.restore_request.is_some())
        {
            self.transcript.frame_pending = true;
            let revision = self.transcript.activity_groups.borrow().revision;
            let navigation = self.transcript.scroller.read(cx).navigation();
            cx.on_next_frame(window, move |this, _, cx| {
                if !this.transcript.accept_frame(true, revision, navigation, cx) {
                    return;
                }
                let expanded_keys = this.expanded.clone();
                let expanded: messages::stream_render::DisclosureRead =
                    Rc::new(move |key, _| expanded_keys.contains(&key.disclosure()));
                this.transcript
                    .validate_frame_restore(revision, navigation, &expanded, cx);
                this.sync_rows(true, cx);
                cx.notify();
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
                        let read = TranscriptRead::new(
                            &this.conversation.timeline,
                            None,
                            false,
                            &this.conversation.phase,
                            &this.conversation.activities,
                            TranscriptRevision::Child {
                                identity: &this.identity,
                                evidence: &this.evidence,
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
                ),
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
    pub locale: SupportedLocale,
}
impl gpui_kit::RenderOnce for ChildEvidence {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let owner = window.use_keyed_state(self.id.clone(), cx, |_, cx| ChildTranscript::new(cx));
        owner.update(cx, |view, cx| {
            view.sync(self.id, self.evidence, &self.batch, self.locale, cx)
        });
        owner
    }
}

#[cfg(test)]
mod tests;
